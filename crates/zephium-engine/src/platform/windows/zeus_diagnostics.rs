//! Narrow, read-only QA diagnostics against an existing WebView2 instance.
//!
//! CDP `Performance.getMetrics` obtains node counts without evaluating page
//! scripts. A strictly bounded, consented two-second window also subscribes
//! to browser Log warnings/errors and counts Network.requestWillBeSent events.
//! **No request or response payload is read**, and page text/URLs/headers are
//! never recorded. The event receiver is unregistered at the deadline.
//! `None` for a category means its WebView2 CDP domain was unavailable;
//! a measured zero is meaningful *only within this short sample window*.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2, ICoreWebView2DevToolsProtocolEventReceiver,
};
use webview2_com::{
    CallDevToolsProtocolMethodCompletedHandler, DevToolsProtocolEventReceivedEventHandler,
};
use windows_core::{HSTRING, PWSTR};
use wry::WebViewExtWindows;

use crate::ZeusDiagnosticCounts;

const MAX_METRICS_BYTES: usize = 24 * 1024;
const MAX_LOG_EVENT_BYTES: usize = 12 * 1024;
const MAX_COUNT: u64 = 1024;
const SAMPLE_WINDOW: Duration = Duration::from_millis(1_800);

thread_local! {
    // Only one QA Work observation may run; Stop/navigation can cancel it
    // without exposing a tab identifier, receipt, or native CDP handle to JS.
    static ACTIVE_SAMPLE: RefCell<Option<Weak<Sample>>> = const { RefCell::new(None) };
}

/// Only allowed numeric facts survive decoding. CDP may add fields carrying
/// renderer details; the JSON is never saved, logged, or forwarded.
pub(super) fn read_node_count(response: &str) -> Option<u16> {
    if response.len() > MAX_METRICS_BYTES {
        return None;
    }
    let value: serde_json::Value = serde_json::from_str(response).ok()?;
    if value.get("error").is_some() {
        return None;
    }
    let metrics = value.get("metrics")?.as_array()?;
    if metrics.len() > 96 {
        return None;
    }
    let nodes = metrics
        .iter()
        .find(|item| item.get("name").and_then(|name| name.as_str()) == Some("Nodes"))?;
    let number = nodes.get("value")?.as_f64()?;
    if !number.is_finite() || number < 0.0 || number.fract() != 0.0 {
        return None;
    }
    // The fact vocabulary's maximum is 1024. This is a saturated count,
    // never an exact count when the real document exceeds that threshold.
    Some((number.min(MAX_COUNT as f64)) as u16)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LogLevel {
    Warning,
    Error,
}

fn log_level(event: &str) -> Option<LogLevel> {
    if event.len() > MAX_LOG_EVENT_BYTES {
        return None;
    }
    let event: serde_json::Value = serde_json::from_str(event).ok()?;
    // Only an enum value survives parsing. The site-provided text/source/URL
    // inside the CDP JSON is never copied into any persistent field or reply.
    match event.get("entry")?.get("level")?.as_str()? {
        "warning" => Some(LogLevel::Warning),
        "error" => Some(LogLevel::Error),
        _ => None,
    }
}

struct Registration {
    receiver: ICoreWebView2DevToolsProtocolEventReceiver,
    token: i64,
}

impl Drop for Registration {
    fn drop(&mut self) {
        // SAFETY: `token` comes from this exact receiver's successful native
        // registration and is removed once on the original WebView2 STA.
        let _ = unsafe {
            self.receiver
                .remove_DevToolsProtocolEventReceived(self.token)
        };
    }
}

type Done = Box<dyn FnOnce(Option<ZeusDiagnosticCounts>)>;

struct Sample {
    core: ICoreWebView2,
    done: RefCell<Option<Done>>,
    timer: RefCell<Option<super::ContentPolicyTimeout>>,
    registrations: RefCell<Vec<Registration>>,
    active: Cell<bool>,
    dom_nodes: Cell<Option<u16>>,
    log_enabled: Cell<bool>,
    network_enabled: Cell<bool>,
    warnings: Cell<u16>,
    errors: Cell<u16>,
    requests: Cell<u16>,
}

fn command(core: &ICoreWebView2, method: &'static str, state: Weak<Sample>) -> bool {
    let handler =
        CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, reply| {
            if let Some(sample) = state.upgrade() {
                let succeeded = result.is_ok() && !reply.contains("\"error\"");
                match method {
                    "Log.enable" => sample.log_enabled.set(succeeded),
                    "Network.enable" => sample.network_enabled.set(succeeded),
                    _ => {}
                }
            }
            Ok(())
        }));
    // SAFETY: this is a fixed, no-argument CDP domain-enable request against
    // an existing STA-bound WebView2 controller, not page-world evaluation.
    unsafe {
        core.CallDevToolsProtocolMethod(&HSTRING::from(method), &HSTRING::from("{}"), &handler)
    }
    .is_ok()
}

fn disable(core: &ICoreWebView2, method: &'static str) {
    let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
    // SAFETY: fixed CDP domain disable, same STA and existing native core.
    let _ = unsafe {
        core.CallDevToolsProtocolMethod(&HSTRING::from(method), &HSTRING::from("{}"), &handler)
    };
}

fn listen_log(sample: &Rc<Sample>) -> Option<Registration> {
    let name = HSTRING::from("Log.entryAdded");
    // SAFETY: core and literal event name remain live for WebView2's call.
    let receiver = unsafe { sample.core.GetDevToolsProtocolEventReceiver(&name) }.ok()?;
    let weak = Rc::downgrade(sample);
    let handler = DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
        let Some(sample) = weak.upgrade().filter(|state| state.active.get()) else {
            return Ok(());
        };
        let Some(args) = args else {
            return Ok(());
        };
        let mut raw = PWSTR::null();
        // SAFETY: live native event argument and initialized owned output.
        if unsafe { args.ParameterObjectAsJson(&mut raw) }.is_err() {
            return Ok(());
        }
        let Some(event) = super::take_pwstr_bounded(raw, MAX_LOG_EVENT_BYTES, MAX_LOG_EVENT_BYTES)
        else {
            return Ok(());
        };
        match log_level(&event) {
            Some(LogLevel::Warning) => sample
                .warnings
                .set(sample.warnings.get().saturating_add(1).min(1024)),
            Some(LogLevel::Error) => sample
                .errors
                .set(sample.errors.get().saturating_add(1).min(1024)),
            None => {}
        }
        Ok(())
    }));
    let mut token = 0;
    // SAFETY: same native receiver and exact out token; registration retained
    // and removed by Registration::drop when sampling ends.
    unsafe { receiver.add_DevToolsProtocolEventReceived(&handler, &mut token) }.ok()?;
    Some(Registration { receiver, token })
}

fn listen_network(sample: &Rc<Sample>) -> Option<Registration> {
    let name = HSTRING::from("Network.requestWillBeSent");
    // SAFETY: core and literal event name remain live for WebView2's call.
    let receiver = unsafe { sample.core.GetDevToolsProtocolEventReceiver(&name) }.ok()?;
    let weak = Rc::downgrade(sample);
    let handler = DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, _args| {
        let Some(sample) = weak.upgrade().filter(|state| state.active.get()) else {
            return Ok(());
        };
        // This event can carry full request URLs and headers. Deliberately do
        // not call ParameterObjectAsJson: count the event and nothing else.
        sample
            .requests
            .set(sample.requests.get().saturating_add(1).min(1024));
        Ok(())
    }));
    let mut token = 0;
    // SAFETY: same native receiver and exact out token, dropped after sample.
    unsafe { receiver.add_DevToolsProtocolEventReceived(&handler, &mut token) }.ok()?;
    Some(Registration { receiver, token })
}

impl Sample {
    fn cancel(&self) {
        self.settle(false);
    }

    fn finish(&self) {
        self.settle(true);
    }

    fn settle(&self, deliver: bool) {
        if !self.active.replace(false) {
            return;
        }
        self.registrations.borrow_mut().clear();
        self.timer.borrow_mut().take();
        // Never disrupt an unrelated CDP debugger unless this sample actually
        // enabled its own domain successfully.
        if self.log_enabled.get() {
            disable(&self.core, "Log.disable");
        }
        if self.network_enabled.get() {
            disable(&self.core, "Network.disable");
        }
        let counts = ZeusDiagnosticCounts {
            dom_nodes: self.dom_nodes.get(),
            console_warnings: self.log_enabled.get().then_some(self.warnings.get()),
            console_errors: self.log_enabled.get().then_some(self.errors.get()),
            network_requests: self.network_enabled.get().then_some(self.requests.get()),
        };
        if let Some(done) = self.done.borrow_mut().take() {
            done(deliver.then_some(counts));
        }
    }
}

/// Called from native Stop and lifecycle revocation. This removes event
/// subscriptions and cancels the timer; never returns any collected facts.
pub(crate) fn cancel_active() {
    let current = ACTIVE_SAMPLE.with(|active| active.borrow_mut().take());
    if let Some(sample) = current.and_then(|sample| sample.upgrade()) {
        sample.cancel();
    }
}

pub(crate) fn snapshot(
    view: &wry::WebView,
    done: impl FnOnce(Option<ZeusDiagnosticCounts>) + 'static,
) {
    cancel_active();
    let sample = Rc::new(Sample {
        core: view.webview().clone(),
        done: RefCell::new(Some(Box::new(done))),
        timer: RefCell::new(None),
        registrations: RefCell::new(Vec::with_capacity(2)),
        active: Cell::new(true),
        dom_nodes: Cell::new(None),
        log_enabled: Cell::new(false),
        network_enabled: Cell::new(false),
        warnings: Cell::new(0),
        errors: Cell::new(0),
        requests: Cell::new(0),
    });
    ACTIVE_SAMPLE.with(|active| *active.borrow_mut() = Some(Rc::downgrade(&sample)));
    if let Some(log) = listen_log(&sample) {
        sample.registrations.borrow_mut().push(log);
        let _ = command(&sample.core, "Log.enable", Rc::downgrade(&sample));
    }
    if let Some(network) = listen_network(&sample) {
        sample.registrations.borrow_mut().push(network);
        let _ = command(&sample.core, "Network.enable", Rc::downgrade(&sample));
    }
    let weak = Rc::downgrade(&sample);
    let handler =
        CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, data| {
            if let Some(sample) = weak.upgrade().filter(|state| state.active.get()) {
                sample
                    .dom_nodes
                    .set(result.is_ok().then(|| read_node_count(&data)).flatten());
            }
            Ok(())
        }));
    // SAFETY: `view` owns this STA-local WebView2 core, method and parameters
    // are fixed literal CDP values, and WebView2 retains the completion handler.
    let called = unsafe {
        sample.core.CallDevToolsProtocolMethod(
            &HSTRING::from("Performance.getMetrics"),
            &HSTRING::from("{}"),
            &handler,
        )
    };
    if called.is_err() {
        // A missing DOM metric is NOT an empty DOM. Console/Network may still
        // yield a bounded sample, otherwise the caller marks it unavailable.
    }
    let keep = sample.clone();
    let timer = super::schedule_browser_timeout(SAMPLE_WINDOW, move || keep.finish());
    if let Some(timer) = timer {
        *sample.timer.borrow_mut() = Some(timer);
    } else {
        sample.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_closed_node_metric_exits_the_page_diagnostic() {
        assert_eq!(
            read_node_count(
                r#"{"metrics":[{"name":"Documents","value":1},{"name":"Nodes","value":57},
                {"name":"UntrustedSiteValue","value":"private query and cookie"}]}"#
            ),
            Some(57)
        );
        assert_eq!(
            read_node_count(r#"{"metrics":[{"name":"Nodes","value":50000}]}"#),
            Some(1024)
        );
        for bad in [
            r#"{"error":{"message":"blocked"},"metrics":[{"name":"Nodes","value":1}]}"#,
            r#"{"metrics":[{"name":"Nodes","value":-4}]}"#,
            r#"{"metrics":[{"name":"Nodes","value":1.5}]}"#,
            r#"{"metrics":[{"name":"Documents","value":1}]}"#,
            r#"{"result":{"metrics":[{"name":"Nodes","value":1}]}}"#,
        ] {
            assert_eq!(read_node_count(bad), None, "{bad}");
        }
    }

    #[test]
    fn console_log_parser_discards_untrusted_text_and_unknown_entries() {
        assert_eq!(
            log_level(r#"{"entry":{"level":"warning","text":"secret"}}"#),
            Some(LogLevel::Warning)
        );
        assert_eq!(
            log_level(r#"{"entry":{"level":"error","url":"https://private.example/key"}}"#),
            Some(LogLevel::Error)
        );
        assert_eq!(
            log_level(r#"{"entry":{"level":"info","text":"secret"}}"#),
            None
        );
        assert_eq!(log_level(r#"{"entry":{"level":"warning"}} trailing"#), None);
        assert_eq!(log_level(&"x".repeat(MAX_LOG_EVENT_BYTES + 1)), None);
    }
}
