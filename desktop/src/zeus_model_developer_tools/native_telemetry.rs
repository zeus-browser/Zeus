use std::collections::{BTreeMap, VecDeque};
use std::sync::Mutex;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use zephium_core::ids::ItemId;
use zephium_store::zeus_research_db::ZeusResearchDb;

use super::runs_store::{epoch_ms, research_scope_key, Scope};

const CAPACITY: usize = 512;
const LAYER: &str = "native_telemetry";
pub(super) const DEFAULT_LIMIT: usize = 50;
pub(super) const MAX_LIMIT: usize = 200;
pub(super) const ETW: &str = "out_of_process_future_owner_os_layer";
const PROCESS_METRICS_SCOPE: &str = "current_zeus_process_and_descendants";
pub(super) static TELEMETRY: NativeTelemetryStore = NativeTelemetryStore {
    ring: Mutex::new(Ring {
        spans: VecDeque::new(),
        total_recorded: 0,
        sqlite_write_failures: 0,
    }),
};

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct BuildProvenance {
    pkg_version: String,
    git_commit: String,
    git_dirty: String,
    build_id: String,
    build_timestamp: Option<u64>,
    feature_fingerprint: String,
    api_version: String,
    catalog_hash: String,
    webview2_runtime_version: Option<String>,
    process_started_epoch_ms: Option<u64>,
    target_os: String,
    target_arch: String,
    build_profile: String,
    pid: u32,
    uptime_ms: Option<u64>,
}

impl BuildProvenance {
    pub(super) fn current() -> Self {
        Self {
            pkg_version: env!("CARGO_PKG_VERSION").into(),
            git_commit: env!("ZEUS_GIT_COMMIT").into(),
            git_dirty: env!("ZEUS_GIT_DIRTY").into(),
            build_id: env!("ZEUS_BUILD_ID").into(),
            build_timestamp: env!("ZEUS_BUILD_TIMESTAMP").parse().ok(),
            feature_fingerprint: env!("ZEUS_FEATURE_FINGERPRINT").into(),
            api_version: "2.0".into(),
            catalog_hash: super::build_catalog_hash().into(),
            webview2_runtime_version: zephium_engine::zeus_webview2_runtime_version()
                .map(str::to_owned),
            process_started_epoch_ms: zephium_engine::zeus_native_process_started_epoch_ms(),
            target_os: std::env::consts::OS.into(),
            target_arch: std::env::consts::ARCH.into(),
            build_profile: env!("ZEUS_BUILD_PROFILE").into(),
            pid: std::process::id(),
            uptime_ms: zephium_engine::zeus_native_process_uptime_ms(),
        }
    }
}

#[derive(Default)]
struct Ring {
    spans: VecDeque<(Option<String>, Value)>,
    total_recorded: u64,
    sqlite_write_failures: u64,
}

impl Ring {
    fn push(&mut self, scope_key: Option<&str>, event: Value) {
        if self.spans.len() == CAPACITY {
            self.spans.pop_front();
        }
        self.spans.push_back((scope_key.map(str::to_owned), event));
        self.total_recorded += 1;
    }

    fn dropped_spans(&self) -> u64 {
        self.total_recorded - self.spans.len() as u64
    }
}

pub(super) struct NativeTelemetryStore {
    ring: Mutex<Ring>,
}

impl NativeTelemetryStore {
    #[expect(
        clippy::too_many_arguments,
        reason = "Span fields mirror the research event columns"
    )]
    fn record_span(
        &self,
        scope_key: Option<&str>,
        kind: &str,
        op: &str,
        duration_ms: u64,
        status: &str,
        tab_id: Option<&str>,
        nav_id: Option<&str>,
        request_id: Option<&str>,
    ) {
        let event = json!({
            "layer": LAYER, "sub_kind": kind, "kind": kind, "op": op,
            "epoch_ms": epoch_ms(), "duration_ms": duration_ms, "status": status,
            "tab_id": tab_id, "nav_id": nav_id, "request_id": request_id,
        });
        self.ring
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .push(scope_key, event.clone());
        let written = scope_key
            .map(|scope_key| super::research_db().and_then(|db| persist(db, scope_key, &event)));
        if matches!(written, Some(Err(_))) {
            self.ring
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .sqlite_write_failures += 1;
        }
    }

    pub(super) fn health(&self) -> Value {
        let ring = self.ring.lock().unwrap_or_else(|err| err.into_inner());
        json!({
            "capacity": CAPACITY,
            "total_recorded": ring.total_recorded,
            "dropped_spans": ring.dropped_spans(),
            "sqlite_write_failures": ring.sqlite_write_failures,
            "process_metrics_scope": PROCESS_METRICS_SCOPE,
            "etw_kernel_tracing": ETW,
        })
    }

    pub(super) fn snapshot(&self, scope_key: &str, limit: usize) -> Value {
        let ring = self.ring.lock().unwrap_or_else(|err| err.into_inner());
        let spans: Vec<_> = ring
            .spans
            .iter()
            .rev()
            .filter(|(scope, _)| scope.as_deref() == Some(scope_key))
            .map(|(_, event)| event.clone())
            .collect();
        let total_recorded = ring.total_recorded;
        let dropped_spans = ring.dropped_spans();
        let sqlite_write_failures = ring.sqlite_write_failures;
        drop(ring);
        let summary = summarize(&spans);
        json!({
            "provenance": BuildProvenance::current(),
            "process_metrics": zephium_engine::zeus_native_process_metrics(),
            "process_metrics_scope": PROCESS_METRICS_SCOPE,
            "span_summary_by_kind": summary,
            "recent_spans": &spans[..spans.len().min(limit.min(MAX_LIMIT))],
            "total_recorded": total_recorded,
            "dropped_spans": dropped_spans,
            "sqlite_write_failures": sqlite_write_failures,
            "etw_kernel_tracing": ETW,
        })
    }
}

fn persist(db: &ZeusResearchDb, scope_key: &str, event: &Value) -> Result<(), String> {
    db.append_event(scope_key, None, event)
}

fn summarize(spans: &[Value]) -> BTreeMap<&str, Value> {
    let mut kinds = BTreeMap::<&str, (Vec<u64>, usize)>::new();
    for span in spans {
        let (Some(kind), Some(duration)) = (span["kind"].as_str(), span["duration_ms"].as_u64())
        else {
            continue;
        };
        let (durations, ok) = kinds.entry(kind).or_default();
        durations.push(duration);
        *ok += usize::from(span["status"] == "ok");
    }
    kinds
        .into_iter()
        .map(|(kind, (mut durations, ok))| {
            durations.sort_unstable();
            let count = durations.len();
            let percentile = |p: usize| durations[(p * count).div_ceil(100) - 1];
            let sum: u128 = durations.iter().map(|&ms| u128::from(ms)).sum();
            (
                kind,
                json!({
                    "count": count, "ok_count": ok, "failed_count": count - ok,
                    "p50_ms": percentile(50), "p95_ms": percentile(95),
                    "max_ms": durations[count - 1], "mean_ms": sum as f64 / count as f64,
                }),
            )
        })
        .collect()
}

pub(super) struct DispatchSpan {
    started: Instant,
    admitted: Option<(Scope, String, String)>,
    pub(super) tab: Option<ItemId>,
}

#[derive(Default, Deserialize)]
struct ReplyMetadata<'a> {
    ok: Option<bool>,
    nav_id: Option<&'a str>,
    tab_id: Option<&'a str>,
}

impl DispatchSpan {
    pub(super) fn start() -> Self {
        Self {
            started: Instant::now(),
            admitted: None,
            tab: None,
        }
    }

    pub(super) fn admit(&mut self, scope: Scope, kind: &str, args: &Value) {
        let op = match kind {
            super::OBSERVE => "observe",
            super::ACTION => args["action"].as_str().unwrap_or("action"),
            super::EXPERIMENT => args["mode"].as_str().unwrap_or("measure_now"),
            super::CDP
            | super::NATIVE_CONTROL
            | super::data::NAME
            | super::probes::NAME
            | super::ab_experiment::NAME => args["op"].as_str().unwrap_or("dispatch"),
            _ => return,
        };
        self.admitted = Some((scope, kind.to_owned(), op.to_owned()));
    }

    pub(super) fn finish(self, reply: &str, transport_ok: bool) {
        let duration_ms = self.started.elapsed().as_millis() as u64;
        let Some((scope, kind, op)) = self.admitted else {
            return;
        };
        let metadata: ReplyMetadata<'_> = serde_json::from_str(reply).unwrap_or_default();
        let is_capture = matches!(kind.as_str(), super::OBSERVE | super::EXPERIMENT);
        let nav_id = is_capture.then_some(metadata.nav_id).flatten();
        let tab = self
            .tab
            .or_else(|| {
                (is_capture
                    || (kind == super::ACTION && matches!(op.as_str(), "open_tab" | "focus_tab")))
                .then(|| ItemId::parse(metadata.tab_id?))
                .flatten()
            })
            .map(|tab| tab.to_string());
        let status = if transport_ok && metadata.ok != Some(false) {
            "ok"
        } else {
            "failed"
        };
        TELEMETRY.record_span(
            Some(&research_scope_key(scope)),
            &kind,
            &op,
            duration_ms,
            status,
            tab.as_deref(),
            nav_id,
            None,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zeus_model_build_provenance_describes_the_running_binary() {
        let proof = json!(BuildProvenance::current());
        for (field, expected) in [
            ("pkg_version", env!("CARGO_PKG_VERSION")),
            ("git_commit", env!("ZEUS_GIT_COMMIT")),
            ("git_dirty", env!("ZEUS_GIT_DIRTY")),
            ("build_id", env!("ZEUS_BUILD_ID")),
            ("feature_fingerprint", env!("ZEUS_FEATURE_FINGERPRINT")),
            ("api_version", "2.0"),
            ("catalog_hash", super::super::build_catalog_hash()),
            ("target_os", "windows"),
            ("target_arch", std::env::consts::ARCH),
            ("build_profile", env!("ZEUS_BUILD_PROFILE")),
        ] {
            assert_eq!(proof[field], expected, "{field}");
        }
        assert_eq!(proof["pid"], std::process::id());
        assert_eq!(
            proof["build_timestamp"],
            env!("ZEUS_BUILD_TIMESTAMP").parse::<u64>().unwrap()
        );
        assert_eq!(
            proof["webview2_runtime_version"],
            json!(zephium_engine::zeus_webview2_runtime_version())
        );
        let started = proof["process_started_epoch_ms"].as_u64().unwrap();
        assert!(started <= epoch_ms());
        assert!(proof["uptime_ms"].is_u64());
        let features: Vec<_> = proof["feature_fingerprint"]
            .as_str()
            .unwrap()
            .split(',')
            .collect();
        assert!(features.contains(&"zeus-native-qa"));
        assert!(features.windows(2).all(|pair| pair[0] <= pair[1]));
    }

    #[test]
    fn zeus_model_telemetry_ring_evicts_and_keeps_scope() {
        let mut ring = Ring::default();
        for i in 0..CAPACITY + 2 {
            ring.push(
                Some("scope"),
                json!({"kind":"observe","duration_ms":i,"status":"ok"}),
            );
        }
        ring.push(Some("other"), json!({"kind":"secret"}));
        let store = NativeTelemetryStore {
            ring: Mutex::new(ring),
        };
        let snapshot = store.snapshot("scope", 2);
        assert_eq!(snapshot["total_recorded"], CAPACITY + 3);
        assert_eq!(snapshot["dropped_spans"], 3);
        assert_eq!(snapshot["recent_spans"][0]["duration_ms"], CAPACITY + 1);
        assert_eq!(snapshot["recent_spans"][1]["duration_ms"], CAPACITY);
        assert_eq!(
            snapshot["span_summary_by_kind"]["observe"]["count"],
            CAPACITY - 1
        );
        assert!(snapshot["span_summary_by_kind"]["secret"].is_null());
    }

    #[test]
    fn zeus_model_telemetry_summary_uses_nearest_rank_and_all_outcomes() {
        let spans: Vec<_> = (1..=20).map(|ms| {
            json!({"kind":"cdp","duration_ms":ms,"status":if ms == 20 {"failed"} else {"ok"}})
        }).collect();
        assert_eq!(
            summarize(&spans)["cdp"],
            json!({
                "count":20,"ok_count":19,"failed_count":1,
                "p50_ms":10,"p95_ms":19,"max_ms":20,"mean_ms":10.5
            })
        );
    }

    #[test]
    fn zeus_model_telemetry_persists_queryable_correlation_in_scope() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("telemetry.db");
        let db = ZeusResearchDb::open(&path).unwrap();
        persist(
            &db,
            "scope",
            &json!({
                "layer":LAYER,"epoch_ms":12,"sub_kind":"observe","tab_id":"tab",
                "nav_id":"nav","request_id":"request","duration_ms":4,
            }),
        )
        .unwrap();
        drop(db);
        let db = ZeusResearchDb::open(path).unwrap();
        let query = "SELECT tab_id, nav_id, request_id, json_extract(payload_json, '$.duration_ms') AS ms FROM v_events WHERE layer = 'native_telemetry'";
        assert_eq!(
            db.query_sql("scope", query, 10, 0).unwrap()["rows"],
            json!([["tab", "nav", "request", 4]])
        );
        assert_eq!(
            db.query_sql("other", query, 10, 0).unwrap()["rows"],
            json!([])
        );
    }

    #[test]
    fn zeus_model_telemetry_dispatch_records_structured_failure() {
        let scope = (zephium_core::ids::ProfileId::generate(), None);
        let tab = ItemId::generate();
        let mut span = DispatchSpan::start();
        span.admit(scope, super::super::OBSERVE, &json!({}));
        span.tab = Some(tab);
        span.finish(
            r#"{"ok":false,"nav_id":"nav17","sensitive":"discarded"}"#,
            true,
        );

        let key = research_scope_key(scope);
        let reply = TELEMETRY.snapshot(&key, 1);
        let recent = &reply["recent_spans"][0];
        assert_eq!(recent["status"], "failed");
        assert_eq!(recent["tab_id"], tab.to_string());
        assert_eq!(recent["nav_id"], "nav17");
        assert!(recent["request_id"].is_null());
        assert!(recent.get("sensitive").is_none());
        let archived = super::super::research_db()
            .unwrap()
            .query_sql(
                &key,
                "SELECT nav_id FROM v_events WHERE layer = 'native_telemetry'",
                10,
                0,
            )
            .unwrap();
        assert_eq!(archived["rows"], json!([["nav17"]]));
    }

    #[test]
    fn zeus_model_telemetry_process_metrics_preserve_missing_values() {
        let metrics = zephium_engine::zeus_native_process_metrics();
        assert_eq!(metrics["pid"], std::process::id());
        let mut available = false;
        for key in [
            "working_set_bytes",
            "private_bytes",
            "pagefile_bytes",
            "cpu_user_ms",
            "cpu_kernel_ms",
            "handle_count",
            "thread_count",
            "io_read_bytes",
            "io_write_bytes",
        ] {
            let value = metrics.get(key).unwrap();
            assert!(value.is_null() || value.is_u64(), "{key}");
            available |= value.is_u64();
        }
        assert_eq!(metrics["available"], available);
        assert!(metrics.get("child_processes").is_some());
        assert!(metrics.get("child_process_summary").is_some());
        if let Some(rows) = metrics["child_processes"].as_array() {
            let summary = &metrics["child_process_summary"];
            let total_count = summary["total_count"].as_u64().unwrap();
            assert_eq!(rows.len() as u64, total_count.min(32));
            assert!(summary["accessible_count"].as_u64().unwrap() <= total_count);
            for row in rows {
                for field in [
                    "thread_count",
                    "working_set_bytes",
                    "private_bytes",
                    "cpu_user_ms",
                    "cpu_kernel_ms",
                    "handle_count",
                ] {
                    let value = &row[field];
                    assert!(value.is_null() || (row["accessible"] == true && value.is_u64()));
                }
            }
        } else {
            assert!(metrics["child_processes"].is_null());
            assert!(metrics["child_process_summary"].is_null());
        }
        assert_eq!(
            metrics["status"],
            if available {
                "available"
            } else {
                "unsupported"
            }
        );
    }
}
