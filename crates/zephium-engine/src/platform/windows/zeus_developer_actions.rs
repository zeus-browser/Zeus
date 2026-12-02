//! Fixed, QA-only CDP recipes. Neither a protocol method nor JavaScript comes from Work.
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2, ICoreWebView2DevToolsProtocolEventReceivedEventArgs,
    ICoreWebView2DevToolsProtocolEventReceiver,
};
use webview2_com::{
    CallDevToolsProtocolMethodCompletedHandler, DevToolsProtocolEventReceivedEventHandler,
};
use windows::core::HSTRING;
use wry::WebViewExtWindows;

use super::zeus_developer_telemetry::{origin_path, youtube_timeline_event};

pub(crate) mod experiment;

const MAX_REPLY_BYTES: usize = 96 * 1024;
const MAX_OUTPUT_BYTES: usize = 12 * 1024;
const MAX_SELECTOR_BYTES: usize = 512;
const MAX_COORDINATE: f64 = 32_768.0;
const CREDENTIAL: &str = r#"input[type="password" i], [autocomplete*="password" i], [autocomplete~="one-time-code" i], [autocomplete~="username" i]"#;

type Done = Box<dyn FnOnce(Option<Value>)>;
type Completion = Rc<RefCell<Option<Done>>>;

#[derive(Debug)]
enum Action<'a> {
    ClickSelector(&'a str),
    ClickPoint(f64, f64),
    Type(&'a str, &'a str),
    Navigate(url::Url),
    Reload(bool),
    Query(&'a str),
}

impl<'a> Action<'a> {
    fn parse(args: &'a Value) -> Option<Self> {
        let fields = args.as_object()?;
        let name = args.get("action")?.as_str()?;
        let selector = || {
            let selector = args.get("selector")?.as_str()?;
            (!selector.trim().is_empty()
                && selector.len() <= MAX_SELECTOR_BYTES
                && !selector.chars().any(char::is_control))
            .then_some(selector)
        };
        let (action, allowed): (_, &[_]) = match name {
            "click" if fields.contains_key("selector") => {
                (Self::ClickSelector(selector()?), &["selector"])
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
                (Self::Type(selector()?, text), &["selector", "text"])
            }
            "navigate" => (
                Self::Navigate(http_url(args.get("url")?.as_str()?)?),
                &["url"],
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
                let selector = selector()?;
                if selector.contains(['[', '\\', ':']) {
                    return None;
                }
                (Self::Query(selector), &["selector"])
            }
            _ => return None,
        };
        fields
            .keys()
            .all(|key| key == "action" || allowed.contains(&key.as_str()))
            .then_some(action)
    }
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

fn point(args: &Value) -> Option<(f64, f64)> {
    let coordinate = |key| {
        args.get(key)?
            .as_f64()
            .filter(|n| (0.0..=MAX_COORDINATE).contains(n))
    };
    Some((coordinate("x")?, coordinate("y")?))
}

fn settle(done: &Completion, value: Option<Value>) {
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

    fn command(
        &self,
        method: &'static str,
        params: Value,
        done: impl FnOnce(Option<Value>) + 'static,
    ) {
        let done: Completion = Rc::new(RefCell::new(Some(Box::new(done))));
        if !self.active() {
            settle(&done, None);
            return;
        }
        let reply = done.clone();
        let handler =
            CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |status, data| {
                let value = (status.is_ok() && data.len() <= MAX_REPLY_BYTES)
                    .then(|| serde_json::from_str::<Value>(&data).ok())
                    .flatten()
                    .filter(|value| value.is_object() && value.get("error").is_none());
                settle(&reply, value);
                Ok(())
            }));
        // SAFETY: the core and all continuation handlers are confined to the WebView2 STA.
        if unsafe {
            self.core.CallDevToolsProtocolMethod(
                &HSTRING::from(method),
                &HSTRING::from(params.to_string()),
                &handler,
            )
        }
        .is_err()
        {
            settle(&done, None);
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

    fn reload_loader(&self, expected: &url::Url, done: impl FnOnce(Option<String>) + 'static) {
        let mut expected = expected.clone();
        expected.set_fragment(None);
        self.command("Page.getFrameTree", json!({}), move |tree| {
            let loader = tree.and_then(|tree| {
                let frame = tree.pointer("/frameTree/frame")?;
                let mut url = http_url(frame.get("url")?.as_str()?)?;
                url.set_fragment(None);
                let loader = frame.get("loaderId")?.as_str()?;
                (url == expected && !loader.is_empty()).then(|| loader.to_owned())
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
"#;

fn script(recipe: &str, args: Value) -> String {
    format!(
        "((a,sensitive) => {{{DOM_GUARDS}{recipe}}})({args},{})",
        json!(CREDENTIAL)
    )
}

const SELECTOR_CLICK: &str = r#"
for (const el of matches(a.selector)) {
    if (!onscreen(el)) continue;
    const r = el.getBoundingClientRect();
    const x = (Math.max(0, r.left) + Math.min(innerWidth, r.right)) / 2;
    const y = (Math.max(0, r.top) + Math.min(innerHeight, r.bottom)) / 2;
    const hit = document.elementFromPoint(x,y);
    if (credential(el) || !hit || credential(hit) || hit.shadowRoot || !el.contains(hit)) return null;
    return {x,y};
}
return null;
"#;

const POINT_CLICK: &str = r#"
const hit = document.elementFromPoint(a.x,a.y);
return hit && !credential(hit) && !hit.shadowRoot ? a : null;
"#;

const FOCUS: &str = r#"
const el = document.querySelector(a.selector);
if (!el || !onscreen(el) || credential(el) ||
    !(el instanceof HTMLTextAreaElement ||
      el instanceof HTMLInputElement && ['text','search','url','tel','email','number'].includes(el.type)) ||
    el.disabled || el.readOnly || el.form?.querySelector(sensitive)) return false;
el.focus({preventScroll:true});
return document.activeElement === el && !credential(el) &&
    !el.form?.querySelector(sensitive) && !(el instanceof HTMLInputElement && el.type === 'password');
"#;

const QUERY: &str = r#"
const elements = [];
for (const el of matches(a.selector)) {
    if (credential(el) || !onscreen(el) ||
        el.closest('input,textarea,select,form,[contenteditable],script,style,template')) continue;
    const {x,y,width:w,height:h} = el.getBoundingClientRect();
    const text = el.querySelector('input,textarea,select,form,[contenteditable],script,style,template')
        ? '' : el.innerText?.slice(0,120) ?? '';
    elements.push({tag:el.localName.slice(0,40), id:el.id.slice(0,120),
        class_name:(el.getAttribute('class') ?? '').slice(0,120), text, rect:{x,y,w,h}});
    if (elements.length >= 15) break;
}
return elements;
"#;

fn query_payload(raw: Value) -> Option<Value> {
    let mut elements = Vec::new();
    for item in raw.as_array()?.iter().take(15) {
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
        elements.push(json!({
            "tag": tag, "id": text("id", 120)?, "class_name": text("class_name", 120)?,
            "text": text("text", 120)?, "rect": {
                "x": rect.get("x")?.as_f64()?, "y": rect.get("y")?.as_f64()?,
                "w": rect.get("w")?.as_f64()?, "h": rect.get("h")?.as_f64()?,
            }
        }));
    }
    bounded(
        json!({"ok":true,"action":"query_dom","elements":elements}),
        &["elements"],
    )
}

fn bounded(mut value: Value, arrays: &[&str]) -> Option<Value> {
    let mut arrays = arrays.iter();
    while value.to_string().len() > MAX_OUTPUT_BYTES {
        let key = arrays.clone().next()?;
        if value
            .get_mut(*key)
            .and_then(Value::as_array_mut)
            .and_then(Vec::pop)
            .is_none()
        {
            arrays.next();
        }
        value["truncated"] = json!(true);
    }
    Some(value)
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

pub(crate) fn page_action(
    view: &wry::WebView,
    args: Value,
    deadline: Instant,
    current: impl Fn() -> bool + 'static,
    done: Done,
) {
    if view.url().ok().and_then(|url| http_url(&url)).is_none() {
        done(None);
        return;
    }
    let target = Target {
        core: view.webview(),
        deadline,
        current: Rc::new(current),
    };
    let Some(action) = Action::parse(&args) else {
        done(None);
        return;
    };
    match action {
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
        _ => {
            let (expression, text) = match action {
                Action::ClickPoint(x, y) => (script(POINT_CLICK, json!({"x":x,"y":y})), None),
                Action::ClickSelector(selector) => {
                    (script(SELECTOR_CLICK, json!({"selector":selector})), None)
                }
                Action::Type(selector, text) => (
                    script(FOCUS, json!({"selector":selector})),
                    Some(text.to_owned()),
                ),
                Action::Query(selector) => (script(QUERY, json!({"selector":selector})), None),
                _ => unreachable!("navigation and reload handled above"),
            };
            let query = matches!(action, Action::Query(_));
            let world = target.clone();
            target.world(move |context| {
                let Some(context) = context else {
                    done(None);
                    return;
                };
                let input = world.clone();
                world.evaluate(context, expression, false, move |result| {
                    if query {
                        done(result.and_then(query_payload));
                    } else if let Some(text) = text {
                        if result != Some(Value::Bool(true)) {
                            done(None);
                            return;
                        }
                        let chars = text.chars().count();
                        input.command("Input.insertText", json!({"text":text}), move |reply| {
                            done(reply.map(|_| json!({"ok":true,"action":"type","chars":chars})));
                        });
                    } else {
                        click(input, result, done);
                    }
                });
            });
        }
    }
}

const LIVE_SAMPLE: &str = r#"
async duration => {
    const start = performance.now();
    const initial = new Set(performance.getEntriesByType('resource'));
    const longTasks = [];
    let observer = null;
    const collect = list => {
        for (const entry of list) {
            if (longTasks.length === 25) break;
            longTasks.push({start_ms:entry.startTime - start,duration_ms:entry.duration});
        }
    };
    try {
        observer = new PerformanceObserver(list => collect(list.getEntries()));
        observer.observe({type:'longtask'});
    } catch {
        observer = null;
    }
    await new Promise(resolve => setTimeout(resolve, duration));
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
            duration_ms:entry.duration, status:entry.responseStatus || null});
    }
    resources.sort((a,b) => Number(b.status >= 400) - Number(a.status >= 400) ||
        b.duration_ms - a.duration_ms);
    return {resources:resources.slice(0,25), long_tasks:observer ? longTasks : null,
        sampled_ms:performance.now() - start};
}
"#;

const TIMELINE: &str = r#"(() => {
    const events = window.__zeusQaYtTimeline?.events;
    if (!Array.isArray(events)) return [];
    return events.slice(-48).map(e => ({
        kind: typeof e?.kind === 'string' ? e.kind.slice(0,32) : null,
        t_ms: typeof e?.t_ms === 'number' ? e.t_ms : null,
        ev: typeof e?.ev === 'string' ? e.ev.slice(0,32) : null,
        path: typeof e?.path === 'string' ? e.path.slice(0,64) : null,
        rs: typeof e?.rs === 'number' ? e.rs : null,
        ns: typeof e?.ns === 'number' ? e.ns : null,
        ct: typeof e?.ct === 'number' ? e.ct : null,
        ad_showing: e?.ad_showing === true, ad_interrupting: e?.ad_interrupting === true,
        dur_ms: typeof e?.dur_ms === 'number' ? e.dur_ms : null,
        status: typeof e?.status === 'number' ? e.status : null
    }));
})()"#;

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
                "slow":duration_ms >= 500.0,"http_error":status.map(|code| code >= 400)
            }))
        })
        .collect();
    let long_tasks = raw.get("long_tasks")?.as_array().map(|items| {
        items.iter().take(25).filter_map(|item| {
            Some(json!({"start_ms":number(item,"start_ms")?, "duration_ms":number(item,"duration_ms")?}))
        }).collect::<Vec<_>>()
    });
    Some(json!({
        "ok":true,"requested_ms":requested_ms,"sampled_ms":number(&raw,"sampled_ms")?,
        "resources":resources,"long_tasks":long_tasks
    }))
}

struct Receiver {
    receiver: ICoreWebView2DevToolsProtocolEventReceiver,
    token: i64,
}

impl Drop for Receiver {
    fn drop(&mut self) {
        // SAFETY: registration and removal are both on the WebView2 STA.
        let _ = unsafe {
            self.receiver
                .remove_DevToolsProtocolEventReceived(self.token)
        };
    }
}

struct Observation {
    target: Target,
    done: Completion,
    console: RefCell<Vec<Value>>,
    receivers: RefCell<Vec<Receiver>>,
    window_start: Cell<Option<f64>>,
    console_enabled: Cell<bool>,
    performance_enabled: Cell<bool>,
    network_enabled: Cell<bool>,
    loading_failed: Cell<u16>,
    timer: RefCell<Option<super::ContentPolicyTimeout>>,
}

impl Observation {
    fn settle(&self, result: Option<Value>) {
        self.timer.borrow_mut().take();
        self.receivers.borrow_mut().clear();
        if self.console_enabled.replace(false) {
            self.disable("Runtime.disable");
        }
        if self.performance_enabled.replace(false) {
            self.disable("Performance.disable");
        }
        if self.network_enabled.replace(false) {
            self.disable("Network.disable");
        }
        settle(&self.done, result);
    }

    fn disable(&self, method: &'static str) {
        let completion =
            CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
        // SAFETY: fixed domain cleanup on the same native target and STA.
        let _ = unsafe {
            self.target.core.CallDevToolsProtocolMethod(
                &HSTRING::from(method),
                &HSTRING::from("{}"),
                &completion,
            )
        };
    }

    fn watch(self: &Rc<Self>) {
        if !self.target.active() {
            self.settle(None);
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
            self.settle(None);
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
                let Some(start) = sample.window_start.get() else {
                    return Ok(());
                };
                handler(&sample, start, args);
                Ok(())
            }));
        let mut token = 0;
        // SAFETY: retain the receiver and its removal token for the window.
        if unsafe { receiver.add_DevToolsProtocolEventReceived(&handler, &mut token) }.is_err() {
            return false;
        }
        self.receivers
            .borrow_mut()
            .push(Receiver { receiver, token });
        true
    }

    fn start(self: &Rc<Self>, context: i64, duration_ms: u64, is_youtube: bool) {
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
                sample.window_start.take();
                let Some(payload) = reply.and_then(|reply| observation_payload(reply, duration_ms))
                else {
                    sample.settle(None);
                    return;
                };
                sample.finish(payload, is_youtube);
            },
        );
    }

    fn enable(self: &Rc<Self>, domain: &'static str, next: impl FnOnce() + 'static) {
        let sample = self.clone();
        let (method, enabled) = self.domain(domain);
        enabled.set(true);
        self.target.command(method, json!({}), move |reply| {
            if reply.is_none() {
                sample.domain(domain).1.set(false);
            }
            if sample.target.active() {
                next();
            } else {
                sample.settle(None);
            }
        });
    }

    fn domain(&self, domain: &str) -> (&'static str, &Cell<bool>) {
        match domain {
            "Performance" => ("Performance.enable", &self.performance_enabled),
            "Runtime" => ("Runtime.enable", &self.console_enabled),
            "Network" => ("Network.enable", &self.network_enabled),
            _ => unreachable!("closed CDP domain list"),
        }
    }

    fn finish(self: &Rc<Self>, mut payload: Value, is_youtube: bool) {
        let sample = self.clone();
        self.target.command("Performance.getMetrics", json!({}), move |reply| {
            payload["metrics"] = json!(reply.and_then(metrics));
            if !is_youtube {
                sample.deliver(payload, None);
                return;
            }
            let last = sample.clone();
            sample.target.command("Runtime.evaluate", json!({
                "expression":TIMELINE,"returnByValue":true,"silent":true,
                "timeout":sample.target.deadline.saturating_duration_since(Instant::now()).as_millis() as u64
            }), move |reply| last.deliver(payload, reply));
        });
    }

    fn deliver(&self, mut payload: Value, timeline: Option<Value>) {
        let events = timeline
            .as_ref()
            .filter(|value| value.get("exceptionDetails").is_none())
            .and_then(|value| value.pointer("/result/value")?.as_array())
            .map(|events| {
                events
                    .iter()
                    .take(48)
                    .filter_map(youtube_timeline_event)
                    .collect::<Vec<_>>()
            });
        payload["youtube_timeline"] = json!(events);
        // Fixed classifications avoid sharing console arguments, text, stack,
        // URLs or object previews, all of which can contain credentials.
        payload["console"] = json!(self.console_enabled.get().then(|| self.console.take()));
        payload["network_loading_failed_events"] = json!(self
            .network_enabled
            .get()
            .then(|| self.loading_failed.get()));
        self.settle(
            self.target
                .active()
                .then(|| {
                    bounded(
                        payload,
                        &["resources", "long_tasks", "console", "youtube_timeline"],
                    )
                })
                .flatten(),
        );
    }
}

fn console_event(raw: &str, start: f64) -> Option<Value> {
    if raw.len() > 12 * 1024 {
        return None;
    }
    let item: Value = serde_json::from_str(raw).ok()?;
    let elapsed_ms = item.get("timestamp")?.as_f64()? - start;
    if !(0.0..=8_000.0).contains(&elapsed_ms) {
        return None;
    }
    let level = match item.get("type")?.as_str()? {
        "warning" => "warning",
        "error" | "assert" => "error",
        _ => return None,
    };
    Some(json!({"level":level, "at_ms":elapsed_ms.round()}))
}

fn capture_console(
    sample: &Observation,
    start: f64,
    args: Option<ICoreWebView2DevToolsProtocolEventReceivedEventArgs>,
) {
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

pub(crate) fn observe(
    view: &wry::WebView,
    duration_ms: u64,
    deadline: Instant,
    current: impl Fn() -> bool + 'static,
    done: Done,
) {
    let duration_ms = duration_ms.clamp(500, 6000);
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
    let sample = Rc::new(Observation {
        target,
        done: Rc::new(RefCell::new(Some(done))),
        console: RefCell::new(Vec::with_capacity(25)),
        receivers: RefCell::new(Vec::with_capacity(2)),
        window_start: Cell::new(None),
        console_enabled: Cell::new(false),
        performance_enabled: Cell::new(false),
        network_enabled: Cell::new(false),
        loading_failed: Cell::new(0),
        timer: RefCell::new(None),
    });
    sample.watch();
    if sample.done.borrow().is_none() {
        return;
    }
    let pending = sample.clone();
    sample.target.world(move |context| {
        let Some(context) = context else {
            pending.settle(None);
            return;
        };
        let console = pending.listen("Runtime.consoleAPICalled", capture_console);
        let network = pending.listen("Network.loadingFailed", |sample, _, _| {
            sample
                .loading_failed
                .set(sample.loading_failed.get().saturating_add(1));
        });
        let after_performance = pending.clone();
        pending.enable("Performance", move || {
            let after_runtime = after_performance.clone();
            let enable_network = move || {
                let after_network = after_runtime.clone();
                let start = move || after_network.start(context, duration_ms, is_youtube);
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

#[cfg(test)]
mod tests {
    use super::*;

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
    fn credential_fields_do_not_leave_the_dom_payload() {
        assert!(CREDENTIAL.contains(r#"input[type="password" i]"#));
        assert!(CREDENTIAL.contains(r#"[autocomplete*="password" i]"#));
        assert!(FOCUS.contains("!credential(el)"));
        let payload = query_payload(json!([{
            "tag":"INPUT", "id":"secret", "text":"secret", "class_name":"secret",
            "rect":{"x":1,"y":2,"w":3,"h":4}
        }]))
        .unwrap();
        assert_eq!(payload["elements"], json!([]));
    }

    #[test]
    fn live_payload_discards_secrets_and_limits_serialized_bytes() {
        assert_eq!(
            console_event(
                r#"{"type":"warning","timestamp":100,"args":[{"value":"secret"}]}"#,
                90.0
            ),
            Some(json!({"level":"warning","at_ms":10.0}))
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
        let result = bounded(payload, &["resources"]).unwrap().to_string();
        assert!(result.len() <= 12 * 1024);
        assert!(!result.contains("secret"));
        assert!(result.contains("\"http_error\":true"));
    }
}
