//! Native async stack evidence. CDP stack segments are not callback lifecycle events.

use super::{CleanupDiagnostics, Target};
use crate::ZeusAsyncCapture;
use serde_json::{json, Value};
use std::cell::RefCell;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;

const DEPTH: usize = 16;
const MAX_SEGMENTS: usize = 96;
const DEBUGGER: &str = "Debugger.setAsyncCallStackDepth";
const RUNTIME: &str = "Runtime.setAsyncCallStackDepth";

thread_local! {
    static OWNERS: RefCell<Vec<ICoreWebView2>> = const { RefCell::new(Vec::new()) };
}

pub(super) struct Lease(ICoreWebView2, &'static str, CleanupDiagnostics);

impl Drop for Lease {
    fn drop(&mut self) {
        let core = self.0.clone();
        let method = self.1;
        let cleanup = self.2.clone();
        Target::command_raw(&self.0, method, json!({"maxDepth":0}), move |reply| {
            OWNERS.with_borrow_mut(|owners| owners.retain(|owner| *owner != core));
            match reply {
                Ok((None, raw))
                    if serde_json::from_str::<Value>(&raw)
                        .is_ok_and(|value| value.is_object() && value.get("error").is_none()) => {}
                Ok((status, _)) => cleanup.record(
                    method,
                    status.map(|error| error.code().0),
                    "Async depth reset failed",
                ),
                Err(status) => {
                    cleanup.record(method, Some(status.code().0), "Async depth reset failed")
                }
            }
        });
    }
}

pub(super) fn enable(
    target: &Target,
    cleanup: CleanupDiagnostics,
    done: impl FnOnce(Option<Lease>, &'static str) + 'static,
) {
    if !target.active() {
        done(None, "document_unavailable");
        return;
    }
    let acquired = OWNERS.with_borrow_mut(|owners| {
        if owners.contains(&target.core) {
            return false;
        }
        owners.push(target.core.clone());
        true
    });
    if !acquired {
        done(None, "async_capture_in_use");
        return;
    }
    let next = target.clone();
    target.command(DEBUGGER, json!({"maxDepth":DEPTH}), move |reply| {
        if reply.is_some() {
            done(Some(Lease(next.core, DEBUGGER, cleanup)), "available");
            return;
        }
        let core = next.core.clone();
        next.command(RUNTIME, json!({"maxDepth":DEPTH}), move |reply| {
            if reply.is_some() {
                done(Some(Lease(core, RUNTIME, cleanup)), "available");
            } else {
                OWNERS.with_borrow_mut(|owners| owners.retain(|owner| *owner != core));
                done(None, "cdp_async_depth_unavailable");
            }
        });
    });
}

#[derive(Default)]
pub(super) struct Evidence {
    pub(super) depth_enabled: bool,
    pub(super) setup_status: Option<&'static str>,
    events: Vec<Value>,
    dropped: usize,
    dropped_range: Value,
    unresolved_stacks: usize,
    requests_without_async_stack: usize,
    truncated_frames: usize,
}

impl Evidence {
    pub(super) fn record(
        &mut self,
        stack: &Value,
        nav_id: &str,
        collected_epoch_ms: u64,
    ) -> Option<String> {
        let mut cursor = stack;
        let mut parents = Vec::new();
        loop {
            if cursor.get("parentId").is_some() {
                self.unresolved_stacks += 1;
            }
            let Some(parent) = cursor.get("parent").filter(|parent| parent.is_object()) else {
                break;
            };
            if parents.len() == DEPTH {
                self.unresolved_stacks += 1;
                break;
            }
            parents.push(parent);
            cursor = parent;
        }
        if parents.is_empty() {
            self.requests_without_async_stack += 1;
        }
        // Keep the entire observed chain or omit it. A partial chain could be
        // mistaken for a complete ancestry when it is traversed by itself.
        if self.events.len() + parents.len() > MAX_SEGMENTS {
            self.dropped += parents.len();
            super::include_dropped_epoch(&mut self.dropped_range, collected_epoch_ms);
            return None;
        }
        let mut parent_id: Option<String> = None;
        for parent in parents.into_iter().rev() {
            let event_id = super::super::zeus_developer_telemetry::next_event_id();
            let raw_frames = parent["callFrames"].as_array();
            let frames: Vec<_> = raw_frames
                .into_iter()
                .flatten()
                .take(3)
                .filter_map(|frame| {
                    Some(json!({
                        "line":frame["lineNumber"].as_u64()?,
                        "col":frame["columnNumber"].as_u64()?
                    }))
                })
                .collect();
            self.truncated_frames += raw_frames.map_or(0, Vec::len).saturating_sub(frames.len());
            self.events.push(json!({
                "event_id":event_id,"parent_event_id":parent_id,"nav_id":nav_id,
                "collected_epoch_ms":collected_epoch_ms,
                "sub_kind":"native_async_stack_segment","caller_stack":frames,
                "causal_certainty":if parent_id.is_some() {"confirmed"} else {"unknown"},
                "async_stack_source":"cdp_native",
                "async_id":null,"async_kind":null,"phase":null,"delay_ms":null
            }));
            parent_id = Some(event_id);
        }
        parent_id
    }

    pub(super) fn report(self, options: ZeusAsyncCapture) -> Value {
        let mut reasons = vec![
            "promise_then_uses_native_stacks_only",
            "native_stacks_do_not_expose_callback_lifecycle_or_timer_delay",
            "callbacks_without_a_sampled_native_stack_are_unobserved",
        ];
        reasons.extend(self.setup_status.filter(|status| *status != "available"));
        if !options.enabled {
            reasons.push("capture_not_requested");
        } else if self.setup_status.is_none() {
            reasons.push("network_not_sampled");
        }
        if options.min_timer_ms < 250 {
            reasons.push("legacy_timers_below_250ms_unobserved");
        }
        if self.unresolved_stacks > 0 {
            reasons.push("native_stack_continuation_unresolved");
        }
        json!({
            "async_stack_source":if self.depth_enabled {"cdp_native"} else {"unavailable"},
            "cdp_async_depth":self.depth_enabled.then_some(DEPTH),
            "min_timer_ms":options.min_timer_ms,
            "total_registered":null,"total_executed":null,"unobserved_count":null,
            "dropped_count":self.dropped,"dropped_range":self.dropped_range,
            "dropped_range_timestamp_source":"collection",
            "truncated":self.dropped > 0 || self.unresolved_stacks > 0 || self.truncated_frames > 0,
            "unresolved_stack_continuations":self.unresolved_stacks,
            "omitted_frame_count":self.truncated_frames,
            "requests_without_async_stack":self.requests_without_async_stack,
            "unobserved_reasons":reasons,"events":self.events
        })
    }
}

pub(super) fn filter_legacy_timers(runtime: &mut Value, options: ZeusAsyncCapture) {
    if options.min_timer_ms != 250 {
        runtime["legacy_timer_capture_floor_ms"] = json!(250);
        runtime["legacy_timer_filter_ms"] = json!(options.min_timer_ms);
        if let Some(timers) = runtime["long_timers"].as_array_mut() {
            let before = timers.len();
            timers.retain(|row| {
                row["delay_ms"]
                    .as_f64()
                    .is_some_and(|delay| delay >= options.min_timer_ms as f64)
            });
            runtime["legacy_timers_filtered"] = json!(before - timers.len());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zeus_developer_native_async_stack_records_only_inline_protocol_ancestry() {
        let mut evidence = Evidence::default();
        let parent = evidence.record(&json!({
            "parent":{
                "description":"setTimeout",
                "callFrames":[{"lineNumber":3,"columnNumber":7,"url":"https://example.test/private"}],
                "parent":{"description":"Promise.then","parentId":{"id":"unresolved"}}
            }
        }), "nav1", 500).unwrap();
        let report = evidence.report(ZeusAsyncCapture {
            enabled: true,
            min_timer_ms: 0,
        });
        let events = report["events"].as_array().unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(events[1]["event_id"], parent);
        assert_eq!(events[1]["parent_event_id"], events[0]["event_id"]);
        assert_eq!(events[0]["causal_certainty"], "unknown");
        assert_eq!(events[1]["causal_certainty"], "confirmed");
        assert!(events[1]["async_kind"].is_null());
        assert!(events[1]["phase"].is_null());
        assert!(report["total_registered"].is_null());
        assert_eq!(report["unresolved_stack_continuations"], 1);
        assert!(!report.to_string().contains("private"));
    }

    #[test]
    fn zeus_developer_native_async_stack_budget_drops_whole_chains() {
        let mut evidence = Evidence::default();
        for epoch in 0..MAX_SEGMENTS {
            assert!(evidence
                .record(&json!({"parent":{}}), "nav1", epoch as u64)
                .is_some());
        }
        assert!(evidence
            .record(&json!({"parent":{"parent":{}}}), "nav1", 999)
            .is_none());
        assert!(evidence
            .record(&json!({"parentId":{"id":"opaque"}}), "nav1", 1000)
            .is_none());
        let report = evidence.report(ZeusAsyncCapture::default());
        assert_eq!(report["events"].as_array().unwrap().len(), MAX_SEGMENTS);
        assert_eq!(report["dropped_count"], 2);
        assert_eq!(report["dropped_range"]["from_epoch_ms"], 999);
        assert_eq!(report["requests_without_async_stack"], 1);
        assert_eq!(report["truncated"], true);
    }
}
