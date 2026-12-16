use rusqlite::{Connection, Result, params, types::ValueRef};
use serde_json::Value;
use std::path::Path;

pub struct EvidenceDb(Connection);

impl EvidenceDb {
    pub fn open(path: &Path) -> Result<Self> {
        let db = Connection::open(path)?;
        db.execute_batch("
            PRAGMA journal_mode=WAL;
            CREATE TABLE IF NOT EXISTS runs(
                run_id TEXT PRIMARY KEY, label TEXT, started_at INTEGER, meta_json TEXT);
            CREATE TABLE IF NOT EXISTS telemetry_snapshots(
                id INTEGER PRIMARY KEY AUTOINCREMENT, run_id TEXT, epoch_ms INTEGER,
                tab_id TEXT, arm_label TEXT, metrics_json TEXT);
            CREATE TABLE IF NOT EXISTS trace_events(
                id INTEGER PRIMARY KEY AUTOINCREMENT, run_id TEXT, epoch_ms INTEGER,
                tab_id TEXT, categories TEXT, event_count INTEGER, payload_json TEXT);
            CREATE TABLE IF NOT EXISTS process_samples(
                id INTEGER PRIMARY KEY AUTOINCREMENT, run_id TEXT, epoch_ms INTEGER,
                source_name TEXT, payload_json TEXT);
            CREATE TABLE IF NOT EXISTS intervention_trials(
                id INTEGER PRIMARY KEY AUTOINCREMENT, run_id TEXT, epoch_ms INTEGER,
                tab_id TEXT, arm_label TEXT, config_json TEXT, result_json TEXT);
        ")?;
        Ok(Self(db))
    }

    pub fn create_run(&self, label: &str, meta: &Value) -> Result<String> {
        let id = ulid::Ulid::new();
        self.0.execute("INSERT INTO runs VALUES (?, ?, ?, ?)",
            params![id.to_string(), label, id.timestamp_ms(), meta.to_string()])?;
        Ok(id.to_string())
    }

    pub fn record_snapshot(&self, run: &str, ms: i64, tab: &str, arm: &str, metrics: &Value) -> Result<()> {
        self.0.execute("INSERT INTO telemetry_snapshots VALUES (NULL, ?, ?, ?, ?, ?)",
            params![run, ms, tab, arm, metrics.to_string()])?;
        Ok(())
    }

    pub fn record_trace(&self, run: &str, ms: i64, tab: &str, categories: &str,
                        count: u64, payload: &Value) -> Result<()> {
        self.0.execute("INSERT INTO trace_events VALUES (NULL, ?, ?, ?, ?, ?, ?)",
            params![run, ms, tab, categories, count, payload.to_string()])?;
        Ok(())
    }

    pub fn record_process_sample(&self, run: &str, ms: i64, source: &str, payload: &Value) -> Result<()> {
        self.0.execute("INSERT INTO process_samples VALUES (NULL, ?, ?, ?, ?)",
            params![run, ms, source, payload.to_string()])?;
        Ok(())
    }

    pub fn record_intervention(&self, run: &str, ms: i64, tab: &str, arm: &str,
                               config: &Value, result: &Value) -> Result<()> {
        self.0.execute("INSERT INTO intervention_trials VALUES (NULL, ?, ?, ?, ?, ?, ?)",
            params![run, ms, tab, arm, config.to_string(), result.to_string()])?;
        Ok(())
    }

    pub fn update_latest_intervention(&self, run: &str, tab: &str, result: &Value) -> Result<()> {
        self.0.execute(
            "UPDATE intervention_trials SET result_json = ?
             WHERE id = (
                 SELECT id FROM intervention_trials
                 WHERE run_id = ? AND tab_id = ?
                 ORDER BY id DESC LIMIT 1
             )",
            params![result.to_string(), run, tab],
        )?;
        Ok(())
    }

    pub fn query_recent(&self, table: &str, limit: u32) -> Result<Vec<Value>> {
        let order = match table {
            "runs" => "started_at DESC, rowid DESC",
            "telemetry_snapshots" | "trace_events" | "process_samples" | "intervention_trials" =>
                "epoch_ms DESC, id DESC",
            _ => return Err(rusqlite::Error::InvalidParameterName(table.into())),
        };
        let mut stmt = self.0.prepare(&format!("SELECT * FROM {table} ORDER BY {order} LIMIT ?"))?;
        stmt.query_map([limit], |row| {
            let mut obj = serde_json::Map::new();
            for (i, name) in row.as_ref().column_names().enumerate() {
                let value = match row.get_ref(i)? {
                    ValueRef::Null => Value::Null,
                    ValueRef::Integer(n) => n.into(),
                    ValueRef::Text(_) if name.ends_with("_json") =>
                        serde_json::from_str(&row.get::<_, String>(i)?).map_err(|err|
                            rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, Box::new(err)))?,
                    _ => Value::String(row.get(i)?),
                };
                obj.insert(name.into(), value);
            }
            Ok(Value::Object(obj))
        })?.collect()
    }
}
