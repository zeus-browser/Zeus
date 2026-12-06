//! Native async stack evidence. CDP stack segments are not callback lifecycle events.

use super::{CleanupDiagnostics, Target};
use crate::ZeusAsyncCapture;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;

const DEPTH: usize = 16;
const MAX_SEGMENTS: usize = 2048;
const DEBUGGER: &str = "Debugger.setAsyncCallStackDepth";
const RUNTIME: &str = "Runtime.setAsyncCallStackDepth";

thread_local! {
    static OWNERS: RefCell<Vec<ICoreWebView2>> = const { RefCell::new(Vec::new()) };
}

const ENABLE: &str = "Debugger.enable";
const DISABLE: &str = "Debugger.disable";

pub(super) struct Lease {
    core: ICoreWebView2,
    method: &'static str,
    enabled_debugger: bool,
    cleanup: CleanupDiagnostics,
}

fn release(core: &ICoreWebView2) {
    OWNERS.with_borrow_mut(|owners| owners.retain(|owner| owner != core));
}

fn command_result(method: &'static str, reply: super::RawReply) -> Result<(), Value> {
    let transport = match &reply {
        Ok((error, _)) => error.as_ref(),
        Err(error) => Some(error),
    }
    .map(|error| error.code().0);
    let result = super::cdp_command_reply(method, None, reply);
    if result["ok"] == true {
        return Ok(());
    }
    let code = result["cdp_error_code"]
        .as_i64()
        .filter(|code| Some(*code) != transport.map(i64::from));
    Err(json!({
        "init_phase":if method == ENABLE {"debugger_enable"} else {"set_async_depth"},
        "cdp_error_code":code,"cdp_error_message":result["cdp_error_message"],
        "hresult_or_transport_error":transport.map(|code| json!(code)).or_else(||
            code.is_none().then(|| result["status"].clone())),
        "retry_attempted":false,"recovered":false
    }))
}

impl Drop for Lease {
    fn drop(&mut self) {
        let core = self.core.clone();
        let method = self.method;
        let cleanup = self.cleanup.clone();
        let enabled_debugger = self.enabled_debugger;
        Target::command_raw(&self.core, method, json!({"maxDepth":0}), move |reply| {
            if let Err(error) = command_result(method, reply) {
                cleanup.record(
                    method,
                    error["hresult_or_transport_error"]
                        .as_i64()
                        .map(|code| code as i32),
                    "Async depth reset failed",
                );
            }
            if !enabled_debugger {
                release(&core);
                return;
            }
            let owner = core.clone();
            Target::command_raw(&core, DISABLE, json!({}), move |reply| {
                release(&owner);
                if let Err(error) = command_result(DISABLE, reply) {
                    cleanup.record(
                        DISABLE,
                        error["hresult_or_transport_error"]
                            .as_i64()
                            .map(|code| code as i32),
                        "Debugger disable failed",
                    );
                }
            });
        });
    }
}

pub(super) fn session_diagnostic(reason: &'static str) -> Vec<Value> {
    vec![json!({
        "init_phase":"session_attach","cdp_error_code":null,"cdp_error_message":null,
        "hresult_or_transport_error":reason,"retry_attempted":false,"recovered":false
    })]
}

fn can_retry_depth(error: &Value) -> bool {
    let message = error["cdp_error_message"]
        .as_str()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let code = error["cdp_error_code"].as_i64();
    let transport = error["hresult_or_transport_error"].as_i64();
    if code == Some(-32601)
        || [
            windows::Win32::Foundation::E_NOINTERFACE,
            windows::Win32::Foundation::E_NOTIMPL,
        ]
        .iter()
        .any(|unsupported| transport == Some(i64::from(unsupported.0)))
    {
        return false;
    }
    // WebView2 can report protocol rejection as a COM error without the CDP
    // payload. In that case one enable/depth attempt can disambiguate it.
    transport.is_some() && code.is_none()
        || code == Some(-32000)
        || ["not enabled", "paused", "reattach", "session"]
            .iter()
            .any(|hint| message.contains(hint))
}

pub(super) fn enable(
    target: &Target,
    cleanup: CleanupDiagnostics,
    done: impl FnOnce(Option<Lease>, &'static str, Vec<Value>) + 'static,
) {
    if !target.active() {
        done(
            None,
            "document_unavailable",
            session_diagnostic("document_unavailable"),
        );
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
        done(
            None,
            "async_capture_in_use",
            session_diagnostic("async_capture_in_use"),
        );
        return;
    }
    let next = target.clone();
    let lease = Lease {
        core: target.core.clone(),
        method: DEBUGGER,
        enabled_debugger: false,
        cleanup,
    };
    Target::command_raw(
        &target.core,
        DEBUGGER,
        json!({"maxDepth":DEPTH}),
        move |reply| {
            let mut failure = match command_result(DEBUGGER, reply) {
                Ok(()) if next.active() => {
                    done(Some(lease), "available", vec![]);
                    return;
                }
                Ok(()) => {
                    drop(lease);
                    done(
                        None,
                        "document_unavailable",
                        session_diagnostic("document_unavailable"),
                    );
                    return;
                }
                Err(failure) => failure,
            };
            if !next.active() {
                drop(lease);
                done(None, "document_unavailable", vec![failure]);
                return;
            }
            failure["retry_attempted"] = json!(true);
            if !can_retry_depth(&failure) {
                let mut lease = lease;
                lease.method = RUNTIME;
                let target = next.clone();
                Target::command_raw(
                    &next.core,
                    RUNTIME,
                    json!({"maxDepth":DEPTH}),
                    move |reply| {
                        let mut diagnostics = vec![failure];
                        match command_result(RUNTIME, reply) {
                            Ok(()) if target.active() => {
                                diagnostics[0]["recovered"] = json!(true);
                                done(Some(lease), "available", diagnostics);
                            }
                            result => {
                                diagnostics.extend(result.err());
                                drop(lease);
                                done(None, "cdp_async_depth_unavailable", diagnostics);
                            }
                        }
                    },
                );
                return;
            }
            let retry = next.clone();
            Target::command_raw(&next.core, ENABLE, json!({}), move |reply| {
                let mut lease = lease;
                let mut diagnostics = vec![failure];
                if let Err(error) = command_result(ENABLE, reply) {
                    diagnostics.push(error);
                    drop(lease);
                    done(None, "cdp_async_depth_unavailable", diagnostics);
                    return;
                }
                lease.enabled_debugger = true;
                if !retry.active() {
                    diagnostics.extend(session_diagnostic("document_unavailable"));
                    drop(lease);
                    done(None, "document_unavailable", diagnostics);
                    return;
                }
                let target = retry.clone();
                Target::command_raw(
                    &retry.core,
                    DEBUGGER,
                    json!({"maxDepth":DEPTH}),
                    move |reply| match command_result(DEBUGGER, reply) {
                        Ok(()) if target.active() => {
                            diagnostics[0]["recovered"] = json!(true);
                            done(Some(lease), "available", diagnostics);
                        }
                        result => {
                            diagnostics.extend(result.err());
                            drop(lease);
                            done(None, "cdp_async_depth_unavailable", diagnostics);
                        }
                    },
                );
            });
        },
    );
}

const DRAIN_ROWS: usize = 4096;
const MAX_STREAM_BYTES: usize = 64 * 1024 * 1024;
const DRAIN_INTERVAL: std::time::Duration = std::time::Duration::from_millis(200);

#[derive(Default)]
struct PageStream {
    rows: Vec<Value>,
    bytes: usize,
    cursor: u64,
    total: Option<u64>,
    drop_range: Value,
    unknown_drop_range: bool,
    reasons: Value,
    metrics: Value,
    native_cap_dropped: bool,
    rpc_count: u64,
    rpc_total_ms: f64,
    rpc_max_ms: f64,
}

impl PageStream {
    fn ingest(&mut self, batch: &Value) -> Option<bool> {
        use zephium_core::time::json_u64_ms;
        let read = |key: &str| json_u64_ms(&batch[key]);
        let (first, next, total, remaining) = (
            read("first_index")?,
            read("next_index")?,
            read("total_events")?,
            read("remaining")?,
        );
        let rows = batch["events"].as_array()?;
        let skipped = read("skipped").unwrap_or(0);
        if first != self.cursor
            || first.checked_add(rows.len() as u64)?.checked_add(skipped)? != next
            || next.checked_add(remaining)? != total
            || rows.len() > DRAIN_ROWS
            || self.total.is_some_and(|prior| total < prior)
        {
            return None;
        }
        let mut sanitized = super::super::zeus_developer_telemetry::sanitize_async_lifecycle(
            batch, None, DRAIN_ROWS,
        );
        let mut valid = std::mem::take(sanitized["events"].as_array_mut()?)
            .into_iter()
            .peekable();
        if skipped > 0 {
            let range = &sanitized["dropped_range"];
            match (
                json_u64_ms(&range["from_epoch_ms"]),
                json_u64_ms(&range["to_epoch_ms"]),
            ) {
                (Some(first), Some(last)) => {
                    super::include_dropped_epoch(&mut self.drop_range, first);
                    super::include_dropped_epoch(&mut self.drop_range, last);
                }
                _ => self.unknown_drop_range = true,
            }
        }
        for raw in rows {
            if valid
                .peek()
                .is_some_and(|row| row["event_id"] == raw["event_id"])
            {
                let row = valid.next().expect("validated row");
                let bytes = row.to_string().len();
                if self.bytes + bytes <= MAX_STREAM_BYTES {
                    self.bytes += bytes;
                    self.rows.push(row);
                    continue;
                }
                self.native_cap_dropped = true;
            }
            if let Some(epoch) = json_u64_ms(&raw["epoch_ms"]) {
                super::include_dropped_epoch(&mut self.drop_range, epoch);
            } else {
                self.unknown_drop_range = true;
            }
        }
        self.reasons = sanitized["unobserved_reasons"].take();
        self.total = Some(total);
        self.cursor = next;
        self.metrics = json!({
            "pending_count":remaining,
            "drain_rate_per_sec":batch["drain_rate_per_sec"].as_f64().filter(|n| *n >= 0.0),
            "max_dwell_ms":batch["max_dwell_ms"].as_f64().filter(|n| *n >= 0.0),
            "drain_batches_count":read("drain_batches_count"),
            "max_batch_size":read("max_batch_size").filter(|n| *n <= DRAIN_ROWS as u64),
        });
        Some(remaining != 0)
    }

    fn attach(self, complete: bool, payload: &mut Value) {
        let dropped = self
            .total
            .map(|total| total.saturating_sub(self.rows.len() as u64));
        let known_range = !self.unknown_drop_range && self.total == Some(self.cursor);
        let mut report = json!({
            "total_events":self.total,"dropped_count":dropped,
            "dropped_range":if known_range {self.drop_range} else {Value::Null},
            "truncated":!complete || dropped.is_some_and(|count| count > 0),
            "capture_completed":complete,
            "native_cap_dropped":self.native_cap_dropped,
            "avg_drain_latency_ms":(self.rpc_count > 0).then(|| self.rpc_total_ms / self.rpc_count as f64),
            "max_drain_latency_ms":(self.rpc_count > 0).then_some(self.rpc_max_ms),
            "unobserved_reasons":if self.total.is_some() { self.reasons } else { json!(["page_observer_unavailable"]) }
        });
        report
            .as_object_mut()
            .expect("report object")
            .extend(self.metrics.as_object().cloned().unwrap_or_default());
        payload["runtime_diagnostics"]["async_lifecycle"] = report;
        payload["_async_lifecycle_events"] = json!(self.rows);
    }
}

type Drained = Box<dyn FnOnce()>;

pub(super) struct PageDrain {
    target: Target,
    id: String,
    stream: RefCell<PageStream>,
    poll: RefCell<Option<super::super::ContentPolicyTimeout>>,
    final_timeout: RefCell<Option<super::super::ContentPolicyTimeout>>,
    pending: std::cell::Cell<bool>,
    closed: std::cell::Cell<bool>,
    final_retry: std::cell::Cell<bool>,
    complete: std::cell::Cell<bool>,
    finish: RefCell<Option<Drained>>,
}

impl PageDrain {
    pub(super) fn start(target: Target, id: String) -> std::rc::Rc<Self> {
        let drain = std::rc::Rc::new(Self {
            target,
            id,
            stream: RefCell::default(),
            poll: RefCell::default(),
            final_timeout: RefCell::default(),
            pending: Default::default(),
            closed: Default::default(),
            final_retry: Default::default(),
            complete: Default::default(),
            finish: RefCell::default(),
        });
        drain.clone().read();
        drain
    }

    pub(super) fn finish(self: &std::rc::Rc<Self>, done: impl FnOnce() + 'static) {
        self.poll.take();
        if self.closed.get() || !self.target.active() {
            done();
            return;
        }
        *self.finish.borrow_mut() = Some(Box::new(done));
        let weak = std::rc::Rc::downgrade(self);
        let remaining = self
            .target
            .deadline
            .saturating_duration_since(std::time::Instant::now());
        let timer = super::super::schedule_browser_timeout(
            remaining.min(std::time::Duration::from_secs(2)),
            move || {
                if let Some(drain) = weak.upgrade() {
                    drain.settle(false);
                }
            },
        );
        if timer.is_none() {
            self.settle(false);
            return;
        }
        *self.final_timeout.borrow_mut() = timer;
        if !self.pending.get() {
            self.clone().read();
        }
    }

    pub(super) fn attach(&self, payload: &mut Value) {
        self.closed.set(true);
        self.poll.take();
        self.final_timeout.take();
        self.stream.take().attach(self.complete.get(), payload);
    }

    fn settle(&self, complete: bool) {
        self.closed.set(true);
        self.final_timeout.take();
        self.complete.set(complete);
        if let Some(done) = self.finish.take() {
            done();
        }
    }

    fn schedule(self: &std::rc::Rc<Self>) {
        let weak = std::rc::Rc::downgrade(self);
        *self.poll.borrow_mut() =
            super::super::schedule_browser_timeout(DRAIN_INTERVAL, move || {
                if let Some(drain) = weak.upgrade() {
                    drain.poll.take();
                    drain.read();
                }
            });
    }

    fn read(self: std::rc::Rc<Self>) {
        if self.closed.get() {
            return;
        }
        if !self.target.active() {
            self.settle(false);
            return;
        }
        let end = self.finish.borrow().is_some();
        let ack = self.stream.borrow().cursor;
        let expression = format!(
            "window.__zeusQaRuntimeDiag?.drainAsyncLifecycle({}, {DRAIN_ROWS}, {end}, {ack})",
            json!(self.id)
        );
        self.pending.set(true);
        let next = self.clone();
        let started = std::time::Instant::now();
        Target::command_on_with_reply_limit(
            &self.target.core,
            "Runtime.evaluate",
            json!({
                "expression":expression,"returnByValue":true,"silent":true,"timeout":250
            }),
            super::MAX_RUNTIME_REPLY_BYTES,
            move |reply| {
                next.pending.set(false);
                if next.closed.get() {
                    return;
                }
                if !next.target.active() {
                    next.settle(false);
                    return;
                }
                let latency = started.elapsed().as_secs_f64() * 1000.0;
                {
                    let mut stream = next.stream.borrow_mut();
                    stream.rpc_count += 1;
                    stream.rpc_total_ms += latency;
                    stream.rpc_max_ms = stream.rpc_max_ms.max(latency);
                }
                let valid = reply
                    .as_ref()
                    .filter(|reply| reply.get("exceptionDetails").is_none())
                    .and_then(|reply| reply.pointer("/result/value"))
                    .and_then(|batch| next.stream.borrow_mut().ingest(batch));
                let received = next.stream.borrow().cursor != ack;
                match (end, valid) {
                    // An end request may replay a pre-stop batch. Require a
                    // fresh empty reply after acknowledging its cursor.
                    (true, Some(false)) if !received => next.settle(true),
                    (true, None) if !next.final_retry.replace(true) => next.read(),
                    (true, None) => next.settle(false),
                    (true, Some(_)) | (false, Some(true)) => next.read(),
                    (false, _) if next.finish.borrow().is_some() => next.read(),
                    (false, _) => next.schedule(),
                }
            },
        );
    }
}

#[derive(Default)]
pub(super) struct Evidence {
    pub(super) depth_enabled: bool,
    pub(super) setup_status: Option<&'static str>,
    pub(super) initialization_diagnostics: Vec<Value>,
    events: Vec<Value>,
    segments: HashMap<SegmentKey, String>,
    deduplicated: usize,
    dropped: usize,
    dropped_range: Value,
    unresolved_stacks: usize,
    requests_without_async_stack: usize,
    truncated_frames: usize,
}

#[derive(Eq, Hash, PartialEq)]
struct SegmentKey {
    description: Option<String>,
    top_frame: Option<(String, u64, u64)>,
    parent_id: Option<String>,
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
        let mut staged = Vec::new();
        let mut deduplicated = 0;
        let mut parent_id: Option<String> = None;
        for parent in parents.into_iter().rev() {
            let raw_frames = parent["callFrames"].as_array();
            let key = SegmentKey {
                description: parent["description"].as_str().map(str::to_owned),
                top_frame: raw_frames.and_then(|frames| {
                    let frame = frames.first()?;
                    Some((
                        frame["scriptId"].as_str().unwrap_or_default().to_owned(),
                        frame["lineNumber"].as_u64()?,
                        frame["columnNumber"].as_u64()?,
                    ))
                }),
                parent_id: parent_id.clone(),
            };
            if let Some(id) = self.segments.get(&key) {
                parent_id = Some(id.clone());
                deduplicated += 1;
                continue;
            }
            let event_id = super::super::zeus_developer_telemetry::next_event_id();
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
            let row = json!({
                "event_id":event_id,"parent_event_id":parent_id,"nav_id":nav_id,
                "collected_epoch_ms":collected_epoch_ms,
                "sub_kind":"native_async_stack_segment","caller_stack":frames,
                "causal_certainty":if parent_id.is_some() {"confirmed"} else {"unknown"},
                "async_stack_source":"cdp_native",
                "async_id":null,"async_kind":null,"phase":null,"delay_ms":null
            });
            staged.push((key, event_id.clone(), row));
            parent_id = Some(event_id);
        }
        self.deduplicated += deduplicated;
        // Do not publish a partially retained chain.
        if self.events.len() + staged.len() > MAX_SEGMENTS {
            self.dropped += staged.len();
            super::include_dropped_epoch(&mut self.dropped_range, collected_epoch_ms);
            return None;
        }
        for (key, id, row) in staged {
            self.segments.insert(key, id);
            self.events.push(row);
        }
        parent_id
    }

    pub(super) fn attach(self, options: ZeusAsyncCapture, payload: &mut Value) {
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
        if self.unresolved_stacks > 0 {
            reasons.push("native_stack_continuation_unresolved");
        }
        let truncated = self.dropped > 0 || self.unresolved_stacks > 0 || self.truncated_frames > 0;
        payload["async_causality"] = json!({
            "async_stack_source":if self.depth_enabled {"cdp_native"} else {"unavailable"},
            "cdp_async_depth":self.depth_enabled.then_some(DEPTH),
            "initialization_diagnostics":self.initialization_diagnostics,
            "min_timer_ms":options.min_timer_ms,
            "total_registered":null,"total_executed":null,"unobserved_count":null,
            "dropped_count":self.dropped,"dropped_range":self.dropped_range,
            "dropped_range_timestamp_source":"collection",
            "truncated":truncated,
            "cdp_segments_retained":self.events.len(),
            "cdp_segments_deduplicated":self.deduplicated,
            "cdp_segments_dropped":self.dropped,
            "cdp_segments_truncated":truncated,
            "unresolved_stack_continuations":self.unresolved_stacks,
            "omitted_frame_count":self.truncated_frames,
            "requests_without_async_stack":self.requests_without_async_stack,
            "unobserved_reasons":reasons
        });
        if options.enabled {
            payload["_async_cdp_segments"] = json!(self.events);
            finalize_status(payload);
        }
    }
}

pub(super) fn finalize_status(payload: &mut Value) {
    let completed = payload["ok"] == true
        && payload["runtime_diagnostics"]["async_lifecycle"]["capture_completed"] == true;
    let cdp_dropped = payload["async_causality"]["cdp_segments_dropped"].as_u64();
    let cdp_truncated = payload["async_causality"]["cdp_segments_truncated"] == true;
    let lifecycle = &mut payload["runtime_diagnostics"]["async_lifecycle"];
    let native_cap_dropped = lifecycle["native_cap_dropped"] == true;
    let lossless = lifecycle["dropped_count"].as_u64() == Some(0)
        && lifecycle["truncated"] == false
        && cdp_dropped == Some(0)
        && !cdp_truncated
        && !native_cap_dropped;
    let truncated = lifecycle["truncated"] != false || cdp_truncated;
    lifecycle["capture_completed"] = json!(completed);
    lifecycle["lossless"] = json!(lossless);
    lifecycle["cdp_segments_dropped"] = json!(cdp_dropped);
    lifecycle["cdp_segments_truncated"] = json!(cdp_truncated);
    let evidence = &mut payload["async_causality"];
    evidence["capture_completed"] = json!(completed);
    evidence["lossless"] = json!(lossless);
    evidence["truncated"] = json!(truncated);
    evidence["native_cap_dropped"] = json!(native_cap_dropped);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zeus_developer_async_setup_separates_protocol_and_transport_failures() {
        let disabled = command_result(
            DEBUGGER,
            Ok((
                None,
                r#"{"error":{"code":-32000,"message":"Debugger is not enabled"}}"#.into(),
            )),
        )
        .unwrap_err();
        assert_eq!(disabled["init_phase"], "set_async_depth");
        assert_eq!(disabled["cdp_error_code"], -32000);
        assert_eq!(disabled["cdp_error_message"], "Debugger is not enabled");
        assert!(disabled["hresult_or_transport_error"].is_null());
        assert!(can_retry_depth(&disabled));
        assert_eq!(disabled["retry_attempted"], false);
        assert_eq!(disabled["recovered"], false);

        let unsupported = windows::Win32::Foundation::E_NOTIMPL;
        let transport =
            command_result(ENABLE, Err(windows::core::Error::from_hresult(unsupported)))
                .unwrap_err();
        assert_eq!(transport["init_phase"], "debugger_enable");
        assert!(transport["cdp_error_code"].is_null());
        assert_eq!(transport["hresult_or_transport_error"], unsupported.0);
        assert!(!can_retry_depth(&transport));
        assert_eq!(
            session_diagnostic("main_frame_unavailable")[0]["init_phase"],
            "session_attach"
        );
    }

    #[test]
    fn zeus_developer_page_stream_keeps_incremental_rows_and_counts_validation_and_ring_loss() {
        let mut stream = PageStream::default();
        let row = |id, epoch| {
            json!({
                "event_id":format!("pg_1_test:{id}"),"parent_event_id":"pg_1_test:100",
                "async_context_id":"pg_1_test:101","async_kind":"media_operation","phase":"invoked",
                "op":"load","epoch_ms":epoch,"t_ms":epoch,"causal_certainty":"direct"
            })
        };
        assert_eq!(
            stream.ingest(&json!({
                "first_index":0,"next_index":1,"total_events":2,"remaining":1,"events":[row(1, 10)]
            })),
            Some(true)
        );
        assert_eq!(
            stream.ingest(&json!({
                "first_index":1,"next_index":5,"total_events":5,"remaining":0,"skipped":2,
                "dropped_range":{"from_epoch_ms":11,"to_epoch_ms":12},
                "events":[row(4, 13),{"event_id":"invalid","epoch_ms":14}]
            })),
            Some(false)
        );
        let mut payload = json!({});
        stream.attach(true, &mut payload);
        let report = &payload["runtime_diagnostics"]["async_lifecycle"];
        assert_eq!(report["total_events"], 5);
        assert_eq!(report["dropped_count"], 3);
        assert_eq!(
            report["dropped_range"],
            json!({"from_epoch_ms":11,"to_epoch_ms":14})
        );
        assert_eq!(report["truncated"], true);
        assert_eq!(report["capture_completed"], true);
        assert_eq!(
            payload["_async_lifecycle_events"].as_array().unwrap().len(),
            2
        );
    }

    #[test]
    fn zeus_developer_page_stream_accepts_full_adaptive_batches() {
        let mut stream = PageStream::default();
        let total = 6 * DRAIN_ROWS;
        for first in (0..total).step_by(DRAIN_ROWS) {
            let next = first + DRAIN_ROWS;
            let events: Vec<_> = (first..next)
                .map(|id| {
                    json!({
                        "event_id":format!("pg_1_test:{}", id + 1),
                        "parent_event_id":null,"async_kind":"event_dispatch","phase":"invoked",
                        "epoch_ms":id,"t_ms":id,"causal_certainty":"direct"
                    })
                })
                .collect();
            assert_eq!(stream.ingest(&json!({
                "first_index":first,"next_index":next,"remaining":total - next,"total_events":total,
                "max_batch_size":DRAIN_ROWS,"drain_batches_count":next / DRAIN_ROWS,"events":events
            })), Some(next != total));
        }
        let mut payload = json!({"ok":true});
        stream.attach(true, &mut payload);
        Evidence::default().attach(
            ZeusAsyncCapture {
                enabled: true,
                ..Default::default()
            },
            &mut payload,
        );
        let report = &payload["runtime_diagnostics"]["async_lifecycle"];
        assert_eq!(report["dropped_count"], 0);
        assert_eq!(report["pending_count"], 0);
        assert_eq!(report["max_batch_size"], DRAIN_ROWS);
        assert_eq!(report["capture_completed"], true);
        assert_eq!(report["lossless"], true);
        assert_eq!(
            payload["_async_lifecycle_events"].as_array().unwrap().len(),
            total
        );
    }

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
        let mut payload = json!({});
        evidence.attach(
            ZeusAsyncCapture {
                enabled: true,
                min_timer_ms: 0,
                ..ZeusAsyncCapture::default()
            },
            &mut payload,
        );
        let report = &payload["async_causality"];
        let events = payload["_async_cdp_segments"].as_array().unwrap();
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
                .record(
                    &json!({"parent":{"description":epoch.to_string()}}),
                    "nav1",
                    epoch as u64
                )
                .is_some());
        }
        assert!(evidence
            .record(&json!({"parent":{"description":"0"}}), "nav1", 998)
            .is_some());
        assert!(evidence
            .record(&json!({"parent":{"parent":{}}}), "nav1", 999)
            .is_none());
        assert!(evidence
            .record(&json!({"parentId":{"id":"opaque"}}), "nav1", 1000)
            .is_none());
        let mut payload = json!({"ok":true,"runtime_diagnostics":{"async_lifecycle":{
            "capture_completed":true,"dropped_count":0,"truncated":false
        }}});
        evidence.attach(
            ZeusAsyncCapture {
                enabled: true,
                ..Default::default()
            },
            &mut payload,
        );
        let report = &payload["async_causality"];
        assert_eq!(
            payload["_async_cdp_segments"].as_array().unwrap().len(),
            MAX_SEGMENTS
        );
        assert_eq!(report["cdp_segments_deduplicated"], 1);
        assert_eq!(report["capture_completed"], true);
        assert_eq!(report["lossless"], false);
        assert_eq!(report["dropped_count"], 2);
        assert_eq!(report["dropped_range"]["from_epoch_ms"], 999);
        assert_eq!(report["requests_without_async_stack"], 1);
        assert_eq!(report["truncated"], true);
    }
}
