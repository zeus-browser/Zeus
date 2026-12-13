//! QA-only CDP recipes with fixed protocol methods and explicitly gated diagnostic JavaScript.
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use serde_json::{json, Value};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2, ICoreWebView2DevToolsProtocolEventReceivedEventArgs,
    ICoreWebView2DevToolsProtocolEventReceivedEventArgs2,
    ICoreWebView2DevToolsProtocolEventReceiver, ICoreWebView2_11,
};
use webview2_com::{
    CallDevToolsProtocolMethodCompletedHandler, DevToolsProtocolEventReceivedEventHandler,
};
use windows::core::{Interface, HSTRING};
use wry::WebViewExtWindows;

#[cfg(test)]
use super::zeus_developer_telemetry::runtime_diagnostics;
use super::zeus_developer_telemetry::{
    capture_runtime_diagnostics, clock_skew_ms, correlate_data_consumptions_with_network,
    correlate_scriptlet_trace_with_network, diagnostic_path, drop_media_pipeline_event, epoch_ms,
    include_dropped_epoch, media_pipeline, media_pipeline_drop_field, navigation_transitions,
    next_event_id, origin_path, page_capture_script, page_session_id, scriptlet_observer_overhead,
    scriptlet_trace_dropped_range, scriptlet_trace_event, youtube_timeline_event,
    MAX_SCRIPTLET_TRACE_EVENTS,
};

pub(crate) mod body_store;
use super::zeus_network_domain::{Buffers, NetworkLease};
use crate::ZeusBodyCaptureLimits;
use body_store::{BodyEvidence, BodyFailure};
mod async_trace;
pub(crate) mod experiment;
pub(crate) mod network;

const MAX_REPLY_BYTES: usize = 512 * 1024;
const MAX_RUNTIME_REPLY_BYTES: usize = 2 * 1024 * 1024;
const MAX_OUTPUT_BYTES: usize = 96 * 1024;
const MAX_CAPTURE_BYTES: usize = 1024 * 1024;
const MAX_SCREENSHOT_BYTES: usize = 8 * 1024 * 1024;
const MAX_SCREENSHOT_REPLY_BYTES: usize = MAX_SCREENSHOT_BYTES.div_ceil(3) * 4 + 1024;
const INLINE_SCREENSHOT_BYTES: usize = 384 * 1024;
const CLEANUP_REPORT_RESERVE: usize = 4 * 1024;
const MAX_BATCH_STEPS: usize = 12;
const MAX_SELECTOR_BYTES: usize = 1024;
const MAX_SCRIPT_CHARS: usize = 16_384;
const MAX_CAPTURED_BODIES: usize = 8;
const MAX_BODY_PREVIEW_BYTES: usize = 20 * 1024;
// CDP wraps the body as a JSON string, which can use six bytes per escaped byte.
const MAX_BODY_REPLY_BYTES: usize = 6 * ZeusBodyCaptureLimits::MAX_BODY_BYTES + 1024;
const MAX_COORDINATE: f64 = 32_768.0;
const CREDENTIAL: &str = r#"input[type="password" i], [autocomplete*="password" i], [autocomplete~="one-time-code" i], [autocomplete~="username" i]"#;

type Done<T = Value> = Box<dyn FnOnce(Option<T>)>;
type Completion<T = Value> = Rc<RefCell<Option<Done<T>>>>;

pub(crate) fn developer_script_allowed(script: &str) -> bool {
    if script.chars().count() > MAX_SCRIPT_CHARS || script.contains('\0') {
        return false;
    }
    let trimmed = script.trim();
    if trimmed.is_empty() {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    const BLOCKED: &[&str] = &[
        "document.cookie",
        "localstorage",
        "sessionstorage",
        "indexeddb",
        "navigator.credentials",
        "type=\"password\"",
        "type='password'",
    ];
    !BLOCKED.iter().any(|needle| lower.contains(needle))
}

fn condition_script_allowed(script: &str) -> bool {
    let lower = script.to_ascii_lowercase();
    developer_script_allowed(script)
        && !body_store::text_has_credentials(script)
        && ![
            "cookie",
            "password",
            "passwd",
            "authorization",
            "auth_token",
            "authtoken",
            "access_token",
            "accesstoken",
            "refresh_token",
            "refreshtoken",
            "id_token",
            "idtoken",
        ]
        .iter()
        .any(|needle| lower.contains(needle))
}

pub(crate) fn redact_sensitive_json(value: &mut Value) {
    const SENSITIVE_KEYS: &[&str] = &[
        "cookie",
        "set-cookie",
        "authorization",
        "password",
        "passwd",
        "secret",
        "sapisid",
        "hsid",
        "ssid",
        "apisid",
        "auth_token",
        "access_token",
        "refresh_token",
        "id_token",
    ];
    match value {
        Value::Object(map) => {
            for (key, entry) in map.iter_mut() {
                let lower = key.to_ascii_lowercase();
                if SENSITIVE_KEYS.iter().any(|needle| lower.contains(needle)) {
                    *entry = Value::String("[redacted]".into());
                } else {
                    redact_sensitive_json(entry);
                }
            }
        }
        Value::Array(items) => {
            for item in items.iter_mut() {
                redact_sensitive_json(item);
            }
        }
        Value::String(text) if body_store::text_has_credentials(text) => {
            *text = "[redacted]".into();
        }
        _ => {}
    }
}

pub(crate) fn eval_js_expression(source: &str) -> String {
    js_expression(source, false, false)
}

fn js_expression(source: &str, typed: bool, predicate: bool) -> String {
    let encoded = serde_json::to_string(source).unwrap_or_else(|_| "\"\"".into());
    format!(
        r#"(async () => {{
  const __src = {encoded};
  try {{
    let __fn;
    try {{
      __fn = new Function('return (async () => (' + __src + '))()');
    }} catch {{
      __fn = new Function('return (async () => {{ ' + __src + ' }})()');
    }}
    let __res = await __fn();
    if ({predicate} && typeof __res === 'function') __res = await __res();
    if (!{typed}) return {{ ok: true, value: __res === undefined ? null : __res }};
    const matched = !!__res;
    if (__res === undefined) return {{ ok: true, matched, value_kind: 'undefined' }};
    if (__res === null) return {{ ok: true, matched, value_kind: 'null', value: null }};
    try {{
      const encoded = JSON.stringify(__res, (_, value) => {{
        if (typeof value === 'bigint' || typeof value === 'symbol' ||
            typeof value === 'function' || (typeof value === 'number' && !Number.isFinite(value))) {{
          throw new TypeError('Non-serializable JavaScript value');
        }}
        return value;
      }});
      return {{ ok: true, matched, value_kind: 'value', value: JSON.parse(encoded) }};
    }} catch {{
      return {{ ok: {predicate}, matched, value_kind: 'non_serializable' }};
    }}
  }} catch (err) {{
    return {{ ok: false, error: {{
        name: typeof err?.name === 'string' ? err.name : 'Error',
        message: typeof err?.message === 'string' ? err.message : String(err)
    }} }};
  }}
}})()"#
    )
}

fn script_error(name: Option<&str>, message: Option<&str>) -> Value {
    let sanitize = |text: &str, limit| {
        if body_store::text_has_credentials(text) {
            "[redacted]".to_owned()
        } else {
            text.chars().take(limit).collect::<String>()
        }
    };
    let name = sanitize(name.unwrap_or("Error"), 64);
    let message = sanitize(
        message.unwrap_or("JavaScript evaluation failed"),
        512 - name.chars().count(),
    );
    json!({"error":{"name":name,"message":message}})
}

fn runtime_evaluation(mut reply: Value) -> Option<Result<Value, Value>> {
    if let Some(details) = reply.get("exceptionDetails") {
        let description = details["exception"]["description"].as_str();
        // CDP descriptions can include a stack. Keep only the first line of the
        // message, but check the entire description for credential markers.
        let message = description.map(|text| {
            if body_store::text_has_credentials(text) {
                "[redacted]"
            } else {
                text.lines().next().unwrap_or(text)
            }
        });
        return Some(Err(script_error(
            details["exception"]["className"].as_str(),
            message
                .or_else(|| details["exception"]["value"].as_str())
                .or_else(|| details["text"].as_str()),
        )));
    }
    reply
        .pointer_mut("/result/value")
        .map(|value| Ok(value.take()))
}

fn script_evaluation(value: Result<Value, Value>) -> Result<Value, Value> {
    let mut value = value?;
    if value["ok"] == true {
        Ok(value["value"].take())
    } else {
        Err(script_error(
            value["error"]["name"].as_str(),
            value["error"]["message"].as_str(),
        ))
    }
}

fn redact_eval_urls(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            for (key, value) in fields {
                if matches!(
                    key.to_ascii_lowercase().as_str(),
                    "token"
                        | "jwt"
                        | "bearer"
                        | "api_key"
                        | "apikey"
                        | "csrf"
                        | "session"
                        | "sid"
                        | "auth"
                        | "pwd"
                        | "pass"
                ) {
                    *value = json!("[redacted]");
                } else {
                    redact_eval_urls(value);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(redact_eval_urls),
        Value::String(text)
            if (text.contains("://") && text.contains(['?', '#']))
                || (text.starts_with('?') && text.contains('=')) =>
        {
            *text = "[redacted]".into();
        }
        _ => {}
    }
}

fn eval_timeout_reply() -> Value {
    json!({"ok":false,"action":"eval_js","value_kind":"timeout","error":"JavaScript evaluation timed out."})
}

fn typed_eval_reply(reply: Option<Value>) -> Value {
    if reply
        .as_ref()
        .and_then(|reply| reply.pointer("/error/message"))
        .and_then(Value::as_str)
        .is_some_and(|message| {
            matches!(
                message,
                "Execution was terminated"
                    | "Script execution was terminated"
                    | "Script execution timed out"
            )
        })
    {
        return eval_timeout_reply();
    }
    let evaluation = reply.and_then(runtime_evaluation);
    match evaluation {
        Some(Ok(mut wrapped)) if wrapped["ok"] == true => match wrapped["value_kind"].as_str() {
            Some("undefined") => json!({"ok":true,"action":"eval_js","value_kind":"undefined"}),
            Some("null") => json!({"ok":true,"action":"eval_js","value_kind":"null","result":null}),
            Some("value") if wrapped.get("value").is_some() => {
                let mut value = wrapped["value"].take();
                redact_sensitive_json(&mut value);
                redact_eval_urls(&mut value);
                let serialized = value.to_string();
                if serialized.len() > MAX_OUTPUT_BYTES - 256 {
                    let preview = body_store::prefix(&serialized, (MAX_OUTPUT_BYTES - 256) / 6);
                    json!({"ok":true,"action":"eval_js","value_kind":"value",
                            "result_truncated":preview,"truncated":true})
                } else {
                    json!({"ok":true,"action":"eval_js","value_kind":"value","result":value})
                }
            }
            _ => json!({"ok":false,"action":"eval_js","value_kind":"non_serializable"}),
        },
        Some(Ok(wrapped)) if wrapped["value_kind"] == "non_serializable" => {
            json!({"ok":false,"action":"eval_js","value_kind":"non_serializable"})
        }
        Some(evaluation) => {
            let error = script_evaluation(evaluation).unwrap_err();
            let mut message = error["error"]["message"].clone();
            redact_eval_urls(&mut message);
            json!({"ok":false,"action":"eval_js","value_kind":"exception",
                "exception_message":message,"error":message})
        }
        None => json!({"ok":false,"action":"eval_js","value_kind":"exception",
            "exception_message":"JavaScript evaluation could not be confirmed."}),
    }
}

#[derive(Debug)]
enum Action<'a> {
    ClickSelector(&'a str),
    ClickPoint(f64, f64),
    ClickRef(&'a str),
    Type(&'a str, &'a str),
    TypeRef(&'a str, &'a str),
    PressKey(&'a str),
    AxSnapshot {
        limit: usize,
    },
    Navigate(url::Url),
    Reload(bool),
    History {
        forward: bool,
    },
    Query(&'a str, usize),
    Wait(u64),
    WaitForSelector {
        selector: &'a str,
        timeout_ms: u64,
        visible: bool,
    },
    Batch {
        steps: &'a [Value],
        stop_on_error: bool,
    },
    EvalJs(&'a str),
    WaitForCondition {
        source: &'a str,
        interval_ms: u64,
        timeout_ms: u64,
    },
    Screenshot {
        format: &'static str,
        quality: u8,
        area: ScreenshotArea<'a>,
        capture_beyond_viewport: bool,
    },
    AdblockLog,
}

#[derive(Debug)]
enum ScreenshotArea<'a> {
    Viewport,
    Selector(&'a str),
    Ref(&'a str),
    Rect {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    },
}

impl<'a> Action<'a> {
    fn parse(args: &'a Value) -> Option<Self> {
        Self::parse_inner(args, true)
    }

    fn parse_inner(args: &'a Value, allow_batch: bool) -> Option<Self> {
        let fields = args.as_object()?;
        let name = args.get("action")?.as_str()?;
        let selector = |max_bytes| {
            let selector = args.get("selector")?.as_str()?;
            (!selector.trim().is_empty()
                && selector.len() <= max_bytes
                && !selector.chars().any(char::is_control))
            .then_some(selector)
        };
        let (action, allowed): (_, &[_]) = match name {
            "click" if fields.contains_key("ref") => (Self::ClickRef(element_ref(args)?), &["ref"]),
            "click" if fields.contains_key("selector") => {
                (Self::ClickSelector(selector(512)?), &["selector"])
            }
            "click" => {
                let (x, y) = point(args)?;
                (Self::ClickPoint(x, y), &["x", "y"])
            }
            "type" => {
                let text = args.get("text")?.as_str()?;
                if !(1..=512).contains(&text.chars().count()) || text.chars().any(char::is_control)
                {
                    return None;
                }
                if fields.contains_key("ref") {
                    (Self::TypeRef(element_ref(args)?, text), &["ref", "text"])
                } else {
                    (Self::Type(selector(512)?, text), &["selector", "text"])
                }
            }
            "press_key" => {
                let key = args.get("key")?.as_str()?;
                key_code(key)?;
                (Self::PressKey(key), &["key"])
            }
            "ax_snapshot" => (
                Self::AxSnapshot {
                    limit: match args.get("limit") {
                        Some(value) => value.as_u64().filter(|n| (1..=150).contains(n))? as usize,
                        None => 80,
                    },
                },
                &["limit"],
            ),
            "navigate" => (
                Self::Navigate(http_url(args.get("url")?.as_str()?)?),
                &["url"],
            ),
            "back" | "forward" => (
                Self::History {
                    forward: name == "forward",
                },
                &[],
            ),
            "reload" => (
                Self::Reload(match args.get("ignore_cache") {
                    Some(flag) => flag.as_bool()?,
                    None => false,
                }),
                &["ignore_cache"],
            ),
            // Attribute and state selectors must not be used as a credential
            // oracle (e.g. report a parent only when an input value matches).
            "query_dom" => {
                let selector = selector(MAX_SELECTOR_BYTES)?;
                let limit = match args.get("limit") {
                    Some(value) => value.as_u64().filter(|n| (1..=100).contains(n))? as usize,
                    None => 40,
                };
                if !query_selector_allowed(selector) {
                    return None;
                }
                (Self::Query(selector, limit), &["selector", "limit"])
            }
            "wait" => (
                Self::Wait(match args.get("duration_ms") {
                    Some(duration) => duration.as_u64()?.clamp(100, 20_000),
                    None => 1000,
                }),
                &["duration_ms"],
            ),
            "wait_for_selector" => {
                let selector = selector(MAX_SELECTOR_BYTES)?;
                if !query_selector_allowed(selector) {
                    return None;
                }
                let timeout_ms = match args.get("timeout_ms") {
                    Some(timeout) => timeout.as_u64().filter(|n| (200..=15_000).contains(n))?,
                    None => 5000,
                };
                let visible = match args.get("visible") {
                    Some(visible) => visible.as_bool()?,
                    None => true,
                };
                (
                    Self::WaitForSelector {
                        selector,
                        timeout_ms,
                        visible,
                    },
                    &["selector", "timeout_ms", "visible"],
                )
            }
            "batch" if allow_batch => {
                let steps = args.get("steps")?.as_array()?;
                if !(1..=MAX_BATCH_STEPS).contains(&steps.len())
                    || steps
                        .iter()
                        .any(|step| Self::parse_inner(step, false).is_none())
                {
                    return None;
                }
                let stop_on_error = match args.get("stop_on_error") {
                    Some(flag) => flag.as_bool()?,
                    None => true,
                };
                (
                    Self::Batch {
                        steps,
                        stop_on_error,
                    },
                    &["steps", "stop_on_error"],
                )
            }
            "adblock_log" => (Self::AdblockLog, &[]),
            "screenshot" => {
                let format = match args.get("format").map(Value::as_str) {
                    None | Some(Some("jpeg")) => "jpeg",
                    Some(Some("png")) => "png",
                    _ => return None,
                };
                let quality = match args.get("quality") {
                    None => 65,
                    Some(n) => n.as_u64().filter(|n| (1..=100).contains(n))? as u8,
                };
                let area = if fields.contains_key("selector") {
                    let value = selector(MAX_SELECTOR_BYTES)?;
                    if !query_selector_allowed(value) {
                        return None;
                    }
                    ScreenshotArea::Selector(value)
                } else if fields.contains_key("ref") {
                    ScreenshotArea::Ref(element_ref(args)?)
                } else if ["x", "y", "width", "height"]
                    .iter()
                    .any(|key| fields.contains_key(*key))
                {
                    let (x, y) = point(args)?;
                    let width = args["width"]
                        .as_f64()
                        .filter(|n| (0.0..=MAX_COORDINATE).contains(n))?;
                    let height = args["height"]
                        .as_f64()
                        .filter(|n| (0.0..=MAX_COORDINATE).contains(n))?;
                    ScreenshotArea::Rect {
                        x,
                        y,
                        width,
                        height,
                    }
                } else {
                    ScreenshotArea::Viewport
                };
                let capture_beyond_viewport = match args.get("capture_beyond_viewport") {
                    Some(flag) => flag.as_bool()?,
                    None => false,
                };
                let allowed: &[_] = match area {
                    ScreenshotArea::Viewport => &["format", "quality", "capture_beyond_viewport"],
                    ScreenshotArea::Selector(_) => {
                        &["format", "quality", "capture_beyond_viewport", "selector"]
                    }
                    ScreenshotArea::Ref(_) => {
                        &["format", "quality", "capture_beyond_viewport", "ref"]
                    }
                    ScreenshotArea::Rect { .. } => &[
                        "format",
                        "quality",
                        "capture_beyond_viewport",
                        "x",
                        "y",
                        "width",
                        "height",
                    ],
                };
                (
                    Self::Screenshot {
                        format,
                        quality,
                        area,
                        capture_beyond_viewport,
                    },
                    allowed,
                )
            }
            "eval_js" => {
                let source = args.get("script")?.as_str()?;
                if !developer_script_allowed(source) {
                    return None;
                }
                (Self::EvalJs(source), &["script"])
            }
            "wait_for_condition" => {
                let source = args.get("script")?.as_str()?;
                if !condition_script_allowed(source) {
                    return None;
                }
                let interval_ms = match args.get("interval_ms") {
                    Some(value) => value.as_u64().filter(|n| (50..=5000).contains(n))?,
                    None => 200,
                };
                let timeout_ms = match args.get("timeout_ms") {
                    Some(value) => value.as_u64().filter(|n| (100..=30_000).contains(n))?,
                    None => 5000,
                };
                (
                    Self::WaitForCondition {
                        source,
                        interval_ms,
                        timeout_ms,
                    },
                    &["script", "interval_ms", "timeout_ms"],
                )
            }
            _ => return None,
        };
        fields
            .keys()
            .all(|key| key == "action" || allowed.contains(&key.as_str()))
            .then_some(action)
    }
}

fn key_code(key: &str) -> Option<u8> {
    Some(match key {
        "Enter" => 13,
        "Escape" => 27,
        "Tab" => 9,
        "ArrowUp" => 38,
        "ArrowDown" => 40,
        "ArrowLeft" => 37,
        "ArrowRight" => 39,
        "Home" => 36,
        "End" => 35,
        "PageUp" => 33,
        "PageDown" => 34,
        _ => return None,
    })
}

fn query_selector_allowed(selector: &str) -> bool {
    // Attribute predicates can reveal data from descendants that the payload
    // excludes. Admit only public structural attributes, including inside :has.
    let mut chars = selector.char_indices().peekable();
    let mut quote = None;
    while let Some((index, ch)) = chars.next() {
        if ch == '\\' {
            chars.next();
        } else if let Some(delimiter) = quote {
            if ch == delimiter {
                quote = None;
            }
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
        } else if ch == '/' && chars.peek().is_some_and(|&(_, next)| next == '*') {
            return false;
        } else if ch == '[' {
            let attribute = selector[index + 1..].trim_start_matches(' ');
            let end = attribute
                .find(|ch: char| {
                    ch.is_ascii() && !ch.is_ascii_alphanumeric() && !matches!(ch, '-' | '_')
                })
                .unwrap_or(attribute.len());
            let suffix = attribute[end..].trim_start_matches(' ');
            if !structural_attribute_allowed(&attribute[..end].to_ascii_lowercase())
                || !["]", "=", "~=", "|=", "^=", "$=", "*="]
                    .iter()
                    .any(|operator| suffix.starts_with(operator))
            {
                return false;
            }
        }
    }
    quote.is_none()
}

fn structural_attribute_allowed(name: &str) -> bool {
    if let Some(suffix) = name.strip_prefix("data-") {
        return !suffix.is_empty()
            && ![
                "token", "secret", "auth", "password", "cookie", "session", "key", "email",
                "phone", "card", "ssn",
            ]
            .iter()
            .any(|word| name.contains(word));
    }
    name.strip_prefix("aria-")
        .is_some_and(|suffix| !suffix.is_empty())
        || matches!(
            name,
            "id" | "class"
                | "role"
                | "name"
                | "type"
                | "title"
                | "placeholder"
                | "href"
                | "src"
                | "alt"
                | "target"
                | "rel"
                | "disabled"
                | "checked"
                | "selected"
                | "readonly"
                | "hidden"
                | "tabindex"
                | "lang"
                | "dir"
                | "for"
                | "action"
                | "method"
                | "slot"
                | "part"
                | "is"
        )
}

fn http_url(raw: &str) -> Option<url::Url> {
    if raw.len() > 2048 || raw.chars().any(char::is_control) {
        return None;
    }
    let url = url::Url::parse(raw).ok()?;
    let (scheme, _) = raw.split_once("://")?;
    (scheme.eq_ignore_ascii_case(url.scheme())
        && matches!(url.scheme(), "http" | "https")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

pub(crate) fn valid_action(args: &Value) -> bool {
    Action::parse(args).is_some()
}

fn element_ref(args: &Value) -> Option<&str> {
    let reference = args.get("ref")?.as_str()?;
    let digits = reference.strip_prefix('e')?;
    ((1..=4).contains(&digits.len()) && digits.bytes().all(|byte| byte.is_ascii_digit()))
        .then_some(reference)
}

fn point(args: &Value) -> Option<(f64, f64)> {
    let coordinate = |key| {
        args.get(key)?
            .as_f64()
            .filter(|n| (0.0..=MAX_COORDINATE).contains(n))
    };
    Some((coordinate("x")?, coordinate("y")?))
}

fn settle<T>(done: &Completion<T>, value: Option<T>) {
    let reply = done.borrow_mut().take();
    if let Some(reply) = reply {
        reply(value);
    }
}

#[derive(Clone)]
struct Target {
    core: ICoreWebView2,
    deadline: Instant,
    current: Rc<dyn Fn() -> bool>,
}

impl Target {
    fn active(&self) -> bool {
        Instant::now() < self.deadline && (self.current)()
    }

    fn url(&self) -> Option<String> {
        super::current_url_core(&self.core).and_then(|url| origin_path(&url))
    }

    fn command(
        &self,
        method: &'static str,
        params: Value,
        done: impl FnOnce(Option<Value>) + 'static,
    ) {
        if !self.active() {
            done(None);
            return;
        }
        Self::command_on(&self.core, method, params, done);
    }

    fn command_dyn(
        &self,
        method: &str,
        params: Value,
        session_id: Option<&str>,
        done: impl FnOnce(Option<Value>) + 'static,
    ) {
        if !self.active() {
            done(None);
            return;
        }
        let method_name = method.to_owned();
        let session = session_id.map(str::to_owned);
        let target = self.clone();
        let complete = move |reply| {
            done(
                target
                    .active()
                    .then(|| cdp_command_reply(&method_name, session.as_deref(), reply)),
            );
        };
        Self::command_raw_on(&self.core, method, params, session_id, complete);
    }

    fn command_on(
        core: &ICoreWebView2,
        method: &'static str,
        params: Value,
        done: impl FnOnce(Option<Value>) + 'static,
    ) {
        let limit = match method {
            "Page.captureScreenshot" => MAX_SCREENSHOT_REPLY_BYTES,
            "Runtime.evaluate"
                if matches!(
                    params["expression"]
                        .as_str()
                        .and_then(|expression| expression.rsplit_once("\n("))
                        .map(|(source, _)| source),
                    Some(TIMELINE | experiment::STARTUP_TIMELINE)
                ) =>
            {
                MAX_RUNTIME_REPLY_BYTES
            }
            _ => MAX_REPLY_BYTES,
        };
        Self::command_on_with_reply_limit(core, method, params, limit, done);
    }

    fn command_on_with_reply_limit(
        core: &ICoreWebView2,
        method: &'static str,
        params: Value,
        limit: usize,
        done: impl FnOnce(Option<Value>) + 'static,
    ) {
        Self::command_raw(core, method, params, move |result| {
            let value = result
                .ok()
                .filter(|(status, _)| status.is_none())
                .and_then(|(_, data)| {
                    if method == "Page.captureScreenshot" && data.len() > limit {
                        Some(json!({"oversized":true}))
                    } else if data.len() <= limit {
                        serde_json::from_str::<Value>(&data)
                            .ok()
                            .filter(|value| value.is_object() && value.get("error").is_none())
                    } else {
                        None
                    }
                });
            done(value);
        });
    }

    fn command_raw(
        core: &ICoreWebView2,
        method: &'static str,
        params: Value,
        done: impl FnOnce(RawReply) + 'static,
    ) {
        Self::command_raw_on(core, method, params, None, done);
    }

    fn command_raw_on(
        core: &ICoreWebView2,
        method: &str,
        params: Value,
        session_id: Option<&str>,
        done: impl FnOnce(RawReply) + 'static,
    ) {
        let done = Rc::new(RefCell::new(Some(done)));
        let reply = done.clone();
        let handler =
            CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |status, data| {
                let callback = reply.borrow_mut().take();
                if let Some(callback) = callback {
                    callback(Ok((status.err(), data)));
                }
                Ok(())
            }));
        let method = HSTRING::from(method);
        let params = HSTRING::from(params.to_string());
        // SAFETY: the core and all continuation handlers are confined to the WebView2 STA.
        let result = match session_id {
            None => unsafe { core.CallDevToolsProtocolMethod(&method, &params, &handler) },
            Some(id) => core.cast::<ICoreWebView2_11>().and_then(|core11| unsafe {
                core11.CallDevToolsProtocolMethodForSession(
                    &HSTRING::from(id),
                    &method,
                    &params,
                    &handler,
                )
            }),
        };
        if let Err(error) = result {
            let callback = done.borrow_mut().take();
            if let Some(callback) = callback {
                callback(Err(error));
            }
        }
    }

    fn world(&self, done: impl FnOnce(Option<i64>) + 'static) {
        let target = self.clone();
        self.command("Page.getFrameTree", json!({}), move |tree| {
            let Some(frame) = tree.as_ref().and_then(|tree| {
                let frame = tree.pointer("/frameTree/frame")?;
                http_url(frame.get("url")?.as_str()?)?;
                frame.get("id")?.as_str()
            }) else {
                done(None);
                return;
            };
            target.command(
                "Page.createIsolatedWorld",
                json!({
                    "frameId": frame, "worldName": "zeus-qa-live-diagnostics"
                }),
                move |reply| {
                    done(
                        reply
                            .and_then(|value| value.get("executionContextId")?.as_i64())
                            .filter(|id| *id > 0),
                    );
                },
            );
        });
    }
    fn with_world(&self, context: Option<i64>, done: impl FnOnce(Option<i64>) + 'static) {
        if context.is_some() {
            done(context);
        } else {
            self.world(done);
        }
    }

    fn evaluate(
        &self,
        context: i64,
        expression: String,
        await_promise: bool,
        done: impl FnOnce(Option<Value>) + 'static,
    ) {
        let target = self.clone();
        self.command("Runtime.evaluate", json!({
            "contextId": context, "expression": expression, "returnByValue": true,
            "silent": true, "awaitPromise": await_promise,
            "timeout": self.deadline.saturating_duration_since(Instant::now()).as_millis() as u64
        }), move |reply| {
            done(reply.filter(|value| target.active() && value.get("exceptionDetails").is_none())
                .and_then(|mut value| value.pointer_mut("/result/value").map(Value::take)));
        });
    }

    fn main_frame(
        &self,
        expected: &url::Url,
        done: impl FnOnce(Option<(String, String)>) + 'static,
    ) {
        let mut expected = expected.clone();
        expected.set_fragment(None);
        self.command("Page.getFrameTree", json!({}), move |tree| {
            let loader = tree.and_then(|tree| {
                let frame = tree.pointer("/frameTree/frame")?;
                let mut url = http_url(frame.get("url")?.as_str()?)?;
                url.set_fragment(None);
                let loader = frame.get("loaderId")?.as_str()?;
                let id = frame.get("id")?.as_str()?;
                (url == expected && !loader.is_empty() && !id.is_empty())
                    .then(|| (id.to_owned(), loader.to_owned()))
            });
            done(loader);
        });
    }
}

const DOM_GUARDS: &str = r#"
const frame = 'iframe,frame,embed,object';
const credential = el => el.closest(sensitive + ',' + frame) ||
    (el instanceof HTMLInputElement && el.form?.querySelector(sensitive)) ||
    (el.closest('label')?.control?.matches(sensitive));
const onscreen = el => {
    const r = el.getBoundingClientRect();
    const style = getComputedStyle(el);
    return r.width > 0 && r.height > 0 && r.bottom > 0 && r.right > 0 &&
        r.top < innerHeight && r.left < innerWidth &&
        style.visibility === 'visible' && style.display !== 'none';
};
const matches = selector => document.querySelectorAll(selector);
const refEligible = el => el?.isConnected && el.ownerDocument === document &&
    onscreen(el) && !credential(el) && (el.checkVisibility?.({checkOpacity:true}) ?? true);
const resolveRef = ref => {
    if (window.__zeusQaRefUrl !== location.href) return null;
    const el = window.__zeusQaRefs?.get(ref);
    return refEligible(el) ? el : null;
};
"#;

fn script(recipe: &str, args: Value) -> String {
    format!(
        "((a,sensitive) => {{{DOM_GUARDS}{recipe}}})({args},{})",
        json!(CREDENTIAL)
    )
}

const SELECTOR_CLICK: &str = r#"
const coordinates = el => {
    const r = el.getBoundingClientRect();
    const x = (Math.max(0, r.left) + Math.min(innerWidth, r.right)) / 2;
    const y = (Math.max(0, r.top) + Math.min(innerHeight, r.bottom)) / 2;
    const hit = document.elementFromPoint(x,y);
    if (credential(el) || !hit || credential(hit) || hit.shadowRoot || !el.contains(hit)) return null;
    return {x,y};
};
if (a.ref !== undefined) {
    const el = resolveRef(a.ref);
    return el ? coordinates(el) : null;
}
for (const el of matches(a.selector)) {
    if (onscreen(el)) return coordinates(el);
}
return null;
"#;

const POINT_CLICK: &str = r#"
const hit = document.elementFromPoint(a.x,a.y);
return hit && !credential(hit) && !hit.shadowRoot ? a : null;
"#;

const FOCUS: &str = r#"
const el = a.ref === undefined ? document.querySelector(a.selector) : resolveRef(a.ref);
if (!el || !onscreen(el) || credential(el) ||
    !(el instanceof HTMLTextAreaElement ||
      el instanceof HTMLInputElement && ['text','search','url','tel','email','number'].includes(el.type)) ||
    el.disabled || el.readOnly || el.form?.querySelector(sensitive)) return false;
el.focus({preventScroll:true});
return document.activeElement === el && !credential(el) &&
    !el.form?.querySelector(sensitive) && !(el instanceof HTMLInputElement && el.type === 'password');
"#;

const KEY_TARGET: &str = r#"
const el = document.activeElement;
if (!el || credential(el) || el.shadowRoot || el.closest('form,[contenteditable],input,textarea,select')) return false;
if (/(?:^|\.)(?:accounts|login|auth|checkout|payments?)\./i.test(location.hostname) ||
    /(?:^|[/_-])(?:login|log-in|signin|sign-in|checkout|payment|oauth|password|2fa)(?:$|[/_-])/i.test(location.pathname)) return false;
if (a.key !== 'Enter') return true;
return el instanceof HTMLAnchorElement && /^https?:$/.test(el.protocol) &&
    !el.username && !el.password && !el.hasAttribute('download') &&
    !/(?:^|[/_.-])(?:checkout|payments?|purchase|buy)(?:$|[/_.-])/i.test(el.hostname + el.pathname);
"#;

const AX_SNAPSHOT: &str = r#"
const refs = window.__zeusQaRefs = new Map();
window.__zeusQaRefUrl = location.href;
const elements = [];
const selector = 'a[href],button,[role="button"],[role="link"],[role="tab"],' +
    '[role="menuitem"],[role="textbox"],[role="searchbox"],input:not([type="hidden"]),' +
    'textarea,select,summary,video,h1,h2,h3,[data-video-id]';
const nativeRole = {
    a:'link', button:'button', textarea:'textbox', select:'combobox', summary:'button',
    h1:'heading', h2:'heading', h3:'heading', video:'video'
};
const inputRole = {
    button:'button', submit:'button', reset:'button', image:'button', checkbox:'checkbox',
    radio:'radio', range:'slider', number:'spinbutton', search:'searchbox'
};
const crop = (text, max) => text.slice(0,max).toWellFormed();
const normalize = text => crop(text, 480).replace(/\s+/g, ' ').trim();
const privateText = sensitive + ',textarea,select,[contenteditable]';
const textOf = el => el && !el.matches('input') &&
    !el.closest(privateText) && !el.querySelector(privateText)
    ? normalize(el.textContent ?? '') : '';
for (const el of matches(selector)) {
    if (elements.length === a.limit) break;
    if (!refEligible(el)) continue;
    const tag = el.localName;
    const implicit = tag === 'input' ? inputRole[el.type] ?? 'textbox' :
        tag === 'select' && (el.multiple || el.size > 1) ? 'listbox' :
        Object.hasOwn(nativeRole,tag) ? nativeRole[tag] : 'generic';
    const role = normalize(el.getAttribute('role') ?? '').split(' ')[0] || implicit;
    const ids = crop(el.getAttribute('aria-labelledby') ?? '', 512).trim().split(/\s+/).slice(0, 8);
    const labelledBy = ids.map(id => textOf(document.getElementById(id))).filter(Boolean).join(' ');
    const label = el.labels?.length ? textOf(el.labels[0]) : '';
    const name = labelledBy || normalize(el.getAttribute('aria-label') ?? '') || label ||
        textOf(el) || normalize(el.getAttribute('alt') ?? el.getAttribute('title') ??
            el.getAttribute('placeholder') ?? '');
    const {x,y,width:w,height:h} = el.getBoundingClientRect();
    const ref = 'e' + (elements.length + 1);
    refs.set(ref, el);
    elements.push({ref, role:crop(role,40), tag:crop(tag,40), name:crop(name,160),
        rect:{x:Math.round(x), y:Math.round(y), w:Math.round(w), h:Math.round(h)}});
}
return {ok:true, action:'ax_snapshot', url:location.origin + location.pathname,
    title:crop(document.title,160), ready_state:document.readyState, elements};
"#;

const WAIT_FOR_SELECTOR: &str = r#"
const started = performance.now();
const check = () => {
    const el = document.querySelector(a.selector);
    if (!el || credential(el)) return null;
    const {x,y,width:w,height:h} = el.getBoundingClientRect();
    if (a.visible && !(w > 0 && h > 0 && getComputedStyle(el).visibility !== 'hidden')) return null;
    return {x,y,w,h};
};
const matched = (rect, elapsed_ms) =>
    ({ok:true, action:'wait_for_selector', matched:true, elapsed_ms, rect});
const immediate = check();
if (immediate) return matched(immediate, 0);
return new Promise(resolve => {
    let timeout, interval;
    const finish = rect => {
        observer.disconnect();
        clearTimeout(timeout);
        clearInterval(interval);
        const elapsed = Math.round(performance.now() - started);
        resolve(rect ? matched(rect, elapsed) : {
            ok:false, action:'wait_for_selector', matched:false, timed_out:true, elapsed_ms:elapsed
        });
    };
    const probe = () => {
        const rect = check();
        if (rect) finish(rect);
    };
    const observer = new MutationObserver(probe);
    observer.observe(document.documentElement || document,
        {childList:true, subtree:true, attributes:true});
    timeout = setTimeout(() => finish(check()), a.timeout_ms);
    interval = setInterval(probe, 100);
});
"#;

const QUERY: &str = r#"
const elements = [];
const privateContent = 'input,textarea,select,form,[contenteditable],script,style,template';
const attribute = (el, name, length) => el.getAttribute(name)?.slice(0,length) ?? null;
const link = (el, name) => {
    const raw = el.getAttribute(name);
    if (!raw) return null;
    try {
        const url = new URL(raw, document.baseURI);
        if (url.protocol !== 'http:' && url.protocol !== 'https:') return null;
        return (url.origin + url.pathname).slice(0,512);
    } catch { return null; }
};
for (const el of matches(a.selector)) {
    if (credential(el) || el.closest(privateContent)) continue;
    const {x,y,width:w,height:h} = el.getBoundingClientRect();
    const visible = onscreen(el);
    const text = !visible || el.querySelector(privateContent)
        ? '' : el.innerText?.slice(0,300) ?? '';
    elements.push({tag:el.localName.slice(0,40), id:visible ? el.id.slice(0,120) : '',
        className:visible ? attribute(el,'class',120) ?? '' : '', text,
        href:visible ? link(el,'href') : null, visible, rect:{x,y,w,h},
        role:visible ? attribute(el,'role',120) : null,
        'aria-label':visible ? attribute(el,'aria-label',300) : null,
        'data-video-id':visible ? attribute(el,'data-video-id',120) : null,
        src:visible ? link(el,'src') : null});
    if (elements.length >= a.limit) break;
}
return elements;
"#;

fn query_payload(raw: Value, limit: usize) -> Option<Value> {
    let mut elements = Vec::new();
    for item in raw.as_array()?.iter().take(limit) {
        let text = |key: &str, count| -> Option<String> {
            Some(item.get(key)?.as_str()?.chars().take(count).collect())
        };
        let tag = text("tag", 40)?;
        if [
            "input", "textarea", "select", "form", "script", "style", "template", "iframe",
            "object", "embed",
        ]
        .iter()
        .any(|name| tag.eq_ignore_ascii_case(name))
        {
            continue;
        }
        let rect = item.get("rect")?;
        let link = |key| origin_path(item.get(key)?.as_str()?);
        elements.push(json!({
            "tag": tag, "id": text("id", 120)?, "className": text("className", 120)?,
            "text": text("text", 300)?, "href": link("href"), "visible": item.get("visible")?.as_bool()?,
            "role": text("role", 120), "aria-label": text("aria-label", 300),
            "data-video-id": text("data-video-id", 120), "src": link("src"),
            "rect": {
                "x": rect.get("x")?.as_f64()?, "y": rect.get("y")?.as_f64()?,
                "w": rect.get("w")?.as_f64()?, "h": rect.get("h")?.as_f64()?,
            }
        }));
    }
    bounded(
        json!({"ok":true,"action":"query_dom","elements":elements}),
        &["elements"],
        MAX_OUTPUT_BYTES,
    )
}

pub(crate) fn failure(stage: &'static str, reason: &'static str) -> Option<Value> {
    Some(failure_payload(stage, reason))
}

pub(crate) fn failure_payload(stage: &'static str, reason: &'static str) -> Value {
    json!({"ok":false,"runner_ok":false,"failure_stage":stage,"failure_reason":reason})
}

fn sample_failure(target: &Target, stage: &'static str, reason: &'static str) -> Option<Value> {
    if !(target.current)() {
        failure("scope_changed", "document_or_permission_changed")
    } else {
        failure(stage, reason)
    }
}

fn unavailable(diagnostics: &mut Value, reason: &'static str) {
    let reasons = &mut diagnostics["unavailable_reasons"];
    if let Some(reasons) = reasons.as_array_mut() {
        reasons.push(json!(reason));
    } else {
        *reasons = json!([reason]);
    }
}

fn mark_zero_events(diagnostics: &mut Value) {
    diagnostics["degraded"] = json!(true);
    diagnostics["degraded_reasons"] = json!(["zero_events_captured"]);
}

fn add_navigation(payload: &mut Value, raw: &Value, transitions: Vec<Value>, fresh_reload: bool) {
    let seq = raw["spa_nav_seq"].as_u64();
    payload["page_session_id"] = json!(page_session_id(&raw["page_session_id"]));
    payload["spa_nav_seq"] = json!(seq);
    payload["navigation_kind"] = json!(if !transitions.is_empty()
        || (!fresh_reload && seq.is_some_and(|n| n > 0))
    {
        "spa_transition"
    } else {
        "full_load"
    });
    payload["spa_transitions"] = json!(transitions);
}

const INIT_PROTECT_COUNT: usize = 16;

fn bounded(mut value: Value, arrays: &[&str], max_bytes: usize) -> Option<Value> {
    if value.get("collector_loss_audit").is_some() {
        if !value["collector_loss_audit"].is_object() {
            value["collector_loss_audit"] = json!({});
        }
        for &key in arrays {
            let rows = if key == "media_pipeline" {
                &value[key]["events"]
            } else {
                &value[key]
            };
            if let Some(rows) = rows.as_array() {
                let preserved = rows.len().min(INIT_PROTECT_COUNT);
                if value["collector_loss_audit"].get(key).is_none() {
                    value["collector_loss_audit"][key] = output_loss(0, preserved);
                }
            }
        }
    }
    let mut bytes = value.to_string().len();
    if bytes <= max_bytes {
        return Some(value);
    }
    value["truncated"] = json!(true);
    for &key in arrays {
        let counter = match key {
            "network_events" | "early_network_events" => Some("dropped_responses"),
            "network_failures" => Some("dropped_failures"),
            _ => None,
        };
        if counter == Some("dropped_responses") {
            // Preserve response rows and their causal IDs before dropping whole rows.
            keep_response_rows(&mut value, key, max_bytes);
            bytes = value.to_string().len();
        }
        while bytes > max_bytes {
            let items = if key == "media_pipeline" {
                &value[key][media_pipeline_drop_field(&value[key])]
            } else {
                &value[key]
            };
            let Some(items) = items.as_array().filter(|items| !items.is_empty()) else {
                break;
            };
            let protected = if key == "media_pipeline" {
                let pipeline = &value[key];
                if media_pipeline_drop_field(pipeline) == "events" {
                    INIT_PROTECT_COUNT
                        .max(pipeline["init_events_preserved"].as_u64().unwrap_or(0) as usize)
                } else {
                    INIT_PROTECT_COUNT
                }
            } else {
                INIT_PROTECT_COUNT
            };
            let index = if items.len() > protected {
                protected
            } else {
                items.len() - 1
            };
            let last = &items[index];
            let item_bytes = last.to_string().len() + usize::from(items.len() > 1);
            let response_epoch = last["response_epoch_ms"].as_u64();
            let scriptlet_drop = (key == "scriptlet_trace").then(|| {
                let epoch = last["epoch_ms"].as_u64();
                (
                    last["repeat_count"].as_u64().unwrap_or(1),
                    last["first_epoch_ms"].as_u64().or(epoch),
                    last["last_epoch_ms"].as_u64().or(epoch),
                )
            });
            if key == "media_pipeline" {
                let field = media_pipeline_drop_field(&value[key]);
                if let Some(rows) = value[key][field].as_array_mut() {
                    rows[index..].rotate_left(1);
                }
                drop_media_pipeline_event(&mut value[key]);
            } else if let Some(items) = value[key].as_array_mut() {
                items.remove(index);
            }
            let rows = if key == "media_pipeline" {
                &value[key]["events"]
            } else {
                &value[key]
            };
            let preserved = rows
                .as_array()
                .map_or(0, |rows| rows.len().min(INIT_PROTECT_COUNT));
            let previous = value["collector_loss_audit"][key]["dropped_events_count"]
                .as_u64()
                .unwrap_or(0);
            value["collector_loss_audit"][key] = output_loss(previous.saturating_add(1), preserved);
            if let Some((count, first, last)) = scriptlet_drop {
                let dropped = value["scriptlet_trace_dropped"].as_u64().unwrap_or(0);
                value["scriptlet_trace_dropped"] = json!(dropped.saturating_add(count));
                for epoch in first.into_iter().chain(last) {
                    include_dropped_epoch(&mut value["scriptlet_trace_dropped_range"], epoch);
                }
                value["observer_diagnostics"]["scriptlet_trace_dropped"] =
                    value["scriptlet_trace_dropped"].clone();
                value["observer_diagnostics"]["scriptlet_trace_dropped_range"] =
                    value["scriptlet_trace_dropped_range"].clone();
            }
            if let Some(dropped) =
                counter.and_then(|field| value.get_mut("observer_diagnostics")?.get_mut(field))
            {
                *dropped = json!(dropped.as_u64().unwrap_or(0) + 1);
            }
            if let Some(epoch) = response_epoch.filter(|_| counter == Some("dropped_responses")) {
                if let Some(diagnostics) = value.get_mut("observer_diagnostics") {
                    include_dropped_epoch(&mut diagnostics["dropped_responses_range"], epoch);
                }
            }
            if let Some(completeness) = value
                .get_mut("completeness")
                .filter(|entry| entry.is_object())
            {
                let dropped = &mut completeness["output_dropped_counts"][key];
                *dropped = json!(dropped.as_u64().unwrap_or(0) + 1);
                completeness["truncated"] = json!(true);
            }
            // A removed item accounts for its JSON and the separator. The
            // counters can add bytes, so verify the size before returning.
            bytes = bytes.saturating_sub(item_bytes);
            if bytes <= max_bytes {
                bytes = value.to_string().len();
            }
        }
        if bytes <= max_bytes {
            return Some(value);
        }
    }
    unavailable(&mut value["observer_diagnostics"], "output_budget_exceeded");
    Some(value)
}

fn output_loss(dropped: u64, preserved: usize) -> Value {
    json!({
        "dropped_events_count": dropped,
        "init_events_preserved": preserved,
        "truncated_fields_count": 0,
        "omitted_fields": [],
    })
}

fn keep_response_rows(payload: &mut Value, key: &str, max_bytes: usize) {
    let Some(rows) = payload[key].as_array().filter(|rows| !rows.is_empty()) else {
        return;
    };
    let bytes = payload.to_string().len();
    if bytes <= max_bytes {
        return;
    }
    let fixed_bytes = bytes - (payload[key].to_string().len() - 2);
    // Reserve room for the detail-truncation marker and JSON separators.
    let row_budget = max_bytes.saturating_sub(fixed_bytes + 64) / rows.len();
    // The causal IDs and timestamps fit within this minimum per-row budget.
    if row_budget < 512 {
        return;
    }
    for row in payload[key].as_array_mut().expect("checked response rows") {
        if row.to_string().len() < row_budget {
            continue;
        }
        let mut compact = serde_json::Map::new();
        let mut bytes = 3; // Braces and a separator between response rows.
        for key in [
            "request_id",
            "event_id",
            "parent_event_id",
            "causal_certainty",
            "async_stack_source",
            "nav_id",
            "epoch_ms",
            "started_epoch_ms",
            "response_epoch_ms",
            "finished_epoch_ms",
            "status",
            "method",
            "url",
            "t_ms",
            "encoded_data_length",
            "media_role",
            "mime_type",
            "response_origin",
            "failure_source",
            "timestamp_adjustments",
            "timing",
            "query_class",
            "initiator_type",
            "initiator_url",
            "initiator_stack",
        ] {
            if let Some(field) = row.get(key) {
                let field_bytes = key.len() + field.to_string().len() + 4;
                if bytes + field_bytes <= row_budget {
                    compact.insert(key.to_owned(), field.clone());
                    bytes += field_bytes;
                }
            }
        }
        *row = Value::Object(compact);
    }
    payload["observer_diagnostics"]["response_details_truncated"] = json!(true);
}

fn snapshot_payload(mut value: Value) -> Option<Value> {
    value["url"] = json!(origin_path(value.get("url")?.as_str()?));
    redact_sensitive_json(&mut value);
    bounded(value, &["elements"], MAX_OUTPUT_BYTES)
}

fn action_after(target: Target, context: i64, done: Done) -> Done {
    Box::new(move |result| {
        let Some(mut result) = result else {
            done(None);
            return;
        };
        let sample = target.clone();
        // Sample the existing document once. If it was replaced, the native
        // Source still supplies the address without reading the new DOM.
        target.evaluate(
            context,
            "({title:document.title.slice(0,160).toWellFormed(), ready_state:document.readyState})"
                .into(),
            false,
            move |state| {
                let mut after = state.unwrap_or_else(|| json!({"title":null,"ready_state":null}));
                after["url"] = json!(sample.url());
                redact_sensitive_json(&mut after);
                result["after"] = after;
                done(Some(result));
            },
        );
    })
}

fn click(target: Target, coordinates: Option<Value>, done: Done) {
    let Some((x, y)) = coordinates.as_ref().and_then(point) else {
        done(None);
        return;
    };
    let mouse = move |event, buttons| {
        json!({
            "type":event, "x":x, "y":y, "button":"left", "buttons":buttons, "clickCount":1
        })
    };
    let release = target.clone();
    // WebView2 can process concurrent protocol commands out of order.
    target.command(
        "Input.dispatchMouseEvent",
        mouse("mousePressed", 1),
        move |reply| {
            if reply.is_none() {
                done(None);
                return;
            }
            release.command(
                "Input.dispatchMouseEvent",
                mouse("mouseReleased", 0),
                move |reply| {
                    done(reply.map(|_| json!({"ok":true,"action":"click","x":x,"y":y})));
                },
            );
        },
    );
}

const SCREENSHOT_AREA: &str = r#"
let el = null;
if (a.selector !== undefined) el = document.querySelector(a.selector);
if (a.ref !== undefined && window.__zeusQaRefUrl === location.href) {
    el = window.__zeusQaRefs?.get(a.ref);
}
if ((a.selector !== undefined || a.ref !== undefined) &&
    (!el?.isConnected || el.ownerDocument !== document)) return 'element_not_found';

const blocked = (reason, node) => ({
    __zeus_screenshot_error: 'sensitive_control_blocked',
    diagnostic_reason: reason, diagnostic_tag: node?.localName?.toLowerCase() ?? null
});
// Pixels cannot be scrubbed by JSON redaction. Check overlap against the
// actual clip, including the portions outside the viewport.
if (/(?:^|\.)(?:accounts|login|auth|checkout|payments?)\./i.test(location.hostname) ||
    /(?:^|[/_-])(?:login|log-in|signin|sign-in|checkout|payment|oauth|password|2fa)(?:$|[/_-])/i.test(location.pathname)) return blocked('sensitive_url');
const privatePixels = sensitive + ',[autocomplete^="cc-" i],[autocomplete~="webauthn" i],' +
    'input[type=email i],input[type=tel i],textarea,[contenteditable],iframe,frame,embed,object,' +
    'input[name*="token" i],input[name*="password" i],input[name*="otp" i]';
if (el && (credential(el) || el.closest(privatePixels))) return blocked('target_sensitive', el);
if (el && getComputedStyle(el).visibility !== 'visible') return 'zero_size';
const r = el ? el.getBoundingClientRect() : a.rect ?
    {left:a.rect.x-scrollX, top:a.rect.y-scrollY,
     right:a.rect.x+a.rect.width-scrollX, bottom:a.rect.y+a.rect.height-scrollY} :
    {left:0, top:0, right:innerWidth, bottom:innerHeight};
const beyond = a.capture_beyond_viewport;
const left = Math.max(r.left, beyond ? -scrollX : 0);
const top = Math.max(r.top, beyond ? -scrollY : 0);
const right = beyond ? r.right : Math.min(r.right,innerWidth);
const bottom = beyond ? r.bottom : Math.min(r.bottom,innerHeight);
if (right <= left || bottom <= top) return 'zero_size';
const width = right-left, height = bottom-top;
if (width > 32768 || height > 32768 || width*height*devicePixelRatio**2 > 32*1024*1024) {
    return 'size_limit_exceeded';
}
const overlaps = node => {
    const box = node.getBoundingClientRect();
    return box.right > left && box.left < right && box.bottom > top && box.top < bottom &&
        getComputedStyle(node).visibility !== 'hidden';
};
let checked = 0;
const roots = [document];
for (let i = 0; i < roots.length; i++) {
    for (const node of roots[i].querySelectorAll(privatePixels + ',label')) {
        if (++checked > 500) return blocked('scan_limit_exceeded');
        if ((node.localName !== 'label' || node.control?.matches(privatePixels)) &&
            overlaps(node)) return blocked('overlap_sensitive', node);
    }
    for (const node of roots[i].querySelectorAll('*')) {
        if (node.shadowRoot) roots.push(node.shadowRoot);
    }
}
return {x:left + scrollX, y:top + scrollY, width, height, scale:1};
"#;

type ScreenshotArchive = Rc<crate::ZeusScreenshotArchive>;

fn screenshot_region_stable(before: &Value, after: &Value) -> bool {
    [before, after]
        .iter()
        .all(|area| area.is_object() && area.get("__zeus_screenshot_error").is_none())
        && ["x", "y", "width", "height", "scale"].iter().all(|&key| {
            let (Some(a), Some(b)) = (before[key].as_f64(), after[key].as_f64()) else {
                return false;
            };
            a.is_finite()
                && b.is_finite()
                && if key == "scale" {
                    a == b
                } else {
                    (a - b).abs() <= 2.0
                }
        })
}

fn screenshot_failure_with_detail(kind: &str, beyond: bool, detail: Option<&str>) -> Value {
    let error = match kind {
        "sensitive_control_blocked" => {
            "Screenshot region overlaps sensitive controls or an unchecked embedded document."
        }
        "element_not_found" => "Screenshot target was not found in the current document.",
        "zero_size" => "Screenshot region has no capturable area.",
        "size_limit_exceeded" => "Screenshot exceeds the allowed pixel or image byte limit.",
        _ => "Screenshot capture could not be confirmed.",
    };
    let mut out = json!({"ok":false,"action":"screenshot","screenshot_error_kind":kind,
        "capture_beyond_viewport":beyond,"error":error});
    if let Some(detail) = detail {
        let key = if kind == "sensitive_control_blocked" {
            "diagnostic_reason"
        } else {
            "diagnostic_stage"
        };
        out[key] = json!(detail);
    }
    out
}

fn screenshot_area_failure(area: Option<&Value>, beyond: bool, stage: &str) -> Value {
    if let Some(area) = area.filter(|a| a["__zeus_screenshot_error"] == "sensitive_control_blocked")
    {
        let reason = area["diagnostic_reason"].as_str().filter(|s| {
            matches!(
                *s,
                "sensitive_url" | "target_sensitive" | "overlap_sensitive" | "scan_limit_exceeded"
            )
        });
        let mut out = screenshot_failure_with_detail("sensitive_control_blocked", beyond, reason);
        out["diagnostic_tag"] = json!(area["diagnostic_tag"].as_str().filter(|tag| !tag
            .is_empty()
            && tag.len() <= 64
            && tag
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')));
        return out;
    }
    match area.and_then(Value::as_str) {
        Some(
            kind @ ("element_not_found"
            | "zero_size"
            | "size_limit_exceeded"
            | "sensitive_control_blocked"),
        ) => screenshot_failure_with_detail(kind, beyond, None),
        _ => screenshot_failure_with_detail("capture_failed", beyond, Some(stage)),
    }
}

fn screenshot_params(format: &str, quality: u8, clip: Option<&Value>, beyond: bool) -> Value {
    let mut params = json!({"format":format,"fromSurface":true,"captureBeyondViewport":beyond});
    if format == "jpeg" {
        params["quality"] = json!(quality);
    }
    if let Some(clip) = clip {
        params["clip"] = clip.clone();
    }
    params
}

fn screenshot_should_spill(encoded_len: usize, in_batch: bool) -> bool {
    in_batch || encoded_len > INLINE_SCREENSHOT_BYTES
}

fn screenshot(
    target: Target,
    context: Option<i64>,
    action: Action<'_>,
    archive: Option<ScreenshotArchive>,
    in_batch: bool,
    done: Done,
) {
    let Action::Screenshot {
        format,
        quality,
        area,
        capture_beyond_viewport: beyond,
    } = action
    else {
        unreachable!()
    };
    let mut args = json!({"capture_beyond_viewport":beyond});
    let clip = !matches!(area, ScreenshotArea::Viewport);
    match area {
        ScreenshotArea::Viewport => {}
        ScreenshotArea::Selector(selector) => args["selector"] = json!(selector),
        ScreenshotArea::Ref(reference) => args["ref"] = json!(reference),
        ScreenshotArea::Rect {
            x,
            y,
            width,
            height,
        } => args["rect"] = json!({"x":x,"y":y,"width":width,"height":height}),
    }
    let expression = script(SCREENSHOT_AREA, args);
    let capture = target.clone();
    let fail = move |stage: &str| {
        Some(screenshot_failure_with_detail(
            "capture_failed",
            beyond,
            Some(stage),
        ))
    };
    target.with_world(context, move |context| {
        let Some(context) = context else {
            done(fail("world_unavailable"));
            return;
        };
        let next = capture.clone();
        capture.evaluate(context, expression.clone(), false, move |area| {
            if !area
                .as_ref()
                .is_some_and(|area| screenshot_region_stable(area, area))
            {
                done(Some(screenshot_area_failure(
                    area.as_ref(),
                    beyond,
                    "area_eval_failed",
                )));
                return;
            }
            let area = area.expect("validated screenshot region");
            let params =
                screenshot_params(format, quality, (clip || beyond).then_some(&area), beyond);
            let current = next.clone();
            next.command("Page.captureScreenshot", params, move |reply| {
                let Some(mut reply) = reply.filter(|_| current.active()) else {
                    done(fail("cdp_capture_failed"));
                    return;
                };
                if reply["oversized"] == true {
                    done(Some(screenshot_failure_with_detail(
                        "size_limit_exceeded",
                        beyond,
                        None,
                    )));
                    return;
                }
                let encoded = reply["data"].take();
                let Some(data) = encoded.as_str().filter(|data| !data.is_empty()) else {
                    done(fail("cdp_empty_data"));
                    return;
                };
                let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(data) else {
                    done(fail("base64_decode_failed"));
                    return;
                };
                if bytes.len() > MAX_SCREENSHOT_BYTES {
                    done(Some(screenshot_failure_with_detail(
                        "size_limit_exceeded",
                        beyond,
                        None,
                    )));
                    return;
                }
                let mime = if format == "png" {
                    "image/png"
                } else {
                    "image/jpeg"
                };
                let spill = screenshot_should_spill(data.len(), in_batch);
                // Check the same region again before making captured pixels durable.
                let finish = current.clone();
                current.evaluate(context, expression, false, move |checked| {
                    if !checked
                        .as_ref()
                        .is_some_and(|after| screenshot_region_stable(&area, after))
                        || !finish.active()
                    {
                        let stage = if checked.is_none() {
                            "area_eval_failed"
                        } else {
                            "post_capture_region_changed"
                        };
                        done(Some(screenshot_area_failure(
                            checked.as_ref(),
                            beyond,
                            stage,
                        )));
                        return;
                    }
                    let mut result = json!({"ok":true,"action":"screenshot","mime":mime,
                        "mime_type":mime,"byte_len":bytes.len(),"bytes":bytes.len(),
                        "capture_beyond_viewport":beyond});
                    if let Some(archive) = archive {
                        archive(&mut result, &bytes, spill);
                    } else if spill {
                        done(fail("archive_required_for_spill"));
                        return;
                    }
                    if !spill {
                        result["base64"] = encoded;
                    }
                    done(Some(result));
                });
            });
        });
    });
}

pub(crate) fn page_action(
    view: &wry::WebView,
    args: Value,
    archive: Option<crate::ZeusScreenshotArchive>,
    deadline: Instant,
    current: impl Fn() -> bool + 'static,
    done: Done,
) {
    let core = view.webview();
    let Some(initial_url) = super::current_url_core(&core).filter(|url| http_url(url).is_some())
    else {
        done(None);
        return;
    };
    // A History API or hash navigation can preserve the native epoch while
    // invalidating the practical meaning of refs from an earlier snapshot.
    let current = move || {
        current() && super::current_url_core(&core).as_deref() == Some(initial_url.as_str())
    };
    let Some(action) = Action::parse(&args) else {
        done(None);
        return;
    };
    match action {
        Action::Batch {
            steps,
            stop_on_error,
        } => {
            page_action_batch(
                view,
                steps,
                stop_on_error,
                archive.map(Rc::new),
                deadline,
                current,
                done,
            );
        }
        action => {
            let target = Target {
                core: view.webview(),
                deadline,
                current: Rc::new(current),
            };
            if matches!(action, Action::AdblockLog) {
                done(
                    target.active().then(|| {
                        adblock_log(super::content_filter::adblock_decisions_for_view(view))
                    }),
                );
            } else {
                execute_action(target, None, action, archive.map(Rc::new), false, done);
            }
        }
    }
}

fn adblock_log(decisions: Vec<Value>) -> Value {
    json!({"ok":true,"action":"adblock_log","adblock_decisions":decisions})
}

struct ConditionWait {
    target: Target,
    expression: String,
    started: Instant,
    deadline: Instant,
    interval: Duration,
    polls: Cell<u32>,
    last: RefCell<Value>,
    done: Completion,
}

impl ConditionWait {
    fn start(target: Target, source: &str, interval_ms: u64, timeout_ms: u64, done: Done) {
        let started = Instant::now();
        let deadline = (started + Duration::from_millis(timeout_ms))
            .min(target.deadline - Duration::from_millis(50));
        Rc::new(Self {
            target,
            expression: js_expression(source, true, true),
            started,
            deadline,
            interval: Duration::from_millis(interval_ms),
            polls: Cell::new(0),
            last: RefCell::new(json!({"value_kind":"unobserved"})),
            done: Rc::new(RefCell::new(Some(done))),
        })
        .poll();
    }

    fn finish(&self, mut reply: Value, matched: bool, timed_out: bool) {
        if !(self.target.current)() {
            reply = json!({"ok":false,"value_kind":"navigation_interrupted","error_kind":"document_changed"});
        } else {
            reply["matched"] = json!(matched);
            reply["timed_out"] = json!(timed_out);
            if let Some(result) = reply
                .as_object_mut()
                .and_then(|fields| fields.remove("result"))
            {
                reply["last_value"] = result;
            }
        }
        reply["action"] = json!("wait_for_condition");
        reply["waited_ms"] = json!(self.started.elapsed().as_millis() as u64);
        reply["poll_count"] = json!(self.polls.get());
        settle(&self.done, Some(reply));
    }

    fn expire(&self) {
        let mut reply = self.last.take();
        reply["ok"] = json!(true);
        self.finish(reply, false, true);
    }

    fn poll(self: Rc<Self>) {
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() || !self.target.active() {
            self.expire();
            return;
        }
        let expired = self.clone();
        let Some(timer) = super::schedule_browser_timeout(remaining, move || expired.expire())
        else {
            self.finish(
                json!({"ok":false,"value_kind":"evaluation_unavailable"}),
                false,
                false,
            );
            return;
        };
        self.polls.set(self.polls.get() + 1);
        let next = self.clone();
        Target::command_raw(
            &self.target.core,
            "Runtime.evaluate",
            json!({"expression":self.expression,"returnByValue":true,"awaitPromise":true,
                "silent":true,"timeout":remaining.as_millis().max(1) as u64}),
            move |reply| {
                drop(timer);
                if next.done.borrow().is_none() {
                    return;
                }
                if !next.target.active() || Instant::now() >= next.deadline {
                    next.expire();
                    return;
                }
                let value = reply
                    .ok()
                    .and_then(|(_, data)| (data.len() <= MAX_REPLY_BYTES).then_some(data))
                    .and_then(|data| serde_json::from_str(&data).ok());
                let (reply, matched) = condition_poll_reply(value);
                if reply["value_kind"] == "timeout" {
                    next.expire();
                } else if reply["ok"] != true || matched {
                    next.finish(reply, matched, false);
                } else {
                    next.last.replace(reply);
                    let delay = next
                        .interval
                        .min(next.deadline.saturating_duration_since(Instant::now()));
                    if delay.is_zero() {
                        next.expire();
                        return;
                    }
                    let timer = Rc::new(RefCell::new(None));
                    let armed = timer.clone();
                    let poll = next.clone();
                    *timer.borrow_mut() = super::schedule_browser_timeout(delay, move || {
                        armed.borrow_mut().take();
                        poll.poll();
                    });
                    if timer.borrow().is_none() {
                        next.finish(
                            json!({"ok":false,"value_kind":"evaluation_unavailable"}),
                            false,
                            false,
                        );
                    }
                }
            },
        );
    }
}

fn condition_poll_reply(value: Option<Value>) -> (Value, bool) {
    let Some(value) = value else {
        return (
            json!({"ok":false,"value_kind":"evaluation_unavailable"}),
            false,
        );
    };
    let wrapped = &value["result"]["value"];
    let matched = wrapped["matched"].as_bool().unwrap_or(false);
    let mut reply = typed_eval_reply(Some(value));
    if reply["value_kind"] == "non_serializable" {
        reply["ok"] = json!(true);
    }
    (reply, matched)
}

fn execute_action(
    target: Target,
    context: Option<i64>,
    action: Action<'_>,
    archive: Option<ScreenshotArchive>,
    in_batch: bool,
    done: Done,
) {
    match action {
        Action::Screenshot { .. } => screenshot(target, context, action, archive, in_batch, done),
        Action::WaitForCondition {
            source,
            interval_ms,
            timeout_ms,
        } => {
            ConditionWait::start(target, source, interval_ms, timeout_ms, done);
        }
        Action::Wait(duration_ms) => {
            if !target.active()
                || target.deadline.saturating_duration_since(Instant::now())
                    <= Duration::from_millis(duration_ms)
            {
                done(None);
                return;
            }
            let pending = Rc::new(RefCell::new(Some(done)));
            let completion = pending.clone();
            // Retain the timer until its callback fires.
            let timer = Rc::new(RefCell::new(None));
            let armed = timer.clone();
            *timer.borrow_mut() =
                super::schedule_browser_timeout(Duration::from_millis(duration_ms), move || {
                    armed.borrow_mut().take();
                    settle(
                        &completion,
                        target
                            .active()
                            .then(|| json!({"ok":true,"action":"wait","duration_ms":duration_ms})),
                    );
                });
            if timer.borrow().is_none() {
                settle(&pending, None);
            }
        }
        Action::WaitForSelector {
            selector,
            timeout_ms,
            visible,
        } => {
            let selector = selector.to_owned();
            let wait = target.clone();
            target.with_world(context, move |context| {
                let Some(context) = context else {
                    done(None);
                    return;
                };
                let remaining_ms = wait
                    .deadline
                    .saturating_duration_since(Instant::now())
                    .as_millis() as u64;
                let timeout_ms = timeout_ms.min(remaining_ms.saturating_sub(100));
                if timeout_ms == 0 {
                    done(None);
                    return;
                }
                let expression = script(
                    WAIT_FOR_SELECTOR,
                    json!({ "selector":selector, "timeout_ms":timeout_ms, "visible":visible }),
                );
                wait.evaluate(context, expression, true, done);
            });
        }
        Action::Navigate(url) => {
            target.command("Page.navigate", json!({"url":url.as_str()}), move |reply| {
                done(
                    reply
                        .filter(|reply| {
                            reply.get("frameId").and_then(Value::as_str).is_some()
                                && reply.get("errorText").is_none()
                                && reply.get("isDownload") != Some(&Value::Bool(true))
                        })
                        .map(|_| json!({"ok":true,"action":"navigate"})),
                );
            });
        }
        Action::Reload(ignore_cache) => {
            let reload = target.clone();
            target.command("Page.getFrameTree", json!({}), move |reply| {
                let Some(loader) = reply
                    .as_ref()
                    .and_then(|reply| reply.pointer("/frameTree/frame/loaderId")?.as_str())
                    .filter(|loader| !loader.is_empty())
                else {
                    done(None);
                    return;
                };
                reload.command(
                    "Page.reload",
                    json!({"ignoreCache":ignore_cache,"loaderId":loader}),
                    move |reply| {
                        done(reply.map(|_| json!({"ok":true,"action":"reload"})));
                    },
                );
            });
        }
        Action::History { forward } => {
            let history = target.clone();
            let action = if forward { "forward" } else { "back" };
            target.command("Page.getNavigationHistory", json!({}), move |reply| {
                let entry = reply.as_ref().and_then(|reply| {
                    let index = reply["currentIndex"].as_u64()?.try_into().ok()?;
                    let index: usize = index;
                    let adjacent = if forward {
                        index.checked_add(1)?
                    } else {
                        index.checked_sub(1)?
                    };
                    reply["entries"].as_array()?.get(adjacent)
                });
                let Some(entry_id) = entry.and_then(|entry| {
                    http_url(entry["url"].as_str()?)?;
                    entry["id"].as_i64()
                }) else {
                    done(Some(
                        json!({"ok":false,"action":action,"error_kind":"history_entry_unavailable",
                        "error":"There is no adjacent ordinary web history entry."}),
                    ));
                    return;
                };
                history.command(
                    "Page.navigateToHistoryEntry",
                    json!({"entryId":entry_id}),
                    move |reply| {
                        done(reply.map(|_| json!({"ok":true,"action":action})));
                    },
                );
            });
        }
        Action::PressKey(key) => {
            let key = key.to_owned();
            let page = target.clone();
            target.with_world(context, move |context| {
                let Some(context) = context else {
                    done(None);
                    return;
                };
                let input = page.clone();
                page.evaluate(
                    context,
                    script(KEY_TARGET, json!({"key":key})),
                    false,
                    move |allowed| {
                        if allowed != Some(Value::Bool(true)) {
                            done(None);
                            return;
                        }
                        let code = key_code(&key).expect("validated key");
                        let release = input.clone();
                        input.command(
                            "Input.dispatchKeyEvent",
                            json!({
                                "type":"rawKeyDown","key":key,"windowsVirtualKeyCode":code
                            }),
                            move |reply| {
                                if reply.is_none() {
                                    done(None);
                                    return;
                                }
                                // Enter may navigate on key-down. Never send key-up into its successor.
                                if release.active() {
                                    release.command(
                                        "Input.dispatchKeyEvent",
                                        json!({
                                            "type":"keyUp","key":key,"windowsVirtualKeyCode":code
                                        }),
                                        |_| {},
                                    );
                                }
                                done(Some(json!({"ok":true,"action":"press_key"})));
                            },
                        );
                    },
                );
            });
        }
        Action::EvalJs(source) => {
            // Diagnostic scripts intentionally see page-world globals.
            if !target.active() {
                done(None);
                return;
            }
            let current = target.clone();
            let expression = js_expression(source, true, false);
            let timeout = target
                .deadline
                .saturating_duration_since(Instant::now())
                .as_millis() as u64;
            // A local deadline also covers promises that never settle.
            let pending = Rc::new(RefCell::new(Some(done)));
            let expired = pending.clone();
            let timer_target = current.clone();
            let timer = super::schedule_browser_timeout(
                Duration::from_millis(timeout.saturating_sub(50).max(1)),
                move || settle(&expired, timer_target.active().then(eval_timeout_reply)),
            );
            let complete = pending.clone();
            Target::command_raw(
                &target.core,
                "Runtime.evaluate",
                json!({
                    "expression":expression,"returnByValue":true,"awaitPromise":true,"silent":true,
                    "timeout":timeout.saturating_sub(75).max(1)
                }),
                move |reply| {
                    drop(timer);
                    if !current.active() {
                        settle(&complete, None);
                        return;
                    }
                    let value = reply
                        .ok()
                        .and_then(|(_, data)| (data.len() <= MAX_REPLY_BYTES).then_some(data))
                        .and_then(|data| serde_json::from_str(&data).ok());
                    settle(&complete, Some(typed_eval_reply(value)));
                },
            );
        }
        _ => {
            let (expression, text) = match action {
                Action::ClickPoint(x, y) => (script(POINT_CLICK, json!({"x":x,"y":y})), None),
                Action::ClickSelector(selector) => {
                    (script(SELECTOR_CLICK, json!({"selector":selector})), None)
                }
                Action::ClickRef(reference) => {
                    (script(SELECTOR_CLICK, json!({"ref":reference})), None)
                }
                Action::Type(selector, text) => (
                    script(FOCUS, json!({"selector":selector})),
                    Some(text.to_owned()),
                ),
                Action::TypeRef(reference, text) => (
                    script(FOCUS, json!({"ref":reference})),
                    Some(text.to_owned()),
                ),
                Action::AxSnapshot { limit } => (script(AX_SNAPSHOT, json!({"limit":limit})), None),
                Action::Query(selector, limit) => (
                    script(QUERY, json!({"selector":selector,"limit":limit})),
                    None,
                ),
                _ => unreachable!("navigation and reload handled above"),
            };
            let query_limit = match action {
                Action::Query(_, limit) => Some(limit),
                _ => None,
            };
            let snapshot = matches!(action, Action::AxSnapshot { .. });
            let world = target.clone();
            target.with_world(context, move |context| {
                let Some(context) = context else {
                    done(None);
                    return;
                };
                let input = world.clone();
                world.evaluate(context, expression, false, move |result| {
                    if let Some(limit) = query_limit {
                        done(result.and_then(|raw| query_payload(raw, limit)));
                    } else if snapshot {
                        done(result.and_then(snapshot_payload));
                    } else if let Some(text) = text {
                        if result != Some(Value::Bool(true)) {
                            done(None);
                            return;
                        }
                        let chars = text.chars().count();
                        let done = action_after(input.clone(), context, done);
                        input.command("Input.insertText", json!({"text":text}), move |reply| {
                            done(reply.map(|_| json!({"ok":true,"action":"type","chars":chars})));
                        });
                    } else {
                        let done = action_after(input.clone(), context, done);
                        click(input, result, done);
                    }
                });
            });
        }
    }
}

struct Batch {
    target: Target,
    context: Option<i64>,
    steps: Vec<Value>,
    stop_on_error: bool,
    archive: Option<ScreenshotArchive>,
    adblock_scope: super::content_filter::AdblockViewScope,
}

fn page_action_batch(
    view: &wry::WebView,
    steps: &[Value],
    stop_on_error: bool,
    archive: Option<ScreenshotArchive>,
    deadline: Instant,
    current: impl Fn() -> bool + 'static,
    done: Done,
) {
    let target = Target {
        core: view.webview(),
        deadline,
        current: Rc::new(current),
    };
    let mut batch = Batch {
        target: target.clone(),
        context: None,
        steps: steps.to_vec(),
        stop_on_error,
        archive,
        adblock_scope: super::content_filter::AdblockViewScope::new(view),
    };
    let needs_world = steps
        .iter()
        .take_while(|step| {
            !matches!(
                step["action"].as_str(),
                Some("navigate" | "reload" | "back" | "forward")
            )
        })
        .any(|step| {
            matches!(
                step["action"].as_str(),
                Some(
                    "click"
                        | "type"
                        | "press_key"
                        | "ax_snapshot"
                        | "query_dom"
                        | "wait_for_selector"
                        | "screenshot"
                )
            )
        });
    let start = move |context: Option<i64>| {
        if needs_world && context.is_none() {
            done(None);
            return;
        }
        batch.context = context;
        Rc::new(batch).run(Vec::new(), done);
    };
    if needs_world {
        target.world(start);
    } else {
        start(None);
    }
}

impl Batch {
    fn run(self: Rc<Self>, mut results: Vec<Value>, done: Done) {
        if !self.target.active() {
            let has_mutation = results.iter().any(|result| {
                result["ok"] == true
                    && matches!(
                        result["action"].as_str(),
                        Some("click" | "type" | "press_key")
                    )
            });
            if has_mutation {
                for entry in &mut results {
                    *entry = batch_step_receipt(entry);
                }
                done(Some(batch_reply(results, self.steps.len(), true, None)));
            } else {
                done(None);
            }
            return;
        }
        let Some(step) = self.steps.get(results.len()) else {
            done(Some(batch_reply(
                results,
                self.steps.len(),
                false,
                self.target.url(),
            )));
            return;
        };
        let action = Action::parse_inner(step, false).expect("batch steps were validated");
        let name = step["action"]
            .as_str()
            .expect("validated action")
            .to_owned();
        let navigation = matches!(
            action,
            Action::Navigate(_) | Action::Reload(_) | Action::History { .. }
        );
        let batch = self.clone();
        let started = Instant::now();
        let complete = move |result: Option<Value>| {
            let elapsed = started.elapsed().as_millis() as u64;
            if !navigation && !batch.target.active() {
                if name == "wait_for_condition" && !(batch.target.current)() {
                    for entry in &mut results {
                        *entry = batch_step_receipt(entry);
                    }
                    results.push(json!({"ok":false,"action":name,"value_kind":"navigation_interrupted",
                        "error_kind":"document_changed","duration_ms":elapsed,"epoch_ms":epoch_ms()}));
                    done(Some(batch_reply(results, batch.steps.len(), true, None)));
                    return;
                }
                if matches!(name.as_str(), "click" | "type" | "press_key") {
                    if let Some(result) = result.filter(|result| result["ok"] == true) {
                        for entry in &mut results {
                            *entry = batch_step_receipt(entry);
                        }
                        let mut receipt = batch_step_receipt(&result);
                        receipt["duration_ms"] = json!(elapsed);
                        results.push(receipt);
                        done(Some(batch_reply(results, batch.steps.len(), true, None)));
                        return;
                    }
                }
                done(None);
                return;
            }
            let mut result = result.unwrap_or_else(|| json!({
                "ok":false,"action":name,"error":"Page action was refused or could not be confirmed"
            }));
            let failed = result["ok"] != true;
            if navigation {
                // Only fixed acknowledgements may leave a replaced document.
                for entry in &mut results {
                    *entry = batch_step_receipt(entry);
                }
            }
            if let Some(fields) = result.as_object_mut() {
                fields.insert("epoch_ms".into(), json!(epoch_ms()));
                fields.insert("duration_ms".into(), json!(elapsed));
            }
            results.push(result);
            if navigation || (failed && batch.stop_on_error) {
                done(Some(batch_reply(
                    results,
                    batch.steps.len(),
                    navigation,
                    batch.target.url(),
                )));
            } else {
                batch.run(results, done);
            }
        };
        if matches!(action, Action::AdblockLog) {
            complete(Some(adblock_log(self.adblock_scope.recent())));
        } else {
            execute_action(
                self.target.clone(),
                self.context,
                action,
                self.archive.clone(),
                true,
                Box::new(complete),
            );
        }
    }
}

fn batch_step_receipt(result: &Value) -> Value {
    json!({
        "ok": result["ok"], "action": result["action"], "payload_omitted":true,
        "epoch_ms":result["epoch_ms"], "duration_ms":result["duration_ms"]
    })
}

fn batch_reply(
    mut results: Vec<Value>,
    total: usize,
    navigation: bool,
    url: Option<String>,
) -> Value {
    let completed = results.len();
    let ok = completed == total && results.iter().all(|result| result["ok"] == true);
    // Keep fixed screenshot receipts available even after a large DOM result.
    let screenshot_receipt =
        |result: &Value| result["action"] == "screenshot" && result.get("base64").is_none();
    let screenshots: usize = results
        .iter()
        .filter(|result| screenshot_receipt(result))
        .map(|result| result.to_string().len())
        .sum();
    let mut remaining = (MAX_OUTPUT_BYTES - 2048).saturating_sub(screenshots);
    for result in &mut results {
        if screenshot_receipt(result) {
            continue;
        }
        let bytes = result.to_string().len();
        if bytes > remaining {
            *result = batch_step_receipt(result);
        } else {
            remaining -= bytes;
        }
    }
    json!({
        "ok":ok, "action":"batch", "completed":completed, "total":total,
        "navigation_boundary":navigation, "results":results, "after":{"url":url}
    })
}

const LIVE_SAMPLE: &str = r#"
async duration => {
    const start = performance.now();
    const timeOrigin = performance.timeOrigin;
    const initial = new Set(performance.getEntriesByType('resource'));
    const longTasks = [];
    let observer_ms = 0;
    let observer = null;
    const collect = list => {
        const started = performance.now();
        for (const entry of list) {
            if (longTasks.length === 25) break;
            longTasks.push({start_ms:entry.startTime - start,t_ms:entry.startTime,duration_ms:entry.duration,
                epoch_ms:Math.round(timeOrigin + entry.startTime)});
        }
        observer_ms += performance.now() - started;
    };
    try {
        observer = new PerformanceObserver(list => collect(list.getEntries()));
        observer.observe({type:'longtask'});
    } catch {
        observer = null;
    }
    const waitStart = performance.now();
    await new Promise(resolve => setTimeout(resolve, duration));
    const resumed = performance.now();
    const duringWait = observer_ms;
    if (observer) {
        collect(observer.takeRecords());
        observer.disconnect();
    }
    const resources = [];
    const entries = performance.getEntriesByType('resource');
    for (let i = entries.length - 1; i >= Math.max(0, entries.length - 2500); --i) {
        const entry = entries[i];
        if (initial.has(entry) || entry.responseEnd < start) continue;
        const url = new URL(entry.name);
        if (url.protocol !== 'http:' && url.protocol !== 'https:') continue;
        resources.push({path:(url.origin + url.pathname).slice(0,512),
            t_ms:entry.responseEnd, epoch_ms:Math.round(timeOrigin + entry.responseEnd),
            duration_ms:entry.duration, status:entry.responseStatus || null});
    }
    resources.sort((a,b) => Number(b.status >= 400) - Number(a.status >= 400) ||
        b.duration_ms - a.duration_ms);
    return {resources:resources.slice(0,25), long_tasks:observer ? longTasks : null,
        page_epoch_ms:Date.now(),
        observer_ms:Math.round(waitStart - start + duringWait + performance.now() - resumed),
        clock_origin_epoch_ms:Math.round(timeOrigin),
        epoch_ms:Math.round(timeOrigin + performance.now()), sampled_ms:performance.now() - start};
}
"#;

const TIMELINE: &str = r#"((captureId) => {
    const yt = window.__zeusQaYtTimeline?.events;
    const st = window.__zeusQaScriptletTrace;
    const scriptletSummary = st?.summary;
    const scriptlet = scriptletSummary?.events ?? st?.events;
    const loss = summary => ({
        dropped_events_count:summary?.dropped_events_count,
        truncated_fields_count:summary?.truncated_fields_count,
        omitted_fields:summary?.omitted_fields,
        init_events_preserved:summary?.init_events_preserved
    });
    const pipeline = window.__zeusQaMediaPipeline;
    const nav = window.__zeusQaNavTransitions;
    const runtime = window.__zeusQaRuntimeDiag;
    const configured = captureId !== null && runtime?.capture_id === captureId;
    const timers = runtime?.long_timers_summary;
    const media = pipeline?.summary;
    return { yt, scriptlet, scriptlet_loss:loss(scriptletSummary), scriptlet_dropped: st?.dropped, scriptlet_dropped_range: st?.droppedRange,
        scriptlet_observer_overhead: st?.overhead,
        navigation: {page_session_id:nav?.page_session_id, spa_nav_seq:nav?.spa_nav_seq,
                     events:nav?.events},
        runtime_diagnostics: {long_timers:timers?.events ?? runtime?.long_timers,
                              long_timers_summary:loss(timers), total_long_timers:runtime?.total_long_timers,
                              capture_id:configured ? captureId : null,
                              min_timer_ms:configured ? runtime.min_timer_ms : null,
                              async_lifecycle:null,
                              captured_timers:configured ? runtime.captured_timers : null,
                              dropped_long_timers:runtime?.dropped_long_timers,
                              dropped_long_timers_range:runtime?.dropped_long_timers_range,
                              data_consumptions:runtime?.data_consumptions},
        media_pipeline: {...loss(media), events:media?.events ?? pipeline?.events, dropped:pipeline?.dropped,
                         dropped_range:pipeline?.dropped_range, buffer_appends_dropped:pipeline?.buffer_appends_dropped,
                         buffer_appends:pipeline?.buffer_appends, append_summary:pipeline?.append_summary} };
})"#;

fn timeline_expression(source: &str, capture_id: Option<&str>) -> String {
    format!("{source}\n({})", json!(capture_id))
}

fn metrics(raw: Value) -> Option<Value> {
    let mut metrics = serde_json::Map::new();
    for item in raw.get("metrics")?.as_array()?.iter().take(128) {
        let Some(name) = item.get("name").and_then(Value::as_str) else {
            continue;
        };
        if matches!(
            name,
            "JSHeapUsedSize"
                | "LayoutCount"
                | "RecalcStyleCount"
                | "ScriptDuration"
                | "TaskDuration"
                | "Nodes"
        ) {
            if let Some(value) = item
                .get("value")
                .and_then(Value::as_f64)
                .filter(|v| *v >= 0.0)
            {
                metrics.insert(name.into(), json!(value));
            }
        }
    }
    (!metrics.is_empty()).then_some(Value::Object(metrics))
}

fn observation_payload(raw: Value, requested_ms: u64) -> Option<Value> {
    let number = |value: &Value, key: &str| value.get(key)?.as_f64().filter(|v| *v >= 0.0);
    let resources: Vec<_> = raw
        .get("resources")?
        .as_array()?
        .iter()
        .take(25)
        .filter_map(|item| {
            let path = origin_path(item.get("path")?.as_str()?)?;
            let duration_ms = number(item, "duration_ms")?;
            let status = item
                .get("status")
                .and_then(Value::as_u64)
                .filter(|code| (100..=599).contains(code));
            Some(json!({
                "path":path,"duration_ms":duration_ms,"status":status,
                "t_ms":number(item,"t_ms"),"epoch_ms":item["epoch_ms"].as_u64(),
                "slow":duration_ms >= 500.0,"http_error":status.map(|code| code >= 400)
            }))
        })
        .collect();
    let long_tasks = raw.get("long_tasks")?.as_array().map(|items| {
        items.iter().take(25).filter_map(|item| {
            Some(json!({"start_ms":number(item,"start_ms")?, "duration_ms":number(item,"duration_ms")?,
                "t_ms":number(item,"t_ms"), "epoch_ms":item["epoch_ms"].as_u64()}))
        }).collect::<Vec<_>>()
    });
    Some(json!({
        "ok":true,"requested_ms":requested_ms,"sampled_ms":number(&raw,"sampled_ms")?,
        "clock_origin_epoch_ms":raw["clock_origin_epoch_ms"].as_u64(),
        "epoch_ms":raw["epoch_ms"].as_u64(),
        "resources":resources,"long_tasks":long_tasks
    }))
}

/// Shared with the reload witness, which can cross threads. Only the STA
/// registration owner performs removal. Reports never expose COM error text.
#[derive(Clone, Default)]
struct CleanupDiagnostics(Arc<Mutex<Vec<CleanupFailure>>>);

struct CleanupFailure {
    target: &'static str,
    hresult: Option<i32>,
    message: &'static str,
}

impl CleanupDiagnostics {
    fn record(&self, target: &'static str, hresult: Option<i32>, message: &'static str) {
        let mut failures = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if failures.len() < 16 {
            failures.push(CleanupFailure {
                target,
                hresult,
                message,
            });
        }
    }

    fn unregister(
        &self,
        token: &mut Option<i64>,
        target: &'static str,
        remove: impl FnOnce(i64) -> windows_core::Result<()>,
    ) {
        if let Some(token) = token.take() {
            if let Err(error) = remove(token) {
                self.record(
                    target,
                    Some(error.code().0),
                    "WebView2 unregistration failed",
                );
            }
        }
    }

    fn report(&self, diagnostics: &mut Value) {
        let failures = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        diagnostics["cleanup_ok"] = json!(failures.is_empty());
        diagnostics["cleanup_failures"] = Value::Array(
            failures
                .iter()
                .map(|failure| {
                    json!({
                        "target": failure.target,
                        "hresult": failure.hresult,
                        "message": failure.message,
                    })
                })
                .collect(),
        );
        if failures.is_empty() {
            return;
        }
        diagnostics["degraded"] = json!(true);
        let reason = json!("cleanup_unregister_failed");
        if !diagnostics["degraded_reasons"].is_array() {
            diagnostics["degraded_reasons"] = json!([]);
        }
        if let Some(reasons) = diagnostics["degraded_reasons"].as_array_mut() {
            if !reasons.contains(&reason) {
                reasons.push(reason);
            }
        }
    }
}

struct Receiver {
    receiver: ICoreWebView2DevToolsProtocolEventReceiver,
    token: Option<i64>,
    cleanup: CleanupDiagnostics,
}

impl Receiver {
    fn new(
        receiver: ICoreWebView2DevToolsProtocolEventReceiver,
        token: i64,
        cleanup: &CleanupDiagnostics,
    ) -> Self {
        Self {
            receiver,
            token: Some(token),
            cleanup: cleanup.clone(),
        }
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        // SAFETY: registration and removal are both on the WebView2 STA.
        self.cleanup.unregister(
            &mut self.token,
            "DevToolsProtocolEventReceived",
            |token| unsafe { self.receiver.remove_DevToolsProtocolEventReceived(token) },
        );
    }
}

thread_local! {
    static USERS: RefCell<Vec<(ICoreWebView2, &'static str)>> = const { RefCell::new(Vec::new()) };
}

/// Multiple QA collectors may share a CDP domain in one WebView.
struct Domain(ICoreWebView2, &'static str);

impl Domain {
    fn acquire(core: &ICoreWebView2, disable: &'static str) -> Self {
        USERS.with_borrow_mut(|users| users.push((core.clone(), disable)));
        Self(core.clone(), disable)
    }
}

impl Drop for Domain {
    fn drop(&mut self) {
        let last = USERS.with_borrow_mut(|users| {
            if let Some(index) = users
                .iter()
                .position(|(core, method)| *core == self.0 && *method == self.1)
            {
                users.swap_remove(index);
            }
            !users
                .iter()
                .any(|(core, method)| *core == self.0 && *method == self.1)
        });
        if last {
            Target::command_on(&self.0, self.1, json!({}), |_| {});
        }
    }
}

#[derive(Clone)]
struct TrackedResponse {
    url: String,
    status: u16,
    mime_type: String,
    ump_query: bool,
}

fn start_page_capture(
    target: &Target,
    id: Option<&str>,
    options: crate::ZeusAsyncCapture,
    duration: Duration,
    done: impl FnOnce() + 'static,
) {
    configure_page_capture(target, id, options, duration, false, move |_| done());
}

fn configure_page_capture(
    target: &Target,
    id: Option<&str>,
    options: crate::ZeusAsyncCapture,
    duration: Duration,
    track_provenance: bool,
    done: impl FnOnce(Option<String>) + 'static,
) {
    let Some(id) = id else {
        done(None);
        return;
    };
    let duration = duration.min(target.deadline.saturating_duration_since(Instant::now()));
    let expression = page_capture_script(id, options, duration, false);
    let digest = track_provenance.then(|| {
        use sha2::{Digest, Sha256};
        format!("{:x}", Sha256::digest(expression.as_bytes()))[..16].to_owned()
    });
    target.command(
        "Runtime.evaluate",
        json!({
            "expression":expression,
            "returnByValue":true,"silent":true,"timeout":duration.as_millis().max(1)
        }),
        move |reply| {
            done(digest.filter(|_| {
                reply
                    .as_ref()
                    .and_then(|value| value.pointer("/result/value"))
                    .and_then(Value::as_bool)
                    == Some(true)
            }));
        },
    );
}

fn stop_page_capture(target: &Target, id: Option<&str>) {
    if let Some(id) = id {
        // A revoked observation may retire its exact capture, without reading
        // data or stopping a newer observation in the current document.
        Target::command_on(
            &target.core,
            "Runtime.evaluate",
            json!({"expression":format!(
                "void window.__zeusQaRuntimeDiag?.stop({})", json!(id)
            ),"returnByValue":true,"silent":true,"timeout":100}),
            |_| {},
        );
    }
}

struct Observation {
    target: Target,
    done: Completion,
    console: RefCell<Vec<Value>>,
    receivers: RefCell<Vec<Receiver>>,
    cleanup: CleanupDiagnostics,
    window_start: Cell<Option<f64>>,
    observed_start: Cell<Option<u64>>,
    snapshot: RefCell<Option<Value>>,
    retain_partial: bool,
    setup_started: Instant,
    overhead: Cell<Duration>,
    clock_skew: Cell<Option<i64>>,
    console_enabled: Cell<bool>,
    performance_enabled: Cell<bool>,
    network_enabled: Cell<bool>,
    domains: RefCell<Vec<Domain>>,
    network: RefCell<Option<Rc<NetworkLease>>>,
    network_trace: RefCell<network::Trace>,
    async_capture: crate::ZeusAsyncCapture,
    page_capture_id: Option<String>,
    async_lease: RefCell<Option<async_trace::Lease>>,
    settling: Cell<bool>,
    page_drain: RefCell<Option<Rc<async_trace::PageDrain>>>,
    adblock_scope: super::content_filter::AdblockViewScope,
    loading_failed: Cell<u16>,
    capture_patterns: Vec<String>,
    body_scope: body_store::Scope,
    bodies: RefCell<BodyCaptures>,
    timer: RefCell<Option<super::ContentPolicyTimeout>>,
}

impl Observation {
    fn fail(self: &Rc<Self>, stage: &'static str, reason: &'static str) {
        if self.settling.get() || self.done.borrow().is_none() {
            return;
        }
        let mut failure = sample_failure(&self.target, stage, reason);
        if self.retain_partial {
            if let (Some(payload), Some(start)) = (&mut failure, self.observed_start.get()) {
                if let Some(snapshot) = self.snapshot.take() {
                    for key in ["resources", "long_tasks"] {
                        payload[key] = snapshot[key].clone();
                    }
                }
                let mut trace = self.network_trace.borrow_mut();
                let nav_id = trace.nav_id().to_owned();
                let network = self.network_enabled.get().then(|| trace.completeness());
                let (events, failures) = trace.take();
                drop(trace);
                payload["nav_id"] = json!(nav_id);
                payload["network_events"] = json!(events);
                payload["network_failures"] = json!(failures);
                payload["console"] = json!(self.console_enabled.get().then(|| self.console.take()));
                payload["completeness"] = json!({
                    "started_epoch_ms":start,"ended_epoch_ms":epoch_ms(),"partial":true,
                    "network":network,"stop_reason":payload["failure_reason"]
                });
                self.bodies
                    .take()
                    .store(
                        self.body_scope,
                        &nav_id,
                        None,
                        0,
                        BodyDrain {
                            waited: Duration::ZERO,
                            reason: BodyFailure::TargetLostOnNavigation,
                        },
                    )
                    .write(payload);
                failure = bounded(
                    payload.take(),
                    &[
                        "network_failures",
                        "resources",
                        "long_tasks",
                        "console",
                        "network_events",
                    ],
                    MAX_CAPTURE_BYTES - CLEANUP_REPORT_RESERVE,
                );
            }
        }
        self.settle(failure);
    }

    fn settle(self: &Rc<Self>, result: Option<Value>) {
        if self.settling.replace(true) {
            return;
        }
        self.timer.borrow_mut().take();
        self.window_start.take();
        self.snapshot.take();
        drop(self.receivers.take());
        let evidence = std::mem::take(&mut self.network_trace.borrow_mut().async_evidence);
        if self.async_capture != crate::ZeusAsyncCapture::default()
            && evidence.has_pending_continuations()
            && (self.target.current)()
        {
            let evidence = Rc::new(RefCell::new(evidence));
            let sample = self.clone();
            async_trace::drain_continuations(self.target.clone(), evidence.clone(), move || {
                if (sample.target.current)() {
                    sample.finish_settle(result, evidence.take());
                } else {
                    sample.finish_settle(
                        failure("scope_changed", "document_or_permission_changed"),
                        async_trace::Evidence::default(),
                    );
                }
            });
        } else {
            self.finish_settle(result, evidence);
        }
    }

    fn finish_settle(&self, mut result: Option<Value>, evidence: async_trace::Evidence) {
        drop(self.async_lease.take());
        stop_page_capture(&self.target, self.page_capture_id.as_deref());
        if let (Some(payload), Some(drain)) = (&mut result, self.page_drain.take()) {
            if (self.target.current)() {
                drain.attach(payload);
                if let Some(rows) = payload["_async_lifecycle_events"].as_array_mut() {
                    let trace = self.network_trace.borrow();
                    for row in rows {
                        row["nav_id"] = json!(trace.nav_id());
                    }
                }
            }
        }
        if let Some(payload) = &mut result {
            if self.async_capture != crate::ZeusAsyncCapture::default() {
                let evidence = if payload["ok"] == true || self.retain_partial {
                    evidence
                } else {
                    async_trace::Evidence::default()
                };
                evidence.attach(self.async_capture, payload);
            }
            self.cleanup.report(&mut payload["observer_diagnostics"]);
        }
        self.bodies.take();
        self.network.take();
        let domains = self.domains.take();
        drop(domains);
        settle(&self.done, result);
    }

    fn watch(self: &Rc<Self>) {
        if !self.target.active() {
            self.fail("observe_timeout", "observation_deadline_elapsed");
            return;
        }
        let sample = self.clone();
        let timer = super::schedule_browser_timeout(Duration::from_millis(50), move || {
            // The timer removes its callback before invoking it.
            sample.timer.borrow_mut().take();
            sample.watch();
        });
        if let Some(timer) = timer {
            *self.timer.borrow_mut() = Some(timer);
        } else {
            self.fail("observe_timer", "timer_registration_failed");
        }
    }

    fn listen(
        self: &Rc<Self>,
        name: &'static str,
        handler: impl Fn(&Self, f64, Option<ICoreWebView2DevToolsProtocolEventReceivedEventArgs>)
            + 'static,
    ) -> bool {
        // SAFETY: receiver lookup, registration and callbacks share this STA.
        let Ok(receiver) = (unsafe {
            self.target
                .core
                .GetDevToolsProtocolEventReceiver(&HSTRING::from(name))
        }) else {
            return false;
        };
        let sample = Rc::downgrade(self);
        let handler =
            DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
                let Some(sample) = sample.upgrade().filter(|s| s.target.active()) else {
                    return Ok(());
                };
                let start = match sample.window_start.get() {
                    Some(start) => start,
                    // Debugger.enable replays scripts before sampling starts.
                    None if async_trace::SCRIPT_EVENTS.contains(&name) => 0.0,
                    None => return Ok(()),
                };
                let entered = Instant::now();
                handler(&sample, start, args);
                sample
                    .overhead
                    .set(sample.overhead.get() + entered.elapsed());
                Ok(())
            }));
        let mut token = 0;
        // SAFETY: retain the receiver and its removal token for the window.
        if unsafe { receiver.add_DevToolsProtocolEventReceived(&handler, &mut token) }.is_err() {
            return false;
        }
        self.receivers
            .borrow_mut()
            .push(Receiver::new(receiver, token, &self.cleanup));
        true
    }

    fn start(self: &Rc<Self>, context: i64, duration_ms: u64, is_youtube: bool) {
        self.overhead.set(self.setup_started.elapsed());
        if self.async_capture.enabled {
            if let Some(id) = &self.page_capture_id {
                *self.page_drain.borrow_mut() = Some(async_trace::PageDrain::start(
                    self.target.clone(),
                    id.clone(),
                ));
            }
        }
        self.observed_start.set(Some(epoch_ms()));
        self.window_start.set(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .ok()
                .map(|duration| duration.as_secs_f64() * 1000.0),
        );
        let sample = self.clone();
        self.target.evaluate(
            context,
            format!("({LIVE_SAMPLE})({duration_ms})"),
            true,
            move |reply| {
                let drain = BodyDrainWindow::new(sample.target.deadline);
                sample.bodies.borrow_mut().close_admission(drain);
                let Some(reply) = reply else {
                    sample.fail("snapshot_eval", "evaluation_failed");
                    return;
                };
                sample
                    .clock_skew
                    .set(clock_skew_ms(&reply["page_epoch_ms"]));
                let page_overhead =
                    Duration::from_millis(reply["observer_ms"].as_u64().unwrap_or(0));
                let Some(payload) = observation_payload(reply, duration_ms) else {
                    sample.fail("snapshot_eval", "invalid_snapshot");
                    return;
                };
                if sample.retain_partial {
                    *sample.snapshot.borrow_mut() = Some(json!({
                        "resources":payload["resources"],"long_tasks":payload["long_tasks"]
                    }));
                }
                sample.overhead.set(sample.overhead.get() + page_overhead);
                let pending = sample.clone();
                drain_bodies(
                    drain,
                    sample.target.clone(),
                    move || pending.bodies.borrow().pending(),
                    move |drain| {
                        sample.window_start.take();
                        let page = sample.page_drain.borrow().clone();
                        if let Some(page) = page {
                            page.finish(move || sample.finish(payload, is_youtube, drain));
                        } else {
                            sample.finish(payload, is_youtube, drain);
                        }
                    },
                );
            },
        );
    }

    fn enable(self: &Rc<Self>, domain: &'static str, next: impl FnOnce() + 'static) {
        let sample = self.clone();
        let ready = move |ok: bool| {
            match domain {
                "Performance" => &sample.performance_enabled,
                "Runtime" => &sample.console_enabled,
                "Network" => &sample.network_enabled,
                _ => unreachable!("closed CDP domain list"),
            }
            .set(ok);
            if sample.target.active() {
                next();
            } else {
                sample.fail("cdp_enable", "observation_deadline_elapsed");
            }
        };
        if domain == "Network" {
            let buffers = network_buffers(
                self.bodies.borrow().limits,
                !self.capture_patterns.is_empty(),
            );
            let lease = Rc::new(NetworkLease::acquire(&self.target.core, buffers));
            *self.network.borrow_mut() = Some(lease.clone());
            lease.enable(ready);
            return;
        }
        let (enable, disable) = match domain {
            "Performance" => ("Performance.enable", "Performance.disable"),
            "Runtime" => ("Runtime.enable", "Runtime.disable"),
            _ => unreachable!("closed CDP domain list"),
        };
        self.domains
            .borrow_mut()
            .push(Domain::acquire(&self.target.core, disable));
        self.target
            .command(enable, json!({}), move |reply| ready(reply.is_some()));
    }

    fn finish(self: &Rc<Self>, mut payload: Value, is_youtube: bool, drain: BodyDrain) {
        let started = Instant::now();
        let sample = self.clone();
        self.target.command("Performance.getMetrics", json!({}), move |reply| {
            payload["metrics"] = json!(reply.and_then(metrics));
            let last = sample.clone();
            sample.target.command("Runtime.evaluate", json!({
                "expression":timeline_expression(TIMELINE, sample.page_capture_id.as_deref()),
                "returnByValue":true,"silent":true,
                "timeout":sample.target.deadline.saturating_duration_since(Instant::now()).as_millis() as u64
            }), move |reply| last.deliver(payload, reply, is_youtube, started, drain));
        });
    }

    fn deliver(
        self: &Rc<Self>,
        mut payload: Value,
        timeline: Option<Value>,
        is_youtube: bool,
        started: Instant,
        drain: BodyDrain,
    ) {
        if !self.target.active() {
            self.fail("timeline_eval", "observation_deadline_elapsed");
            return;
        }
        let Some(val) = timeline
            .as_ref()
            .filter(|value| value.get("exceptionDetails").is_none())
            .and_then(|value| value.pointer("/result/value"))
            .filter(|value| value.is_object())
        else {
            self.fail("timeline_eval", "evaluation_failed");
            return;
        };
        let navigation = &val["navigation"];
        let transitions = navigation_transitions(navigation);
        let nav_len = transitions.len();
        add_navigation(&mut payload, navigation, transitions, false);
        let val = Some(val);
        let yt_events = is_youtube
            .then(|| {
                val.and_then(|v| v.get("yt")?.as_array()).map(|events| {
                    events
                        .iter()
                        .take(200)
                        .filter_map(youtube_timeline_event)
                        .collect::<Vec<_>>()
                })
            })
            .flatten();
        let mut scriptlet_events: Vec<Value> = val
            .and_then(|v| v.get("scriptlet")?.as_array())
            .map(|events| {
                events
                    .iter()
                    .take(MAX_SCRIPTLET_TRACE_EVENTS)
                    .filter_map(scriptlet_trace_event)
                    .collect()
            })
            .unwrap_or_default();
        let scriptlet_dropped = val
            .and_then(|v| v.get("scriptlet_dropped")?.as_u64())
            .unwrap_or(0);
        let yt_len = yt_events.as_ref().map_or(0, Vec::len);
        let st_len = scriptlet_events.len();
        let pipeline = media_pipeline(val.map_or(&Value::Null, |v| &v["media_pipeline"]), None);
        let media_len = pipeline["events"].as_array().map_or(0, Vec::len);
        let media_dropped = pipeline["dropped"].as_u64().unwrap_or(0);
        payload["page_state"] = json!({"source":"page_observed", "latest_player_event":yt_events.as_ref().and_then(|events| events.last())});
        payload["media_pipeline"] = pipeline;
        payload["youtube_timeline"] = json!(yt_events);
        payload["scriptlet_trace_dropped"] = json!(scriptlet_dropped);
        let scriptlet_range = scriptlet_trace_dropped_range(
            val.map_or(&Value::Null, |v| &v["scriptlet_dropped_range"]),
            scriptlet_dropped,
        );
        payload["scriptlet_trace_dropped_range"] = scriptlet_range.clone();
        // Fixed classifications avoid sharing console arguments, text, stack,
        // URLs or object previews, all of which can contain credentials.
        let console_events = self.console_enabled.get().then(|| self.console.take());
        let console_len = console_events.as_ref().map_or(0, Vec::len);
        payload["console"] = json!(console_events);
        payload["network_loading_failed_events"] = json!(self
            .network_enabled
            .get()
            .then(|| self.loading_failed.get()));
        let mut trace = self.network_trace.borrow_mut();
        let network_completeness = self.network_enabled.get().then(|| trace.completeness());
        let mut runtime = capture_runtime_diagnostics(
            val.map_or(&Value::Null, |v| &v["runtime_diagnostics"]),
            None,
            self.async_capture,
            self.page_capture_id.as_deref(),
        );
        runtime["retry_summary"] = trace.retry_summary();
        let nav_id = trace.nav_id().to_owned();
        let (events, failures) = trace.take();
        drop(trace);
        correlate_data_consumptions_with_network(&mut runtime, &events);
        payload["runtime_diagnostics"] = runtime;
        correlate_scriptlet_trace_with_network(&mut scriptlet_events, &events);
        payload["scriptlet_trace"] = json!(scriptlet_events);
        if let Some(loss) = val.and_then(|v| v.get("scriptlet_loss")) {
            if loss["dropped_events_count"].is_u64() {
                let omitted: Vec<_> = ["caller_stack", "primary_caller"]
                    .into_iter()
                    .filter(|field| {
                        loss["omitted_fields"]
                            .as_array()
                            .is_some_and(|fields| fields.iter().any(|value| value == *field))
                    })
                    .collect();
                payload["scriptlet_trace_loss"] = json!({
                    "dropped_events_count": loss["dropped_events_count"].as_u64(),
                    "truncated_fields_count": loss["truncated_fields_count"].as_u64(),
                    "omitted_fields": omitted,
                    "init_events_preserved": loss["init_events_preserved"].as_u64()
                        .map(|count| count.min(st_len as u64)),
                });
            }
        }
        let net_ev_len = events.len();
        let net_fail_len = failures.len();
        let adblock = self.adblock_scope.recent();
        let adblock_len = adblock.len();
        payload["network_events"] = json!(events);
        payload["network_failures"] = json!(failures);
        payload["adblock_decisions"] = json!(adblock);
        payload["completeness"] = json!({
            "started_epoch_ms": self.observed_start.get(),
            "ended_epoch_ms": epoch_ms(),
            "clock_origin_epoch_ms": payload.get("clock_origin_epoch_ms").cloned().unwrap_or(Value::Null),
            "recorded_counts": {
                "resources": payload.get("resources").and_then(Value::as_array).map_or(0, Vec::len),
                "long_tasks": payload.get("long_tasks").and_then(Value::as_array).map_or(0, Vec::len),
                "network_events": net_ev_len,
                "network_failures": net_fail_len,
                "adblock_decisions": adblock_len,
                "scriptlet_trace": st_len,
                "youtube_timeline": yt_len,
                "media_pipeline": media_len,
                "console": console_len
            },
            "dropped_counts": {
                "scriptlet_trace": scriptlet_dropped,
                "media_pipeline": media_dropped
            },
            "truncated": media_dropped > 0 || network_completeness.as_ref().is_some_and(|network| network["truncated"] == true),
            "network": &network_completeness,
            "stop_reason": "completed"
        });
        self.settle(
            self.target
                .active()
                .then(|| {
                    let bodies = self.bodies.take().store(
                        self.body_scope,
                        &nav_id,
                        None,
                        MAX_BODY_PREVIEW_BYTES,
                        drain,
                    );
                    let (oversized, drain_diagnostics) = bodies.write(&mut payload);
                    if payload.to_string().len() > MAX_CAPTURE_BYTES {
                        if let Some(bodies) = payload["captured_bodies"].as_array_mut() {
                            for item in bodies.iter_mut().rev() {
                                if let Some(item) = item.as_object_mut() {
                                    item.remove("body");
                                    item.insert("truncated".into(), Value::Bool(true));
                                }
                            }
                            payload["truncated"] = Value::Bool(true);
                        }
                    }
                    let truncated_bodies = payload["captured_bodies"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|body| body["truncated"] == true)
                        .count();
                    payload["nav_id"] = json!(nav_id);
                    payload["observer_diagnostics"] = network::observer_diagnostics(
                        &nav_id,
                        self.clock_skew.get(),
                        self.overhead.get() + started.elapsed(),
                        network_completeness.as_ref().unwrap_or(&Value::Null),
                        truncated_bodies + oversized,
                    );
                    let diagnostics = &mut payload["observer_diagnostics"];
                    diagnostics["scriptlet_trace_dropped"] = json!(scriptlet_dropped);
                    diagnostics["scriptlet_trace_dropped_range"] = scriptlet_range;
                    diagnostics["scriptlet_observer_overhead"] = val
                        .and_then(|v| {
                            scriptlet_observer_overhead(&v["scriptlet_observer_overhead"])
                        })
                        .unwrap_or(Value::Null);
                    diagnostics["body_drain_waited_ms"] =
                        drain_diagnostics["body_drain_waited_ms"].clone();
                    diagnostics["body_in_flight_at_end"] =
                        drain_diagnostics["body_in_flight_at_end"].clone();
                    if page_session_id(&navigation["page_session_id"]).is_none() {
                        unavailable(diagnostics, "page_session_unavailable");
                    }
                    if !self.performance_enabled.get() {
                        unavailable(diagnostics, "performance_cdp_unavailable");
                    }
                    if !self.console_enabled.get() {
                        unavailable(diagnostics, "console_cdp_unavailable");
                    }
                    if !self.network_enabled.get() {
                        unavailable(diagnostics, "network_cdp_unavailable");
                    }
                    if nav_len
                        + st_len
                        + yt_len
                        + media_len
                        + console_len
                        + net_ev_len
                        + net_fail_len
                        == 0
                    {
                        mark_zero_events(diagnostics);
                    }
                    bounded(
                        payload,
                        &[
                            "network_failures",
                            "adblock_decisions",
                            "scriptlet_trace",
                            "resources",
                            "long_tasks",
                            "console",
                            "youtube_timeline",
                            "spa_transitions",
                            "media_pipeline",
                            "network_events",
                        ],
                        MAX_CAPTURE_BYTES - CLEANUP_REPORT_RESERVE,
                    )
                })
                .flatten()
                .or_else(|| {
                    sample_failure(
                        &self.target,
                        "timeline_eval",
                        "observation_deadline_elapsed",
                    )
                }),
        );
    }
}

fn console_event(raw: &str, start: f64) -> Option<Value> {
    if raw.len() > 12 * 1024 {
        return None;
    }
    let item: Value = serde_json::from_str(raw).ok()?;
    let timestamp = item.get("timestamp")?.as_f64()?;
    let elapsed_ms = timestamp - start;
    if !(0.0..=crate::ZEUS_MAX_OBSERVE_MS as f64).contains(&elapsed_ms) {
        return None;
    }
    let level = match item.get("type")?.as_str()? {
        "warning" => "warning",
        "error" | "assert" => "error",
        _ => return None,
    };
    Some(
        json!({"level":level, "at_ms":elapsed_ms.round(), "t_ms":elapsed_ms.round(), "epoch_ms":timestamp.round() as u64,"clock_origin_epoch_ms":start.round() as u64}),
    )
}

fn capture_console(
    sample: &Observation,
    start: f64,
    args: Option<ICoreWebView2DevToolsProtocolEventReceivedEventArgs>,
) {
    if sample.bodies.borrow().drain_window.is_some() {
        return;
    }
    let mut entries = sample.console.borrow_mut();
    let Some(args) = args.filter(|_| entries.len() < 25) else {
        return;
    };
    let mut params = windows_core::PWSTR::null();
    // SAFETY: WebView2 allocates the returned JSON with CoTaskMemAlloc.
    if unsafe { args.ParameterObjectAsJson(&mut params) }.is_ok() {
        if let Some(event) = console_event(&webview2_com::take_pwstr(params), start) {
            entries.push(event);
        }
    }
}

fn network_buffers(limits: ZeusBodyCaptureLimits, capture: bool) -> Buffers {
    if capture {
        Buffers {
            total: limits.network_total,
            resource: limits.network_resource,
        }
    } else {
        Buffers::default()
    }
}

fn is_text_or_json_mime(mime: &str) -> bool {
    let lower = mime.to_ascii_lowercase();
    lower.contains("json") || lower.contains("javascript") || lower.starts_with("text/")
}

fn matching_body_response(patterns: &[String], item: &Value) -> Option<(String, TrackedResponse)> {
    if patterns.is_empty() {
        return None;
    }
    let req_id = network::request_id(item)?;
    let response = &item["response"];
    let url = response["url"].as_str()?;
    let mime = response["mimeType"].as_str().unwrap_or_default();
    if !patterns.iter().any(|pattern| url.contains(pattern)) {
        return None;
    }
    let parsed = url::Url::parse(url).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    Some((
        req_id.to_owned(),
        TrackedResponse {
            url: format!(
                "{}{}",
                parsed.origin().ascii_serialization(),
                diagnostic_path(&parsed)
            )
            .chars()
            .take(512)
            .collect(),
            ump_query: parsed
                .query_pairs()
                .any(|(key, value)| key == "ump" && value == "1"),
            status: response["status"]
                .as_u64()
                .and_then(|n| u16::try_from(n).ok())
                .unwrap_or(0),
            mime_type: mime
                .split(';')
                .next()
                .unwrap_or_default()
                .chars()
                .filter(|ch| ch.is_ascii_alphanumeric() || "/+.-_".contains(*ch))
                .take(80)
                .collect(),
        },
    ))
}

const MAX_BODY_FAILURES: usize = 128;

type RawReply = Result<(Option<windows::core::Error>, String), windows::core::Error>;

#[derive(Debug)]
struct BodyReadError {
    reason: BodyFailure,
    code: Option<i64>,
    message: Option<String>,
}

impl From<BodyFailure> for BodyReadError {
    fn from(reason: BodyFailure) -> Self {
        Self {
            reason,
            code: None,
            message: None,
        }
    }
}

impl BodyReadError {
    fn webview(error: windows::core::Error) -> Self {
        Self {
            reason: BodyFailure::Webview2InternalError,
            code: Some(i64::from(error.code().0)),
            message: sanitize_body_error(&error.message()),
        }
    }
}

fn sanitize_body_error(text: &str) -> Option<String> {
    let text: String = text.chars().filter(|ch| !ch.is_control()).collect();
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    // Protocol errors may echo page values. Check the whole message before clipping.
    let lower = text.to_ascii_lowercase();
    if body_store::text_has_credentials(text)
        || [
            "bearer",
            "api_key",
            "cookie",
            "password",
            "token",
            "authorization",
            "secret",
            "credential",
            "://",
        ]
        .iter()
        .any(|marker| lower.contains(marker))
    {
        return Some("[redacted]".to_owned());
    }
    Some(text.chars().take(256).collect())
}

fn body_reply(result: RawReply, current: bool) -> Result<Value, BodyReadError> {
    if !current {
        return Err(BodyFailure::TargetLostOnNavigation.into());
    }
    let (status, data) = result.map_err(BodyReadError::webview)?;
    if data.len() > MAX_BODY_REPLY_BYTES {
        // The reply length alone cannot establish the size of the decoded body.
        return Err(status
            .map(BodyReadError::webview)
            .unwrap_or_else(|| BodyFailure::Unknown.into()));
    }
    let parsed = serde_json::from_str::<Value>(&data);
    if let Some(error) = parsed
        .as_ref()
        .ok()
        .and_then(|reply| reply["error"].as_object())
    {
        let message = error.get("message").and_then(Value::as_str);
        return Err(BodyReadError {
            reason: match message {
                Some(
                    "Request content was evicted from inspector cache"
                    | "No data found for resource with given identifier"
                    | "No resource with given identifier found",
                ) => BodyFailure::EvictedFromBuffer,
                _ => BodyFailure::CdpError,
            },
            code: error.get("code").and_then(Value::as_i64),
            message: message.and_then(sanitize_body_error),
        });
    }
    if let Some(error) = status {
        let mut error = BodyReadError::webview(error);
        if let Some(message) = parsed
            .as_ref()
            .ok()
            .and_then(Value::as_str)
            .or_else(|| {
                (parsed.is_err() && !data.trim_start().starts_with(['{', '[']))
                    .then_some(data.as_str())
            })
            .and_then(sanitize_body_error)
        {
            error.message = Some(message);
        }
        return Err(error);
    }
    parsed.map_err(|_| {
        if data.trim_start().starts_with('{') {
            BodyFailure::ParseFailed
        } else {
            BodyFailure::Unknown
        }
        .into()
    })
}

fn decode_response_body(
    mut reply: Value,
    response: &TrackedResponse,
    evidence: &mut BodyEvidence,
    max_body_bytes: usize,
) -> Result<body_store::ResponseBody, BodyFailure> {
    use body_store::ResponseBody;
    let Some(Value::String(text)) = reply.get_mut("body").map(Value::take) else {
        return Err(BodyFailure::Unknown);
    };
    let declared_ump = response.mime_type.to_ascii_lowercase().contains("ump");
    let data = if reply["base64Encoded"] == true {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(text)
            .map_err(|_| BodyFailure::ParseFailed)?;
        evidence.decoded_body_bytes = Some(bytes.len());
        if bytes.len() > max_body_bytes {
            return Err(BodyFailure::SizeOrCountLimitExceeded);
        }
        if is_text_or_json_mime(&response.mime_type) && !response.ump_query && !declared_ump {
            match String::from_utf8(bytes) {
                Ok(text) => ResponseBody::Text(text),
                Err(_) if response.mime_type.to_ascii_lowercase().contains("json") => {
                    return Err(BodyFailure::ParseFailed);
                }
                Err(error) => ResponseBody::Binary(error.into_bytes()),
            }
        } else {
            ResponseBody::Binary(bytes)
        }
    } else {
        evidence.decoded_body_bytes = Some(text.len());
        if text.len() > max_body_bytes {
            return Err(BodyFailure::SizeOrCountLimitExceeded);
        }
        if declared_ump {
            ResponseBody::Binary(text.into_bytes())
        } else {
            ResponseBody::Text(text)
        }
    };
    match data {
        ResponseBody::Text(text)
            if body_store::summary_only_text(text.as_bytes(), &response.mime_type) =>
        {
            Ok(ResponseBody::Binary(text.into_bytes()))
        }
        ResponseBody::Text(text)
            if body_store::text_has_credentials(&text)
                && serde_json::from_str::<Value>(&text).is_err() =>
        {
            Err(BodyFailure::CredentialRedacted)
        }
        data => Ok(data),
    }
}

struct BodyCandidate {
    response: TrackedResponse,
    timing: network::BodyTiming,
    evidence: BodyEvidence,
}

#[derive(Default)]
struct BodyCaptures {
    limits: ZeusBodyCaptureLimits,
    waiting: std::collections::BTreeMap<String, BodyCandidate>,
    in_flight_body_fetches: std::collections::BTreeMap<String, BodyCandidate>,
    drain_window: Option<BodyDrainWindow>,
    background_drain_waited: Option<Duration>,
    captured: Vec<(u64, String, BodyCandidate, body_store::ResponseBody)>,
    failures: Vec<(String, BodyCandidate, BodyReadError, Option<(u64, bool)>)>,
    dropped_failures: usize,
    oversized: usize,
    drain_timer_failed: bool,
}

struct BodyOutput {
    captured: Vec<Value>,
    failures: Vec<Value>,
    dropped_failures: usize,
    pending: usize,
    drain_waited_ms: u64,
    oversized: usize,
}

impl BodyOutput {
    fn write(self, payload: &mut Value) -> (usize, Value) {
        payload["captured_bodies"] = json!(self.captured);
        payload["body_capture_failures"] = json!(self.failures);
        payload["completeness"]["body_reads_pending_at_stop"] = json!(self.pending);
        payload["completeness"]["dropped_body_capture_failures"] = json!(self.dropped_failures);
        if self.dropped_failures > 0 {
            payload["completeness"]["truncated"] = json!(true);
        }
        (
            self.oversized,
            json!({
                "body_drain_waited_ms": self.drain_waited_ms,
                "body_in_flight_at_end": self.pending
            }),
        )
    }
}

impl BodyCaptures {
    fn failed(
        &mut self,
        id: String,
        candidate: BodyCandidate,
        error: impl Into<BodyReadError>,
        drain: Option<(u64, bool)>,
    ) {
        let error = error.into();
        self.oversized += usize::from(error.reason == BodyFailure::SizeOrCountLimitExceeded);
        if self.failures.len() < MAX_BODY_FAILURES {
            self.failures.push((id, candidate, error, drain));
        } else {
            self.dropped_failures += 1;
        }
    }

    fn record(&mut self, patterns: &[String], item: &Value, timing: network::BodyTiming) {
        if self.drain_window.is_some() {
            return;
        }
        if let Some((id, response)) = matching_body_response(patterns, item) {
            let candidate = BodyCandidate {
                response,
                timing,
                evidence: BodyEvidence {
                    request_sent_epoch_ms: timing
                        .request_started_epoch_ms
                        .map(|ms| ms.round() as u64),
                    response_received_epoch_ms: Some(timing.response_epoch_ms),
                    ..BodyEvidence::default()
                },
            };
            if self.waiting.len() < 32 {
                self.waiting.insert(id, candidate);
            } else {
                // The waiting queue is full. The total number of successful
                // captures and the response size are still unobserved.
                self.failed(id, candidate, BodyFailure::Unknown, None);
            }
        }
    }

    fn fail_waiting(&mut self, id: &str) {
        if self.drain_expired() {
            return;
        }
        if let Some(candidate) = self.waiting.remove(id) {
            self.failed(id.to_owned(), candidate, BodyFailure::Unknown, None);
        }
    }

    fn begin(&mut self, item: &Value, trace: &network::Trace) -> bool {
        let Some(id) = network::request_id(item) else {
            return false;
        };
        if self.drain_expired() {
            return false;
        }
        let Some(mut candidate) = self.waiting.remove(id) else {
            return false;
        };
        candidate.evidence.loading_finished_epoch_ms =
            Some(trace.body_finish_epoch(item, candidate.timing));
        candidate.evidence.encoded_data_length = network::encoded_data_length(item);
        if self.captured.len() + self.in_flight_body_fetches.len() >= MAX_CAPTURED_BODIES {
            self.failed(
                id.to_owned(),
                candidate,
                BodyFailure::SizeOrCountLimitExceeded,
                None,
            );
            return false;
        }
        candidate.evidence.body_fetch_started_epoch_ms = Some(epoch_ms());
        self.in_flight_body_fetches.insert(id.to_owned(), candidate);
        true
    }

    fn complete(&mut self, id: String, epoch: u64, reply: Result<Value, BodyReadError>) {
        if self.drain_expired() {
            return;
        }
        let Some(mut candidate) = self.in_flight_body_fetches.remove(&id) else {
            return;
        };
        candidate.evidence.body_fetch_finished_epoch_ms = Some(epoch);
        match reply.and_then(|reply| {
            decode_response_body(
                reply,
                &candidate.response,
                &mut candidate.evidence,
                self.limits.max_body_bytes,
            )
            .map_err(Into::into)
        }) {
            Ok(data) => self.captured.push((epoch, id, candidate, data)),
            Err(reason) => self.failed(id, candidate, reason, None),
        }
    }

    fn close_admission(&mut self, mut window: BodyDrainWindow) -> BodyDrainWindow {
        if let Some(prior) = self.drain_window {
            window.started = window.started.min(prior.started);
            window.cutoff = window.cutoff.min(prior.cutoff);
        }
        self.drain_window = Some(window);
        window
    }

    fn drain_expired(&self) -> bool {
        self.drain_window
            .is_some_and(|window| Instant::now() >= window.cutoff)
    }

    fn pending(&self) -> bool {
        !self.waiting.is_empty() || !self.in_flight_body_fetches.is_empty()
    }

    fn store(
        mut self,
        scope: body_store::Scope,
        nav_id: &str,
        spa: Option<&experiment::TransitionClock>,
        preview_limit: usize,
        drain: BodyDrain,
    ) -> BodyOutput {
        let pending = self.in_flight_body_fetches.len();
        let reason = if self.drain_timer_failed {
            BodyFailure::Unknown
        } else {
            drain.reason
        };
        let drain_waited_ms = self
            .background_drain_waited
            .unwrap_or(drain.waited)
            .as_millis() as u64;
        for (loading_finished, entries) in [
            (false, std::mem::take(&mut self.waiting)),
            (true, std::mem::take(&mut self.in_flight_body_fetches)),
        ] {
            for (id, candidate) in entries {
                self.failed(
                    id,
                    candidate,
                    reason,
                    Some((drain_waited_ms, loading_finished)),
                );
            }
        }
        let mut captured = Vec::new();
        for (epoch, id, candidate, data) in std::mem::take(&mut self.captured) {
            let phase = spa.map(|spa| spa.phase(candidate.timing.request_started_epoch_ms));
            let seq = spa.map(|spa| spa.seq(candidate.timing.request_started_epoch_ms));
            match body_store::capture_response(
                (scope, epoch, nav_id),
                candidate.response.clone(),
                id.clone(),
                data,
                (phase, seq),
                (
                    preview_limit,
                    self.limits.max_body_bytes,
                    candidate.evidence,
                ),
            ) {
                Ok(mut body) => {
                    if preview_limit == 0 {
                        if let Some(fields) = body.as_object_mut() {
                            fields.remove("body");
                            fields.remove("truncated");
                        }
                    }
                    captured.push(body);
                }
                Err(reason) => self.failed(id, candidate, reason, None),
            }
        }
        let failures = self
            .failures
            .into_iter()
            .map(|(id, candidate, error, drain)| {
                let response = candidate.response;
                let mut row = json!({
                    "request_id":id, "url":response.url, "status":response.status,
                    "mime_type":response.mime_type, "reason":error.reason.code()
                });
                candidate.evidence.write(&mut row);
                if let Some(code) = error.code {
                    row["cdp_error_code"] = json!(code);
                }
                if let Some(message) = error.message {
                    row["cdp_error_message"] = json!(message);
                }
                if let Some((waited, loading_finished)) = drain {
                    row["drain_waited_ms"] = json!(waited);
                    row["loading_finished"] = json!(loading_finished);
                }
                if let Some(spa) = spa {
                    spa.tag(&mut row, candidate.timing.request_started_epoch_ms);
                }
                row
            })
            .collect();
        BodyOutput {
            captured,
            failures,
            dropped_failures: self.dropped_failures,
            pending,
            drain_waited_ms,
            oversized: self.oversized,
        }
    }
}

const BODY_DRAIN_GRACE: Duration = Duration::from_millis(1500);
const BODY_DRAIN_POLL: Duration = Duration::from_millis(15);
// Keep time for the already required snapshot and final scope check.
const BODY_DRAIN_SNAPSHOT_RESERVE: Duration = Duration::from_millis(250);

struct BodyDrain {
    waited: Duration,
    reason: BodyFailure,
}

#[derive(Clone, Copy)]
struct BodyDrainWindow {
    started: Instant,
    cutoff: Instant,
}

impl BodyDrainWindow {
    fn new(deadline: Instant) -> Self {
        let started = Instant::now();
        let cutoff = (started + BODY_DRAIN_GRACE).min(
            deadline
                .checked_sub(BODY_DRAIN_SNAPSHOT_RESERVE)
                .unwrap_or(started),
        );
        Self { started, cutoff }
    }
}

fn drain_bodies(
    window: BodyDrainWindow,
    target: Target,
    pending: impl Fn() -> bool + 'static,
    done: impl FnOnce(BodyDrain) + 'static,
) {
    if !pending() {
        done(BodyDrain {
            waited: Duration::ZERO,
            reason: BodyFailure::CaptureDeadlineExceeded,
        });
        return;
    }
    let pending = move || pending() && (target.current)();
    poll_body_drain(window.started, window.cutoff, pending, done);
}

fn poll_body_drain(
    started: Instant,
    deadline: Instant,
    pending: impl Fn() -> bool + 'static,
    done: impl FnOnce(BodyDrain) + 'static,
) {
    let now = Instant::now();
    let remaining = deadline.saturating_duration_since(now);
    if !pending() || remaining.is_zero() {
        done(BodyDrain {
            waited: now.duration_since(started),
            reason: BodyFailure::CaptureDeadlineExceeded,
        });
        return;
    }
    let done = Rc::new(RefCell::new(Some(done)));
    let reply = done.clone();
    let timer = Rc::new(Cell::new(None));
    let fired = timer.clone();
    let handle = super::schedule_browser_timeout(remaining.min(BODY_DRAIN_POLL), move || {
        fired.take();
        if let Some(done) = reply.borrow_mut().take() {
            poll_body_drain(started, deadline, pending, done);
        }
    });
    if handle.is_none() {
        if let Some(done) = done.borrow_mut().take() {
            done(BodyDrain {
                waited: started.elapsed(),
                reason: BodyFailure::Unknown,
            });
        }
    }
    timer.set(handle);
}

fn capture_loading_finished(sample: &Rc<Observation>, item: &Value) {
    if sample.bodies.borrow().drain_window.is_none()
        || network::request_id(item)
            .is_some_and(|id| sample.bodies.borrow().waiting.contains_key(id))
    {
        sample.network_trace.borrow_mut().finish_request(item);
    }
    let Some(id) = network::request_id(item).filter(|_| {
        sample
            .bodies
            .borrow_mut()
            .begin(item, &sample.network_trace.borrow())
    }) else {
        return;
    };
    let id = id.to_owned();
    let obs = Rc::downgrade(sample);
    Target::command_raw(
        &sample.target.core,
        "Network.getResponseBody",
        json!({"requestId":id}),
        move |reply| {
            if let Some(obs) = obs
                .upgrade()
                .filter(|obs| Instant::now() < obs.target.deadline && obs.done.borrow().is_some())
            {
                let reply = body_reply(reply, (obs.target.current)());
                obs.bodies.borrow_mut().complete(id, epoch_ms(), reply);
            }
        },
    );
}

pub(crate) fn observe(
    view: &wry::WebView,
    duration_ms: u64,
    (capture_body_patterns, limits, retain_partial, async_capture): (
        Vec<String>,
        ZeusBodyCaptureLimits,
        bool,
        crate::ZeusAsyncCapture,
    ),
    body_scope: body_store::Scope,
    deadline: Instant,
    current: impl Fn() -> bool + 'static,
    done: Done,
) {
    let setup_started = Instant::now();
    let duration_ms = duration_ms.clamp(500, crate::ZEUS_MAX_OBSERVE_MS);
    let target = Target {
        core: view.webview(),
        deadline,
        current: Rc::new(current),
    };
    let is_youtube = view
        .url()
        .ok()
        .and_then(|url| http_url(&url))
        .is_some_and(|url| matches!(url.host_str(), Some("www.youtube.com" | "m.youtube.com")));
    let effective_patterns = if capture_body_patterns.is_empty() && is_youtube {
        vec![
            "/youtubei/v1/player".to_owned(),
            "/youtubei/v1/next".to_owned(),
        ]
    } else {
        capture_body_patterns
    };
    let sample = Rc::new(Observation {
        target,
        done: Rc::new(RefCell::new(Some(done))),
        console: RefCell::new(Vec::with_capacity(25)),
        receivers: RefCell::new(Vec::with_capacity(4)),
        cleanup: CleanupDiagnostics::default(),
        window_start: Cell::new(None),
        observed_start: Cell::new(None),
        snapshot: RefCell::default(),
        retain_partial,
        setup_started,
        overhead: Cell::new(Duration::ZERO),
        clock_skew: Cell::new(None),
        console_enabled: Cell::new(false),
        performance_enabled: Cell::new(false),
        network_enabled: Cell::new(false),
        domains: RefCell::new(Vec::new()),
        network: RefCell::default(),
        network_trace: RefCell::new(network::Trace::for_scope(
            super::content_filter::AdblockViewScope::new(view),
        )),
        adblock_scope: super::content_filter::AdblockViewScope::new(view),
        loading_failed: Cell::new(0),
        capture_patterns: effective_patterns,
        body_scope,
        async_capture,
        page_capture_id: (async_capture != crate::ZeusAsyncCapture::default()).then(next_event_id),
        async_lease: RefCell::default(),
        settling: Cell::default(),
        page_drain: RefCell::default(),
        bodies: RefCell::new(BodyCaptures {
            limits,
            ..BodyCaptures::default()
        }),
        timer: RefCell::new(None),
    });
    sample.watch();
    if sample.done.borrow().is_none() {
        return;
    }
    if async_capture != crate::ZeusAsyncCapture::default() {
        for method in async_trace::SCRIPT_EVENTS {
            sample.listen(method, move |sample, _, args| {
                if let Some(params) = network::event(args) {
                    let mut trace = sample.network_trace.borrow_mut();
                    let nav_id = trace.nav_id().to_owned();
                    trace.async_evidence.record_cdp_script(
                        method,
                        params,
                        &nav_id,
                        &sample.target.core,
                    );
                }
            });
        }
        let url = view.url().ok().and_then(|url| http_url(&url));
        if let Some(url) = url {
            let target = sample.target.clone();
            target.main_frame(&url, move |frame| {
                let Some(frame) = frame else {
                    let mut trace = sample.network_trace.borrow_mut();
                    trace.async_evidence.setup_status = Some("main_frame_unavailable");
                    trace.async_evidence.initialization_diagnostics =
                        async_trace::session_diagnostic("main_frame_unavailable");
                    drop(trace);
                    start_observation(sample, duration_ms, is_youtube);
                    return;
                };
                let target = sample.target.clone();
                async_trace::enable(
                    &target,
                    sample.cleanup.clone(),
                    async_capture.enabled,
                    move |lease, status, diagnostics| {
                        if sample.done.borrow().is_none() {
                            return;
                        }
                        sample.network_trace.borrow_mut().async_setup(
                            async_capture.enabled && status == "available",
                            (status, diagnostics),
                            frame,
                            false,
                        );
                        *sample.async_lease.borrow_mut() = lease;
                        start_observation(sample, duration_ms, is_youtube);
                    },
                );
            });
            return;
        }
        let mut trace = sample.network_trace.borrow_mut();
        trace.async_evidence.setup_status = Some("main_frame_unavailable");
        trace.async_evidence.initialization_diagnostics =
            async_trace::session_diagnostic("main_frame_unavailable");
    }
    start_observation(sample, duration_ms, is_youtube);
}

fn start_observation(pending: Rc<Observation>, duration_ms: u64, is_youtube: bool) {
    let target = pending.target.clone();
    target.world(move |context| {
        let Some(context) = context else {
            pending.fail("snapshot_eval", "isolated_world_unavailable");
            return;
        };
        let console = pending.listen("Runtime.consoleAPICalled", capture_console);
        let mut network = false;
        for method in [network::REQUEST, network::RESPONSE, network::FAILED] {
            network |= pending.listen(method, move |sample, _, args| {
                if sample.bodies.borrow().drain_window.is_some() {
                    if method == network::FAILED {
                        if let Some(id) =
                            network::event(args).as_ref().and_then(network::request_id)
                        {
                            sample.bodies.borrow_mut().fail_waiting(id);
                        }
                    }
                    return;
                }
                if method == network::FAILED {
                    sample
                        .loading_failed
                        .set(sample.loading_failed.get().saturating_add(1));
                }
                if let Some(item) = network::event(args) {
                    let timing = sample
                        .network_trace
                        .borrow_mut()
                        .record(method, &item, false);
                    if let Some(timing) = timing {
                        sample
                            .bodies
                            .borrow_mut()
                            .record(&sample.capture_patterns, &item, timing);
                    } else if method == network::FAILED {
                        if let Some(id) = network::request_id(&item) {
                            sample.bodies.borrow_mut().fail_waiting(id);
                        }
                    }
                }
            });
        }
        let pending_for_finish = Rc::downgrade(&pending);
        let network_done = pending.listen(network::FINISHED, move |_, _, args| {
            if let (Some(obs), Some(item)) = (pending_for_finish.upgrade(), network::event(args)) {
                capture_loading_finished(&obs, &item);
            }
        });
        let network = network || network_done;
        let after_performance = pending.clone();
        pending.enable("Performance", move || {
            let after_runtime = after_performance.clone();
            let enable_network = move || {
                let after_network = after_runtime.clone();
                let start = move || {
                    configure_page_capture(
                        &after_network.target,
                        after_network.page_capture_id.as_deref(),
                        after_network.async_capture,
                        Duration::from_millis(duration_ms),
                        true,
                        {
                            let sample = after_network.clone();
                            move |digest| {
                                if !sample.settling.get()
                                    && sample.done.borrow().is_some()
                                    && sample.target.active()
                                {
                                    if let Some(sha256_prefix) = digest {
                                        let mut trace = sample.network_trace.borrow_mut();
                                        let nav_id = trace.nav_id().to_owned();
                                        trace
                                            .async_evidence
                                            .record_capture_configuration(nav_id, sha256_prefix);
                                    }
                                    sample.start(context, duration_ms, is_youtube);
                                }
                            }
                        },
                    );
                };
                if network {
                    after_runtime.enable("Network", start);
                } else {
                    start();
                }
            };
            if console {
                after_performance.enable("Runtime", enable_network);
            } else {
                enable_network();
            }
        });
    });
}

const MAX_CDP_OUTPUT_BYTES: usize = 256 * 1024;
const MAX_CDP_SUBSCRIBED_EVENTS: usize = 200;

pub(crate) fn cdp_method_allowed(method: &str) -> bool {
    if method.is_empty() || method.len() > 128 {
        return false;
    }
    let Some((domain, name)) = method.split_once('.') else {
        return false;
    };
    if domain.is_empty()
        || name.is_empty()
        || !domain.bytes().all(|b| b.is_ascii_alphanumeric())
        || !name.bytes().all(|b| b.is_ascii_alphanumeric())
    {
        return false;
    }
    const BLOCKED: &[&str] = &[
        "network.enable",
        "network.disable",
        "network.configuredurablemessages",
        "network.getcookies",
        "network.getallcookies",
        "storage.getcookies",
        "network.setcookie",
        "network.setcookies",
        "network.deletecookies",
        "network.clearbrowsercookies",
        "storage.setcookies",
        "storage.clearcookies",
        "target.sendmessagetotarget",
        "target.attachtobrowsertarget",
        "target.autoattachrelated",
        "target.exposedevtoolsprotocol",
        "page.getcookies",
        "browser.close",
        "browser.crash",
        "browser.crashgpuprocess",
    ];
    let lower = method.to_ascii_lowercase();
    !BLOCKED.iter().any(|b| *b == lower)
}

pub(crate) fn cdp_domain_allowed(domain: &str) -> bool {
    !domain.is_empty() && domain.len() <= 64 && domain.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn redact_cdp_response(value: &mut Value) {
    // CDP can wrap a serialized response body in text or base64. Inspect its
    // contents before it becomes standalone, durable research evidence.
    let encoded = value["base64Encoded"] == true;
    for key in ["body", "data"] {
        if key == "data" && !encoded {
            continue;
        }
        let Some(Value::String(body)) = value.get_mut(key) else {
            continue;
        };
        let codec = base64::engine::general_purpose::STANDARD;
        let decoded;
        let text = if encoded {
            let Ok(bytes) = codec.decode(&*body) else {
                continue;
            };
            decoded = bytes;
            String::from_utf8_lossy(&decoded)
        } else {
            std::borrow::Cow::Borrowed(body.as_str())
        };
        let sanitized = if let Ok(mut json) = serde_json::from_str::<Value>(&text) {
            let original = json.to_string();
            redact_sensitive_json(&mut json);
            let redacted = json.to_string();
            (redacted != original).then_some(redacted)
        } else if body_store::text_has_credentials(&text) {
            Some("[redacted]".into())
        } else {
            None
        };
        if let Some(sanitized) = sanitized {
            *body = if encoded {
                codec.encode(sanitized)
            } else {
                sanitized
            };
        }
    }
    redact_sensitive_json(value);
}

pub(crate) fn cdp_session_id_allowed(session_id: &str) -> bool {
    !session_id.is_empty()
        && session_id.len() <= 128
        && session_id.bytes().all(|byte| byte.is_ascii_graphic())
}

fn cdp_command_reply(method: &str, session_id: Option<&str>, reply: RawReply) -> Value {
    let (hresult, data, dispatch_failed) = match reply {
        Ok((status, data)) => (status, data, false),
        Err(error) => (Some(error), String::new(), true),
    };
    let code = hresult.as_ref().map(|error| i64::from(error.code().0));
    let no_interface = i64::from(windows::Win32::Foundation::E_NOINTERFACE.0);
    let unsupported = i64::from(windows::Win32::Foundation::E_NOTIMPL.0);
    if dispatch_failed && session_id.is_some() && code == Some(no_interface) {
        return cdp_session_unavailable(method, session_id);
    }
    let parsed = (data.len() <= MAX_REPLY_BYTES)
        .then(|| serde_json::from_str::<Value>(&data).ok())
        .flatten();
    let protocol_error = parsed.as_ref().and_then(|reply| {
        reply.get("error").or_else(|| {
            (reply.get("code").is_some() && reply.get("message").is_some()).then_some(reply)
        })
    });
    let protocol_present = protocol_error.is_some();
    let protocol_code = protocol_error.and_then(|error| error["code"].as_i64());
    let protocol_message = protocol_error
        .and_then(|error| error["message"].as_str().or(error.as_str()))
        .or_else(|| parsed.as_ref().and_then(Value::as_str))
        .or_else(|| {
            (code.is_some()
                && data.len() <= MAX_REPLY_BYTES
                && parsed.is_none()
                && !data.trim_start().starts_with(['{', '[']))
            .then_some(data.as_str())
        });
    let method_not_found = protocol_message.is_some_and(|message| {
        let message = message.trim();
        message.eq_ignore_ascii_case("Method not found")
            || message == format!("'{method}' wasn't found")
    });
    let protocol_message = protocol_message.and_then(sanitize_body_error);
    if code.is_none() && !protocol_present {
        if let Some(mut result) = parsed.filter(Value::is_object) {
            redact_cdp_response(&mut result);
            return json!({"ok":true,"status":"ok","method":method,
                "session_id":session_id,"epoch_ms":epoch_ms(),"result":result});
        }
    }
    let status = if protocol_code == Some(-32601)
        || (protocol_code.is_none()
            && (method_not_found
                || matches!(code, Some(c) if c == unsupported || c == no_interface)))
    {
        "unsupported_by_webview2"
    } else {
        "failed"
    };
    let message = protocol_message.unwrap_or_else(|| {
        if code.is_some() {
            "WebView2 rejected the CDP command."
        } else if data.len() > MAX_REPLY_BYTES {
            "CDP reply exceeded the input limit."
        } else {
            "CDP returned an invalid reply."
        }
        .to_owned()
    });
    json!({"ok":false,"status":status,"method":method,"session_id":session_id,
        "cdp_error_code":protocol_code.or(code),"cdp_error_message":message,"epoch_ms":epoch_ms()})
}

fn cdp_session_unavailable(method: &str, session_id: Option<&str>) -> Value {
    json!({"ok":false,"status":"unsupported_by_webview2","reason":"session_cdp_unavailable",
        "method":method,"session_id":session_id,"epoch_ms":epoch_ms()})
}

pub(crate) fn cdp_call(
    view: &wry::WebView,
    method: String,
    params: Value,
    session_id: Option<String>,
    deadline: Instant,
    current: impl Fn() -> bool + 'static,
    done: Done,
) {
    if !cdp_method_allowed(&method)
        || !params.is_object()
        || session_id
            .as_deref()
            .is_some_and(|id| !cdp_session_id_allowed(id))
    {
        done(None);
        return;
    }
    let target = Target {
        core: view.webview(),
        deadline,
        current: Rc::new(current),
    };
    target.command_dyn(&method, params, session_id.as_deref(), done);
}

// An unavailable observation has no value. An observed empty array remains an array.
fn cdp_observation(
    reply: &Value,
    field: &str,
    valid: impl FnOnce(&Value) -> bool,
) -> (&'static str, Value) {
    if reply["status"] == "unsupported_by_webview2" {
        return ("unsupported_by_webview2", Value::Null);
    }
    match reply["result"].get(field).filter(|value| valid(value)) {
        Some(value) if reply["ok"] == true => ("ok", value.clone()),
        _ => ("failed", Value::Null),
    }
}

pub(crate) fn cdp_discover_domains(
    view: &wry::WebView,
    session_id: Option<String>,
    deadline: Instant,
    current: impl Fn() -> bool + 'static,
    done: Done,
) {
    if session_id
        .as_deref()
        .is_some_and(|id| !cdp_session_id_allowed(id))
    {
        done(None);
        return;
    }
    let target = Target {
        core: view.webview(),
        deadline,
        current: Rc::new(current),
    };
    let session_routing_supported = target.core.cast::<ICoreWebView2_11>().is_ok();
    let continuation = target.clone();
    let session = session_id.clone();
    target.command_dyn("Schema.getDomains", json!({}), session_id.as_deref(), move |domains| {
        let Some(domains) = domains else { done(None); return; };
        let (domains_status, domains) = cdp_observation(&domains, "domains", Value::is_array);
        continuation.command_dyn("Browser.getVersion", json!({}), None, move |version| {
            let Some(version) = version else { done(None); return; };
            let (version_status, _) = cdp_observation(&version, "protocolVersion", Value::is_string);
            done(Some(json!({
                "ok":true,"op":"discover_domains","epoch_ms":epoch_ms(),"session_id":session,
                "session_routing_supported":session_routing_supported,
                "domains":domains,"domains_status":domains_status,
                "browser_version":if version_status == "ok" { &version["result"] } else { &Value::Null },
                "version_status":version_status
            })));
        });
    });
}

fn context_url(raw: &str) -> Option<String> {
    // Opaque URLs (data:, javascript:, etc.) can contain arbitrary page data.
    // Blob URLs contain an inner origin and path, so sanitize those as HTTP(S).
    let (prefix, raw) = raw
        .strip_prefix("blob:")
        .map_or(("", raw), |url| ("blob:", url));
    let mut url = url::Url::parse(raw).ok()?;
    match url.scheme() {
        "http" | "https" | "ws" | "wss" => {
            url.set_password(None).ok()?;
            url.set_username("").ok()?;
            url.set_query(None);
            url.set_fragment(None);
            Some(format!("{prefix}{url}"))
        }
        "about" if prefix.is_empty() && matches!(url.path(), "blank" | "srcdoc") => {
            Some(format!("about:{}", url.path()))
        }
        _ => None,
    }
}

fn context_inventory(frame_tree: &Value, target_infos: &Value) -> Value {
    use std::collections::{HashMap, HashSet};

    let mut pending = vec![(frame_tree, None)];
    let mut frames = Vec::new();
    let mut frame_ids = HashSet::new();
    while let Some((node, parent)) = pending.pop() {
        let frame = &node["frame"];
        let Some(id) = frame["id"].as_str() else {
            continue;
        };
        frame_ids.insert(id);
        frames.push(json!({
            "frame_id":id,"parent_frame_id":parent,
            "url":frame["url"].as_str().and_then(context_url)
        }));
        if let Some(children) = node["childFrames"].as_array() {
            pending.extend(children.iter().rev().map(|node| (node, Some(id))));
        }
    }

    // Target.getTargets can report browser-wide entries. Restrict URL and ID
    // disclosure to the witnessed frame tree and targets with explicit parent links.
    let mut reachable = frame_ids;
    let mut pending = reachable.iter().copied().collect::<Vec<_>>();
    let mut by_parent = HashMap::<&str, Vec<&str>>::new();
    let infos = target_infos.as_array().map_or(&[][..], Vec::as_slice);
    for target in infos {
        let Some(id) = target["targetId"].as_str() else {
            continue;
        };
        if target["type"] == "page" {
            continue;
        }
        for field in ["parentFrameId", "parentId"] {
            if let Some(parent) = target[field].as_str() {
                by_parent.entry(parent).or_default().push(id);
            }
        }
    }
    while let Some(parent) = pending.pop() {
        if let Some(children) = by_parent.get(parent) {
            for &child in children {
                if reachable.insert(child) {
                    pending.push(child);
                }
            }
        }
    }

    let (mut oopifs, mut workers, mut service_workers, mut other) = (0, 0, 0, 0);
    let mut targets = Vec::new();
    for target in infos {
        let (Some(id), Some(kind)) = (target["targetId"].as_str(), target["type"].as_str()) else {
            continue;
        };
        if !reachable.contains(id) {
            continue;
        }
        match kind {
            "iframe" => oopifs += 1,
            "worker" | "shared_worker" => workers += 1,
            "service_worker" => service_workers += 1,
            _ => other += 1,
        }
        targets.push(json!({
            "target_id":id,"type":kind,"parent_frame_id":target["parentFrameId"].as_str(),
            "parent_target_id":target["parentId"].as_str(),"attached":target["attached"].as_bool(),
            "url":target["url"].as_str().and_then(context_url)
        }));
    }
    json!({
        "summary":{"frame_count":frame_tree.is_object().then_some(frames.len()),
            "oopif_count":target_infos.is_array().then_some(oopifs),
            "worker_count":target_infos.is_array().then_some(workers),
            "service_worker_count":target_infos.is_array().then_some(service_workers),
            "other_target_count":target_infos.is_array().then_some(other)},
        "frames":frame_tree.is_object().then_some(frames),
        "targets":target_infos.is_array().then_some(targets)
    })
}

pub(crate) fn cdp_list_contexts(
    view: &wry::WebView,
    deadline: Instant,
    current: impl Fn() -> bool + 'static,
    done: Done,
) {
    let target = Target {
        core: view.webview(),
        deadline,
        current: Rc::new(current),
    };
    let session_routing_supported = target.core.cast::<ICoreWebView2_11>().is_ok();
    let continuation = target.clone();
    target.command_dyn("Page.getFrameTree", json!({}), None, move |frames| {
        let Some(frames) = frames else {
            done(None);
            return;
        };
        let (frame_status, frames) = cdp_observation(&frames, "frameTree", |tree| {
            tree.pointer("/frame/id").and_then(Value::as_str).is_some()
        });
        continuation.command_dyn("Target.getTargets", json!({}), None, move |targets| {
            let Some(targets) = targets else {
                done(None);
                return;
            };
            let (target_status, targets) =
                cdp_observation(&targets, "targetInfos", Value::is_array);
            let mut out = context_inventory(&frames, &targets);
            if frame_status != "ok" {
                // Without a frame witness, no returned target can be attributed to this tab.
                out["targets"] = Value::Null;
                for field in [
                    "oopif_count",
                    "worker_count",
                    "service_worker_count",
                    "other_target_count",
                ] {
                    out["summary"][field] = Value::Null;
                }
            }
            out["ok"] = json!(true);
            out["op"] = json!("list_contexts");
            out["epoch_ms"] = json!(epoch_ms());
            out["session_routing_supported"] = json!(session_routing_supported);
            out["sub_statuses"] = json!({"frame_tree":frame_status,"targets":target_status});
            done(Some(out));
        });
    });
}

fn cdp_event_session(args: &ICoreWebView2DevToolsProtocolEventReceivedEventArgs) -> Option<String> {
    let args2 = args
        .cast::<ICoreWebView2DevToolsProtocolEventReceivedEventArgs2>()
        .ok()?;
    let mut session = windows_core::PWSTR::null();
    unsafe {
        args2.SessionId(&mut session).ok()?;
    }
    let session = super::take_pwstr_bounded(session, 128, 128)?;
    (session.is_empty() || cdp_session_id_allowed(&session)).then_some(session)
}

pub(crate) fn cdp_subscribe(
    view: &wry::WebView,
    (enable_domains, event_names): (Vec<String>, Vec<String>),
    duration_ms: u64,
    session_id: Option<String>,
    deadline: Instant,
    current: impl Fn() -> bool + 'static,
    done: Done,
) {
    if event_names.is_empty()
        || event_names.len() > 16
        || enable_domains.len() > 8
        || session_id
            .as_deref()
            .is_some_and(|id| !cdp_session_id_allowed(id))
        || !event_names.iter().all(|e| cdp_method_allowed(e))
        || !enable_domains.iter().all(|d| cdp_domain_allowed(d))
    {
        done(None);
        return;
    }
    let duration_ms = duration_ms.clamp(500, crate::ZEUS_MAX_OBSERVE_MS);
    let target = Target {
        core: view.webview(),
        deadline,
        current: Rc::new(current),
    };
    if !target.active() {
        done(None);
        return;
    }
    if session_id.is_some() && target.core.cast::<ICoreWebView2_11>().is_err() {
        done(Some(cdp_session_unavailable(
            "subscribe",
            session_id.as_deref(),
        )));
        return;
    }
    let done: Completion = Rc::new(RefCell::new(Some(done)));
    let events: Rc<RefCell<Vec<Value>>> = Rc::new(RefCell::new(Vec::new()));
    let truncated: Rc<Cell<bool>> = Rc::new(Cell::new(false));
    let receivers: Rc<RefCell<Vec<Receiver>>> = Rc::new(RefCell::new(Vec::new()));
    let timer_slot: Rc<RefCell<Option<super::ContentPolicyTimeout>>> = Rc::new(RefCell::new(None));

    let cleanup = CleanupDiagnostics::default();
    let collecting = Rc::new(Cell::new(true));
    let mut registered = Vec::new();
    for ev_name in &event_names {
        let Ok(receiver) = (unsafe {
            target
                .core
                .GetDevToolsProtocolEventReceiver(&HSTRING::from(ev_name.as_str()))
        }) else {
            continue;
        };
        let ev_name_owned = ev_name.clone();
        let events_ref = events.clone();
        let truncated_ref = truncated.clone();
        let target_ref = target.clone();
        let subscribed_session = session_id.clone();
        let collecting_events = collecting.clone();
        let handler = DevToolsProtocolEventReceivedEventHandler::create(Box::new(
            move |_, args| {
                if !collecting_events.get() || !target_ref.active() {
                    return Ok(());
                }
                let Some(args) = args else {
                    return Ok(());
                };
                let event_session = cdp_event_session(&args);
                if subscribed_session.is_some() && event_session != subscribed_session {
                    // WebView2 event receivers listen across sessions. Never attribute
                    // an event to the requested session without Args2 evidence.
                    return Ok(());
                }
                let mut buf = events_ref.borrow_mut();
                if buf.len() >= MAX_CDP_SUBSCRIBED_EVENTS {
                    truncated_ref.set(true);
                    return Ok(());
                }
                let mut params = windows_core::PWSTR::null();
                if unsafe { args.ParameterObjectAsJson(&mut params) }.is_ok() {
                    let Some(raw) =
                        super::take_pwstr_bounded(params, MAX_REPLY_BYTES, MAX_REPLY_BYTES)
                    else {
                        truncated_ref.set(true);
                        return Ok(());
                    };
                    let Ok(mut parsed) = serde_json::from_str::<Value>(&raw) else {
                        return Ok(());
                    };
                    redact_sensitive_json(&mut parsed);
                    buf.push(json!({
                        "method": ev_name_owned,
                        "epoch_ms": epoch_ms(),
                        "session_id": event_session.as_deref().filter(|session| !session.is_empty()),
                        "session_attributed": event_session.is_some(),
                        "params": parsed
                    }));
                }
                Ok(())
            },
        ));
        let mut token = 0;
        if unsafe { receiver.add_DevToolsProtocolEventReceived(&handler, &mut token) }.is_ok() {
            registered.push(ev_name.clone());
            receivers
                .borrow_mut()
                .push(Receiver::new(receiver, token, &cleanup));
        }
    }

    let domain_statuses = Rc::new(RefCell::new(serde_json::Map::new()));
    let network_requested = enable_domains
        .iter()
        .any(|domain| domain.eq_ignore_ascii_case("Network"));
    let root_network = session_id.is_none()
        && (network_requested || event_names.iter().any(|name| name.starts_with("Network.")));
    let network = root_network.then(|| {
        let lease = NetworkLease::acquire(&target.core, Buffers::default());
        let statuses = domain_statuses.clone();
        statuses
            .borrow_mut()
            .insert("Network".into(), json!("pending"));
        lease.enable(move |ok| {
            statuses
                .borrow_mut()
                .insert("Network".into(), json!(if ok { "ok" } else { "failed" }));
        });
        lease
    });
    if session_id.is_some() && network_requested {
        domain_statuses
            .borrow_mut()
            .insert("Network".into(), json!("reserved_by_engine"));
    }
    for domain in enable_domains
        .into_iter()
        .filter(|domain| !domain.eq_ignore_ascii_case("Network"))
    {
        let method = format!("{domain}.enable");
        let statuses = domain_statuses.clone();
        statuses
            .borrow_mut()
            .insert(domain.clone(), json!("pending"));
        target.command_dyn(&method, json!({}), session_id.as_deref(), move |response| {
            if let Some(response) = response {
                statuses
                    .borrow_mut()
                    .insert(domain, response["status"].clone());
            }
        });
    }

    let finish_done = done.clone();
    let finish_events = events.clone();
    let finish_truncated = truncated.clone();
    let finish_receivers = receivers.clone();
    let finish_timer = timer_slot.clone();
    let finish_target = target.clone();
    let finish_cleanup = cleanup.clone();
    let finish_collecting = collecting.clone();
    let timeout = super::schedule_browser_timeout(Duration::from_millis(duration_ms), move || {
        finish_timer.borrow_mut().take();
        finish_collecting.set(false);
        drop(finish_receivers.take());
        drop(network);
        if !finish_target.active() {
            settle(&finish_done, None);
            return;
        }
        let list = finish_events.take();
        let was_truncated = finish_truncated.get();
        let mut out = json!({
            "ok": !registered.is_empty(),
            "session_id": session_id,
            "registered_events": registered,
            "event_registration_complete": registered.len() == event_names.len(),
            "domain_statuses": &*domain_statuses.borrow(),
            "duration_ms": duration_ms,
            "epoch_ms": epoch_ms(),
            "count": list.len(),
            "truncated": was_truncated,
            "events": list
        });
        finish_cleanup.report(&mut out["observer_diagnostics"]);
        while out.to_string().len() > MAX_CDP_OUTPUT_BYTES {
            if out["events"].as_array_mut().and_then(Vec::pop).is_none() {
                break;
            }
            out["truncated"] = json!(true);
            out["count"] = json!(out["events"].as_array().map_or(0, Vec::len));
        }
        settle(&finish_done, Some(out));
    });
    if let Some(t) = timeout {
        *timer_slot.borrow_mut() = Some(t);
    } else {
        collecting.set(false);
        drop(receivers.take());
        let mut out = failure_payload("subscribe_timer", "timer_registration_failed");
        cleanup.report(&mut out["observer_diagnostics"]);
        settle(&done, Some(out));
    }
}

#[cfg(test)]
mod cleanup_tests {
    use super::*;

    #[test]
    fn cleanup_diagnostics_report_success_and_idempotent_failure() {
        let cleanup = CleanupDiagnostics::default();
        let mut diagnostics = json!({"degraded": false});
        let mut token = Some(42);
        cleanup.unregister(&mut token, "NavigationStarting", |token| {
            assert_eq!(token, 42);
            Ok(())
        });
        cleanup.report(&mut diagnostics);
        assert_eq!(
            diagnostics,
            json!({
                "degraded": false, "cleanup_ok": true, "cleanup_failures": []
            })
        );

        let hresult = windows_core::HRESULT(0x80004005_u32 as i32);
        let mut token = Some(43);
        cleanup.unregister(&mut token, "DevToolsProtocolEventReceived", |_| {
            Err(windows_core::Error::new(
                hresult,
                "https://fixture.test/?token=private",
            ))
        });
        assert!(token.is_none());
        cleanup.unregister(&mut token, "DevToolsProtocolEventReceived", |_| {
            panic!("unregistration retried")
        });
        cleanup.report(&mut diagnostics);
        assert_eq!(
            diagnostics["cleanup_failures"],
            json!([{
                "target": "DevToolsProtocolEventReceived",
                "hresult": hresult.0,
                "message": "WebView2 unregistration failed"
            }])
        );
        assert_eq!(diagnostics["cleanup_ok"], false);
        assert_eq!(diagnostics["degraded"], true);
        assert_eq!(
            diagnostics["degraded_reasons"],
            json!(["cleanup_unregister_failed"])
        );

        for _ in 0..32 {
            let mut token = Some(43);
            cleanup.unregister(&mut token, "NavigationStarting", |_| Err(hresult.into()));
        }
        diagnostics["degraded_reasons"] = json!(["zero_events_captured"]);
        cleanup.report(&mut diagnostics);
        cleanup.report(&mut diagnostics);
        assert_eq!(
            diagnostics["cleanup_failures"].as_array().unwrap().len(),
            16
        );
        assert_eq!(
            diagnostics["degraded_reasons"],
            json!(["zero_events_captured", "cleanup_unregister_failed"])
        );
        assert!(!diagnostics.to_string().contains("private"));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn zeus_developer_cdp_session_ids_require_bounded_graphic_ascii() {
        assert!(cdp_session_id_allowed("A1-._:"));
        assert!(cdp_session_id_allowed(&"a".repeat(128)));
        for invalid in [
            "",
            "a b",
            "\t",
            "x\n",
            "x\0",
            "\u{7f}",
            "\u{2603}",
            &"a".repeat(129),
        ] {
            assert!(!cdp_session_id_allowed(invalid));
        }
        assert!(!cdp_method_allowed("Target.sendMessageToTarget"));
        assert!(!cdp_method_allowed("NeTwOrK.EnAbLe"));
    }

    #[test]
    fn zeus_developer_cdp_distinguishes_protocol_failures_and_runtime_support() {
        let hresult = windows::core::Error::from_hresult(windows::Win32::Foundation::E_INVALIDARG);
        let unsupported = cdp_command_reply(
            "Schema.getDomains",
            Some("session"),
            Ok((
                Some(hresult.clone()),
                json!({"error":{"code":-32601,"message":"Method wasn't found"}}).to_string(),
            )),
        );
        assert_eq!(unsupported["status"], "unsupported_by_webview2");
        assert_eq!(unsupported["cdp_error_code"], -32601);
        assert_eq!(unsupported["session_id"], "session");

        let failed = cdp_command_reply("Runtime.evaluate", None, Ok((
            Some(hresult.clone()),
            json!({"code":-32602,"message":"Invalid parameter: https://user:secret@example.test/"}).to_string(),
        )));
        assert_eq!(failed["status"], "failed");
        assert_eq!(failed["cdp_error_message"], "[redacted]");
        assert!(failed["session_id"].is_null());

        let plain = cdp_command_reply(
            "Schema.getDomains",
            None,
            Ok((
                Some(hresult.clone()),
                "'Schema.getDomains' wasn't found".into(),
            )),
        );
        assert_eq!(plain["status"], "unsupported_by_webview2");

        let ambiguous = cdp_command_reply("Runtime.evaluate", Some("session"), Err(hresult));
        assert_eq!(ambiguous["status"], "failed");
        let missing = cdp_command_reply(
            "Runtime.evaluate",
            Some("session"),
            Err(windows::core::Error::from_hresult(
                windows::Win32::Foundation::E_NOINTERFACE,
            )),
        );
        assert_eq!(missing["reason"], "session_cdp_unavailable");

        let long = cdp_command_reply(
            "Runtime.evaluate",
            None,
            Ok((
                None,
                json!({"error":{"code":-32000,"message":"x".repeat(400)}}).to_string(),
            )),
        );
        assert_eq!(long["cdp_error_message"].as_str().unwrap().len(), 256);
        let success = cdp_command_reply(
            "Schema.getDomains",
            None,
            Ok((None, r#"{"domains":[]}"#.into())),
        );
        assert_eq!(
            cdp_observation(&success, "domains", Value::is_array),
            ("ok", json!([]))
        );
        assert_eq!(
            cdp_observation(&unsupported, "domains", Value::is_array),
            ("unsupported_by_webview2", Value::Null)
        );
        assert_eq!(
            cdp_observation(&failed, "domains", Value::is_array),
            ("failed", Value::Null)
        );
    }

    #[test]
    fn zeus_developer_cdp_context_inventory_keeps_linked_targets_and_redacts_urls() {
        let frames = json!({"frame":{"id":"root","url":"https://user:pass@example.test/root?secret=1#fragment"},
            "childFrames":[{"frame":{"id":"child","url":"about:srcdoc#private"}}]
        });
        let targets = json!([
            {"targetId":"root","type":"page","url":"https://example.test/root"},
            {"targetId":"child","type":"iframe","url":"https://other.test/frame?secret=2"},
            {"targetId":"dedicated","type":"worker","parentFrameId":"root","attached":true},
            {"targetId":"shared","type":"shared_worker","parentId":"dedicated","url":"blob:https://user:pass@example.test/shared?secret=3"},
            {"targetId":"service","type":"service_worker","parentFrameId":"child","url":"https://other.test/sw.js?secret=4"},
            {"targetId":"worklet","type":"worklet","parentId":"service","url":"data:text/plain,secret"},
            {"targetId":"foreign","type":"page","url":"https://foreign.test/"},
            {"targetId":"foreign-worker","type":"worker","parentFrameId":"foreign"}
        ]);
        let inventory = context_inventory(&frames, &targets);
        assert_eq!(
            inventory["summary"],
            json!({"frame_count":2,"oopif_count":1,
            "worker_count":2,"service_worker_count":1,"other_target_count":2})
        );
        assert_eq!(inventory["frames"][0]["url"], "https://example.test/root");
        assert_eq!(inventory["frames"][1]["url"], "about:srcdoc");
        assert_eq!(inventory["frames"][1]["parent_frame_id"], "root");
        assert_eq!(inventory["targets"][1]["url"], "https://other.test/frame");
        assert_eq!(
            inventory["targets"][3]["url"],
            "blob:https://example.test/shared"
        );
        assert_eq!(inventory["targets"][4]["url"], "https://other.test/sw.js");
        assert!(inventory["targets"][5]["url"].is_null());
        let evidence = inventory.to_string();
        for sensitive in ["user:pass", "secret", "fragment", "foreign"] {
            assert!(!evidence.contains(sensitive));
        }
        let unavailable = context_inventory(&Value::Null, &Value::Null);
        assert!(unavailable["summary"]["frame_count"].is_null());
        assert!(unavailable["summary"]["worker_count"].is_null());
    }

    #[test]
    fn cdp_research_redacts_embedded_response_body_credentials() {
        let body = r#"{"password":"private","metric":0}"#;
        let codec = base64::engine::general_purpose::STANDARD;
        for encoded in [false, true] {
            let mut response = json!({"body":if encoded { codec.encode(body) } else { body.into() },
                "base64Encoded":encoded});
            redact_cdp_response(&mut response);
            let body = response["body"].as_str().unwrap();
            let bytes = if encoded {
                codec.decode(body).unwrap()
            } else {
                body.as_bytes().to_vec()
            };
            let decoded: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(decoded, json!({"password":"[redacted]","metric":0}));
        }
    }

    use super::*;

    #[test]
    fn structural_selectors_exclude_credential_attributes() {
        for selector in [
            r#"[data-testid="play-btn"]"#,
            r#"[aria-pressed="true"]"#,
            r#"[name="search_query"]"#,
            r#"[type="submit"]"#,
            "main:has([data-row_id])",
        ] {
            assert!(query_selector_allowed(selector), "{selector}");
        }
        for selector in [
            r#"[value="secret"]"#,
            r#"[data-auth-token="x"]"#,
            r#"[data-cookie="y"]"#,
            "[DATA-user-email]",
            "main:has([data-session-id])",
            r"[d\61ta-auth-token]",
            "[data-id/* comment */]",
            "[data-testid='open]",
        ] {
            assert!(!query_selector_allowed(selector), "{selector}");
        }
    }

    #[test]
    fn runtime_exceptions_are_structured_redacted_and_bounded() {
        let wrapped = json!({"result":{"value":{"ok":false,"error":{
            "name":"TypeError","message":"password=synthetic"
        }}}});
        assert_eq!(
            script_evaluation(runtime_evaluation(wrapped).unwrap()).unwrap_err(),
            json!({"error":{"name":"TypeError","message":"[redacted]"}})
        );
        let reply = json!({"exceptionDetails":{"exception":{
            "className":"RangeError","description":format!("{}\n    at private", "\u{3042}".repeat(600))
        }}});
        let error = runtime_evaluation(reply).unwrap().unwrap_err();
        assert_eq!(error["error"]["name"], "RangeError");
        assert_eq!(
            error["error"]["message"].as_str().unwrap().chars().count(),
            502
        );
    }

    #[test]
    fn zeus_developer_body_reply_preserves_protocol_and_webview_errors() {
        let native =
            windows::core::Error::from_hresult(windows::core::HRESULT(0x80004005u32 as i32));
        let error = body_reply(Err(native.clone()), true).unwrap_err();
        assert_eq!(error.reason, BodyFailure::Webview2InternalError);
        assert_eq!(error.code, Some(i64::from(native.code().0)));
        let error = body_reply(
            Ok((
                Some(native.clone()),
                json!("Internal dispatch failure").to_string(),
            )),
            true,
        )
        .unwrap_err();
        assert_eq!(error.message.as_deref(), Some("Internal dispatch failure"));

        for message in [
            "Request content was evicted from inspector cache",
            "No data found for resource with given identifier",
            "No resource with given identifier found",
        ] {
            let reply = json!({"error":{"code":-32000,"message":message}}).to_string();
            let error = body_reply(Ok((Some(native.clone()), reply.clone())), true).unwrap_err();
            assert_eq!(error.reason, BodyFailure::EvictedFromBuffer);
            assert_eq!(error.code, Some(-32000));
            assert_eq!(error.message.as_deref(), Some(message));
            let error = body_reply(Ok((None, reply)), false).unwrap_err();
            assert_eq!(error.reason, BodyFailure::TargetLostOnNavigation);
            assert!(error.code.is_none() && error.message.is_none());
        }
        for (message, expected) in [
            (
                "Unexpected parameter".to_owned(),
                "Unexpected parameter".to_owned(),
            ),
            ("Cookie: SID=hidden".to_owned(), "[redacted]".to_owned()),
            ("access_token: hidden".to_owned(), "[redacted]".to_owned()),
            (
                "could not read password: hidden".to_owned(),
                "[redacted]".to_owned(),
            ),
            (
                format!("{} Bearer hidden", "x".repeat(300)),
                "[redacted]".to_owned(),
            ),
            ("?".repeat(300), "?".repeat(256)),
        ] {
            let reply = json!({"error":{"code":-32602,"message":message}}).to_string();
            let error = body_reply(Ok((None, reply)), true).unwrap_err();
            assert_eq!(error.reason, BodyFailure::CdpError);
            assert_eq!(error.code, Some(-32602));
            assert_eq!(error.message.as_deref(), Some(expected.as_str()));
        }
        assert_eq!(
            body_reply(Ok((None, "{".into())), true).unwrap_err().reason,
            BodyFailure::ParseFailed
        );
        assert_eq!(
            body_reply(Ok((None, "invalid".into())), true)
                .unwrap_err()
                .reason,
            BodyFailure::Unknown
        );
    }

    #[test]
    fn zeus_developer_retention_limit_is_independent_of_cdp_buffers() {
        let limits = ZeusBodyCaptureLimits::parse(&json!({
            "cdp_max_total_buffer_bytes":64 * 1024 * 1024,
            "cdp_max_resource_buffer_bytes":16 * 1024 * 1024,
            "max_body_bytes":4096
        }))
        .unwrap();
        assert_eq!(
            network_buffers(limits, true),
            Buffers {
                total: 64 * 1024 * 1024,
                resource: 16 * 1024 * 1024,
            }
        );
        assert_eq!(network_buffers(limits, false), Buffers::default());
        let mut bodies = BodyCaptures {
            limits,
            ..BodyCaptures::default()
        };
        let mut trace = network::Trace::default();
        let scope = (zephium_core::ids::ProfileId::from(8319), None);
        for (id, size) in [("ok", 4096), ("over", 4097)] {
            let response = json!({
                "requestId":id,"response":{"url":"https://example.test/data","mimeType":"text/plain","status":200}
            });
            let timing = trace.record(network::RESPONSE, &response, false).unwrap();
            bodies.record(&["/data".into()], &response, timing);
            assert!(bodies.begin(&json!({"requestId":id,"encodedDataLength":1024}), &trace));
            bodies.complete(
                id.to_owned(),
                epoch_ms(),
                Ok(json!({"body":"x".repeat(size)})),
            );
        }
        let output = bodies.store(
            scope,
            "nav_limits",
            None,
            0,
            BodyDrain {
                waited: Duration::ZERO,
                reason: BodyFailure::CaptureDeadlineExceeded,
            },
        );
        assert_eq!(output.captured.len(), 1);
        assert_eq!(output.captured[0]["decoded_body_bytes"], 4096);
        assert_eq!(output.captured[0]["encoded_data_length"], 1024);
        assert_eq!(output.failures.len(), 1);
        assert_eq!(output.failures[0]["reason"], "size_or_count_limit_exceeded");
        assert_eq!(output.failures[0]["decoded_body_bytes"], 4097);
        assert_eq!(output.failures[0]["encoded_data_length"], 1024);
    }

    #[test]
    fn zeus_developer_body_drain_closes_admission_and_tracks_both_queues() {
        let mut bodies = BodyCaptures::default();
        let mut trace = network::Trace::default();
        let patterns = ["example.test".to_owned()];
        let event = |id: &str| {
            json!({
                "requestId":id,"response":{"url":"https://example.test/data","mimeType":"text/plain","status":200}
            })
        };
        let item = event("1");
        let timing = trace.record(network::RESPONSE, &item, false).unwrap();
        bodies.record(&patterns, &item, timing);
        bodies.close_admission(BodyDrainWindow::new(
            Instant::now() + Duration::from_secs(3),
        ));
        let item = event("2");
        let timing = trace.record(network::RESPONSE, &item, false).unwrap();
        bodies.record(&patterns, &item, timing);
        assert!(bodies.pending());
        assert!(!bodies.begin(&json!({"requestId":"2"}), &trace));
        assert!(bodies.begin(&json!({"requestId":"1"}), &trace));
        assert!(bodies.waiting.is_empty());
        assert!(bodies.pending());
        bodies.complete("1".into(), 0, Ok(json!({"body":"ok"})));
        assert!(!bodies.pending());

        let mut bodies = BodyCaptures::default();
        for index in 0..=MAX_CAPTURED_BODIES {
            let id = (index + 1).to_string();
            let item = event(id.as_str());
            let timing = trace.record(network::RESPONSE, &item, false).unwrap();
            bodies.record(&patterns, &item, timing);
            assert_eq!(
                bodies.begin(&json!({"requestId":&id}), &trace),
                index < MAX_CAPTURED_BODIES
            );
        }
        assert_eq!(
            bodies.failures[0].2.reason,
            BodyFailure::SizeOrCountLimitExceeded
        );
    }

    #[test]
    fn navigation_reports_spa_after_the_initial_full_load() {
        let mut payload = json!({});
        add_navigation(&mut payload, &json!({"spa_nav_seq":0}), vec![], true);
        assert_eq!(payload["navigation_kind"], "full_load");

        let raw = json!({"spa_nav_seq":1,"events":[{
            "seq":1,"trigger":"pushState","t_ms":25,"epoch_ms":1025,
            "from_path":"https://example.test/start","to_path":"https://example.test/next"
        }]});
        let transitions = navigation_transitions(&raw);
        assert_eq!(transitions.len(), 1);
        add_navigation(&mut payload, &raw, transitions.clone(), true);
        assert_eq!(payload["navigation_kind"], "spa_transition");
        add_navigation(&mut payload, &Value::Null, transitions, false);
        assert_eq!(payload["navigation_kind"], "spa_transition");

        add_navigation(&mut payload, &raw, vec![], false);
        assert_eq!(payload["navigation_kind"], "spa_transition");
        add_navigation(&mut payload, &raw, vec![], true);
        assert_eq!(payload["navigation_kind"], "full_load");
    }

    #[test]
    fn capture_keeps_diagnostics_above_the_action_output_budget() {
        let events = vec![json!({"path":"x".repeat(512)}); 512];
        let timers: Vec<_> = (1..=1000)
            .map(|id| {
                json!({
                    "timer_id":id,"scheduled_epoch_ms":1_700_000_000_000u64 + id,
                    "t_ms":id,"delay_ms":250,"caller":"schedule:12:9","status":"pending"
                })
            })
            .collect();
        let timers = runtime_diagnostics(&json!({"long_timers":timers}), None);
        assert_eq!(timers["long_timers"].as_array().unwrap().len(), 1000);
        let payload = json!({"network_events":events,"runtime_diagnostics":timers});
        let bytes = payload.to_string().len();
        assert!(bytes > 256 * 1024 && bytes <= MAX_CAPTURE_BYTES);
        assert_eq!(
            bounded(payload.clone(), &["network_events"], MAX_CAPTURE_BYTES),
            Some(payload.clone())
        );
        let mut wide = payload;
        wide["network_events"] = json!((0..512)
            .map(|id| json!({
                "request_id":id.to_string(),"response_epoch_ms":1000 + id,
                "url":"https://example.test/resource",
                "initiator_stack":vec!["x".repeat(512);5]
            }))
            .collect::<Vec<_>>());
        assert!(wide.to_string().len() > MAX_CAPTURE_BYTES);
        let compact = bounded(wide, &["network_events"], MAX_CAPTURE_BYTES).unwrap();
        assert!(compact.to_string().len() <= MAX_CAPTURE_BYTES);
        assert_eq!(compact["network_events"].as_array().unwrap().len(), 512);
        assert_eq!(compact["network_events"][511]["request_id"], "511");
        assert_eq!(compact["network_events"][511]["response_epoch_ms"], 1511);
        assert_eq!(
            compact["runtime_diagnostics"]["long_timers"]
                .as_array()
                .unwrap()
                .len(),
            1000
        );
        assert_eq!(
            compact["observer_diagnostics"]["response_details_truncated"],
            true
        );
    }

    #[test]
    fn bounded_preserves_first_sixteen_and_reports_output_loss() {
        let rows: Vec<_> = (0..20)
            .map(|id| json!({"id":id,"detail":"x".repeat(256)}))
            .collect();
        let budget = json!({"rows":&rows[..18]}).to_string().len() + 180;
        let result = bounded(json!({"rows":rows}), &["rows"], budget).unwrap();
        assert!(result.to_string().len() <= budget);
        let ids: Vec<_> = result["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["id"].as_u64().unwrap())
            .collect();
        assert_eq!(ids, (0..16).chain(18..20).collect::<Vec<_>>());
        assert_eq!(result["collector_loss_audit"]["rows"], output_loss(2, 16));
    }

    #[test]
    fn oversized_observation_keeps_diagnostics_after_trimming_512_responses() {
        let payload = json!({
            "network_events": (1000..1512).map(|epoch| json!({
                "path":"x".repeat(512),"response_epoch_ms":epoch
            })).collect::<Vec<_>>(),
            "fixed": "x".repeat(MAX_CAPTURE_BYTES),
            "observer_diagnostics":network::observer_diagnostics(
                "nav1", None, Duration::ZERO, &Value::Null, 0
            ),
            "completeness": {}
        });
        let result = bounded(payload, &["network_events"], MAX_CAPTURE_BYTES).unwrap();
        assert_eq!(result["network_events"], json!([]));
        assert_eq!(result["observer_diagnostics"]["dropped_responses"], 512);
        assert_eq!(
            result["observer_diagnostics"]["dropped_responses_range"],
            json!({"from_epoch_ms":1000,"to_epoch_ms":1511})
        );
        assert!(result["observer_diagnostics"]["clock_skew_ms"].is_null());
        assert_eq!(
            result["observer_diagnostics"]["unavailable_reasons"],
            json!(["clock_skew_unavailable", "output_budget_exceeded"])
        );
        assert_eq!(
            result["completeness"]["output_dropped_counts"]["network_events"],
            512
        );
    }

    #[test]
    fn wait_for_selector_defaults_and_bounds() {
        assert!(matches!(
            Action::parse(&json!({"action":"wait_for_selector","selector":"#ready"})),
            Some(Action::WaitForSelector {
                selector: "#ready",
                timeout_ms: 5000,
                visible: true
            })
        ));
        for timeout in [200, 15_000] {
            assert!(matches!(
                Action::parse(&json!({"action":"wait_for_selector","selector":"main","timeout_ms":timeout,"visible":false})),
                Some(Action::WaitForSelector {timeout_ms, visible:false, ..}) if timeout_ms == timeout
            ));
        }
        for args in [
            json!({"timeout_ms":199}),
            json!({"timeout_ms":15_001}),
            json!({"timeout_ms":1000.5}),
            json!({"timeout_ms":null}),
            json!({"visible":1}),
            json!({"selector":"form:has(input[value])"}),
            json!({"selector":"x".repeat(MAX_SELECTOR_BYTES + 1)}),
        ] {
            let mut action = json!({"action":"wait_for_selector","selector":"main"});
            action
                .as_object_mut()
                .unwrap()
                .extend(args.as_object().unwrap().clone());
            assert!(!valid_action(&action));
        }
    }

    #[test]
    fn ax_snapshot_defaults_and_bounds() {
        assert!(matches!(
            Action::parse(&json!({"action":"ax_snapshot"})),
            Some(Action::AxSnapshot { limit: 80 })
        ));
        for limit in [1, 150] {
            assert!(matches!(
                Action::parse(&json!({"action":"ax_snapshot","limit":limit})),
                Some(Action::AxSnapshot { limit: parsed }) if parsed == limit
            ));
        }
        for limit in [json!(0), json!(151), json!(1.5), json!("80"), Value::Null] {
            assert!(!valid_action(
                &json!({"action":"ax_snapshot","limit":limit})
            ));
        }
    }

    #[test]
    fn click_and_type_accept_only_unambiguous_element_refs() {
        for reference in ["e1", "e150", "e9999"] {
            assert!(matches!(
                Action::parse(&json!({"action":"click","ref":reference})),
                Some(Action::ClickRef(parsed)) if parsed == reference
            ));
            assert!(matches!(
                Action::parse(&json!({"action":"type","ref":reference,"text":"word"})),
                Some(Action::TypeRef(parsed, "word")) if parsed == reference
            ));
        }
        for reference in ["", "e", "1", "E1", "e１２", "e-1", "e10000", "e1 "] {
            assert!(!valid_action(&json!({"action":"click","ref":reference})));
            assert!(!valid_action(
                &json!({"action":"type","ref":reference,"text":"word"})
            ));
        }
        for args in [
            json!({"action":"click","ref":"e1","selector":"button"}),
            json!({"action":"click","ref":"e1","x":1,"y":2}),
            json!({"action":"type","ref":"e1","selector":"input","text":"word"}),
            json!({"action":"type","ref":"e1"}),
            json!({"action":"click","ref":1}),
        ] {
            assert!(!valid_action(&args), "{args}");
        }
    }

    #[test]
    fn batch_accepts_snapshot_and_ref_steps() {
        let mut batch = json!({"action":"batch","steps":[
            {"action":"ax_snapshot","limit":150},
            {"action":"type","ref":"e1","text":"word"},
            {"action":"click","ref":"e2"}
        ]});
        assert!(valid_action(&batch));
        batch["steps"][2]["selector"] = json!("button");
        assert!(!valid_action(&batch));
    }

    #[test]
    fn batch_validates_every_step_before_dispatch() {
        let step = json!({"action":"wait_for_selector","selector":"#ready"});
        for count in [0, 1, 12, 13] {
            let action = json!({"action":"batch","steps":vec![step.clone(); count]});
            assert_eq!(valid_action(&action), (1..=12).contains(&count));
        }
        assert!(matches!(
            Action::parse(&json!({"action":"batch","steps":[step]})),
            Some(Action::Batch {
                stop_on_error: true,
                ..
            })
        ));
        assert!(matches!(
            Action::parse(&json!({"action":"batch","steps":[step],"stop_on_error":false})),
            Some(Action::Batch {
                stop_on_error: false,
                ..
            })
        ));
        for invalid in [
            json!({"action":"batch","steps":[step]}),
            json!({"action":"list_tabs"}),
            json!({"action":"open_tab","url":"https://example.test"}),
            json!({"action":"click","x":0}),
            json!({"action":"wait_for_selector","selector":"input[value=secret]"}),
            json!({"action":"eval_js","script":"document.cookie"}),
            json!({"action":"query_dom","selector":"a","tab_id":"another"}),
            json!("wait"),
        ] {
            assert!(!valid_action(
                &json!({"action":"batch","steps":[step,invalid]})
            ));
        }
        assert!(!valid_action(
            &json!({"action":"batch","steps":[step],"stop_on_error":null})
        ));
    }

    #[test]
    fn batch_reply_preserves_step_status_under_the_byte_cap() {
        let results = vec![
            json!({"ok":true,"action":"screenshot","base64":"x".repeat(MAX_OUTPUT_BYTES)}),
            json!({"ok":false,"action":"wait_for_selector","timed_out":true}),
        ];
        let url = "https://example.test/done";
        let reply = batch_reply(results, 3, false, Some(url.to_owned()));
        assert_eq!(reply["after"]["url"], url);
        assert_eq!(reply["completed"], 2);
        assert_eq!(reply["total"], 3);
        assert_eq!(reply["ok"], false);
        assert_eq!(reply["results"][0]["ok"], true);
        assert_eq!(reply["results"][0]["payload_omitted"], true);
        assert_eq!(reply["results"][1]["timed_out"], true);
        assert!(reply.to_string().len() <= MAX_OUTPUT_BYTES);
    }

    #[test]
    fn zeus_developer_wait_for_condition_bounds_sensitive_reads_and_result_kinds() {
        let default = json!({"action":"wait_for_condition","script":"() => window.appReady"});
        assert!(matches!(
            Action::parse(&default),
            Some(Action::WaitForCondition {
                interval_ms: 200,
                timeout_ms: 5000,
                ..
            })
        ));
        for (interval, timeout, valid) in [
            (50, 100, true),
            (5000, 30_000, true),
            (49, 100, false),
            (5001, 100, false),
            (50, 99, false),
            (50, 30_001, false),
        ] {
            let step = json!({"action":"wait_for_condition","script":"false","interval_ms":interval,"timeout_ms":timeout});
            assert_eq!(valid_action(&step), valid);
            assert_eq!(
                valid_action(&json!({"action":"batch","steps":[step]})),
                valid
            );
        }
        for script in [
            "document.cookie",
            "window.cookieStore.getAll()",
            "localStorage.length",
            "document.querySelector('input[type=password]').value",
            "window.accessToken",
        ] {
            assert!(!valid_action(
                &json!({"action":"batch","steps":[{"action":"wait_for_condition","script":script}]})
            ));
        }
        let (reply, matched) = condition_poll_reply(Some(json!({"result":{"value":{
            "ok":true,"matched":false,"value_kind":"value","value":0
        }}})));
        assert!(!matched);
        assert_eq!(reply["result"], 0);
        let (reply, matched) = condition_poll_reply(Some(json!({"result":{"value":{
            "ok":true,"matched":true,"value_kind":"non_serializable"
        }}})));
        assert!(matched);
        assert_eq!(reply["ok"], true);
        let (reply, matched) = condition_poll_reply(Some(json!({"result":{"value":{
            "ok":false,"error":{"message":"Predicate failed"}
        }}})));
        assert!(!matched);
        assert_eq!(reply["value_kind"], "exception");
    }

    #[test]
    fn zeus_developer_screenshot_beyond_viewport_clip_and_spill_receipt() {
        let step = json!({"action":"screenshot","x":5,"y":1800,"width":300,"height":2500,
            "capture_beyond_viewport":true});
        assert!(valid_action(&json!({"action":"batch","steps":[step]})));
        assert!(valid_action(
            &json!({"action":"screenshot","ref":"e12","capture_beyond_viewport":true})
        ));
        assert!(!valid_action(
            &json!({"action":"screenshot","ref":"e12","selector":"main"})
        ));
        assert!(!valid_action(
            &json!({"action":"screenshot","capture_beyond_viewport":"true"})
        ));
        let clip = json!({"x":5,"y":1800,"width":300,"height":2500,"scale":1});
        let output = screenshot_params("png", 65, Some(&clip), true);
        assert_eq!(output["clip"], clip);
        assert_eq!(output["captureBeyondViewport"], true);
        assert!(output.get("quality").is_none());
        assert!(!screenshot_should_spill(INLINE_SCREENSHOT_BYTES, false));
        assert!(screenshot_should_spill(INLINE_SCREENSHOT_BYTES + 1, false));
        assert!(screenshot_should_spill(1, true));
        let screenshot = json!({"action":"screenshot","ok":true,"blob_id":"blob_1","blob_persisted":true,"duration_ms":12});
        let reply = batch_reply(
            vec![
                json!({"action":"query_dom","result":"x".repeat(MAX_OUTPUT_BYTES),"duration_ms":5}),
                screenshot.clone(),
            ],
            2,
            false,
            None,
        );
        assert_eq!(reply["results"][1], screenshot);
        assert_eq!(reply["results"][0]["duration_ms"], 5);
        assert!(reply.to_string().len() < MAX_OUTPUT_BYTES);
        for kind in [
            "sensitive_control_blocked",
            "element_not_found",
            "zero_size",
            "size_limit_exceeded",
            "capture_failed",
        ] {
            assert_eq!(
                screenshot_failure_with_detail(kind, true, None)["screenshot_error_kind"],
                kind
            );
        }
    }

    #[test]
    fn screenshot_region_allows_only_bounded_drift() {
        let area = json!({"x":10,"y":20,"width":30,"height":40,"scale":1});
        for key in ["x", "y", "width", "height"] {
            let mut after = area.clone();
            for drift in [0.01, -2.0, 2.0, 2.01] {
                after[key] = json!(area[key].as_f64().unwrap() + drift);
                assert_eq!(screenshot_region_stable(&area, &after), drift <= 2.0);
            }
        }
        let mut changed = area.clone();
        changed["scale"] = json!(1.01);
        assert!(!screenshot_region_stable(&area, &changed));
        for kind in [
            "sensitive_control_blocked",
            "element_not_found",
            "zero_size",
        ] {
            assert!(!screenshot_region_stable(&area, &json!(kind)));
            let mut blocked = area.clone();
            blocked["__zeus_screenshot_error"] = json!(kind);
            assert!(!screenshot_region_stable(&area, &blocked));
        }
        assert!(!screenshot_region_stable(&area, &Value::Null));
        assert!(!screenshot_region_stable(&area, &json!({})));
    }

    #[test]
    fn screenshot_diagnostics_preserve_failure_kinds() {
        let out = screenshot_failure_with_detail("capture_failed", false, Some("cdp_empty_data"));
        assert_eq!(out["screenshot_error_kind"], "capture_failed");
        assert_eq!(out["diagnostic_stage"], "cdp_empty_data");
        let blocked = json!({"__zeus_screenshot_error":"sensitive_control_blocked",
            "diagnostic_reason":"overlap_sensitive","diagnostic_tag":"input","value":"private"});
        let out = screenshot_area_failure(Some(&blocked), true, "post_capture_region_changed");
        assert_eq!(out["screenshot_error_kind"], "sensitive_control_blocked");
        assert_eq!(out["diagnostic_reason"], "overlap_sensitive");
        assert_eq!(out["diagnostic_tag"], "input");
        assert!(out.get("value").is_none());
    }

    #[test]
    fn eval_js_results_distinguish_undefined_null_value_exception_and_timeout() {
        let wrap = |payload| typed_eval_reply(Some(json!({"result":{"value":payload}})));
        let undefined = wrap(json!({"ok":true,"value_kind":"undefined"}));
        assert_eq!(undefined["value_kind"], "undefined");
        assert!(undefined.get("result").is_none());
        let null = wrap(json!({"ok":true,"value_kind":"null","value":null}));
        assert_eq!(null["value_kind"], "null");
        assert_eq!(null.get("result"), Some(&Value::Null));
        let value = wrap(json!({"ok":true,"value_kind":"value","value":{
            "count":0,"token":"private","url":"https://example.test/path?code=private"
        }}));
        assert_eq!(value["value_kind"], "value");
        assert_eq!(value["result"]["count"], 0);
        assert!(!value.to_string().contains("private"));
        let non_serializable = wrap(json!({"ok":false,"value_kind":"non_serializable"}));
        assert_eq!(non_serializable["value_kind"], "non_serializable");
        let exception =
            wrap(json!({"ok":false,"error":{"message":"https://example.test/?token=private"}}));
        assert_eq!(exception["value_kind"], "exception");
        assert_eq!(exception["exception_message"], "[redacted]");
        let timeout = typed_eval_reply(Some(
            json!({"error":{"message":"Execution was terminated"}}),
        ));
        assert_eq!(timeout["value_kind"], "timeout");
    }

    #[test]
    fn navigation_and_key_actions_validate_at_the_engine_boundary() {
        for action in ["back", "forward"] {
            assert!(valid_action(&json!({"action":action})));
            assert!(!valid_action(
                &json!({"action":action,"url":"https://example.test"})
            ));
        }
        assert!(valid_action(&json!({"action":"press_key","key":"Enter"})));
        assert!(!valid_action(&json!({"action":"press_key","key":"p"})));
        assert!(!valid_action(
            &json!({"action":"press_key","key":"Enter","text":"secret"})
        ));
    }

    #[test]
    fn screenshot_defaults_and_rejects_invalid_options() {
        assert!(matches!(
            Action::parse(&json!({"action":"screenshot"})),
            Some(Action::Screenshot {
                format: "jpeg",
                quality: 65,
                area: ScreenshotArea::Viewport,
                capture_beyond_viewport: false
            })
        ));
        assert!(matches!(
            Action::parse(
                &json!({"action":"screenshot","format":"png","quality":30,"selector":"main > video"})
            ),
            Some(Action::Screenshot {
                format: "png",
                quality: 30,
                area: ScreenshotArea::Selector("main > video"),
                capture_beyond_viewport: false
            })
        ));
        for quality in [1, 95, 100] {
            assert!(valid_action(
                &json!({"action":"screenshot","quality":quality})
            ));
        }
        for args in [
            json!({"format":"gif"}),
            json!({"format":null}),
            json!({"quality":0}),
            json!({"quality":101}),
            json!({"quality":95.5}),
            json!({"selector":"input[value]"}),
            json!({"selector":null}),
        ] {
            let mut args = args;
            args["action"] = json!("screenshot");
            assert!(!valid_action(&args));
        }
    }

    #[test]
    fn arguments_are_closed_and_urls_are_http_without_credentials() {
        for args in [
            json!({"action":"click","selector":"video","x":0,"y":1}),
            json!({"action":"click","x":-1,"y":1}),
            json!({"action":"click","x":1}),
            json!({"action":"type","selector":"input","text":"界".repeat(513)}),
            json!({"action":"reload","ignore_cache":1}),
            json!({"action":"query_dom","selector":"form:has(input[value^=secret])"}),
        ] {
            assert!(!valid_action(&args));
        }
        assert!(valid_action(
            &json!({"action":"type","selector":"input","text":"界".repeat(512)})
        ));
        assert!(valid_action(&json!({"action":"click","x":12.5,"y":1})));
        assert!(valid_action(
            &json!({"action":"reload","ignore_cache":true})
        ));
        for url in [
            "file:///test",
            "javascript:alert(1)",
            "https:example.test",
            "https://user:secret@example.test",
        ] {
            assert!(http_url(url).is_none());
        }
        assert!(http_url("http://localhost:8080/").is_some());
        assert!(http_url("HTTPS://example.test/").is_some());
    }

    #[test]
    fn query_accepts_structural_css_and_bounds_results() {
        let selector = r#"main:has([role="navigation"]) > #item\:1:is(.active, [data-video-id]), li:nth-child(2)"#;
        for (requested, expected) in [(None, 40), (Some(1), 1), (Some(100), 100)] {
            let mut args = json!({"action":"query_dom","selector":selector});
            if let Some(limit) = requested {
                args["limit"] = json!(limit);
            }
            assert!(matches!(Action::parse(&args), Some(Action::Query(s, n))
                if s == selector && n == expected));
        }
        for selector in [
            "",
            "a\nb",
            r#"form:has(input[data-password="secret"])"#,
            r#"input[password='secret']"#,
            "input[autocomplete]",
            "input[value = secret]",
            r#"form:has(input[\76 alue^=secret])"#,
            "a[data-auth-token*=token]",
            "div[data-token]",
            "form:is(/*'*/ input[value], p)",
            &"x".repeat(MAX_SELECTOR_BYTES + 1),
        ] {
            assert!(!valid_action(
                &json!({"action":"query_dom","selector":selector})
            ));
        }
        for limit in [json!(0), json!(101), json!(1.5), json!(null)] {
            assert!(!valid_action(
                &json!({"action":"query_dom","selector":"a","limit":limit})
            ));
        }
    }

    #[test]
    fn credential_fields_do_not_leave_the_dom_payload() {
        assert!(CREDENTIAL.contains(r#"input[type="password" i]"#));
        assert!(CREDENTIAL.contains(r#"[autocomplete*="password" i]"#));
        assert!(FOCUS.contains("!credential(el)"));
        let link = json!({
            "tag":"a", "id":"link", "className":"link", "text":"x".repeat(301),
            "href":"https://example.test/watch?token=secret#secret",
            "src":"data:text/plain,secret", "visible":true, "role":"button",
            "aria-label":"Watch", "data-video-id":"example",
            "rect":{"x":1,"y":2,"w":3,"h":4}
        });
        let payload = query_payload(
            json!([{"tag":"INPUT","text":"secret"}, link.clone(), link]),
            2,
        )
        .unwrap();
        let elements = payload["elements"].as_array().unwrap();
        assert_eq!(elements.len(), 1);
        assert_eq!(elements[0]["text"].as_str().unwrap().len(), 300);
        assert_eq!(elements[0]["href"], "https://example.test/watch");
        assert_eq!(elements[0]["src"], Value::Null);
        assert_eq!(elements[0]["aria-label"], "Watch");
        assert!(!payload.to_string().contains("secret"));
    }

    #[test]
    fn live_payload_discards_secrets_and_limits_serialized_bytes() {
        assert_eq!(
            console_event(
                r#"{"type":"warning","timestamp":100,"args":[{"value":"secret"}]}"#,
                90.0
            ),
            Some(
                json!({"level":"warning","at_ms":10.0,"t_ms":10.0,"epoch_ms":100,"clock_origin_epoch_ms":90})
            )
        );
        assert!(console_event(r#"{"type":"warning","timestamp":89}"#, 90.0).is_none());
        let path = format!(
            "https://user:secret@example.test/{}?q=secret#secret",
            "p".repeat(500)
        );
        let entry = json!({"path":path,"duration_ms":504.0,"status":403,"body":"secret"});
        let raw = json!({"resources":vec![entry;50],"long_tasks":null,"sampled_ms":3010});
        let payload = observation_payload(raw, 3000).unwrap();
        assert_eq!(payload["resources"].as_array().unwrap().len(), 25);
        let result = bounded(payload, &["resources"], MAX_CAPTURE_BYTES)
            .unwrap()
            .to_string();
        assert!(result.len() <= MAX_OUTPUT_BYTES);
        assert!(!result.contains("secret"));
        assert!(result.contains("\"http_error\":true"));
    }
}
