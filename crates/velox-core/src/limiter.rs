use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

/// Simple async token-bucket rate limiter shared across all download workers.
/// When `limit_bps` is 0, no throttling is applied.
#[derive(Clone)]
pub struct SpeedLimiter {
    limit_bps: Arc<AtomicU64>,
    state: Arc<Mutex<BucketState>>,
}

struct BucketState {
    tokens: f64,
    last_refill: Instant,
}

impl SpeedLimiter {
    pub fn new(limit_bps: u64) -> Self {
        Self {
            limit_bps: Arc::new(AtomicU64::new(limit_bps)),
            state: Arc::new(Mutex::new(BucketState {
                tokens: limit_bps as f64,
                last_refill: Instant::now(),
            })),
        }
    }

    pub fn set_limit(&self, limit_bps: u64) {
        self.limit_bps.store(limit_bps, Ordering::Relaxed);
    }

    pub fn get_limit(&self) -> u64 {
        self.limit_bps.load(Ordering::Relaxed)
    }

    pub async fn acquire(&self, bytes: usize) {
        // Split big chunks into slices no larger than one second of budget.
        // Without this a chunk bigger than the bucket could never be paid for.
        let mut remaining = bytes as u64;
        while remaining > 0 {
            let limit = self.limit_bps.load(Ordering::Relaxed);
            if limit == 0 {
                return;
            }
            let slice = remaining.min(limit.max(1));
            self.acquire_slice(slice).await;
            remaining -= slice;
        }
    }

    async fn acquire_slice(&self, needed_bytes: u64) {
        let needed = needed_bytes as f64;
        loop {
            let sleep_for = {
                let mut state = self.state.lock().await;
                let now = Instant::now();
                let elapsed = now.duration_since(state.last_refill).as_secs_f64();
                state.last_refill = now;

                let current_limit = self.limit_bps.load(Ordering::Relaxed);
                if current_limit == 0 {
                    return;
                }
                let rate = current_limit as f64;
                state.tokens = (state.tokens + elapsed * rate).min(rate);

                if state.tokens >= needed {
                    state.tokens -= needed;
                    return;
                }

                let deficit = needed - state.tokens;
                let wait_secs = (deficit / rate).clamp(0.005, 0.25);
                Duration::from_secs_f64(wait_secs)
            };

            tokio::time::sleep(sleep_for).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn large_chunk_does_not_hang() {
        // A chunk bigger than the bucket is split into slices instead of
        // waiting forever for tokens that can never accumulate.
        let limiter = SpeedLimiter::new(1024 * 1024); // 1 MB/s
        let result = tokio::time::timeout(
            Duration::from_secs(15),
            limiter.acquire(2 * 1024 * 1024),
        )
        .await;
        assert!(result.is_ok(), "acquire() deadlocked on a large chunk");
    }

    #[tokio::test]
    async fn unlimited_returns_immediately() {
        let limiter = SpeedLimiter::new(0);
        tokio::time::timeout(Duration::from_millis(200), limiter.acquire(5 * 1024 * 1024))
            .await
            .expect("unlimited acquire must not wait");
    }
}
