use crate::engine::VeloxEngine;
use crate::models::{DownloadStatus, ScheduleAction};
use chrono::{Local, Timelike};
use std::process::Command;
use std::time::Duration;

/// Parses "HH:MM" into minutes since midnight (0..1440).
pub fn parse_hhmm(value: &str) -> Option<u32> {
    let (h_str, m_str) = value.trim().split_once(':')?;
    let h: u32 = h_str.parse().ok()?;
    let m: u32 = m_str.parse().ok()?;
    if h < 24 && m < 60 {
        Some(h * 60 + m)
    } else {
        None
    }
}

/// Returns true if `now_min` falls inside `[start_min, stop_min)`.
/// Supports overnight windows such as `23:00 -> 07:00`.
pub fn is_in_window(now_min: u32, start_min: u32, stop_min: u32) -> bool {
    if start_min == stop_min {
        return false;
    }
    if start_min < stop_min {
        now_min >= start_min && now_min < stop_min
    } else {
        now_min >= start_min || now_min < stop_min
    }
}

/// Decides whether the "shutdown when finished" option may trigger.
/// Returns (saw_active, should_shutdown). Paused or failed downloads block
/// the shutdown, otherwise a pause (e.g. the scheduler's stop time) would be
/// mistaken for completion.
fn shutdown_decision(statuses: &[DownloadStatus], saw_active: bool) -> (bool, bool) {
    let is_active = |s: &DownloadStatus| {
        matches!(s, DownloadStatus::Downloading | DownloadStatus::Queued)
    };
    let is_unfinished = |s: &DownloadStatus| {
        matches!(
            s,
            DownloadStatus::Downloading
                | DownloadStatus::Queued
                | DownloadStatus::Paused
                | DownloadStatus::Error
        )
    };
    if statuses.iter().any(is_active) {
        return (true, false);
    }
    if saw_active && !statuses.iter().any(is_unfinished) {
        return (saw_active, true);
    }
    (saw_active, false)
}

pub fn spawn_scheduler(engine: VeloxEngine) {
    tokio::spawn(run_scheduler(engine));
}

pub async fn run_scheduler(engine: VeloxEngine) {
    let mut last_start_fired: Option<u32> = None;
    let mut last_stop_fired: Option<u32> = None;
    let mut saw_active_since_arm = false;
    let mut shutdown_triggered = false;

    loop {
            tokio::time::sleep(Duration::from_secs(15)).await;

            let settings = engine.get_settings().await;
            let sched = &settings.schedule;
            if !sched.enabled {
                saw_active_since_arm = false;
                shutdown_triggered = false;
                engine.apply_speed_limit(settings.speed_limit_bps);
                continue;
            }

            let now = Local::now();
            let now_min = now.hour() * 60 + now.minute();

            let start_min = parse_hhmm(&sched.start_time);
            let stop_min = sched.stop_time.as_deref().and_then(parse_hhmm);

            // Start trigger
            if let Some(s) = start_min {
                if now_min == s && last_start_fired != Some(s) {
                    last_start_fired = Some(s);
                    let _ = engine.resume_all().await;
                    engine.notify_schedule(ScheduleAction::ResumeAll);
                } else if now_min != s {
                    last_start_fired = None;
                }
            }

            // Stop trigger
            if let Some(e) = stop_min {
                if now_min == e && last_stop_fired != Some(e) {
                    last_stop_fired = Some(e);
                    let _ = engine.pause_all().await;
                    engine.notify_schedule(ScheduleAction::PauseAll);
                } else if now_min != e {
                    last_stop_fired = None;
                }
            }

            // Apply scheduled speed limit while inside window
            if let (Some(s), Some(e)) = (start_min, stop_min) {
                if is_in_window(now_min, s, e) {
                    engine.apply_speed_limit(
                        sched
                            .scheduled_speed_limit_bps
                            .unwrap_or(settings.speed_limit_bps),
                    );
                } else {
                    engine.apply_speed_limit(settings.speed_limit_bps);
                }
            }

            // Shutdown on complete (only after at least one active/queued download was observed)
            if sched.shutdown_on_complete && !shutdown_triggered {
                if let Ok(items) = engine.list_downloads() {
                    let statuses: Vec<DownloadStatus> =
                        items.iter().map(|d| d.status).collect();
                    let (next_saw, should_shutdown) =
                        shutdown_decision(&statuses, saw_active_since_arm);
                    saw_active_since_arm = next_saw;
                    if should_shutdown {
                        shutdown_triggered = true;
                        trigger_os_shutdown();
                    }
                }
            }
    }
}

/// Cross-platform graceful OS shutdown command.
/// On Windows gives a 60-second grace window so the user can abort with `shutdown /a`.
pub fn trigger_os_shutdown() {
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("shutdown")
            .args(["/s", "/t", "60", "/c", "Velox: Tum indirmeler tamamlandi."])
            .spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("systemctl").arg("poweroff").spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("osascript")
            .args(["-e", "tell app \"System Events\" to shut down"])
            .spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_hhmm() {
        assert_eq!(parse_hhmm("02:30"), Some(150));
        assert_eq!(parse_hhmm("23:59"), Some(1439));
        assert_eq!(parse_hhmm("25:00"), None);
        assert_eq!(parse_hhmm("bad"), None);
    }

    #[test]
    fn handles_same_day_and_overnight_windows() {
        assert!(is_in_window(180, 120, 480)); // 03:00 in 02:00..08:00
        assert!(!is_in_window(540, 120, 480)); // 09:00 not in 02:00..08:00
        assert!(is_in_window(30, 23 * 60, 7 * 60)); // 00:30 in 23:00..07:00
        assert!(is_in_window(23 * 60 + 30, 23 * 60, 7 * 60)); // 23:30 in 23:00..07:00
        assert!(!is_in_window(12 * 60, 23 * 60, 7 * 60)); // 12:00 not in 23:00..07:00
    }

    #[test]
    fn shutdown_only_when_everything_completed() {
        use DownloadStatus::*;
        // Waiting while something is active.
        assert_eq!(shutdown_decision(&[Downloading], false), (true, false));
        assert_eq!(shutdown_decision(&[Downloading], true), (true, false));
        // All completed -> shut down.
        assert_eq!(shutdown_decision(&[Completed], true), (true, true));
        // Paused or failed items must block the shutdown.
        assert_eq!(shutdown_decision(&[Completed, Paused], true), (true, false));
        assert_eq!(shutdown_decision(&[Completed, Error], true), (true, false));
        // Never saw activity -> nothing to do.
        assert_eq!(shutdown_decision(&[Completed], false), (false, false));
    }
}
