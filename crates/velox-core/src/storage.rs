use crate::error::VeloxResult;
use crate::models::{AppSettings, DownloadItem, DownloadSegment, DownloadStatus, FileCategory};
use rusqlite::{params, Connection};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct Storage {
    conn: Arc<Mutex<Connection>>,
}

impl Storage {
    pub fn open(db_path: &Path) -> VeloxResult<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(db_path)?;
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")?;
        let storage = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        storage.init_schema()?;
        storage.recover_interrupted()?;
        Ok(storage)
    }

    pub fn in_memory() -> VeloxResult<Self> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        let storage = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        storage.init_schema()?;
        Ok(storage)
    }

    fn init_schema(&self) -> VeloxResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS downloads (
                id TEXT PRIMARY KEY,
                url TEXT NOT NULL,
                file_name TEXT NOT NULL,
                save_dir TEXT NOT NULL,
                full_path TEXT NOT NULL,
                category TEXT NOT NULL,
                status TEXT NOT NULL,
                total_size INTEGER,
                downloaded_size INTEGER NOT NULL DEFAULT 0,
                resumable INTEGER NOT NULL DEFAULT 0,
                segment_count INTEGER NOT NULL DEFAULT 1,
                mime_type TEXT,
                error_message TEXT,
                created_at TEXT NOT NULL,
                completed_at TEXT,
                custom_headers TEXT NOT NULL DEFAULT '{}',
                sha256 TEXT,
                speed_limit_bps INTEGER NOT NULL DEFAULT 0,
                queue_position INTEGER NOT NULL DEFAULT 0,
                etag TEXT,
                format_id TEXT
            );

            CREATE TABLE IF NOT EXISTS segments (
                download_id TEXT NOT NULL,
                idx INTEGER NOT NULL,
                start_byte INTEGER NOT NULL,
                end_byte INTEGER NOT NULL,
                downloaded_bytes INTEGER NOT NULL DEFAULT 0,
                done INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (download_id, idx),
                FOREIGN KEY (download_id) REFERENCES downloads(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            "#,
        )?;
        // Safe migrations for databases created before custom_headers / sha256 existed.
        let _ = conn.execute(
            "ALTER TABLE downloads ADD COLUMN custom_headers TEXT NOT NULL DEFAULT '{}'",
            [],
        );
        let _ = conn.execute("ALTER TABLE downloads ADD COLUMN sha256 TEXT", []);
        let _ = conn.execute(
            "ALTER TABLE downloads ADD COLUMN speed_limit_bps INTEGER NOT NULL DEFAULT 0",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE downloads ADD COLUMN queue_position INTEGER NOT NULL DEFAULT 0",
            [],
        );
        let _ = conn.execute("ALTER TABLE downloads ADD COLUMN etag TEXT", []);
        let _ = conn.execute("ALTER TABLE downloads ADD COLUMN format_id TEXT", []);
        Ok(())
    }

    /// Any download that was still marked "downloading" when the app exited
    /// is reset to "paused" so the user can resume cleanly. Torrent entries are
    /// the exception: their session is restored by librqbit persistence and
    /// they continue where they left off.
    fn recover_interrupted(&self) -> VeloxResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE downloads SET status = 'paused' WHERE status = 'downloading' AND id NOT LIKE 'torrent-%'",
            [],
        )?;
        Ok(())
    }

    pub fn upsert_download(&self, item: &DownloadItem) -> VeloxResult<()> {
        let conn = self.conn.lock().unwrap();
        let headers_json =
            serde_json::to_string(&item.custom_headers).unwrap_or_else(|_| "{}".to_string());
        conn.execute(
            r#"
            INSERT INTO downloads (
                id, url, file_name, save_dir, full_path, category, status,
                total_size, downloaded_size, resumable, segment_count,
                mime_type, error_message, created_at, completed_at, custom_headers, sha256,
                speed_limit_bps, etag, format_id
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)
            ON CONFLICT(id) DO UPDATE SET
                file_name = excluded.file_name,
                save_dir = excluded.save_dir,
                full_path = excluded.full_path,
                category = excluded.category,
                status = excluded.status,
                total_size = excluded.total_size,
                downloaded_size = excluded.downloaded_size,
                resumable = excluded.resumable,
                segment_count = excluded.segment_count,
                mime_type = excluded.mime_type,
                error_message = excluded.error_message,
                completed_at = excluded.completed_at,
                custom_headers = excluded.custom_headers,
                sha256 = COALESCE(excluded.sha256, downloads.sha256),
                speed_limit_bps = excluded.speed_limit_bps,
                etag = COALESCE(excluded.etag, downloads.etag),
                format_id = COALESCE(excluded.format_id, downloads.format_id)
            "#,
            params![
                item.id,
                item.url,
                item.file_name,
                item.save_dir,
                item.full_path,
                item.category.as_str(),
                item.status.as_str(),
                item.total_size.map(|v| v as i64),
                item.downloaded_size as i64,
                if item.resumable { 1 } else { 0 },
                item.segment_count,
                item.mime_type,
                item.error_message,
                item.created_at,
                item.completed_at,
                headers_json,
                item.sha256,
                item.speed_limit_bps as i64,
                item.etag,
                item.format_id,
            ],
        )?;

        for seg in &item.segments {
            conn.execute(
                r#"
                INSERT INTO segments (download_id, idx, start_byte, end_byte, downloaded_bytes, done)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                ON CONFLICT(download_id, idx) DO UPDATE SET
                    start_byte = excluded.start_byte,
                    end_byte = excluded.end_byte,
                    downloaded_bytes = excluded.downloaded_bytes,
                    done = excluded.done
                "#,
                params![
                    item.id,
                    seg.index,
                    seg.start_byte as i64,
                    seg.end_byte as i64,
                    seg.downloaded_bytes as i64,
                    if seg.done { 1 } else { 0 },
                ],
            )?;
        }

        Ok(())
    }

    pub fn update_status(
        &self,
        id: &str,
        status: DownloadStatus,
        error_message: Option<&str>,
        completed_at: Option<&str>,
    ) -> VeloxResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE downloads SET status = ?1, error_message = ?2, completed_at = COALESCE(?3, completed_at) WHERE id = ?4",
            params![status.as_str(), error_message, completed_at, id],
        )?;
        Ok(())
    }

    pub fn update_sha256(&self, id: &str, sha256: &str) -> VeloxResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE downloads SET sha256 = ?1 WHERE id = ?2",
            params![sha256, id],
        )?;
        Ok(())
    }

    pub fn update_category(&self, id: &str, category: FileCategory) -> VeloxResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE downloads SET category = ?1 WHERE id = ?2",
            params![category.as_str(), id],
        )?;
        Ok(())
    }

    pub fn update_speed_limit(&self, id: &str, limit_bps: u64) -> VeloxResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE downloads SET speed_limit_bps = ?1 WHERE id = ?2",
            params![limit_bps as i64, id],
        )?;
        Ok(())
    }

    pub fn update_format_id(&self, id: &str, format_id: &str) -> VeloxResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE downloads SET format_id = ?1 WHERE id = ?2",
            params![format_id, id],
        )?;
        Ok(())
    }

    /// Gives a freshly added download the last position in the queue.
    pub fn assign_queue_position(&self, id: &str) -> VeloxResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE downloads SET queue_position = (SELECT COALESCE(MAX(queue_position), 0) + 1 FROM downloads) WHERE id = ?1",
            params![id],
        )?;
        Ok(())
    }

    /// Queued download ids in the order they should be started.
    pub fn list_queued_ids(&self) -> VeloxResult<Vec<String>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id FROM downloads WHERE status = 'queued' ORDER BY queue_position ASC, created_at ASC",
        )?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut ids = Vec::new();
        for row in rows {
            ids.push(row?);
        }
        Ok(ids)
    }

    /// Moves a queued download one step up (-1) or down (+1) in the queue.
    /// Returns false when it is already at the edge.
    pub fn shift_queue_item(&self, id: &str, direction: i32) -> VeloxResult<bool> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;

        let entries: Vec<(String, i64)> = {
            let mut stmt = tx.prepare(
                "SELECT id, queue_position FROM downloads WHERE status = 'queued' ORDER BY queue_position ASC, created_at ASC",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
            })?;
            let mut entries = Vec::new();
            for row in rows {
                entries.push(row?);
            }
            entries
        };

        let Some(pos) = entries.iter().position(|(qid, _)| qid == id) else {
            return Ok(false);
        };
        let target = pos as i64 + direction as i64;
        if target < 0 || target as usize >= entries.len() {
            return Ok(false);
        }
        let target = target as usize;
        let (a_id, a_pos) = entries[pos].clone();
        let (b_id, b_pos) = entries[target].clone();

        tx.execute(
            "UPDATE downloads SET queue_position = ?1 WHERE id = ?2",
            params![b_pos, a_id],
        )?;
        tx.execute(
            "UPDATE downloads SET queue_position = ?1 WHERE id = ?2",
            params![a_pos, b_id],
        )?;
        tx.commit()?;
        Ok(true)
    }

    /// Moves a queued download to the position of `target_id` (drag & drop).
    pub fn reorder_queue(&self, id: &str, target_id: &str) -> VeloxResult<bool> {
        if id == target_id {
            return Ok(false);
        }
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let ids: Vec<String> = {
            let mut stmt = tx.prepare(
                "SELECT id FROM downloads WHERE status = 'queued' ORDER BY queue_position ASC, created_at ASC",
            )?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
            let mut ids = Vec::new();
            for row in rows {
                ids.push(row?);
            }
            ids
        };
        let (Some(from), Some(to)) = (
            ids.iter().position(|qid| qid == id),
            ids.iter().position(|qid| qid == target_id),
        ) else {
            return Ok(false);
        };
        if from == to {
            return Ok(false);
        }
        let mut reordered = ids.clone();
        let moved = reordered.remove(from);
        reordered.insert(to, moved);
        for (position, qid) in reordered.iter().enumerate() {
            tx.execute(
                "UPDATE downloads SET queue_position = ?1 WHERE id = ?2",
                params![position as i64 + 1, qid],
            )?;
        }
        tx.commit()?;
        Ok(true)
    }

    pub fn stats(&self) -> VeloxResult<crate::models::DownloadStats> {
        use crate::models::DownloadStats;
        let conn = self.conn.lock().unwrap();
        let mut stats = DownloadStats::default();
        let mut stmt = conn.prepare(
            "SELECT status, COUNT(*), COALESCE(SUM(downloaded_size), 0) FROM downloads GROUP BY status",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)? as u64,
                row.get::<_, i64>(2)? as u64,
            ))
        })?;
        for row in rows {
            let (status, count, bytes) = row?;
            stats.total += count;
            stats.downloaded_bytes += bytes;
            match status.as_str() {
                "completed" => stats.completed = count,
                "downloading" => stats.active = count,
                "queued" => stats.queued = count,
                "paused" => stats.paused = count,
                "error" => stats.error = count,
                _ => {}
            }
        }
        Ok(stats)
    }

    pub fn update_progress(
        &self,
        id: &str,
        downloaded_size: u64,
        segments: &[DownloadSegment],
    ) -> VeloxResult<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE downloads SET downloaded_size = ?1 WHERE id = ?2",
            params![downloaded_size as i64, id],
        )?;
        // Work stealing creates new segments and shrinks existing ones while a
        // download runs, so the whole layout has to be written, not only the
        // byte counters. One transaction keeps the split atomic on disk.
        for seg in segments {
            tx.execute(
                r#"
                INSERT INTO segments (download_id, idx, start_byte, end_byte, downloaded_bytes, done)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                ON CONFLICT(download_id, idx) DO UPDATE SET
                    start_byte = excluded.start_byte,
                    end_byte = excluded.end_byte,
                    downloaded_bytes = excluded.downloaded_bytes,
                    done = excluded.done
                "#,
                params![
                    id,
                    seg.index,
                    seg.start_byte as i64,
                    seg.end_byte as i64,
                    seg.downloaded_bytes as i64,
                    if seg.done { 1 } else { 0 },
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn get_download(&self, id: &str) -> VeloxResult<Option<DownloadItem>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            r#"
            SELECT id, url, file_name, save_dir, full_path, category, status,
                   total_size, downloaded_size, resumable, segment_count,
                   mime_type, error_message, created_at, completed_at,
                   custom_headers, sha256, speed_limit_bps, etag, format_id
            FROM downloads WHERE id = ?1
            "#,
        )?;
        let mut rows = stmt.query_map(params![id], Self::row_to_item)?;
        let item = match rows.next() {
            Some(row) => Some(row?),
            None => None,
        };
        drop(rows);
        drop(stmt);

        if let Some(mut dl) = item {
            dl.segments = Self::load_segments(&conn, &dl.id)?;
            Ok(Some(dl))
        } else {
            Ok(None)
        }
    }

    /// Returns an active download (queued or running) with the same URL.
    pub fn find_active_by_url(&self, url: &str) -> VeloxResult<Option<DownloadItem>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            r#"
            SELECT id, url, file_name, save_dir, full_path, category, status,
                   total_size, downloaded_size, resumable, segment_count,
                   mime_type, error_message, created_at, completed_at,
                   custom_headers, sha256, speed_limit_bps, etag, format_id
            FROM downloads
            WHERE url = ?1 AND status IN ('queued', 'downloading')
            ORDER BY created_at DESC LIMIT 1
            "#,
        )?;
        let mut rows = stmt.query_map(params![url], Self::row_to_item)?;
        let item = match rows.next() {
            Some(row) => Some(row?),
            None => None,
        };
        drop(rows);
        drop(stmt);

        if let Some(mut dl) = item {
            dl.segments = Self::load_segments(&conn, &dl.id)?;
            Ok(Some(dl))
        } else {
            Ok(None)
        }
    }

    pub fn list_downloads(&self) -> VeloxResult<Vec<DownloadItem>> {        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            r#"
            SELECT id, url, file_name, save_dir, full_path, category, status,
                   total_size, downloaded_size, resumable, segment_count,
                   mime_type, error_message, created_at, completed_at,
                   custom_headers, sha256, speed_limit_bps, etag, format_id
            FROM downloads ORDER BY created_at DESC
            "#,
        )?;
        let rows = stmt.query_map([], Self::row_to_item)?;
        let mut items = Vec::new();
        for row in rows {
            items.push(row?);
        }
        drop(stmt);

        for item in &mut items {
            item.segments = Self::load_segments(&conn, &item.id)?;
        }
        Ok(items)
    }

    pub fn delete_download(&self, id: &str) -> VeloxResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM downloads WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn load_settings(&self) -> VeloxResult<AppSettings> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT value FROM settings WHERE key = 'app_settings'")?;
        let raw: Option<String> = stmt.query_row([], |r| r.get(0)).ok();
        if let Some(json) = raw {
            if let Ok(settings) = serde_json::from_str::<AppSettings>(&json) {
                return Ok(settings);
            }
        }
        Ok(AppSettings::default())
    }

    /// True when no settings were ever saved (first launch).
    pub fn has_settings(&self) -> VeloxResult<bool> {
        let conn = self.conn.lock().unwrap();
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM settings WHERE key = 'app_settings'",
            [],
            |row| row.get(0),
        )?;
        Ok(count > 0)
    }

    pub fn save_settings(&self, settings: &AppSettings) -> VeloxResult<()> {
        let json = serde_json::to_string(settings).unwrap_or_else(|_| "{}".to_string());
        let conn = self.conn.lock().unwrap();
        conn.execute(
            r#"
            INSERT INTO settings (key, value) VALUES ('app_settings', ?1)
            ON CONFLICT(key) DO UPDATE SET value = excluded.value
            "#,
            params![json],
        )?;
        Ok(())
    }

    fn load_segments(conn: &Connection, id: &str) -> VeloxResult<Vec<DownloadSegment>> {
        let mut stmt = conn.prepare(
            "SELECT idx, start_byte, end_byte, downloaded_bytes, done FROM segments WHERE download_id = ?1 ORDER BY idx ASC",
        )?;
        let rows = stmt.query_map(params![id], |row| {
            Ok(DownloadSegment {
                index: row.get(0)?,
                start_byte: row.get::<_, i64>(1)? as u64,
                end_byte: row.get::<_, i64>(2)? as u64,
                downloaded_bytes: row.get::<_, i64>(3)? as u64,
                done: row.get::<_, i32>(4)? != 0,
            })
        })?;
        let mut segments = Vec::new();
        for row in rows {
            segments.push(row?);
        }
        Ok(segments)
    }

    fn row_to_item(row: &rusqlite::Row<'_>) -> rusqlite::Result<DownloadItem> {        let category: String = row.get(5)?;
        let status: String = row.get(6)?;
        let total_size: Option<i64> = row.get(7)?;
        let downloaded_size: i64 = row.get(8)?;
        let resumable: i32 = row.get(9)?;
        let headers_raw: String = row.get(15)?;
        let custom_headers: HashMap<String, String> =
            serde_json::from_str(&headers_raw).unwrap_or_default();
        Ok(DownloadItem {
            id: row.get(0)?,
            url: row.get(1)?,
            file_name: row.get(2)?,
            save_dir: row.get(3)?,
            full_path: row.get(4)?,
            category: FileCategory::from_db(&category),
            status: DownloadStatus::from_db(&status),
            total_size: total_size.map(|v| v as u64),
            downloaded_size: downloaded_size as u64,
            speed_bps: 0,
            eta_seconds: None,
            resumable: resumable != 0,
            segment_count: row.get(10)?,
            segments: Vec::new(),
            mime_type: row.get(11)?,
            error_message: row.get(12)?,
            created_at: row.get(13)?,
            completed_at: row.get(14)?,
            custom_headers,
            sha256: row.get(16)?,
            speed_limit_bps: row.get::<_, i64>(17)? as u64,
            etag: row.get(18)?,
            format_id: row.get(19)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{DownloadItem, DownloadStatus};

    fn sample_item(id: &str) -> DownloadItem {
        DownloadItem {
            id: id.to_string(),
            url: "http://example.com/file.bin".into(),
            file_name: "file.bin".into(),
            save_dir: ".".into(),
            full_path: "file.bin".into(),
            category: FileCategory::Other,
            status: DownloadStatus::Queued,
            total_size: Some(1000),
            downloaded_size: 0,
            speed_bps: 0,
            eta_seconds: None,
            resumable: true,
            segment_count: 1,
            segments: vec![],
            mime_type: None,
            error_message: None,
            created_at: "2026-01-01T00:00:00Z".into(),
            completed_at: None,
            custom_headers: HashMap::new(),
            sha256: None,
            speed_limit_bps: 0,
            etag: None,
            format_id: None,
        }
    }

    #[test]
    fn roundtrips_per_download_speed_limit() {
        let storage = Storage::in_memory().unwrap();
        let mut item = sample_item("dl-1");
        item.speed_limit_bps = 64 * 1024;
        storage.upsert_download(&item).unwrap();

        let loaded = storage.get_download("dl-1").unwrap().unwrap();
        assert_eq!(loaded.speed_limit_bps, 64 * 1024);

        storage.update_speed_limit("dl-1", 0).unwrap();
        let loaded = storage.get_download("dl-1").unwrap().unwrap();
        assert_eq!(loaded.speed_limit_bps, 0);
    }

    #[test]
    fn upsert_keeps_sha256_when_new_value_is_none() {
        let storage = Storage::in_memory().unwrap();
        let mut item = sample_item("dl-2");
        item.sha256 = Some("abc123".into());
        storage.upsert_download(&item).unwrap();

        let mut updated = item.clone();
        updated.sha256 = None;
        updated.downloaded_size = 500;
        storage.upsert_download(&updated).unwrap();

        let loaded = storage.get_download("dl-2").unwrap().unwrap();
        assert_eq!(loaded.sha256.as_deref(), Some("abc123"));
        assert_eq!(loaded.downloaded_size, 500);
    }
}
