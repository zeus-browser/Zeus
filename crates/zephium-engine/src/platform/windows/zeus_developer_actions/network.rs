//! Bounded, header-free CDP network metadata shared by live and reload sampling.
use super::super::content_filter::AdblockViewScope;
use super::super::zeus_developer_telemetry::{
    classification_field, classify_diagnostic_query, diagnostic_method, diagnostic_request_key,
    epoch_ms, next_event_id, next_nav_id,
};
use super::Receiver;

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
    handler: impl Fn(Option<ICoreWebView2DevToolsProtocolEventReceivedEventArgs>) + 'static,
) -> Option<Receiver> {
    let receiver = unsafe { core.GetDevToolsProtocolEventReceiver(&HSTRING::from(name)) }.ok()?;
    let callback = DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
        handler(args);
        Ok(())
    }));
    let mut token = 0;
    unsafe { receiver.add_DevToolsProtocolEventReceived(&callback, &mut token) }.ok()?;
    Some(Receiver { receiver, token })
}

#[derive(Default)]
pub(super) struct Trace {
    requests: HashMap<String, Request>,
    order: VecDeque<String>,
    responses: Vec<(u8, f64, Value)>,
    failures: Vec<Value>,
    scope: Option<AdblockViewScope>,
    nav_id: String,
    pub(super) overhead: Duration,
    clock_origin_epoch_ms: Option<u64>,
    dropped_requests: usize,
    dropped_responses: usize,
    dropped_failures: usize,
    responses_without_request: usize,
    failures_without_request: usize,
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
    start_ms: Option<f64>,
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
    let epoch = item["wallTime"].as_f64()? * 1000.0;
    (1.0..=(1u64 << 53) as f64)
        .contains(&epoch)
        .then(|| epoch.round() as u64)
}

fn request_epoch(request: Option<&Request>, timestamp_ms: Option<f64>) -> Option<u64> {
    let entry = request?;
    let delta = timestamp_ms? - entry.start_ms?;
    (0.0..=300_000.0)
        .contains(&delta)
        .then(|| entry.started_epoch_ms + delta.round() as u64)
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

fn initiator_stack(item: &Value) -> Vec<Value> {
    item.pointer("/initiator/stack/callFrames")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(5)
        .filter(|frame| frame.is_object())
        .map(|frame| {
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
                    json!(name.chars().take(64).collect::<String>())
                };
            }
            row
        })
        .collect()
}

fn attach_stack(row: &mut Value, request: Option<&Request>) {
    if let Some(entry) = request.filter(|entry| !entry.initiator_stack.is_empty()) {
        row["initiator_stack"] = json!(entry.initiator_stack);
    }
}

impl Trace {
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

    pub(super) fn record(&mut self, method: &str, item: &Value, reload: bool) {
        let Some(id) = request_id(item) else {
            return;
        };
        let received_epoch_ms = epoch_ms();
        let clock_origin = *self
            .clock_origin_epoch_ms
            .get_or_insert_with(|| wall_time(item).unwrap_or(received_epoch_ms));
        let timestamp_ms = item["timestamp"].as_f64().map(|seconds| seconds * 1000.0);
        let row_epoch = |request| request_epoch(request, timestamp_ms).unwrap_or(received_epoch_ms);
        let matching_block = |request: Option<&Request>| {
            let entry = request?;
            self.scope
                .as_ref()?
                .matching_block(entry.request_key?, entry.started_epoch_ms)
        };
        match method {
            REQUEST => {
                if !self.requests.contains_key(id) {
                    if self.order.len() >= 512 {
                        if let Some(old) = self.order.pop_front() {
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
                self.requests.insert(
                    id.to_owned(),
                    Request {
                        url: request_url.and_then(origin_path),
                        request_key: parsed
                            .as_ref()
                            .zip(raw_method)
                            .map(|(url, method)| diagnostic_request_key(url, method)),
                        method: raw_method.and_then(diagnostic_method),
                        redirect_from,
                        query_class: parsed.as_ref().map(classify_diagnostic_query),
                        started_epoch_ms: wall_time(item).unwrap_or(received_epoch_ms),
                        initiator_type: match item
                            .pointer("/initiator/type")
                            .and_then(Value::as_str)
                        {
                            Some("script") => "script",
                            Some("parser") => "parser",
                            _ => "other",
                        },
                        initiator_url: source.and_then(Value::as_str).and_then(origin_path),
                        initiator_stack: initiator_stack(item),
                        start_ms: timestamp_ms,
                    },
                );
            }
            RESPONSE => {
                let response = &item["response"];
                let Some(raw_url) = response["url"].as_str() else {
                    return;
                };
                let Some(url) = origin_path(raw_url) else {
                    return;
                };
                let timing = &response["timing"];
                let request = self.requests.get(id);
                self.responses_without_request += usize::from(request.is_none());
                let status = response["status"].as_u64();
                let elapsed = request
                    .and_then(|entry| entry.start_ms)
                    .zip(item["timestamp"].as_f64())
                    .map_or(0.0, |(start, end)| (end * 1000.0 - start).max(0.0));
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
                let epoch = row_epoch(request);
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
                    "started_epoch_ms":request.map(|entry| entry.started_epoch_ms),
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
                attach_stack(&mut row, request);
                if self.responses.len() < MAX_RESPONSES {
                    self.responses.push((priority, elapsed, row));
                } else {
                    self.dropped_responses += 1;
                    if !reload {
                        return;
                    }
                    let worst = self
                        .responses
                        .iter()
                        .enumerate()
                        .min_by(|(_, a), (_, b)| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
                    if let Some((index, (rank, time, _))) = worst {
                        if (priority, elapsed) > (*rank, *time) {
                            self.responses.remove(index);
                            self.responses.push((priority, elapsed, row));
                        }
                    }
                }
            }
            FAILED if self.failures.len() < MAX_FAILURES => {
                let request = self.requests.get(id);
                self.failures_without_request += usize::from(request.is_none());
                let epoch = row_epoch(request);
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
    }

    pub(super) fn finish_request(&mut self, item: &Value) {
        let Some(id) = request_id(item) else {
            return;
        };
        let request = self.requests.get(id);
        let Some((_, _, row)) = self.responses.iter_mut().rev().find(|(_, _, row)| {
            row["request_id"] == id
                && request.is_none_or(|request| row["started_epoch_ms"] == request.started_epoch_ms)
        }) else {
            return;
        };
        let timestamp_ms = item["timestamp"].as_f64().map(|seconds| seconds * 1000.0);
        row["finished_epoch_ms"] =
            json!(request_epoch(request, timestamp_ms).unwrap_or_else(epoch_ms));
        row["encoded_data_length"] = json!(item["encodedDataLength"]
            .as_f64()
            .filter(|n| (0.0..=9_007_199_254_740_991.0).contains(n) && n.fract() == 0.0)
            .map(|n| n as u64));
    }

    pub(super) fn completeness(&self) -> Value {
        json!({
            "recorded_counts": {
                "responses": self.responses.len(),
                "failures": self.failures.len(),
            },
            "dropped_requests": self.dropped_requests,
            "dropped_responses": self.dropped_responses,
            "dropped_failures": self.dropped_failures,
            "responses_without_request": self.responses_without_request,
            "failures_without_request": self.failures_without_request,
            "truncated": self.dropped_requests + self.dropped_responses + self.dropped_failures > 0,
        })
    }

    pub(super) fn take(&mut self) -> (Vec<Value>, Vec<Value>) {
        let events = std::mem::take(&mut self.responses)
            .into_iter()
            .map(|(_, _, row)| row)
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
        "dropped_requests": network["dropped_requests"].as_u64().unwrap_or(0),
        "dropped_responses": network["dropped_responses"].as_u64().unwrap_or(0),
        "dropped_failures": network["dropped_failures"].as_u64().unwrap_or(0),
        "truncated_bodies": truncated_bodies,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
        for id in 0..512 {
            trace.record(REQUEST, &json!({"requestId":id.to_string()}), true);
        }
        trace.record(FAILED, &json!({"requestId":"first"}), true);
        let completeness = trace.completeness();
        assert_eq!(completeness["dropped_requests"], 1);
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
