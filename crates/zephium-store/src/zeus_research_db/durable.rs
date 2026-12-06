use super::{
    db_error, now_ms, offset_i64, page, page_limit, read_text_json, select_rows, ZeusResearchDb,
};
use rusqlite::{params, Connection, Error, ErrorCode, OptionalExtension, Row};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};

const MAX_PENDING: usize = 64;
const EVENT_PAGE_BYTES: usize = 384 * 1024;
type Write = Box<dyn Fn(&mut Connection, &str) -> Result<(), WriteError> + Send>;

pub(super) enum WriteError {
    Sqlite(Error),
    Invalid(String),
}

impl From<Error> for WriteError {
    fn from(error: Error) -> Self {
        Self::Sqlite(error)
    }
}

impl From<String> for WriteError {
    fn from(error: String) -> Self {
        Self::Invalid(error)
    }
}

impl From<&str> for WriteError {
    fn from(error: &str) -> Self {
        error.to_owned().into()
    }
}

#[derive(Default)]
pub(super) struct PendingWrites {
    items: VecDeque<(String, Write)>,
    flushed: HashMap<String, u64>,
    failed: HashMap<String, u64>,
}

fn retryable(error: &WriteError) -> bool {
    matches!(error, WriteError::Sqlite(error)
        if matches!(error.sqlite_error_code(), Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked)))
}

pub(super) fn checksum(bytes: &[u8]) -> String {
    let hash = bytes.iter().fold(0xcbf29ce484222325u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
    });
    format!("{hash:016x}")
}

pub(super) fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS observe_jobs (
            job_id TEXT NOT NULL, scope_key TEXT NOT NULL, state TEXT NOT NULL,
            started_epoch_ms INTEGER NOT NULL, updated_epoch_ms INTEGER NOT NULL,
            tab_id TEXT, nav_id TEXT,
            completeness_json TEXT NOT NULL CHECK(json_valid(completeness_json)),
            meta_json TEXT NOT NULL CHECK(json_valid(meta_json)),
            PRIMARY KEY(scope_key,job_id)
         ) STRICT;
         CREATE INDEX IF NOT EXISTS observe_jobs_updated
             ON observe_jobs(scope_key,updated_epoch_ms,job_id);
         CREATE INDEX IF NOT EXISTS events_cursor ON events(scope_key,layer,run_id,id);",
    )?;
    for (table, payload) in [("runs", "summary_json"), ("blobs", "content")] {
        let has = |name: &str| {
            conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info(?1) WHERE name=?2)",
                params![table, name],
                |row| row.get::<_, bool>(0),
            )
        };
        if !has("pinned")? {
            conn.execute_batch(&format!(
                "ALTER TABLE {table} ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0"
            ))?;
        }
        if !has("checksum")? {
            conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN checksum TEXT"))?;
            let mut last_rowid = 0_i64;
            let mut read = conn.prepare(&format!(
                "SELECT rowid,CAST({payload} AS BLOB) FROM {table} WHERE rowid>?1 ORDER BY rowid LIMIT 1"
            ))?;
            let mut update =
                conn.prepare(&format!("UPDATE {table} SET checksum=?1 WHERE rowid=?2"))?;
            while let Some((rowid, hash)) = read
                .query_row([last_rowid], |row| {
                    Ok((row.get::<_, i64>(0)?, checksum(&row.get::<_, Vec<u8>>(1)?)))
                })
                .optional()?
            {
                update.execute(params![hash, rowid])?;
                last_rowid = rowid;
            }
        }
    }
    Ok(())
}

#[derive(Clone)]
pub struct ObserveJob {
    pub job_id: String,
    pub state: String,
    pub started_epoch_ms: i64,
    pub updated_epoch_ms: i64,
    pub tab_id: Option<String>,
    pub nav_id: Option<String>,
    pub completeness: Value,
    pub meta: Value,
}

fn job_row(row: &Row<'_>) -> rusqlite::Result<Value> {
    Ok(json!({
        "job_id":row.get::<_,String>(0)?, "status":row.get::<_,String>(1)?,
        "started_epoch_ms":row.get::<_,i64>(2)?, "updated_epoch_ms":row.get::<_,i64>(3)?,
        "tab_id":row.get::<_,Option<String>>(4)?, "nav_id":row.get::<_,Option<String>>(5)?,
        "completeness":read_text_json(row,6)?, "meta":read_text_json(row,7)?
    }))
}

const JOB_COLUMNS: &str =
    "job_id,state,started_epoch_ms,updated_epoch_ms,tab_id,nav_id,completeness_json,meta_json";

impl PendingWrites {
    fn flush(&mut self, conn: &mut Connection) {
        while let Some((scope, write)) = self.items.front() {
            match write(conn, scope) {
                Err(error) if retryable(&error) => break,
                Err(_) => *self.failed.entry(scope.clone()).or_default() += 1,
                Ok(()) => *self.flushed.entry(scope.clone()).or_default() += 1,
            }
            self.items.pop_front();
        }
    }
}

impl ZeusResearchDb {
    pub(super) fn write<T>(
        &self,
        scope: String,
        write: impl Fn(&mut Connection, &str) -> Result<T, WriteError> + Send + 'static,
    ) -> Result<T, String> {
        let mut conn = self.connection()?;
        let mut pending = self
            .pending
            .lock()
            .map_err(|_| "Research write queue unavailable.")?;
        pending.flush(&mut conn);
        if pending.items.is_empty() {
            match write(&mut conn, &scope) {
                Ok(result) => {
                    self.enforce_storage_budget(&mut conn).map_err(|error| {
                        format!("Research write committed; storage rotation failed. {error}")
                    })?;
                    return Ok(result);
                }
                Err(error) if retryable(&error) => {}
                Err(WriteError::Sqlite(error)) => return Err(db_error(error)),
                Err(WriteError::Invalid(error)) => return Err(error),
            }
        }
        if pending.items.len() >= MAX_PENDING {
            return Err("Research write queue is full. Write was not retained.".into());
        }
        pending.items.push_back((
            scope,
            Box::new(move |conn, scope| write(conn, scope).map(|_| ())),
        ));
        Err("Research write queued. Awaiting SQLite commit.".into())
    }

    pub fn flush_pending_writes(&self, scope_key: &str) -> Result<Value, String> {
        let mut conn = self.connection()?;
        self.pending
            .lock()
            .map_err(|_| "Research write queue unavailable.")?
            .flush(&mut conn);
        self.enforce_storage_budget(&mut conn)?;
        let mut result = json!({"ok":true});
        self.write_stats(scope_key, &mut result)?;
        Ok(result)
    }

    pub(super) fn write_stats(&self, scope: &str, result: &mut Value) -> Result<(), String> {
        let pending = self
            .pending
            .lock()
            .map_err(|_| "Research write queue unavailable.")?;
        result["pending_write_queue_len"] =
            json!(pending.items.iter().filter(|(key, _)| key == scope).count());
        result["flushed_pending_writes"] = json!(pending.flushed.get(scope).copied().unwrap_or(0));
        result["failed_pending_writes"] = json!(pending.failed.get(scope).copied().unwrap_or(0));
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn write_blob(
        &self,
        scope: &str,
        id: &str,
        kind: &str,
        mime: Option<&str>,
        encoding: Option<&str>,
        epoch_ms: i64,
        nav: Option<&str>,
        request: Option<&str>,
        meta: &Value,
        content: &[u8],
    ) -> Result<(), String> {
        let (id, kind) = (id.to_owned(), kind.to_owned());
        let (mime, encoding, nav, request) = (
            mime.map(str::to_owned),
            encoding.map(str::to_owned),
            nav.map(str::to_owned),
            request.map(str::to_owned),
        );
        let (meta, hash, bytes) = (meta.to_string(), checksum(content), content.to_vec());
        self.write(scope.to_owned(), move |conn, scope| {
            conn.execute(
                "INSERT INTO blobs (blob_id,scope_key,kind,mime,encoding,byte_len,epoch_ms,nav_id,request_id,meta_json,content,checksum)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)
                 ON CONFLICT(scope_key,blob_id) DO NOTHING",
                params![id,scope,kind,mime,encoding,bytes.len(),epoch_ms,nav,request,meta,bytes,hash],
            )?;
            Ok(())
        })
    }

    pub fn put_captured_body(
        &self,
        scope: &str,
        id: &str,
        meta: &Value,
        bytes: &[u8],
    ) -> Result<(), String> {
        self.write_blob(
            scope,
            id,
            "captured_body",
            meta["mime_type"].as_str(),
            (meta["is_binary"] != true).then_some("utf-8"),
            meta["epoch_ms"].as_i64().unwrap_or_else(now_ms),
            meta["nav_id"].as_str(),
            meta["request_id"].as_str(),
            meta,
            bytes,
        )
    }

    pub fn has_captured_body(&self, scope: &str, id: &str) -> Result<bool, String> {
        self.connection()?.query_row(
            "SELECT EXISTS(SELECT 1 FROM blobs WHERE scope_key=?1 AND blob_id=?2 AND kind='captured_body')",
            params![scope,id],|row| row.get(0),
        ).map_err(db_error)
    }

    pub fn get_captured_body(
        &self,
        scope: &str,
        id: &str,
    ) -> Result<Option<(Value, Vec<u8>)>, String> {
        self.connection()?.query_row(
            "SELECT meta_json,content FROM blobs WHERE scope_key=?1 AND blob_id=?2 AND kind='captured_body'",
            params![scope,id], |row| Ok((read_text_json(row,0)?,row.get(1)?)),
        ).optional().map_err(db_error)
    }

    pub fn list_captured_bodies(
        &self,
        scope: &str,
        query: Option<&str>,
        limit: usize,
        offset: usize,
        ring: &[Value],
    ) -> Result<Value, String> {
        let conn = self.connection()?;
        let ring = json!(ring).to_string();
        let source = "WITH bodies(id,epoch,meta) AS (
            SELECT blob_id,epoch_ms,json_set(meta_json,'$.storage_status','persisted_in_db')
                FROM blobs WHERE scope_key=?1 AND kind='captured_body'
            UNION ALL
            SELECT json_extract(value,'$.body_id'),json_extract(value,'$.epoch_ms'),
                json_set(value,'$.storage_status','in_memory')
            FROM json_each(?3) WHERE NOT EXISTS (SELECT 1 FROM blobs
                WHERE scope_key=?1 AND blob_id=json_extract(json_each.value,'$.body_id') AND kind='captured_body')
        )";
        let filter = "FROM bodies WHERE ?2 IS NULL OR instr(id,?2)>0
            OR instr(json_extract(meta,'$.mime_type'),?2)>0 OR instr(json_extract(meta,'$.url'),?2)>0";
        let total: u64 = conn
            .query_row(
                &format!("{source} SELECT count(*) {filter}"),
                params![scope, query, ring],
                |row| row.get(0),
            )
            .map_err(db_error)?;
        let mut rows = select_rows(
            &conn,
            &format!(
                "{source} SELECT meta {filter} ORDER BY epoch DESC,id DESC LIMIT ?4 OFFSET ?5"
            ),
            params![scope, query, ring, limit, offset_i64(offset)],
            |row| read_text_json(row, 0),
        )?;
        let mut bytes = 0;
        let kept = rows
            .iter()
            .take_while(|row| {
                bytes += row.to_string().len() + 1;
                bytes <= EVENT_PAGE_BYTES
            })
            .count();
        if kept == 0 && !rows.is_empty() {
            return Err("Captured-body metadata exceeds the page byte budget.".into());
        }
        rows.truncate(kept);
        Ok(
            json!({"ok":true,"op":"list","bodies":rows,"offset":offset,"limit":limit,"total_matched":total,
            "has_more":(offset as u64).saturating_add(rows.len() as u64)<total}),
        )
    }

    pub fn has_run(&self, scope: &str, id: &str) -> Result<bool, String> {
        self.connection()?
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM runs WHERE scope_key=?1 AND run_id=?2)",
                params![scope, id],
                |row| row.get(0),
            )
            .map_err(db_error)
    }

    pub fn has_body_reference(&self, scope: &str, id: &str) -> Result<bool, String> {
        self.connection()?.query_row(
            "SELECT EXISTS(SELECT 1 FROM runs,json_each(summary_json,'$.captured_body_ids')
                 WHERE scope_key=?1 AND value=?2)
              OR EXISTS(SELECT 1 FROM events WHERE scope_key=?1 AND layer='jobs' AND sub_kind='captured_bodies'
                 AND json_extract(payload_json,'$.data.body_id')=?2)",
            params![scope,id],|row| row.get(0),
        ).map_err(db_error)
    }

    pub fn pin_item(
        &self,
        scope: &str,
        kind: &str,
        id: &str,
        pinned: bool,
    ) -> Result<Value, String> {
        let (table, column) = match kind {
            "run" => ("runs", "run_id"),
            "blob" => ("blobs", "blob_id"),
            _ => return Err("Invalid research item kind.".into()),
        };
        let id = id.to_owned();
        let found = self
            .connection()?
            .query_row(
                &format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE scope_key=?1 AND {column}=?2)"),
                params![scope, id],
                |row| row.get::<_, bool>(0),
            )
            .map_err(db_error)?;
        if !found {
            return Err("Research item is unavailable in this scope.".into());
        }
        let item_id = id.clone();
        self.write(scope.to_owned(), move |conn, scope| {
            conn.execute(
                &format!("UPDATE {table} SET pinned=?3 WHERE scope_key=?1 AND {column}=?2"),
                params![scope, id, pinned],
            )?;
            Ok(())
        })?;
        Ok(json!({"ok":true,"item_kind":kind,(column):item_id,"pinned":pinned}))
    }

    pub fn verify_integrity(&self, scope: &str) -> Result<Value, String> {
        let conn = self.connection()?;
        let tx = conn.unchecked_transaction().map_err(db_error)?;
        let sqlite_ok = tx
            .query_row("PRAGMA quick_check", [], |row| row.get::<_, String>(0))
            .map_err(db_error)?
            == "ok";
        let mut result = json!({"ok":sqlite_ok,"sqlite_ok":sqlite_ok});
        for (table, payload) in [("runs", "summary_json"), ("blobs", "content")] {
            let mut stmt = tx
                .prepare(&format!(
                    "SELECT CAST({payload} AS BLOB),checksum FROM {table} WHERE scope_key=?1"
                ))
                .map_err(db_error)?;
            let mut rows = stmt.query([scope]).map_err(db_error)?;
            let (mut checked, mut corrupted) = (0_u64, 0_u64);
            while let Some(row) = rows.next().map_err(db_error)? {
                let hash: Option<String> = row.get(1).map_err(db_error)?;
                let bytes = row
                    .get_ref(0)
                    .map_err(db_error)?
                    .as_blob()
                    .map_err(|_| "Invalid research payload.")?;
                checked += 1;
                corrupted += u64::from(hash.as_deref() != Some(checksum(bytes).as_str()));
            }
            result[format!("checked_{table}")] = json!(checked);
            result[format!("corrupted_{table}")] = json!(corrupted);
            if corrupted > 0 {
                result["ok"] = json!(false);
            }
        }
        Ok(result)
    }

    pub fn upsert_job(
        &self,
        scope: &str,
        job: ObserveJob,
        events: Vec<Value>,
    ) -> Result<(), String> {
        self.upsert_job_with_async(scope, job, events, Vec::new())
    }

    pub fn upsert_job_with_async(
        &self,
        scope: &str,
        job: ObserveJob,
        events: Vec<Value>,
        async_events: Vec<Value>,
    ) -> Result<(), String> {
        self.write(scope.to_owned(), move |conn, scope| {
            let tx = conn.transaction()?;
            tx.execute(
                "INSERT INTO observe_jobs(scope_key,job_id,state,started_epoch_ms,updated_epoch_ms,tab_id,nav_id,completeness_json,meta_json)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)
                 ON CONFLICT(scope_key,job_id) DO UPDATE SET state=excluded.state,updated_epoch_ms=excluded.updated_epoch_ms,
                    nav_id=excluded.nav_id,completeness_json=excluded.completeness_json,meta_json=excluded.meta_json",
                params![scope,job.job_id,job.state,job.started_epoch_ms,job.updated_epoch_ms,job.tab_id,job.nav_id,
                    job.completeness.to_string(),job.meta.to_string()],
            )?;
            {
                let mut stmt = tx.prepare(
                    "INSERT INTO events(scope_key,run_id,layer,sub_kind,epoch_ms,nav_id,tab_id,request_id,payload_json,event_epoch_ms,collected_epoch_ms)
                     VALUES (?1,?2,'jobs',?3,coalesce(?4,?5),?6,?7,?8,?9,?4,?5)"
                )?;
                for event in &events {
                    stmt.execute(params![scope,job.job_id,event["kind"].as_str(),super::event_epoch_ms(&event["data"]),
                        job.updated_epoch_ms,job.nav_id,job.tab_id,event["data"]["request_id"].as_str(),event.to_string()])?;
                }
            }
            tx.execute(
                "UPDATE observe_jobs SET completeness_json=json_set(completeness_json,'$.stored_events',
                    (SELECT count(*) FROM events WHERE scope_key=?1 AND run_id=?2 AND layer='jobs' AND sub_kind!='segment'))
                 WHERE scope_key=?1 AND job_id=?2",
                 params![scope,job.job_id],
            )?;
            if job.completeness["async_lifecycle"].is_object() {
                super::insert_capture_events(&tx, scope, &job.job_id, job.nav_id.as_deref(),
                    job.tab_id.as_deref(), job.updated_epoch_ms, &async_events)?;
                tx.execute(
                    "UPDATE observe_jobs SET completeness_json=json_set(completeness_json,
                        '$.async_lifecycle.persisted_count', a.page_rows,
                        '$.async_lifecycle.persisted_event_count', a.page_rows,
                        '$.async_lifecycle.cdp_segments_persisted', a.cdp_rows,
                        '$.async_lifecycle.unpersisted_event_count',
                            max(0,coalesce(json_extract(completeness_json,'$.async_lifecycle.acquired_count'),0)-a.page_rows),
                        '$.async_lifecycle.truncated',json(CASE WHEN
                            json_extract(completeness_json,'$.async_lifecycle.truncated')=1 OR
                            json_extract(completeness_json,'$.async_lifecycle.acquired_count')>a.page_rows OR
                            json_extract(completeness_json,'$.async_lifecycle.cdp_segments_retained')>a.cdp_rows
                            THEN 'true' ELSE 'false' END),
                        '$.async_lifecycle.lossless',json(CASE WHEN
                            json_extract(completeness_json,'$.async_lifecycle.lossless')=1 AND
                            json_extract(completeness_json,'$.async_lifecycle.acquired_count')=a.page_rows AND
                            json_extract(completeness_json,'$.async_lifecycle.cdp_segments_retained')=a.cdp_rows
                            THEN 'true' ELSE 'false' END))
                    FROM (SELECT count(*) FILTER (WHERE sub_kind!='native_async_stack_segment') AS page_rows,
                        count(*) FILTER (WHERE sub_kind='native_async_stack_segment') AS cdp_rows
                        FROM events WHERE scope_key=?1 AND run_id=?2 AND layer='async_causality') a
                    WHERE scope_key=?1 AND job_id=?2",
                    params![scope,job.job_id],
                )?;
            }
            Ok(tx.commit()?)
        })
    }

    pub fn get_job(&self, scope: &str, id: &str) -> Result<Option<Value>, String> {
        self.connection()?
            .query_row(
                &format!("SELECT {JOB_COLUMNS} FROM observe_jobs WHERE scope_key=?1 AND job_id=?2"),
                params![scope, id],
                job_row,
            )
            .optional()
            .map_err(db_error)
    }

    pub fn list_jobs(&self, scope: &str, limit: usize, offset: usize) -> Result<Value, String> {
        let limit = page_limit(limit);
        let conn = self.connection()?;
        let mut rows = select_rows(
            &conn,
            &format!(
                "SELECT {JOB_COLUMNS} FROM observe_jobs WHERE scope_key=?1
            ORDER BY started_epoch_ms DESC,job_id DESC LIMIT ?2 OFFSET ?3"
            ),
            params![scope, limit + 1, offset_i64(offset)],
            job_row,
        )?;
        Ok(page(&mut rows, "jobs", limit, offset))
    }

    pub fn query_events_cursor(
        &self,
        scope: &str,
        layer: Option<&str>,
        run_id: Option<&str>,
        cursor_id: Option<i64>,
        limit: usize,
    ) -> Result<Value, String> {
        let conn = self.connection()?;
        let mut stmt = conn.prepare(
            "SELECT id,run_id,layer,sub_kind,event_epoch_ms,collected_epoch_ms,nav_id,request_id,payload_json
             FROM events WHERE scope_key=?1 AND id>?2 AND (?3 IS NULL OR layer=?3) AND (?4 IS NULL OR run_id=?4)
             ORDER BY id LIMIT ?5"
        ).map_err(db_error)?;
        let limit = page_limit(limit);
        let mut rows = stmt
            .query(params![
                scope,
                cursor_id.unwrap_or(0),
                layer,
                run_id,
                limit + 1
            ])
            .map_err(db_error)?;
        let mut items = Vec::new();
        let mut cursor = cursor_id;
        let mut bytes = 0;
        let mut has_more = false;
        while let Some(row) = rows.next().map_err(db_error)? {
            let id: i64 = row.get(0).map_err(db_error)?;
            let mut item = json!({"id":id,"run_id":row.get::<_,Option<String>>(1).map_err(db_error)?,
                "layer":row.get::<_,String>(2).map_err(db_error)?,"sub_kind":row.get::<_,Option<String>>(3).map_err(db_error)?,
                "event_epoch_ms":row.get::<_,Option<i64>>(4).map_err(db_error)?,
                "collected_epoch_ms":row.get::<_,Option<i64>>(5).map_err(db_error)?,
                "nav_id":row.get::<_,Option<String>>(6).map_err(db_error)?,
                "request_id":row.get::<_,Option<String>>(7).map_err(db_error)?,"data":read_text_json(row,8).map_err(db_error)?});
            let mut size = item.to_string().len() + 1;
            if size > EVENT_PAGE_BYTES {
                item["data"] = Value::Null;
                item["payload_truncated"] = json!(true);
                size = item.to_string().len() + 1;
            }
            if items.len() == limit || bytes + size > EVENT_PAGE_BYTES {
                has_more = true;
                break;
            }
            bytes += size;
            items.push(item);
            cursor = Some(id);
        }
        Ok(json!({"ok":true,"items":items,"next_cursor":cursor,"has_more":has_more}))
    }

    pub fn job_events_page(
        &self,
        scope: &str,
        id: &str,
        kind: Option<&str>,
        query: &str,
        offset: usize,
        limit: usize,
    ) -> Result<Value, String> {
        let conn = self.connection()?;
        let filter = "FROM events WHERE scope_key=?1 AND run_id=?2 AND layer='jobs'
            AND (?3 IS NULL OR sub_kind=?3) AND instr(payload_json -> '$.data',?4)>0";
        let total: u64 = conn
            .query_row(
                &format!("SELECT count(*) {filter}"),
                params![scope, id, kind, query],
                |row| row.get(0),
            )
            .map_err(db_error)?;
        let mut items = select_rows(
            &conn,
            &format!("SELECT payload_json {filter} ORDER BY id LIMIT ?5 OFFSET ?6"),
            params![
                scope,
                id,
                kind,
                query,
                page_limit(limit),
                offset_i64(offset)
            ],
            |row| read_text_json(row, 0),
        )?;
        let mut bytes = 0;
        let kept = items
            .iter()
            .take_while(|item| {
                bytes += item.to_string().len() + 1;
                bytes <= EVENT_PAGE_BYTES
            })
            .count();
        items.truncate(kept);
        Ok(json!({"items":items,"total_matched":total,"offset":offset,
            "has_more":(offset as u64).saturating_add(kept as u64)<total}))
    }
}
