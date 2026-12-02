//! Bounded, header-free CDP network metadata shared by live and reload sampling.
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
use webview2_com::DevToolsProtocolEventReceivedEventHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2, ICoreWebView2DevToolsProtocolEventReceivedEventArgs,
};
use windows::core::HSTRING;

pub(super) const REQUEST: &str = "Network.requestWillBeSent";
pub(super) const RESPONSE: &str = "Network.responseReceived";
pub(super) const FAILED: &str = "Network.loadingFailed";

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
}

struct Request {
    url: Option<String>,
    initiator_type: &'static str,
    initiator_url: Option<String>,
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

impl Trace {
    pub(super) fn record(&mut self, method: &str, item: &Value, reload: bool) {
        let Some(id) = item["requestId"].as_str().filter(|id| id.len() <= 128) else {
            return;
        };
        match method {
            REQUEST => {
                if !self.requests.contains_key(id) {
                    if self.order.len() >= 512 {
                        if let Some(old) = self.order.pop_front() {
                            self.requests.remove(&old);
                        }
                    }
                    self.order.push_back(id.to_owned());
                }
                let source = item
                    .pointer("/initiator/url")
                    .or_else(|| item.pointer("/initiator/stack/callFrames/0/url"));
                self.requests.insert(
                    id.to_owned(),
                    Request {
                        url: item
                            .pointer("/request/url")
                            .and_then(Value::as_str)
                            .and_then(origin_path),
                        initiator_type: match item
                            .pointer("/initiator/type")
                            .and_then(Value::as_str)
                        {
                            Some("script") => "script",
                            Some("parser") => "parser",
                            _ => "other",
                        },
                        initiator_url: source.and_then(Value::as_str).and_then(origin_path),
                        start_ms: item["timestamp"].as_f64().map(|seconds| seconds * 1000.0),
                    },
                );
            }
            RESPONSE => {
                let response = &item["response"];
                let Some(url) = response["url"].as_str().and_then(origin_path) else {
                    return;
                };
                let timing = &response["timing"];
                let request = self.requests.get(id);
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
                let row = json!({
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
                if self.responses.len() < if reload { 40 } else { 60 } {
                    self.responses.push((priority, elapsed, row));
                } else if reload {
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
            FAILED if self.failures.len() < 40 => {
                let request = self.requests.get(id);
                self.failures.push(json!({
                    "url":request.and_then(|entry| entry.url.as_deref()),
                    "error_text":error_code(&item["errorText"]),
                    "canceled":item["canceled"].as_bool().unwrap_or(false),
                    "blocked_reason":label(&item["blockedReason"]),
                    "resource_type":label(&item["type"])
                }));
            }
            _ => {}
        }
    }

    pub(super) fn take(&mut self) -> (Vec<Value>, Vec<Value>) {
        let events = std::mem::take(&mut self.responses)
            .into_iter()
            .map(|(_, _, row)| row)
            .collect();
        (events, std::mem::take(&mut self.failures))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reload_keeps_key_responses_under_the_event_cap() {
        let mut trace = Trace::default();
        for id in 0..45 {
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
        let (events, _) = trace.take();
        assert_eq!(events.len(), 40);
        assert!(events.iter().any(|event| event["status"] == 403
            && event["url"] == "https://www.youtube.com/youtubei/v1/player"));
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
    }
}
