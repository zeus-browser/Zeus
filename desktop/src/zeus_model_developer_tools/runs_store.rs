//! Scoped Native QA run history with a bounded in-memory cache.
use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use zephium_core::time::json_u64_ms;
use zephium_core::{ids::ProfileId, work::WorkId};
use zephium_store::zeus_research_db::ZeusResearchDb;

/// The owner bridge uses its own profile scope, separate from every Work.
pub(super) type Scope = (ProfileId, Option<WorkId>);

/// Profile and Work identities are durable, including across desktop restarts.
pub(super) fn research_scope_key((profile, work): Scope) -> String {
    match work {
        Some(work) => format!("{profile}/work/{work}"),
        None => format!("{profile}/owner"),
    }
}
const MAX_RUNS: usize = 256;
const MAX_SCOPES: usize = 48;
pub(super) const MAX_SUMMARY_BYTES: usize = 1024 * 1024;
const MAX_SCOPE_BYTES: usize = 16 * MAX_SUMMARY_BYTES;

#[derive(Clone, Copy, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Kind {
    Observe,
    Experiment,
    AbExperiment,
    Trial,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Observe => "observe",
            Self::Experiment => "experiment",
            Self::AbExperiment => "ab_experiment",
            Self::Trial => "trial",
        }
    }
}

#[derive(Default)]
pub(super) struct RunFilters<'a> {
    pub(super) kind: Option<Kind>,
    pub(super) parent_run_id: Option<&'a str>,
    pub(super) nav_id: Option<&'a str>,
    pub(super) query: Option<&'a str>,
}

#[derive(Clone, Default, Deserialize, Serialize)]
pub(super) struct TrialMetadata {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) parent_run_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) trial_index: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) arm_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) nav_id: Option<String>,
}

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct RunMetadata {
    run_id: String,
    pub(super) kind: Kind,
    epoch_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    tab_id: Option<String>,
    url: Option<String>,
    captured_body_ids: Vec<String>,
    #[serde(default)]
    build_id: Option<String>,
    #[serde(default)]
    git_commit: Option<String>,
    #[serde(flatten)]
    trial: TrialMetadata,
}

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct Run {
    #[serde(flatten)]
    metadata: RunMetadata,
    summary: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    provenance: Option<super::native_telemetry::BuildProvenance>,
    #[serde(skip)]
    summary_bytes: usize,
    #[serde(skip)]
    persisted: bool,
}

#[derive(Default)]
struct ScopeHistory {
    runs: VecDeque<Run>,
    dropped_runs: u64,
    summary_bytes: usize,
    persistence_write_failures: u64,
}

#[derive(Default)]
struct Store {
    #[cfg(test)]
    next_id: u64,
    scopes: VecDeque<(Scope, ScopeHistory)>,
}

#[derive(Clone, Default)]
pub(crate) struct RunsStore {
    cache: Arc<Mutex<Store>>,
    #[cfg(test)]
    test_database: Option<Arc<ZeusResearchDb>>,
}

impl RunsStore {
    #[cfg(test)]
    pub(super) fn with_test_database(database: Arc<ZeusResearchDb>) -> Self {
        Self {
            test_database: Some(database),
            ..Self::default()
        }
    }

    fn lock(&self) -> MutexGuard<'_, Store> {
        self.cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn database(&self) -> Result<Option<&ZeusResearchDb>, String> {
        #[cfg(test)]
        {
            Ok(self.test_database.as_deref())
        }
        #[cfg(not(test))]
        {
            super::research_db().map(Some)
        }
    }

    pub(crate) fn clear_research_data(&self) -> Result<Value, String> {
        // Use the same cache-to-database lock order as insert so a concurrent
        // run cannot repopulate the cache with a pre-clear database entry.
        let mut store = self.lock();
        let database = self.database()?.ok_or("Research SQLite unavailable.")?;
        let result = database.clear_all_research_data();
        store.scopes.clear();
        result
    }

    pub(super) fn record(&self, scope: Scope, kind: Kind, result: &Value) -> String {
        let run_id = self.reserve_id();
        self.record_reserved(scope, run_id.clone(), kind, result);
        run_id
    }

    pub(super) fn record_capture(&self, scope: Scope, kind: Kind, reply: &mut Value) -> String {
        let run_id = self.reserve_id();
        let persisted = self.insert(scope, run_id.clone(), kind, TrialMetadata::default(), reply);
        let counts = async_row_counts(reply);
        if let Some(fields) = reply.as_object_mut() {
            fields.remove("_async_lifecycle_events");
            fields.remove("_async_cdp_segments");
        }
        if let Some((page, cdp)) = counts {
            write_async_receipt(reply, &run_id, page, cdp, persisted);
        }
        run_id
    }

    pub(super) fn reserve_id(&self) -> String {
        #[cfg(test)]
        if self.test_database.is_none() {
            let mut store = self.lock();
            store.next_id += 1;
            return format!("r{}", store.next_id);
        }
        // Retain the numeric run ID format while avoiding reuse across restarts.
        let id = u128::from_be_bytes(ProfileId::generate().bytes());
        format!("r{id}")
    }

    pub(super) fn record_reserved(&self, scope: Scope, run_id: String, kind: Kind, result: &Value) {
        self.insert(scope, run_id, kind, TrialMetadata::default(), result);
    }

    pub(super) fn record_child(
        &self,
        scope: Scope,
        trial: TrialMetadata,
        result: &Value,
    ) -> String {
        let run_id = self.reserve_id();
        self.insert(scope, run_id.clone(), Kind::Trial, trial, result);
        run_id
    }

    fn insert(
        &self,
        scope: Scope,
        run_id: String,
        kind: Kind,
        mut trial: TrialMetadata,
        result: &Value,
    ) -> bool {
        let time = json_u64_ms(&result["epoch_ms"]).unwrap_or_else(epoch_ms);
        if trial.nav_id.is_none() {
            trial.nav_id = result["nav_id"]
                .as_str()
                .or_else(|| result["observer_diagnostics"]["nav_id"].as_str())
                .map(str::to_owned);
        }
        if trial.parent_run_id.is_none() {
            trial.parent_run_id = result["parent_run_id"].as_str().map(str::to_owned);
        }
        let url = result["url"].as_str().and_then(origin_path);
        let captured_body_ids = body_ids(result);
        let mut summary = bounded_summary(result, url.as_deref());
        let streamed = async_row_counts(result);
        if let Some((page, cdp)) = streamed {
            summary["runtime_diagnostics"]["async_lifecycle"] =
                result["runtime_diagnostics"]["async_lifecycle"].clone();
            write_async_receipt(&mut summary, &run_id, page, cdp, true);
        }
        let summary_bytes = summary.to_string().len();
        let mut run = Run {
            metadata: RunMetadata {
                run_id,
                kind,
                epoch_ms: time,
                tab_id: result["tab_id"].as_str().map(str::to_owned),
                url,
                captured_body_ids,
                build_id: Some(env!("ZEUS_BUILD_ID").into()),
                git_commit: Some(env!("ZEUS_GIT_COMMIT").into()),
                trial,
            },
            summary,
            provenance: Some(super::native_telemetry::BuildProvenance::current()),
            summary_bytes,
            persisted: false,
        };
        let mut store = self.lock();
        let persisted = self.database().and_then(|database| {
            let Some(database) = database else {
                return Ok(false);
            };
            let mut events = Vec::new();
            run.append_timeline_events(result, &mut events);
            for event in &mut events {
                if event.get("layer").is_none() {
                    event["layer"] = json!("runs");
                }
            }
            // Persist the exact aggregate for large experiment plans while
            // keeping the same bounded fallback for the process-local cache.
            let archived = if kind == Kind::AbExperiment && run.summary["history_truncated"] == true
            {
                let cached = std::mem::replace(
                    &mut run.summary,
                    normalized_summary(result, run.metadata.url.as_deref()),
                );
                let archived = json!(run).to_string();
                run.summary = cached;
                archived
            } else {
                json!(run).to_string()
            };
            let metadata = &run.metadata;
            database.upsert_run_with_async_evidence(
                &research_scope_key(scope),
                &metadata.run_id,
                kind.as_str(),
                i64::try_from(time).unwrap_or(i64::MAX),
                metadata.trial.nav_id.as_deref(),
                metadata.trial.parent_run_id.as_deref(),
                metadata.tab_id.as_deref(),
                &archived,
                &events,
                Some(result),
            )?;
            Ok(true)
        });
        run.persisted = matches!(persisted, Ok(true));
        if let Some((page, cdp)) = streamed.filter(|_| !run.persisted) {
            write_async_receipt(&mut run.summary, &run.metadata.run_id, page, cdp, false);
        }
        run.summary_bytes = run.summary.to_string().len();
        let summary_bytes = run.summary_bytes;
        if persisted.is_err() {
            crate::write_diagnostic(format_args!(
                "Zeus QA run persistence unavailable; retained in the run cache"
            ));
        }
        let mut history = store
            .scopes
            .iter()
            .position(|(key, _)| *key == scope)
            .and_then(|index| store.scopes.remove(index))
            .map(|(_, history)| history)
            .unwrap_or_default();
        if persisted.is_err() {
            history.persistence_write_failures =
                history.persistence_write_failures.saturating_add(1);
        }
        while history.runs.len() >= MAX_RUNS
            || history.summary_bytes + summary_bytes > MAX_SCOPE_BYTES
        {
            let oldest = history
                .runs
                .pop_front()
                .expect("history exceeds its budget");
            history.summary_bytes -= oldest.summary_bytes;
            history.dropped_runs += 1;
        }
        history.summary_bytes += summary_bytes;
        history.runs.push_back(run);
        if store.scopes.len() == MAX_SCOPES {
            store.scopes.pop_front();
        }
        store.scopes.push_back((scope, history));
        matches!(persisted, Ok(true))
    }

    fn read<T>(&self, scope: Scope, read: impl FnOnce(&ScopeHistory) -> T) -> Option<T> {
        self.lock()
            .scopes
            .iter()
            .find(|(key, _)| *key == scope)
            .map(|(_, history)| read(history))
    }

    /// Return metadata in oldest-to-newest recording order.
    pub(super) fn list(&self, scope: Scope) -> Vec<RunMetadata> {
        self.read(scope, |history| {
            history
                .runs
                .iter()
                .map(|run| run.metadata.clone())
                .collect()
        })
        .unwrap_or_default()
    }

    pub(super) fn list_filtered(
        &self,
        scope: Scope,
        filters: RunFilters<'_>,
        offset: usize,
        limit: usize,
    ) -> (Vec<Value>, usize) {
        let mut cached = self
            .read(scope, |history| {
                history
                    .runs
                    .iter()
                    .filter_map(|run| {
                        let metadata = &run.metadata;
                        if filters.kind.is_some_and(|kind| metadata.kind != kind)
                            || filters.parent_run_id.is_some_and(|id| {
                                metadata.trial.parent_run_id.as_deref() != Some(id)
                            })
                            || filters
                                .nav_id
                                .is_some_and(|id| metadata.trial.nav_id.as_deref() != Some(id))
                        {
                            return None;
                        }
                        let row = json!(metadata);
                        filters
                            .query
                            .is_none_or(|query| row.to_string().contains(query))
                            .then_some((row, run.persisted))
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        if let Ok(Some(db)) = self.database() {
            let key = research_scope_key(scope);
            for (row, persisted) in &mut cached {
                if !*persisted {
                    *persisted = row["run_id"]
                        .as_str()
                        .is_some_and(|id| db.has_run(&key, id).unwrap_or(false));
                }
            }
        }
        let unsaved_count = cached.iter().filter(|(_, persisted)| !persisted).count();
        let db_offset = offset.saturating_sub(unsaved_count);
        let db_page = self.database().ok().flatten().and_then(|database| {
            database
                .list_runs(
                    &research_scope_key(scope),
                    filters.kind.map(Kind::as_str),
                    filters.parent_run_id,
                    filters.nav_id,
                    filters.query,
                    limit.saturating_add(unsaved_count),
                    db_offset,
                )
                .ok()
        });
        if let Some(mut db_page) = db_page {
            let db_count = db_page["total_matched"].as_u64();
            let rows = db_page["runs"].take();
            if let (Some(db_count), Value::Array(mut rows)) = (db_count, rows) {
                let db_count = usize::try_from(db_count).unwrap_or(usize::MAX);
                let omitted = db_offset.min(db_count);
                rows.extend(
                    cached
                        .into_iter()
                        .filter_map(|(row, persisted)| (!persisted).then_some(row)),
                );
                // Offset needs at most one extra row from the database for
                // each cache-only entry that could sort before the page.
                rows.sort_by(|left, right| run_order(left).cmp(&run_order(right)));
                let page = rows
                    .into_iter()
                    .skip(offset - omitted)
                    .take(limit)
                    .collect();
                return (page, db_count.saturating_add(unsaved_count));
            }
        }
        let total = cached.len();
        let page = cached
            .into_iter()
            .skip(offset)
            .take(limit)
            .map(|(row, _)| row)
            .collect();
        (page, total)
    }

    pub(super) fn references_body(&self, scope: Scope, body_id: &str) -> bool {
        self.list(scope)
            .iter()
            .any(|run| run.captured_body_ids.iter().any(|id| id == body_id))
    }

    pub(super) fn get(&self, scope: Scope, run_id: &str) -> Option<Run> {
        let cached = self
            .read(scope, |history| {
                history
                    .runs
                    .iter()
                    .find(|run| run.metadata.run_id == run_id)
                    .cloned()
            })
            .flatten();
        let persisted = || {
            let database = self.database().ok().flatten()?;
            let json = database
                .get_run_json(&research_scope_key(scope), run_id)
                .ok()
                .flatten()?;
            serde_json::from_str(&json).ok()
        };
        // A scoped import may replace the SQLite copy of a cached run.
        persisted().or(cached)
    }

    /// Project run metadata and retained events without putting the full summary on the timeline.
    pub(super) fn timeline_items(&self, scope: Scope) -> Vec<Value> {
        self.read(scope, |history| {
            let mut rows = Vec::new();
            for run in &history.runs {
                let mut row = json!(run.metadata);
                for key in ["navigation_kind", "page_session_id"] {
                    if let Some(value) = run.summary.get(key).filter(|value| value.is_string()) {
                        row[key] = value.clone();
                    }
                }
                rows.push(row);
                run.append_timeline_events(&run.summary, &mut rows);
            }
            rows
        })
        .unwrap_or_default()
    }

    pub(super) fn stats(&self, scope: Scope) -> Value {
        let ([observe, experiment, ab_experiment, trial], dropped_runs, persistence_write_failures) =
            self.read(scope, |history| {
                let mut counts = [0; 4];
                for run in &history.runs {
                    counts[match run.metadata.kind {
                        Kind::Observe => 0,
                        Kind::Experiment => 1,
                        Kind::AbExperiment => 2,
                        Kind::Trial => 3,
                    }] += 1;
                }
                (
                    counts,
                    history.dropped_runs,
                    history.persistence_write_failures,
                )
            })
            .unwrap_or_default();
        json!({
            "stored_runs":observe + experiment + ab_experiment + trial,
            "dropped_runs":dropped_runs,
            "persistence_write_failures":persistence_write_failures,
            "observe":observe,"experiment":experiment,"ab_experiment":ab_experiment,
            "trial":trial,
            "capacity":MAX_RUNS,"detail_capacity_bytes":MAX_SUMMARY_BYTES,
            "scope_capacity_bytes":MAX_SCOPE_BYTES
        })
    }
}

fn run_order(row: &Value) -> (u64, usize, &str) {
    let id = row["run_id"].as_str().unwrap_or_default();
    (
        json_u64_ms(&row["epoch_ms"]).unwrap_or_default(),
        id.len(),
        id,
    )
}

pub(super) fn async_sub_kind(event: &Value) -> &'static str {
    match event["async_kind"].as_str() {
        Some("media_operation") => "media_operation",
        Some("network_operation") => "network_operation",
        Some("dom_mutation") => "dom_mutation",
        Some("scriptlet") => "scriptlet_invocation",
        Some("event_dispatch") => "event_dispatch",
        _ => "async_lifecycle",
    }
}

impl Run {
    fn append_timeline_events(&self, summary: &Value, rows: &mut Vec<Value>) {
        for (events, sub_kind) in [
            (&summary["network_responses"], "network_response"),
            (&summary["network"]["responses"], "network_response"),
            (&summary["network_events"], "network_response"),
            (&summary["early_network_events"], "network_response"),
            (&summary["network_failures"], "network_failure"),
            (&summary["network"]["failures"], "network_failure"),
            (&summary["scriptlet_trace"], "scriptlet_trace"),
            (&summary["scriptlet_trace"]["events"], "scriptlet_trace"),
            (&summary["spa_transitions"], "spa_transition"),
            (&summary["media_pipeline"]["events"], "media_pipeline"),
            (
                &summary["media_pipeline"]["buffer_appends"],
                "buffer_append",
            ),
            (
                &summary["runtime_diagnostics"]["data_consumptions"],
                "data_consumption",
            ),
            (&summary["runtime_diagnostics"]["long_timers"], "long_timer"),
            (
                &summary["runtime_diagnostics"]["async_lifecycle"]["events"],
                "async_lifecycle",
            ),
            (&summary["_async_lifecycle_events"], "async_lifecycle"),
            (&summary["_async_cdp_segments"], "async_causality"),
            (&summary["async_causality"]["events"], "async_causality"),
        ] {
            for event in events.as_array().into_iter().flatten() {
                let Some(mut fields) = event.as_object().cloned() else {
                    continue;
                };
                fields.insert("run_id".into(), json!(self.metadata.run_id));
                if matches!(sub_kind, "async_causality" | "async_lifecycle") {
                    let kind = match (sub_kind, event["sub_kind"].as_str()) {
                        ("async_lifecycle", _) => async_sub_kind(event),
                        (_, Some("native_async_stack_segment")) => "native_async_stack_segment",
                        _ => "async_causality",
                    };
                    fields.insert("layer".into(), json!("async_causality"));
                    fields.insert("sub_kind".into(), json!(kind));
                } else {
                    fields.remove("layer");
                    fields.insert("sub_kind".into(), json!(sub_kind));
                }
                if let Some(tab_id) = &self.metadata.tab_id {
                    fields.insert("tab_id".into(), json!(tab_id));
                }
                let occurrence = event.get("event_epoch_ms").unwrap_or(&event["epoch_ms"]);
                let occurrence = json_u64_ms(occurrence);
                fields.insert("epoch_ms".into(), json!(occurrence));
                fields.insert("event_epoch_ms".into(), json!(occurrence));
                let collected =
                    json_u64_ms(&event["collected_epoch_ms"]).unwrap_or(self.metadata.epoch_ms);
                fields.insert("collected_epoch_ms".into(), json!(collected));
                fields.insert(
                    "timestamp_source".into(),
                    json!(if occurrence.is_some() {
                        "event"
                    } else {
                        "missing"
                    }),
                );
                for (key, inherited) in [
                    ("nav_id", &self.metadata.trial.nav_id),
                    ("parent_run_id", &self.metadata.trial.parent_run_id),
                ] {
                    if let Some(id) = inherited.as_ref().filter(|_| !event[key].is_string()) {
                        fields.insert(key.into(), json!(id));
                    }
                }
                rows.push(Value::Object(fields));
            }
        }
    }
}

pub(super) fn epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn origin_path(raw: &str) -> Option<String> {
    let url = tauri::Url::parse(raw).ok()?;
    matches!(url.scheme(), "http" | "https")
        .then(|| format!("{}{}", url.origin().ascii_serialization(), url.path()))
}

fn body_ids(result: &Value) -> Vec<String> {
    fn array<'a>(value: &'a Value, key: &str) -> Option<&'a Vec<Value>> {
        value.get(key).and_then(Value::as_array)
    }
    let rows = std::iter::once(result).chain(array(result, "raw_trials").into_iter().flatten());
    let mut seen = HashSet::new();
    let mut ids = Vec::new();
    for row in rows {
        let captures = array(row, "captured_bodies")
            .into_iter()
            .flatten()
            .map(|body| &body["body_id"]);
        for id in captures
            .chain(array(row, "captured_body_ids").into_iter().flatten())
            .filter_map(Value::as_str)
        {
            if id
                .strip_prefix('b')
                .and_then(|digits| digits.parse::<u128>().ok())
                .is_some_and(|number| {
                    number > 0 && id.bytes().skip(1).all(|byte| byte.is_ascii_digit())
                })
                && seen.insert(id)
            {
                ids.push(id.to_owned());
            }
        }
    }
    ids
}

fn async_row_counts(reply: &Value) -> Option<(usize, usize)> {
    let page = reply["_async_lifecycle_events"].as_array();
    let cdp = reply["_async_cdp_segments"].as_array();
    (page.is_some() || cdp.is_some()).then(|| (page.map_or(0, Vec::len), cdp.map_or(0, Vec::len)))
}

fn write_async_receipt(reply: &mut Value, run_id: &str, count: usize, cdp: usize, persisted: bool) {
    let report = &mut reply["runtime_diagnostics"]["async_lifecycle"];
    let committed = if persisted { count } else { 0 };
    report["persisted_count"] = json!(committed);
    report["persisted_event_count"] = json!(committed);
    report["unpersisted_event_count"] = json!(count - committed);
    if !persisted && count > 0 {
        report["truncated"] = json!(true);
        report["lossless"] = json!(false);
    }
    report["cursor_hint"] = if persisted {
        json!({"op":"cursor_events","run_id":run_id,"layer":"async_causality"})
    } else {
        Value::Null
    };
    if reply["async_causality"].is_object() {
        reply["async_causality"]["cdp_segments_persisted"] = json!(if persisted { cdp } else { 0 });
        reply["async_causality"]["cursor_hint"] =
            reply["runtime_diagnostics"]["async_lifecycle"]["cursor_hint"].clone();
        if !persisted && (count > 0 || cdp > 0) {
            reply["async_causality"]["truncated"] = json!(true);
            reply["async_causality"]["lossless"] = json!(false);
            reply["runtime_diagnostics"]["async_lifecycle"]["lossless"] = json!(false);
        }
    }
}

fn normalized_summary(result: &Value, url: Option<&str>) -> Value {
    let Some(source) = result.as_object() else {
        return json!({"history_truncated":true});
    };
    // The witnessed tab and drained rows are stored separately from the run summary.
    let mut fields: serde_json::Map<_, _> = source
        .iter()
        .filter(|(key, _)| {
            !matches!(
                key.as_str(),
                "tab_id" | "_async_lifecycle_events" | "_async_cdp_segments"
            )
        })
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    if let Some(field) = fields.get_mut("url") {
        *field = json!(url);
    }
    // Body text remains in the existing scoped body store.
    if let Some(bodies) = fields
        .get_mut("captured_bodies")
        .and_then(Value::as_array_mut)
    {
        for body in bodies.iter_mut().filter_map(Value::as_object_mut) {
            body.remove("body");
        }
    }
    Value::Object(fields)
}

fn bounded_summary(result: &Value, url: Option<&str>) -> Value {
    let mut summary = normalized_summary(result, url);
    if summary.to_string().len() <= MAX_SUMMARY_BYTES {
        return summary;
    }
    summary["history_truncated"] = json!(true);
    let mut fields: Vec<_> = summary
        .as_object()
        .expect("summary is an object")
        .iter()
        .filter(|(key, _)| key.as_str() != "history_truncated")
        .map(|(key, value)| (key.clone(), key.len() + value.to_string().len()))
        .collect();
    fields.sort_unstable_by_key(|(_, size)| std::cmp::Reverse(*size));
    for (key, _) in fields {
        summary
            .as_object_mut()
            .expect("summary is an object")
            .remove(&key);
        if summary.to_string().len() <= MAX_SUMMARY_BYTES {
            break;
        }
    }
    summary
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zeus_model_runs_store_clear_removes_persisted_and_cached_runs() {
        let db = Arc::new(ZeusResearchDb::open_in_memory().unwrap());
        let runs = RunsStore::with_test_database(db.clone());
        let scope = (ProfileId::from(1), Some(WorkId::from(2)));
        let id = runs.record(scope, Kind::Observe, &json!({}));
        assert_eq!(db.storage_stats().unwrap()["run_count"], 1);
        assert_eq!(runs.list(scope).len(), 1);

        assert_eq!(runs.clear_research_data().unwrap()["ok"], true);
        assert_eq!(db.storage_stats().unwrap()["run_count"], 0);
        assert!(runs.list(scope).is_empty());
        assert!(runs.get(scope, &id).is_none());

        let next = runs.record(scope, Kind::Observe, &json!({}));
        assert_ne!(id, next);
        assert_eq!(db.storage_stats().unwrap()["run_count"], 1);
    }

    #[test]
    fn zeus_model_runs_store_isolates_profile_work_and_bridge_scopes() {
        let runs = RunsStore::default();
        let scope = (ProfileId::from(1), Some(WorkId::from(2)));
        runs.record(
            scope,
            Kind::Observe,
            &json!({
                "epoch_ms":42, "url":"https://alice:secret@example.test/a?query=hidden#fragment"
            }),
        );
        for other in [
            (scope.0, None),
            (scope.0, Some(WorkId::from(3))),
            (ProfileId::from(4), scope.1),
        ] {
            assert!(runs.list(other).is_empty());
            assert!(runs.get(other, "r1").is_none());
        }
        let rows = runs.timeline_items(scope);
        assert_eq!(rows[0]["url"], "https://example.test/a");
        assert_eq!(rows[0]["epoch_ms"], 42);
        assert_eq!(
            runs.get(scope, "r1").unwrap().summary["url"],
            rows[0]["url"]
        );
        assert_eq!(runs.stats(scope)["observe"], 1);
    }

    #[test]
    fn zeus_model_runs_store_archives_binary_provenance_across_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("research.sqlite");
        let open = || RunsStore {
            test_database: Some(Arc::new(ZeusResearchDb::open(&path).unwrap())),
            ..RunsStore::default()
        };
        let scope = (ProfileId::from(1), None);
        let run_id = open().record(
            scope,
            Kind::Observe,
            &json!({
                "build_id":"spoofed", "git_commit":"spoofed",
            }),
        );
        let store = open();
        let run = json!(store.get(scope, &run_id).unwrap());
        assert_eq!(run["build_id"], env!("ZEUS_BUILD_ID"));
        assert_eq!(run["git_commit"], env!("ZEUS_GIT_COMMIT"));
        assert_eq!(run["provenance"]["build_id"], run["build_id"]);
        assert_eq!(run["provenance"]["git_commit"], run["git_commit"]);
        let rows = store
            .database()
            .unwrap()
            .unwrap()
            .query_sql(
                &research_scope_key(scope),
                "SELECT build_id,git_commit FROM v_runs",
                0,
                0,
            )
            .unwrap();
        assert_eq!(
            rows["rows"],
            json!([[env!("ZEUS_BUILD_ID"), env!("ZEUS_GIT_COMMIT")]])
        );
    }

    #[test]
    fn zeus_model_runs_store_reads_prior_runs_and_keeps_cache_only_rows() {
        let database = Arc::new(ZeusResearchDb::open_in_memory().unwrap());
        let scope = (ProfileId::from(1), Some(WorkId::from(2)));
        let owner_scope = (scope.0, None);
        let prior_run = {
            let store = RunsStore {
                test_database: Some(Arc::clone(&database)),
                ..RunsStore::default()
            };
            store.record(
                scope,
                Kind::Experiment,
                &json!({
                    "epoch_ms":10,
                    "nav_id":"nav7",
                    "network_responses":[{"request_id":"42"}]
                }),
            )
        };
        assert_eq!(
            database.stats(&research_scope_key(scope))["events_count"],
            1
        );

        let mut store = RunsStore::default();
        let cache_only_run = store.record(scope, Kind::Experiment, &json!({"epoch_ms":20}));
        store.test_database = Some(database);
        assert_eq!(
            store.get(scope, &prior_run).unwrap().summary["nav_id"],
            "nav7"
        );
        assert!(store.get(owner_scope, &prior_run).is_none());

        let (first_page, total) = store.list_filtered(scope, RunFilters::default(), 0, 1);
        assert_eq!(total, 2);
        assert_eq!(first_page[0]["run_id"], prior_run);
        assert!(first_page[0].get("summary").is_none());
        let (second_page, total) = store.list_filtered(scope, RunFilters::default(), 1, 1);
        assert_eq!(total, 2);
        assert_eq!(second_page[0]["run_id"], cache_only_run);
        let (empty_page, total) = store.list_filtered(scope, RunFilters::default(), 99, 1);
        assert!(empty_page.is_empty());
        assert_eq!(total, 2);
        let (page, total) = store.list_filtered(
            scope,
            RunFilters {
                nav_id: Some("nav7"),
                ..RunFilters::default()
            },
            0,
            10,
        );
        assert_eq!(total, 1);
        assert_eq!(page[0]["run_id"], prior_run);
    }

    #[test]
    fn zeus_model_runs_store_archives_native_async_segments_and_request_links() {
        let database = Arc::new(ZeusResearchDb::open_in_memory().unwrap());
        let runs = RunsStore::with_test_database(database.clone());
        let scope = (ProfileId::from(1), None);
        runs.record(scope, Kind::Observe, &json!({
            "nav_id":"nav12",
            "network_events":[{"event_id":"response","parent_event_id":"stack","causal_certainty":"confirmed","epoch_ms":17}],
            "async_causality":{"events":[{
                "event_id":"stack","sub_kind":"native_async_stack_segment","causal_certainty":"unknown",
                "async_stack_source":"cdp_native","collected_epoch_ms":15
            }]}
        }));
        let key = research_scope_key(scope);
        let graph = database
            .traverse_event_graph(
                &key,
                None,
                Some("response"),
                None,
                None,
                "reverse",
                3,
                10,
                false,
            )
            .unwrap();
        let stack = &graph["nodes"][1];
        assert_eq!(stack["layer"], "async_causality");
        assert_eq!(stack["sub_kind"], "native_async_stack_segment");
        assert_eq!(stack["async_stack_source"], "cdp_native");
        assert_eq!(stack["collected_epoch_ms"], 15);
        assert!(stack["event_epoch_ms"].is_null());
        assert_eq!(graph["edges"][0]["from"], "stack");
    }

    #[test]
    fn zeus_model_runs_store_archives_page_lifecycle_for_reverse_graphs() {
        let database = Arc::new(ZeusResearchDb::open_in_memory().unwrap());
        let runs = RunsStore::with_test_database(database.clone());
        let scope = (ProfileId::from(1), None);
        let mut events = Vec::new();
        let mut parent = None;
        for (index, kind) in [
            "event_listener",
            "microtask",
            "message_channel",
            "timer",
            "raf",
        ]
        .into_iter()
        .enumerate()
        {
            for phase in ["registered", "executed"] {
                let id = format!("pg_1_test:{}", events.len() + 1);
                events.push(json!({
                    "event_id":id,"parent_event_id":parent,"phase":phase,"async_kind":kind,
                    "async_id":format!("pg_1_test:{}", index + 11),"epoch_ms":10 + index,
                    "async_stack_source":"page_observer","causal_certainty":"direct"
                }));
                parent = Some(id);
            }
        }
        runs.record(
            scope,
            Kind::Experiment,
            &json!({
                "nav_id":"nav12","runtime_diagnostics":{"async_lifecycle":{"events":events}}
            }),
        );
        let key = research_scope_key(scope);
        let counts = database.query_sql(
            &key,
            "SELECT COUNT(*) FROM v_events WHERE layer='async_causality' AND sub_kind='async_lifecycle'",
            20,
            0,
        ).unwrap();
        assert_eq!(counts["rows"], json!([[10]]));
        let reverse = |seed| {
            database
                .traverse_event_graph(&key, None, seed, None, None, "reverse", 6, 20, false)
                .unwrap()
        };
        let first = reverse(parent.as_deref());
        let first_nodes = first["nodes"].as_array().unwrap();
        assert_eq!(first_nodes.len(), 7);
        let second = reverse(first_nodes.last().unwrap()["event_id"].as_str());
        let second_nodes = second["nodes"].as_array().unwrap();
        let nodes: Vec<_> = first_nodes
            .iter()
            .chain(second_nodes.iter().skip(1))
            .collect();
        assert_eq!(nodes.len(), 10);
        for (actual, expected) in nodes.iter().zip(events.iter().rev()) {
            assert_eq!(actual["event_id"], expected["event_id"]);
            assert_eq!(actual["parent_event_id"], expected["parent_event_id"]);
            assert_eq!(actual["layer"], "async_causality");
            assert_eq!(actual["sub_kind"], "async_lifecycle");
            assert_eq!(actual["async_stack_source"], "page_observer");
        }
        assert_eq!(first["edges"].as_array().unwrap().len(), 6);
        assert_eq!(second["edges"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn runs_store_persists_full_async_evidence_outside_the_bounded_summary() {
        let db = Arc::new(ZeusResearchDb::open_in_memory().unwrap());
        let runs = RunsStore::with_test_database(db.clone());
        let scope = (ProfileId::from(1), None);
        let key = research_scope_key(scope);
        let frames = json!([{"fn_name":"pooled","line":7}]);
        let run_id = runs.record(scope, Kind::Observe, &json!({
            "ok":true,
            "caller_stacks":[{"stack_hash":"stk_root","frames":frames,"frame_count":1}],
            "media_pipeline":{"caller_stacks":[{"stack_hash":"stk_media","frames":frames,"frame_count":1}]},
            "async_causality":{
                "impl_loss":{"dropped_segments":3},
                "unresolved_references":[{"kind":"continuation","reference_id":"ref","category":"impl_loss",
                    "reason":"pending","diagnostic":"x".repeat(MAX_SUMMARY_BYTES)}]
            }
        }));
        for hash in ["stk_root", "stk_media"] {
            assert_eq!(
                db.get_caller_stack(&key, hash).unwrap().unwrap()["frames"],
                frames
            );
        }
        let refs = db
            .list_unresolved_references(&key, Some(&run_id), true, 10)
            .unwrap();
        assert_eq!(refs.len(), 1);
        assert_eq!(
            refs[0]["detail"]["diagnostic"].as_str().unwrap().len(),
            MAX_SUMMARY_BYTES
        );
    }

    #[test]
    fn zeus_model_drained_async_stream_is_cursor_pageable_without_inline_rows() {
        let database = Arc::new(ZeusResearchDb::open_in_memory().unwrap());
        let runs = RunsStore::with_test_database(database.clone());
        let scope = (ProfileId::from(1), None);
        let key = research_scope_key(scope);
        let events: Vec<_> = (1..=7_964)
            .map(|id| {
                json!({
                    "event_id":format!("pg_1_test:{id}"), "async_kind":"timer", "epoch_ms":id
                })
            })
            .collect();
        let mut reply = json!({
            "ok":true,"nav_id":"nav1","_async_lifecycle_events":events,
            "_async_cdp_segments":[{
                "event_id":"cdp-segment","sub_kind":"native_async_stack_segment",
                "async_stack_source":"cdp_native","collected_epoch_ms":8_000
            }],
            "async_causality":{"cdp_segments_retained":1,"capture_completed":true,"lossless":true},
            "runtime_diagnostics":{"async_lifecycle":{
                "total_events":7_964,"dropped_count":0,"dropped_range":null,"truncated":false,
                "capture_completed":true,"lossless":true
            }}
        });
        let run_id = runs.record_capture(scope, Kind::Observe, &mut reply);
        let report = &reply["runtime_diagnostics"]["async_lifecycle"];
        assert_eq!(report["persisted_count"], 7_964);
        assert_eq!(report["persisted_event_count"], 7_964);
        assert_eq!(
            report["cursor_hint"],
            json!({"op":"cursor_events","run_id":run_id,"layer":"async_causality"})
        );
        assert!(reply.get("_async_lifecycle_events").is_none());
        assert!(reply.get("_async_cdp_segments").is_none());
        assert_eq!(reply["async_causality"]["cdp_segments_persisted"], 1);
        assert_eq!(report["capture_completed"], true);
        assert_eq!(report["lossless"], true);
        assert!(reply.to_string().len() < 1024);
        let mut count = 0;
        let mut native_count = 0;
        let mut cursor = None;
        loop {
            let page = database
                .query_events_cursor(&key, Some("async_causality"), Some(&run_id), cursor, 200)
                .unwrap();
            for item in page["items"].as_array().unwrap() {
                if item["data"]["async_stack_source"] == "cdp_native" {
                    native_count += 1;
                    assert_eq!(item["data"]["event_id"], "cdp-segment");
                    continue;
                }
                count += 1;
                assert_eq!(item["data"]["event_id"], format!("pg_1_test:{count}"));
            }
            if page["has_more"] == false {
                break;
            }
            cursor = page["next_cursor"].as_i64();
        }
        assert_eq!(count, 7_964);
        assert_eq!(native_count, 1);
    }

    #[test]
    fn zeus_model_runs_store_projects_native_and_nested_events() {
        let runs = RunsStore::default();
        let scope = (ProfileId::from(1), None);
        let id = runs.record_child(
            scope,
            TrialMetadata {
                parent_run_id: Some("r9".into()),
                ..TrialMetadata::default()
            },
            &json!({
                "epoch_ms":10,"tab_id":"tab-a","observer_diagnostics":{"nav_id":"nav12"},
                "network":{"responses":[null,{"request_id":"1","epoch_ms":11,"tab_id":"untrusted"}],
                           "failures":[{"request_id":"2","nav_id":"nav13","parent_run_id":"r8"}]},
                "network_events":[{"request_id":"3"}],
                "early_network_events":[{"request_id":"4"}],
                "scriptlet_trace":{"events":[{"epoch_ms":12}]}
            }),
        );
        let rows = runs.timeline_items(scope);
        assert_eq!(rows.len(), 6);
        assert!(rows.iter().all(|row| row["run_id"] == id));
        assert!(rows.iter().all(|row| row["tab_id"] == "tab-a"));
        assert_eq!(json!(runs.list(scope)[0])["tab_id"], "tab-a");
        assert_eq!(rows[0]["nav_id"], "nav12");
        for (row, request_id) in rows[1..4].iter().zip(["1", "3", "4"]) {
            assert_eq!(row["sub_kind"], "network_response");
            assert_eq!(row["request_id"], request_id);
            assert_eq!(row["nav_id"], "nav12");
            assert_eq!(row["parent_run_id"], "r9");
        }
        assert_eq!(rows[1]["epoch_ms"], 11);
        assert_eq!(rows[4]["sub_kind"], "network_failure");
        assert_eq!(rows[4]["nav_id"], "nav13");
        assert_eq!(rows[4]["parent_run_id"], "r8");
        assert_eq!(rows[4]["epoch_ms"], Value::Null);
        assert_eq!(rows[4]["event_epoch_ms"], Value::Null);
        assert_eq!(rows[4]["collected_epoch_ms"], 10);
        assert_eq!(rows[4]["timestamp_source"], "missing");
        assert_eq!(rows[5]["sub_kind"], "scriptlet_trace");
        assert_eq!(rows[5]["epoch_ms"], 12);
        assert!(runs.timeline_items((ProfileId::from(2), None)).is_empty());
    }

    #[test]
    fn zeus_model_runs_store_evicts_the_oldest_entry_in_its_scope() {
        let runs = RunsStore::default();
        let scope = (ProfileId::from(1), None);
        let other = (ProfileId::from(2), None);
        runs.record(other, Kind::AbExperiment, &json!({}));
        for _ in 0..=MAX_RUNS {
            runs.record(scope, Kind::Experiment, &json!({}));
        }
        let retained = runs.list(scope);
        assert_eq!(retained.len(), MAX_RUNS);
        assert!(runs.get(scope, "r2").is_none());
        assert_eq!(retained[0].run_id, "r3");
        assert!(runs.get(other, "r1").is_some());
        assert_eq!(runs.stats(scope)["dropped_runs"], 1);
        assert_eq!(runs.stats(other)["dropped_runs"], 0);
    }

    #[test]
    fn zeus_model_runs_store_evicts_by_scope_byte_budget() {
        let runs = RunsStore::default();
        let scope = (ProfileId::from(1), None);
        let detail = json!({"detail":"x".repeat(MAX_SUMMARY_BYTES - 32)});
        let capacity = MAX_SCOPE_BYTES / MAX_SUMMARY_BYTES;
        let first = runs.record(scope, Kind::Observe, &detail);
        for _ in 1..capacity {
            runs.record(scope, Kind::Observe, &detail);
        }
        assert!(runs.get(scope, &first).is_some());
        let last = runs.record(scope, Kind::Experiment, &detail);
        assert!(runs.get(scope, &first).is_none());
        assert_eq!(runs.stats(scope)["dropped_runs"], 1);
        assert_eq!(runs.list(scope).len(), capacity);
        assert_eq!(runs.get(scope, &last).unwrap().summary, detail);
    }

    #[test]
    fn zeus_model_runs_store_extracts_body_ids_before_truncating_summary() {
        let runs = RunsStore::default();
        let scope = (ProfileId::from(1), None);
        runs.record(scope, Kind::AbExperiment, &json!({
            "captured_bodies":[{"body_id":"b1","body":"inline text"},{"body_id":"bogus"}],
            "raw_trials":[{"captured_bodies":[{"body_id":"b9"}],"captured_body_ids":["b1","b2","b0","b18446744073709551616"]}],
            "custom_metrics":{"body_id":"b5"},
            "huge":"x".repeat(MAX_SUMMARY_BYTES)
        }));
        let run = runs.get(scope, "r1").unwrap();
        assert_eq!(
            run.metadata.captured_body_ids,
            ["b1", "b9", "b2", "b18446744073709551616"]
        );
        assert_eq!(run.summary["history_truncated"], true);
        assert!(run.summary["captured_bodies"][0].get("body").is_none());
        assert!(run.summary.to_string().len() <= MAX_SUMMARY_BYTES);
    }

    #[test]
    fn zeus_model_async_handler_trace_survives_sqlite_reopen_and_graph_traversal() {
        use zephium_engine::{correlate_scriptlet_trace_with_network, scriptlet_trace_event};

        const EVENT: u64 = 1_764_812_345_678;
        const COLLECTED: u64 = 1_764_812_350_000;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("qa-research.db");
        let scope = (ProfileId::from(1), None);
        let key = research_scope_key(scope);
        let responses = [json!({
            "event_id":"response","request_id":"123.1","url":"https://example.test/api/item",
            "method":"GET","epoch_ms":1764812345670.0,"started_epoch_ms":1764812345660.0,
            "finished_epoch_ms":1764812345670.0
        })];
        let raw = json!({
            "phase":"handler_executed","scriptlet":"fixture","status":"applied","op":"call",
            "target":"Response.prototype.json","request_url_hint":"https://example.test/api/item",
            "epoch_ms":1764812345678.0,"t_ms":678.0,"started_epoch_ms":1764812345678.0,
            "finished_epoch_ms":1764812345683.0,"duration_ms":5.0,
            "changed_count":1,"diff":[{"op":"replace","path":"$.label",
                "before":{"type":"string","preview":"before"},"after":{"type":"string","preview":"after"}}]
        });
        let mut without_timestamp = raw.clone();
        without_timestamp
            .as_object_mut()
            .unwrap()
            .remove("epoch_ms");
        let mut without_hint = raw.clone();
        without_hint["request_url_hint"] = Value::Null;
        let mut trace: Vec<_> = [raw, without_timestamp, without_hint]
            .iter()
            .map(|item| scriptlet_trace_event(item).unwrap())
            .collect();
        correlate_scriptlet_trace_with_network(&mut trace, &responses);
        assert_eq!(trace[0]["request_id"], "123.1");
        assert_eq!(trace[0]["correlation_status"], "matched_unique");
        assert_eq!(trace[0]["epoch_ms"], EVENT);
        assert_eq!(trace[0]["t_ms"], 678);
        assert_eq!(trace[0]["started_epoch_ms"], EVENT);
        assert_eq!(trace[0]["finished_epoch_ms"], EVENT + 5);
        assert_eq!(trace[0]["duration_ms"], 5);
        assert_eq!(trace[0]["diff"][0]["path"], "$.label");
        assert_eq!(trace[1]["correlation_status"], "unmatched");
        assert_eq!(trace[2]["correlation_status"], "not_applicable");
        assert!(trace[1..].iter().all(|row| row["request_id"].is_null()));
        for (row, id) in trace.iter_mut().zip(["matched", "missing", "context-free"]) {
            row["event_id"] = json!(id);
        }

        let (left, right) = {
            let store = RunsStore {
                test_database: Some(Arc::new(ZeusResearchDb::open(&path).unwrap())),
                ..RunsStore::default()
            };
            let mut capture = json!({
                "epoch_ms": COLLECTED, "nav_id":"nav1", "network_responses":responses,
                "scriptlet_trace":trace
            });
            let left = store.record(scope, Kind::Observe, &capture);
            let rows = store.timeline_items(scope);
            let missing = rows
                .iter()
                .find(|row| row["event_id"] == "missing")
                .unwrap();
            assert_eq!(missing["event_epoch_ms"], Value::Null);
            assert_eq!(missing["epoch_ms"], Value::Null);
            assert_eq!(missing["collected_epoch_ms"], COLLECTED);
            assert_eq!(missing["timestamp_source"], "missing");
            capture["scriptlet_trace"][0]["status"] = json!("no_change");
            capture["scriptlet_trace"][0]["diff"] = json!([]);
            capture["scriptlet_trace"][0]["changed_count"] = json!(0);
            (left, store.record(scope, Kind::Observe, &capture))
        };
        let db = ZeusResearchDb::open(&path).unwrap();
        let saved = db.query_sql(&key,
            "SELECT event_id,epoch_ms,event_epoch_ms,collected_epoch_ms FROM v_events
             WHERE run_id = (SELECT run_id FROM v_events WHERE event_id='matched' ORDER BY id LIMIT 1)
             AND event_id IN ('matched','missing') ORDER BY id", 0, 0).unwrap();
        assert_eq!(
            saved["rows"],
            json!([
                ["matched", EVENT, EVENT, COLLECTED],
                ["missing", COLLECTED, null, COLLECTED]
            ])
        );
        let graph = db
            .traverse_event_graph(&key, Some(&left), None, None, None, "both", 2, 20, true)
            .unwrap();
        assert!(graph["edges"]
            .as_array()
            .unwrap()
            .iter()
            .any(|edge| edge["from"] == "response"
                && edge["to"] == "matched"
                && edge["basis"] == "request_id"));
        for (id, occurrence) in [("matched", Some(EVENT)), ("missing", None)] {
            let node = graph["nodes"]
                .as_array()
                .unwrap()
                .iter()
                .find(|node| node["node_id"] == id)
                .unwrap();
            assert_eq!(node["event_epoch_ms"], json!(occurrence));
            assert_eq!(node["collected_epoch_ms"], COLLECTED);
        }
        let compared = db
            .find_first_divergence(&key, &left, &right, "signature")
            .unwrap()
            .unwrap();
        let first = &compared["first_divergence"];
        assert_eq!(first["left_event"]["node_id"], "matched");
        for side in ["left_event", "right_event"] {
            assert_eq!(first[side]["phase"], "handler_executed");
            assert_eq!(first[side]["event_epoch_ms"], EVENT);
            assert_eq!(first[side]["collected_epoch_ms"], COLLECTED);
        }
    }

    #[test]
    fn zeus_model_runs_store_archives_full_ab_statistics_beyond_the_cache_budget() {
        let database = Arc::new(ZeusResearchDb::open_in_memory().unwrap());
        let scope = (ProfileId::from(1), None);
        let detail = json!({"arms":[{"custom_metrics_stats":{"large":"x".repeat(MAX_SUMMARY_BYTES)}}],
            "order":"randomized","seed":42,"plan_summary":{"arms":[{"name":"baseline"}]}});
        let id = {
            let store = RunsStore {
                test_database: Some(database.clone()),
                ..RunsStore::default()
            };
            let id = store.record(scope, Kind::AbExperiment, &detail);
            assert!(
                store.read(scope, |history| history.summary_bytes).unwrap() <= MAX_SUMMARY_BYTES
            );
            id
        };
        let store = RunsStore {
            test_database: Some(database),
            ..RunsStore::default()
        };
        assert_eq!(store.get(scope, &id).unwrap().summary, detail);
        assert!(store.get((ProfileId::from(2), None), &id).is_none());
    }

    #[test]
    fn zeus_model_runs_store_keeps_trial_detail_and_filters_by_parent() {
        let runs = RunsStore::default();
        let scope = (ProfileId::from(1), None);
        let parent = runs.reserve_id();
        let detail = json!({"network":[{"response":"x".repeat(255 * 1024)}],"scriptlets":[{}],"diagnostics":{"count":1}});
        let trial = runs.record_child(
            scope,
            TrialMetadata {
                parent_run_id: Some(parent.clone()),
                trial_index: Some(1),
                arm_name: Some("baseline".into()),
                nav_id: Some("nav7".into()),
            },
            &detail,
        );
        runs.record_reserved(
            scope,
            parent.clone(),
            Kind::AbExperiment,
            &json!({"trial_run_ids":[trial]}),
        );
        let (rows, total) = runs.list_filtered(
            scope,
            RunFilters {
                kind: Some(Kind::Trial),
                parent_run_id: Some(&parent),
                nav_id: Some("nav7"),
                query: Some("baseline"),
            },
            0,
            1,
        );
        assert_eq!(total, 1);
        assert_eq!(rows[0]["run_id"], trial);
        assert_eq!(rows[0]["kind"], "trial");
        assert_eq!(rows[0]["parent_run_id"], parent);
        assert_eq!(rows[0]["trial_index"], 1);
        assert_eq!(rows[0]["arm_name"], "baseline");
        assert_eq!(rows[0]["nav_id"], "nav7");
        assert!(rows[0].get("summary").is_none());
        assert_eq!(runs.get(scope, &trial).unwrap().summary, detail);
        assert!(runs.get((ProfileId::from(2), None), &trial).is_none());
        assert_eq!(
            runs.list_filtered(
                scope,
                RunFilters {
                    parent_run_id: Some("r99"),
                    ..RunFilters::default()
                },
                0,
                1
            )
            .1,
            0
        );
    }
}
