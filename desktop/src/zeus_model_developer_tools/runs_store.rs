//! Process-local history for completed, scoped Native QA tool results.
use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use zephium_core::{ids::ProfileId, work::WorkId};

/// The owner bridge uses its own profile scope, separate from every Work.
pub(super) type Scope = (ProfileId, Option<WorkId>);
const MAX_RUNS: usize = 48;
const MAX_SCOPES: usize = 48;
const MAX_SUMMARY_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Kind {
    Observe,
    Experiment,
    AbExperiment,
}

#[derive(Clone, Serialize)]
pub(super) struct RunMetadata {
    run_id: String,
    pub(super) kind: Kind,
    epoch_ms: u64,
    url: Option<String>,
    captured_body_ids: Vec<String>,
}

#[derive(Clone, Serialize)]
pub(super) struct Run {
    #[serde(flatten)]
    metadata: RunMetadata,
    summary: Value,
}

#[derive(Default)]
struct ScopeHistory {
    runs: VecDeque<Run>,
    dropped_runs: u64,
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

    pub(super) fn record(&self, scope: Scope, kind: Kind, result: &Value) {
        let time = result["epoch_ms"].as_u64().unwrap_or_else(epoch_ms);
        let url = result["url"].as_str().and_then(origin_path);
        let captured_body_ids = body_ids(result);
        let summary = bounded_summary(result, url.as_deref());
        let mut store = self.lock();
        store.next_id += 1;
        let run = Run {
            metadata: RunMetadata {
                run_id: format!("r{}", store.next_id),
                kind,
                epoch_ms: time,
                url,
                captured_body_ids,
            },
            summary,
        };
        let mut history = store
            .scopes
            .iter()
            .position(|(key, _)| *key == scope)
            .and_then(|index| store.scopes.remove(index))
            .map(|(_, history)| history)
            .unwrap_or_default();
        if history.runs.len() == MAX_RUNS {
            history.runs.pop_front();
            history.dropped_runs += 1;
        }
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

    /// Provide lightweight rows with an epoch_ms for the existing timeline.
    pub(super) fn timeline_items(&self, scope: Scope) -> Vec<Value> {
        self.list(scope).into_iter().map(|run| json!(run)).collect()
    }

    pub(super) fn stats(&self, scope: Scope) -> Value {
        let ([observe, experiment, ab_experiment], dropped_runs) = self
            .read(scope, |history| {
                let mut counts = [0; 3];
                for run in &history.runs {
                    counts[match run.metadata.kind {
                        Kind::Observe => 0,
                        Kind::Experiment => 1,
                        Kind::AbExperiment => 2,
                    }] += 1;
                }
                (counts, history.dropped_runs)
            })
            .unwrap_or_default();
        json!({
            "stored_runs":observe + experiment + ab_experiment,
            "dropped_runs":dropped_runs,
            "observe":observe,"experiment":experiment,"ab_experiment":ab_experiment,
            "capacity":MAX_RUNS
        })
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
}
