use std::{fs, io, path::Path};

use rusqlite::{params, Connection, TransactionBehavior};
use serde_json::{json, Value};

use super::{db_error, ZeusResearchDb};

pub(super) const INDEXES: &str = "
CREATE INDEX IF NOT EXISTS events_run_event ON events(scope_key, run_id, event_id);
CREATE INDEX IF NOT EXISTS events_run_parent ON events(scope_key, run_id, parent_event_id);
CREATE INDEX IF NOT EXISTS events_run_async_id ON events(scope_key, run_id,
    CASE WHEN json_valid(payload_json) THEN json_extract(payload_json,'$.async_id') END)
    WHERE layer='async_causality';
CREATE INDEX IF NOT EXISTS storage_blobs_epoch ON blobs(epoch_ms) WHERE pinned=0;
CREATE INDEX IF NOT EXISTS storage_runs_epoch ON runs(epoch_ms) WHERE pinned=0;
CREATE INDEX IF NOT EXISTS storage_jobs_epoch ON observe_jobs(started_epoch_ms);";

// Bodies share the blobs table and inherit its pinning policy. Order by the
// original collection time across tables and use stable tie-breakers.
const OLDEST_UNPINNED: &str = "
SELECT kind, id, scope_key, item_id FROM (
    SELECT 'blob' AS kind, rowid AS id, scope_key, blob_id AS item_id, epoch_ms
    FROM (SELECT rowid, scope_key, blob_id, epoch_ms FROM blobs WHERE pinned=0
          ORDER BY epoch_ms, rowid LIMIT 32)
    UNION ALL
    SELECT 'run', rowid, scope_key, run_id, epoch_ms
    FROM (SELECT rowid, scope_key, run_id, epoch_ms FROM runs WHERE pinned=0
          ORDER BY epoch_ms, rowid LIMIT 32)
    UNION ALL
    SELECT 'job', rowid, scope_key, job_id, started_epoch_ms
    FROM (SELECT rowid, scope_key, job_id, started_epoch_ms FROM observe_jobs
          ORDER BY started_epoch_ms, rowid LIMIT 32)
) ORDER BY epoch_ms, kind, id LIMIT 32";

fn file_bytes(path: &Path) -> Result<u64, String> {
    match fs::metadata(path) {
        Ok(metadata) => Ok(metadata.len()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(0),
        Err(_) => Err("Research SQLite file size unavailable.".into()),
    }
}

fn checkpoint(conn: &Connection) -> Result<(), String> {
    let busy: bool = conn
        .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0))
        .map_err(db_error)?;
    if busy {
        return Err("Research SQLite checkpoint is busy.".into());
    }
    Ok(())
}

fn page_usage(conn: &Connection) -> Result<(u64, u64), String> {
    conn.query_row(
        "SELECT (page_count-freelist_count)*page_size, freelist_count
         FROM pragma_page_count(), pragma_freelist_count(), pragma_page_size()",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .map_err(db_error)
}

impl ZeusResearchDb {
    pub fn with_max_db_bytes(mut self, max_bytes: u64) -> Self {
        self.max_db_bytes = max_bytes;
        self
    }

    fn storage_file_bytes(&self) -> Result<(u64, u64), String> {
        let Some(path) = &self.path else {
            return Ok((0, 0));
        };
        let mut wal = path.as_os_str().to_owned();
        wal.push("-wal");
        Ok((file_bytes(path)?, file_bytes(Path::new(&wal))?))
    }

    fn total_storage_bytes(&self) -> Result<u64, String> {
        let (db, wal) = self.storage_file_bytes()?;
        Ok(db.saturating_add(wal))
    }

    pub fn storage_stats(&self) -> Result<Value, String> {
        let conn = self.connection()?;
        let (db_bytes, wal_bytes) = self.storage_file_bytes()?;
        conn.query_row(
            "SELECT (SELECT count(*) FROM runs),
                    (SELECT count(*) FROM blobs WHERE kind!='captured_body'),
                    (SELECT count(*) FROM blobs WHERE kind='captured_body'),
                    (SELECT count(*) FROM observe_jobs),
                    (SELECT count(*) FROM runs WHERE pinned=1) +
                    (SELECT count(*) FROM blobs WHERE pinned=1)",
            [],
            |row| {
                Ok(json!({
                    "db_bytes": db_bytes,
                    "wal_bytes": wal_bytes,
                    "total_bytes": db_bytes.saturating_add(wal_bytes),
                    "max_db_bytes": self.max_db_bytes,
                    "run_count": row.get::<_, u64>(0)?,
                    "blob_count": row.get::<_, u64>(1)?,
                    "body_count": row.get::<_, u64>(2)?,
                    "job_count": row.get::<_, u64>(3)?,
                    "pinned_count": row.get::<_, u64>(4)?,
                }))
            },
        )
        .map_err(db_error)
    }

    pub(super) fn enforce_storage_budget(&self, conn: &mut Connection) -> Result<(), String> {
        if self.total_storage_bytes()? <= self.max_db_bytes {
            return Ok(());
        }
        let target = self.max_db_bytes - self.max_db_bytes.div_ceil(10);
        // Checkpoint first so duplicate WAL pages do not cause unnecessary eviction.
        checkpoint(conn)?;
        if self.total_storage_bytes()? < target {
            return Ok(());
        }
        let mut deleted = false;
        while page_usage(conn)?.0 >= target {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(db_error)?;
            let candidates = {
                let mut stmt = tx.prepare(OLDEST_UNPINNED).map_err(db_error)?;
                let rows = stmt
                    .query_map([], |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, i64>(1)?,
                            row.get::<_, String>(2)?,
                            row.get::<_, String>(3)?,
                        ))
                    })
                    .map_err(db_error)?;
                rows.collect::<rusqlite::Result<Vec<_>>>()
                    .map_err(db_error)?
            };
            if candidates.is_empty() {
                break;
            }
            for (kind, id, scope, item) in candidates {
                let delete = match kind.as_str() {
                    "blob" => "DELETE FROM blobs WHERE rowid=?1",
                    "run" => "DELETE FROM runs WHERE rowid=?1",
                    _ => "DELETE FROM observe_jobs WHERE rowid=?1",
                };
                if kind != "blob" {
                    tx.execute(
                        "DELETE FROM events WHERE scope_key=?1 AND run_id=?2
                         AND (layer='jobs' OR (?3 AND layer='async_causality'))=?3",
                        params![scope, item, kind == "job"],
                    )
                    .map_err(db_error)?;
                }
                if kind == "run" {
                    tx.execute(
                        "DELETE FROM unresolved_references WHERE scope_key=?1 AND run_id=?2",
                        params![scope, item],
                    )
                    .map_err(db_error)?;
                    tx.execute(
                        "DELETE FROM async_loss_records WHERE scope_key=?1 AND run_id=?2",
                        params![scope, item],
                    )
                    .map_err(db_error)?;
                }
                tx.execute(delete, [id]).map_err(db_error)?;
                if page_usage(&tx)?.0 < target {
                    break;
                }
            }
            tx.commit().map_err(db_error)?;
            checkpoint(conn)?;
            deleted = true;
        }
        // DELETE frees pages for reuse. Compact once per rotation to return
        // those pages to the filesystem, including on legacy databases.
        if deleted || page_usage(conn)?.1 > 0 {
            conn.execute_batch("VACUUM").map_err(db_error)?;
            checkpoint(conn)?;
        }
        Ok(())
    }

    pub fn clear_all_research_data(&self) -> Result<Value, String> {
        let mut conn = self.connection()?;
        let mut pending = self
            .pending
            .lock()
            .map_err(|_| "Research write queue unavailable.")?;
        let before = self.total_storage_bytes()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error)?;
        tx.execute_batch("PRAGMA defer_foreign_keys=ON")
            .map_err(db_error)?;
        // This database is dedicated to research. Include optional schema
        // tables while preserving views and SQLite's internal tables.
        let tables = {
            let mut stmt = tx
                .prepare(
                    "SELECT name FROM pragma_table_list WHERE schema='main'
                          AND type IN ('table','virtual') AND name NOT GLOB 'sqlite_*'",
                )
                .map_err(db_error)?;
            let names = stmt
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(db_error)?;
            names
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(db_error)?
        };
        for table in tables {
            let table = table.replace('"', "\"\"");
            tx.execute(&format!("DELETE FROM main.\"{table}\""), [])
                .map_err(db_error)?;
        }
        tx.commit().map_err(db_error)?;
        // Writes queued before this clear must never repopulate the database.
        *pending = Default::default();
        if self.is_durable() {
            checkpoint(&conn)?;
        }
        conn.execute_batch("VACUUM").map_err(db_error)?;
        if self.is_durable() {
            checkpoint(&conn)?;
        }
        let remaining = self.total_storage_bytes()?;
        Ok(json!({
            "ok": true,
            "freed_bytes": before.saturating_sub(remaining),
            "remaining_bytes": remaining,
        }))
    }
}
