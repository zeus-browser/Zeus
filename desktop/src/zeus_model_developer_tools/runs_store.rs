//! Process-local history for completed, scoped Native QA tool results.
use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use zephium_core::{ids::ProfileId, work::WorkId};

/// The owner bridge uses its own profile scope, separate from every Work.
pub(super) type Scope = (ProfileId, Option<WorkId>);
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

#[derive(Default)]
pub(super) struct RunFilters<'a> {
    pub(super) kind: Option<Kind>,
    pub(super) parent_run_id: Option<&'a str>,
    pub(super) nav_id: Option<&'a str>,
    pub(super) query: Option<&'a str>,
}

#[derive(Clone, Default, Serialize)]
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

#[derive(Clone, Serialize)]
pub(super) struct RunMetadata {
    run_id: String,
    pub(super) kind: Kind,
    epoch_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    tab_id: Option<String>,
    url: Option<String>,
    captured_body_ids: Vec<String>,
    #[serde(flatten)]
    trial: TrialMetadata,
}

#[derive(Clone, Serialize)]
pub(super) struct Run {
    #[serde(flatten)]
    metadata: RunMetadata,
    summary: Value,
    #[serde(skip)]
    summary_bytes: usize,
}

#[derive(Default)]
struct ScopeHistory {
    runs: VecDeque<Run>,
    dropped_runs: u64,
    summary_bytes: usize,
}

#[derive(Default)]
struct Store {
    next_id: u64,
    scopes: VecDeque<(Scope, ScopeHistory)>,
}

#[derive(Clone, Default)]
pub(crate) struct RunsStore(Arc<Mutex<Store>>);

impl RunsStore {
    fn lock(&self) -> MutexGuard<'_, Store> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(super) fn record(&self, scope: Scope, kind: Kind, result: &Value) -> String {
        let run_id = self.reserve_id();
        self.record_reserved(scope, run_id.clone(), kind, result);
        run_id
    }

    pub(super) fn reserve_id(&self) -> String {
        let mut store = self.lock();
        store.next_id += 1;
        format!("r{}", store.next_id)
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
    ) {
        let time = result["epoch_ms"].as_u64().unwrap_or_else(epoch_ms);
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
        let summary = bounded_summary(result, url.as_deref());
        let summary_bytes = summary.to_string().len();
        let mut store = self.lock();
        let run = Run {
            metadata: RunMetadata {
                run_id,
                kind,
                epoch_ms: time,
                tab_id: result["tab_id"].as_str().map(str::to_owned),
                url,
                captured_body_ids,
                trial,
            },
            summary,
            summary_bytes,
        };
        let mut history = store
            .scopes
            .iter()
            .position(|(key, _)| *key == scope)
            .and_then(|index| store.scopes.remove(index))
            .map(|(_, history)| history)
            .unwrap_or_default();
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
        let mut total = 0;
        let page = self
            .list(scope)
            .into_iter()
            .filter(|run| filters.kind.is_none_or(|kind| run.kind == kind))
            .filter(|run| {
                filters
                    .parent_run_id
                    .is_none_or(|id| run.trial.parent_run_id.as_deref() == Some(id))
                    && filters
                        .nav_id
                        .is_none_or(|id| run.trial.nav_id.as_deref() == Some(id))
            })
            .map(|run| json!(run))
            .filter(|run| {
                filters
                    .query
                    .is_none_or(|query| run.to_string().contains(query))
            })
            .filter_map(|run| {
                let index = total;
                total += 1;
                (index >= offset && index - offset < limit).then_some(run)
            })
            .collect();
        (page, total)
    }

    pub(super) fn get(&self, scope: Scope, run_id: &str) -> Option<Run> {
        self.read(scope, |history| {
            history
                .runs
                .iter()
                .find(|run| run.metadata.run_id == run_id)
                .cloned()
        })
        .flatten()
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
                run.append_timeline_events(&mut rows);
            }
            rows
        })
        .unwrap_or_default()
    }

    pub(super) fn stats(&self, scope: Scope) -> Value {
        let ([observe, experiment, ab_experiment, trial], dropped_runs) = self
            .read(scope, |history| {
                let mut counts = [0; 4];
                for run in &history.runs {
                    counts[match run.metadata.kind {
                        Kind::Observe => 0,
                        Kind::Experiment => 1,
                        Kind::AbExperiment => 2,
                        Kind::Trial => 3,
                    }] += 1;
                }
                (counts, history.dropped_runs)
            })
            .unwrap_or_default();
        json!({
            "stored_runs":observe + experiment + ab_experiment + trial,
            "dropped_runs":dropped_runs,
            "observe":observe,"experiment":experiment,"ab_experiment":ab_experiment,
            "trial":trial,
            "capacity":MAX_RUNS,"detail_capacity_bytes":MAX_SUMMARY_BYTES,
            "scope_capacity_bytes":MAX_SCOPE_BYTES
        })
    }
}

impl Run {
    fn append_timeline_events(&self, rows: &mut Vec<Value>) {
        let summary = &self.summary;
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
        ] {
            for event in events.as_array().into_iter().flatten() {
                let Some(mut fields) = event.as_object().cloned() else {
                    continue;
                };
                fields.insert("run_id".into(), json!(self.metadata.run_id));
                fields.insert("sub_kind".into(), json!(sub_kind));
                if let Some(tab_id) = &self.metadata.tab_id {
                    fields.insert("tab_id".into(), json!(tab_id));
                }
                if !event["epoch_ms"].is_u64() {
                    let epoch = event["epoch_ms"]
                        .as_f64()
                        .filter(|epoch| (0.0..u64::MAX as f64).contains(epoch))
                        .map_or(self.metadata.epoch_ms, |epoch| epoch as u64);
                    fields.insert("epoch_ms".into(), json!(epoch));
                }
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
                .and_then(|digits| digits.parse::<u64>().ok())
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

fn bounded_summary(result: &Value, url: Option<&str>) -> Value {
    let mut summary = result.clone();
    let Some(fields) = summary.as_object_mut() else {
        return json!({"history_truncated":true});
    };
    // The witnessed tab is stored in run metadata and projected onto timeline rows.
    fields.remove("tab_id");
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
        assert_eq!(rows[4]["epoch_ms"], 10);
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
            "raw_trials":[{"captured_bodies":[{"body_id":"b9"}],"captured_body_ids":["b1","b2","b0"]}],
            "custom_metrics":{"body_id":"b5"},
            "huge":"x".repeat(MAX_SUMMARY_BYTES)
        }));
        let run = runs.get(scope, "r1").unwrap();
        assert_eq!(run.metadata.captured_body_ids, ["b1", "b9", "b2"]);
        assert_eq!(run.summary["history_truncated"], true);
        assert!(run.summary["captured_bodies"][0].get("body").is_none());
        assert!(run.summary.to_string().len() <= MAX_SUMMARY_BYTES);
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
