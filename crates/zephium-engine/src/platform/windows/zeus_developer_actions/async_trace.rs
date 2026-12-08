//! Native async stack evidence. CDP stack segments are not callback lifecycle events.

use super::{CleanupDiagnostics, Target};
use crate::ZeusAsyncCapture;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;

const DEPTH: usize = 64;
const MAX_INLINE_SEGMENTS: usize = 256;
const MAX_SEGMENTS: usize = 8192;
const MAX_SCRIPT_PROVENANCE: usize = 2048;
pub(super) const SCRIPT_EVENTS: [&str; 2] =
    ["Debugger.scriptParsed", "Debugger.scriptFailedToParse"];
const DEBUGGER: &str = "Debugger.setAsyncCallStackDepth";
const RUNTIME: &str = "Runtime.setAsyncCallStackDepth";

thread_local! {
    static OWNERS: RefCell<Vec<ICoreWebView2>> = const { RefCell::new(Vec::new()) };
}

const ENABLE: &str = "Debugger.enable";
const DISABLE: &str = "Debugger.disable";

pub(super) struct Lease {
    core: ICoreWebView2,
    method: Option<&'static str>,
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
        let disable = move || {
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
        };
        if let Some(method) = method {
            let cleanup = self.cleanup.clone();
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
                disable();
            });
        } else {
            disable();
        }
    }
}

pub(super) fn session_diagnostic(reason: &'static str) -> Vec<Value> {
    vec![json!({
        "init_phase":"session_attach","cdp_error_code":null,"cdp_error_message":null,
        "hresult_or_transport_error":reason,"retry_attempted":false,"recovered":false
    })]
}

pub(super) fn enable(
    target: &Target,
    cleanup: CleanupDiagnostics,
    capture_depth: bool,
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
    let mut lease = Lease {
        core: target.core.clone(),
        method: None,
        enabled_debugger: false,
        cleanup,
    };
    Target::command_raw(&target.core, ENABLE, json!({}), move |reply| {
        let mut diagnostics = Vec::new();
        match command_result(ENABLE, reply) {
            Ok(()) => lease.enabled_debugger = true,
            Err(error) => diagnostics.push(error),
        }
        if !next.active() {
            diagnostics.extend(session_diagnostic("document_unavailable"));
            done(None, "document_unavailable", diagnostics);
        } else if capture_depth {
            let method = if lease.enabled_debugger {
                DEBUGGER
            } else {
                RUNTIME
            };
            set_depth(next, lease, diagnostics, method, done);
        } else if lease.enabled_debugger {
            done(Some(lease), "available", diagnostics);
        } else {
            done(None, "cdp_debugger_unavailable", diagnostics);
        }
    });
}

fn set_depth(
    target: Target,
    mut lease: Lease,
    mut diagnostics: Vec<Value>,
    method: &'static str,
    done: impl FnOnce(Option<Lease>, &'static str, Vec<Value>) + 'static,
) {
    let next = target.clone();
    Target::command_raw(
        &target.core,
        method,
        json!({"maxDepth":DEPTH}),
        move |reply| {
            let result = command_result(method, reply);
            if result.is_ok() {
                lease.method = Some(method);
            }
            if !next.active() {
                diagnostics.extend(result.err());
                diagnostics.extend(session_diagnostic("document_unavailable"));
                done(None, "document_unavailable", diagnostics);
            } else if let Err(mut error) = result {
                let retry = method == DEBUGGER;
                error["retry_attempted"] = json!(retry);
                diagnostics.push(error);
                if retry {
                    set_depth(next, lease, diagnostics, RUNTIME, done);
                } else {
                    done(
                        lease.enabled_debugger.then_some(lease),
                        "cdp_async_depth_unavailable",
                        diagnostics,
                    );
                }
            } else {
                for error in &mut diagnostics {
                    error["recovered"] = json!(true);
                }
                done(Some(lease), "available", diagnostics);
            }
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
    page_drops: Option<u64>,
    truncated_fields: Option<u64>,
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
        let page_drops = batch["dropped_events_count"].as_u64();
        let truncated_fields = batch["truncated_fields_count"].as_u64();
        if self.total.is_none() {
            self.page_drops = page_drops;
            self.truncated_fields = truncated_fields;
        } else {
            self.page_drops = self.page_drops.zip(page_drops).map(|(a, b)| a.max(b));
            self.truncated_fields = self
                .truncated_fields
                .zip(truncated_fields)
                .map(|(a, b)| a.saturating_add(b));
        }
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
            "dropped_events_count":self.page_drops.zip(dropped).map(|(page, native)| page.max(native)),
            "truncated_fields_count":self.truncated_fields,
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

#[derive(Clone)]
pub(super) struct PendingContinuation {
    pub stack_trace_id: String,
    pub debugger_id: Option<String>,
    pub child_event_id: Option<String>,
    pub nav_id: String,
    pub target_id: Option<String>,
    pub session_id: Option<String>,
    pub execution_context_id: Option<String>,
    pub collected_epoch_ms: u64,
    pub attempts: u8,
}

#[derive(Clone)]
pub(super) enum ContinuationFailure {
    CdpEvictedOrUnavailable(String),
    UnsupportedMethod(String),
    CrossTargetUnavailable(String),
    Timeout(String),
    TransportOrRetryExhausted(String),
}

const GET_STACK_TRACE: &str = "Debugger.getStackTrace";
const CONTINUATION_DRAIN_TIMEOUT: Duration = Duration::from_millis(1500);

fn classify_get_stack_trace_reply(
    reply: super::RawReply,
) -> Result<Value, (ContinuationFailure, bool)> {
    use windows::Win32::Foundation::{E_NOINTERFACE, E_NOTIMPL};

    let transport = match &reply {
        Ok((error, _)) => error.as_ref(),
        Err(error) => Some(error),
    };
    let unsupported =
        transport.is_some_and(|error| matches!(error.code(), E_NOTIMPL | E_NOINTERFACE));
    let mut result = super::cdp_command_reply(GET_STACK_TRACE, None, reply);
    if result["ok"] == true {
        // WebView2 normally returns the protocol result without its envelope.
        for path in ["/result/stackTrace", "/result/result/stackTrace"] {
            if let Some(stack) = result.pointer_mut(path).filter(|stack| stack.is_object()) {
                return Ok(stack.take());
            }
        }
    }
    let code = result["cdp_error_code"].as_i64();
    let reason = result["cdp_error_message"]
        .as_str()
        .unwrap_or("missing_stack_trace")
        .to_owned();
    let message = reason.to_ascii_lowercase();
    if unsupported || code == Some(-32601) || result["status"] == "unsupported_by_webview2" {
        Err((ContinuationFailure::UnsupportedMethod(reason), false))
    } else if [
        "cross-target",
        "cross target",
        "detached",
        "debuggerid",
        "debugger id",
    ]
    .iter()
    .any(|hint| message.contains(hint))
    {
        Err((ContinuationFailure::CrossTargetUnavailable(reason), false))
    } else if code == Some(-32000)
        && [
            "not found",
            "unknown",
            "evicted",
            "no stack trace",
            "invalid stacktraceid",
        ]
        .iter()
        .any(|hint| message.contains(hint))
    {
        Err((ContinuationFailure::CdpEvictedOrUnavailable(reason), false))
    } else {
        Err((ContinuationFailure::TransportOrRetryExhausted(reason), true))
    }
}

struct ContinuationDrain {
    target: Target,
    evidence: Rc<RefCell<Evidence>>,
    deadline: Instant,
    timer: RefCell<Option<super::super::ContentPolicyTimeout>>,
    done: RefCell<Option<Drained>>,
    queue: RefCell<std::collections::VecDeque<PendingContinuation>>,
    in_flight: RefCell<Option<PendingContinuation>>,
    driving: Cell<bool>,
}

pub(super) fn drain_continuations(
    target: Target,
    evidence: Rc<RefCell<Evidence>>,
    on_done: impl FnOnce() + 'static,
) {
    if !evidence.borrow().has_pending_continuations() {
        on_done();
        return;
    }
    let drain = Rc::new(ContinuationDrain {
        target,
        evidence,
        deadline: Instant::now() + CONTINUATION_DRAIN_TIMEOUT,
        timer: RefCell::default(),
        done: RefCell::new(Some(Box::new(on_done))),
        queue: RefCell::default(),
        in_flight: RefCell::default(),
        driving: Cell::default(),
    });
    let timeout = drain.clone();
    let timer = super::super::schedule_browser_timeout(CONTINUATION_DRAIN_TIMEOUT, move || {
        timeout.finish(Some(ContinuationFailure::Timeout(
            "continuation_drain_deadline".into(),
        )));
    });
    if timer.is_none() {
        drain.finish(Some(ContinuationFailure::TransportOrRetryExhausted(
            "continuation_drain_timer_unavailable".into(),
        )));
        return;
    }
    *drain.timer.borrow_mut() = timer;
    drain.drive();
}

impl ContinuationDrain {
    fn stop_reason(&self) -> Option<ContinuationFailure> {
        if !(self.target.current)() {
            Some(ContinuationFailure::TransportOrRetryExhausted(
                "document_unavailable".into(),
            ))
        } else if Instant::now() >= self.deadline {
            Some(ContinuationFailure::Timeout(
                "continuation_drain_deadline".into(),
            ))
        } else {
            None
        }
    }

    fn finish(&self, failure: Option<ContinuationFailure>) {
        let Some(done) = self.done.take() else {
            return;
        };
        self.timer.take();
        if let Some(failure) = failure {
            let mut evidence = self.evidence.borrow_mut();
            let pending = evidence.take_pending_continuations();
            for item in self
                .in_flight
                .take()
                .into_iter()
                .chain(self.queue.take())
                .chain(pending)
            {
                evidence.apply_resolved_continuation(item, Err(failure.clone()));
            }
        }
        done();
    }

    fn drive(self: &Rc<Self>) {
        // A COM dispatch failure can call back synchronously.
        if self.driving.replace(true) {
            return;
        }
        while self.done.borrow().is_some() && self.in_flight.borrow().is_none() {
            if let Some(reason) = self.stop_reason() {
                self.finish(Some(reason));
                break;
            }
            let mut queue = self.queue.borrow_mut();
            if queue.is_empty() {
                queue.extend(self.evidence.borrow_mut().take_pending_continuations());
            }
            let next = queue.pop_front();
            drop(queue);
            let Some(mut next) = next else {
                self.finish(None);
                break;
            };
            if next.stack_trace_id.is_empty() {
                self.evidence.borrow_mut().apply_resolved_continuation(
                    next,
                    Err(ContinuationFailure::CdpEvictedOrUnavailable(
                        "invalid stackTraceId".into(),
                    )),
                );
                continue;
            }
            let mut id = json!({"id":next.stack_trace_id});
            if let Some(debugger_id) = &next.debugger_id {
                id["debuggerId"] = json!(debugger_id);
            }
            next.attempts += 1;
            let session = next.session_id.clone();
            *self.in_flight.borrow_mut() = Some(next);
            let weak = Rc::downgrade(self);
            let done = move |reply| {
                if let Some(drain) = weak.upgrade() {
                    drain.receive(reply);
                }
            };
            let params = json!({"stackTraceId":id});
            if let Some(session) = session.as_deref() {
                Target::command_raw_on(
                    &self.target.core,
                    GET_STACK_TRACE,
                    params,
                    Some(session),
                    done,
                );
            } else {
                Target::command_raw(&self.target.core, GET_STACK_TRACE, params, done);
            }
        }
        self.driving.set(false);
    }

    fn receive(self: &Rc<Self>, reply: super::RawReply) {
        if self.done.borrow().is_none() {
            return;
        }
        if let Some(reason) = self.stop_reason() {
            self.finish(Some(reason));
            return;
        }
        let Some(next) = self.in_flight.take() else {
            return;
        };
        match classify_get_stack_trace_reply(reply) {
            Err((_, true)) if next.attempts == 1 => self.queue.borrow_mut().push_front(next),
            result => self
                .evidence
                .borrow_mut()
                .apply_resolved_continuation(next, result.map_err(|(failure, _)| failure)),
        }
        self.drive();
    }
}

type ContinuationKey = (Option<String>, Option<String>, Option<String>, String);
type ContinuationResult = Result<String, ContinuationFailure>;

impl PendingContinuation {
    fn key(&self) -> ContinuationKey {
        (
            self.target_id.clone(),
            self.session_id.clone(),
            self.debugger_id.clone(),
            self.stack_trace_id.clone(),
        )
    }
}

enum ContinuationState {
    Pending(Vec<PendingContinuation>),
    Finished(ContinuationResult, u8),
}

#[derive(Clone, Default, Eq, Hash, PartialEq)]
pub(super) struct StackContext {
    pub target_id: Option<String>,
    pub session_id: Option<String>,
    pub execution_context_id: Option<String>,
}

#[derive(Default)]
pub(super) struct ScriptProvenance {
    pub script_id: Option<String>,
    pub name: String,
    pub sha256_prefix: String,
    pub registration_source: String,
    pub execution_context_id: Option<String>,
    pub nav_id: String,
    pub line: Option<u64>,
    pub col: Option<u64>,
    target_id: Option<String>,
    hash: Option<String>,
    url: Option<String>,
    source_map_url: Option<String>,
    end_line: Option<u64>,
    end_column: Option<u64>,
    length: Option<u64>,
    lifecycle: Option<&'static str>,
    script_kind: Option<&'static str>,
    unidentified_reason: Option<&'static str>,
    parent_script_id: Option<String>,
    collected_epoch_ms: Option<u64>,
}

impl ScriptProvenance {
    fn into_value(self) -> Value {
        if self.lifecycle.is_none() {
            return json!({
                "script_id":self.script_id,"name":self.name,"sha256_prefix":self.sha256_prefix,
                "registration_source":self.registration_source,
                "execution_context_id":self.execution_context_id,"nav_id":self.nav_id,
                "line":self.line,"col":self.col
            });
        }
        json!({
            "script_id":self.script_id,
            "registration_source":self.registration_source,
            "execution_context_id":self.execution_context_id,
            "nav_id":self.nav_id,
            "target_id":self.target_id,"hash":self.hash,"url":self.url,
            "source_map_url":self.source_map_url,
            "start_line":self.line,"start_column":self.col,
            "end_line":self.end_line,"end_column":self.end_column,"length":self.length,
            "lifecycle":self.lifecycle,"script_kind":self.script_kind,
            "unidentified_reason":self.unidentified_reason,"parent_script_id":self.parent_script_id,
            "collected_epoch_ms":self.collected_epoch_ms
        })
    }
}

fn provenance_url(raw: &str, source_map: bool) -> Option<String> {
    let raw = raw.split(['?', '#']).next()?.trim();
    if raw.is_empty() {
        return None;
    }
    let safe = match url::Url::parse(raw) {
        Ok(url) => match url.scheme() {
            "http" | "https" => safe_http_url(&url),
            "data" if source_map => "inline_data_sourcemap".into(),
            "data" | "eval" if !source_map => format!("{}:", url.scheme()),
            "blob" if !source_map => format!("blob:{}", url.origin().ascii_serialization()),
            _ => return None,
        },
        Err(url::ParseError::RelativeUrlWithoutBase) if source_map => {
            let base = url::Url::parse("https://example.invalid/").ok()?;
            let resolved = base.join(raw).ok()?;
            let path = super::super::zeus_developer_telemetry::diagnostic_path(&resolved);
            if raw.starts_with(['/', '\\']) {
                if resolved.origin() == base.origin() {
                    path
                } else {
                    format!("{}{}", resolved.origin().ascii_serialization(), path)
                }
            } else {
                // Keep relative references relative, including leading ../ segments.
                if path == resolved.path() {
                    raw.to_owned()
                } else {
                    path.trim_start_matches('/').to_owned()
                }
            }
        }
        _ => return None,
    };
    Some(safe.chars().take(512).collect())
}

pub(super) fn parse_cdp_script_event(
    method: &str,
    params: &Value,
    nav_id: &str,
    target_id: Option<&str>,
    collected_epoch_ms: u64,
) -> Option<ScriptProvenance> {
    let lifecycle = match method {
        "Debugger.scriptParsed" => "parsed",
        "Debugger.scriptFailedToParse" => "failed_to_parse",
        _ => return None,
    };
    let script_id = params["scriptId"].as_str().filter(|id| !id.is_empty())?;
    let raw_url = params["url"].as_str().unwrap_or_default();
    let source = params["source"].as_str().unwrap_or_default();
    let mentions = |marker| raw_url.contains(marker) || source.contains(marker);
    let start_line = params["startLine"].as_u64();
    let safe_url = provenance_url(raw_url, false);
    let document = params["documentURL"]
        .as_str()
        .and_then(|url| provenance_url(url, false));
    let script_kind = if mentions("__zeusQa") || mentions("zeus-observer") {
        "observer"
    } else if mentions("zeus://") || mentions("zeus-scriptlet") || mentions("zephium") {
        "zeus_injected"
    } else if raw_url.is_empty()
        && (params["stackTrace"].is_object()
            || params["isLiveEdit"] == true
            || params["evalOrigin"].as_str().is_some())
    {
        "eval"
    } else if ["blob:", "data:", "eval:"]
        .iter()
        .any(|prefix| raw_url.starts_with(prefix))
    {
        "dynamic"
    } else if raw_url.starts_with("http://") || raw_url.starts_with("https://") {
        let path = raw_url.split(['?', '#']).next().unwrap_or_default();
        if safe_url.is_some() && document == safe_url {
            "inline"
        } else if path.ends_with(".js") || path.ends_with(".mjs") {
            "external"
        } else if start_line.is_some_and(|line| line > 0)
            || params["startColumn"]
                .as_u64()
                .is_some_and(|column| column > 0)
        {
            "inline"
        } else if document.is_some() && safe_url.is_some() {
            "external"
        } else {
            "unknown"
        }
    } else {
        "unknown"
    };
    let frame = &params["stackTrace"]["callFrames"][0];
    let metadata = |key: &str| {
        params[key]
            .as_str()
            .filter(|value| !value.is_empty())
            .map(|value| value.chars().take(128).collect::<String>())
    };
    Some(ScriptProvenance {
        script_id: Some(script_id.chars().take(128).collect()),
        execution_context_id: params["executionContextId"]
            .as_u64()
            .map(|id| id.to_string()),
        target_id: target_id.map(str::to_owned),
        nav_id: nav_id.into(),
        hash: metadata("hash"),
        url: safe_url,
        source_map_url: params["sourceMapURL"]
            .as_str()
            .and_then(|url| provenance_url(url, true)),
        line: start_line,
        col: params["startColumn"].as_u64(),
        end_line: params["endLine"].as_u64(),
        end_column: params["endColumn"].as_u64(),
        length: params["length"].as_u64(),
        lifecycle: Some(lifecycle),
        script_kind: Some(script_kind),
        unidentified_reason: (script_kind == "unknown").then_some("insufficient_origin_metadata"),
        parent_script_id: frame["scriptId"]
            .as_str()
            .filter(|id| !id.is_empty())
            .map(|id| id.chars().take(128).collect()),
        registration_source: frame["url"]
            .as_str()
            .and_then(|url| provenance_url(url, false))
            .unwrap_or_default(),
        collected_epoch_ms: Some(collected_epoch_ms),
        ..ScriptProvenance::default()
    })
}

#[derive(Default)]
pub(super) struct Evidence {
    pub(super) depth_enabled: bool,
    pub(super) setup_status: Option<&'static str>,
    pub(super) initialization_diagnostics: Vec<Value>,
    events: Vec<Value>,
    script_provenance: Vec<ScriptProvenance>,
    script_provenance_keys: HashSet<(Option<String>, String, Option<&'static str>)>,
    script_provenance_dropped: usize,
    event_positions: HashMap<String, usize>,
    segments: HashMap<SegmentKey, String>,
    pending: Vec<PendingContinuation>,
    continuations: HashMap<ContinuationKey, ContinuationState>,
    unresolved_references: Vec<Value>,
    unresolved_cdp_count: usize,
    deduplicated: usize,
    dropped: usize,
    dropped_range: Value,
    depth_cap_hit: usize,
    requests_without_async_stack: usize,
}

#[derive(Eq, Hash, PartialEq)]
struct SegmentKey {
    nav_id: String,
    context: StackContext,
    description: Option<String>,
    frames: Vec<Value>,
    parent_id: Option<String>,
    continuation: Option<ContinuationKey>,
}

fn safe_frame_url(raw: &Value) -> Option<String> {
    let url = url::Url::parse(raw.as_str()?).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    Some(safe_http_url(&url))
}

fn safe_http_url(url: &url::Url) -> String {
    format!(
        "{}{}",
        url.origin().ascii_serialization(),
        super::super::zeus_developer_telemetry::diagnostic_path(url)
    )
}

impl Evidence {
    pub(super) fn record_capture_configuration(&mut self, nav_id: String, sha256_prefix: String) {
        self.record_script_provenance(ScriptProvenance {
            name: "page_capture_configuration".into(),
            sha256_prefix,
            registration_source: "Runtime.evaluate".into(),
            nav_id,
            ..ScriptProvenance::default()
        });
    }

    pub(super) fn record_cdp_script(
        &mut self,
        method: &str,
        mut params: Value,
        nav_id: &str,
        core: &ICoreWebView2,
    ) {
        if let Some(object) = params.as_object_mut() {
            object.insert(
                "documentURL".into(),
                json!(super::super::current_url_core(core)),
            );
        }
        if let Some(script) =
            parse_cdp_script_event(method, &params, nav_id, None, super::epoch_ms())
        {
            self.record_script_provenance(script);
        }
    }

    pub(super) fn record_script_provenance(&mut self, script: ScriptProvenance) {
        let key = (
            script.script_id.clone(),
            script.nav_id.clone(),
            script.lifecycle,
        );
        if self.script_provenance_keys.contains(&key) {
            return;
        }
        if self.script_provenance.len() == MAX_SCRIPT_PROVENANCE {
            self.script_provenance_dropped += 1;
            return;
        }
        self.script_provenance_keys.insert(key);
        self.script_provenance.push(script);
    }

    pub(super) fn has_pending_continuations(&self) -> bool {
        !self.pending.is_empty()
    }

    #[cfg(test)]
    fn record(&mut self, stack: &Value, nav_id: &str, collected_epoch_ms: u64) -> Option<String> {
        self.record_with_context(stack, nav_id, collected_epoch_ms, None)
    }

    pub(super) fn record_with_context(
        &mut self,
        stack: &Value,
        nav_id: &str,
        collected_epoch_ms: u64,
        context: Option<&StackContext>,
    ) -> Option<String> {
        let context = context.cloned().unwrap_or_default();
        if !stack["parent"].is_object() {
            self.requests_without_async_stack += 1;
        }
        self.record_chain(stack, nav_id, collected_epoch_ms, &context, false)
    }

    fn record_chain(
        &mut self,
        stack: &Value,
        nav_id: &str,
        collected_epoch_ms: u64,
        context: &StackContext,
        include_root: bool,
    ) -> Option<String> {
        fn inline_parent(segment: &Value) -> Option<&Value> {
            segment.get("parent").filter(|parent| parent.is_object())
        }

        let first = if include_root {
            Some(stack)
        } else {
            inline_parent(stack)
        };
        let mut chain = Vec::new();
        let mut cursor = first;
        while let Some(segment) = cursor {
            if chain.len() == MAX_INLINE_SEGMENTS {
                self.depth_cap_hit += 1;
                break;
            }
            chain.push(segment);
            cursor = inline_parent(segment);
        }

        let continuation = |segment: &Value| {
            segment.get("parentId").map(|id| PendingContinuation {
                stack_trace_id: id["id"].as_str().unwrap_or_default().to_owned(),
                debugger_id: id["debuggerId"].as_str().map(str::to_owned),
                child_event_id: None,
                nav_id: nav_id.to_owned(),
                target_id: context.target_id.clone(),
                session_id: context.session_id.clone(),
                execution_context_id: context.execution_context_id.clone(),
                collected_epoch_ms,
                attempts: 0,
            })
        };
        let mut staged = Vec::new();
        let mut references = Vec::new();
        let mut parent_id: Option<String> = None;
        for segment in chain.into_iter().rev() {
            let reference = continuation(segment);
            let frames: Vec<_> = segment["callFrames"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|frame| {
                    json!({
                        "line":frame["lineNumber"].as_u64(),
                        "col":frame["columnNumber"].as_u64(),
                        "script_id":frame["scriptId"].as_str(),
                        "function_name":frame["functionName"].as_str(),
                        "url":safe_frame_url(&frame["url"])
                    })
                })
                .collect();
            let key = SegmentKey {
                nav_id: nav_id.to_owned(),
                context: context.clone(),
                description: segment["description"].as_str().map(str::to_owned),
                frames,
                parent_id: parent_id.clone(),
                continuation: reference.as_ref().map(PendingContinuation::key),
            };
            let event_id = if let Some(id) = self.segments.get(&key) {
                self.deduplicated += 1;
                id.clone()
            } else {
                let id = super::super::zeus_developer_telemetry::next_event_id();
                let script_id = key
                    .frames
                    .first()
                    .and_then(|frame| frame["script_id"].as_str());
                let row = json!({
                    "event_id":id,"parent_event_id":parent_id,"nav_id":nav_id,
                    "target_id":context.target_id,"session_id":context.session_id,
                    "execution_context_id":context.execution_context_id,"script_id":script_id,
                    "collected_epoch_ms":collected_epoch_ms,
                    "sub_kind":"native_async_stack_segment","caller_stack":key.frames,
                    "causal_certainty":if parent_id.is_some() {"confirmed"} else {"unknown"},
                    "async_stack_source":"cdp_native",
                    "async_id":null,"async_kind":null,"phase":null,"delay_ms":null
                });
                staged.push((key, id.clone(), row));
                id
            };
            if let Some(mut reference) = reference {
                reference.child_event_id = Some(event_id.clone());
                references.push(reference);
            }
            parent_id = Some(event_id);
        }

        if !include_root {
            references.extend(continuation(stack));
        }
        // Do not publish a partially retained chain.
        if self.events.len() + staged.len() > MAX_SEGMENTS {
            self.dropped += staged.len();
            super::include_dropped_epoch(&mut self.dropped_range, collected_epoch_ms);
            for mut reference in references {
                if reference
                    .child_event_id
                    .as_ref()
                    .is_some_and(|id| !self.event_positions.contains_key(id))
                {
                    reference.child_event_id = None;
                }
                self.enqueue_continuation(reference);
            }
            return None;
        }
        for (key, id, row) in staged {
            self.event_positions.insert(id.clone(), self.events.len());
            self.segments.insert(key, id);
            self.events.push(row);
        }
        for reference in references {
            self.enqueue_continuation(reference);
        }
        parent_id
    }

    fn enqueue_continuation(&mut self, pending: PendingContinuation) {
        let key = pending.key();
        match self.continuations.get_mut(&key) {
            Some(ContinuationState::Pending(waiting)) => {
                if !waiting.iter().any(|other| {
                    other.child_event_id == pending.child_event_id
                        && other.nav_id == pending.nav_id
                        && other.target_id == pending.target_id
                        && other.session_id == pending.session_id
                        && other.execution_context_id == pending.execution_context_id
                }) {
                    waiting.push(pending);
                }
            }
            Some(ContinuationState::Finished(result, attempts)) => {
                let (result, attempts) = (result.clone(), *attempts);
                self.finish_reference(pending, &result, attempts);
            }
            None => {
                self.pending.push(pending.clone());
                self.continuations
                    .insert(key, ContinuationState::Pending(vec![pending]));
            }
        }
    }

    pub(super) fn take_pending_continuations(&mut self) -> Vec<PendingContinuation> {
        std::mem::take(&mut self.pending)
    }

    pub(super) fn apply_resolved_continuation(
        &mut self,
        pending: PendingContinuation,
        result: Result<Value, ContinuationFailure>,
    ) {
        let key = pending.key();
        if !matches!(
            self.continuations.get(&key),
            Some(ContinuationState::Pending(_))
        ) {
            return;
        }
        let result = result.and_then(|stack| {
            let context = StackContext {
                target_id: pending.target_id.clone(),
                session_id: pending.session_id.clone(),
                execution_context_id: pending.execution_context_id.clone(),
            };
            self.record_chain(
                &stack,
                &pending.nav_id,
                pending.collected_epoch_ms,
                &context,
                true,
            )
            .ok_or_else(|| {
                ContinuationFailure::TransportOrRetryExhausted("segment_budget_exhausted".into())
            })
        });
        let Some(ContinuationState::Pending(waiting)) = self.continuations.insert(
            key,
            ContinuationState::Finished(result.clone(), pending.attempts),
        ) else {
            return;
        };
        for reference in waiting {
            self.finish_reference(reference, &result, pending.attempts);
        }
    }

    fn finish_reference(
        &mut self,
        pending: PendingContinuation,
        result: &ContinuationResult,
        attempts: u8,
    ) {
        match result {
            Ok(parent) => {
                let Some(child) = pending.child_event_id.as_deref() else {
                    return;
                };
                let mut ancestor = Some(parent.as_str());
                while let Some(id) = ancestor {
                    if id == child {
                        self.record_unresolved(pending, attempts, "cyclic_stack_trace_id", true);
                        return;
                    }
                    ancestor = self
                        .event_positions
                        .get(id)
                        .and_then(|&index| self.events[index]["parent_event_id"].as_str());
                }
                let row = &mut self.events[self.event_positions[child]];
                row["parent_event_id"] = json!(parent);
                row["causal_certainty"] = json!("confirmed");
            }
            Err(error) => {
                let (reason, cdp) = match error {
                    ContinuationFailure::CdpEvictedOrUnavailable(reason)
                    | ContinuationFailure::UnsupportedMethod(reason)
                    | ContinuationFailure::CrossTargetUnavailable(reason) => (reason, true),
                    ContinuationFailure::Timeout(reason)
                    | ContinuationFailure::TransportOrRetryExhausted(reason) => (reason, false),
                };
                self.record_unresolved(pending, attempts, reason, cdp);
            }
        }
    }

    fn record_unresolved(
        &mut self,
        pending: PendingContinuation,
        attempts: u8,
        reason: &str,
        cdp: bool,
    ) {
        self.unresolved_cdp_count += usize::from(cdp);
        self.unresolved_references.push(json!({
            "kind":"cdp_async_stack_continuation",
            "reference_id":pending.stack_trace_id,"debugger_id":pending.debugger_id,
            "child_event_id":pending.child_event_id,"nav_id":pending.nav_id,
            "target_id":pending.target_id,"session_id":pending.session_id,
            "execution_context_id":pending.execution_context_id,"attempts":attempts,
            "reason":reason,"category":if cdp {"cdp_boundary_limit"} else {"impl_loss"}
        }));
    }

    pub(super) fn attach(mut self, options: ZeusAsyncCapture, payload: &mut Value) {
        for state in std::mem::take(&mut self.continuations).into_values() {
            if let ContinuationState::Pending(waiting) = state {
                for reference in waiting {
                    let attempts = reference.attempts;
                    self.record_unresolved(reference, attempts, "drain_not_completed", false);
                }
            }
        }
        let unresolved_stacks = self.unresolved_references.len();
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
        if unresolved_stacks > 0 {
            reasons.push("native_stack_continuation_unresolved");
        }
        let truncated = self.dropped > 0 || unresolved_stacks > 0 || self.depth_cap_hit > 0;
        payload["async_causality"] = json!({
            "async_stack_source":if self.depth_enabled {"cdp_native"} else {"unavailable"},
            "cdp_async_depth":self.depth_enabled.then_some(DEPTH),
            "initialization_diagnostics":self.initialization_diagnostics,
            "script_provenance":self.script_provenance.into_iter().map(ScriptProvenance::into_value).collect::<Vec<_>>(),
            "script_provenance_dropped":self.script_provenance_dropped,
            "min_timer_ms":options.min_timer_ms,
            "total_registered":null,"total_executed":null,"unobserved_count":null,
            "dropped_count":self.dropped,"dropped_range":self.dropped_range,
            "dropped_range_timestamp_source":"collection",
            "truncated":truncated,
            "cdp_segments_retained":self.events.len(),
            "cdp_segments_deduplicated":self.deduplicated,
            "cdp_segments_dropped":self.dropped,
            "cdp_segments_truncated":truncated,
            "unresolved_stack_continuations":unresolved_stacks,
            "omitted_frame_count":0,
            "impl_loss":{
                "dropped_segments":self.dropped,"truncated_frames":0,
                "depth_cap_hit":self.depth_cap_hit,
                "unresolved_impl_count":unresolved_stacks - self.unresolved_cdp_count
            },
            "cdp_boundary_limits":{
                "requests_without_async_stack":self.requests_without_async_stack,
                "unresolved_cdp_count":self.unresolved_cdp_count
            },
            "unresolved_references":self.unresolved_references,
            "requests_without_async_stack":self.requests_without_async_stack,
            "unobserved_reasons":reasons
        });
        if options.enabled {
            payload["_async_cdp_segments"] = json!(self.events);
            finalize_status(payload);
        }
    }
}

#[derive(Clone, Copy, Eq, Hash, Ord, PartialEq, PartialOrd)]
enum CorrelationBasis<'a> {
    Identifier(&'a str),
    ScriptLocation(&'a str, u64, u64),
    ScriptFilename(&'a str, u64),
    Timestamp,
}

type ScriptProvenanceIndex<'a> = HashMap<&'a str, Vec<&'a str>>;

fn normalized_script_url(url: &str) -> &str {
    url.split(['?', '#']).next().unwrap_or_default()
}

fn script_basename(url: &str) -> Option<&str> {
    let path = match url.split_once("://") {
        Some(("http" | "https", rest)) => rest.split_once('/')?.1,
        Some(_) => return None,
        None => url,
    };
    path.rsplit('/').next().filter(|name| !name.is_empty())
}

fn script_provenance_index(payload: &Value) -> ScriptProvenanceIndex<'_> {
    let mut index: ScriptProvenanceIndex<'_> = HashMap::new();
    for row in payload["async_causality"]["script_provenance"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let Some(id) = row["script_id"].as_str().filter(|id| !id.is_empty()) else {
            continue;
        };
        for url in [row["url"].as_str(), row["script_url"].as_str()]
            .into_iter()
            .flatten()
            .map(normalized_script_url)
            .filter(|url| !url.is_empty())
        {
            for key in std::iter::once(url).chain(script_basename(url)) {
                let ids = index.entry(key).or_default();
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
        }
    }
    index
}

fn correlation_bases<'a>(
    row: &'a Value,
    stacks: &HashMap<&str, &'a Vec<Value>>,
    provenance: Option<&'a ScriptProvenanceIndex<'a>>,
) -> impl Iterator<Item = CorrelationBasis<'a>> {
    let pooled = row["caller_stack_hash"]
        .as_str()
        .and_then(|hash| stacks.get(hash).copied());
    let frames = std::iter::once(row)
        .chain(std::iter::once(&row["primary_caller"]))
        .chain(row["caller_stack"].as_array().into_iter().flatten())
        .chain(pooled.into_iter().flatten());
    ["event_id", "request_id"]
        .into_iter()
        .filter_map(|key| row[key].as_str().filter(|id| !id.is_empty()))
        .map(CorrelationBasis::Identifier)
        .chain(frames.flat_map(move |frame| {
            let native = row["sub_kind"] == "native_async_stack_segment";
            let line = frame["line"].as_u64();
            let col = frame["col"].as_u64();
            let script = frame["script_id"].as_str().filter(|id| !id.is_empty());
            let location = script
                .zip(line)
                .zip(col)
                .map(|((script, line), col)| CorrelationBasis::ScriptLocation(script, line, col));
            // V8 Error.stack locations use one-based lines, while CDP call frames use zero-based lines.
            let source_line = if native {
                line.and_then(|line| line.checked_add(1))
            } else {
                line
            };
            let urls = ["script_url", "url", "filename", "path"]
                .into_iter()
                .filter_map(move |key| frame[key].as_str())
                .map(normalized_script_url);
            let filename = urls
                .clone()
                .find_map(script_basename)
                .zip(source_line)
                .map(|(file, line)| CorrelationBasis::ScriptFilename(file, line));
            let mapped = provenance
                .filter(|_| !native && script.is_none())
                .zip(line.and_then(|line| line.checked_sub(1)))
                .zip(col)
                .into_iter()
                .flat_map(move |((index, line), col)| {
                    let ids = urls.clone().find_map(|url| index.get(url)).or_else(|| {
                        urls.clone()
                            .filter_map(script_basename)
                            .find_map(|name| index.get(name))
                    });
                    ids.into_iter().flatten().flat_map(move |&id| {
                        std::iter::once(col)
                            .chain(col.checked_sub(1))
                            .map(move |col| CorrelationBasis::ScriptLocation(id, line, col))
                    })
                });
            [location, filename].into_iter().flatten().chain(mapped)
        }))
        .chain(std::iter::once(CorrelationBasis::Timestamp))
}

fn event_epoch(row: &Value) -> Option<u64> {
    zephium_core::time::json_u64_ms(&row["epoch_ms"])
        .or_else(|| zephium_core::time::json_u64_ms(&row["collected_epoch_ms"]))
}

fn pooled_stacks(payload: &Value) -> impl Iterator<Item = &Value> {
    [
        "/caller_stacks",
        "/media_pipeline/caller_stacks",
        "/runtime_diagnostics/async_lifecycle/caller_stacks",
        "/scriptlet_trace/caller_stacks",
    ]
    .into_iter()
    .filter_map(|path| payload.pointer(path).and_then(Value::as_array))
    .flatten()
}

fn nearest_cdp_rows(
    rows: &BTreeSet<(Option<u64>, usize)>,
    epoch: Option<i128>,
    bounds: (u64, u64),
) -> impl Iterator<Item = &(Option<u64>, usize)> {
    let (start, end) = bounds;
    let pivot = epoch
        .map(|epoch| epoch.max(i128::from(start)).min(i128::from(end.max(start))) as u64)
        .unwrap_or(start);
    [
        rows.range((Some(start), 0)..(Some(pivot), 0)).next_back(),
        (start <= end)
            .then(|| {
                rows.range((Some(pivot), 0)..=(Some(end), usize::MAX))
                    .next()
            })
            .flatten(),
        rows.first().filter(|(time, _)| time.is_none()),
    ]
    .into_iter()
    .flatten()
}

pub(super) fn correlate_page_and_cdp_events(payload: &Value) -> Value {
    use CorrelationBasis::{Identifier, ScriptFilename, ScriptLocation, Timestamp};

    let cdp = payload["_async_cdp_segments"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    let default_nav_id = payload["nav_id"]
        .as_str()
        .filter(|id| !id.is_empty())
        .or_else(|| {
            let mut nav_ids = cdp
                .iter()
                .filter_map(|row| row["nav_id"].as_str().filter(|id| !id.is_empty()));
            let first = nav_ids.next()?;
            nav_ids.all(|id| id == first).then_some(first)
        });
    let mut seen = HashSet::new();
    let page: Vec<_> = [
        "/_async_page_events",
        "/_async_lifecycle_events",
        "/runtime_diagnostics/async_lifecycle/events",
        "/media_pipeline/events",
        "/scriptlet_trace/events",
        "/scriptlet_trace",
    ]
    .into_iter()
    .filter_map(|path| payload.pointer(path).and_then(Value::as_array))
    .flatten()
    .filter(|row| row.is_object())
    .map(|row| {
        let nav = row["nav_id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .or(default_nav_id);
        (row, nav)
    })
    .filter(|(row, nav)| {
        row["event_id"]
            .as_str()
            .is_none_or(|id| seen.insert((*nav, row["media_session_id"].as_str(), id)))
    })
    .collect();
    let stacks: HashMap<_, _> = pooled_stacks(payload)
        .filter_map(|entry| Some((entry["stack_hash"].as_str()?, entry["frames"].as_array()?)))
        .collect();
    let skew = payload["clock_skew_ms"].as_i64();
    let provenance = script_provenance_index(payload);
    let mut session_windows = HashMap::new();
    for &(row, _) in &page {
        if let (Some(session), Some(epoch)) = (row["media_session_id"].as_str(), event_epoch(row)) {
            let (start, end) = session_windows.entry(session).or_insert((epoch, epoch));
            *start = (*start).min(epoch);
            *end = (*end).max(epoch);
        }
    }
    for row in payload["media_pipeline"]["sessions"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let Some(session) = row["media_session_id"].as_str() else {
            continue;
        };
        let start = zephium_core::time::json_u64_ms(&row["start_epoch_ms"]);
        let end = zephium_core::time::json_u64_ms(&row["end_epoch_ms"]);
        let bounds = session_windows.entry(session).or_insert((0, u64::MAX));
        *bounds = (start.unwrap_or(bounds.0), end.unwrap_or(bounds.1));
    }
    let mut nav_sessions: HashMap<_, HashSet<_>> = HashMap::new();
    let mut filename_navs: HashMap<_, HashSet<_>> = HashMap::new();
    let mut candidates: HashMap<_, BTreeSet<_>> = HashMap::new();
    for (index, row) in cdp.iter().enumerate() {
        if let Some(nav) = row["nav_id"].as_str().filter(|id| !id.is_empty()) {
            let session = row["media_session_id"].as_str();
            nav_sessions.entry(nav).or_default().insert(session);
            for basis in correlation_bases(row, &stacks, None) {
                if matches!(basis, ScriptFilename(..)) {
                    filename_navs.entry(basis).or_default().insert(nav);
                }
                candidates
                    .entry((nav, session, basis))
                    .or_default()
                    .insert((event_epoch(row), index));
            }
        }
    }

    let mut used_page = vec![false; page.len()];

    let mut outside_window = vec![false; page.len()];
    let mut counts = [0; 5];
    let mut max_delta = None;
    let mut links = Vec::new();
    // Reserve stronger evidence across all rows before allowing weaker links.
    for (tier, (certainty, match_basis, window)) in [
        ("confirmed", "event_or_request_id", None),
        ("confirmed", "script_id_line_col", None),
        ("inferred", "script_filename_line", Some(250)),
        (
            "inferred",
            "script_filename_line_cross_nav",
            (nav_sessions.len() > 1).then_some(250),
        ),
        ("temporal_only", "timestamp", Some(50)),
    ]
    .into_iter()
    .enumerate()
    {
        for (page_index, &(row, nav)) in page.iter().enumerate() {
            let Some(nav) = nav else {
                continue;
            };
            if used_page[page_index] {
                continue;
            }
            let session = row["media_session_id"].as_str();
            let epoch =
                event_epoch(row).map(|time| i128::from(time) + i128::from(skew.unwrap_or(0)));
            let sessions = std::iter::once(session).chain(session.map(|_| None));
            let session_bounds = session
                .and_then(|id| session_windows.get(id))
                .filter(|_| epoch.is_some())
                .map(|&(start, end)| {
                    let tolerance = if skew.is_some() { 25 } else { 0 };
                    let shift = |time| {
                        (i128::from(time) + i128::from(skew.unwrap_or(0)))
                            .clamp(0, i128::from(u64::MAX)) as u64
                    };
                    (
                        shift(start).saturating_sub(tolerance),
                        shift(end).saturating_add(tolerance),
                    )
                });
            let mut best = None;
            for basis in
                correlation_bases(row, &stacks, Some(&provenance)).filter(|basis| match basis {
                    Identifier(_) => tier == 0,
                    ScriptLocation(..) => tier == 1,
                    ScriptFilename(..) => tier == 2 || tier == 3,
                    Timestamp => tier == 4,
                })
            {
                let navs = std::iter::once(nav).filter(|_| tier != 3).chain(
                    filename_navs
                        .get(&basis)
                        .into_iter()
                        .flatten()
                        .copied()
                        .filter(|&cdp_nav| tier == 3 && cdp_nav != nav),
                );
                for (cdp_nav, cdp_session) in
                    navs.flat_map(|nav| sessions.clone().map(move |session| (nav, session)))
                {
                    let Some(rows) = candidates
                        .get(&(cdp_nav, cdp_session, basis))
                        .filter(|rows| !rows.is_empty())
                    else {
                        continue;
                    };
                    let bounds = session_bounds
                        .filter(|_| cdp_session.is_none())
                        .unwrap_or((0, u64::MAX));
                    let mut eligible = false;
                    for &(time, index) in nearest_cdp_rows(rows, epoch, bounds) {
                        let delta = epoch.zip(time).map(|(page, cdp)| {
                            page.abs_diff(i128::from(cdp)).min(u128::from(u64::MAX)) as u64
                        });
                        if window.is_some_and(|limit| delta.is_none_or(|delta| delta > limit)) {
                            continue;
                        }
                        eligible = true;
                        let rank = (delta.unwrap_or(u64::MAX), index, delta);
                        best = Some(best.map_or(rank, |previous| rank.min(previous)));
                    }
                    outside_window[page_index] |= !eligible
                        && epoch.is_some()
                        && rows.last().is_some_and(|(time, _)| time.is_some());
                }
            }
            if let Some((_, index, delta)) = best {
                counts[tier] += 1;
                used_page[page_index] = true;
                let cdp_row = &cdp[index];
                let cdp_nav = cdp_row["nav_id"].as_str().expect("indexed CDP navigation");
                let cdp_session = cdp_row["media_session_id"].as_str();
                for basis in correlation_bases(cdp_row, &stacks, None) {
                    if let Some(rows) = candidates.get_mut(&(cdp_nav, cdp_session, basis)) {
                        rows.remove(&(event_epoch(cdp_row), index));
                    }
                }
                max_delta = max_delta.max(delta);
                if links.len() < 256 {
                    let event_id = |event: &Value| {
                        event["event_id"]
                            .as_str()
                            .or_else(|| event["request_id"].as_str())
                            .map(str::to_owned)
                    };
                    links.push(json!({
                        "page_event_id":event_id(row),"cdp_event_id":event_id(&cdp[index]),
                        "certainty":certainty,"match_basis":match_basis,"nav_id":nav,
                        "delta_ms":delta,"media_session_id":session
                    }));
                }
            }
        }
    }
    let mut unmatched_reasons = json!({
        "missing_nav_id":0,"nav_id_mismatch":0,"session_mismatch":0,
        "no_shared_basis":0,"outside_window":0
    });
    for (index, &(row, nav)) in page
        .iter()
        .enumerate()
        .filter(|(index, _)| !used_page[*index])
    {
        let session = row["media_session_id"].as_str();
        let reason = match nav {
            None => "missing_nav_id",
            Some(nav) => match nav_sessions.get(nav) {
                None if !cdp.is_empty() => "nav_id_mismatch",
                Some(sessions) if !sessions.contains(&None) && !sessions.contains(&session) => {
                    "session_mismatch"
                }
                _ if outside_window[index] => "outside_window",
                _ => "no_shared_basis",
            },
        };
        unmatched_reasons[reason] = json!(unmatched_reasons[reason].as_u64().unwrap_or(0) + 1);
    }
    let confirmed = counts[0] + counts[1];
    let inferred = counts[2] + counts[3];
    let matched = confirmed + inferred;
    json!({
        "matched_count":matched,"confirmed_count":confirmed,"inferred_count":inferred,
        "temporal_only_count":counts[4],"unmatched_page_count":page.len()-matched-counts[4],
        "unmatched_cdp_count":cdp.len()-matched-counts[4],"unmatched_reasons":unmatched_reasons,
        "clock_skew_ms":skew,"max_observed_delta_ms":max_delta,"links":links
    })
}

pub(super) fn finalize_status(payload: &mut Value) {
    let correlation = correlate_page_and_cdp_events(payload);
    let completed = payload["ok"] == true
        && payload["runtime_diagnostics"]["async_lifecycle"]["capture_completed"] == true;
    let cdp_dropped = payload["async_causality"]["cdp_segments_dropped"].as_u64();
    let cdp_truncated = payload["async_causality"]["cdp_segments_truncated"].as_bool();
    let frames_complete = payload["async_causality"]["unresolved_stack_continuations"].as_u64()
        == Some(0)
        && payload["async_causality"]["omitted_frame_count"].as_u64() == Some(0)
        && payload["async_causality"]["impl_loss"]["depth_cap_hit"].as_u64() == Some(0);
    let lifecycle = &mut payload["runtime_diagnostics"]["async_lifecycle"];
    let native_cap_dropped = lifecycle["native_cap_dropped"] == true;
    let dropped_events = lifecycle["dropped_events_count"].as_u64();
    let truncated_fields = lifecycle["truncated_fields_count"].as_u64();
    let events_complete = lifecycle["dropped_count"].as_u64() == Some(0)
        && dropped_events == Some(0)
        && cdp_dropped == Some(0)
        && !native_cap_dropped;
    let fields_complete = truncated_fields == Some(0);
    let truncated = lifecycle["truncated"] != false || cdp_truncated != Some(false);
    let lossless = events_complete && fields_complete && frames_complete && !truncated;
    lifecycle["dropped_events_count"] = json!(dropped_events);
    lifecycle["truncated_fields_count"] = json!(truncated_fields);
    lifecycle["capture_completed"] = json!(completed);
    lifecycle["cdp_segments_dropped"] = json!(cdp_dropped);
    lifecycle["cdp_segments_truncated"] = json!(cdp_truncated);
    let set_completeness = |report: &mut Value| {
        report["events_complete"] = json!(events_complete);
        report["fields_complete"] = json!(fields_complete);
        report["frames_complete"] = json!(frames_complete);
        report["lossless"] = json!(lossless);
    };
    set_completeness(lifecycle);
    let evidence = &mut payload["async_causality"];
    evidence["page_cdp_correlation"] = correlation;
    evidence["capture_completed"] = json!(completed);
    evidence["truncated"] = json!(truncated);
    evidence["native_cap_dropped"] = json!(native_cap_dropped);
    set_completeness(evidence);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finalize_status_requires_explicit_zero_loss() {
        let complete = json!({
            "ok":true,
            "runtime_diagnostics":{"async_lifecycle":{
                "capture_completed":true,"dropped_count":0,"dropped_events_count":0,
                "truncated_fields_count":0,"truncated":false
            }},
            "async_causality":{
                "cdp_segments_dropped":0,"cdp_segments_truncated":false,
                "unresolved_stack_continuations":0,"omitted_frame_count":0,
                "impl_loss":{"depth_cap_hit":0}
            }
        });
        let mut payload = complete.clone();
        finalize_status(&mut payload);
        assert_eq!(payload["async_causality"]["lossless"], true);
        for (path, loss, flag) in [
            (
                "/runtime_diagnostics/async_lifecycle/dropped_count",
                Value::Null,
                "events_complete",
            ),
            (
                "/runtime_diagnostics/async_lifecycle/dropped_events_count",
                Value::Null,
                "events_complete",
            ),
            (
                "/runtime_diagnostics/async_lifecycle/truncated_fields_count",
                Value::Null,
                "fields_complete",
            ),
            (
                "/runtime_diagnostics/async_lifecycle/truncated_fields_count",
                json!(1),
                "fields_complete",
            ),
            (
                "/async_causality/cdp_segments_dropped",
                Value::Null,
                "events_complete",
            ),
            (
                "/async_causality/unresolved_stack_continuations",
                json!(1),
                "frames_complete",
            ),
            (
                "/async_causality/omitted_frame_count",
                json!(1),
                "frames_complete",
            ),
        ] {
            let mut payload = complete.clone();
            *payload.pointer_mut(path).unwrap() = loss;
            finalize_status(&mut payload);
            assert_eq!(payload["async_causality"][flag], false, "{path}");
            assert_eq!(payload["async_causality"]["lossless"], false, "{path}");
        }
        for truncated in [json!(true), Value::Null] {
            let mut payload = complete.clone();
            payload["runtime_diagnostics"]["async_lifecycle"]["truncated"] = truncated;
            finalize_status(&mut payload);
            assert_eq!(payload["async_causality"]["lossless"], false);
        }
    }

    #[test]
    fn zeus_developer_async_get_stack_trace_reply_classification() {
        for reply in [
            json!({"stackTrace":{"callFrames":[]}}),
            json!({"result":{"stackTrace":{"callFrames":[]}}}),
        ] {
            assert!(matches!(
                classify_get_stack_trace_reply(Ok((None, reply.to_string()))),
                Ok(stack) if stack == json!({"callFrames":[]})
            ));
        }
        let mut evidence = Evidence::default();
        for (id, reply, expected_retry) in [
            (
                "evicted",
                Ok((
                    None,
                    json!({"error":{"code":-32000,"message":"Stack trace not found"}}).to_string(),
                )),
                false,
            ),
            (
                "unsupported",
                Ok((
                    None,
                    json!({"error":{"code":-32601,"message":"Method not found"}}).to_string(),
                )),
                false,
            ),
            (
                "cross_target",
                Ok((
                    None,
                    json!({"error":{"code":-32000,"message":"Invalid debuggerId"}}).to_string(),
                )),
                false,
            ),
            (
                "transport",
                Err(windows::core::Error::from_hresult(
                    windows::Win32::Foundation::E_FAIL,
                )),
                true,
            ),
        ] {
            let Err((failure, retry)) = classify_get_stack_trace_reply(reply) else {
                panic!("expected failure for {id}");
            };
            assert_eq!(retry, expected_retry);
            evidence.record(&json!({"parentId":{"id":id}}), "nav", 500);
            let pending = evidence.take_pending_continuations().pop().unwrap();
            evidence.apply_resolved_continuation(pending, Err(failure));
        }
        let payload = evidence_payload(evidence);
        assert_eq!(
            payload["async_causality"]["cdp_boundary_limits"]["unresolved_cdp_count"],
            3
        );
        assert_eq!(
            payload["async_causality"]["impl_loss"]["unresolved_impl_count"],
            1
        );
    }

    #[test]
    fn zeus_developer_async_script_parsed_classifies_all_sources_and_preserves_sourcemap() {
        let parse = |params: Value| {
            parse_cdp_script_event(SCRIPT_EVENTS[0], &params, "nav", Some("target"), 42)
                .unwrap()
                .into_value()
        };
        let external = parse(json!({
            "scriptId":"external","url":"https://user:secret@example.com/app.mjs?q=secret#fragment",
            "sourceMapURL":"https://user:secret@example.com/app.map?q=secret#fragment",
            "executionContextId":3,"startLine":0,"startColumn":1,"endLine":2,"endColumn":4,
            "length":17,"hash":"script-hash"
        }));
        assert_eq!(external["script_kind"], "external");
        assert_eq!(external["url"], "https://example.com/app.mjs");
        assert_eq!(external["source_map_url"], "https://example.com/app.map");
        for field in [
            "execution_context_id",
            "target_id",
            "nav_id",
            "start_line",
            "start_column",
            "end_line",
            "end_column",
            "length",
            "hash",
            "lifecycle",
            "collected_epoch_ms",
        ] {
            assert!(!external[field].is_null(), "missing {field}");
        }
        for (params, expected) in [
            (
                json!({"url":"https://example.com/","startLine":2}),
                "inline",
            ),
            (
                json!({"url":"https://example.com/","documentURL":"https://example.com/?page=1"}),
                "inline",
            ),
            (
                json!({"url":"https://example.com/module","documentURL":"https://example.com/"}),
                "external",
            ),
            (json!({"url":"blob:https://example.com/secret"}), "dynamic"),
            (json!({"url":"zeus://internal"}), "zeus_injected"),
            (json!({"source":"__zeusQa()"}), "observer"),
        ] {
            let mut params = params;
            params["scriptId"] = json!("id");
            assert_eq!(parse(params)["script_kind"], expected);
        }
        let eval = parse(json!({
            "scriptId":"generated","url":"","sourceMapURL":"data:application/json;base64,c2VjcmV0",
            "stackTrace":{"callFrames":[{"scriptId":"parent","url":"https://user:secret@example.com/p.js?secret"}]}
        }));
        assert_eq!(eval["script_kind"], "eval");
        assert!(eval["url"].is_null());
        assert_eq!(eval["parent_script_id"], "parent");
        assert_eq!(eval["registration_source"], "https://example.com/p.js");
        assert_eq!(eval["source_map_url"], "inline_data_sourcemap");
        let failed = parse_cdp_script_event(
            SCRIPT_EVENTS[1],
            &json!({"scriptId":"failed","url":"https://example.com/broken.js","sourceMapURL":"../broken.map?q=secret#fragment"}),
            "nav",
            None,
            43,
        ).unwrap().into_value();
        assert_eq!(failed["lifecycle"], "failed_to_parse");
        assert_eq!(failed["source_map_url"], "../broken.map");
        let partial = parse(
            json!({"scriptId":"partial","executionContextId":9,"hash":"partial-hash","startLine":5}),
        );
        assert_eq!(partial["script_kind"], "unknown");
        assert_eq!(partial["script_id"], "partial");
        assert_eq!(partial["execution_context_id"], "9");
        assert_eq!(partial["hash"], "partial-hash");
        assert_eq!(partial["start_line"], 5);
        assert!(partial["unidentified_reason"].is_string());
        assert!(provenance_url("file:///private.map", true).is_none());
    }

    #[test]
    fn script_provenance_deduplicates_per_lifecycle_and_counts_overflow() {
        let mut evidence = Evidence::default();
        let script = |id: usize, nav, lifecycle| ScriptProvenance {
            script_id: Some(id.to_string()),
            nav_id: String::from(nav),
            lifecycle: Some(lifecycle),
            ..ScriptProvenance::default()
        };
        for id in 0..MAX_SCRIPT_PROVENANCE - 2 {
            evidence.record_script_provenance(script(id, "nav", "parsed"));
        }
        evidence.record_script_provenance(script(0, "nav", "failed_to_parse"));
        evidence.record_script_provenance(script(0, "other_nav", "parsed"));
        evidence.record_script_provenance(script(0, "nav", "parsed"));
        evidence.record_script_provenance(script(MAX_SCRIPT_PROVENANCE, "nav", "parsed"));
        assert_eq!(evidence.script_provenance.len(), MAX_SCRIPT_PROVENANCE);
        assert_eq!(
            evidence_payload(evidence)["async_causality"]["script_provenance_dropped"],
            1
        );
    }

    #[test]
    fn page_cdp_matches_all_sources_with_explicit_certainty_and_spa_isolation() {
        let payload = json!({
            "clock_skew_ms": 20,
            "_async_page_events": [
                {"event_id":"temporal","epoch_ms":1000,"nav_id":"nav"},
                {"event_id":"exact","request_id":"shared","nav_id":"nav"},
                {"event_id":"before","request_id":"after","nav_id":"spa","media_session_id":"before","epoch_ms":1000},
                {"event_id":"correct","nav_id":"spa","media_session_id":"after","script_id":"s","line":8,"col":9}
            ],
            "runtime_diagnostics":{"async_lifecycle":{"events":[
                {"event_id":"inferred","nav_id":"nav","epoch_ms":2000,"caller_stack_hash":"stk_test"}
            ]}},
            "caller_stacks":[{"stack_hash":"stk_test","frames":[{"path":"/app/code.js","line":8}]}],
            "media_pipeline":{"events":[
                {"event_id":"media","nav_id":"nav","epoch_ms":3000}
            ]},
            "_async_cdp_segments":[
                {"event_id":"id","request_id":"shared","nav_id":"nav","epoch_ms":1020},
                {"event_id":"time","nav_id":"nav","epoch_ms":1070},
                {"event_id":"file","nav_id":"nav","epoch_ms":2270,"sub_kind":"native_async_stack_segment",
                 "caller_stack":[{"url":"https://example.test/code.js?ignored#fragment","line":7}]},
                {"event_id":"after","nav_id":"spa","media_session_id":"after","epoch_ms":1020},
                {"event_id":"location","nav_id":"spa","media_session_id":"after","script_id":"s","line":8,"col":9},
                {"event_id":"media-time","nav_id":"nav","epoch_ms":3070}
            ]
        });
        let report = correlate_page_and_cdp_events(&payload);
        assert_eq!(report["matched_count"], 3);
        assert_eq!(report["confirmed_count"], 2);
        assert_eq!(report["inferred_count"], 1);
        assert_eq!(report["temporal_only_count"], 2);
        assert_eq!(report["unmatched_page_count"], 1);
        assert_eq!(report["unmatched_cdp_count"], 1);
        assert_eq!(report["clock_skew_ms"], 20);
        assert_eq!(report["max_observed_delta_ms"], 250);
        let links = report["links"].as_array().unwrap();
        assert_eq!(links[0]["cdp_event_id"], "id");
        assert_eq!(links[1]["media_session_id"], "after");
        assert_eq!(links[2]["certainty"], "inferred");
        assert_eq!(links[3]["certainty"], "temporal_only");
        assert_eq!(links[3]["cdp_event_id"], "time");
    }

    #[test]
    fn page_cdp_resolves_pooled_v8_locations_and_fences_media_sessions() {
        let mut payload = json!({
            "media_pipeline": {
                "events":[{"event_id":"media","nav_id":"page","media_session_id":"s1",
                           "epoch_ms":1000,"caller_stack_hash":"stack"}],
                "sessions":[{"media_session_id":"s1","start_epoch_ms":990,"end_epoch_ms":1020}]
            },
            "runtime_diagnostics":{"async_lifecycle":{"caller_stacks":[
                {"stack_hash":"stack","frames":[
                    {"url":"https://example.test/player.js?variant=1","line":8,"col":10}
                ]}
            ]}},
            "async_causality":{"script_provenance":[
                {"script_id":"7","url":"https://example.test/player.js#source"}
            ]},
            "_async_cdp_segments":[
                {"event_id":"cdp","nav_id":"page","epoch_ms":1010,
                 "sub_kind":"native_async_stack_segment",
                 "caller_stack":[{"script_id":"7","url":"https://example.test/player.js","line":7,"col":9}]}
            ]
        });
        let report = correlate_page_and_cdp_events(&payload);
        assert_eq!(report["matched_count"], 1);
        assert_eq!(report["confirmed_count"], 1);
        assert_eq!(
            report["unmatched_reasons"],
            json!({
                "missing_nav_id":0,"nav_id_mismatch":0,"session_mismatch":0,
                "no_shared_basis":0,"outside_window":0
            })
        );

        payload["_async_cdp_segments"][0]["epoch_ms"] = json!(1021);
        let report = correlate_page_and_cdp_events(&payload);
        assert_eq!(report["matched_count"], 0);
        assert_eq!(report["unmatched_reasons"]["outside_window"], 1);

        payload["_async_cdp_segments"][0]["epoch_ms"] = json!(1010);
        payload["_async_cdp_segments"][0]["media_session_id"] = json!("s2");
        let report = correlate_page_and_cdp_events(&payload);
        assert_eq!(report["matched_count"], 0);
        assert_eq!(report["temporal_only_count"], 0);
        assert_eq!(report["unmatched_reasons"]["session_mismatch"], 1);

        payload["_async_cdp_segments"][0]["nav_id"] = json!("native");
        let report = correlate_page_and_cdp_events(&payload);
        assert_eq!(report["matched_count"], 0);
        assert_eq!(report["unmatched_reasons"]["nav_id_mismatch"], 1);

        payload["_async_cdp_segments"][0]["media_session_id"] = Value::Null;
        let report = correlate_page_and_cdp_events(&payload);
        assert_eq!(report["matched_count"], 1);
        assert_eq!(report["inferred_count"], 1);
        assert_eq!(
            report["links"][0]["match_basis"],
            "script_filename_line_cross_nav"
        );
        assert_eq!(report["links"][0]["certainty"], "inferred");
    }

    #[test]
    fn page_cdp_backfills_lifecycle_navigation_when_resolvable() {
        let mut payload = json!({
            "nav_id":"nav1",
            "_async_lifecycle_events":[
                {"event_id":"shared","page_session_id":"page","spa_nav_seq":1},
                {"event_id":"unmatched","nav_id":"","page_session_id":"page","spa_nav_seq":1}
            ],
            "_async_page_events":[{"event_id":"shared","nav_id":"nav1"}],
            "_async_cdp_segments":[
                {"event_id":"shared","nav_id":"nav1"},
                {"event_id":"other","nav_id":"nav2"}
            ]
        });
        let report = correlate_page_and_cdp_events(&payload);
        assert_eq!(report["links"][0]["nav_id"], "nav1");
        assert_eq!(report["matched_count"], 1);
        assert_eq!(report["unmatched_page_count"], 1);
        assert_eq!(report["unmatched_reasons"]["missing_nav_id"], 0);
        assert_eq!(report["unmatched_reasons"]["no_shared_basis"], 1);

        payload["nav_id"] = json!("");
        let report = correlate_page_and_cdp_events(&payload);
        assert_eq!(report["unmatched_reasons"]["missing_nav_id"], 2);

        payload["_async_page_events"] = json!([]);
        payload["_async_cdp_segments"][1]["nav_id"] = json!("nav1");
        let report = correlate_page_and_cdp_events(&payload);
        assert_eq!(report["matched_count"], 1);
        assert_eq!(report["unmatched_page_count"], 1);
        assert_eq!(report["unmatched_reasons"]["missing_nav_id"], 0);

        payload["_async_cdp_segments"] = json!([{"nav_id":""}, {}]);
        let report = correlate_page_and_cdp_events(&payload);
        assert_eq!(report["matched_count"], 0);
        assert_eq!(report["unmatched_reasons"]["missing_nav_id"], 2);
    }

    #[test]
    fn page_cdp_caps_links_without_capping_counts_or_counting_mirrors() {
        let rows: Vec<_> = (0..257)
            .map(|id| json!({"nav_id":"nav","event_id":id.to_string()}))
            .collect();
        let report = correlate_page_and_cdp_events(&json!({
            "_async_page_events":rows,
            "_async_lifecycle_events":rows,
            "_async_cdp_segments":rows
        }));
        assert_eq!(report["confirmed_count"], 257);
        assert_eq!(report["unmatched_page_count"], 0);
        assert_eq!(report["clock_skew_ms"], Value::Null);
        assert_eq!(report["max_observed_delta_ms"], Value::Null);
        assert_eq!(report["links"].as_array().unwrap().len(), 256);
    }

    #[test]
    fn zeus_developer_async_script_provenance_and_page_cdp_correlation() {
        let mut evidence = Evidence::default();
        for _ in 0..2 {
            evidence.record_script_provenance(ScriptProvenance {
                script_id: Some("script".into()),
                name: "observer".into(),
                sha256_prefix: "0123456789abcdef".into(),
                registration_source: "Runtime.evaluate".into(),
                execution_context_id: Some("context".into()),
                nav_id: "nav".into(),
                line: Some(0),
                col: Some(1),
                ..ScriptProvenance::default()
            });
        }
        let mut payload = evidence_payload(evidence);
        let location = |nav, epoch| json!({"nav_id":nav,"epoch_ms":epoch,"script_id":"script","line":0,"col":1});
        payload["runtime_diagnostics"]["async_lifecycle"]["events"] = json!([
            location("nav", 1000),
            location("other_nav", 1000),
            location("nav", 2000),
            {"nav_id":"nav","epoch_ms":1000,"event_id":"request"}
        ]);
        payload["_async_cdp_segments"] = json!([
            {"nav_id":"nav","collected_epoch_ms":1250,"caller_stack":[{"script_id":"script","line":0,"col":1}]},
            location("nav", 2251),
            {"nav_id":"nav","collected_epoch_ms":1100,"request_id":"request"}
        ]);
        finalize_status(&mut payload);
        let correlation = &payload["async_causality"]["page_cdp_correlation"];
        assert_eq!(correlation["confirmed_count"], 3);
        assert_eq!(correlation["unmatched_page_count"], 1);
        assert_eq!(correlation["unmatched_cdp_count"], 0);
        assert_eq!(correlation["max_observed_delta_ms"], 251);
        assert_eq!(
            payload["async_causality"]["script_provenance"],
            json!([{
                "script_id":"script","name":"observer","sha256_prefix":"0123456789abcdef",
                "registration_source":"Runtime.evaluate","execution_context_id":"context",
                "nav_id":"nav","line":0,"col":1
            }])
        );
    }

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
        assert_eq!(disabled["retry_attempted"], false);
        assert_eq!(disabled["recovered"], false);

        let unsupported = windows::Win32::Foundation::E_NOTIMPL;
        let transport =
            command_result(ENABLE, Err(windows::core::Error::from_hresult(unsupported)))
                .unwrap_err();
        assert_eq!(transport["init_phase"], "debugger_enable");
        assert!(transport["cdp_error_code"].is_null());
        assert_eq!(transport["hresult_or_transport_error"], unsupported.0);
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
                "max_batch_size":DRAIN_ROWS,"drain_batches_count":next / DRAIN_ROWS,"events":events,
                "dropped_events_count":0,"truncated_fields_count":0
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
    fn zeus_developer_async_evidence_captures_deep_chain_without_frame_truncation() {
        let frames: Vec<_> = (0..6)
            .map(|i| {
                json!({
                    "lineNumber":i,"columnNumber":i + 1,"scriptId":"script",
                    "functionName":format!("frame_{i}"),
                    "url":"https://user:password@example.test/code.js?secret#fragment"
                })
            })
            .collect();
        let mut stack = json!({"description":"0","callFrames":frames});
        for i in 1..24 {
            stack = json!({"description":i.to_string(),"callFrames":frames,"parent":stack});
        }
        let mut evidence = Evidence::default();
        let context = StackContext {
            target_id: Some("target".into()),
            session_id: Some("session".into()),
            execution_context_id: Some("context".into()),
        };
        evidence.record_with_context(&json!({"parent":stack}), "nav", 500, Some(&context));
        let payload = evidence_payload(evidence);
        let report = &payload["async_causality"];
        assert_eq!(report["omitted_frame_count"], 0);
        assert_eq!(report["impl_loss"]["truncated_frames"], 0);
        assert_eq!(report["cdp_segments_retained"], 24);
        let rows = payload["_async_cdp_segments"].as_array().unwrap();
        assert_eq!(rows.len(), 24);
        for row in rows {
            assert_eq!(row["target_id"], "target");
            assert_eq!(row["session_id"], "session");
            assert_eq!(row["execution_context_id"], "context");
            assert_eq!(row["script_id"], "script");
            let frames = row["caller_stack"].as_array().unwrap();
            assert_eq!(frames.len(), 6);
            for (i, frame) in frames.iter().enumerate() {
                assert_eq!(
                    *frame,
                    json!({
                        "line":i,"col":i + 1,"script_id":"script",
                        "function_name":format!("frame_{i}"),"url":"https://example.test/code.js"
                    })
                );
            }
        }
    }

    #[test]
    fn zeus_developer_async_evidence_resolves_parent_id_continuations_recursively() {
        let mut evidence = Evidence::default();
        let child = evidence.record(&json!({
            "parent":{"description":"child","parentId":{"id":"first","debuggerId":"debugger"}}
        }), "nav", 500).unwrap();
        let first = evidence.take_pending_continuations().pop().unwrap();
        assert_eq!(first.stack_trace_id, "first");
        assert_eq!(first.child_event_id.as_deref(), Some(child.as_str()));
        evidence.apply_resolved_continuation(
            first,
            Ok(json!({
                "description":"middle","parentId":{"id":"second","debuggerId":"debugger"}
            })),
        );
        let second = evidence.take_pending_continuations().pop().unwrap();
        assert_eq!(second.stack_trace_id, "second");
        evidence.apply_resolved_continuation(second, Ok(json!({"description":"ancestor"})));
        assert!(evidence.take_pending_continuations().is_empty());
        let payload = evidence_payload(evidence);
        let rows = payload["_async_cdp_segments"].as_array().unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0]["event_id"], child);
        assert_eq!(rows[0]["parent_event_id"], rows[1]["event_id"]);
        assert_eq!(rows[1]["parent_event_id"], rows[2]["event_id"]);
        assert_eq!(rows[0]["causal_certainty"], "confirmed");
        let report = &payload["async_causality"];
        assert_eq!(report["unresolved_references"], json!([]));
        assert_eq!(report["unresolved_stack_continuations"], 0);
    }

    #[test]
    fn zeus_developer_async_evidence_separates_impl_loss_and_cdp_boundary_limits() {
        let mut evidence = Evidence::default();
        for id in ["expired", "slow"] {
            evidence.record(
                &json!({"parentId":{"id":id,"debuggerId":"debugger"}}),
                "nav",
                500,
            );
        }
        for mut pending in evidence.take_pending_continuations() {
            pending.attempts = 1;
            let error = if pending.stack_trace_id == "expired" {
                ContinuationFailure::CdpEvictedOrUnavailable("evicted".into())
            } else {
                ContinuationFailure::Timeout("timeout".into())
            };
            evidence.apply_resolved_continuation(pending, Err(error));
        }
        let payload = evidence_payload(evidence);
        let report = &payload["async_causality"];
        assert_eq!(report["impl_loss"]["unresolved_impl_count"], 1);
        assert_eq!(report["cdp_boundary_limits"]["unresolved_cdp_count"], 1);
        assert_eq!(report["unresolved_stack_continuations"], 2);
        let references = report["unresolved_references"].as_array().unwrap();
        assert_eq!(references.len(), 2);
        for (reference, (id, reason, category)) in references.iter().zip([
            ("expired", "evicted", "cdp_boundary_limit"),
            ("slow", "timeout", "impl_loss"),
        ]) {
            assert_eq!(
                *reference,
                json!({
                    "kind":"cdp_async_stack_continuation","reference_id":id,"debugger_id":"debugger",
                    "child_event_id":null,"nav_id":"nav","target_id":null,"session_id":null,
                    "execution_context_id":null,"attempts":1,"reason":reason,"category":category
                })
            );
        }
    }

    fn evidence_payload(evidence: Evidence) -> Value {
        let mut payload = json!({});
        evidence.attach(
            ZeusAsyncCapture {
                enabled: true,
                ..Default::default()
            },
            &mut payload,
        );
        payload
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
