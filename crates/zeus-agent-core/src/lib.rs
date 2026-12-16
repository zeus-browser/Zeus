pub mod ab_experiment;
pub mod async_trace;
pub mod cdp_commands;
pub mod evidence_db;
pub mod process_metrics;
pub mod security;

pub use ab_experiment::*;
pub use async_trace::*;
pub use cdp_commands::*;
pub use evidence_db::EvidenceDb;
pub use process_metrics::WindowsProcessTreeSource;
pub use security::*;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn consent_and_stop() {
        for tier in [PermissionTier::Ask, PermissionTier::Always] {
            assert!(check_eval_js_allowed(tier, "1+1").is_err());
        }
        assert!(check_eval_js_allowed(PermissionTier::Full, "document.title").is_ok());
        for script in ["document.cookie", "document['cookie']", "PASSWORD", "localStorage",
                       "sessionStorage", "indexedDB", "credentials", "authorization", "checkout", "payment"] {
            assert!(check_eval_js_allowed(PermissionTier::Full, script).is_err());
        }
        let stop = StopSignal::new();
        let worker = stop.clone();
        stop.trigger();
        assert!(worker.is_stopped());
        stop.reset();
        assert!(!worker.is_stopped());
    }

    #[test]
    fn sensitive_routes_and_headers() {
        for url in ["https://login.example.org", "https://example.org/checkout",
                    "https://example.org/a/%6cogin", "https://accounts.example.org"] {
            assert!(is_sensitive_url(url));
        }
        assert!(!is_sensitive_url("https://example.org/news"));
        assert_eq!(redact_headers(&json!({
            "Authorization": "a", "Cookie": "b", "Set-Cookie": "c", "X-API-Key": "d",
            "Proxy-Authorization": "e", "Accept": "*"
        })), json!({"Accept": "*"}));
    }

    #[test]
    fn evidence_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("qa-research.db");
        let db = EvidenceDb::open(&path).unwrap();
        let data = json!({"n": 0});
        let run = db.create_run("test", &data).unwrap();
        db.record_snapshot(&run, 2, "t", "A", &data).unwrap();
        db.record_snapshot(&run, 1, "t", "B", &data).unwrap();
        db.record_trace(&run, 3, "t", "cc", 0, &data).unwrap();
        db.record_process_sample(&run, 4, "source", &data).unwrap();
        db.record_intervention(&run, 5, "t", "A", &data, &data).unwrap();
        drop(db);
        let db = EvidenceDb::open(&path).unwrap();
        assert!(db.query_recent("runs; DROP TABLE runs", 1).is_err());
        for (table, field) in [("runs", "meta_json"), ("telemetry_snapshots", "metrics_json"),
            ("trace_events", "payload_json"), ("process_samples", "payload_json"),
            ("intervention_trials", "result_json")] {
            let rows = db.query_recent(table, 1).unwrap();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0]["run_id"], run);
            assert_eq!(rows[0][field], data);
        }
        assert_eq!(db.query_recent("telemetry_snapshots", 1).unwrap()[0]["arm_label"], "A");
    }

    #[cfg(windows)]
    #[test]
    fn current_process_metrics() {
        use zeus_core::TelemetrySource;
        let source = WindowsProcessTreeSource::new(std::process::id());
        let sample = source.sample().unwrap();
        assert!(sample["process_count"].as_u64().unwrap() >= 1);
        assert!(sample["total_working_set_bytes"].as_u64().unwrap() > 0);
    }

    #[test]
    fn attachment_and_trace() {
        let (method, args) = ooipf_auto_attach_command();
        assert_eq!(method, "Target.setAutoAttach");
        assert_eq!(args["flatten"], true);
        assert_eq!(tracing_start_command(None), ("Tracing.start",
            json!({"categories": "devtools.timeline,blink,v8,cc"})));
        assert_eq!(tracing_end_command().0, "Tracing.end");
        let summary = summarize_trace_events(&[
            json!({"cat":"cc","dur":0}), json!({"cat":"blink"}),
            json!({"cat":"v8","dur":2}), json!({"cat":"v8","dur":3}),
        ]);
        let groups = &summary["categories"];
        assert_eq!(groups["cc"]["total_duration_us"], 0.0);
        assert!(groups["blink"]["total_duration_us"].is_null());
        assert_eq!(groups["v8"]["count"], 2);
        assert_eq!(groups["v8"]["total_duration_us"], 5.0);
    }

    #[test]
    fn fetch_and_gc() {
        let mut rule = FetchIntervention {
            url_pattern: "*.js".into(), block: false, delay_ms: 10,
            override_status: Some(201), override_body: Some("test".into()),
        };
        assert_eq!(rule.fetch_enable_command().0, "Fetch.enable");
        assert_eq!(rule.fetch_fulfill_command("r"), ("Fetch.fulfillRequest",
            json!({"requestId":"r","responseCode":201,"body":"dGVzdA=="})));
        assert_eq!(FetchIntervention::fetch_disable_command().0, "Fetch.disable");
        rule.block = true;
        assert_eq!(rule.fetch_fulfill_command("r").0, "Fetch.failRequest");
        rule.block = false;
        rule.override_body = None;
        rule.override_status = None;
        assert_eq!(rule.fetch_fulfill_command("r").0, "Fetch.continueRequest");
        let delta = gc_delta(&json!({"usedSize": 10, "nodes": 1}), &json!({"usedSize": 6, "nodes": 1}));
        assert_eq!(delta["usedSize"], -4.0);
        assert_eq!(delta["nodes"], 0.0);
        assert!(delta["documents"].is_null());
    }
}
