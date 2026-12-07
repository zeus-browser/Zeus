use super::{checksum, db_error, encode_base64, ZeusResearchDb};
use rusqlite::{
    params, params_from_iter,
    types::{Value as SqlValue, ValueRef},
    Connection,
};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};

const MAX_BUNDLE_BYTES: usize = 16 * 1024 * 1024;

// Scope and SQLite-internal event IDs are assigned by the receiving database.
const TABLES: [(&str, &[&str]); 7] = [
    (
        "runs",
        &[
            "run_id",
            "kind",
            "epoch_ms",
            "nav_id",
            "parent_run_id",
            "tab_id",
            "navigation_kind",
            "page_session_id",
            "degraded",
            "summary_json",
            "detail_bytes",
            "build_id",
            "git_commit",
            "initial_visibility",
            "visibility_confounded",
        ],
    ),
    (
        "events",
        &[
            "run_id",
            "event_id",
            "parent_event_id",
            "layer",
            "sub_kind",
            "epoch_ms",
            "nav_id",
            "request_id",
            "tab_id",
            "context_id",
            "media_session_id",
            "evidence_kind",
            "payload_json",
            "event_epoch_ms",
            "collected_epoch_ms",
        ],
    ),
    (
        "snapshots",
        &[
            "snapshot_id",
            "label",
            "epoch_ms",
            "nav_id",
            "tab_id",
            "state_json",
        ],
    ),
    (
        "saved_queries",
        &["name", "sql_text", "description", "updated_epoch_ms"],
    ),
    (
        "hypotheses",
        &[
            "hypothesis_id",
            "title",
            "statement",
            "status",
            "falsifiable_prediction",
            "dependencies_json",
            "experiment_ids_json",
            "unresolved_json",
            "created_epoch_ms",
            "updated_epoch_ms",
        ],
    ),
    (
        "evidence",
        &[
            "evidence_id",
            "hypothesis_id",
            "evidence_kind",
            "stance",
            "summary",
            "source_ref",
            "run_id",
            "event_id",
            "build_id",
            "meta_json",
            "created_epoch_ms",
        ],
    ),
    (
        "blobs",
        &[
            "blob_id",
            "kind",
            "mime",
            "encoding",
            "byte_len",
            "epoch_ms",
            "nav_id",
            "request_id",
            "meta_json",
            "content",
        ],
    ),
];

impl ZeusResearchDb {
    pub fn export_bundle(
        &self,
        scope_key: &str,
        run_ids: Option<&[String]>,
        include_blobs: bool,
        max_bytes: usize,
    ) -> Result<Value, String> {
        let limit = max_bytes.min(MAX_BUNDLE_BYTES);
        let mut bundle = json!({"ok":true,"schema_version":1,"blobs_truncated":false,
            "runs":[],"events":[],"snapshots":[],"saved_queries":[],"hypotheses":[],"evidence":[]});
        if include_blobs {
            bundle["blobs"] = json!([]);
        }
        let mut size = bundle.to_string().len();
        if size > limit {
            return Err("Research bundle exceeds the byte budget.".into());
        }
        let mut conn = self.connection()?;
        let tx = conn.transaction().map_err(db_error)?;
        let selected = run_ids.map(|ids| json!(ids).to_string());
        for (table, columns) in TABLES {
            if table == "blobs" && !include_blobs {
                continue;
            }
            let mut parameters: Vec<&dyn rusqlite::ToSql> = vec![&scope_key];
            let filter = if selected.is_some() && matches!(table, "runs" | "events") {
                parameters.push(&selected);
                "AND run_id IN (SELECT value FROM json_each(?2))"
            } else {
                ""
            };
            // Check large raw blobs before pulling their content across the SQLite boundary.
            let projection = if table == "blobs" {
                parameters.push(&limit);
                format!(
                    "{}, CASE WHEN byte_len <= ?2 THEN content END",
                    columns[..columns.len() - 1].join(",")
                )
            } else {
                columns.join(",")
            };
            let order = if table == "events" { "id" } else { columns[0] };
            let mut stmt = tx
                .prepare(&format!(
                    "SELECT {projection} FROM {table}
                WHERE scope_key=?1 {filter} {} ORDER BY {order}",
                    if table == "events" {
                        "AND layer!='jobs'"
                    } else {
                        ""
                    }
                ))
                .map_err(db_error)?;
            let mut input = stmt.query(params_from_iter(parameters)).map_err(db_error)?;
            let output = bundle[table]
                .as_array_mut()
                .expect("bundle table is an array");
            while let Some(row) = input.next().map_err(db_error)? {
                let record = wire_record(row, columns)?;
                let row_size = record.to_string().len() + usize::from(!output.is_empty());
                if size.saturating_add(row_size) > limit
                    || (table == "blobs" && record["content"].is_null())
                {
                    if table == "blobs" {
                        bundle["blobs_truncated"] = json!(true);
                        break;
                    }
                    return Err(
                        "Research bundle exceeds the byte budget. Select fewer runs.".into(),
                    );
                }
                size += row_size;
                output.push(record);
            }
        }
        Ok(bundle)
    }

    pub fn import_bundle(&self, scope_key: &str, bundle: &Value) -> Result<Value, String> {
        if bundle["schema_version"].as_u64() != Some(1) {
            return Err("Unsupported research bundle schema version.".into());
        }
        let mut bytes = ByteBudget(MAX_BUNDLE_BYTES);
        serde_json::to_writer(&mut bytes, bundle)
            .map_err(|_| "Research bundle exceeds the byte budget.")?;
        let bundle = bundle.clone();
        self.write(scope_key.to_owned(), move |conn, scope_key| {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let mut imported_runs = HashSet::new();
            let mut counts = json!({"ok":true});
            for (table, columns) in TABLES {
                let registry = matches!(table, "hypotheses" | "evidence");
                let records: &[Value] =
                    if (registry || table == "blobs") && bundle.get(table).is_none() {
                        &[]
                    } else {
                        bundle[table]
                            .as_array()
                            .ok_or_else(|| format!("Invalid research bundle {table}."))?
                    };
                let placeholders = vec!["?"; columns.len() + 1].join(",");
                let statement = if matches!(table, "runs" | "blobs") {
                    let updates = columns[1..]
                        .iter()
                        .map(|column| format!("{column}=excluded.{column}"))
                        .collect::<Vec<_>>()
                        .join(",");
                    format!(
                        "INSERT INTO {table}(scope_key,{},checksum) VALUES ({placeholders},?)
                    ON CONFLICT(scope_key,{}) DO UPDATE SET {updates},checksum=excluded.checksum",
                        columns.join(","),
                        columns[0]
                    )
                } else if registry {
                    format!(
                        "INSERT INTO {table}(scope_key,{}) VALUES ({placeholders})
                         ON CONFLICT(scope_key,{}) DO NOTHING",
                        columns.join(","),
                        columns[0]
                    )
                } else {
                    format!(
                        "INSERT OR REPLACE INTO {table}(scope_key,{}) VALUES ({placeholders})",
                        columns.join(",")
                    )
                };
                // Attached events are replaced with their parent run. Standalone
                // events have no external identity and deduplicate by exact value.
                let mut unattached = if table == "events" {
                    let matches = columns
                        .iter()
                        .map(|column| format!("{column} IS ?"))
                        .collect::<Vec<_>>()
                        .join(" AND ");
                    let statement = format!(
                        "INSERT INTO events(scope_key,{})
                    SELECT {placeholders} WHERE NOT EXISTS
                    (SELECT 1 FROM events WHERE scope_key IS ? AND {matches})",
                        columns.join(",")
                    );
                    Some(tx.prepare(&statement)?)
                } else {
                    None
                };
                let mut insert = tx.prepare(&statement)?;
                let mut identical = if registry {
                    let predicate = columns
                        .iter()
                        .map(|column| format!("{column} IS ?"))
                        .collect::<Vec<_>>()
                        .join(" AND ");
                    Some(tx.prepare(&format!(
                        "SELECT EXISTS(SELECT 1 FROM {table} WHERE scope_key IS ? AND {predicate})"
                    ))?)
                } else {
                    None
                };
                for record in records {
                    if table == "runs" {
                        let run_id = record["run_id"]
                            .as_str()
                            .filter(|id| !id.is_empty())
                            .ok_or("Invalid research bundle run ID.")?;
                        if !imported_runs.insert(run_id) {
                            return Err("Duplicate run ID in research bundle.".into());
                        }
                        tx.execute(
                            "DELETE FROM events WHERE scope_key=?1 AND run_id=?2 AND layer!='jobs'",
                            params![scope_key, run_id],
                        )?;
                    }
                    if table == "events"
                        && record["run_id"]
                            .as_str()
                            .is_some_and(|id| !imported_runs.contains(id))
                    {
                        return Err(
                            "Research bundle event refers to a run outside the bundle.".into()
                        );
                    }
                    if table == "saved_queries" {
                        validate_query_record(record)?;
                    }
                    if table == "evidence" {
                        if let Some(id) = record["hypothesis_id"].as_str() {
                            if !super::research::hypothesis_exists(&tx, scope_key, id)? {
                                return Err(
                                    "Research bundle evidence refers to an unavailable hypothesis."
                                        .into(),
                                );
                            }
                        }
                    }
                    let mut values = vec![SqlValue::Text(scope_key.to_owned())];
                    let default_visibility_confounded = json!(0);
                    for key in columns {
                        let value = record
                            .get(*key)
                            .or_else(|| match (table, *key) {
                                ("runs", "visibility_confounded") => {
                                    Some(&default_visibility_confounded)
                                }
                                ("runs", "build_id" | "git_commit" | "initial_visibility")
                                | ("events", "event_epoch_ms" | "collected_epoch_ms") => {
                                    Some(&Value::Null)
                                }
                                _ => None,
                            })
                            .ok_or_else(|| format!("Missing research bundle {table}.{key}."))?;
                        if registry {
                            let valid_type = if key.ends_with("_epoch_ms") {
                                value.is_i64()
                            } else {
                                value.is_string() || value.is_null()
                            };
                            if !valid_type {
                                return Err(
                                    format!("Invalid research bundle {table}.{key}.").into()
                                );
                            }
                        }
                        values.push(match value {
                            Value::String(s) if *key == "content" => {
                                SqlValue::Blob(decode_base64(s)?)
                            }
                            Value::String(s) => SqlValue::Text(s.clone()),
                            Value::Number(n) => SqlValue::Integer(
                                n.as_i64().ok_or("Invalid research bundle integer.")?,
                            ),
                            Value::Null => SqlValue::Null,
                            _ => {
                                return Err(format!("Invalid research bundle {table}.{key}.").into())
                            }
                        });
                    }
                    let hash = match table {
                        "runs" => record["summary_json"]
                            .as_str()
                            .map(|text| checksum(text.as_bytes())),
                        "blobs" => match values.last() {
                            Some(SqlValue::Blob(bytes)) => Some(checksum(bytes)),
                            _ => None,
                        },
                        _ => None,
                    };
                    if matches!(table, "runs" | "blobs") {
                        values.push(SqlValue::Text(hash.ok_or("Invalid research payload.")?));
                    }
                    if let Some(stmt) = unattached.as_mut().filter(|_| record["run_id"].is_null()) {
                        stmt.execute(params_from_iter(values.iter().chain(&values)))?;
                    } else if let Some(stmt) = identical.as_mut() {
                        // An archive has no authority to replace an existing research
                        // decision or change the provenance associated with an evidence ID.
                        if insert.execute(params_from_iter(&values))? == 0
                            && !stmt
                                .query_row(params_from_iter(&values), |row| row.get::<_, bool>(0))?
                        {
                            return Err(format!(
                                "Research bundle conflicts with existing {table} in this scope."
                            )
                            .into());
                        }
                    } else {
                        insert.execute(params_from_iter(values))?;
                    }
                }
                counts[match table {
                    "saved_queries" => "queries_imported".into(),
                    other => format!("{other}_imported"),
                }] = json!(records.len());
            }
            if saved_count(&tx, scope_key)? > 64 {
                return Err("Saved research query limit reached.".into());
            }
            tx.commit()?;
            Ok(counts)
        })
    }
}

impl ZeusResearchDb {
    pub fn export_jsonl(
        &self,
        scope: &str,
        run_ids: Option<&[String]>,
        max_bytes: usize,
    ) -> Result<Value, String> {
        let conn = self.connection()?;
        let tx = conn.unchecked_transaction().map_err(db_error)?;
        let selected = run_ids.map(|ids| json!(ids).to_string());
        let budget = max_bytes.min(MAX_BUNDLE_BYTES);
        let mut output = String::new();
        let mut lines = 0;
        let mut truncated = false;
        'tables: for (table, columns) in TABLES.into_iter().take(3) {
            let filter = if table == "snapshots" {
                ""
            } else {
                "AND (?2 IS NULL OR run_id IN (SELECT value FROM json_each(?2)))"
            };
            let order = if table == "events" { "id" } else { columns[0] };
            let mut stmt = tx
                .prepare(&format!(
                    "SELECT {} FROM {table} WHERE scope_key=?1 {filter} ORDER BY {order}",
                    columns.join(",")
                ))
                .map_err(db_error)?;
            let mut rows = if table == "snapshots" {
                stmt.query([scope])
            } else {
                stmt.query(params![scope, selected])
            }
            .map_err(db_error)?;
            while let Some(row) = rows.next().map_err(db_error)? {
                let line = json!({"version":1,"type":table,"record":wire_record(row,columns)?})
                    .to_string();
                if output.len() + line.len() + 1 > budget {
                    truncated = true;
                    break 'tables;
                }
                output.push_str(&line);
                output.push('\n');
                lines += 1;
            }
        }
        Ok(json!({"ok":true,"jsonl_text":output,"truncated":truncated,"lines_exported":lines}))
    }

    pub fn import_jsonl(&self, scope: &str, text: &str) -> Result<Value, String> {
        if text.len() > MAX_BUNDLE_BYTES {
            return Err("Research JSONL exceeds the byte budget.".into());
        }
        let text = text.to_owned();
        self.write(scope.to_owned(), move |conn, scope| {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let mut counts = [0_usize; 3];
            let mut skipped = 0;
            let mut occurrences = HashMap::new();
            for line in text.lines() {
                match import_line(&tx, scope, line, &mut occurrences) {
                    Ok(Some(index)) => counts[index] += 1,
                    Ok(None) => skipped += 1,
                    Err(error)
                        if error.sqlite_error_code()
                            == Some(rusqlite::ErrorCode::ConstraintViolation) =>
                    {
                        skipped += 1
                    }
                    Err(error) => return Err(error.into()),
                }
            }
            tx.commit()?;
            Ok(
                json!({"ok":true,"imported_runs":counts[0],"imported_events":counts[1],
            "imported_snapshots":counts[2],"skipped_lines":skipped}),
            )
        })
    }
}

fn import_line(
    conn: &Connection,
    scope: &str,
    line: &str,
    occurrences: &mut HashMap<String, i64>,
) -> rusqlite::Result<Option<usize>> {
    let Ok(line) = serde_json::from_str::<Value>(line) else {
        return Ok(None);
    };
    if line["version"] != 1 {
        return Ok(None);
    }
    let Some(index) = TABLES[..3]
        .iter()
        .position(|(name, _)| line["type"] == *name)
    else {
        return Ok(None);
    };
    let (table, columns) = TABLES[index];
    let record = &line["record"];
    let mut values = vec![SqlValue::Text(scope.to_owned())];
    for column in columns {
        let value = match (table, *column, record.get(*column)) {
            ("runs", "initial_visibility", None) | (_, _, Some(Value::Null)) => SqlValue::Null,
            ("runs", "visibility_confounded", None) => SqlValue::Integer(0),
            (_, _, Some(Value::String(text))) => SqlValue::Text(text.clone()),
            (_, _, Some(Value::Number(n))) if n.is_i64() => {
                SqlValue::Integer(n.as_i64().unwrap_or_default())
            }
            _ => return Ok(None),
        };
        values.push(value);
    }
    let names = columns.join(",");
    let mut placeholders = vec!["?"; values.len()].join(",");
    let mut statement = format!(
        "INSERT INTO {table}(scope_key,{names}) VALUES ({placeholders}) ON CONFLICT DO NOTHING"
    );
    if table == "runs" {
        let Some(summary) = record["summary_json"].as_str() else {
            return Ok(None);
        };
        values.push(SqlValue::Text(checksum(summary.as_bytes())));
        placeholders.push_str(",?");
        statement = format!("INSERT INTO runs(scope_key,{names},checksum) VALUES ({placeholders}) ON CONFLICT DO NOTHING");
    } else if table == "events" {
        let predicate = columns
            .iter()
            .map(|column| format!("{column} IS ?"))
            .collect::<Vec<_>>()
            .join(" AND ");
        // Preserve duplicates within an archive while allowing the same file
        // or a longer prefix of it to be imported repeatedly.
        let occurrence = occurrences.entry(record.to_string()).or_default();
        *occurrence += 1;
        let rank = SqlValue::Integer(*occurrence);
        statement = format!(
            "INSERT INTO events(scope_key,{names}) SELECT {placeholders}
            WHERE (SELECT count(*) FROM events WHERE scope_key IS ? AND {predicate}) < ?"
        );
        return conn
            .prepare_cached(&statement)?
            .execute(params_from_iter(
                values.iter().chain(&values).chain([&rank]),
            ))
            .map(|count| (count > 0).then_some(index));
    }
    conn.prepare_cached(&statement)?
        .execute(params_from_iter(&values))
        .map(|count| (count > 0).then_some(index))
}

fn wire_record(row: &rusqlite::Row<'_>, columns: &[&str]) -> Result<Value, String> {
    let mut record = Map::new();
    for (i, key) in columns.iter().enumerate() {
        let value = match row.get_ref(i).map_err(db_error)? {
            ValueRef::Null => Value::Null,
            ValueRef::Integer(n) => json!(n),
            ValueRef::Text(text) => {
                json!(std::str::from_utf8(text).map_err(|_| "Invalid UTF-8 in research database.")?)
            }
            ValueRef::Blob(bytes) => json!(encode_base64(bytes)),
            ValueRef::Real(n) => json!(n),
        };
        record.insert((*key).to_owned(), value);
    }
    Ok(Value::Object(record))
}

fn validate_query_record(record: &Value) -> Result<(), String> {
    if !record["name"]
        .as_str()
        .is_some_and(|name| !name.trim().is_empty() && name.len() <= 128)
    {
        return Err("Invalid saved research query name.".into());
    }
    super::sql::validate_sql(
        record["sql_text"]
            .as_str()
            .ok_or("Invalid research query SQL.")?,
    )
}

fn saved_count(conn: &Connection, scope: &str) -> Result<i64, String> {
    conn.query_row(
        "SELECT count(*) FROM saved_queries WHERE scope_key=?1",
        [scope],
        |r| r.get(0),
    )
    .map_err(db_error)
}

struct ByteBudget(usize);

impl std::io::Write for ByteBudget {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0 = self
            .0
            .checked_sub(bytes.len())
            .ok_or_else(|| std::io::Error::other("research bundle byte budget exceeded"))?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn decode_base64(encoded: &str) -> Result<Vec<u8>, String> {
    const ERROR: &str = "Invalid base64 in research bundle blob.";
    let value = |ch: u8| match ch {
        b'A'..=b'Z' => Ok(ch - b'A'),
        b'a'..=b'z' => Ok(ch - b'a' + 26),
        b'0'..=b'9' => Ok(ch - b'0' + 52),
        b'+' => Ok(62),
        b'/' => Ok(63),
        _ => Err(ERROR),
    };
    let mut input = encoded.as_bytes().chunks_exact(4);
    if !input.remainder().is_empty() {
        return Err(ERROR.into());
    }
    let mut output = Vec::with_capacity(encoded.len() / 4 * 3);
    while let Some(chunk) = input.next() {
        let a = value(chunk[0])?;
        let b = value(chunk[1])?;
        output.push((a << 2) | (b >> 4));
        if &chunk[2..] == b"==" && input.len() == 0 && b & 15 == 0 {
            break;
        }
        let c = value(chunk[2])?;
        output.push((b << 4) | (c >> 2));
        if chunk[3] == b'=' && input.len() == 0 && c & 3 == 0 {
            break;
        }
        output.push((c << 6) | value(chunk[3])?);
    }
    Ok(output)
}
