//! Bounded, header-free CDP network metadata shared by live and reload sampling.
use super::super::content_filter::AdblockViewScope;
use super::super::zeus_developer_telemetry::{
    classification_field, classify_diagnostic_query, diagnostic_method, diagnostic_request_key,
    epoch_ms, include_dropped_epoch, next_event_id, next_nav_id,
};
use super::{CleanupDiagnostics, Receiver, INIT_PROTECT_COUNT};

fn origin_path(raw: &str) -> Option<String> {
    let url = url::Url::parse(raw).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    Some(format!(
        "{}{}",
        url.origin().ascii_serialization(),
        super::super::zeus_developer_telemetry::diagnostic_path(&url)
    ))
}
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::time::Duration;
use webview2_com::DevToolsProtocolEventReceivedEventHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2, ICoreWebView2DevToolsProtocolEventReceivedEventArgs,
};
use windows::core::HSTRING;

pub(crate) const MAX_RESPONSES: usize = 512;
pub(crate) const MAX_FAILURES: usize = 256;
const MAX_REQUESTS: usize = 512;
const MAX_INITIATOR_FRAMES: usize = 5;
const MAX_INITIATOR_FUNCTION_CHARS: usize = 64;
const MAX_RETRY_ATTEMPTS: usize = 512;
const MAX_RETRY_ENDPOINTS: usize = 16;

pub(super) const REQUEST: &str = "Network.requestWillBeSent";
pub(super) const RESPONSE: &str = "Network.responseReceived";
pub(super) const FAILED: &str = "Network.loadingFailed";
pub(super) const FINISHED: &str = "Network.loadingFinished";

pub(super) fn event(
    args: Option<ICoreWebView2DevToolsProtocolEventReceivedEventArgs>,
) -> Option<Value> {
    let mut source = windows_core::PWSTR::null();
    let result = unsafe { args?.ParameterObjectAsJson(&mut source) };
    let raw = super::super::take_pwstr_bounded(source, 256 * 1024, 256 * 1024);
    result.ok()?;
    serde_json::from_str(&raw?).ok()
}

pub(super) fn listen(
    core: &ICoreWebView2,
    name: &'static str,
    cleanup: &CleanupDiagnostics,
    handler: impl Fn(Option<ICoreWebView2DevToolsProtocolEventReceivedEventArgs>) + 'static,
) -> Option<Receiver> {
    let receiver = unsafe { core.GetDevToolsProtocolEventReceiver(&HSTRING::from(name)) }.ok()?;
    let callback = DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
        handler(args);
        Ok(())
    }));
    let mut token = 0;
    unsafe { receiver.add_DevToolsProtocolEventReceived(&callback, &mut token) }.ok()?;
    Some(Receiver::new(receiver, token, cleanup))
}

#[derive(Default)]
pub(super) struct Trace {
    pub(super) async_evidence: super::async_trace::Evidence,
    async_frame: Option<(String, String, bool)>,
    requests: HashMap<String, Request>,
    order: VecDeque<String>,
    responses: Vec<Response>,
    failures: Vec<Value>,
    scope: Option<AdblockViewScope>,
    nav_id: String,
    pub(super) overhead: Duration,
    clock_origin_epoch_ms: Option<u64>,
    cdp_anchor: Option<(f64, u64)>,
    dropped_requests: usize,
    truncated_initiator_stacks: usize,
    dropped_responses: usize,
    dropped_responses_range: Value,
    dropped_failures: usize,
    responses_without_request: usize,
    failures_without_request: usize,
    timestamp_clamped_count: usize,
    retry_attempts: Vec<RetryAttempt>,
    dropped_retry_attempts: usize,
}

struct RetryAttempt {
    method: &'static str,
    url: String,
    started_epoch_ms: u64,
    failed: bool,
}

struct Request {
    url: Option<String>,
    request_key: Option<u64>,
    method: Option<&'static str>,
    redirect_from: Option<String>,
    query_class: Option<Value>,
    started_epoch_ms: u64,
    initiator_type: &'static str,
    initiator_url: Option<String>,
    initiator_stack: Vec<Value>,
    async_parent: Option<String>,
    request_timestamp_ms: Option<f64>,
    request_started_epoch_ms: Option<f64>,
    retry_attempt: Option<usize>,
}

#[derive(Clone, Copy)]
pub(super) struct BodyTiming {
    pub request_started_epoch_ms: Option<f64>,
    pub response_epoch_ms: u64,
    request_clock: Option<(f64, u64)>,
}

struct Response {
    priority: u8,
    elapsed: f64,
    row: Value,
    // Prefer ResourceTiming.requestTime over the renderer timestamp for loadingFinished.
    request_clock: Option<(f64, u64)>,
}

fn cdp_epoch(timestamp_ms: f64, (anchor_ms, epoch_ms): (f64, u64)) -> u64 {
    let delta = timestamp_ms - anchor_ms;
    if delta < 0.0 {
        epoch_ms.saturating_sub((-delta).round() as u64)
    } else {
        epoch_ms.saturating_add(delta.round() as u64)
    }
}

fn phase(timing: &Value, start: &str, end: &str) -> Option<f64> {
    let start = timing[start].as_f64().filter(|n| *n >= 0.0)?;
    let end = timing[end].as_f64().filter(|n| *n >= start)?;
    Some(end - start)
}

fn label(value: &Value) -> Option<&str> {
    value.as_str().filter(|s| {
        !s.is_empty()
            && s.len() <= 80
            && s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"/.-_:+".contains(&c))
    })
}

fn error_code(value: &Value) -> Option<&str> {
    value.as_str().filter(|s| {
        s.strip_prefix("net::ERR_").is_some_and(|code| {
            !code.is_empty()
                && code.len() <= 64
                && code
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        })
    })
}

fn failure_source(matched: bool, detail: &Value) -> &'static str {
    let error = error_code(&detail["errorText"]).unwrap_or_default();
    if matched {
        "zeus_adblock"
    } else if detail["canceled"].as_bool() == Some(true) {
        "js_canceled"
    } else if error.contains("TIMED_OUT") {
        "timeout"
    } else if matches!(
        error,
        "net::ERR_INTERNET_DISCONNECTED" | "net::ERR_NAME_NOT_RESOLVED"
    ) || error.starts_with("net::ERR_CONNECTION_")
    {
        "network_error"
    } else if detail["blockedReason"]
        .as_str()
        .is_some_and(|reason| !reason.is_empty())
    {
        "webview2_internal"
    } else {
        "unknown"
    }
}

fn response_origin(synthetic: bool, response: &Value) -> &'static str {
    if synthetic {
        "zeus_synthetic"
    } else if response["fromServiceWorker"].as_bool() == Some(true) {
        "service_worker"
    } else if response["fromDiskCache"].as_bool() == Some(true) {
        "cache"
    } else if response["status"]
        .as_u64()
        .is_some_and(|status| status >= 100)
    {
        "server"
    } else {
        "unknown"
    }
}

fn wall_time(item: &Value) -> Option<u64> {
    wall_time_precise(item).map(|epoch| epoch.round() as u64)
}

fn wall_time_precise(item: &Value) -> Option<f64> {
    let epoch = item["wallTime"].as_f64()? * 1000.0;
    (1.0..=(1u64 << 53) as f64)
        .contains(&epoch)
        .then_some(epoch)
}

fn monotonic_timestamp_ms(item: &Value) -> Option<f64> {
    let ms = item["timestamp"].as_f64()? * 1000.0;
    (ms.is_finite() && ms >= 0.0).then_some(ms)
}

fn event_epoch(
    request_clock: Option<(f64, u64)>,
    cdp_anchor: Option<(f64, u64)>,
    timestamp_ms: Option<f64>,
    fallback: u64,
    floor: u64,
    floor_reason: &'static str,
) -> (u64, Option<(u64, &'static str)>) {
    let anchored = timestamp_ms
        .zip(request_clock.or(cdp_anchor))
        .map(|(timestamp, clock)| cdp_epoch(timestamp, clock));
    let raw = anchored.unwrap_or(fallback);
    let before_start = timestamp_ms
        .zip(request_clock)
        .filter(|(timestamp, (start, _))| timestamp < start);
    let epoch = before_start.map_or(raw, |(_, (_, start))| start);
    let adjustment = if epoch < floor {
        Some((
            raw,
            if anchored.is_some() {
                floor_reason
            } else {
                "fallback_wall_clock_skew"
            },
        ))
    } else if before_start.is_some() {
        Some((raw, "clamped_to_started"))
    } else {
        None
    };
    (epoch.max(floor), adjustment)
}

fn set_timestamp_adjustment(
    row: &mut Value,
    field: &'static str,
    epoch: u64,
    adjustment: Option<(u64, &'static str)>,
) {
    let Some(object) = row.as_object_mut() else {
        return;
    };
    if let Some(rows) = object
        .get_mut("timestamp_adjustments")
        .and_then(Value::as_array_mut)
    {
        rows.retain(|item| item["field"] != field);
        if rows.is_empty() {
            object.remove("timestamp_adjustments");
        }
    }
    if let Some((raw, reason)) = adjustment {
        let item = json!({
            "field":field, "raw_epoch_ms":raw, "clamped_epoch_ms":epoch, "reason":reason
        });
        if let Some(rows) = object
            .get_mut("timestamp_adjustments")
            .and_then(Value::as_array_mut)
        {
            rows.push(item);
        } else {
            object.insert("timestamp_adjustments".to_owned(), json!([item]));
        }
    }
}

pub(super) fn encoded_data_length(item: &Value) -> Option<u64> {
    let length = &item["encodedDataLength"];
    length.as_u64().or_else(|| {
        length
            .as_f64()
            .filter(|n| (0.0..=9_007_199_254_740_991.0).contains(n) && n.fract() == 0.0)
            .map(|n| n as u64)
    })
}

pub(super) fn request_id(item: &Value) -> Option<&str> {
    item["requestId"].as_str().filter(|id| {
        !id.is_empty()
            && id.len() <= 128
            && id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b".-_:".contains(&byte))
    })
}

fn initiator_stack(item: &Value) -> (Vec<Value>, bool) {
    let stack = &item["initiator"]["stack"];
    let mut truncated = !stack["parent"].is_null() || !stack["parentId"].is_null();
    let frames = stack["callFrames"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    truncated |= frames.len() > MAX_INITIATOR_FRAMES;
    let rows = frames
        .iter()
        .take(MAX_INITIATOR_FRAMES)
        .filter_map(|frame| {
            if !frame.is_object() {
                truncated = true;
                return None;
            }
            let mut row = json!({
                "url": frame["url"].as_str().and_then(origin_path),
                "line": frame["lineNumber"].as_u64(),
                "col": frame["columnNumber"].as_u64(),
            });
            if let Some(name) = frame["functionName"]
                .as_str()
                .filter(|name| !name.is_empty())
            {
                row["fn"] = if super::body_store::text_has_credentials(name) {
                    json!("[redacted]")
                } else {
                    let mut chars = name.chars();
                    let prefix: String =
                        chars.by_ref().take(MAX_INITIATOR_FUNCTION_CHARS).collect();
                    truncated |= chars.next().is_some();
                    json!(prefix)
                };
            }
            Some(row)
        })
        .collect();
    (rows, truncated)
}

fn attach_stack(row: &mut Value, request: Option<&Request>) {
    if let Some(parent) = request.and_then(|entry| entry.async_parent.as_deref()) {
        row["parent_event_id"] = json!(parent);
        row["causal_certainty"] = json!("confirmed");
        row["async_stack_source"] = json!("cdp_native");
    }
    if let Some(entry) = request.filter(|entry| !entry.initiator_stack.is_empty()) {
        row["initiator_stack"] = json!(entry.initiator_stack);
    }
}

impl Trace {
    pub(super) fn async_setup(
        &mut self,
        enabled: bool,
        (status, diagnostics): (&'static str, Vec<Value>),
        (frame, loader): (String, String),
        reload: bool,
    ) {
        self.async_evidence.depth_enabled = enabled;
        self.async_evidence.setup_status = Some(status);
        self.async_evidence.initialization_diagnostics = diagnostics;
        self.async_frame = enabled.then_some((frame, loader, reload));
    }

    pub(super) fn for_scope(scope: AdblockViewScope) -> Self {
        Self {
            scope: Some(scope),
            nav_id: next_nav_id(),
            ..Self::default()
        }
    }

    pub(super) fn nav_id(&self) -> &str {
        &self.nav_id
    }

    pub(super) fn body_finish_epoch(&self, item: &Value, timing: BodyTiming) -> u64 {
        event_epoch(
            timing.request_clock,
            self.cdp_anchor,
            monotonic_timestamp_ms(item),
            epoch_ms(),
            timing.response_epoch_ms,
            "clamped_to_response",
        )
        .0
    }

    pub(super) fn request_start(&self, item: &Value) -> Option<f64> {
        self.requests
            .get(request_id(item)?)?
            .request_started_epoch_ms
    }

    pub(super) fn record(
        &mut self,
        method: &str,
        item: &Value,
        reload: bool,
    ) -> Option<BodyTiming> {
        let id = request_id(item)?;
        let received_epoch_ms = epoch_ms();
        let clock_origin = *self
            .clock_origin_epoch_ms
            .get_or_insert_with(|| wall_time(item).unwrap_or(received_epoch_ms));
        let timestamp_ms = monotonic_timestamp_ms(item);
        if method == REQUEST && self.cdp_anchor.is_none() {
            self.cdp_anchor = timestamp_ms.zip(wall_time(item));
        }
        let cdp_anchor = self.cdp_anchor;
        let renderer_clock = |request: Option<&Request>| {
            request.and_then(|entry| {
                entry
                    .request_timestamp_ms
                    .map(|t| (t, entry.started_epoch_ms))
            })
        };
        let row_epoch = |request_clock, floor| {
            event_epoch(
                request_clock,
                cdp_anchor,
                timestamp_ms,
                received_epoch_ms,
                floor,
                "clamped_to_started",
            )
        };
        if method == FAILED
            || (method == RESPONSE
                && item["response"]["status"]
                    .as_u64()
                    .is_some_and(|status| status >= 400))
        {
            if let Some(index) = self
                .requests
                .get(id)
                .and_then(|request| request.retry_attempt)
            {
                self.retry_attempts[index].failed = true;
            }
        }
        let matching_block = |request: Option<&Request>| {
            let entry = request?;
            self.scope
                .as_ref()?
                .matching_block(entry.request_key?, entry.started_epoch_ms)
        };
        match method {
            REQUEST => {
                if !self.requests.contains_key(id) {
                    if self.order.len() >= MAX_REQUESTS {
                        if let Some(old) = self.order.remove(INIT_PROTECT_COUNT) {
                            self.requests.remove(&old);
                            self.dropped_requests += 1;
                        }
                    }
                    self.order.push_back(id.to_owned());
                }
                let source = item
                    .pointer("/initiator/url")
                    .or_else(|| item.pointer("/initiator/stack/callFrames/0/url"));
                let request_url = item.pointer("/request/url").and_then(Value::as_str);
                let parsed = request_url
                    .and_then(|raw| url::Url::parse(raw).ok())
                    .filter(|url| matches!(url.scheme(), "http" | "https"));
                let raw_method = item.pointer("/request/method").and_then(Value::as_str);
                let redirect_from = item
                    .pointer("/redirectResponse/url")
                    .and_then(Value::as_str)
                    .and_then(origin_path);
                let started_epoch_ms = wall_time(item)
                    .or_else(|| {
                        timestamp_ms
                            .zip(cdp_anchor)
                            .map(|(t, clock)| cdp_epoch(t, clock))
                    })
                    .unwrap_or(received_epoch_ms);
                let method = raw_method.and_then(diagnostic_method);
                let retry_attempt =
                    method
                        .zip(request_url.and_then(
                            super::super::zeus_developer_telemetry::diagnostic_origin_path,
                        ))
                        .and_then(|(method, url)| {
                            if self.retry_attempts.len() == MAX_RETRY_ATTEMPTS {
                                self.dropped_retry_attempts += 1;
                                return None;
                            }
                            let index = self.retry_attempts.len();
                            self.retry_attempts.push(RetryAttempt {
                                method,
                                url,
                                started_epoch_ms,
                                failed: false,
                            });
                            Some(index)
                        });
                let async_parent =
                    if self
                        .async_frame
                        .as_ref()
                        .is_some_and(|(frame, loader, reload)| {
                            item["frameId"].as_str() == Some(frame.as_str())
                                && item["loaderId"]
                                    .as_str()
                                    .is_some_and(|id| !id.is_empty() && (id != loader) == *reload)
                        })
                    {
                        let initiator = &item["initiator"];
                        let id = |key: &str| {
                            [initiator, item].into_iter().find_map(|source| {
                                let value = &source[key];
                                value
                                    .as_str()
                                    .filter(|value| !value.is_empty())
                                    .map(str::to_owned)
                                    .or_else(|| {
                                        (key == "executionContextId")
                                            .then(|| value.as_u64().map(|id| id.to_string()))
                                            .flatten()
                                    })
                            })
                        };
                        let context = super::async_trace::StackContext {
                            target_id: id("targetId")
                                .or_else(|| id("frameId"))
                                .or_else(|| id("loaderId")),
                            session_id: id("sessionId")
                                .filter(|id| super::cdp_session_id_allowed(id)),
                            execution_context_id: id("executionContextId"),
                        };
                        self.async_evidence.record_with_context(
                            &initiator["stack"],
                            &self.nav_id,
                            received_epoch_ms,
                            Some(&context),
                        )
                    } else {
                        None
                    };
                let (initiator_stack, stack_truncated) = initiator_stack(item);
                self.truncated_initiator_stacks += usize::from(stack_truncated);
                self.requests.insert(
                    id.to_owned(),
                    Request {
                        url: request_url.and_then(origin_path),
                        request_key: parsed
                            .as_ref()
                            .zip(raw_method)
                            .map(|(url, method)| diagnostic_request_key(url, method)),
                        method,
                        redirect_from,
                        query_class: parsed.as_ref().map(classify_diagnostic_query),
                        started_epoch_ms,
                        initiator_type: match item
                            .pointer("/initiator/type")
                            .and_then(Value::as_str)
                        {
                            Some("script") => "script",
                            Some("parser") => "parser",
                            _ => "other",
                        },
                        initiator_url: source.and_then(Value::as_str).and_then(origin_path),
                        initiator_stack,
                        async_parent,
                        request_timestamp_ms: timestamp_ms,
                        request_started_epoch_ms: wall_time_precise(item),
                        retry_attempt,
                    },
                );
            }
            RESPONSE => {
                let response = &item["response"];
                let raw_url = response["url"].as_str()?;
                let url = origin_path(raw_url)?;
                let timing = &response["timing"];
                let request = self.requests.get(id);
                self.responses_without_request += usize::from(request.is_none());
                let status = response["status"].as_u64();
                let timing_request_time_ms = timing["requestTime"]
                    .as_f64()
                    .map(|seconds| seconds * 1000.0)
                    .filter(|ms| ms.is_finite() && *ms > 0.0);
                let headers_ms = ["receiveHeadersEnd", "receiveHeadersStart", "sendEnd"]
                    .into_iter()
                    .find_map(|name| {
                        timing[name]
                            .as_f64()
                            .filter(|ms| ms.is_finite() && *ms >= 0.0)
                    });
                let timing_start = timing_request_time_ms
                    .zip(cdp_anchor)
                    .map(|(t, clock)| cdp_epoch(t, clock));
                let started_epoch_ms = request
                    .map(|entry| entry.started_epoch_ms)
                    .or(timing_start)
                    .unwrap_or_else(|| row_epoch(None, 0).0);
                let service_clock = timing_request_time_ms
                    .filter(|_| request.is_some() || timing_start.is_some())
                    .map(|t| (t, started_epoch_ms));
                let request_clock = service_clock.or_else(|| renderer_clock(request));
                let (epoch, adjustment) = match headers_ms {
                    Some(ms) if request.is_some() || timing_start.is_some() => {
                        (started_epoch_ms.saturating_add(ms.round() as u64), None)
                    }
                    _ => row_epoch(request_clock, started_epoch_ms),
                };
                let elapsed = epoch.saturating_sub(started_epoch_ms) as f64;
                let priority = if status.is_some_and(|status| status >= 400)
                    || url.ends_with("/youtubei/v1/player")
                    || url.ends_with("/youtubei/v1/next")
                {
                    2
                } else if matches!(
                    item["type"].as_str(),
                    Some("Document" | "Script" | "XHR" | "Fetch" | "Media")
                ) {
                    1
                } else {
                    0
                };
                self.timestamp_clamped_count += usize::from(adjustment.is_some());
                let response_url = url::Url::parse(raw_url).ok();
                let matched = if status == Some(403) {
                    request
                        .filter(|entry| {
                            entry
                                .method
                                .zip(response_url.as_ref())
                                .is_some_and(|(method, url)| {
                                    Some(diagnostic_request_key(url, method)) == entry.request_key
                                })
                        })
                        .and_then(|entry| matching_block(Some(entry)))
                } else {
                    None
                };
                let origin = response_origin(matched.is_some(), response);
                let response_query = response_url.as_ref().map(classify_diagnostic_query);
                let query = response_query.as_ref();
                let mut row = json!({
                    "event_id":next_event_id(),"nav_id":self.nav_id,"request_id":id,
                    "method":request.and_then(|entry| entry.method),
                    "redirect_from":request.and_then(|entry| entry.redirect_from.as_deref()),
                    "epoch_ms":epoch,"t_ms":epoch.saturating_sub(clock_origin),
                    "started_epoch_ms":started_epoch_ms,
                    "request_started_epoch_ms":self.request_start(item),
                    "response_epoch_ms":epoch,
                    "clock_origin_epoch_ms":clock_origin,
                    "query_class":query,"media_role":classification_field(query, "media_role", "unknown"),
                    "classification_status":classification_field(query, "classification_status", "undetermined"),
                    "confidence":classification_field(query, "confidence", "low"),
                    "response_origin":origin,
                    "failure_source": match origin {
                        "zeus_synthetic" => Some("zeus_adblock"),
                        "server" if status.is_some_and(|status| status >= 400) => Some("server_http_error"),
                        _ => None,
                    },
                    "matched_adblock_seq_id":matched.as_ref().map(|entry| entry.0),
                    "matched_adblock_rule":matched.as_ref().and_then(|entry| entry.1.as_deref()),
                    "matched_adblock_source":matched.as_ref().and_then(|entry| entry.2.as_deref()),
                    "url":url,"status":status,"mime_type":label(&response["mimeType"]),
                    "protocol":label(&response["protocol"]),
                    "from_disk_cache":response["fromDiskCache"].as_bool(),
                    "from_service_worker":response["fromServiceWorker"].as_bool(),
                    "initiator_type":request.map_or("other", |entry| entry.initiator_type),
                    "initiator_url":request.and_then(|entry| entry.initiator_url.as_deref()),
                    "timing":{
                        "dns_ms":phase(timing,"dnsStart","dnsEnd"),
                        "connect_ms":phase(timing,"connectStart","connectEnd"),
                        "ssl_ms":phase(timing,"sslStart","sslEnd"),
                        "send_ms":phase(timing,"sendStart","sendEnd"),
                        "ttfb_ms":phase(timing,"sendEnd","receiveHeadersStart"),
                    }
                });
                set_timestamp_adjustment(&mut row, "response_epoch_ms", epoch, adjustment);
                attach_stack(&mut row, request);
                let response = Response {
                    priority,
                    elapsed,
                    row,
                    request_clock,
                };
                if self.responses.len() < MAX_RESPONSES {
                    self.responses.push(response);
                } else {
                    let replace = reload
                        .then(|| {
                            self.responses.iter().enumerate().min_by(|(_, a), (_, b)| {
                                a.priority
                                    .cmp(&b.priority)
                                    .then(a.elapsed.total_cmp(&b.elapsed))
                            })
                        })
                        .flatten()
                        .filter(|(_, worst)| (priority, elapsed) > (worst.priority, worst.elapsed))
                        .map(|(index, _)| index);
                    let dropped = if let Some(index) = replace {
                        let dropped = self.responses.remove(index);
                        self.responses.push(response);
                        dropped
                    } else {
                        response
                    };
                    self.dropped_responses += 1;
                    if let Some(epoch) = dropped.row["response_epoch_ms"].as_u64() {
                        include_dropped_epoch(&mut self.dropped_responses_range, epoch);
                    }
                }
                return Some(BodyTiming {
                    request_started_epoch_ms: self.request_start(item),
                    response_epoch_ms: epoch,
                    request_clock,
                });
            }
            FAILED if self.failures.len() < MAX_FAILURES => {
                let request = self.requests.get(id);
                self.failures_without_request += usize::from(request.is_none());
                let (epoch, adjustment) = row_epoch(
                    renderer_clock(request),
                    request.map_or(0, |entry| entry.started_epoch_ms),
                );
                self.timestamp_clamped_count += usize::from(adjustment.is_some());
                let matched = matching_block(request);
                let query = request.and_then(|entry| entry.query_class.as_ref());
                let mut row = json!({
                    "event_id":next_event_id(),"nav_id":self.nav_id,"request_id":id,
                    "method":request.and_then(|entry| entry.method),
                    "redirect_from":request.and_then(|entry| entry.redirect_from.as_deref()),
                    "epoch_ms":epoch,"t_ms":epoch.saturating_sub(clock_origin),
                    "clock_origin_epoch_ms":clock_origin,
                    "query_class":query,"media_role":classification_field(query, "media_role", "unknown"),
                    "classification_status":classification_field(query, "classification_status", "undetermined"),
                    "confidence":classification_field(query, "confidence", "low"),
                    "failure_source":failure_source(matched.is_some(), item),
                    "request_started_epoch_ms":self.request_start(item),
                    "matched_adblock_seq_id":matched.as_ref().map(|entry| entry.0),
                    "matched_adblock_rule":matched.as_ref().and_then(|entry| entry.1.as_deref()),
                    "matched_adblock_source":matched.as_ref().and_then(|entry| entry.2.as_deref()),
                    "url":request.and_then(|entry| entry.url.as_deref()),
                    "error_text":error_code(&item["errorText"]),
                    "canceled":item["canceled"].as_bool().unwrap_or(false),
                    "blocked_reason":label(&item["blockedReason"]),
                    "resource_type":label(&item["type"])
                });
                attach_stack(&mut row, request);
                self.failures.push(row);
            }
            FAILED => self.dropped_failures += 1,
            _ => {}
        }
        None
    }

    pub(super) fn finish_request(&mut self, item: &Value) {
        let Some(id) = request_id(item) else {
            return;
        };
        let request = self.requests.get(id);
        let Some(response) = self.responses.iter_mut().rev().find(|response| {
            response.row["request_id"] == id
                && request.is_none_or(|request| {
                    response.row["started_epoch_ms"] == request.started_epoch_ms
                })
        }) else {
            return;
        };
        let row = &mut response.row;
        let floor = row["response_epoch_ms"].as_u64().unwrap_or_default();
        let (epoch, adjustment) = event_epoch(
            response.request_clock,
            self.cdp_anchor,
            monotonic_timestamp_ms(item),
            epoch_ms(),
            floor,
            "clamped_to_response",
        );
        self.timestamp_clamped_count += usize::from(adjustment.is_some());
        set_timestamp_adjustment(row, "finished_epoch_ms", epoch, adjustment);
        row["finished_epoch_ms"] = json!(epoch);
        row["encoded_data_length"] = json!(encoded_data_length(item));
    }

    pub(super) fn completeness(&self) -> Value {
        let dropped_events = self.dropped_requests + self.dropped_responses + self.dropped_failures;
        json!({
            "dropped_events_count": dropped_events,
            "truncated_fields_count": self.truncated_initiator_stacks,
            "omitted_fields": if self.truncated_initiator_stacks > 0 { &["initiator_stack"][..] } else { &[] },
            "init_events_preserved": self.order.len().min(INIT_PROTECT_COUNT),
            "recorded_counts": {
                "responses": self.responses.len(),
                "failures": self.failures.len(),
            },
            "dropped_requests": self.dropped_requests,
            "dropped_responses": self.dropped_responses,
            "dropped_responses_range": self.dropped_responses_range,
            "dropped_failures": self.dropped_failures,
            "responses_without_request": self.responses_without_request,
            "failures_without_request": self.failures_without_request,
            "timestamp_clamped_count": self.timestamp_clamped_count,
            "dropped_retry_attempts": self.dropped_retry_attempts,
            "truncated": dropped_events + self.dropped_retry_attempts + self.truncated_initiator_stacks > 0,
        })
    }

    pub(super) fn retry_summary(&self) -> Value {
        let mut endpoints: HashMap<_, Vec<&RetryAttempt>> = HashMap::new();
        for attempt in &self.retry_attempts {
            endpoints
                .entry((attempt.method, attempt.url.as_str()))
                .or_default()
                .push(attempt);
        }
        let mut repeated: Vec<_> = endpoints
            .into_iter()
            .filter(|(_, attempts)| attempts.len() >= 2)
            .collect();
        repeated.sort_unstable_by(|(endpoint_a, a), (endpoint_b, b)| {
            b.len()
                .cmp(&a.len())
                .then_with(|| endpoint_a.cmp(endpoint_b))
        });
        Value::Array(
            repeated
                .into_iter()
                .take(MAX_RETRY_ENDPOINTS)
                .map(|((method, url), mut attempts)| {
                    attempts.sort_unstable_by_key(|attempt| attempt.started_epoch_ms);
                    let min_interval_ms = attempts
                        .windows(2)
                        .map(|pair| pair[1].started_epoch_ms - pair[0].started_epoch_ms)
                        .min();
                    json!({
                        "method":method, "url":url, "count":attempts.len(),
                        "failed_count":attempts.iter().filter(|attempt| attempt.failed).count(),
                        "first_epoch_ms":attempts[0].started_epoch_ms,
                        "last_epoch_ms":attempts[attempts.len() - 1].started_epoch_ms,
                        "min_interval_ms":min_interval_ms
                    })
                })
                .collect(),
        )
    }

    pub(super) fn take(&mut self) -> (Vec<Value>, Vec<Value>) {
        let events = std::mem::take(&mut self.responses)
            .into_iter()
            .map(|response| response.row)
            .collect();
        (events, std::mem::take(&mut self.failures))
    }
}

pub(super) fn observer_diagnostics(
    nav_id: &str,
    clock_skew_ms: Option<i64>,
    overhead: Duration,
    network: &Value,
    truncated_bodies: usize,
) -> Value {
    json!({
        "nav_id": nav_id,
        "clock_skew_ms": clock_skew_ms,
        "unavailable_reasons": if clock_skew_ms.is_none() {
            vec!["clock_skew_unavailable"]
        } else {
            Vec::new()
        },
        "observer_overhead_ms": overhead.as_millis() as u64,
        "dropped_events_count": network["dropped_events_count"],
        "truncated_fields_count": network["truncated_fields_count"],
        "omitted_fields": network["omitted_fields"],
        "init_events_preserved": network["init_events_preserved"],
        "dropped_requests": network["dropped_requests"].as_u64().unwrap_or(0),
        "dropped_responses": network["dropped_responses"].as_u64().unwrap_or(0),
        "dropped_responses_range": network["dropped_responses_range"],
        "dropped_failures": network["dropped_failures"].as_u64().unwrap_or(0),
        "timestamp_clamped_count": network["timestamp_clamped_count"].as_u64().unwrap_or(0),
        "truncated_bodies": truncated_bodies,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn response_and_finish_stay_monotonic_under_clock_skew() {
        let mut trace = Trace::default();
        // CDP wall time is ahead of the Rust clock; the response has no monotonic timestamp.
        let start = epoch_ms() + 60_000;
        trace.record(
            REQUEST,
            &json!({
                "requestId":"skew", "wallTime":start as f64 / 1000.0, "timestamp":10.0,
                "request":{"url":"https://example.test/media","method":"GET"}
            }),
            false,
        );
        trace.record(
            RESPONSE,
            &json!({
                "requestId":"skew", "response":{"url":"https://example.test/media","status":200}
            }),
            false,
        );
        trace.finish_request(&json!({"requestId":"skew","timestamp":10.25}));
        assert_eq!(trace.responses[0].row["finished_epoch_ms"], start + 250);
        trace.finish_request(&json!({"requestId":"skew"}));
        assert_eq!(trace.completeness()["timestamp_clamped_count"], 2);
        let (rows, _) = trace.take();
        let row = &rows[0];
        assert_eq!(row["started_epoch_ms"], start);
        assert_eq!(row["response_epoch_ms"], start);
        assert_eq!(row["finished_epoch_ms"], start);
        let adjustments = row["timestamp_adjustments"].as_array().unwrap();
        assert_eq!(adjustments.len(), 2);
        for (adjustment, field) in adjustments
            .iter()
            .zip(["response_epoch_ms", "finished_epoch_ms"])
        {
            assert_eq!(adjustment["field"], field);
            assert!(adjustment["raw_epoch_ms"].as_u64().unwrap() < start);
            assert_eq!(adjustment["clamped_epoch_ms"], start);
            assert_eq!(adjustment["reason"], "fallback_wall_clock_skew");
        }
    }

    #[test]
    fn timestamp_adjustments_preserve_anchored_cdp_epochs() {
        let mut trace = Trace::default();
        let start = 1_700_000_000_000u64;
        for (id, response_timestamp) in [("response_skew", 9.95), ("finish_skew", 10.2)] {
            trace.record(
                REQUEST,
                &json!({
                    "requestId":id,"wallTime":start as f64 / 1000.0,"timestamp":10.0,
                    "request":{"url":"https://example.test/media","method":"GET"}
                }),
                false,
            );
            trace.record(
                RESPONSE,
                &json!({
                    "requestId":id,"timestamp":response_timestamp,
                    "response":{"url":"https://example.test/media","status":200}
                }),
                false,
            );
            trace.finish_request(&json!({"requestId":id,"timestamp":10.1}));
        }
        let (rows, _) = trace.take();
        assert_eq!(
            rows[0]["timestamp_adjustments"],
            json!([{
                "field":"response_epoch_ms","raw_epoch_ms":start - 50,
                "clamped_epoch_ms":start,"reason":"clamped_to_started"
            }])
        );
        assert_eq!(
            rows[1]["timestamp_adjustments"],
            json!([{
                "field":"finished_epoch_ms","raw_epoch_ms":start + 100,
                "clamped_epoch_ms":start + 200,"reason":"clamped_to_response"
            }])
        );
    }

    #[test]
    fn resource_timing_avoids_cross_process_timestamp_clamps() {
        let mut trace = Trace::default();
        let start = 1_700_000_000_000u64;
        trace.record(
            REQUEST,
            &json!({"requestId":"jitter","wallTime":1700000000,"timestamp":10.005}),
            false,
        );
        trace.record(
            RESPONSE,
            &json!({
                "requestId":"jitter","timestamp":10.002,
                "response":{"url":"https://example.test/media","status":200,
                    "timing":{"requestTime":10.0,"receiveHeadersEnd":1.6}}
            }),
            false,
        );
        trace.finish_request(&json!({"requestId":"jitter","timestamp":10.004}));
        assert_eq!(trace.completeness()["timestamp_clamped_count"], 0);
        let (rows, _) = trace.take();
        assert_eq!(rows[0]["started_epoch_ms"], start);
        assert_eq!(rows[0]["response_epoch_ms"], start + 2);
        assert_eq!(rows[0]["finished_epoch_ms"], start + 4);
        assert!(rows[0].get("timestamp_adjustments").is_none());
    }

    #[test]
    fn trace_clock_anchors_orphan_responses_and_finishes() {
        let mut trace = Trace::default();
        let start = epoch_ms() + 60_000;
        trace.record(
            REQUEST,
            &json!({"requestId":"invalid","timestamp":1}),
            false,
        );
        trace.record(
            REQUEST,
            &json!({"requestId":"anchor","wallTime":start as f64 / 1000.0,"timestamp":10.0}),
            false,
        );
        trace.record(
            REQUEST,
            &json!({"requestId":"later","wallTime":1700000000,"timestamp":10.1}),
            false,
        );
        trace.record(
            RESPONSE,
            &json!({"requestId":"orphan","timestamp":10.2,
                "response":{"url":"https://example.test/media","status":200}}),
            false,
        );
        trace.finish_request(&json!({"requestId":"orphan","timestamp":10.25}));
        let counts = trace.completeness();
        assert_eq!(counts["responses_without_request"], 1);
        assert_eq!(counts["timestamp_clamped_count"], 0);
        let (rows, _) = trace.take();
        assert_eq!(rows[0]["started_epoch_ms"], start + 200);
        assert_eq!(rows[0]["response_epoch_ms"], start + 200);
        assert_eq!(rows[0]["finished_epoch_ms"], start + 250);
        assert!(rows[0].get("timestamp_adjustments").is_none());
    }

    #[test]
    fn retry_summary_groups_redacted_request_attempts_and_counts_each_failure_once() {
        let mut trace = Trace::default();
        for (id, method, query, wall_time) in [
            ("a", "GET", "one", 1_700_000_000.0),
            ("b", "GET", "two", 1_700_000_000.125),
            ("c", "POST", "three", 1_700_000_001.0),
        ] {
            trace.record(REQUEST, &json!({
                "requestId":id, "wallTime":wall_time,
                "request":{"method":method,"url":format!("https://example.test/api?token={query}")}
            }), false);
        }
        trace.record(RESPONSE, &json!({
            "requestId":"a", "response":{"url":"https://example.test/api?token=one","status":503}
        }), false);
        trace.record(FAILED, &json!({"requestId":"a"}), false);
        assert_eq!(
            trace.retry_summary(),
            json!([{
                "method":"GET", "url":"https://example.test/api",
                "count":2, "failed_count":1, "first_epoch_ms":1_700_000_000_000u64,
                "last_epoch_ms":1_700_000_000_125u64, "min_interval_ms":125
            }])
        );
    }

    #[test]
    fn loading_finished_updates_only_the_matching_response() {
        let mut trace = Trace::default();
        for id in ["42.1", "42.2"] {
            trace.record(
                REQUEST,
                &json!({
                    "requestId":id,"wallTime":1700000000.0,"timestamp":10.0,
                    "request":{"url":"https://example.test/media","method":"GET"}
                }),
                false,
            );
            trace.record(
                RESPONSE,
                &json!({
                    "requestId":id,"timestamp":10.1,"type":"Media",
                    "response":{"url":"https://example.test/media","status":200}
                }),
                false,
            );
        }
        trace.finish_request(&json!({"requestId":"42.3","timestamp":10.2,"encodedDataLength":123}));
        trace.finish_request(
            &json!({"requestId":"42.1","timestamp":10.25,"encodedDataLength":16384.0}),
        );
        let (rows, _) = trace.take();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["started_epoch_ms"], 1_700_000_000_000u64);
        assert_eq!(rows[0]["response_epoch_ms"], 1_700_000_000_100u64);
        assert_eq!(rows[0]["finished_epoch_ms"], 1_700_000_000_250u64);
        assert_eq!(rows[0]["encoded_data_length"], 16384);
        assert!(rows
            .iter()
            .all(|row| row.get("timestamp_adjustments").is_none()));
        assert!(rows[1].get("finished_epoch_ms").is_none());
    }

    #[test]
    fn classifies_failure_sources_and_response_origins() {
        let canceled = json!({"errorText":"net::ERR_ABORTED","canceled":true});
        assert_eq!(failure_source(true, &canceled), "zeus_adblock");
        assert_eq!(failure_source(false, &canceled), "js_canceled");
        assert_eq!(
            failure_source(false, &json!({"errorText":"net::ERR_CONNECTION_TIMED_OUT"})),
            "timeout"
        );
        assert_eq!(
            failure_source(false, &json!({"errorText":"net::ERR_CONNECTION_RESET"})),
            "network_error"
        );
        assert_eq!(
            failure_source(false, &json!({"blockedReason":"other"})),
            "webview2_internal"
        );
        assert_eq!(failure_source(false, &json!({})), "unknown");
        assert_eq!(
            response_origin(true, &json!({"status":403})),
            "zeus_synthetic"
        );
        assert_eq!(
            response_origin(false, &json!({"status":403,"fromDiskCache":true})),
            "cache"
        );
        assert_eq!(
            response_origin(false, &json!({"status":403,"fromServiceWorker":true})),
            "service_worker"
        );
    }

    #[test]
    fn redirect_reuses_request_id_but_keeps_new_method_query_and_epoch() {
        let mut trace = Trace::default();
        trace.record(
            REQUEST,
            &json!({
                "requestId":"42.1","wallTime":1700000000.0,"timestamp":10.0,
                "request":{"url":"https://example.test/initial?sig=secret","method":"POST"}
            }),
            false,
        );
        trace.record(REQUEST, &json!({
            "requestId":"42.1","wallTime":1700000000.125,"timestamp":10.125,
            "redirectResponse":{"url":"https://example.test/initial?sig=secret"},
            "request":{"url":"https://example.test/media?mime=audio%2Fmp4&itag=140&sig=secret","method":"GET"}
        }), false);
        trace.record(
            FAILED,
            &json!({
                "requestId":"42.1","timestamp":10.25,"errorText":"net::ERR_ABORTED","canceled":true
            }),
            false,
        );
        let (_, failures) = trace.take();
        let row = &failures[0];
        assert_eq!(row["request_id"], "42.1");
        assert_eq!(row["method"], "GET");
        assert_eq!(row["redirect_from"], "https://example.test/initial");
        assert_eq!(
            row["query_class"],
            json!({"mime":"audio/mp4","itag":"140","media_role":"main_audio",
                "media_role_reason":"audio_mime_no_ad_signals","classification_status":"inferred",
                "confidence":"medium","ad_signals":[]})
        );
        assert_eq!(row["epoch_ms"], 1_700_000_000_250u64);
        assert_eq!(row["t_ms"], 250);
        assert!(!row.to_string().contains("secret"));
    }

    #[test]
    fn reload_keeps_key_responses_under_the_event_cap() {
        let mut trace = Trace::default();
        for id in 0..MAX_RESPONSES + 5 {
            trace.record(
                RESPONSE,
                &json!({
                    "requestId":id.to_string(), "type":"Image",
                    "response":{"url":format!("https://example.test/{id}.png"),"status":200}
                }),
                true,
            );
        }
        trace.record(RESPONSE, &json!({
            "requestId":"player","type":"XHR",
            "response":{"url":"https://www.youtube.com/youtubei/v1/player?key=redacted","status":403}
        }), true);
        assert_eq!(trace.completeness()["dropped_responses"], 6);
        let (events, _) = trace.take();
        assert_eq!(events.len(), MAX_RESPONSES);
        assert!(events.iter().any(|event| event["status"] == 403
            && event["url"] == "https://www.youtube.com/youtubei/v1/player"));
    }

    #[test]
    fn live_network_retains_responses_and_failures_and_counts_overflow() {
        let mut trace = Trace::default();
        for id in 0..MAX_RESPONSES + 1 {
            let item = json!({
                "requestId":id.to_string(),
                "response":{"url":"https://example.test/resource","status":200}
            });
            trace.record(RESPONSE, &item, false);
            if id <= MAX_FAILURES {
                trace.record(FAILED, &item, false);
            }
        }
        let counts = trace.completeness();
        assert_eq!(counts["recorded_counts"]["responses"], MAX_RESPONSES);
        assert_eq!(counts["recorded_counts"]["failures"], MAX_FAILURES);
        assert_eq!(counts["dropped_responses"], 1);
        let range = &counts["dropped_responses_range"];
        assert!(range["from_epoch_ms"].is_u64());
        assert_eq!(range["from_epoch_ms"], range["to_epoch_ms"]);
        assert_eq!(counts["dropped_failures"], 1);
    }

    #[test]
    fn bounds_initiator_stack_and_distinguishes_evicted_request_metadata() {
        let mut trace = Trace {
            nav_id: next_nav_id(),
            ..Trace::default()
        };
        let nav_id = trace.nav_id().to_owned();
        let frame = json!({
            "functionName":"f".repeat(70),"url":"https://user:pass@example.test/app.js?token=secret#private",
            "lineNumber":12,"columnNumber":3
        });
        let url = "https://example.test/media?mime=video%2Fwebm&ump=1";
        trace.record(
            REQUEST,
            &json!({
                "requestId":"first", "request":{"url":url},
                "initiator":{"type":"script","stack":{"callFrames":vec![frame; 6]}}
            }),
            true,
        );
        trace.record(
            RESPONSE,
            &json!({
                "requestId":"first","response":{"url":url,"status":200}
            }),
            true,
        );
        trace.record(FAILED, &json!({"requestId":"first"}), true);
        for id in 0..MAX_REQUESTS {
            trace.record(REQUEST, &json!({"requestId":id.to_string()}), true);
        }
        for id in 0..INIT_PROTECT_COUNT - 1 {
            assert!(trace.requests.contains_key(&id.to_string()));
        }
        assert!(trace.requests.contains_key("first"));
        let evicted = (INIT_PROTECT_COUNT - 1).to_string();
        assert!(!trace.requests.contains_key(&evicted));
        trace.record(FAILED, &json!({"requestId":evicted}), true);
        let completeness = trace.completeness();
        assert_eq!(completeness["dropped_requests"], 1);
        assert_eq!(completeness["init_events_preserved"], 16);
        assert_eq!(completeness["dropped_events_count"], 1);
        assert_eq!(completeness["truncated_fields_count"], 1);
        assert_eq!(completeness["omitted_fields"], json!(["initiator_stack"]));
        assert_eq!(completeness["failures_without_request"], 1);
        assert_eq!(completeness["truncated"], true);
        let (responses, failures) = trace.take();
        let stack = &responses[0]["initiator_stack"];
        assert_eq!(stack.as_array().unwrap().len(), 5);
        assert_eq!(
            stack[0],
            json!({"fn":"f".repeat(64),"url":"https://example.test/app.js","line":12,"col":3})
        );
        assert_eq!(&failures[0]["initiator_stack"], stack);
        assert!(failures[1].get("initiator_stack").is_none());
        assert_eq!(responses[0]["media_role"], "ump_stream");
        assert_eq!(responses[0]["classification_status"], "undetermined");
        assert_eq!(responses[0]["confidence"], "low");
        assert_eq!(responses[0]["nav_id"], nav_id);
        assert_eq!(failures[0]["nav_id"], nav_id);
        let event_number = |row: &Value| {
            row["event_id"]
                .as_str()
                .unwrap()
                .strip_prefix("ev")
                .unwrap()
                .parse::<u64>()
                .unwrap()
        };
        assert!(event_number(&responses[0]) < event_number(&failures[0]));
        assert_eq!(failures[1]["classification_status"], "undetermined");
        assert_eq!(failures[1]["confidence"], "low");
        assert_eq!(
            responses[0]["query_class"]["media_role_reason"],
            "ump_multiplexed_without_ad_signals"
        );
    }

    #[test]
    fn correlates_sanitized_urls_and_cdp_timing() {
        let mut trace = Trace::default();
        trace.record(REQUEST, &json!({
            "requestId":"1", "request":{"url":"https://u:p@example.test/api?token=secret"},
            "initiator":{"type":"script","stack":{"callFrames":[{"url":"https://example.test/app.js#private"}]}}
        }), false);
        trace.record(RESPONSE, &json!({
            "requestId":"1", "response":{"url":"https://example.test/api?token=secret","status":403,
                "timing":{"dnsStart":-1,"dnsEnd":-1,"sendEnd":10,"receiveHeadersStart":20}}
        }), false);
        trace.record(
            FAILED,
            &json!({"requestId":"1","errorText":"net::ERR_ABORTED","canceled":true}),
            false,
        );
        let (events, failures) = trace.take();
        assert_eq!(events[0]["initiator_url"], "https://example.test/app.js");
        assert_eq!(events[0]["timing"]["ttfb_ms"], 10.0);
        assert!(events[0]["timing"]["dns_ms"].is_null());
        assert_eq!(failures[0]["url"], "https://example.test/api");
        assert_eq!(events[0]["failure_source"], "server_http_error");
        assert_eq!(events[0]["response_origin"], "server");
        assert_eq!(failures[0]["failure_source"], "js_canceled");
    }
}
