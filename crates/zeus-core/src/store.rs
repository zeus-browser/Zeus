use crate::{BookmarkEntry, DownloadItem, HistoryEntry};
use rusqlite::{Connection, Error, OptionalExtension, Result, params, types::Type};
use std::path::Path;

/// One store per browser session. The host serializes access to this connection.
pub struct Store(Connection);

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let db = Connection::open(path)?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS history (
                id INTEGER PRIMARY KEY, url TEXT UNIQUE NOT NULL, title TEXT NOT NULL,
                visited_at INTEGER NOT NULL, visit_count INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS recent ON history(visited_at DESC, id DESC);
             CREATE TABLE IF NOT EXISTS bookmarks (
                id INTEGER PRIMARY KEY, url TEXT UNIQUE NOT NULL,
                title TEXT NOT NULL, created_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS downloads (
                id TEXT PRIMARY KEY, item TEXT NOT NULL CHECK(json_valid(item))
             );",
        )?;
        // Operations cannot be reattached after WebView2 exits.
        db.execute(
            "UPDATE downloads SET item = json_set(item, '$.state', 'failed')
             WHERE json_extract(item, '$.state') = 'in_progress'",
            [],
        )?;
        Ok(Self(db))
    }

    pub fn visit(&self, url: &str, title: &str, now: i64) -> Result<()> {
        self.0.execute(
            "INSERT INTO history(url,title,visited_at,visit_count) VALUES (?1,?2,?3,1)
             ON CONFLICT(url) DO UPDATE SET title=excluded.title,
                visited_at=excluded.visited_at, visit_count=visit_count+1",
            params![url, title, now],
        )?;
        Ok(())
    }

    pub fn history(&self, query: Option<&str>, limit: u32) -> Result<Vec<HistoryEntry>> {
        let mut stmt = self.0.prepare_cached(
            "SELECT id,url,title,visited_at,visit_count FROM history
             WHERE ?1='' OR instr(lower(url),lower(?1)) OR instr(lower(title),lower(?1))
             ORDER BY visited_at DESC, id DESC LIMIT ?2",
        )?;
        stmt.query_map(params![query.unwrap_or_default().trim(), limit], |row| {
            Ok(HistoryEntry {
                id: row.get(0)?,
                url: row.get(1)?,
                title: row.get(2)?,
                visited_at: row.get(3)?,
                visit_count: row.get(4)?,
            })
        })?
        .collect()
    }

    pub fn clear_history(&self) -> Result<()> {
        self.0.execute("DELETE FROM history", [])?;
        Ok(())
    }

    pub fn bookmarks(&self) -> Result<Vec<BookmarkEntry>> {
        self.0
            .prepare_cached(
                "SELECT id,url,title,created_at FROM bookmarks ORDER BY created_at DESC, id DESC",
            )?
            .query_map([], |row| {
                Ok(BookmarkEntry {
                    id: row.get(0)?,
                    url: row.get(1)?,
                    title: row.get(2)?,
                    created_at: row.get(3)?,
                })
            })?
            .collect()
    }

    pub fn toggle_bookmark(&self, url: &str, title: &str, now: i64) -> Result<bool> {
        let tx = self.0.unchecked_transaction()?;
        let add = tx.execute("DELETE FROM bookmarks WHERE url=?1", [url])? == 0;
        if add {
            tx.execute(
                "INSERT INTO bookmarks(url,title,created_at) VALUES (?1,?2,?3)",
                params![url, title, now],
            )?;
        }
        tx.commit()?;
        Ok(add)
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        self.0
            .query_row("SELECT value FROM settings WHERE key=?1", [key], |r| {
                r.get(0)
            })
            .optional()
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.0.execute(
            "INSERT INTO settings(key,value) VALUES (?1,?2)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [key, value],
        )?;
        Ok(())
    }

    pub fn downloads(&self) -> Result<Vec<DownloadItem>> {
        self.0.prepare_cached(
            "SELECT item FROM downloads ORDER BY json_extract(item, '$.started_at') DESC, id DESC",
        )?.query_map([], |row| {
            serde_json::from_str(&row.get::<_, String>(0)?)
                .map_err(|e| Error::FromSqlConversionFailure(0, Type::Text, Box::new(e)))
        })?.collect()
    }

    pub fn save_download(&self, item: &DownloadItem) -> Result<()> {
        // JSON preserves unsigned byte counts beyond SQLite's signed integer range.
        let json =
            serde_json::to_string(item).map_err(|e| Error::ToSqlConversionFailure(Box::new(e)))?;
        self.0.execute(
            "INSERT INTO downloads(id,item) VALUES (?1,?2)
             ON CONFLICT(id) DO UPDATE SET item=excluded.item
             WHERE json_extract(downloads.item, '$.state')='in_progress'",
            params![item.id, json],
        )?;
        Ok(())
    }

    pub fn clear_finished(&self) -> Result<()> {
        self.0.execute(
            "DELETE FROM downloads WHERE json_extract(item, '$.state') <> 'in_progress'",
            [],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DownloadState;

    #[test]
    fn history_counts_visits_and_matches_literals() -> Result<()> {
        let db = Store::open(Path::new(":memory:"))?;
        db.visit("https://example.com", "Old title", 1)?;
        db.visit("https://example.org", "Other", 2)?;
        db.visit("https://example.com", "100% New", 3)?;
        let recent = db.history(None, 1)?;
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].visit_count, 2);
        assert_eq!(recent[0].visited_at, 3);
        assert_eq!(db.history(Some("% new"), 5)?, recent);
        assert_eq!(db.history(Some("example"), 5)?.len(), 2);
        assert!(db.history(None, 0)?.is_empty());
        db.clear_history()?;
        assert!(db.history(None, 5)?.is_empty());
        Ok(())
    }

    #[test]
    fn toggles_bookmarks_and_updates_settings() -> Result<()> {
        let db = Store::open(Path::new(":memory:"))?;
        let url = "https://example.com/";
        assert!(db.toggle_bookmark(url, "Example", 1)?);
        assert_eq!(db.bookmarks()?[0].url, url);
        assert!(!db.toggle_bookmark(url, "New title", 2)?);
        assert!(db.bookmarks()?.is_empty());
        assert_eq!(db.setting("theme")?, None);
        for theme in ["light", "dark"] {
            db.set_setting("theme", theme)?;
            assert_eq!(db.setting("theme")?.as_deref(), Some(theme));
        }
        Ok(())
    }

    #[test]
    fn persists_downloads_and_reconciles_interrupted_operations() -> Result<()> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "zeus-store-{}-{}.db",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let db = Store::open(&path)?;
        let mut item = DownloadItem {
            id: "a".into(),
            filename: "test.txt".into(),
            url: "https://example.com/test.txt".into(),
            save_path: "Downloads/test.txt".into(),
            received_bytes: 0,
            total_bytes: None,
            state: DownloadState::InProgress,
            started_at: 1,
        };
        db.save_download(&item)?;
        item.received_bytes = 32;
        item.total_bytes = Some(32);
        item.state = DownloadState::Completed;
        db.save_download(&item)?;
        item.state = DownloadState::InProgress;
        db.save_download(&item)?;
        assert_eq!(db.downloads()?[0].state, DownloadState::Completed);
        item.id = "b".into();
        item.total_bytes = Some(u64::MAX);
        db.save_download(&item)?;
        db.clear_finished()?;
        assert_eq!(db.downloads()?, [item.clone()]);
        drop(db);
        let db = Store::open(&path)?;
        item.state = DownloadState::Failed;
        assert_eq!(db.downloads()?, [item]);
        drop(db);
        std::fs::remove_file(path).unwrap();
        Ok(())
    }
}
