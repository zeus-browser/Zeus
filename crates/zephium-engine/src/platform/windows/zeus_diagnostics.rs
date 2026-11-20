//! Narrow, read-only QA diagnostics against an existing WebView2 instance.
//!
//! CDP `Performance.getMetrics` obtains node counts without evaluating page
//! scripts. A strictly bounded, consented two-second window also subscribes
//! to browser Log, JavaScript Console/uncaught exceptions and counts
//! Network.requestWillBeSent events.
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
const MAX_RUNTIME_EVENT_BYTES: usize = 12 * 1024;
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

/// Runtime.consoleAPICalled is the actual JavaScript console stream. CDP Log
/// is a separate browser log and must not be mistaken for console.error.
/// Both are classified on the native STA; arguments and stack frames are
/// never retained, forwarded or included in the summary.
fn console_api_level(event: &str) -> Option<LogLevel> {
    if event.len() > MAX_RUNTIME_EVENT_BYTES {
        return None;
    }
    let event: serde_json::Value = serde_json::from_str(event).ok()?;
    match event.get("type")?.as_str()? {
        "warning" => Some(LogLevel::Warning),
        "error" | "assert" => Some(LogLevel::Error),
        _ => None,
    }
}

fn measured_count(domain_enabled: bool, listener_installed: bool, count: u16) -> Option<u16> {
    (domain_enabled && listener_installed).then_some(count)
}

/// CDP completion callbacks can arrive after Stop or the 1800ms deadline.
/// A successful COM *dispatch* must be followed by a matching disable even
/// if the enable acknowledgement has not arrived by sample settlement.
/// Otherwise the domain can become enabled after the original cleanup ran.
/// Only a completed successful enable qualifies measured event counts.
#[derive(Default)]
struct DomainLifecycle {
    enable_dispatched: Cell<bool>,
    enable_acknowledged: Cell<bool>,
}

impl DomainLifecycle {
    fn dispatched(&self, accepted: bool) {
        self.enable_dispatched.set(accepted);
    }

    fn acknowledged(&self, succeeded: bool) {
        self.enable_acknowledged.set(succeeded);
    }

    fn measured(&self) -> bool {
        self.enable_acknowledged.get()
    }

    fn should_disable(&self) -> bool {
        self.enable_dispatched.get()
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
    performance: DomainLifecycle,
    log: DomainLifecycle,
    runtime: DomainLifecycle,
    network: DomainLifecycle,
    request_listener: Cell<bool>,
    failed_listener: Cell<bool>,
    warnings: Cell<u16>,
    errors: Cell<u16>,
    requests: Cell<u16>,
    failed_or_cancelled: Cell<u16>,
}

fn command(core: &ICoreWebView2, method: &'static str, state: Weak<Sample>) -> bool {
    let handler =
        CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, reply| {
            // The sample may have been stopped while the browser processed
            // this enable. Its matching disable was already submitted at
            // settle time; do not restart metrics or count stale events.
            if let Some(sample) = state.upgrade().filter(|sample| sample.active.get()) {
                let succeeded = result.is_ok() && !reply.contains("\"error\"");
                match method {
                    "Performance.enable" => {
                        sample.performance.acknowledged(succeeded);
                        if succeeded {
                            request_node_metrics(&sample);
                        }
                    }
                    "Log.enable" => sample.log.acknowledged(succeeded),
                    "Runtime.enable" => sample.runtime.acknowledged(succeeded),
                    "Network.enable" => sample.network.acknowledged(succeeded),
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

/// `Performance.getMetrics` is only meaningful after `Performance.enable`.
/// Starting it before enabling the CDP domain returns an empty metrics list
/// on some WebView2 engines, incorrectly presenting an unread DOM as zero.
fn request_node_metrics(sample: &Rc<Sample>) {
    let weak = Rc::downgrade(sample);
    let handler =
        CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, data| {
            if let Some(sample) = weak.upgrade().filter(|sample| sample.active.get()) {
                sample
                    .dom_nodes
                    .set(result.is_ok().then(|| read_node_count(&data)).flatten());
            }
            Ok(())
        }));
    // SAFETY: fixed read-only CDP method, same STA and native WebView2 core.
    let _ = unsafe {
        sample.core.CallDevToolsProtocolMethod(
            &HSTRING::from("Performance.getMetrics"),
            &HSTRING::from("{}"),
            &handler,
        )
    };
}

fn listen_log(sample: &Rc<Sample>) -> Option<Registration> {
    let name = HSTRING::from("Log.entryAdded");
    // SAFETY: core and literal event name remain live for WebView2's call.
    let receiver = unsafe { sample.core.GetDevToolsProtocolEventReceiver(&name) }.ok()?;
    let weak = Rc::downgrade(sample);
    let handler = DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
        // CDP Log.enable replays entries collected before the diagnostic
        // began. Ignore everything delivered before enable completed: a
        // 1.8-second sample must never masquerade as the page's history.
        let Some(sample) = weak
            .upgrade()
            .filter(|state| state.active.get() && state.log.measured())
        else {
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
        let Some(sample) = weak
            .upgrade()
            .filter(|state| state.active.get() && state.network.measured())
        else {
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

fn listen_network_failed(sample: &Rc<Sample>) -> Option<Registration> {
    let name = HSTRING::from("Network.loadingFailed");
    // SAFETY: this is a fixed CDP event receiver on the existing live STA.
    let receiver = unsafe { sample.core.GetDevToolsProtocolEventReceiver(&name) }.ok()?;
    let weak = Rc::downgrade(sample);
    let handler = DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, _args| {
        let Some(sample) = weak
            .upgrade()
            .filter(|state| state.active.get() && state.network.measured())
        else {
            return Ok(());
        };
        // Includes cancellation. No event JSON, URL, failed URL, headers,
        // request ID or errorText is ever read by the diagnostics collector.
        sample
            .failed_or_cancelled
            .set(sample.failed_or_cancelled.get().saturating_add(1).min(1024));
        Ok(())
    }));
    let mut token = 0;
    // SAFETY: pair the receiver with its native token for bounded deregistration.
    unsafe { receiver.add_DevToolsProtocolEventReceived(&handler, &mut token) }.ok()?;
    Some(Registration { receiver, token })
}

fn listen_console_api(sample: &Rc<Sample>) -> Option<Registration> {
    let name = HSTRING::from("Runtime.consoleAPICalled");
    // SAFETY: fixed event name and the exact live STA-bound native WebView2.
    let receiver = unsafe { sample.core.GetDevToolsProtocolEventReceiver(&name) }.ok()?;
    let weak = Rc::downgrade(sample);
    let handler = DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
        // Runtime.enable can replay prior console messages. Only count new
        // events *after* the domain activation callback has completed.
        let Some(sample) = weak
            .upgrade()
            .filter(|state| state.active.get() && state.runtime.measured())
        else {
            return Ok(());
        };
        let Some(args) = args else {
            return Ok(());
        };
        let mut raw = PWSTR::null();
        // SAFETY: WebView2 owns this callback argument. The bounded helper
        // releases the returned COM-owned string exactly once on all paths.
        if unsafe { args.ParameterObjectAsJson(&mut raw) }.is_err() {
            return Ok(());
        }
        let Some(event) =
            super::take_pwstr_bounded(raw, MAX_RUNTIME_EVENT_BYTES, MAX_RUNTIME_EVENT_BYTES)
        else {
            return Ok(());
        };
        match console_api_level(&event) {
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
    // SAFETY: the registration token is stored with the receiver and removed
    // at the end of the bounded sample, on the same STA.
    unsafe { receiver.add_DevToolsProtocolEventReceived(&handler, &mut token) }.ok()?;
    Some(Registration { receiver, token })
}

fn listen_uncaught_exceptions(sample: &Rc<Sample>) -> Option<Registration> {
    let name = HSTRING::from("Runtime.exceptionThrown");
    // SAFETY: exact native WebView2 controller with a fixed CDP event name.
    let receiver = unsafe { sample.core.GetDevToolsProtocolEventReceiver(&name) }.ok()?;
    let weak = Rc::downgrade(sample);
    let handler = DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, _args| {
        let Some(sample) = weak
            .upgrade()
            .filter(|state| state.active.get() && state.runtime.measured())
        else {
            return Ok(());
        };
        // An exception event contains stack text and page URLs. Never even
        // request its JSON: arrival is the only fact we need to count.
        sample
            .errors
            .set(sample.errors.get().saturating_add(1).min(1024));
        Ok(())
    }));
    let mut token = 0;
    // SAFETY: retain the token and receiver as one ownership unit until stop.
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
        // Pair every accepted enable dispatch with a disable in the same STA
        // command order, including still-pending enables. Checking only the
        // acknowledgement can leave late-enabled CDP domains running.
        if self.log.should_disable() {
            disable(&self.core, "Log.disable");
        }
        if self.performance.should_disable() {
            disable(&self.core, "Performance.disable");
        }
        if self.runtime.should_disable() {
            disable(&self.core, "Runtime.disable");
        }
        if self.network.should_disable() {
            disable(&self.core, "Network.disable");
        }
        let counts = ZeusDiagnosticCounts {
            dom_nodes: self.dom_nodes.get(),
            // A warning could appear in both browser Log and Runtime. These
            // are severity *event counts*, not deduplicated unique errors.
            console_warnings: (self.log.measured() || self.runtime.measured())
                .then_some(self.warnings.get()),
            console_errors: (self.log.measured() || self.runtime.measured())
                .then_some(self.errors.get()),
            // A CDP domain can be enabled even if only one receiver could
            // register. Do not return a fictitious 0 for a missing listener.
            network_requests: measured_count(
                self.network.measured(),
                self.request_listener.get(),
                self.requests.get(),
            ),
            network_loading_failed_events: measured_count(
                self.network.measured(),
                self.failed_listener.get(),
                self.failed_or_cancelled.get(),
            ),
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
        registrations: RefCell::new(Vec::with_capacity(5)),
        active: Cell::new(true),
        dom_nodes: Cell::new(None),
        performance: DomainLifecycle::default(),
        log: DomainLifecycle::default(),
        runtime: DomainLifecycle::default(),
        network: DomainLifecycle::default(),
        request_listener: Cell::new(false),
        failed_listener: Cell::new(false),
        warnings: Cell::new(0),
        errors: Cell::new(0),
        requests: Cell::new(0),
        failed_or_cancelled: Cell::new(0),
    });
    ACTIVE_SAMPLE.with(|active| *active.borrow_mut() = Some(Rc::downgrade(&sample)));
    if let Some(log) = listen_log(&sample) {
        sample.registrations.borrow_mut().push(log);
        sample
            .log
            .dispatched(command(&sample.core, "Log.enable", Rc::downgrade(&sample)));
    }
    let mut runtime_receivers = false;
    if let Some(console) = listen_console_api(&sample) {
        sample.registrations.borrow_mut().push(console);
        runtime_receivers = true;
    }
    if let Some(exceptions) = listen_uncaught_exceptions(&sample) {
        sample.registrations.borrow_mut().push(exceptions);
        runtime_receivers = true;
    }
    if runtime_receivers {
        sample.runtime.dispatched(command(
            &sample.core,
            "Runtime.enable",
            Rc::downgrade(&sample),
        ));
    }
    let mut network_receivers = false;
    if let Some(network) = listen_network(&sample) {
        sample.registrations.borrow_mut().push(network);
        sample.request_listener.set(true);
        network_receivers = true;
    }
    if let Some(failed) = listen_network_failed(&sample) {
        sample.registrations.borrow_mut().push(failed);
        sample.failed_listener.set(true);
        network_receivers = true;
    }
    if network_receivers {
        sample.network.dispatched(command(
            &sample.core,
            "Network.enable",
            Rc::downgrade(&sample),
        ));
    }
    sample.performance.dispatched(command(
        &sample.core,
        "Performance.enable",
        Rc::downgrade(&sample),
    ));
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
    fn unacknowledged_but_dispatched_enable_still_requires_cleanup() {
        let pending = DomainLifecycle::default();
        assert!(!pending.measured());
        assert!(!pending.should_disable());
        pending.dispatched(true);
        assert!(
            pending.should_disable(),
            "Stop must pair even late CDP enables"
        );
        assert!(!pending.measured(), "pending enable is not a measured zero");
        pending.acknowledged(true);
        assert!(pending.measured());
        assert!(pending.should_disable());

        let rejected = DomainLifecycle::default();
        rejected.dispatched(false);
        assert!(!rejected.should_disable(), "no CDP request was sent");
    }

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

    #[test]
    fn javascript_console_classification_ignores_all_argument_contents() {
        assert_eq!(
            console_api_level(
                r#"{"type":"error","args":[{"value":"password=secret"}],"stackTrace":{"callFrames":[{"url":"https://sensitive.example"}]}}"#
            ),
            Some(LogLevel::Error)
        );
        assert_eq!(
            console_api_level(r#"{"type":"warning","args":[{"value":"Authorization: secret"}]}"#),
            Some(LogLevel::Warning)
        );
        assert_eq!(
            console_api_level(r#"{"type":"info","args":[{"value":"secret"}]}"#),
            None
        );
        assert_eq!(console_api_level(r#"{"type":"log"}"#), None);
        assert_eq!(console_api_level(r#"{"type":"error"}garbage"#), None);
        assert_eq!(
            console_api_level(&"A".repeat(MAX_RUNTIME_EVENT_BYTES + 1)),
            None
        );
    }

    #[test]
    fn missing_cdp_domain_or_event_receiver_is_unmeasured_not_a_zero_count() {
        assert_eq!(measured_count(false, false, 0), None);
        assert_eq!(measured_count(false, true, 0), None);
        assert_eq!(measured_count(true, false, 0), None);
        assert_eq!(measured_count(true, true, 0), Some(0));
        assert_eq!(measured_count(true, true, 18), Some(18));
    }
}
