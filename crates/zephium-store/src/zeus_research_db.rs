//! Scoped research evidence for the desktop Native QA tools.

mod bundle;
mod durable;
mod graph;
mod research;
mod sql;
mod storage;

pub use durable::ObserveJob;
use durable::{checksum, PendingWrites};
pub use graph::{DivergenceFilter, MAX_DIVERGENCE_SUB_KINDS, MAX_SEMANTIC_EVENTS};
pub use research::{EVIDENCE_KINDS, EVIDENCE_STANCES, HYPOTHESIS_STATUSES};

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use zephium_core::time::json_u64_ms;

pub const DEFAULT_MAX_DB_BYTES: u64 = 15 * 1024 * 1024 * 1024;

const BASE_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS runs (
    run_id TEXT NOT NULL, scope_key TEXT NOT NULL, kind TEXT NOT NULL,
    epoch_ms INTEGER NOT NULL, nav_id TEXT, parent_run_id TEXT, tab_id TEXT,
    navigation_kind TEXT, page_session_id TEXT, degraded INTEGER NOT NULL DEFAULT 0,
    build_id TEXT, git_commit TEXT,
    initial_visibility TEXT, visibility_confounded INTEGER NOT NULL DEFAULT 0,
    summary_json TEXT NOT NULL CHECK(json_valid(summary_json)), detail_bytes INTEGER NOT NULL,
    PRIMARY KEY(scope_key, run_id)
) STRICT;
CREATE TABLE IF NOT EXISTS events (
    id INTEGER PRIMARY KEY AUTOINCREMENT, scope_key TEXT NOT NULL, run_id TEXT,
    event_id TEXT, parent_event_id TEXT, layer TEXT NOT NULL, sub_kind TEXT,
    epoch_ms INTEGER NOT NULL, nav_id TEXT, request_id TEXT, tab_id TEXT,
    context_id TEXT, media_session_id TEXT, evidence_kind TEXT,
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json))
) STRICT;
CREATE TABLE IF NOT EXISTS blobs (
    blob_id TEXT NOT NULL, scope_key TEXT NOT NULL, kind TEXT NOT NULL, mime TEXT,
    encoding TEXT, byte_len INTEGER NOT NULL CHECK(byte_len = length(content)),
    epoch_ms INTEGER NOT NULL, nav_id TEXT, request_id TEXT,
    meta_json TEXT NOT NULL CHECK(json_valid(meta_json)), content BLOB NOT NULL,
    PRIMARY KEY(scope_key, blob_id)
) STRICT;
CREATE TABLE IF NOT EXISTS snapshots (
    snapshot_id TEXT NOT NULL, scope_key TEXT NOT NULL, label TEXT,
    epoch_ms INTEGER NOT NULL, nav_id TEXT, tab_id TEXT,
    state_json TEXT NOT NULL CHECK(json_valid(state_json)),
    PRIMARY KEY(scope_key, snapshot_id)
) STRICT;
CREATE TABLE IF NOT EXISTS saved_queries (
    name TEXT NOT NULL, scope_key TEXT NOT NULL, sql_text TEXT NOT NULL,
    description TEXT, updated_epoch_ms INTEGER NOT NULL, PRIMARY KEY(scope_key, name)
) STRICT;
CREATE INDEX IF NOT EXISTS runs_epoch ON runs(scope_key, epoch_ms);
CREATE INDEX IF NOT EXISTS runs_nav ON runs(scope_key, nav_id);
CREATE INDEX IF NOT EXISTS events_epoch ON events(scope_key, epoch_ms);
CREATE INDEX IF NOT EXISTS events_nav ON events(scope_key, nav_id);
CREATE INDEX IF NOT EXISTS events_request ON events(scope_key, request_id);
CREATE INDEX IF NOT EXISTS events_run ON events(scope_key, run_id);
CREATE INDEX IF NOT EXISTS events_event ON events(scope_key, event_id);
CREATE INDEX IF NOT EXISTS blobs_epoch ON blobs(scope_key, epoch_ms);
CREATE INDEX IF NOT EXISTS blobs_nav ON blobs(scope_key, nav_id);
CREATE INDEX IF NOT EXISTS blobs_request ON blobs(scope_key, request_id);
CREATE INDEX IF NOT EXISTS snapshots_epoch ON snapshots(scope_key, epoch_ms);
CREATE INDEX IF NOT EXISTS snapshots_nav ON snapshots(scope_key, nav_id);
CREATE INDEX IF NOT EXISTS queries_epoch ON saved_queries(scope_key, updated_epoch_ms);
";

const SCHEMA: &[&str] = &[BASE_SCHEMA, CALLER_STACK_SCHEMA, ASYNC_EVIDENCE_SCHEMA];

// Applied to both new databases and existing version-1 databases.
const CALLER_STACK_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS caller_stacks (
    stack_hash TEXT NOT NULL,
    scope_key TEXT NOT NULL,
    frames_json TEXT NOT NULL CHECK(json_valid(frames_json)),
    frame_count INTEGER NOT NULL,
    created_epoch_ms INTEGER NOT NULL,
    PRIMARY KEY(scope_key, stack_hash)
) STRICT;
CREATE INDEX IF NOT EXISTS caller_stacks_epoch ON caller_stacks(scope_key, created_epoch_ms);
";

const ASYNC_EVIDENCE_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS unresolved_references (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    scope_key TEXT NOT NULL,
    run_id TEXT,
    kind TEXT NOT NULL,
    reference_id TEXT NOT NULL,
    category TEXT NOT NULL,
    reason TEXT NOT NULL,
    child_event_id TEXT,
    nav_id TEXT,
    attempts INTEGER NOT NULL DEFAULT 0,
    resolved INTEGER NOT NULL DEFAULT 0,
    epoch_ms INTEGER NOT NULL,
    detail_json TEXT NOT NULL CHECK(json_valid(detail_json))
) STRICT;
CREATE INDEX IF NOT EXISTS unresolved_refs_scope ON unresolved_references(scope_key, run_id, resolved);
CREATE TABLE IF NOT EXISTS async_loss_records (
    scope_key TEXT NOT NULL,
    run_id TEXT NOT NULL,
    category TEXT NOT NULL,
    epoch_ms INTEGER NOT NULL,
    detail_json TEXT NOT NULL CHECK(json_valid(detail_json)),
    PRIMARY KEY(scope_key, run_id, category)
) STRICT;
";

pub struct ZeusResearchDb {
    conn: Mutex<Connection>,
    path: Option<PathBuf>,
    pending: Mutex<PendingWrites>,
    max_db_bytes: u64,
}

fn db_error(error: rusqlite::Error) -> String {
    // Avoid returning SQL or database values embedded in driver errors.
    match error {
        rusqlite::Error::SqliteFailure(code, _) => format!("Research SQLite error: {code}"),
        _ => "Research SQLite operation failed.".into(),
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| {
            i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
        })
}

fn event_epoch_ms(event: &Value) -> Option<i64> {
    json_u64_ms(event.get("event_epoch_ms").unwrap_or(&event["epoch_ms"]))
        .and_then(|epoch| i64::try_from(epoch).ok())
}

fn read_text_json(row: &Row<'_>, index: usize) -> rusqlite::Result<Value> {
    let raw: String = row.get(index)?;
    serde_json::from_str(&raw).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(
            index,
            rusqlite::types::Type::Text,
            Box::new(error),
        )
    })
}

/// Unknown identities remain null and cannot establish a mismatch.
pub fn build_comparison(left: Option<&str>, right: Option<&str>) -> Value {
    json!({
        "left_build_id": left,
        "right_build_id": right,
        "build_mismatch": left.zip(right).is_some_and(|(left, right)| left != right)
    })
}

fn page_limit(limit: usize) -> usize {
    if limit == 0 {
        100
    } else {
        limit.min(500)
    }
}

fn offset_i64(offset: usize) -> i64 {
    i64::try_from(offset).unwrap_or(i64::MAX)
}

fn page(rows: &mut Vec<Value>, key: &str, limit: usize, offset: usize) -> Value {
    let has_more = rows.len() > limit;
    rows.truncate(limit);
    json!({"ok":true, (key):rows, "returned": rows.len(), "offset":offset, "has_more":has_more})
}

fn select_rows<P, F, T>(conn: &Connection, sql: &str, params: P, row: F) -> Result<Vec<T>, String>
where
    P: rusqlite::Params,
    F: FnMut(&Row<'_>) -> rusqlite::Result<T>,
{
    let mut stmt = conn.prepare(sql).map_err(db_error)?;
    let rows = stmt.query_map(params, row).map_err(db_error)?;
    rows.collect::<rusqlite::Result<Vec<_>>>().map_err(db_error)
}

fn persist_caller_stack_in_tx(
    tx: &rusqlite::Transaction<'_>,
    scope_key: &str,
    epoch_ms: i64,
    event: &mut Value,
) -> rusqlite::Result<Option<String>> {
    let Some(frames) = event.get("caller_stack").and_then(Value::as_array) else {
        return Ok(None);
    };
    if frames.is_empty() {
        return Ok(None);
    }
    let mut canonical = Value::Array(frames.clone());
    canonical.sort_all_objects();
    let frames_json = canonical.to_string();
    let hash = format!("{:x}", Sha256::digest(frames_json.as_bytes()));
    tx.prepare_cached(
        "INSERT OR IGNORE INTO caller_stacks
         (stack_hash, scope_key, frames_json, frame_count, created_epoch_ms)
         VALUES (?1,?2,?3,?4,?5)",
    )?
    .execute(params![
        hash,
        scope_key,
        frames_json,
        frames.len(),
        epoch_ms
    ])?;
    event["caller_stack_hash"] = json!(hash);
    Ok(Some(hash))
}

fn read_caller_stack(
    conn: &Connection,
    scope_key: &str,
    stack_hash: &str,
) -> rusqlite::Result<Option<Value>> {
    conn.prepare_cached(
        "SELECT frame_count, frames_json FROM caller_stacks
         WHERE scope_key=?1 AND stack_hash=?2",
    )?
    .query_row(params![scope_key, stack_hash], |row| {
        Ok(json!({
            "stack_hash": stack_hash,
            "frame_count": row.get::<_, i64>(0)?,
            "frames": read_text_json(row, 1)?
        }))
    })
    .optional()
}

fn insert_capture_events(
    tx: &rusqlite::Transaction<'_>,
    scope_key: &str,
    run_id: &str,
    nav_id: Option<&str>,
    tab_id: Option<&str>,
    epoch_ms: i64,
    expanded_events: &[Value],
) -> rusqlite::Result<()> {
    insert_events(
        tx,
        scope_key,
        Some(run_id),
        nav_id,
        tab_id,
        epoch_ms,
        expanded_events,
    )
}

fn insert_events(
    tx: &rusqlite::Transaction<'_>,
    scope_key: &str,
    run_id: Option<&str>,
    nav_id: Option<&str>,
    tab_id: Option<&str>,
    epoch_ms: i64,
    expanded_events: &[Value],
) -> rusqlite::Result<()> {
    let mut insert = tx.prepare(
        "INSERT INTO events
        (scope_key, run_id, event_id, parent_event_id, layer, sub_kind, epoch_ms, nav_id,
         request_id, tab_id, context_id, media_session_id, evidence_kind, payload_json,
         event_epoch_ms, collected_epoch_ms)
        VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)",
    )?;
    for mut event in expanded_events.iter().cloned() {
        let occurrence = event_epoch_ms(&event);
        let collected = json_u64_ms(&event["collected_epoch_ms"])
            .and_then(|value| i64::try_from(value).ok())
            .unwrap_or(epoch_ms);
        let stored_epoch = occurrence.unwrap_or(epoch_ms);
        persist_caller_stack_in_tx(tx, scope_key, stored_epoch, &mut event)?;
        let string = |key: &str| event.get(key).and_then(Value::as_str);
        let id = |key: &str| {
            event.get(key).and_then(|value| match value {
                Value::String(s) => Some(s.clone()),
                Value::Number(n) => Some(n.to_string()),
                _ => None,
            })
        };
        insert.execute(params![
            scope_key,
            run_id,
            id("event_id"),
            id("parent_event_id"),
            string("layer").unwrap_or("unknown"),
            string("sub_kind").or_else(|| string("kind")),
            stored_epoch,
            string("nav_id").or(nav_id),
            string("request_id"),
            string("tab_id").or(tab_id),
            string("context_id"),
            string("media_session_id"),
            string("evidence_kind"),
            event.to_string(),
            occurrence,
            collected
        ])?;
    }
    Ok(())
}

impl ZeusResearchDb {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, String> {
        let path = path.as_ref();
        let conn = Connection::open(path).map_err(db_error)?;
        Self::initialize(conn, Some(path.to_path_buf()))
    }

    pub fn open_in_memory() -> Result<Self, String> {
        Self::initialize(Connection::open_in_memory().map_err(db_error)?, None)
    }

    pub fn is_durable(&self) -> bool {
        self.path.is_some()
    }

    fn initialize(mut conn: Connection, path: Option<PathBuf>) -> Result<Self, String> {
        conn.busy_timeout(Duration::from_millis(5000))
            .map_err(db_error)?;
        if path.is_some() {
            let mode: String = conn
                .query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))
                .map_err(db_error)?;
            if !mode.eq_ignore_ascii_case("wal") {
                return Err("Research SQLite could not enable WAL.".into());
            }
        }
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(db_error)?;
        let version: i64 = tx
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .map_err(db_error)?;
        match version {
            0 => {
                for sql in SCHEMA {
                    tx.execute_batch(sql).map_err(db_error)?;
                }
                tx.pragma_update(None, "user_version", 1)
                    .map_err(db_error)?;
            }
            1 => {
                tx.execute_batch(CALLER_STACK_SCHEMA).map_err(db_error)?;
                tx.execute_batch(ASYNC_EVIDENCE_SCHEMA).map_err(db_error)?;
            }
            _ => return Err("Unsupported research SQLite schema version.".into()),
        }
        let columns = {
            let mut stmt = tx.prepare("PRAGMA table_info(events)").map_err(db_error)?;
            let names = stmt
                .query_map([], |row| row.get::<_, String>(1))
                .map_err(db_error)?;
            names
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(db_error)?
        };
        if !columns.iter().any(|name| name == "collected_epoch_ms") {
            tx.execute_batch(
                "ALTER TABLE events ADD COLUMN collected_epoch_ms INTEGER;
                 UPDATE events SET collected_epoch_ms = (
                    SELECT runs.epoch_ms FROM runs
                    WHERE runs.scope_key = events.scope_key AND runs.run_id = events.run_id
                 );",
            )
            .map_err(db_error)?;
        }
        if !columns.iter().any(|name| name == "event_epoch_ms") {
            // Legacy expanded rows used the run time as a fallback. Equality
            // with that time leaves occurrence indistinguishable from collection.
            tx.execute_batch(
                "ALTER TABLE events ADD COLUMN event_epoch_ms INTEGER;
                 UPDATE events SET event_epoch_ms = epoch_ms
                 WHERE (run_id IS NULL AND epoch_ms >= 0) OR
                    (collected_epoch_ms IS NOT NULL AND epoch_ms >= 0 AND epoch_ms != collected_epoch_ms);",
            )
            .map_err(db_error)?;
        }
        for (name, alter) in [
            ("build_id", "ALTER TABLE runs ADD COLUMN build_id TEXT"),
            ("git_commit", "ALTER TABLE runs ADD COLUMN git_commit TEXT"),
            (
                "initial_visibility",
                "ALTER TABLE runs ADD COLUMN initial_visibility TEXT",
            ),
            (
                "visibility_confounded",
                "ALTER TABLE runs ADD COLUMN visibility_confounded INTEGER NOT NULL DEFAULT 0",
            ),
        ] {
            let exists: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM pragma_table_info('runs') WHERE name = ?1)",
                    [name],
                    |row| row.get(0),
                )
                .map_err(db_error)?;
            if !exists {
                tx.execute_batch(alter).map_err(db_error)?;
            }
        }
        durable::migrate(&tx).map_err(db_error)?;
        tx.execute_batch(research::SCHEMA).map_err(db_error)?;
        tx.execute_batch(storage::INDEXES).map_err(db_error)?;
        tx.commit().map_err(db_error)?;
        conn.busy_timeout(Duration::from_millis(50))
            .map_err(db_error)?;
        Ok(Self {
            conn: Mutex::new(conn),
            path,
            pending: Mutex::default(),
            max_db_bytes: DEFAULT_MAX_DB_BYTES,
        })
    }

    pub fn is_persistent(&self) -> bool {
        self.path.is_some()
    }

    fn connection(&self) -> Result<MutexGuard<'_, Connection>, String> {
        self.conn
            .lock()
            .map_err(|_| "Research SQLite connection unavailable.".into())
    }

    pub fn upsert_caller_stacks(
        &self,
        scope_key: &str,
        stacks: &[Value],
        epoch_ms: i64,
    ) -> Result<usize, String> {
        let mut conn = self.connection()?;
        let tx = conn.transaction().map_err(db_error)?;
        let result =
            Self::upsert_caller_stacks_in_tx(&tx, scope_key, stacks, epoch_ms).map_err(db_error)?;
        tx.commit().map_err(db_error)?;
        Ok(result)
    }

    fn upsert_caller_stacks_in_tx(
        tx: &rusqlite::Transaction<'_>,
        scope_key: &str,
        stacks: &[Value],
        epoch_ms: i64,
    ) -> Result<usize, rusqlite::Error> {
        let inserted = {
            let mut stmt = tx.prepare_cached(
                "INSERT OR IGNORE INTO caller_stacks
                 (stack_hash, scope_key, frames_json, frame_count, created_epoch_ms)
                 VALUES (?1,?2,?3,?4,?5)",
            )?;
            let mut inserted = 0;
            for stack in stacks {
                let (Some(hash), Some(frames)) = (
                    stack["stack_hash"].as_str().filter(|hash| !hash.is_empty()),
                    stack["frames"].as_array(),
                ) else {
                    continue;
                };
                if stack["frame_count"].as_u64() != Some(frames.len() as u64) {
                    continue;
                }
                inserted += stmt.execute(params![
                    hash,
                    scope_key,
                    stack["frames"].to_string(),
                    frames.len(),
                    epoch_ms
                ])?;
            }
            inserted
        };
        Ok(inserted)
    }

    pub fn record_unresolved_references(
        &self,
        scope_key: &str,
        run_id: Option<&str>,
        refs: &[Value],
        epoch_ms: i64,
    ) -> Result<usize, String> {
        let mut conn = self.connection()?;
        let tx = conn.transaction().map_err(db_error)?;
        let result =
            Self::record_unresolved_references_in_tx(&tx, scope_key, run_id, refs, epoch_ms)
                .map_err(db_error)?;
        tx.commit().map_err(db_error)?;
        Ok(result)
    }

    fn record_unresolved_references_in_tx(
        tx: &rusqlite::Transaction<'_>,
        scope_key: &str,
        run_id: Option<&str>,
        refs: &[Value],
        epoch_ms: i64,
    ) -> Result<usize, rusqlite::Error> {
        let inserted = {
            let mut stmt = tx.prepare_cached(
                "INSERT INTO unresolved_references
                 (scope_key,run_id,kind,reference_id,category,reason,child_event_id,
                  nav_id,attempts,resolved,epoch_ms,detail_json)
                 SELECT ?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12
                 WHERE NOT EXISTS (
                     SELECT 1 FROM unresolved_references
                     WHERE scope_key=?1 AND run_id IS ?2 AND epoch_ms=?11 AND detail_json=?12
                 )",
            )?;
            let mut inserted = 0;
            for row in refs {
                let (Some(kind), Some(id), Some(category), Some(reason)) = (
                    row["kind"].as_str(),
                    row["reference_id"].as_str(),
                    row["category"].as_str(),
                    row["reason"].as_str(),
                ) else {
                    continue;
                };
                inserted += stmt.execute(params![
                    scope_key,
                    run_id,
                    kind,
                    id,
                    category,
                    reason,
                    row["child_event_id"].as_str(),
                    row["nav_id"].as_str(),
                    row["attempts"].as_i64().unwrap_or(0).max(0),
                    row["resolved"].as_bool().unwrap_or(false),
                    epoch_ms,
                    row.to_string()
                ])?;
            }
            inserted
        };
        Ok(inserted)
    }

    pub fn list_unresolved_references(
        &self,
        scope_key: &str,
        run_id: Option<&str>,
        only_unresolved: bool,
        limit: usize,
    ) -> Result<Vec<Value>, String> {
        let conn = self.connection()?;
        select_rows(
            &conn,
            "SELECT id,run_id,kind,reference_id,category,reason,child_event_id,nav_id,
                    attempts,resolved,epoch_ms,detail_json
             FROM unresolved_references
             WHERE scope_key=?1 AND (?2 IS NULL OR run_id=?2) AND (NOT ?3 OR resolved=0)
             ORDER BY id DESC LIMIT ?4",
            params![
                scope_key,
                run_id,
                only_unresolved,
                i64::try_from(limit).unwrap_or(i64::MAX)
            ],
            |row| {
                Ok(json!({
                    "id":row.get::<_, i64>(0)?, "run_id":row.get::<_, Option<String>>(1)?,
                    "kind":row.get::<_, String>(2)?, "reference_id":row.get::<_, String>(3)?,
                    "category":row.get::<_, String>(4)?, "reason":row.get::<_, String>(5)?,
                    "child_event_id":row.get::<_, Option<String>>(6)?, "nav_id":row.get::<_, Option<String>>(7)?,
                    "attempts":row.get::<_, i64>(8)?, "resolved":row.get::<_, bool>(9)?,
                    "epoch_ms":row.get::<_, i64>(10)?, "detail":read_text_json(row, 11)?
                }))
            },
        )
    }

    pub fn record_async_loss(
        &self,
        scope_key: &str,
        run_id: &str,
        causality: &Value,
        epoch_ms: i64,
    ) -> Result<(), String> {
        let mut conn = self.connection()?;
        let tx = conn.transaction().map_err(db_error)?;
        let result = Self::record_async_loss_in_tx(&tx, scope_key, run_id, causality, epoch_ms)
            .map_err(db_error)?;
        tx.commit().map_err(db_error)?;
        Ok(result)
    }

    fn record_async_loss_in_tx(
        tx: &rusqlite::Transaction<'_>,
        scope_key: &str,
        run_id: &str,
        causality: &Value,
        epoch_ms: i64,
    ) -> Result<(), rusqlite::Error> {
        {
            let mut stmt = tx.prepare_cached(
                "INSERT INTO async_loss_records (scope_key,run_id,category,epoch_ms,detail_json)
                 VALUES (?1,?2,?3,?4,?5)
                 ON CONFLICT(scope_key,run_id,category) DO UPDATE SET
                    epoch_ms=excluded.epoch_ms,detail_json=excluded.detail_json",
            )?;
            for category in [
                "impl_loss",
                "cdp_boundary_limits",
                "loss_records",
                "dropped_count",
                "dropped_range",
                "dropped_range_timestamp_source",
                "cdp_segments_dropped",
                "cdp_segments_truncated",
                "omitted_frame_count",
                "unresolved_stack_continuations",
                "unobserved_reasons",
                "native_cap_dropped",
                "truncated",
            ] {
                if let Some(detail) = causality.get(category) {
                    stmt.execute(params![
                        scope_key,
                        run_id,
                        category,
                        epoch_ms,
                        detail.to_string()
                    ])?;
                }
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn upsert_run(
        &self,
        scope_key: &str,
        run_id: &str,
        kind: &str,
        epoch_ms: i64,
        nav_id: Option<&str>,
        parent_run_id: Option<&str>,
        tab_id: Option<&str>,
        summary_json: &str,
        expanded_events: &[Value],
    ) -> Result<(), String> {
        self.upsert_run_with_async_evidence(
            scope_key,
            run_id,
            kind,
            epoch_ms,
            nav_id,
            parent_run_id,
            tab_id,
            summary_json,
            expanded_events,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn upsert_run_with_async_evidence(
        &self,
        scope_key: &str,
        run_id: &str,
        kind: &str,
        epoch_ms: i64,
        nav_id: Option<&str>,
        parent_run_id: Option<&str>,
        tab_id: Option<&str>,
        summary_json: &str,
        expanded_events: &[Value],
        capture: Option<&Value>,
    ) -> Result<(), String> {
        let summary: Value = serde_json::from_str(summary_json)
            .map_err(|_| "Invalid research run JSON.".to_owned())?;
        let (scope, id, kind) = (scope_key.to_owned(), run_id.to_owned(), kind.to_owned());
        let (nav, parent, tab) = (
            nav_id.map(str::to_owned),
            parent_run_id.map(str::to_owned),
            tab_id.map(str::to_owned),
        );
        let raw = summary_json.to_owned();
        let events = expanded_events.to_vec();
        let capture = capture.map(|payload| {
            json!({
                "caller_stacks":payload["caller_stacks"],
                "media_pipeline":{"caller_stacks":payload["media_pipeline"]["caller_stacks"]},
                "async_causality":payload["async_causality"]
            })
        });
        self.write(scope, move |conn, scope_key| {
            let (run_id, summary_json, expanded_events) = (&id, &raw, &events);
            let (nav_id, parent_run_id, tab_id) = (nav.as_deref(), parent.as_deref(), tab.as_deref());
            let details = summary.get("summary").unwrap_or(&summary);
            let initial_visibility = summary["initial_visibility"]
                .as_str()
                .or_else(|| summary["document_visibility"].as_str())
                .or_else(|| summary["timeline"]["initial_visibility"].as_str())
                .or_else(|| summary["startup_timeline"]["initial_visibility"].as_str())
                .or_else(|| summary["summary"]["initial_visibility"].as_str())
                .or_else(|| summary["summary"]["document_visibility"].as_str());
            let visibility_confounded = i64::from(
                summary["visibility_confounded"]
                    .as_bool()
                    .or_else(|| summary["summary"]["visibility_confounded"].as_bool())
                    .unwrap_or(false),
            );
            let tx = conn.transaction()?;
            tx.execute(
                "INSERT INTO runs
                (scope_key, run_id, kind, epoch_ms, nav_id, parent_run_id, tab_id, navigation_kind,
                 page_session_id, degraded, summary_json, detail_bytes, build_id, git_commit,
                 initial_visibility, visibility_confounded, checksum)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)
                 ON CONFLICT(scope_key,run_id) DO UPDATE SET kind=excluded.kind,epoch_ms=excluded.epoch_ms,
                 nav_id=excluded.nav_id,parent_run_id=excluded.parent_run_id,tab_id=excluded.tab_id,
                 navigation_kind=excluded.navigation_kind,page_session_id=excluded.page_session_id,
                 degraded=excluded.degraded,summary_json=excluded.summary_json,detail_bytes=excluded.detail_bytes,
                 build_id=excluded.build_id,git_commit=excluded.git_commit,
                 initial_visibility=excluded.initial_visibility,
                 visibility_confounded=excluded.visibility_confounded,checksum=excluded.checksum",
                params![
                    scope_key,
                    run_id,
                    kind,
                    epoch_ms,
                    nav_id,
                    parent_run_id,
                    tab_id,
                    details["navigation_kind"].as_str(),
                    details["page_session_id"].as_str(),
                    details["degraded"].as_bool().unwrap_or(false),
                    summary_json,
                    summary["summary_bytes"]
                        .as_u64()
                        .unwrap_or(summary_json.len() as u64),
                    summary["build_id"].as_str(),
                    summary["git_commit"].as_str(),
                    initial_visibility,
                    visibility_confounded,
                    checksum(summary_json.as_bytes())
                ],
            )?;
            tx.execute(
                "DELETE FROM events WHERE scope_key=?1 AND run_id=?2 AND layer!='jobs'",
                params![scope_key, run_id],
            )?;
            if let Some(capture) = &capture {
                for stacks in [&capture["caller_stacks"], &capture["media_pipeline"]["caller_stacks"]]
                    .into_iter().filter_map(Value::as_array)
                {
                    Self::upsert_caller_stacks_in_tx(&tx, scope_key, stacks, epoch_ms)?;
                }
                let causality = &capture["async_causality"];
                if let Some(refs) = causality["unresolved_references"].as_array() {
                    Self::record_unresolved_references_in_tx(&tx, scope_key, Some(run_id), refs, epoch_ms)?;
                }
                if causality.is_object() {
                    Self::record_async_loss_in_tx(&tx, scope_key, run_id, causality, epoch_ms)?;
                }
            }
            insert_capture_events(&tx, scope_key, run_id, nav_id, tab_id, epoch_ms, expanded_events)?;
            Ok(tx.commit()?)
        })
    }

    /// Append events in independently committed chunks.
    /// If a chunk fails, earlier chunks stay committed.
    pub fn append_events_chunked(
        &self,
        scope_key: &str,
        run_id: Option<&str>,
        events: &[Value],
        chunk_size: usize,
    ) -> Result<usize, String> {
        if events.is_empty() {
            return Ok(0);
        }
        let mut conn = self.connection()?;
        let epoch_ms = now_ms();
        let mut committed = 0;
        for chunk in events.chunks(chunk_size.clamp(1, 1024)) {
            let mut write_chunk = || {
                let tx = conn.transaction()?;
                insert_events(&tx, scope_key, run_id, None, None, epoch_ms, chunk)?;
                tx.commit()
            };
            write_chunk().map_err(|error| {
                format!(
                    "Research event append stopped after {committed} committed rows. {}",
                    db_error(error)
                )
            })?;
            committed += chunk.len();
        }
        self.enforce_storage_budget(&mut conn).map_err(|error| {
            format!("Research append committed {committed} rows; storage rotation failed. {error}")
        })?;
        Ok(committed)
    }

    pub fn get_caller_stack(
        &self,
        scope_key: &str,
        stack_hash: &str,
    ) -> Result<Option<Value>, String> {
        let conn = self.connection()?;
        read_caller_stack(&conn, scope_key, stack_hash).map_err(db_error)
    }

    /// Append a research event independently of a retained run summary.
    pub fn append_event(
        &self,
        scope_key: &str,
        run_id: Option<&str>,
        event: &Value,
    ) -> Result<(), String> {
        let layer = event["layer"]
            .as_str()
            .ok_or("Missing research event layer.")?;
        let occurrence = event_epoch_ms(event);
        let collected =
            json_u64_ms(&event["collected_epoch_ms"]).and_then(|epoch| i64::try_from(epoch).ok());
        let epoch_ms = occurrence
            .or(collected)
            .ok_or("Missing research event timestamp.")?;
        let layer = layer.to_owned();
        let event = event.clone();
        let run_id = run_id.map(str::to_owned);
        let collected = collected.unwrap_or_else(now_ms);
        self.write(scope_key.to_owned(), move |conn, scope_key| {
                conn.execute(
                    "INSERT INTO events
                     (scope_key,run_id,layer,sub_kind,epoch_ms,tab_id,nav_id,request_id,payload_json,
                      event_epoch_ms,collected_epoch_ms)
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
                    params![
                        scope_key,
                        run_id,
                        layer,
                        event["sub_kind"].as_str(),
                        epoch_ms,
                        event["tab_id"].as_str(),
                        event["nav_id"].as_str(),
                        event["request_id"].as_str(),
                        event.to_string(),
                        occurrence,
                        collected
                    ],
                )?;
                Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn list_captured_bodies_filtered(
        &self,
        scope: &str,
        query: Option<&str>,
        nav_id: Option<&str>,
        run_id: Option<&str>,
        run_nav_id: Option<&str>,
        limit: usize,
        offset: usize,
        ring: &[Value],
    ) -> Result<Value, String> {
        if nav_id.is_none() && run_id.is_none() {
            return self.list_captured_bodies(scope, query, limit, offset, ring);
        }

        let conn = self.connection()?;
        let ring = json!(ring).to_string();
        let persisted_nav = if nav_id.is_some() {
            "AND nav_id=?4"
        } else {
            ""
        };
        let source = format!(
            "WITH bodies(id,epoch,meta,nav) AS (
                SELECT blob_id,epoch_ms,json_set(meta_json,'$.storage_status','persisted_in_db'),nav_id
                FROM blobs WHERE scope_key=?1 AND kind='captured_body' {persisted_nav}
                UNION ALL
                SELECT json_extract(value,'$.body_id'),json_extract(value,'$.epoch_ms'),
                    json_set(value,'$.storage_status','in_memory'),json_extract(value,'$.nav_id')
                FROM json_each(?3) WHERE NOT EXISTS (SELECT 1 FROM blobs
                    WHERE scope_key=?1 AND blob_id=json_extract(json_each.value,'$.body_id')
                    AND kind='captured_body')
            )"
        );
        let filter = "FROM bodies
            WHERE (?2 IS NULL OR instr(id,?2)>0 OR instr(json_extract(meta,'$.mime_type'),?2)>0
                OR instr(json_extract(meta,'$.url'),?2)>0)
            AND (?4 IS NULL OR nav=?4)
            AND (?5 IS NULL OR (json_type(meta,'$.run_id')='text' AND json_extract(meta,'$.run_id')=?5)
                OR (json_extract(meta,'$.run_id') IS NULL AND nav=?6))";
        let rows = select_rows(
            &conn,
            &format!(
                "{source} SELECT meta, COUNT(*) OVER() AS total_matched, length(CAST(meta AS BLOB))
                 {filter} ORDER BY epoch DESC, id DESC LIMIT ?7 OFFSET ?8"
            ),
            params![
                scope,
                query,
                ring,
                nav_id,
                run_id,
                run_nav_id,
                limit,
                offset_i64(offset)
            ],
            |row| {
                Ok((
                    read_text_json(row, 0)?,
                    row.get::<_, u64>(1)?,
                    row.get::<_, i64>(2)? as usize,
                ))
            },
        )?;
        let total = match rows.first() {
            Some((_, total, _)) => *total,
            None if offset == 0 => 0,
            None => conn
                .query_row(
                    &format!("{source} SELECT count(*) {filter}"),
                    params![scope, query, ring, nav_id, run_id, run_nav_id],
                    |row| row.get(0),
                )
                .map_err(db_error)?,
        };
        let mut bytes = 0;
        let kept = rows
            .iter()
            .take_while(|(_, _, byte_len)| {
                bytes += byte_len + 1;
                bytes <= 384 * 1024
            })
            .count();
        if kept == 0 && !rows.is_empty() {
            return Err("Captured-body metadata exceeds the page byte budget.".into());
        }
        let bodies: Vec<_> = rows.into_iter().take(kept).map(|(meta, _, _)| meta).collect();
        Ok(json!({
            "ok":true,"op":"list","bodies":bodies,"offset":offset,"limit":limit,"total_matched":total,
            "has_more":(offset as u64).saturating_add(bodies.len() as u64)<total
        }))
    }

    pub fn get_run_json(&self, scope_key: &str, run_id: &str) -> Result<Option<String>, String> {
        self.connection()?
            .query_row(
                "SELECT summary_json FROM runs WHERE scope_key=?1 AND run_id=?2",
                params![scope_key, run_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(db_error)
    }

    /// Return the first detach, first playing, and distinct media session count.
    pub fn run_media_summary(
        &self,
        scope_key: &str,
        run_id: &str,
    ) -> Result<(Option<f64>, Option<f64>, Option<usize>), String> {
        self.connection()?
            .query_row(
                "SELECT
                    MIN(CASE WHEN sub_kind IN ('detach', 'detach_src', 'media_detach')
                        THEN event_time END),
                    MIN(CASE WHEN sub_kind IN ('playing', 'first_playing', 'video_playing')
                        THEN event_time END),
                    CASE WHEN COUNT(*) > 0 THEN COUNT(DISTINCT NULLIF(session_id, '')) END
                 FROM (
                    SELECT sub_kind,
                        CASE WHEN json_type(payload_json, '$.t_ms') IN ('integer', 'real')
                            THEN json_extract(payload_json, '$.t_ms') ELSE epoch_ms END AS event_time,
                        COALESCE(media_session_id,
                            CASE WHEN json_type(payload_json, '$.media_session_id') = 'text'
                                THEN json_extract(payload_json, '$.media_session_id') END) AS session_id
                    FROM events WHERE scope_key=?1 AND run_id=?2
                 )",
                params![scope_key, run_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .map_err(db_error)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn list_runs(
        &self,
        scope_key: &str,
        kind: Option<&str>,
        parent_run_id: Option<&str>,
        nav_id: Option<&str>,
        query: Option<&str>,
        limit: usize,
        offset: usize,
    ) -> Result<Value, String> {
        let limit = page_limit(limit);
        let mut conn = self.connection()?;
        let tx = conn.transaction().map_err(db_error)?;
        // The desktop wire format puts details under "summary". Even a bare
        // summary supplied by a store caller must list the authoritative identity.
        const METADATA: &str = "json_set(
            CASE json_type(summary_json)
                WHEN 'object' THEN json_remove(summary_json, '$.summary')
                ELSE '{}' END,
            '$.run_id',run_id,'$.kind',kind,'$.epoch_ms',epoch_ms,
            '$.pinned',json(CASE pinned WHEN 0 THEN 'false' ELSE 'true' END),'$.checksum',checksum)";
        let filter = format!(
            "FROM runs WHERE scope_key=?1
            AND (?2 IS NULL OR kind=?2) AND (?3 IS NULL OR parent_run_id=?3)
            AND (?4 IS NULL OR nav_id=?4)
            AND (?5 IS NULL OR instr({METADATA},?5)>0)"
        );
        let total: u64 = tx
            .query_row(
                &format!("SELECT count(*) {filter}"),
                params![scope_key, kind, parent_run_id, nav_id, query],
                |r| r.get(0),
            )
            .map_err(db_error)?;
        let mut rows = select_rows(
            &tx,
            &format!(
                "SELECT {METADATA} {filter}
                ORDER BY epoch_ms, length(run_id), run_id LIMIT ?6 OFFSET ?7"
            ),
            params![
                scope_key,
                kind,
                parent_run_id,
                nav_id,
                query,
                limit + 1,
                offset_i64(offset)
            ],
            |r| read_text_json(r, 0),
        )?;
        let mut result = page(&mut rows, "runs", limit, offset);
        result["total_matched"] = json!(total);
        Ok(result)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn put_blob(
        &self,
        scope_key: &str,
        kind: &str,
        mime: Option<&str>,
        encoding: Option<&str>,
        nav_id: Option<&str>,
        request_id: Option<&str>,
        meta: &Value,
        bytes: &[u8],
    ) -> Result<Value, String> {
        let blob_id = format!("blob_{}", u128::from(ulid::Ulid::new()));
        let epoch_ms = now_ms();
        self.write_blob(
            scope_key, &blob_id, kind, mime, encoding, epoch_ms, nav_id, request_id, meta, bytes,
        )?;
        Ok(
            json!({"blob_id":blob_id,"kind":kind,"mime":mime,"encoding":encoding,
            "byte_len":bytes.len(),"epoch_ms":epoch_ms}),
        )
    }

    pub fn list_blobs(
        &self,
        scope_key: &str,
        kind: Option<&str>,
        limit: usize,
        offset: usize,
    ) -> Result<Value, String> {
        let limit = page_limit(limit);
        let conn = self.connection()?;
        let mut rows = select_rows(
            &conn,
            "SELECT blob_id,kind,mime,encoding,byte_len,epoch_ms,
            nav_id,request_id,pinned,checksum FROM blobs WHERE scope_key=?1 AND (?2 IS NULL OR kind=?2)
            ORDER BY epoch_ms DESC, blob_id DESC LIMIT ?3 OFFSET ?4",
            params![scope_key, kind, limit + 1, offset_i64(offset)],
            |r| {
                Ok(json!({
                    "blob_id":r.get::<_,String>(0)?, "kind":r.get::<_,String>(1)?,
                    "mime":r.get::<_,Option<String>>(2)?, "encoding":r.get::<_,Option<String>>(3)?,
                    "byte_len":r.get::<_,u64>(4)?, "epoch_ms":r.get::<_,i64>(5)?,
                    "nav_id":r.get::<_,Option<String>>(6)?, "request_id":r.get::<_,Option<String>>(7)?,
                    "pinned":r.get::<_,bool>(8)?, "checksum":r.get::<_,Option<String>>(9)?
                }))
            },
        )?;
        Ok(page(&mut rows, "blobs", limit, offset))
    }

    pub fn get_blob_page(
        &self,
        scope_key: &str,
        blob_id: &str,
        offset: usize,
        limit: usize,
    ) -> Result<Option<Value>, String> {
        let limit = if limit == 0 { 16384 } else { limit.min(65536) };
        self.connection()?
            .query_row(
                "SELECT byte_len,encoding,mime,meta_json,substr(content,?3,?4)
             FROM blobs WHERE scope_key=?1 AND blob_id=?2",
                params![
                    scope_key,
                    blob_id,
                    offset_i64(offset).saturating_add(1),
                    limit
                ],
                |r| {
                    let total: usize = r.get(0)?;
                    let stored_encoding: Option<String> = r.get(1)?;
                    let mime: Option<String> = r.get(2)?;
                    let meta = read_text_json(r, 3)?;
                    let bytes: Vec<u8> = r.get(4)?;
                    let (encoding, content) =
                        page_content(&bytes, stored_encoding.as_deref(), mime.as_deref());
                    let next = offset.saturating_add(bytes.len());
                    Ok(json!({"ok":true, "blob_id":blob_id, "offset":offset,
                    "total_bytes":total, "returned_bytes":bytes.len(), "has_more":next < total,
                    "next_offset":(next < total).then_some(next), "encoding":encoding,
                    "source_encoding":stored_encoding, "mime":mime,"meta":meta,"content":content}))
                },
            )
            .optional()
            .map_err(db_error)
    }

    pub fn save_snapshot(
        &self,
        scope_key: &str,
        label: Option<&str>,
        nav_id: Option<&str>,
        tab_id: Option<&str>,
        state: &Value,
    ) -> Result<Value, String> {
        let snapshot_id = format!("snapshot_{}", u128::from(ulid::Ulid::new()));
        let epoch_ms = now_ms();
        let state = state.to_string();
        let (label, nav_id, tab_id) = (
            label.map(str::to_owned),
            nav_id.map(str::to_owned),
            tab_id.map(str::to_owned),
        );
        self.write(scope_key.to_owned(),move |conn,scope| {
            conn.execute(
                "INSERT INTO snapshots (snapshot_id,scope_key,label,epoch_ms,nav_id,tab_id,state_json)
                 VALUES (?1,?2,?3,?4,?5,?6,?7)",
                params![snapshot_id,scope,label,epoch_ms,nav_id,tab_id,state],
            )?;
            Ok(json!({"snapshot_id":snapshot_id,"label":label,"epoch_ms":epoch_ms,
                "nav_id":nav_id,"tab_id":tab_id,"byte_len":state.len()}))
        })
    }

    pub fn list_snapshots(
        &self,
        scope_key: &str,
        limit: usize,
        offset: usize,
    ) -> Result<Value, String> {
        let limit = page_limit(limit);
        let conn = self.connection()?;
        let mut rows = select_rows(&conn,
            "SELECT snapshot_id,label,epoch_ms,nav_id,tab_id,length(CAST(state_json AS BLOB))
             FROM snapshots WHERE scope_key=?1 ORDER BY epoch_ms DESC,snapshot_id DESC LIMIT ?2 OFFSET ?3",
            params![scope_key,limit+1,offset_i64(offset)], snapshot_meta)?;
        Ok(page(&mut rows, "snapshots", limit, offset))
    }

    pub fn get_snapshot(
        &self,
        scope_key: &str,
        snapshot_id: &str,
    ) -> Result<Option<Value>, String> {
        let conn = self.connection()?;
        read_snapshot(&conn, scope_key, snapshot_id)
    }

    pub fn diff_snapshots(
        &self,
        scope_key: &str,
        left_id: &str,
        right_id: &str,
        json_path: Option<&str>,
    ) -> Result<Option<Value>, String> {
        let mut conn = self.connection()?;
        let tx = conn.transaction().map_err(db_error)?;
        let Some(left) = read_snapshot(&tx, scope_key, left_id)? else {
            return Ok(None);
        };
        let Some(right) = read_snapshot(&tx, scope_key, right_id)? else {
            return Ok(None);
        };
        drop(tx);
        drop(conn);
        let pointer = json_path.unwrap_or("");
        if !pointer.is_empty() && !pointer.starts_with('/') {
            return Err("json_path must be an RFC 6901 JSON pointer.".into());
        }
        let mut rows = Vec::new();
        snapshot_diff(
            pointer,
            left["state"].pointer(pointer),
            right["state"].pointer(pointer),
            &mut rows,
        );
        let truncated = rows.len() > 96;
        rows.truncate(96);
        Ok(Some(
            json!({"ok":true,"left_snapshot_id":left_id,"right_snapshot_id":right_id,
            "rows":rows,"returned":rows.len(),"truncated":truncated}),
        ))
    }

    pub fn save_query(
        &self,
        scope_key: &str,
        name: &str,
        sql: &str,
        description: Option<&str>,
    ) -> Result<Value, String> {
        sql::validate_sql(sql)?;
        if name.trim().is_empty() || name.len() > 128 {
            return Err("Invalid saved research query name.".into());
        }
        let updated = now_ms();
        let (name, sql, description) = (
            name.to_owned(),
            sql.to_owned(),
            description.map(str::to_owned),
        );
        self.write(scope_key.to_owned(), move |conn, scope| {
            let changed = conn.execute(
                "INSERT OR REPLACE INTO saved_queries SELECT ?1,?2,?3,?4,?5 WHERE
                 EXISTS(SELECT 1 FROM saved_queries WHERE name=?1 AND scope_key=?2)
                 OR (SELECT count(*) FROM saved_queries WHERE scope_key=?2) < 64",
                params![name, scope, sql, description, updated],
            )?;
            if changed == 0 {
                return Err("Saved research query limit reached.".into());
            }
            Ok(json!({"ok":true,"name":name,"updated_epoch_ms":updated}))
        })
    }

    pub fn list_queries(&self, scope_key: &str) -> Result<Value, String> {
        let conn = self.connection()?;
        let rows = select_rows(
            &conn,
            "SELECT name,sql_text,description,updated_epoch_ms FROM saved_queries
             WHERE scope_key=?1 ORDER BY name",
            [scope_key],
            |r| {
                Ok(json!({"name":r.get::<_,String>(0)?,
                "sql_text":r.get::<_,String>(1)?, "description":r.get::<_,Option<String>>(2)?,
                "updated_epoch_ms":r.get::<_,i64>(3)?}))
            },
        )?;
        Ok(json!({"ok":true,"queries":rows}))
    }

    pub fn delete_query(&self, scope_key: &str, name: &str) -> Result<Value, String> {
        let name = name.to_owned();
        self.write(scope_key.to_owned(), move |conn, scope| {
            let count = conn.execute(
                "DELETE FROM saved_queries WHERE scope_key=?1 AND name=?2",
                params![scope, name],
            )?;
            Ok(json!({"ok":true,"deleted":count!=0,"name":name}))
        })
    }

    pub fn stats(&self, scope_key: &str) -> Value {
        let stats = || -> Result<Value, String> {
            let conn = self.connection()?;
            let mut result = json!({"ok":true,"persistent":self.is_persistent()});
            for table in [
                "runs",
                "events",
                "blobs",
                "snapshots",
                "saved_queries",
                "observe_jobs",
                "hypotheses",
                "evidence",
            ] {
                let count: i64 = conn
                    .query_row(
                        &format!("SELECT count(*) FROM {table} WHERE scope_key=?1"),
                        [scope_key],
                        |r| r.get(0),
                    )
                    .map_err(db_error)?;
                result[format!("{table}_count")] = json!(count);
            }
            let bytes: i64 = conn
                .query_row(
                    "SELECT page_count*page_size FROM pragma_page_count(),pragma_page_size()",
                    [],
                    |r| r.get(0),
                )
                .map_err(db_error)?;
            self.write_stats(scope_key, &mut result)?;
            result["db_bytes"] = json!(bytes);
            Ok(result)
        };
        stats().unwrap_or_else(|error| json!({"ok":false,"error":error}))
    }
}

fn read_snapshot(
    conn: &Connection,
    scope_key: &str,
    snapshot_id: &str,
) -> Result<Option<Value>, String> {
    conn.query_row(
            "SELECT snapshot_id,label,epoch_ms,nav_id,tab_id,length(CAST(state_json AS BLOB)),state_json
             FROM snapshots WHERE scope_key=?1 AND snapshot_id=?2",
            params![scope_key,snapshot_id], |r| {
                let mut value = snapshot_meta(r)?;
                value["state"] = read_text_json(r, 6)?;
                Ok(value)
            }).optional().map_err(db_error)
}

fn snapshot_meta(r: &Row<'_>) -> rusqlite::Result<Value> {
    Ok(
        json!({"snapshot_id":r.get::<_,String>(0)?, "label":r.get::<_,Option<String>>(1)?,
        "epoch_ms":r.get::<_,i64>(2)?, "nav_id":r.get::<_,Option<String>>(3)?,
        "tab_id":r.get::<_,Option<String>>(4)?, "byte_len":r.get::<_,u64>(5)?}),
    )
}

fn snapshot_diff(path: &str, left: Option<&Value>, right: Option<&Value>, rows: &mut Vec<Value>) {
    if rows.len() > 96 || (left.is_some() && left == right) {
        return;
    }
    match (left, right) {
        (Some(Value::Object(a)), Some(Value::Object(b))) => {
            for key in a.keys().chain(b.keys().filter(|key| !a.contains_key(*key))) {
                let key_path = key.replace('~', "~0").replace('/', "~1");
                snapshot_diff(&format!("{path}/{key_path}"), a.get(key), b.get(key), rows);
                if rows.len() > 96 {
                    break;
                }
            }
        }
        (Some(Value::Array(a)), Some(Value::Array(b))) => {
            for index in 0..a.len().max(b.len()) {
                snapshot_diff(&format!("{path}/{index}"), a.get(index), b.get(index), rows);
                if rows.len() > 96 {
                    break;
                }
            }
        }
        (a, b) => {
            let status = match (a, b) {
                (None, None) => "both_missing",
                (None, Some(_)) => "missing_left",
                (Some(_), None) => "missing_right",
                (Some(_), Some(_)) => "changed",
            };
            let mut entry = json!({"path":path,"status":status});
            if let Some(a) = a {
                entry["left"] = a.clone();
            }
            if let Some(b) = b {
                entry["right"] = b.clone();
            }
            if let Some((a, b)) = a.zip(b).and_then(|(a, b)| a.as_number().zip(b.as_number())) {
                let delta = |n: &serde_json::Number| {
                    n.as_i64()
                        .map(i128::from)
                        .or_else(|| n.as_u64().map(i128::from))
                };
                entry["delta"] = if let Some((a, b)) = delta(a).zip(delta(b)) {
                    let difference = b - a;
                    if let Ok(signed) = i64::try_from(difference) {
                        json!(signed)
                    } else if let Ok(unsigned) = u64::try_from(difference) {
                        json!(unsigned)
                    } else {
                        json!(difference as f64)
                    }
                } else {
                    json!(b.as_f64().unwrap_or_default() - a.as_f64().unwrap_or_default())
                };
            }
            rows.push(entry);
        }
    }
}

fn page_content(
    bytes: &[u8],
    stored_encoding: Option<&str>,
    mime: Option<&str>,
) -> (&'static str, String) {
    let explicit_binary = stored_encoding.is_some_and(|enc| matches!(enc, "binary" | "base64"));
    let binary_mime = mime.is_some_and(|mime| {
        mime.starts_with("image/") && !mime.starts_with("image/svg+xml")
            || mime.starts_with("audio/")
            || mime.starts_with("video/")
            || mime == "application/octet-stream"
    });
    if !explicit_binary && !binary_mime && !bytes.contains(&0) {
        if let Ok(text) = std::str::from_utf8(bytes) {
            return ("utf-8", text.to_owned());
        }
    }
    ("base64", encode_base64(bytes))
}

fn encode_base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut output = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let a = chunk[0];
        let b = chunk.get(1).copied().unwrap_or(0);
        let c = chunk.get(2).copied().unwrap_or(0);
        output.push(char::from(ALPHABET[usize::from(a >> 2)]));
        output.push(char::from(ALPHABET[usize::from(((a & 3) << 4) | (b >> 4))]));
        output.push(if chunk.len() > 1 {
            char::from(ALPHABET[usize::from(((b & 15) << 2) | (c >> 6))])
        } else {
            '='
        });
        output.push(if chunk.len() > 2 {
            char::from(ALPHABET[usize::from(c & 63)])
        } else {
            '='
        });
    }
    output
}

#[cfg(test)]
mod tests {
    #[test]
    fn captured_body_id_filters_apply_before_pagination() {
        let db = ZeusResearchDb::open_in_memory().unwrap();
        for (id, epoch, nav, run) in [
            ("b1", 1, "nav1", None),
            ("b2", 2, "nav1", Some("r1")),
            ("b3", 3, "nav1", Some("r2")),
            ("b4", 4, "nav2", Some("r1")),
        ] {
            let meta = json!({"body_id":id,"epoch_ms":epoch,"nav_id":nav,"run_id":run});
            db.put_captured_body("scope", id, &meta, b"body").unwrap();
        }
        let ring = [
            json!({"body_id":"b4","epoch_ms":4,"nav_id":"nav1","run_id":"r1"}),
            json!({"body_id":"b5","epoch_ms":5,"nav_id":"nav1","run_id":"r1"}),
        ];
        for (nav, run, run_nav, expected) in [
            (Some("nav1"), None, None, &["b5", "b3", "b2", "b1"][..]),
            (None, Some("r1"), None, &["b5", "b4", "b2"][..]),
            (
                Some("nav1"),
                Some("r1"),
                Some("nav1"),
                &["b5", "b2", "b1"][..],
            ),
        ] {
            let page = db
                .list_captured_bodies_filtered("scope", None, nav, run, run_nav, 10, 0, &ring)
                .unwrap();
            assert_eq!(page["total_matched"], expected.len());
            let ids: Vec<_> = page["bodies"]
                .as_array()
                .unwrap()
                .iter()
                .map(|body| body["body_id"].as_str().unwrap())
                .collect();
            assert_eq!(ids, expected);
        }
        let page = db
            .list_captured_bodies_filtered(
                "scope",
                None,
                Some("nav1"),
                Some("r1"),
                Some("nav1"),
                1,
                1,
                &ring,
            )
            .unwrap();
        assert_eq!(page["total_matched"], 3);
        assert_eq!(page["bodies"][0]["body_id"], "b2");
        assert_eq!(page["has_more"], true);

        for (nav, offset, total) in [("missing", 0, 0), ("nav1", 4, 4)] {
            let page = db
                .list_captured_bodies_filtered("scope", None, Some(nav), None, None, 1, offset, &ring)
                .unwrap();
            assert_eq!(page["bodies"], json!([]));
            assert_eq!(page["total_matched"], total);
            assert_eq!(page["has_more"], false);
        }
    }

    #[test]
    fn zeus_research_db_pooled_stacks_and_async_evidence_survive_legacy_open() {
        let legacy = Connection::open_in_memory().unwrap();
        legacy.execute_batch(BASE_SCHEMA).unwrap();
        legacy.pragma_update(None, "user_version", 1).unwrap();
        let db = ZeusResearchDb::initialize(legacy, None).unwrap();
        let frames = json!([{"fn_name":"pooled","line":7}]);
        let pool = [json!({"stack_hash":"stk_pool","frames":frames,"frame_count":1})];
        assert_eq!(db.upsert_caller_stacks("owner", &pool, 1).unwrap(), 1);
        assert_eq!(db.upsert_caller_stacks("owner", &pool, 1).unwrap(), 0);
        assert!(db.get_caller_stack("other", "stk_pool").unwrap().is_none());

        let event = json!({"event_id":"child","caller_stack_hash":"stk_pool","epoch_ms":1});
        db.upsert_run(
            "owner",
            "run",
            "observe",
            1,
            None,
            None,
            None,
            "{}",
            &[event],
        )
        .unwrap();
        let graph = db
            .traverse_event_graph(
                "owner",
                Some("run"),
                Some("child"),
                None,
                None,
                "reverse",
                2,
                10,
                false,
            )
            .unwrap();
        assert_eq!(graph["nodes"][0]["caller_stack"], frames);

        let refs = [
            json!({"kind":"cdp_async_stack_continuation","reference_id":"p","category":"impl_loss",
                "reason":"pending","child_event_id":"child","attempts":2,"debugger_id":"dbg"}),
            json!({"kind":"cdp_async_stack_continuation","reference_id":"q","category":"cdp_boundary_limit",
                "reason":"fixture","resolved":true}),
        ];
        assert_eq!(
            db.record_unresolved_references("owner", Some("run"), &refs, 1)
                .unwrap(),
            2
        );
        assert_eq!(
            db.record_unresolved_references("owner", Some("run"), &refs, 1)
                .unwrap(),
            0
        );
        let pending = db
            .list_unresolved_references("owner", Some("run"), true, 10)
            .unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0]["reference_id"], "p");
        assert_eq!(pending[0]["attempts"], 2);
        assert_eq!(pending[0]["detail"], refs[0]);
        assert_eq!(
            db.list_unresolved_references("owner", None, false, 10)
                .unwrap()
                .len(),
            2
        );
        assert!(db
            .list_unresolved_references("owner", Some("other"), false, 10)
            .unwrap()
            .is_empty());
        assert!(db
            .list_unresolved_references("other", None, false, 10)
            .unwrap()
            .is_empty());

        db.record_async_loss(
            "owner",
            "run",
            &json!({"impl_loss":{"dropped_segments":2}}),
            1,
        )
        .unwrap();
        let loss_count = || {
            db.connection().unwrap().query_row(
            "SELECT count(*) FROM async_loss_records WHERE json_extract(detail_json,'$.dropped_segments')=2",
            [], |row| row.get::<_, usize>(0),
        ).unwrap()
        };
        assert_eq!(loss_count(), 1);
        db.clear_all_research_data().unwrap();
        assert_eq!(loss_count(), 0);
        assert!(db.get_caller_stack("owner", "stk_pool").unwrap().is_none());
        assert!(db
            .list_unresolved_references("owner", None, false, 10)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn zeus_research_db_acceptance_100k_scale_chunked_and_reopen_graph_reconstruction() {
        const EVENT_COUNT: usize = 100_000;
        const CHAIN_DEPTH: usize = 20;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("research.sqlite");
        let stacks: Vec<_> = (0..64)
            .map(|stack| {
                let frames: Vec<_> = (0..16)
                    .map(|frame| {
                        json!({
                            "fn_name": format!("capture_{stack}_frame_{frame}"),
                            "url": "https://fixture.test/capture.js",
                            "line": stack * 16 + frame,
                            "column": frame + 1
                        })
                    })
                    .collect();
                json!({"stack_hash":format!("stk_{stack}"),"frames":frames,"frame_count":16})
            })
            .collect();
        let refs = [
            json!({"kind":"cdp_async_stack_continuation","reference_id":"closed",
                "category":"impl_loss","reason":"document_unavailable",
                "child_event_id":"20","nav_id":"nav-full","attempts":0}),
            json!({"kind":"cdp_async_stack_continuation","reference_id":"expired",
                "category":"cdp_boundary_limit","reason":"evicted",
                "child_event_id":"10","nav_id":"nav-spa","attempts":1}),
        ];
        {
            let db = ZeusResearchDb::open(&path).unwrap();
            assert_eq!(
                db.upsert_caller_stacks("owner", &stacks, 1).unwrap(),
                stacks.len()
            );
            assert_eq!(db.upsert_caller_stacks("owner", &stacks, 2).unwrap(), 0);
            let events: Vec<_> = (0..EVENT_COUNT)
                .map(|index| {
                    let (nav, session) = match index {
                        0..10 => ("nav-initial", "media-initial"),
                        10..20 => ("nav-spa", "media-spa"),
                        _ => ("nav-full", "media-full"),
                    };
                    let (layer, kind) = match index {
                        0 => ("async_lifecycle", "init"),
                        10 => ("media_pipeline", "spa_transition"),
                        20 => ("async_lifecycle", "document_init"),
                        n if n % 2 == 0 => ("async_lifecycle", "callback"),
                        _ => ("media_pipeline", "buffer_append"),
                    };
                    let mut event = json!({
                        "event_id":index,"epoch_ms":index.min(21) + 1,
                        "tab_id":"tab","nav_id":nav,"media_session_id":session,
                        "layer":layer,"sub_kind":kind,
                        "caller_stack_hash":stacks[index % stacks.len()]["stack_hash"]
                    });
                    if (1..=CHAIN_DEPTH).contains(&index) {
                        event["parent_event_id"] = json!(index - 1);
                        event["causal_certainty"] = json!("confirmed");
                    }
                    event
                })
                .collect();
            assert_eq!(
                db.append_events_chunked("owner", Some("run"), &events, 1024)
                    .unwrap(),
                EVENT_COUNT
            );
            assert_eq!(
                db.record_unresolved_references("owner", Some("run"), &refs, 1)
                    .unwrap(),
                refs.len()
            );
        }

        let db = ZeusResearchDb::open(&path).unwrap();
        let conn = db.connection().unwrap();
        let coverage: (usize, usize, usize) = conn
            .query_row(
                "SELECT count(*), count(DISTINCT event_id),
                    count(CASE WHEN CAST(event_id AS INTEGER) BETWEEN 0 AND 99999
                               AND event_id = CAST(CAST(event_id AS INTEGER) AS TEXT)
                               AND json_type(payload_json, '$.caller_stack') IS NULL
                               THEN 1 END)
             FROM events WHERE scope_key='owner' AND run_id='run'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(coverage, (EVENT_COUNT, EVENT_COUNT, EVENT_COUNT));
        let (unique_stacks, stack_bytes): (usize, usize) = conn
            .query_row(
                "SELECT count(*), sum(length(CAST(frames_json AS BLOB)))
             FROM caller_stacks WHERE scope_key='owner'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(unique_stacks, stacks.len());
        assert!(stack_bytes > 48 * 1024);
        drop(conn);
        for stack in &stacks {
            let hash = stack["stack_hash"].as_str().unwrap();
            assert_eq!(
                db.get_caller_stack("owner", hash).unwrap().as_ref(),
                Some(stack)
            );
        }

        let graph = db
            .traverse_event_graph(
                "owner",
                Some("run"),
                Some("0"),
                None,
                None,
                "forward",
                CHAIN_DEPTH,
                CHAIN_DEPTH + 1,
                false,
            )
            .unwrap();
        assert_eq!(graph["truncated"], false);
        let nodes = graph["nodes"].as_array().unwrap();
        assert_eq!(nodes.len(), CHAIN_DEPTH + 1);
        for (index, node) in nodes.iter().enumerate() {
            assert_eq!(node["event_id"], index.to_string());
            assert_eq!(node["caller_stack_hash"], stacks[index]["stack_hash"]);
            assert_eq!(node["caller_stack"], stacks[index]["frames"]);
        }
        for (index, nav, session) in [
            (0, "nav-initial", "media-initial"),
            (10, "nav-spa", "media-spa"),
            (20, "nav-full", "media-full"),
        ] {
            assert_eq!(nodes[index]["nav_id"], nav);
            assert_eq!(nodes[index]["media_session_id"], session);
        }
        let edges = graph["edges"].as_array().unwrap();
        assert_eq!(edges.len(), CHAIN_DEPTH);
        for index in 0..CHAIN_DEPTH {
            assert!(edges.iter().any(|edge| {
                edge["from"] == index.to_string()
                    && edge["to"] == (index + 1).to_string()
                    && edge["edge_kind"] == "direct"
            }));
        }

        let unresolved = db
            .list_unresolved_references("owner", Some("run"), true, 10)
            .unwrap();
        assert_eq!(unresolved.len(), refs.len());
        for (row, expected) in unresolved.iter().zip(refs.iter().rev()) {
            for key in [
                "kind",
                "reference_id",
                "category",
                "reason",
                "child_event_id",
                "nav_id",
                "attempts",
            ] {
                assert_eq!(row[key], expected[key], "{key}");
            }
            assert_eq!(row["resolved"], false);
            assert_eq!(row["detail"], *expected);
        }
    }

    #[test]
    fn zeus_research_db_chunked_persistence_and_deduplicated_caller_stacks() {
        let legacy = Connection::open_in_memory().unwrap();
        legacy.execute_batch(BASE_SCHEMA).unwrap();
        legacy.pragma_update(None, "user_version", 1).unwrap();
        let db = ZeusResearchDb::initialize(legacy, None).unwrap();
        let stacks: Vec<_> = (0..5)
            .map(|index| json!([{"function": format!("task_{index}"), "line": 7}, {"function": "root"}]))
            .collect();
        let events: Vec<_> = (0..1500)
            .map(|index| {
                json!({
                    "event_id": format!("burst_{index}"), "epoch_ms": 100, "layer": "fixture",
                    "caller_stack": stacks[index % stacks.len()]
                })
            })
            .collect();
        assert_eq!(
            db.append_events_chunked("owner", None, &events, 250)
                .unwrap(),
            1500
        );
        let count = |sql| {
            db.connection()
                .unwrap()
                .query_row(sql, [], |row| row.get::<_, i64>(0))
                .unwrap()
        };
        assert_eq!(count("SELECT count(*) FROM events"), 1500);
        assert_eq!(count("SELECT count(*) FROM caller_stacks"), 5);
        let rows = {
            let conn = db.connection().unwrap();
            select_rows(
                &conn,
                "SELECT payload_json FROM events ORDER BY id",
                [],
                |row| read_text_json(row, 0),
            )
            .unwrap()
        };
        for (index, (row, event)) in rows.iter().zip(&events).enumerate() {
            assert_eq!(row["event_id"], event["event_id"]);
            assert_eq!(row["caller_stack"], event["caller_stack"]);
            assert_eq!(
                row["caller_stack_hash"],
                rows[index % stacks.len()]["caller_stack_hash"]
            );
        }
        for (row, frames) in rows.iter().zip(&stacks) {
            let hash = row["caller_stack_hash"].as_str().unwrap();
            assert_eq!(hash.len(), 64);
            assert_eq!(
                db.get_caller_stack("owner", hash).unwrap(),
                Some(json!({
                    "stack_hash": hash, "frame_count": 2, "frames": frames
                }))
            );
            assert_eq!(db.get_caller_stack("other", hash).unwrap(), None);
        }
        db.clear_all_research_data().unwrap();
        assert_eq!(count("SELECT count(*) FROM caller_stacks"), 0);
    }

    #[test]
    fn zeus_research_db_reconstructs_deep_chain_and_cross_nav_with_hydrated_stacks() {
        let db = ZeusResearchDb::open_in_memory().unwrap();
        let frames = json!([{"function": "root", "line": 7}, {"function": "dispatch"}]);
        let seed = json!({"event_id":"ev_0", "epoch_ms":1, "caller_stack":frames});
        db.upsert_run(
            "owner",
            "run",
            "fixture",
            1,
            Some("nav_1"),
            None,
            Some("tab"),
            "{}",
            &[seed],
        )
        .unwrap();
        let hash: String = db
            .connection()
            .unwrap()
            .query_row(
                "SELECT stack_hash FROM caller_stacks WHERE scope_key='owner'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let events: Vec<_> = (1..=20)
            .map(|index| json!({
                "event_id": format!("ev_{index}"), "parent_event_id": format!("ev_{}", index - 1),
                "epoch_ms": index + 1, "layer": "fixture", "tab_id": "tab",
                "nav_id": if index == 20 { "nav_2" } else { "nav_1" },
                "causal_certainty": "confirmed", "caller_stack_hash": hash
            }))
            .collect();
        assert_eq!(
            db.append_events_chunked("owner", Some("run"), &events, 7)
                .unwrap(),
            20
        );
        let graph = db
            .traverse_event_graph(
                "owner",
                None,
                Some("ev_0"),
                None,
                None,
                "forward",
                20,
                100,
                false,
            )
            .unwrap();
        assert_eq!(graph["truncated"], false);
        let nodes = graph["nodes"].as_array().unwrap();
        assert_eq!(nodes.len(), 21);
        for (index, node) in nodes.iter().enumerate() {
            assert_eq!(node["event_id"], format!("ev_{index}"));
            assert_eq!(node["caller_stack"], frames);
            assert_eq!(node["caller_stack_hash"], hash);
        }
        assert_eq!(nodes[19]["nav_id"], "nav_1");
        assert_eq!(nodes[20]["nav_id"], "nav_2");
        let edges = graph["edges"].as_array().unwrap();
        assert_eq!(edges.len(), 20);
        for index in 0..20 {
            assert!(edges.iter().any(|edge| {
                edge["from"] == format!("ev_{index}")
                    && edge["to"] == format!("ev_{}", index + 1)
                    && edge["edge_kind"] == "direct"
            }));
        }
    }

    #[test]
    fn indexed_async_graph_walks_direct_edges_outside_the_chronological_neighborhood() {
        let db = ZeusResearchDb::open_in_memory().unwrap();
        let event = |id: &str, parent: Option<&str>, epoch| {
            json!({
                "event_id":id,"parent_event_id":parent,"epoch_ms":epoch,
                "layer":"async_causality","sub_kind":id,"causal_certainty":"direct"
            })
        };
        let mut rows = vec![event("timer", None, 10_000)];
        // Greater than both 1,500 and the graph's 4,096-row neighborhood.
        rows.extend((1..=4_500).map(|epoch| {
            json!({
                "event_id":format!("filler_{epoch}"),"epoch_ms":epoch,"layer":"runs"
            })
        }));
        rows.extend([
            event("microtask", Some("timer"), 10_001),
            event("event_listener", Some("microtask"), 10_002),
            event("media_op", Some("event_listener"), 10_003),
        ]);
        db.upsert_run(
            "owner", "r_async", "observe", 10_004, None, None, None, "{}", &rows,
        )
        .unwrap();
        db.upsert_run(
            "owner",
            "r_other",
            "observe",
            1,
            None,
            None,
            None,
            "{}",
            &[event("timer", None, 1)],
        )
        .unwrap();
        db.upsert_run(
            "other",
            "r_async",
            "observe",
            1,
            None,
            None,
            None,
            "{}",
            &[event("timer", None, 1)],
        )
        .unwrap();

        for (direction, seed, expected) in [
            (
                "reverse",
                "media_op",
                ["media_op", "event_listener", "microtask", "timer"],
            ),
            (
                "forward",
                "timer",
                ["timer", "microtask", "event_listener", "media_op"],
            ),
        ] {
            let result = db
                .traverse_event_graph(
                    "owner",
                    Some("r_async"),
                    Some(seed),
                    None,
                    None,
                    direction,
                    4,
                    20,
                    false,
                )
                .unwrap();
            let ids: Vec<_> = result["nodes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|node| node["node_id"].as_str().unwrap())
                .collect();
            assert_eq!(ids, expected);
            assert_eq!(result["completeness"]["returned_edges"], 3);
        }

        let conn = db.connection().unwrap();
        for (column, index) in [
            ("event_id", "events_run_event"),
            ("parent_event_id", "events_run_parent"),
        ] {
            let sql = format!(
                "EXPLAIN QUERY PLAN SELECT payload_json FROM events
                WHERE scope_key=?1 AND run_id IS ?2 AND {column}=?3"
            );
            let plan: String = conn
                .query_row(&sql, params!["owner", "r_async", "timer"], |row| row.get(3))
                .unwrap();
            assert!(plan.contains(index), "{plan}");
        }
    }

    use super::*;

    fn storage_test_job() -> ObserveJob {
        ObserveJob {
            job_id: "job".into(),
            state: "stopped".into(),
            started_epoch_ms: 2,
            updated_epoch_ms: 2,
            tab_id: None,
            nav_id: None,
            completeness: json!({}),
            meta: json!({}),
        }
    }

    #[test]
    fn storage_stats_counts_files_and_research_rows() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("research.db");
        let db = ZeusResearchDb::open(&path).unwrap();
        db.upsert_run("a", "run", "observe", 1, None, None, None, "{}", &[])
            .unwrap();
        db.put_blob(
            "b",
            "screenshot",
            None,
            None,
            None,
            None,
            &json!({}),
            b"image",
        )
        .unwrap();
        db.put_captured_body("a", "body", &json!({}), b"response")
            .unwrap();
        db.upsert_job("a", storage_test_job(), vec![]).unwrap();
        db.pin_item("a", "run", "run", true).unwrap();

        let db_bytes = path.metadata().unwrap().len();
        let wal_bytes = dir.path().join("research.db-wal").metadata().unwrap().len();
        assert!(wal_bytes > 0);
        assert_eq!(
            db.storage_stats().unwrap(),
            json!({
                "db_bytes": db_bytes, "wal_bytes": wal_bytes, "total_bytes": db_bytes + wal_bytes,
                "max_db_bytes": 15_u64 * 1024 * 1024 * 1024,
                "run_count": 1, "blob_count": 1, "body_count": 1, "job_count": 1, "pinned_count": 1,
            })
        );
    }

    #[test]
    fn storage_rotation_reclaims_space_in_age_order_and_keeps_pinned_rows() {
        let dir = tempfile::tempdir().unwrap();
        let db = ZeusResearchDb::open(dir.path().join("research.db")).unwrap();
        db.clear_all_research_data().unwrap();
        let baseline = db.storage_stats().unwrap()["total_bytes"].as_u64().unwrap();
        let event = json!({"layer":"runs","epoch_ms":1});
        for (id, epoch) in [("pinned", 0), ("old", 1)] {
            db.upsert_run(
                "a",
                id,
                "observe",
                epoch,
                None,
                None,
                None,
                "{}",
                &[event.clone()],
            )
            .unwrap();
        }
        db.pin_item("a", "run", "pinned", true).unwrap();
        db.upsert_job(
            "a",
            storage_test_job(),
            vec![json!({"kind":"resources","data":{"epoch_ms":2}})],
        )
        .unwrap();
        db.write_blob(
            "a",
            "old",
            "screenshot",
            None,
            None,
            3,
            None,
            None,
            &json!({}),
            &vec![0; 96 * 1024],
        )
        .unwrap();
        db.put_captured_body("b", "pinned-body", &json!({"epoch_ms":0}), b"body")
            .unwrap();
        db.pin_item("b", "blob", "pinned-body", true).unwrap();

        let budget = baseline + 125 * 1024;
        let db = db.with_max_db_bytes(budget);
        db.put_captured_body("b", "new", &json!({"epoch_ms":4}), &vec![0; 64 * 1024])
            .unwrap();
        let stats = db.storage_stats().unwrap();
        assert!(stats["total_bytes"].as_u64().unwrap() < budget * 9 / 10);
        assert_eq!(stats["wal_bytes"], 0);
        assert_eq!(stats["run_count"], 1);
        assert_eq!(stats["job_count"], 0);
        assert_eq!(stats["blob_count"], 0);
        assert_eq!(stats["body_count"], 2);
        assert_eq!(stats["pinned_count"], 2);
        assert!(db.get_run_json("a", "pinned").unwrap().is_some());
        assert_eq!(db.stats("a")["events_count"], 1);

        // The schema itself can exceed a tiny budget. Terminate at pinned data.
        let db = db.with_max_db_bytes(64 * 1024);
        db.flush_pending_writes("b").unwrap();
        assert_eq!(db.storage_stats().unwrap()["body_count"], 1);
        assert!(db.has_captured_body("b", "pinned-body").unwrap());
    }

    #[test]
    fn storage_clear_removes_all_rows_and_discards_queued_writes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("research.db");
        let db = ZeusResearchDb::open(&path).unwrap();
        db.upsert_run(
            "a",
            "run",
            "observe",
            1,
            None,
            None,
            None,
            "{}",
            &[json!({"epoch_ms":1})],
        )
        .unwrap();
        db.pin_item("a", "run", "run", true).unwrap();
        db.put_blob(
            "b",
            "screenshot",
            None,
            None,
            None,
            None,
            &json!({}),
            &vec![0; 128 * 1024],
        )
        .unwrap();
        db.put_captured_body("a", "body", &json!({}), b"response")
            .unwrap();
        db.upsert_job("a", storage_test_job(), vec![]).unwrap();
        db.connection().unwrap().execute_batch(
            "INSERT INTO snapshots VALUES ('snapshot','a',NULL,1,NULL,NULL,'{}');
             INSERT INTO saved_queries VALUES ('query','a','SELECT 1',NULL,1);
             INSERT INTO hypotheses VALUES ('hyp','a','title','statement','open',NULL,'[]','[]','[]',1,1);
             INSERT INTO evidence VALUES ('ev','a','hyp','observed_fact','neutral','summary',NULL,NULL,NULL,NULL,'{}',1);
             CREATE TABLE probe_history (payload TEXT);
             INSERT INTO probe_history VALUES ('probe');"
        ).unwrap();
        let blocker = Connection::open(path).unwrap();
        blocker.execute_batch("BEGIN IMMEDIATE").unwrap();
        assert!(db
            .put_captured_body("a", "queued", &json!({}), b"pending")
            .unwrap_err()
            .contains("queued"));
        blocker.execute_batch("ROLLBACK").unwrap();

        let before = db.storage_stats().unwrap()["total_bytes"].as_u64().unwrap();
        let clear = db.clear_all_research_data().unwrap();
        let remaining = clear["remaining_bytes"].as_u64().unwrap();
        assert_eq!(clear["ok"], true);
        assert!(remaining < before);
        assert_eq!(clear["freed_bytes"], before - remaining);
        db.flush_pending_writes("a").unwrap();
        let conn = db.connection().unwrap();
        for table in [
            "events",
            "runs",
            "blobs",
            "observe_jobs",
            "snapshots",
            "saved_queries",
            "hypotheses",
            "evidence",
            "probe_history",
        ] {
            let count: u64 = conn
                .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                    row.get(0)
                })
                .unwrap();
            assert_eq!(count, 0, "{table}");
        }
    }

    #[test]
    fn research_registry_migrates_and_preserves_refuted_hypotheses_and_typed_evidence() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("qa-research.db");
        {
            let legacy = Connection::open(&path).unwrap();
            legacy.execute_batch(BASE_SCHEMA).unwrap();
            legacy
                .execute_batch(
                    "PRAGMA user_version=1;
                INSERT INTO runs(scope_key,run_id,kind,epoch_ms,summary_json,detail_bytes)
                    VALUES ('scope','r1','observe',0,'{}',2);
                INSERT INTO events(scope_key,run_id,event_id,layer,epoch_ms,payload_json)
                    VALUES ('scope','r1','ev1','network',1,'{}');",
                )
                .unwrap();
        }
        let db = ZeusResearchDb::open(&path).unwrap();
        let save = |db: &ZeusResearchDb, scope, id, status, force| {
            db.upsert_hypothesis(
                scope,
                id,
                "Playback stalls",
                "Startup waits for a retry",
                status,
                Some("A fresh run shows a retry before playing"),
                &["baseline".into()],
                &["r1".into()],
                &["Check reload".into()],
                force,
            )
        };
        let opened = save(&db, "scope", None, "open", false).unwrap();
        let hyp = id(&opened, "hypothesis_id");
        assert!(hyp.starts_with("hyp_"));
        assert_eq!(opened["dependencies"], json!(["baseline"]));
        assert!(save(&db, "scope", Some(hyp), "verified", false).is_err());
        save(&db, "foreign", Some(hyp), "open", false).unwrap();
        let fact = db
            .record_evidence(
                "scope",
                Some(hyp),
                "observed_fact",
                "refuting",
                "Playback starts before retry",
                None,
                Some("r1"),
                Some("ev1"),
                Some("build-a"),
                &json!({"retry_count":0}),
            )
            .unwrap();
        assert!(id(&fact, "evidence_id")
            .strip_prefix("evid_")
            .unwrap()
            .parse::<u128>()
            .is_ok());
        for (kind, stance) in [
            ("source_fact", "neutral"),
            ("synthetic_test", "supporting"),
            ("live_test", "refuting"),
            ("external", "inconclusive"),
            ("inference", "neutral"),
        ] {
            db.record_evidence(
                "scope",
                Some(hyp),
                kind,
                stance,
                kind,
                Some("notes"),
                None,
                None,
                None,
                &Value::Null,
            )
            .unwrap();
        }
        assert!(db
            .record_evidence(
                "different",
                Some(hyp),
                "observed_fact",
                "supporting",
                "Cross-scope link",
                None,
                None,
                None,
                None,
                &Value::Null
            )
            .is_err());
        assert!(db
            .record_evidence(
                "scope",
                None,
                "fact",
                "neutral",
                "Invalid evidence",
                None,
                None,
                None,
                None,
                &Value::Null
            )
            .is_err());
        let closed = save(&db, "scope", Some(hyp), "refuted", false).unwrap();
        assert_eq!(closed["created_epoch_ms"], opened["created_epoch_ms"]);
        drop(db);
        let db = ZeusResearchDb::open(&path).unwrap();
        assert_eq!(
            save(&db, "scope", Some(hyp), "testing", false).unwrap(),
            json!({"ok":false,"error":"hypothesis_already_refuted","hypothesis_id":hyp,
                "refuting_evidence_count":2})
        );
        assert_eq!(db.stats("scope")["hypotheses_count"], 1);
        assert_eq!(db.stats("scope")["evidence_count"], 6);
        let listed = db.list_hypotheses("scope", Some("refuted"), 1, 0).unwrap();
        assert_eq!(listed["hypotheses"][0]["supporting_evidence_count"], 1);
        assert_eq!(listed["hypotheses"][0]["refuting_evidence_count"], 2);
        assert_eq!(listed["hypotheses"][0]["neutral_evidence_count"], 2);
        let grouped = db.get_hypothesis("scope", hyp).unwrap().unwrap();
        assert_eq!(
            grouped["evidence"]["inconclusive"][0]["evidence_kind"],
            "external"
        );
        let filtered = db
            .list_evidence(
                "scope",
                Some(hyp),
                Some("observed_fact"),
                Some("refuting"),
                Some("r1"),
                1,
                0,
            )
            .unwrap();
        assert_eq!(filtered["evidence"], json!([fact]));
        let sql = "SELECT h.status,e.evidence_kind,r.run_id,v.event_id
            FROM v_hypotheses h JOIN v_evidence e USING(hypothesis_id)
            JOIN v_runs r ON r.run_id=e.run_id
            JOIN v_events v ON v.run_id=r.run_id AND v.event_id=e.event_id";
        assert_eq!(
            db.query_sql("scope", sql, 10, 0).unwrap()["rows"],
            json!([["refuted", "observed_fact", "r1", "ev1"]])
        );
        assert_eq!(
            db.query_sql("foreign", sql, 10, 0).unwrap()["rows"],
            json!([])
        );
        assert!(db
            .query_sql("scope", "SELECT * FROM main.evidence", 10, 0)
            .is_err());
        let bundle = db.export_bundle("scope", None, false, 65536).unwrap();
        assert_eq!(
            db.import_bundle("copy", &bundle).unwrap()["evidence_imported"],
            6
        );
        db.import_bundle("copy", &bundle).unwrap();
        assert_eq!(db.get_hypothesis("copy", hyp).unwrap().unwrap(), grouped);
        assert_eq!(
            db.query_sql("copy", sql, 10, 0).unwrap()["rows"],
            json!([["refuted", "observed_fact", "r1", "ev1"]])
        );
        let mut conflicting = bundle.clone();
        conflicting["hypotheses"][0]["status"] = json!("open");
        assert!(db.import_bundle("copy", &conflicting).is_err());
        assert_eq!(db.get_hypothesis("copy", hyp).unwrap().unwrap(), grouped);
        let mut invalid = bundle.clone();
        invalid["evidence"][0]["evidence_kind"] = json!("fact");
        assert!(db.import_bundle("invalid", &invalid).is_err());
        invalid["evidence"][0]["evidence_kind"] = bundle["evidence"][0]["evidence_kind"].clone();
        invalid["evidence"][0]["hypothesis_id"] = json!(123);
        assert!(db.import_bundle("invalid", &invalid).is_err());
        assert_eq!(db.stats("invalid")["hypotheses_count"], 0);
        let mut legacy_bundle = bundle;
        let fields = legacy_bundle.as_object_mut().unwrap();
        fields.remove("hypotheses");
        fields.remove("evidence");
        db.import_bundle("legacy", &legacy_bundle).unwrap();
        assert_eq!(db.stats("legacy")["runs_count"], 1);
        assert_eq!(
            save(&db, "scope", Some(hyp), "testing", true).unwrap()["status"],
            "testing"
        );
        assert_eq!(db.stats("scope")["evidence_count"], 6);
    }

    fn id<'a>(row: &'a Value, field: &str) -> &'a str {
        row[field].as_str().unwrap()
    }

    #[test]
    fn pinning_and_payload_checksums_survive_migration_and_detect_tampering() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("qa-research.db");
        let legacy = Connection::open(&path).unwrap();
        legacy.execute_batch(BASE_SCHEMA).unwrap();
        legacy
            .execute_batch(
                "PRAGMA user_version=1;
             INSERT INTO runs(scope_key,run_id,kind,epoch_ms,summary_json,detail_bytes)
               VALUES ('owner','r1','observe',1,'{}',2);
             INSERT INTO blobs(blob_id,scope_key,kind,byte_len,epoch_ms,meta_json,content)
               VALUES ('b1','owner','captured_body',1,1,'{}',X'41');",
            )
            .unwrap();
        drop(legacy);
        {
            let db = ZeusResearchDb::open(&path).unwrap();
            assert_eq!(
                db.verify_integrity("owner").unwrap(),
                json!({
                    "ok":true,"sqlite_ok":true,"checked_runs":1,"corrupted_runs":0,
                    "checked_blobs":1,"corrupted_blobs":0
                })
            );
            assert!(db.pin_item("foreign", "run", "r1", true).is_err());
            db.pin_item("owner", "run", "r1", true).unwrap();
            db.pin_item("owner", "blob", "b1", true).unwrap();
            db.upsert_run(
                "owner",
                "r1",
                "observe",
                2,
                None,
                None,
                None,
                r#"{"changed":true}"#,
                &[],
            )
            .unwrap();
        }
        let db = ZeusResearchDb::open(&path).unwrap();
        for view in ["v_runs", "v_blobs"] {
            let rows = db
                .query_sql(
                    "owner",
                    &format!("SELECT pinned,length(checksum) FROM {view}"),
                    0,
                    0,
                )
                .unwrap();
            assert_eq!(rows["rows"], json!([[1, 16]]));
        }
        db.connection()
            .unwrap()
            .execute_batch(
                "UPDATE runs SET summary_json='{}' WHERE run_id='r1';
             UPDATE blobs SET content=X'42' WHERE blob_id='b1';",
            )
            .unwrap();
        drop(db);
        let db = ZeusResearchDb::open(&path).unwrap();
        let report = db.verify_integrity("owner").unwrap();
        assert_eq!(report["ok"], false);
        assert_eq!(report["sqlite_ok"], true);
        assert_eq!(report["corrupted_runs"], 1);
        assert_eq!(report["corrupted_blobs"], 1);
        assert_eq!(db.verify_integrity("foreign").unwrap()["checked_runs"], 0);
        db.pin_item("owner", "blob", "b1", false).unwrap();
        assert_eq!(
            db.list_blobs("owner", None, 10, 0).unwrap()["blobs"][0]["pinned"],
            false
        );
    }

    #[test]
    fn observe_jobs_and_keyset_events_survive_reopen_and_interleaved_inserts() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("qa-research.db");
        let db = ZeusResearchDb::open(&path).unwrap();
        let job = ObserveJob {
            job_id: "job1".into(),
            state: "stopped".into(),
            started_epoch_ms: 10,
            updated_epoch_ms: 40,
            tab_id: Some("tab1".into()),
            nav_id: Some("nav1".into()),
            completeness: json!({"generated_events":null,"received_events":2,"gaps":[{"start_epoch_ms":14,"end_epoch_ms":20}],
                "async_lifecycle":{"total_events":1,"acquired_count":1,"dropped_count":0}}),
            meta: json!({"duration_ms":30}),
        };
        db.upsert_job_with_async(
            "owner",
            job.clone(),
            vec![
                json!({"kind":"resources","data":{"epoch_ms":12}}),
                json!({"kind":"console","data":{"epoch_ms":25}}),
            ],
            vec![json!({"layer":"async_causality","sub_kind":"async_lifecycle","event_id":"timer","epoch_ms":12})],
        )
        .unwrap();
        let first = db
            .query_events_cursor("owner", Some("jobs"), Some("job1"), None, 1)
            .unwrap();
        assert_eq!(first["has_more"], true);
        let cursor = first["next_cursor"].as_i64();
        let other = ZeusResearchDb::open(&path).unwrap();
        let mut continued = job;
        continued.updated_epoch_ms = 50;
        continued.completeness["async_lifecycle"]["total_events"] = json!(2);
        continued.completeness["async_lifecycle"]["acquired_count"] = json!(2);
        other
            .upsert_job_with_async(
                "owner",
                continued,
                vec![json!({"kind":"console","data":{"epoch_ms":11}})],
                vec![json!({"layer":"async_causality","sub_kind":"async_lifecycle","event_id":"microtask",
                    "parent_event_id":"timer","causal_certainty":"direct","epoch_ms":26})],
            )
            .unwrap();
        assert_eq!(
            db.query_events_cursor("owner", Some("jobs"), Some("job1"), None, 1)
                .unwrap(),
            first
        );
        drop(other);
        drop(db);
        let db = ZeusResearchDb::open(&path).unwrap();
        let archive = db.get_job("owner", "job1").unwrap().unwrap();
        assert_eq!(archive["completeness"]["stored_events"], 3);
        assert_eq!(
            archive["completeness"]["async_lifecycle"]["persisted_count"],
            2
        );
        let async_page = db
            .query_events_cursor("owner", Some("async_causality"), Some("job1"), None, 10)
            .unwrap();
        assert_eq!(async_page["items"][1]["data"]["parent_event_id"], "timer");
        let graph = db
            .traverse_event_graph(
                "owner",
                Some("job1"),
                Some("microtask"),
                None,
                None,
                "reverse",
                2,
                10,
                false,
            )
            .unwrap();
        assert_eq!(graph["nodes"][1]["event_id"], "timer");
        assert_eq!(archive["completeness"]["gaps"][0]["end_epoch_ms"], 20);
        assert_eq!(archive["status"], "stopped");
        assert_eq!(
            db.list_jobs("owner", 10, 0).unwrap()["jobs"][0]["job_id"],
            "job1"
        );
        assert_eq!(db.stats("owner")["observe_jobs_count"], 1);
        assert!(db.get_job("foreign", "job1").unwrap().is_none());
        let second = db
            .query_events_cursor("owner", Some("jobs"), Some("job1"), cursor, 10)
            .unwrap();
        assert_eq!(second["items"][0]["event_epoch_ms"], 25);
        assert_eq!(second["items"][1]["event_epoch_ms"], 11);
        assert_eq!(second["has_more"], false);
    }

    #[test]
    fn jsonl_round_trips_complete_lines_and_skips_invalid_data() {
        let db = ZeusResearchDb::open_in_memory().unwrap();
        db.upsert_run(
            "source",
            "r1",
            "observe",
            10,
            Some("nav2"),
            None,
            None,
            r#"{"n":0}"#,
            &std::array::from_fn::<_, 2, _>(
                |_| json!({"layer":"runs","kind":"console","event_epoch_ms":11}),
            ),
        )
        .unwrap();
        db.save_snapshot(
            "source",
            Some("note"),
            None,
            None,
            &json!({"lines":"one\ntwo"}),
        )
        .unwrap();
        let export = db
            .export_jsonl("source", Some(&["r1".into()]), 32 * 1024)
            .unwrap();
        assert_eq!(export["lines_exported"], 4);
        let text = export["jsonl_text"].as_str().unwrap();
        let first_line_bytes = text.find('\n').unwrap() + 1;
        let truncated = db.export_jsonl("source", None, first_line_bytes).unwrap();
        assert_eq!(truncated["truncated"], true);
        assert_eq!(truncated["lines_exported"], 1);
        assert_eq!(
            truncated["jsonl_text"].as_str().unwrap().len(),
            first_line_bytes
        );
        let import = db
            .import_jsonl("target", &format!("{text}{{invalid}}\n"))
            .unwrap();
        assert_eq!(
            import,
            json!({"ok":true,"imported_runs":1,"imported_events":2,"imported_snapshots":1,"skipped_lines":1})
        );
        assert_eq!(db.import_jsonl("target", text).unwrap()["skipped_lines"], 4);
        assert_eq!(db.export_jsonl("target", None, 32 * 1024).unwrap(), export);
        assert_eq!(db.verify_integrity("target").unwrap()["ok"], true);
        assert_eq!(db.stats("foreign")["runs_count"], 0);
    }

    #[test]
    fn pending_writes_flush_in_order_without_duplicate_events() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("qa-research.db");
        let db = ZeusResearchDb::open(&path).unwrap();
        let writer = Connection::open(&path).unwrap();
        writer.execute_batch("BEGIN IMMEDIATE").unwrap();
        let event = |ms| json!({"layer":"probes","epoch_ms":ms});
        assert!(db
            .append_event("owner", None, &event(1))
            .unwrap_err()
            .contains("queued"));
        assert_eq!(db.stats("owner")["pending_write_queue_len"], 1);
        assert_eq!(
            db.flush_pending_writes("owner").unwrap()["flushed_pending_writes"],
            0
        );
        writer.execute_batch("COMMIT").unwrap();
        db.append_event("owner", None, &event(2)).unwrap();
        let stats = db.stats("owner");
        assert_eq!(stats["pending_write_queue_len"], 0);
        assert_eq!(stats["flushed_pending_writes"], 1);
        assert_eq!(stats["events_count"], 2);
        let events = db
            .query_events_cursor("owner", Some("probes"), None, None, 10)
            .unwrap();
        assert_eq!(events["items"][0]["event_epoch_ms"], 1);
        assert_eq!(events["items"][1]["event_epoch_ms"], 2);
    }

    #[test]
    fn migrates_legacy_event_times_and_never_matches_a_timer_to_collection_time() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("qa-research.db");
        let legacy = Connection::open(&path).unwrap();
        legacy.execute_batch(BASE_SCHEMA).unwrap();
        legacy.execute_batch(
            r#"PRAGMA user_version=1;
             INSERT INTO runs (scope_key,run_id,kind,epoch_ms,summary_json,detail_bytes)
             VALUES ('scope','r1','observe',1000,'{}',2);
             INSERT INTO events (scope_key,run_id,layer,event_id,sub_kind,epoch_ms,payload_json)
             VALUES ('scope','r1','runs','timer','long_timer',700,
                       '{"fired_epoch_ms":990.0,"triggered_requests":[{"method":"GET","url":"https://example.test/api/item"}]}'),
                    ('scope','r1','runs','response','network_response',1000,
                       '{"method":"GET","url":"https://example.test/api/item"}');"#
        ).unwrap();
        drop(legacy);

        for _ in 0..2 {
            let db = ZeusResearchDb::open(&path).unwrap();
            let rows = db.query_sql(
                "scope", "SELECT event_id,epoch_ms,event_epoch_ms,collected_epoch_ms FROM v_events ORDER BY id", 0, 0
            ).unwrap();
            assert_eq!(
                rows["rows"],
                json!([["timer", 700, 700, 1000], ["response", 1000, null, 1000]])
            );
            let graph = db
                .traverse_event_graph("scope", Some("r1"), None, None, None, "both", 2, 20, true)
                .unwrap();
            assert_eq!(graph["nodes"].as_array().unwrap().len(), 2);
            assert_eq!(graph["edges"], json!([]));
        }
    }

    #[test]
    fn run_visibility_survives_migration_and_bundle_transfer_and_warns_on_divergence() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("research.sqlite");
        Connection::open(&path)
            .unwrap()
            .execute_batch(&BASE_SCHEMA.replace(
                "    initial_visibility TEXT, visibility_confounded INTEGER NOT NULL DEFAULT 0,\n",
                "",
            ))
            .unwrap();

        let db = ZeusResearchDb::open(&path).unwrap();
        for (id, details) in [
            ("left", json!({"initial_visibility":"visible"})),
            (
                "right",
                json!({"startup_timeline":{"initial_visibility":"hidden"},
                       "summary":{"visibility_confounded":true}}),
            ),
        ] {
            db.upsert_run(
                "scope",
                id,
                "observe",
                0,
                None,
                None,
                None,
                &details.to_string(),
                &[],
            )
            .unwrap();
            let persisted: (String, i64) = db
                .connection()
                .unwrap()
                .query_row(
                    "SELECT initial_visibility, visibility_confounded FROM runs
                     WHERE scope_key='scope' AND run_id=?1",
                    [id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .unwrap();
            let expected = if id == "left" {
                ("visible".to_owned(), 0)
            } else {
                ("hidden".to_owned(), 1)
            };
            assert_eq!(persisted, expected);
        }

        let bundle = db.export_bundle("scope", None, false, 64 * 1024).unwrap();
        db.import_bundle("imported", &bundle).unwrap();
        for scope in ["scope", "imported"] {
            let diff = db
                .find_first_divergence(scope, "left", "right", "signature")
                .unwrap()
                .unwrap();
            assert_eq!(
                diff["condition_warnings"],
                json!(["visibility_state_mismatch", "right_visibility_confounded"])
            );
        }
    }

    #[test]
    fn legacy_runs_migrate_and_build_mismatch_survives_reopen_and_bundle_transfer() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("research.sqlite");
        let legacy = Connection::open(&path).unwrap();
        legacy
            .execute_batch(&BASE_SCHEMA.replace("    build_id TEXT, git_commit TEXT,\n", ""))
            .unwrap();
        legacy
            .execute_batch(
                "PRAGMA user_version=1;
             INSERT INTO runs (scope_key,run_id,kind,epoch_ms,summary_json,detail_bytes)
             VALUES ('scope','legacy','observe',0,'{}',2);",
            )
            .unwrap();
        drop(legacy);
        {
            let db = ZeusResearchDb::open(&path).unwrap();
            for (id, build) in [("r1", "old"), ("r2", "new")] {
                db.upsert_run(
                    "scope",
                    id,
                    "observe",
                    0,
                    None,
                    None,
                    None,
                    &json!({"build_id":build,"git_commit":"abcdef123456"}).to_string(),
                    &[],
                )
                .unwrap();
            }
        }
        let db = ZeusResearchDb::open(&path).unwrap();
        let rows = db
            .query_sql(
                "scope",
                "SELECT build_id, git_commit FROM v_runs ORDER BY run_id",
                0,
                0,
            )
            .unwrap();
        assert_eq!(
            rows["rows"],
            json!([
                [null, null],
                ["old", "abcdef123456"],
                ["new", "abcdef123456"]
            ])
        );
        let bundle = db.export_bundle("scope", None, false, 64 * 1024).unwrap();
        db.import_bundle("imported", &bundle).unwrap();
        for scope in ["scope", "imported"] {
            for (left, right, expected) in [
                (
                    "r1",
                    "r2",
                    json!({"left_build_id":"old","right_build_id":"new","build_mismatch":true}),
                ),
                (
                    "legacy",
                    "r2",
                    json!({"left_build_id":null,"right_build_id":"new","build_mismatch":false}),
                ),
                (
                    "r1",
                    "r1",
                    json!({"left_build_id":"old","right_build_id":"old","build_mismatch":false}),
                ),
            ] {
                let diff = db
                    .find_first_divergence(scope, left, right, "signature")
                    .unwrap()
                    .unwrap();
                assert_eq!(diff["build_comparison"], expected);
                assert_eq!(diff["diverged"], false);
            }
        }
    }

    #[test]
    fn run_and_events_survive_sqlite_reopen_and_replace_atomically() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("research.sqlite");
        let run = json!({"run_id":"r1","summary":{"navigation_kind":"reload","degraded":true}});
        let event = json!({"layer":"network","nav_id":"n1","event_id":17,"request_id":"req"});
        let db = ZeusResearchDb::open(&path).unwrap();
        assert!(db.is_persistent());
        db.upsert_run(
            "scope",
            "r1",
            "observe",
            1,
            Some("n1"),
            None,
            None,
            &run.to_string(),
            &[event],
        )
        .unwrap();
        drop(db);

        let db = ZeusResearchDb::open(&path).unwrap();
        assert_eq!(
            db.get_run_json("scope", "r1").unwrap(),
            Some(run.to_string())
        );
        assert_eq!(db.get_run_json("other", "r1").unwrap(), None);
        assert_eq!(
            db.query_sql(
                "scope",
                "SELECT e.event_id,e.request_id,r.navigation_kind,r.degraded
             FROM v_events AS e JOIN v_runs AS r USING (run_id)",
                0,
                0
            )
            .unwrap()["rows"],
            json!([["17", "req", "reload", 1]])
        );
        db.upsert_run(
            "scope",
            "r1",
            "observe",
            1,
            None,
            None,
            None,
            &run.to_string(),
            &[],
        )
        .unwrap();
        assert_eq!(db.stats("scope")["events_count"], 0);
        assert_eq!(db.stats("scope")["runs_count"], 1);
    }

    #[test]
    fn blob_pages_preserve_bytes_and_scope() {
        let db = ZeusResearchDb::open_in_memory().unwrap();
        let text = db
            .put_blob(
                "scope",
                "cdp_response",
                Some("application/json"),
                Some("utf-8"),
                None,
                None,
                &json!({"sample":true}),
                "aé!".as_bytes(),
            )
            .unwrap();
        let text = id(&text, "blob_id");
        let page = db.get_blob_page("scope", text, 1, 2).unwrap().unwrap();
        assert_eq!(page["encoding"], "utf-8");
        assert_eq!(page["content"], "é");
        assert_eq!(page["total_bytes"], 4);
        assert_eq!(page["returned_bytes"], 2);
        assert_eq!(page["has_more"], true);
        assert_eq!(page["next_offset"], 3);
        assert_eq!(page["meta"]["sample"], true);
        assert_eq!(
            db.get_blob_page("scope", text, 1, 1).unwrap().unwrap()["content"],
            "ww=="
        );
        assert_eq!(db.get_blob_page("other", text, 0, 0).unwrap(), None);
        let binary = db
            .put_blob(
                "scope",
                "body",
                Some("application/octet-stream"),
                None,
                None,
                None,
                &Value::Null,
                &[0, 255, 65],
            )
            .unwrap();
        let tail = db
            .get_blob_page("scope", id(&binary, "blob_id"), 2, 0)
            .unwrap()
            .unwrap();
        assert_eq!(tail["encoding"], "base64");
        assert_eq!(tail["content"], "QQ==");
        assert_eq!(tail["has_more"], false);
        assert!(tail["next_offset"].is_null());
        assert_eq!(
            db.list_blobs("scope", Some("body"), 1, 0).unwrap()["returned"],
            1
        );
    }

    #[test]
    fn snapshots_distinguish_zero_absent_and_null() {
        let db = ZeusResearchDb::open_in_memory().unwrap();
        let left = db
            .save_snapshot(
                "scope",
                Some("before"),
                None,
                None,
                &json!({"left":0,"number":3,"nullable":null}),
            )
            .unwrap();
        let right = db
            .save_snapshot("scope", None, None, None, &json!({"right":0,"number":0}))
            .unwrap();
        let left = id(&left, "snapshot_id");
        let right = id(&right, "snapshot_id");
        assert_eq!(db.list_snapshots("scope", 1, 0).unwrap()["has_more"], true);
        assert_eq!(
            db.get_snapshot("scope", left).unwrap().unwrap()["state"]["left"],
            0
        );
        let diff = db
            .diff_snapshots("scope", left, right, None)
            .unwrap()
            .unwrap();
        let lookup = |path: &str| {
            diff["rows"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["path"] == path)
                .unwrap()
        };
        assert_eq!(lookup("/left")["status"], "missing_right");
        assert_eq!(lookup("/left")["left"], 0);
        assert_eq!(lookup("/right")["status"], "missing_left");
        assert_eq!(lookup("/right")["right"], 0);
        assert_eq!(lookup("/number")["delta"], -3);
        assert!(lookup("/nullable").get("left").unwrap().is_null());
        assert!(lookup("/nullable").get("right").is_none());
        let missing = db
            .diff_snapshots("scope", left, right, Some("/nobody"))
            .unwrap()
            .unwrap();
        assert_eq!(missing["rows"][0]["status"], "both_missing");
    }

    #[test]
    fn saved_queries_and_bundle_round_trip_into_the_callers_scope() {
        let db = ZeusResearchDb::open_in_memory().unwrap();
        db.save_query("source", "runs", "SELECT * FROM runs", None)
            .unwrap();
        db.save_query(
            "source",
            "runs",
            "SELECT count(*) FROM runs",
            Some("counts"),
        )
        .unwrap();
        db.upsert_run(
            "source",
            "r1",
            "trial",
            0,
            None,
            None,
            None,
            "{}",
            &[json!({"layer":"test","event_id":"e1"})],
        )
        .unwrap();
        db.upsert_run("source", "r2", "trial", 1, None, None, None, "{}", &[])
            .unwrap();
        db.save_snapshot("source", None, None, None, &json!(0))
            .unwrap();
        let blob = db
            .put_blob(
                "source",
                "raw",
                None,
                Some("binary"),
                None,
                None,
                &json!({}),
                &[1, 2, 3, 4],
            )
            .unwrap();
        let blob = id(&blob, "blob_id");
        let bundle = db
            .export_bundle("source", Some(&["r1".into()]), true, 4096)
            .unwrap();
        let small = db
            .export_bundle("source", Some(&["r1".into()]), false, 4096)
            .unwrap();
        let capped = db
            .export_bundle(
                "source",
                Some(&["r1".into()]),
                true,
                small.to_string().len() + 20,
            )
            .unwrap();
        assert_eq!(capped["blobs_truncated"], true);
        assert_eq!(capped["blobs"], json!([]));

        let mut bad_bundle = bundle.clone();
        bad_bundle["blobs"][0]["content"] = json!("??");
        assert!(db.import_bundle("destination", &bad_bundle).is_err());
        assert_eq!(db.stats("destination")["runs_count"], 0);
        for _ in 0..2 {
            let counts = db.import_bundle("destination", &bundle).unwrap();
            for key in [
                "runs_imported",
                "events_imported",
                "snapshots_imported",
                "queries_imported",
                "blobs_imported",
            ] {
                assert_eq!(counts[key], 1);
            }
        }
        assert_eq!(db.stats("destination")["events_count"], 1);
        assert_eq!(db.stats("source")["runs_count"], 2);
        assert_eq!(db.stats("destination")["runs_count"], 1);
        assert_eq!(
            db.get_blob_page("destination", blob, 0, 0)
                .unwrap()
                .unwrap()["content"],
            "AQIDBA=="
        );
        assert_eq!(
            db.list_queries("destination").unwrap()["queries"][0]["description"],
            "counts"
        );
        assert_eq!(
            db.delete_query("destination", "runs").unwrap()["deleted"],
            true
        );
        assert_eq!(
            db.delete_query("destination", "runs").unwrap()["deleted"],
            false
        );
        assert_eq!(
            db.list_queries("source").unwrap()["queries"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        for i in 0..64 {
            db.save_query("another", &i.to_string(), "SELECT 1", None)
                .unwrap();
        }
        assert!(db
            .save_query("another", "overflow", "SELECT 1", None)
            .is_err());
        assert!(db.import_bundle("another", &bundle).is_err());
        assert_eq!(db.stats("another")["runs_count"], 0);
    }

    #[test]
    fn async_causality_survives_reopen_and_distinguishes_reverse_evidence() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("async.sqlite");
        let event = |id, parent, kind, phase, async_id, certainty| {
            json!({
                "layer":"async_causality","event_id":id,"parent_event_id":parent,
                "async_kind":kind,"phase":phase,"async_id":async_id,"causal_certainty":certainty,
                "async_stack_source":"page_observer","delay_ms":0,"epoch_ms":10
            })
        };
        let events = [
            event(
                "register",
                Some("missing"),
                "timer",
                "registered",
                "t1",
                "direct",
            ),
            event("timer", None, "timer", "executed", "t1", "confirmed"),
            event(
                "micro",
                Some("timer"),
                "microtask",
                "executed",
                "m1",
                "direct",
            ),
            event("raf", Some("micro"), "raf", "executed", "f1", "direct"),
            event(
                "port",
                Some("raf"),
                "message_channel",
                "executed",
                "p1",
                "direct",
            ),
            event(
                "listen",
                Some("port"),
                "event_listener",
                "executed",
                "l1",
                "direct",
            ),
            json!({"event_id":"response","parent_event_id":"listen","causal_certainty":"confirmed",
                "sub_kind":"network_response","epoch_ms":20,"method":"GET","url":"https://example.test/api"}),
            json!({"event_id":"legacy","sub_kind":"long_timer","epoch_ms":14,"fired_epoch_ms":14,
                "triggered_requests":[{"method":"GET","url":"https://example.test/api"}]}),
            event(
                "guessed",
                Some("timer"),
                "microtask",
                "executed",
                "m2",
                "inferred",
            ),
        ];
        let db = ZeusResearchDb::open(&path).unwrap();
        db.upsert_run(
            "scope",
            "r1",
            "observe",
            14,
            Some("nav1"),
            None,
            None,
            "{}",
            &events,
        )
        .unwrap();
        db.upsert_run(
            "scope",
            "r2",
            "observe",
            14,
            Some("nav1"),
            None,
            None,
            "{}",
            &[event(
                "missing",
                None,
                "timer",
                "registered",
                "t1",
                "direct",
            )],
        )
        .unwrap();
        drop(db);
        let db = ZeusResearchDb::open(&path).unwrap();
        assert_eq!(
            db.query_sql(
                "scope",
                "SELECT event_id, json_extract(payload_json,'$.async_id')
            FROM v_events WHERE run_id='r1' AND layer='async_causality' AND event_id='timer'",
                20,
                0
            )
            .unwrap()["rows"],
            json!([["timer", "t1"]])
        );
        let graph = |seed, correlated| {
            db.traverse_event_graph(
                "scope",
                Some("r1"),
                Some(seed),
                None,
                None,
                "reverse",
                6,
                20,
                correlated,
            )
            .unwrap()
        };
        let confirmed = graph("response", false);
        let edges = confirmed["edges"].as_array().unwrap();
        assert_eq!(edges.len(), 6);
        assert!(edges
            .iter()
            .all(|edge| edge["causal_certainty"] == "confirmed"));
        assert!(edges
            .iter()
            .any(|edge| edge["basis"] == "async_id" && edge["from"] == "register"));
        assert!(confirmed["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|node| node["event_id"] == "register" && node["parent_status"] == "unresolved"));
        let inferred = graph("response", true);
        assert!(inferred["edges"]
            .as_array()
            .unwrap()
            .iter()
            .any(|edge| edge["from"] == "legacy"
                && edge["edge_kind"] == "correlated"
                && edge["causal_certainty"] == "inferred"));
        assert!(graph("guessed", true)["edges"]
            .as_array()
            .unwrap()
            .is_empty());
    }

    #[test]
    fn high_volume_async_job_persists_registration_ancestry_across_flushes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("async-burst.sqlite");
        let db = ZeusResearchDb::open(&path).unwrap();
        let event = |id: &str, parent: Option<&str>, epoch, kind| {
            json!({
                "layer":"async_causality","sub_kind":kind,"event_id":id,
                "parent_event_id":parent,"epoch_ms":epoch,"causal_certainty":"direct"
            })
        };
        let mut registration = event(
            "registration",
            Some("registration-parent"),
            0,
            "event_listener",
        );
        registration["phase"] = json!("registered");
        registration["async_kind"] = json!("event_listener");
        registration["async_id"] = json!("listener");
        let mut first = vec![event("registration-parent", None, 0, "timer"), registration];
        let mut second = Vec::new();
        for i in 0..21_000 {
            let row = event(&format!("transient-{i}"), None, i + 1, "microtask");
            if i < 10_000 {
                first.push(row);
            } else {
                second.push(row);
            }
        }
        second.push(event("dispatch", None, 21_001, "event_dispatch"));
        let mut callback = event("final", Some("dispatch"), 21_001, "event_listener");
        callback["registration_event_id"] = json!("registration");
        callback["registration_parent_event_id"] = json!("registration-parent");
        callback["phase"] = json!("executed");
        callback["async_kind"] = json!("event_listener");
        callback["async_id"] = json!("listener");
        second.push(callback);
        let total = first.len() + second.len();
        let job = |state: &str, count| ObserveJob {
            job_id: "burst".into(),
            state: state.into(),
            started_epoch_ms: 0,
            updated_epoch_ms: 21_001,
            tab_id: Some("tab".into()),
            nav_id: Some("nav".into()),
            completeness: json!({"async_lifecycle":{
                "total_events":count,"acquired_count":count,"dropped_count":0,
                "capture_completed":state == "completed","lossless":true,
                "truncated":false,"cdp_segments_retained":0
            }}),
            meta: json!({}),
        };
        db.upsert_job_with_async("scope", job("running", first.len()), vec![], first)
            .unwrap();
        db.upsert_job_with_async("scope", job("completed", total), vec![], second)
            .unwrap();
        drop(db);
        let db = ZeusResearchDb::open(&path).unwrap();
        let job = db.get_job("scope", "burst").unwrap().unwrap();
        let report = &job["completeness"]["async_lifecycle"];
        assert_eq!(report["persisted_event_count"], total);
        assert_eq!(report["unpersisted_event_count"], 0);
        assert_eq!(report["lossless"], true);
        let graph = db
            .traverse_event_graph(
                "scope",
                Some("burst"),
                Some("final"),
                None,
                None,
                "reverse",
                6,
                20,
                false,
            )
            .unwrap();
        let nodes = graph["nodes"].as_array().unwrap();
        assert_eq!(nodes.len(), 4);
        assert!(nodes
            .iter()
            .any(|node| node["event_id"] == "registration-parent"));
        let edges = graph["edges"].as_array().unwrap();
        assert!(edges
            .iter()
            .any(|edge| edge["from"] == "registration" && edge["to"] == "final"));
        assert!(edges
            .iter()
            .any(|edge| edge["from"] == "registration-parent" && edge["to"] == "registration"));
        assert_eq!(graph["truncated"], false);
    }

    #[test]
    fn event_graph_exact_reverse_ancestry_survives_neighborhood_cap() {
        let db = ZeusResearchDb::open_in_memory().unwrap();
        let mut events: Vec<_> = (0..4097)
            .map(|index| json!({"event_id":format!("unrelated-{index}"),"epoch_ms":index}))
            .collect();
        events.push(json!({"event_id":"ancestor-0","epoch_ms":4097}));
        for index in 1..=5 {
            events.push(json!({
                "event_id":format!("ancestor-{index}"),
                "parent_event_id":format!("ancestor-{}", index - 1),
                "epoch_ms":4097 + index
            }));
        }
        db.upsert_run("scope", "r1", "observe", 0, None, None, None, "{}", &events)
            .unwrap();
        let graph = db
            .traverse_event_graph(
                "scope",
                Some("r1"),
                Some("ancestor-5"),
                None,
                None,
                "reverse",
                5,
                20,
                false,
            )
            .unwrap();
        let completeness = &graph["completeness"];
        assert_eq!(completeness["returned_nodes"], 6);
        assert_eq!(completeness["returned_edges"], 5);
        assert_eq!(completeness["seed_ancestry_complete"], true);
        assert_eq!(completeness["neighborhood_capped"], true);
        assert_eq!(completeness["depth_capped"], false);
        assert_eq!(completeness["node_limit_capped"], false);
        assert_eq!(completeness["byte_budget_capped"], false);
    }

    #[test]
    fn event_graph_does_not_link_media_sessions_across_runs() {
        let db = ZeusResearchDb::open_in_memory().unwrap();
        db.upsert_run(
            "scope",
            "run-a",
            "observe",
            1,
            Some("nav1"),
            Some("tab1"),
            None,
            "{}",
            &[json!({"event_id":"append","sub_kind":"buffer_append","epoch_ms":1,"session_id":"s1"})],
        )
        .unwrap();
        db.upsert_run(
            "scope",
            "run-b",
            "observe",
            172_800_001,
            Some("nav1"),
            Some("tab1"),
            None,
            "{}",
            &[json!({"event_id":"play","sub_kind":"media_pipeline","epoch_ms":172_800_001,"playback_session_id":"s1"})],
        )
        .unwrap();

        let graph = db
            .traverse_event_graph(
                "scope",
                None,
                Some("play"),
                None,
                None,
                "reverse",
                3,
                20,
                true,
            )
            .unwrap();
        assert_eq!(graph["completeness"]["total_nodes_in_scope"], 2);
        let nodes = graph["nodes"].as_array().unwrap();
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0]["node_id"], "play");
        assert_eq!(graph["edges"], json!([]));
    }

    #[test]
    fn event_graph_traverses_scoped_evidence_in_both_directions() {
        let db = ZeusResearchDb::open_in_memory().unwrap();
        let events = [
            json!({"event_id":"transition","sub_kind":"spa_transition","epoch_ms":5}),
            json!({"event_id":"timer","sub_kind":"long_timer","epoch_ms":6,"fired_epoch_ms":20,
                    "triggered_requests":[{"method":"get","url":"https://example.test/api?ignore=1"}]}),
            json!({"event_id":"response","sub_kind":"network_response","epoch_ms":40,"started_epoch_ms":21,
                    "method":"GET","origin":"https://example.test","path":"/api","request_id":"req1","media_session_id":"s1"}),
            json!({"event_id":"failure","sub_kind":"network_failure","epoch_ms":41,"request_id":"req2"}),
            json!({"event_id":"trace","sub_kind":"scriptlet_trace","epoch_ms":42,"request_id":"req1",
                    "correlation_status":"matched_unique"}),
            json!({"event_id":"ambiguous","sub_kind":"scriptlet_trace","epoch_ms":43,"request_id":"req1",
                    "correlation_status":"ambiguous","candidate_request_ids":["req1","req2"]}),
            json!({"event_id":"read","sub_kind":"data_consumption","epoch_ms":44,"request_id":"req1",
                "correlation_status":"confirmed","media_session_id":"s1"}),
            json!({"event_id":"","sub_kind":"buffer_append","epoch_ms":45,"session_id":"s1","parent_event_id":"read"}),
            json!({"event_id":"play","sub_kind":"media_pipeline","epoch_ms":46,"playback_session_id":"s1"}),
            json!({"event_id":"nearby","sub_kind":"network_response","epoch_ms":47,"method":"GET","url":"https://example.test/other"}),
            json!({"event_id":"inferred_read","sub_kind":"data_consumption","epoch_ms":48,
                "correlation_status":"inferred","candidate_request_ids":["req1","req3"]}),
            json!({"event_id":"legacy_read","sub_kind":"data_consumption","epoch_ms":49,"request_id":"req1"}),
            json!({"event_id":"unknown_read","sub_kind":"data_consumption","epoch_ms":50,"correlation_status":"unknown"}),
            json!({"event_id":"retry_response","sub_kind":"network_response","epoch_ms":51,"request_id":"req3"}),
        ];
        for scope in ["owner", "other"] {
            db.upsert_run(
                scope,
                "r1",
                "observe",
                0,
                Some("nav1"),
                None,
                None,
                "{}",
                &events,
            )
            .unwrap();
        }
        let graph = |seed, direction, depth, limit, correlated| {
            db.traverse_event_graph(
                "owner",
                None,
                Some(seed),
                None,
                None,
                direction,
                depth,
                limit,
                correlated,
            )
            .unwrap()
        };
        let has_edge =
            |graph: &Value, from: &str, to: &str, basis: &str, kind: &str, confidence: &str| {
                graph["edges"].as_array().unwrap().iter().any(|edge| {
                    edge["from"] == from
                        && edge["to"] == to
                        && edge["basis"] == basis
                        && edge["edge_kind"] == kind
                        && edge["confidence"] == confidence
                })
            };
        let forward = graph("timer", "forward", 6, 200, true);
        assert_eq!(forward["seed_node_ids"], json!(["timer"]));
        assert_eq!(
            forward["completeness"]["total_nodes_in_scope"],
            events.len()
        );
        assert!(has_edge(
            &forward,
            "timer",
            "response",
            "timer_triggered_request",
            "correlated",
            "medium"
        ));
        assert!(has_edge(
            &forward,
            "response",
            "trace",
            "request_id",
            "direct",
            "high"
        ));
        assert!(has_edge(
            &forward,
            "trace",
            "read",
            "request_id",
            "direct",
            "high"
        ));
        assert!(has_edge(
            &forward,
            "response",
            "read",
            "request_id",
            "direct",
            "high"
        ));
        assert!(has_edge(
            &forward,
            "response",
            "inferred_read",
            "ambiguous_request_candidates",
            "ambiguous",
            "low"
        ));
        assert!(has_edge(
            &forward,
            "response",
            "legacy_read",
            "unconfirmed_request_id",
            "correlated",
            "medium"
        ));
        let direct = graph("response", "forward", 3, 80, false);
        for id in ["inferred_read", "legacy_read", "unknown_read"] {
            assert!(!direct["nodes"]
                .as_array()
                .unwrap()
                .iter()
                .any(|node| node["node_id"] == id));
        }
        assert!(has_edge(
            &graph("inferred_read", "reverse", 1, 80, true),
            "retry_response",
            "inferred_read",
            "ambiguous_request_candidates",
            "ambiguous",
            "low"
        ));
        assert!(has_edge(
            &forward,
            "response",
            "read",
            "media_session_sequence",
            "correlated",
            "medium"
        ));
        assert!(!forward["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|node| node["node_id"] == "nearby"));
        let append = forward["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|node| node["sub_kind"] == "buffer_append")
            .unwrap()["node_id"]
            .as_str()
            .unwrap();
        assert!(append.starts_with("ev_"));
        assert!(has_edge(
            &forward,
            "read",
            append,
            "parent_event_id",
            "direct",
            "high"
        ));
        assert!(has_edge(
            &forward,
            append,
            "play",
            "media_session_sequence",
            "correlated",
            "medium"
        ));

        let reverse = graph("response", "reverse", 3, 80, true);
        assert!(has_edge(
            &reverse,
            "transition",
            "response",
            "nav_transition_sequence",
            "correlated",
            "medium"
        ));
        assert!(has_edge(
            &reverse,
            "ambiguous",
            "response",
            "ambiguous_request_candidates",
            "ambiguous",
            "low"
        ));
        assert!(!reverse["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|node| node["node_id"] == "trace"));
        let both = graph("response", "both", 3, 80, true);
        assert!(has_edge(
            &both,
            "ambiguous",
            "failure",
            "ambiguous_request_candidates",
            "ambiguous",
            "low"
        ));
        assert!(has_edge(
            &both,
            "response",
            "trace",
            "request_id",
            "direct",
            "high"
        ));
        let direct = graph("response", "both", 6, 80, false);
        assert!(direct["edges"]
            .as_array()
            .unwrap()
            .iter()
            .all(|edge| edge["edge_kind"] == "direct"));
        assert_eq!(direct["completeness"]["returned_nodes"], 4);
        assert_eq!(
            graph(append, "reverse", 1, 2, false)["seed_node_ids"],
            json!([append])
        );
        let limited = graph("timer", "forward", 0, 200, true);
        assert_eq!(limited["max_depth"], 1);
        assert_eq!(limited["completeness"]["returned_nodes"], 2);
        assert_eq!(limited["truncated"], true);
        assert_eq!(graph("timer", "forward", 6, 1, true)["truncated"], true);
        let missing = db
            .traverse_event_graph(
                "owner",
                Some("r2"),
                Some("response"),
                None,
                None,
                "both",
                3,
                80,
                true,
            )
            .unwrap();
        assert_eq!(missing["completeness"]["total_nodes_in_scope"], 0);
    }

    #[test]
    fn first_divergence_reports_structural_changes_and_capture_completeness() {
        let db = ZeusResearchDb::open_in_memory().unwrap();
        let event = |id: &str, epoch: i64, status: i32| json!({"layer":"runs","sub_kind":"network_response","event_id":id,"epoch_ms":epoch,"status":status});
        let record = |scope, run, degraded, events: &[Value]| {
            db.upsert_run(
                scope,
                run,
                "observe",
                0,
                None,
                None,
                None,
                &json!({"summary":{"degraded":degraded}}).to_string(),
                events,
            )
            .unwrap();
        };
        let baseline = [event("one", 10, 200), event("two", 20, 200)];
        record("scope", "r1", false, &baseline);
        record(
            "scope",
            "r2",
            false,
            &[event("three", 100, 200), event("four", 200, 200)],
        );
        record(
            "scope",
            "r3",
            true,
            &[
                event("five", 110, 200),
                event("six", 220, 503),
                json!({"layer":"runs","sub_kind":"long_timer","epoch_ms":230,"status":"fired"}),
            ],
        );
        record("other", "r4", false, &baseline);
        let compare = |left, right, align| {
            db.find_first_divergence("scope", left, right, align)
                .unwrap()
        };
        let same = compare("r1", "r2", "signature").unwrap();
        assert_eq!(same["diverged"], false);
        assert_eq!(same["matched_prefix_len"], 2);
        assert_eq!(same["first_divergence"], Value::Null);
        let changed = compare("r1", "r3", "").unwrap();
        assert_eq!(changed["diverged"], true);
        assert_eq!(changed["matched_prefix_len"], 1);
        assert_eq!(
            changed["shared_prefix_tail"][0]["left_event"]["event_id"],
            "one"
        );
        let mismatch = &changed["first_divergence"];
        assert_eq!(mismatch["index"], 1);
        assert_eq!(mismatch["kind"], "signature_mismatch");
        assert_eq!(
            mismatch["field_diffs"],
            json!([
                {"path":"/status","status":"changed","left":200,"right":503,"delta":303}
            ])
        );
        assert_eq!(
            changed["completeness"],
            json!({
                "left_degraded":false,"right_degraded":true,"left_event_count":2,"right_event_count":3
            })
        );
        let extra = compare("r1", "r3", "sub_kind").unwrap();
        assert_eq!(extra["first_divergence"]["index"], 2);
        assert_eq!(extra["first_divergence"]["kind"], "extra_in_right");
        assert_eq!(extra["first_divergence"]["left_event"], Value::Null);
        assert_eq!(
            compare("r3", "r1", "sub_kind").unwrap()["first_divergence"]["kind"],
            "missing_in_right"
        );
        assert!(compare("r1", "r4", "signature").is_none());
    }

    #[test]
    fn first_divergence_filters_long_runs_before_limiting_and_aligns_at_anchor() {
        let db = ZeusResearchDb::open_in_memory().unwrap();
        let mut events: Vec<_> = (0..1000)
            .map(|index| {
                let kind = match index {
                    595 => "media_play",
                    600 => "media_stall",
                    _ => "media_sample",
                };
                json!({
                    "layer":"media","sub_kind":kind,"event_id":format!("event-{index}"),
                    "epoch_ms":index,"t_ms":index,"spa_nav_seq":1,"status":"ok",
                    "media_session_id":if (590..610).contains(&index) { "s2" } else { "s1" }
                })
            })
            .collect();
        db.upsert_run(
            "scope", "left", "observe", 0, None, None, None, "{}", &events,
        )
        .unwrap();
        events[600]["status"] = json!("failed");
        db.upsert_run(
            "scope", "right", "observe", 0, None, None, None, "{}", &events,
        )
        .unwrap();

        let mut filter = DivergenceFilter {
            media_session_id: Some("s2".into()),
            ..Default::default()
        };
        let compare = |align, filter: &DivergenceFilter| {
            db.find_first_divergence_filtered("scope", "left", "right", align, filter)
                .unwrap()
                .unwrap()
        };
        let result = compare("semantic", &filter);
        assert_eq!(result["left_total_events"], 20);
        assert_eq!(result["right_total_events"], 20);
        assert_eq!(result["condition_warnings"], json!([]));
        assert_eq!(result["first_divergence"]["index"], 10);
        assert_eq!(
            result["first_divergence"]["left_event"]["node_id"],
            "event-600"
        );
        assert_eq!(
            result["first_divergence"]["right_event"]["node_id"],
            "event-600"
        );

        filter.anchor_sub_kind = Some("media_play".into());
        for align in ["semantic", "signature"] {
            let anchored = compare(align, &filter);
            assert_eq!(anchored["anchor_offset_left"], 5);
            assert_eq!(anchored["anchor_offset_right"], 5);
            assert_eq!(anchored["matched_prefix_len"], 5);
            assert_eq!(
                anchored["first_divergence"]["left_event"]["node_id"],
                "event-600"
            );
        }

        filter.sub_kinds = vec!["media_stall".into(), "media_sample".into()];
        filter.spa_nav_seq = Some(1);
        filter.after_t_ms = Some(600.0);
        filter.max_events = Some(1);
        let limited = compare("semantic", &filter);
        assert_eq!(limited["left_total_events"], 10);
        assert_eq!(limited["right_total_events"], 10);
        assert_eq!(limited["anchor_offset_left"], Value::Null);
        assert_eq!(limited["anchor_offset_right"], Value::Null);
        assert_eq!(
            limited["condition_warnings"],
            json!(["left_sequence_truncated", "right_sequence_truncated"])
        );
        assert_eq!(
            limited["first_divergence"]["left_event"]["node_id"],
            "event-600"
        );
    }

    #[test]
    fn semantic_first_divergence_aligns_past_an_insertion_and_reports_conditions() {
        let db = ZeusResearchDb::open_in_memory().unwrap();
        let event = |id, epoch, status: Value, route| {
            json!({"layer":"network","sub_kind":"network_response","event_id":id,
                "epoch_ms":epoch,"status":status,"request_url_hint":route})
        };
        let left = [
            event("start", 10, json!(200), "/start"),
            event("media", 20, json!(200), "/media"),
            event("result", 30, json!(200), "/result"),
            event("done", 40, json!(200), "/done"),
        ];
        let mut right = vec![
            event(
                "start-b",
                100,
                json!("200"),
                "https://example.test/start?cache=b",
            ),
            event(
                "media-b",
                200,
                json!(200),
                "https://example.test/media#hash",
            ),
            json!({"layer":"runs","sub_kind":"long_timer","event_id":"extra","epoch_ms":250}),
            event("result-b", 300, json!(503), "/result"),
            event("done-b", 400, json!(200), "/done"),
        ];
        right[1].as_object_mut().unwrap().remove("request_url_hint");
        right[1]["path"] = json!("/media");
        for (id, build, navigation, events) in [
            ("r1", "left", "full_load", left.as_slice()),
            ("r2", "right", "spa_transition", right.as_slice()),
        ] {
            db.upsert_run(
                "scope",
                id,
                "observe",
                0,
                None,
                None,
                None,
                &json!({"build_id":build,"summary":{"degraded":true,"navigation_kind":navigation}})
                    .to_string(),
                events,
            )
            .unwrap();
        }
        let comparison = db
            .find_first_divergence("scope", "r1", "r2", "semantic")
            .unwrap()
            .unwrap();
        assert_eq!(comparison["aligned_pairs_count"], 3);
        assert_eq!(comparison["first_divergence"]["kind"], "inserted");
        assert_eq!(
            comparison["first_divergence"]["right_event"]["node_id"],
            "extra"
        );
        assert_eq!(comparison["first_replacement"]["kind"], "replaced");
        assert_eq!(comparison["first_replacement"]["left_index"], 2);
        assert_eq!(comparison["first_replacement"]["right_index"], 3);
        assert_eq!(
            comparison["first_replacement"]["left_event"]["node_id"],
            "result"
        );
        assert_eq!(
            comparison["first_replacement"]["right_event"]["node_id"],
            "result-b"
        );
        assert_eq!(
            comparison["first_replacement"]["field_diffs"][0]["path"],
            "/status"
        );
        assert_eq!(comparison["left_only_events"].as_array().unwrap().len(), 1);
        assert_eq!(comparison["right_only_events"].as_array().unwrap().len(), 2);
        assert_eq!(
            comparison["condition_warnings"],
            json!([
                "build_id_mismatch",
                "navigation_kind_mismatch",
                "left_run_degraded",
                "right_run_degraded"
            ])
        );
        let reverse = db
            .find_first_divergence("scope", "r2", "r1", "semantic")
            .unwrap()
            .unwrap();
        assert_eq!(reverse["first_divergence"]["kind"], "deleted");
        let long = vec![left[0].clone(); 257];
        db.upsert_run("scope", "r3", "observe", 0, None, None, None, "{}", &long)
            .unwrap();
        let bounded = db
            .find_first_divergence("scope", "r3", "r3", "semantic")
            .unwrap()
            .unwrap();
        assert_eq!(bounded["diverged"], false);
        assert_eq!(bounded["aligned_pairs_count"], 256);
        assert_eq!(bounded["left_total_events"], 257);
        assert_eq!(
            bounded["condition_warnings"],
            json!(["left_sequence_truncated", "right_sequence_truncated"])
        );
    }

    #[test]
    fn media_lifecycle_graph_preserves_causal_evidence_and_compares_structurally() {
        let db = ZeusResearchDb::open_in_memory().unwrap();
        let record = |run, id, epoch, session, op, certainty, basis| {
            db.upsert_run(
                "scope",
                run,
                "observe",
                0,
                None,
                None,
                None,
                "{}",
                &[
                    json!({"layer":"runs","sub_kind":"media_pipeline","kind":"media_lifecycle",
                    "event_id":id,"epoch_ms":epoch,"playback_session_id":session,
                    "op":op,"status":"ok","causal_certainty":certainty,"causal_basis":basis}),
                ],
            )
            .unwrap();
        };
        record(
            "left",
            "lifecycle1",
            10,
            "s1",
            "attach_src",
            "confirmed",
            "object_url_binding",
        );
        record(
            "same",
            "lifecycle2",
            30,
            "s9",
            "attach_src",
            "confirmed",
            "object_url_binding",
        );
        record(
            "changed",
            "lifecycle3",
            50,
            "s9",
            "reinit_src",
            "unknown",
            "untracked_src_url",
        );
        let graph = db
            .traverse_event_graph(
                "scope",
                None,
                Some("lifecycle1"),
                None,
                None,
                "forward",
                1,
                10,
                false,
            )
            .unwrap();
        let node = &graph["nodes"][0];
        assert_eq!(node["kind"], "media_lifecycle");
        assert_eq!(node["media_session_id"], "s1");
        assert_eq!(node["causal_certainty"], "confirmed");
        assert_eq!(node["causal_basis"], "object_url_binding");

        let compare = |right, align| {
            db.find_first_divergence("scope", "left", right, align)
                .unwrap()
                .unwrap()
        };
        assert_eq!(compare("same", "signature")["diverged"], false);
        assert_eq!(compare("changed", "sub_kind")["diverged"], false);
        let result = compare("changed", "signature");
        let divergence = &result["first_divergence"];
        assert_eq!(divergence["index"], 0);
        assert_eq!(divergence["left_signature"]["op"], "attach_src");
        assert_eq!(divergence["right_signature"]["op"], "reinit_src");
        assert_eq!(divergence["right_signature"]["causal_certainty"], "unknown");
        assert_eq!(
            divergence["right_signature"]["causal_basis"],
            "untracked_src_url"
        );
    }
}
