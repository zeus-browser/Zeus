use std::{
    ffi::{c_char, c_int, c_void, CStr},
    ptr,
    time::{Duration, Instant},
};

use rusqlite::{ffi, types::ValueRef, Connection, Row};
use serde_json::{json, Value};

use super::{db_error, encode_base64, ZeusResearchDb};

const TABLES: &[&str] = &[
    "runs",
    "events",
    "blobs",
    "snapshots",
    "saved_queries",
    "observe_jobs",
    "hypotheses",
    "evidence",
];
const SQL_BYTE_LIMIT: usize = 8192;
const RESPONSE_BYTE_LIMIT: usize = 64 * 1024;
const QUERY_VALUE_LIMIT: c_int = 16 * 1024 * 1024;
const QUERY_TIME_LIMIT: Duration = Duration::from_secs(2);

fn sql_query_error(error: rusqlite::Error) -> String {
    let (code, message) = match error {
        rusqlite::Error::SqliteFailure(code, Some(message))
        | rusqlite::Error::SqlInputError {
            error: code,
            msg: message,
            ..
        } => (code, message),
        error => return db_error(error),
    };
    let sanitized: String = message
        .split_whitespace()
        .filter(|token| {
            ![r":\", "/Users/", "/home/"]
                .iter()
                .any(|path| token.contains(path))
        })
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(240)
        .collect();
    format!("SQL error ({code}): {sanitized}")
}

pub(super) fn validate_sql(sql: &str) -> Result<(), String> {
    if sql.trim().is_empty() || sql.len() > SQL_BYTE_LIMIT || sql.contains('\0') {
        return Err("SQL must contain 1 to 8192 bytes and no NUL".into());
    }
    let mut first_word = true;
    let mut bytes = sql.trim_start_matches('\u{feff}').as_bytes();
    while let Some((&byte, tail)) = bytes.split_first() {
        match byte {
            b';' => return Err("SQL must be a single statement without a semicolon".into()),
            b'-' if tail.starts_with(b"-") => {
                bytes = tail
                    .splitn(2, |&byte| byte == b'\n')
                    .nth(1)
                    .unwrap_or_default();
            }
            b'/' if tail.starts_with(b"*") => {
                bytes = tail[1..]
                    .windows(2)
                    .position(|pair| pair == b"*/")
                    .map_or(&[][..], |end| &tail[end + 3..]);
            }
            b'\'' | b'`' | b'"' | b'[' => {
                bytes = after_quoted_token(tail, if byte == b'[' { b']' } else { byte })?;
            }
            byte if identifier_byte(byte) => {
                let end = tail
                    .iter()
                    .position(|&byte| !identifier_byte(byte))
                    .map_or(bytes.len(), |end| end + 1);
                let word = &bytes[..end];
                if word.eq_ignore_ascii_case(b"ATTACH") || word.eq_ignore_ascii_case(b"PRAGMA") {
                    return Err("ATTACH and PRAGMA are unavailable in research SQL".into());
                }
                if first_word
                    && ![b"select".as_slice(), b"with", b"values", b"explain"]
                        .iter()
                        .any(|allowed| word.eq_ignore_ascii_case(allowed))
                {
                    return Err("Research SQL must be a read-only query".into());
                }
                first_word = false;
                bytes = &bytes[end..];
            }
            _ => bytes = tail,
        }
    }
    if first_word {
        return Err("SQL must contain a read-only query".into());
    }
    Ok(())
}

fn identifier_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$') || !byte.is_ascii()
}

fn after_quoted_token(mut bytes: &[u8], quote: u8) -> Result<&[u8], String> {
    while let Some(end) = bytes.iter().position(|&byte| byte == quote) {
        bytes = &bytes[end + 1..];
        if quote == b']' || !bytes.starts_with(&[quote]) {
            return Ok(bytes);
        }
        bytes = &bytes[1..];
    }
    Err("Unterminated SQL quoted token".into())
}

impl ZeusResearchDb {
    /// Query scoped research tables with SELECT, including joins, CTEs and aggregates.
    /// Rows follow column order so repeated or unaliased column names remain distinct.
    pub fn query_sql(
        &self,
        scope_key: &str,
        sql: &str,
        limit: usize,
        offset: usize,
    ) -> Result<Value, String> {
        self.execute_sql_with_format(scope_key, sql, limit, offset, "compact_rows")
    }

    /// Query scoped research tables using positional arrays or named row objects.
    pub fn execute_sql_with_format(
        &self,
        scope_key: &str,
        sql: &str,
        limit: usize,
        offset: usize,
        format: &str,
    ) -> Result<Value, String> {
        let objects = match format {
            "compact_rows" => false,
            "objects" => true,
            _ => return Err("Invalid format: expected compact_rows or objects.".into()),
        };
        validate_sql(sql)?;
        let limit = if limit == 0 { 100 } else { limit.min(500) };
        let started = Instant::now();
        let conn = self.connection()?;
        // Rolling back removes the temporary views after success or failure.
        // The authorizer guard is dropped before the transaction.
        let tx = conn.unchecked_transaction().map_err(db_error)?;
        let context = QueryContext::new(sql);
        let scope_hex = hex(scope_key.as_bytes());
        for table in TABLES {
            let private_view = format!("{}{table}", context.prefix);
            tx.execute_batch(&format!(
                "CREATE TEMP VIEW {private_view} AS
                    SELECT * FROM main.{table} WHERE scope_key = CAST(X'{scope_hex}' AS TEXT);
                 CREATE TEMP VIEW v_{table} AS SELECT * FROM temp.{private_view};
                 CREATE TEMP VIEW {table} AS SELECT * FROM temp.{private_view};",
            ))
            .map_err(db_error)?;
        }

        let _guard = QueryGuard::install(&tx, &context)?;
        let mut stmt = tx.prepare(sql).map_err(sql_query_error)?;
        if !stmt.readonly() || stmt.column_count() == 0 {
            return Err("Research SQL must return rows and be read-only".into());
        }
        let columns: Vec<_> = stmt.column_names().into_iter().map(str::to_owned).collect();
        if objects
            && columns
                .iter()
                .collect::<std::collections::HashSet<_>>()
                .len()
                != columns.len()
        {
            return Err(
                "Object rows require unique SQL column names. Use aliases or compact_rows.".into(),
            );
        }
        let mut response = json!({
            "ok": true,
            "columns": columns,
            "format": format,
            "rows": [],
            "returned": limit,
            "offset": offset,
            "has_more": false,
            "truncated_by_byte_budget": false,
            "elapsed_ms": u64::MAX,
        });
        // Reserve the largest serialization of the response metadata, including
        // the brackets of the empty row array, before adding any row bytes.
        let mut remaining = RESPONSE_BYTE_LIMIT
            .checked_sub(json_len(&response)?)
            .ok_or_else(|| "SQL column metadata exceeds the 64 KiB result budget".to_owned())?;
        let mut cursor = stmt.query([]).map_err(sql_query_error)?;
        for _ in 0..offset {
            if cursor.next().map_err(db_error)?.is_none() {
                break;
            }
        }

        let mut rows = Vec::new();
        let mut has_more = false;
        let mut truncated = false;
        while let Some(row) = cursor.next().map_err(db_error)? {
            if rows.len() == limit {
                has_more = true;
                break;
            }
            let separator = usize::from(!rows.is_empty());
            let row_value =
                encode_row(row, &columns, objects, remaining.saturating_sub(separator))?;
            if let Some((row, size)) = row_value.filter(|(_, size)| size + separator <= remaining) {
                remaining -= size + separator;
                rows.push(row);
            } else {
                has_more = true;
                truncated = true;
                break;
            }
        }
        response["returned"] = json!(rows.len());
        response["rows"] = Value::Array(rows);
        response["has_more"] = json!(has_more);
        response["truncated_by_byte_budget"] = json!(truncated);
        response["elapsed_ms"] =
            json!(u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX));
        Ok(response)
    }
}

fn json_len(value: &Value) -> Result<usize, String> {
    serde_json::to_vec(value)
        .map(|bytes| bytes.len())
        .map_err(|error| error.to_string())
}

fn encode_row(
    row: &Row<'_>,
    columns: &[String],
    objects: bool,
    budget: usize,
) -> Result<Option<(Value, usize)>, String> {
    let mut encoded = Vec::with_capacity(columns.len());
    let mut raw_remaining = budget;
    for index in 0..columns.len() {
        let cell = row.get_ref(index).map_err(db_error)?;
        let value = match cell {
            ValueRef::Null => Value::Null,
            ValueRef::Integer(value) => json!(value),
            ValueRef::Real(value) if value.is_finite() => json!(value),
            ValueRef::Real(value) => json!(value.to_string()),
            ValueRef::Text(bytes) | ValueRef::Blob(bytes) => {
                // Raw bytes are a lower bound. Avoid encoding whole blobs when
                // nothing that large can fit in the result.
                let Some(remaining) = raw_remaining.checked_sub(bytes.len()) else {
                    return Ok(None);
                };
                raw_remaining = remaining;
                if matches!(cell, ValueRef::Text(_)) {
                    match std::str::from_utf8(bytes) {
                        Ok(text) => json!(text),
                        Err(_) => {
                            json!({"encoding": "base64", "data": encode_base64(bytes), "type": "text"})
                        }
                    }
                } else {
                    json!({"encoding": "base64", "data": encode_base64(bytes), "type": "blob"})
                }
            }
        };
        encoded.push(value);
    }
    let value = if objects {
        Value::Object(columns.iter().cloned().zip(encoded).collect())
    } else {
        Value::Array(encoded)
    };
    let size = json_len(&value)?;
    Ok(Some((value, size)))
}

fn hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut encoded = String::with_capacity(2 * bytes.len());
    for &byte in bytes {
        encoded.push(char::from(HEX[usize::from(byte >> 4)]));
        encoded.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    encoded
}

struct QueryContext {
    prefix: String,
    deadline: Instant,
}

impl QueryContext {
    fn new(sql: &str) -> Self {
        // SQLite reports CTE names and view names in the same authorizer field.
        // SQLite identifiers with these ASCII characters must occur verbatim
        // (apart from case), even when quoted. Choose a prefix absent from SQL.
        let sql = sql.to_ascii_lowercase();
        let prefix = (0..)
            .map(|index| format!("__zeus_research_{index}_"))
            .find(|prefix| !sql.contains(prefix.as_str()))
            .expect("bounded SQL cannot contain every possible prefix");
        Self {
            prefix,
            deadline: Instant::now() + QUERY_TIME_LIMIT,
        }
    }
}

struct QueryGuard<'a> {
    conn: &'a Connection,
    previous_length_limit: c_int,
    _context: &'a QueryContext,
}

impl<'a> QueryGuard<'a> {
    fn install(conn: &'a Connection, context: &'a QueryContext) -> Result<Self, String> {
        conn.pragma_update(None, "query_only", true)
            .map_err(db_error)?;
        // SAFETY: The caller exclusively holds the connection lock. Both callbacks
        // are removed before either the connection or their borrowed context drops.
        let (previous_length_limit, status) = unsafe {
            let handle = conn.handle();
            let state = ptr::from_ref(context).cast_mut().cast();
            let previous = ffi::sqlite3_limit(handle, ffi::SQLITE_LIMIT_LENGTH, QUERY_VALUE_LIMIT);
            ffi::sqlite3_progress_handler(handle, 1000, Some(progress), state);
            (
                previous,
                ffi::sqlite3_set_authorizer(handle, Some(authorize), state),
            )
        };
        let guard = Self {
            conn,
            previous_length_limit,
            _context: context,
        };
        if status != ffi::SQLITE_OK {
            return Err(db_error(rusqlite::Error::SqliteFailure(
                ffi::Error::new(status),
                None,
            )));
        }
        Ok(guard)
    }
}

impl Drop for QueryGuard<'_> {
    fn drop(&mut self) {
        // SAFETY: Same connection and exclusive lock used to install the hooks.
        unsafe {
            let handle = self.conn.handle();
            ffi::sqlite3_set_authorizer(handle, None, ptr::null_mut());
            ffi::sqlite3_progress_handler(handle, 0, None, ptr::null_mut());
            ffi::sqlite3_limit(handle, ffi::SQLITE_LIMIT_LENGTH, self.previous_length_limit);
        }
        let _ = self.conn.pragma_update(None, "query_only", false);
    }
}

unsafe extern "C" fn progress(state: *mut c_void) -> c_int {
    // SAFETY: SQLite receives a valid QueryContext for the duration of QueryGuard.
    let context = unsafe { &*state.cast::<QueryContext>() };
    c_int::from(Instant::now() >= context.deadline)
}

unsafe extern "C" fn authorize(
    state: *mut c_void,
    action: c_int,
    table: *const c_char,
    argument: *const c_char,
    database: *const c_char,
    source: *const c_char,
) -> c_int {
    let allowed = match action {
        ffi::SQLITE_SELECT | ffi::SQLITE_RECURSIVE => true,
        ffi::SQLITE_FUNCTION => {
            // SAFETY: SQLite callback strings are NUL-terminated or null.
            let name = unsafe { callback_text(argument) };
            !name.is_empty()
                && ![
                    b"load_extension".as_slice(),
                    b"fts3_tokenizer",
                    b"sqlite_log",
                    b"readfile",
                    b"writefile",
                    b"edit",
                ]
                .iter()
                .any(|blocked| name.eq_ignore_ascii_case(blocked))
        }
        ffi::SQLITE_READ => {
            // SAFETY: SQLite callback strings and QueryContext are valid during
            // the callback. The match does not retain them.
            let (table, database, source, context) = unsafe {
                (
                    callback_text(table),
                    callback_text(database),
                    callback_text(source),
                    &*state.cast::<QueryContext>(),
                )
            };
            match database {
                b"main" => {
                    TABLES.iter().any(|name| name.as_bytes() == table)
                        && source.strip_prefix(context.prefix.as_bytes()) == Some(table)
                }
                b"temp" => {
                    let name = table
                        .strip_prefix(context.prefix.as_bytes())
                        .or_else(|| table.strip_prefix(b"v_"))
                        .unwrap_or(table);
                    TABLES.iter().any(|allowed| allowed.as_bytes() == name)
                }
                _ => false,
            }
        }
        _ => false,
    };
    if allowed {
        ffi::SQLITE_OK
    } else {
        ffi::SQLITE_DENY
    }
}

/// Only use while the originating SQLite callback is active.
unsafe fn callback_text<'a>(value: *const c_char) -> &'a [u8] {
    if value.is_null() {
        b""
    } else {
        // SAFETY: Guaranteed by the SQLite authorizer API and the caller.
        unsafe { CStr::from_ptr(value) }.to_bytes()
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::params;

    use super::*;

    fn seeded() -> ZeusResearchDb {
        let db = ZeusResearchDb::open_in_memory().unwrap();
        {
            let conn = db.connection().unwrap();
            for (scope, run_id, epoch_ms) in [
                ("scope'a", "run_1", 1),
                ("scope'a", "run_2", 2),
                ("scope'b", "other", 3),
            ] {
                conn.execute(
                    "INSERT INTO runs (scope_key,run_id,kind,epoch_ms,summary_json,detail_bytes)
                     VALUES (?1,?2,'observe',?3,'{}',2)",
                    params![scope, run_id, epoch_ms],
                )
                .unwrap();
                conn.execute(
                    "INSERT INTO events (scope_key,run_id,layer,epoch_ms,payload_json)
                     VALUES (?1,?2,'network',?3,'{}')",
                    params![scope, run_id, epoch_ms],
                )
                .unwrap();
            }
        }
        db
    }

    #[test]
    fn sql_reports_missing_column_and_sanitizes_error_details() {
        let error = seeded()
            .query_sql("scope'a", "SELECT nonexistent_col FROM runs", 0, 0)
            .unwrap_err();
        assert!(error.contains("no such column: nonexistent_col"), "{error}");

        let sanitized = sql_query_error(rusqlite::Error::SqliteFailure(
            ffi::Error::new(ffi::SQLITE_ERROR),
            Some(format!(
                "bad\n C:\\secret.db /Users/user/private /home/user/private {}",
                "水".repeat(300)
            )),
        ));
        let (_, details) = sanitized.split_once("): ").unwrap();
        assert_eq!(details, format!("bad {}", "水".repeat(236)));
    }

    #[test]
    fn object_rows_preserve_values_and_cost_more_bytes() {
        let db = seeded();
        let sql = "SELECT run_id, epoch_ms, NULL AS optional FROM v_runs ORDER BY epoch_ms";
        let compact = db.query_sql("scope'a", sql, 0, 0).unwrap();
        let objects = db
            .execute_sql_with_format("scope'a", sql, 0, 0, "objects")
            .unwrap();
        assert_eq!(compact["format"], "compact_rows");
        assert_eq!(objects["format"], "objects");
        assert_eq!(compact["columns"], objects["columns"]);
        let object_rows: Vec<_> = objects["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                compact["columns"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|column| row.get(column.as_str().unwrap()).unwrap().clone())
                    .collect::<Vec<_>>()
            })
            .collect();
        assert_eq!(compact["rows"], json!(object_rows));
        assert!(json_len(&compact).unwrap() < json_len(&objects).unwrap());
        assert!(db
            .execute_sql_with_format("scope'a", "SELECT 1 AS a, 2 AS a", 0, 0, "objects")
            .is_err());

        let oversized = db
            .execute_sql_with_format(
                "scope'a",
                "SELECT hex(zeroblob(32768)) AS payload",
                0,
                0,
                "objects",
            )
            .unwrap();
        assert_eq!(oversized["truncated_by_byte_budget"], true);
        assert_eq!(oversized["returned"], 0);
        assert!(json_len(&oversized).unwrap() <= RESPONSE_BYTE_LIMIT);
    }

    #[test]
    fn scoped_queries_support_joins_aggregates_and_pagination() {
        let db = seeded();
        let result = db
            .query_sql(
                "scope'a",
                "SELECT runs.run_id, count(*) AS hits FROM runs JOIN v_events USING (run_id)
             GROUP BY runs.run_id ORDER BY runs.epoch_ms",
                1,
                1,
            )
            .unwrap();
        assert_eq!(result["columns"], json!(["run_id", "hits"]));
        assert_eq!(result["rows"], json!([["run_2", 1]]));
        assert_eq!(result["returned"], 1);
        assert_eq!(result["offset"], 1);
        assert_eq!(result["has_more"], false);
        assert_eq!(
            db.query_sql("scope'b", "SELECT run_id FROM v_runs", 0, 0)
                .unwrap()["rows"],
            json!([["other"]])
        );
        let result = db
            .query_sql("scope'a", "SELECT 1 AS a, 'a'';b' AS a", 0, 0)
            .unwrap();
        assert_eq!(result["columns"], json!(["a", "a"]));
        assert_eq!(result["rows"], json!([[1, "a';b"]]));
        let result = db
            .query_sql(
                "scope'a",
                "WITH RECURSIVE n(x) AS (VALUES (1) UNION ALL SELECT x + 1 FROM n WHERE x < 3)
             SELECT x FROM n",
                1,
                0,
            )
            .unwrap();
        assert_eq!(result["rows"], json!([[1]]));
        assert_eq!(result["has_more"], true);
    }

    #[test]
    fn sql_rejects_writes_side_effects_and_unscoped_reads() {
        let db = seeded();
        for sql in [
            "",
            "INSERT INTO runs VALUES (1)",
            "UPDATE runs SET run_id = 'x'",
            "DELETE FROM runs",
            "DROP TABLE runs",
            "PRAGMA query_only=OFF",
            "ATTACH DATABASE 'other.db' AS other",
            "SELECT 1; SELECT 2",
            "SELECT * FROM sqlite_master",
            "SELECT * FROM pragma_user_version",
            "SELECT load_extension('test')",
            "SELECT sqlite_log(1,'test')",
            "WITH c(x) AS (SELECT 1) DELETE FROM main.runs RETURNING run_id",
            "SELECT run_id FROM main.runs",
            "SELECT count(*) FROM main.runs",
            "WITH v_runs AS (SELECT run_id FROM main.runs) SELECT * FROM v_runs",
            "WITH \"__Zeus_Research_0_runs\" AS (SELECT run_id FROM main.runs)
             SELECT * FROM \"__Zeus_Research_0_runs\"",
        ] {
            assert!(db.query_sql("scope'a", sql, 0, 0).is_err(), "{sql}");
        }
        // Subsequent writes and another scoped query still work after failures.
        assert!(db
            .query_sql("scope'a", "SELECT abs(-9223372036854775808)", 0, 0)
            .is_err());
        db.connection()
            .unwrap()
            .execute("UPDATE runs SET epoch_ms = 23 WHERE run_id = 'run_1'", [])
            .unwrap();
        assert_eq!(
            db.query_sql(
                "scope'a",
                "SELECT epoch_ms FROM runs WHERE run_id = 'run_1'",
                0,
                0
            )
            .unwrap()["rows"],
            json!([[23]])
        );
    }

    #[test]
    fn sql_byte_budget_applies_to_serialized_json_and_preserves_whole_rows() {
        let db = seeded();
        let result = db
            .query_sql(
                "scope'a",
                "SELECT run_id, printf('%040000d', 0) FROM runs ORDER BY epoch_ms",
                0,
                0,
            )
            .unwrap();
        assert_eq!(result["returned"], 1);
        assert_eq!(result["has_more"], true);
        assert_eq!(result["truncated_by_byte_budget"], true);
        assert!(json_len(&result).unwrap() <= RESPONSE_BYTE_LIMIT);
        let result = db
            .query_sql("scope'a", "SELECT zeroblob(70000)", 0, 0)
            .unwrap();
        assert_eq!(result["returned"], 0);
        assert_eq!(result["truncated_by_byte_budget"], true);
        let result = db.query_sql("scope'a", "SELECT X'00ff'", 0, 0).unwrap();
        assert_eq!(
            result["rows"],
            json!([[{"data": "AP8=", "encoding": "base64", "type": "blob"}]])
        );
    }
}
