//! Narrow, read-only QA diagnostics against an existing WebView2 instance.
//!
//! CDP `Performance.getMetrics` obtains a closed set of numeric metrics
//! without evaluating page scripts. The consented window counts browser Log,
//! JavaScript console/uncaught exceptions, network CDP events, and native
//! response status classes without correlating requests or documents.
//! **No request or response payload is read**, and page text/URLs/headers are
//! never recorded. The event receiver is unregistered at the deadline.
//! `None` for a category means its WebView2 CDP domain was unavailable;
//! a measured zero is meaningful *only within this short sample window*.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2, ICoreWebView2DevToolsProtocolEventReceiver, ICoreWebView2_2,
};
use webview2_com::{
    CallDevToolsProtocolMethodCompletedHandler, DevToolsProtocolEventReceivedEventHandler,
    WebResourceResponseReceivedEventHandler,
};
use windows_core::{Interface, HSTRING, PWSTR};
use wry::WebViewExtWindows;

use crate::ZeusDiagnosticCounts;

const MAX_METRICS_BYTES: usize = 24 * 1024;
const MAX_LOG_EVENT_BYTES: usize = 12 * 1024;
const MAX_RUNTIME_EVENT_BYTES: usize = 12 * 1024;
const MAX_COUNT: u16 = 1024;
const MAX_NAVIGATION_DURATION_MS: u16 = 60_000;
const MAX_SAMPLE_DURATION_MS: u16 = 1800;
const SAMPLE_WINDOW: Duration = Duration::from_millis(1_800);
// Leave time to receive the second CDP reply before the sample settles.
const SECOND_METRICS_READ: Duration = Duration::from_millis(1_400);

thread_local! {
    // Only one QA Work observation may run; Stop/navigation can cancel it
    // without exposing a tab identifier, receipt, or native CDP handle to JS.
    static ACTIVE_SAMPLE: RefCell<Option<Weak<Sample>>> = const { RefCell::new(None) };
}

/// Private CDP readings. Raw monotonic timestamps and cumulative counters
/// stay in this sampler. Only duration differences leave it.
#[derive(Clone, Copy, Default)]
struct MetricSnapshot {
    nodes: Option<u16>,
    navigation_start: Option<f64>,
    dom_content_loaded: Option<f64>,
    task_duration: Option<f64>,
    script_duration: Option<f64>,
}

fn read_metrics(response: &str) -> Option<MetricSnapshot> {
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
    // Unknown metrics are never stored. A duplicate known metric makes
    // the reply ambiguous and is refused, even when its value matches.
    let mut numbers = [None; 5];
    for item in metrics {
        let index = match item.get("name").and_then(|name| name.as_str()) {
            Some("Nodes") => 0,
            Some("NavigationStart") => 1,
            Some("DomContentLoaded") => 2,
            Some("TaskDuration") => 3,
            Some("ScriptDuration") => 4,
            _ => continue,
        };
        let number = item
            .get("value")
            .and_then(|number| number.as_f64())
            .filter(|number| number.is_finite() && *number >= 0.0);
        if numbers[index].replace(number).is_some() {
            return None;
        }
    }
    // The fact vocabulary's maximum is 1024. This is a saturated count,
    // never an exact count when the real document exceeds that threshold.
    let [nodes, navigation_start, dom_content_loaded, task_duration, script_duration] =
        numbers.map(Option::flatten);
    Some(MetricSnapshot {
        nodes: nodes
            .filter(|number| number.fract() == 0.0)
            .map(|number| number.min(f64::from(MAX_COUNT)) as u16),
        navigation_start: navigation_start.filter(|number| *number > 0.0),
        dom_content_loaded: dom_content_loaded.filter(|number| *number > 0.0),
        task_duration,
        script_duration,
    })
}

fn duration_ms(start: Option<f64>, end: Option<f64>, limit: u16) -> Option<u16> {
    let elapsed = (end? - start?) * 1000.0;
    (elapsed.is_finite() && elapsed >= 0.0 && elapsed <= f64::from(limit))
        .then(|| elapsed.round() as u16)
}

impl MetricSnapshot {
    fn same_navigation(self, last: Self) -> Option<bool> {
        Some(self.navigation_start? == last.navigation_start?)
    }

    fn dom_content_loaded_ms(self) -> Option<u16> {
        duration_ms(
            self.navigation_start,
            self.dom_content_loaded,
            MAX_NAVIGATION_DURATION_MS,
        )
    }

    fn sample_deltas(self, last: Self) -> (Option<u16>, Option<u16>) {
        if self.same_navigation(last) != Some(true) {
            return (None, None);
        }
        (
            duration_ms(
                self.task_duration,
                last.task_duration,
                MAX_SAMPLE_DURATION_MS,
            ),
            duration_ms(
                self.script_duration,
                last.script_duration,
                MAX_SAMPLE_DURATION_MS,
            ),
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LogLevel {
    Warning,
    Error,
    Assertion,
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
        "error" => Some(LogLevel::Error),
        "assert" => Some(LogLevel::Assertion),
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

struct HttpResponseRegistration {
    core: ICoreWebView2_2,
    token: i64,
}

impl Drop for HttpResponseRegistration {
    fn drop(&mut self) {
        // SAFETY: unregister the token on the exact STA-bound view that issued it.
        let _ = unsafe { self.core.remove_WebResourceResponseReceived(self.token) };
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum HttpErrorClass {
    Client,
    Server,
}

fn http_error_class(status: i32) -> Option<HttpErrorClass> {
    match status {
        400..=499 => Some(HttpErrorClass::Client),
        500..=599 => Some(HttpErrorClass::Server),
        _ => None,
    }
}

fn increment(counter: &Cell<u16>) {
    counter.set(counter.get().saturating_add(1).min(MAX_COUNT));
}

type Done = Box<dyn FnOnce(Option<ZeusDiagnosticCounts>)>;

use super::zeus_network_domain::{Buffers, NetworkLease};

struct Sample {
    core: ICoreWebView2,
    done: RefCell<Option<Done>>,
    timer: RefCell<Option<super::ContentPolicyTimeout>>,
    metrics_timer: RefCell<Option<super::ContentPolicyTimeout>>,
    registrations: RefCell<Vec<Registration>>,
    http_responses: RefCell<Option<HttpResponseRegistration>>,
    active: Cell<bool>,
    started: Instant,
    initial_metrics: Cell<Option<MetricSnapshot>>,
    final_metrics: Cell<Option<MetricSnapshot>>,
    performance: DomainLifecycle,
    log: DomainLifecycle,
    runtime: DomainLifecycle,
    network: DomainLifecycle,
    network_lease: RefCell<Option<Rc<NetworkLease>>>,
    request_listener: Cell<bool>,
    failed_listener: Cell<bool>,
    console_listener: Cell<bool>,
    exception_listener: Cell<bool>,
    warnings: Cell<u16>,
    errors: Cell<u16>,
    browser_log_errors: Cell<u16>,
    javascript_errors: Cell<u16>,
    javascript_assertions: Cell<u16>,
    uncaught_exceptions: Cell<u16>,
    requests: Cell<u16>,
    failed_or_cancelled: Cell<u16>,
    http_4xx: Cell<u16>,
    http_5xx: Cell<u16>,
    http_status_read_failed: Cell<bool>,
}

fn command(core: &ICoreWebView2, method: &'static str, state: Weak<Sample>) -> bool {
    let handler =
        CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, reply| {
            // The sample may have been stopped while the browser processed
            // this enable. Its matching disable was already submitted at
            // settle time; do not restart metrics or count stale events.
            if let Some(sample) = state.upgrade().filter(|sample| sample.within_window()) {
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
    request_metrics(sample, false);
}

fn request_metrics(sample: &Rc<Sample>, final_read: bool) {
    let weak = Rc::downgrade(sample);
    let handler =
        CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, data| {
            if let Some(sample) = weak.upgrade().filter(|sample| sample.within_window()) {
                let target = if final_read {
                    &sample.final_metrics
                } else {
                    &sample.initial_metrics
                };
                target.set(result.is_ok().then(|| read_metrics(&data)).flatten());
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
            .filter(|state| state.within_window() && state.log.measured())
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
            Some(LogLevel::Warning) => increment(&sample.warnings),
            Some(LogLevel::Error) => {
                increment(&sample.errors);
                increment(&sample.browser_log_errors);
            }
            Some(LogLevel::Assertion) | None => {}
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
            .filter(|state| state.within_window() && state.network.measured())
        else {
            return Ok(());
        };
        // This event can carry full request URLs and headers. Deliberately do
        // not call ParameterObjectAsJson: count the event and nothing else.
        increment(&sample.requests);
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
            .filter(|state| state.within_window() && state.network.measured())
        else {
            return Ok(());
        };
        // Includes cancellation. No event JSON, URL, failed URL, headers,
        // request ID or errorText is ever read by the diagnostics collector.
        increment(&sample.failed_or_cancelled);
        Ok(())
    }));
    let mut token = 0;
    // SAFETY: pair the receiver with its native token for bounded deregistration.
    unsafe { receiver.add_DevToolsProtocolEventReceived(&handler, &mut token) }.ok()?;
    Some(Registration { receiver, token })
}

fn listen_http_response(sample: &Rc<Sample>) -> Option<HttpResponseRegistration> {
    // This is the exact selected view's CoreWebView2, not a profile-wide
    // observer. Replies may be for subresources or in-flight prior requests,
    // so publish response event counts, not top-document request outcomes.
    let core = sample.core.cast::<ICoreWebView2_2>().ok()?;
    let weak = Rc::downgrade(sample);
    let handler = WebResourceResponseReceivedEventHandler::create(Box::new(move |_, args| {
        let Some(sample) = weak.upgrade().filter(|state| state.within_window()) else {
            return Ok(());
        };
        if sample.http_status_read_failed.get()
            || (sample.http_4xx.get() == MAX_COUNT && sample.http_5xx.get() == MAX_COUNT)
        {
            return Ok(());
        }
        let mut status = 0;
        // SAFETY: callback args are live on the view's STA. The response
        // status is an integer. Do not inspect the Request, headers, reason
        // phrase or content, and do not retain the response COM object.
        let measured = args
            .and_then(|args| unsafe { args.Response() }.ok())
            .is_some_and(|response| unsafe { response.StatusCode(&mut status) }.is_ok());
        if !measured {
            sample.http_status_read_failed.set(true);
            return Ok(());
        }
        match http_error_class(status) {
            Some(HttpErrorClass::Client) => increment(&sample.http_4xx),
            Some(HttpErrorClass::Server) => increment(&sample.http_5xx),
            None => {}
        }
        Ok(())
    }));
    let mut token = 0;
    // SAFETY: handler/token are paired on this native STA-owned view.
    unsafe { core.add_WebResourceResponseReceived(&handler, &mut token) }.ok()?;
    Some(HttpResponseRegistration { core, token })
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
            .filter(|state| state.within_window() && state.runtime.measured())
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
            Some(LogLevel::Warning) => increment(&sample.warnings),
            Some(LogLevel::Error) => {
                increment(&sample.errors);
                increment(&sample.javascript_errors);
            }
            Some(LogLevel::Assertion) => {
                increment(&sample.errors);
                increment(&sample.javascript_assertions);
            }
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
            .filter(|state| state.within_window() && state.runtime.measured())
        else {
            return Ok(());
        };
        // An exception event contains stack text and page URLs. Never even
        // request its JSON: arrival is the only fact we need to count.
        increment(&sample.errors);
        increment(&sample.uncaught_exceptions);
        Ok(())
    }));
    let mut token = 0;
    // SAFETY: retain the token and receiver as one ownership unit until stop.
    unsafe { receiver.add_DevToolsProtocolEventReceived(&handler, &mut token) }.ok()?;
    Some(Registration { receiver, token })
}

impl Sample {
    fn within_window(&self) -> bool {
        self.active.get() && self.started.elapsed() < SAMPLE_WINDOW
    }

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
        let http_measured = self.http_responses.borrow_mut().take().is_some()
            && !self.http_status_read_failed.get();
        self.metrics_timer.borrow_mut().take();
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
        self.network_lease.take();
        let initial = self.initial_metrics.take();
        let last = self.final_metrics.take();
        let paired_metrics = initial.zip(last);
        // CDP is an additional rejection signal. Do not deliver even the
        // event counts if the target switched navigations during sampling.
        let inconsistent_navigation =
            paired_metrics.is_some_and(|(first, last)| first.same_navigation(last) == Some(false));
        let (main_thread_task_ms, main_thread_script_ms) =
            paired_metrics.map_or((None, None), |(first, last)| first.sample_deltas(last));
        let counts = ZeusDiagnosticCounts {
            dom_nodes: initial.and_then(|metrics| metrics.nodes),
            dom_content_loaded_ms: last
                .and_then(MetricSnapshot::dom_content_loaded_ms)
                .or_else(|| initial.and_then(MetricSnapshot::dom_content_loaded_ms)),
            main_thread_task_ms,
            main_thread_script_ms,
            // A warning could appear in both browser Log and Runtime. These
            // are severity *event counts*, not deduplicated unique errors.
            console_warnings: (self.log.measured() || self.runtime.measured())
                .then_some(self.warnings.get()),
            console_errors: (self.log.measured() || self.runtime.measured())
                .then_some(self.errors.get()),
            browser_log_errors: self.log.measured().then_some(self.browser_log_errors.get()),
            javascript_console_errors: measured_count(
                self.runtime.measured(),
                self.console_listener.get(),
                self.javascript_errors.get(),
            ),
            javascript_console_assertions: measured_count(
                self.runtime.measured(),
                self.console_listener.get(),
                self.javascript_assertions.get(),
            ),
            uncaught_exceptions: measured_count(
                self.runtime.measured(),
                self.exception_listener.get(),
                self.uncaught_exceptions.get(),
            ),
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
            network_http_4xx_responses: http_measured.then_some(self.http_4xx.get()),
            network_http_5xx_responses: http_measured.then_some(self.http_5xx.get()),
        };
        if let Some(done) = self.done.borrow_mut().take() {
            done((deliver && !inconsistent_navigation).then_some(counts));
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
        metrics_timer: RefCell::new(None),
        registrations: RefCell::new(Vec::with_capacity(5)),
        http_responses: RefCell::new(None),
        active: Cell::new(true),
        started: Instant::now(),
        initial_metrics: Cell::new(None),
        final_metrics: Cell::new(None),
        performance: DomainLifecycle::default(),
        log: DomainLifecycle::default(),
        runtime: DomainLifecycle::default(),
        network: DomainLifecycle::default(),
        network_lease: RefCell::default(),
        request_listener: Cell::new(false),
        failed_listener: Cell::new(false),
        console_listener: Cell::new(false),
        exception_listener: Cell::new(false),
        warnings: Cell::new(0),
        errors: Cell::new(0),
        browser_log_errors: Cell::new(0),
        javascript_errors: Cell::new(0),
        javascript_assertions: Cell::new(0),
        uncaught_exceptions: Cell::new(0),
        requests: Cell::new(0),
        failed_or_cancelled: Cell::new(0),
        http_4xx: Cell::new(0),
        http_5xx: Cell::new(0),
        http_status_read_failed: Cell::new(false),
    });
    ACTIVE_SAMPLE.with(|active| *active.borrow_mut() = Some(Rc::downgrade(&sample)));
    *sample.http_responses.borrow_mut() = listen_http_response(&sample);
    if let Some(log) = listen_log(&sample) {
        sample.registrations.borrow_mut().push(log);
        sample
            .log
            .dispatched(command(&sample.core, "Log.enable", Rc::downgrade(&sample)));
    }
    let mut runtime_receivers = false;
    if let Some(console) = listen_console_api(&sample) {
        sample.registrations.borrow_mut().push(console);
        sample.console_listener.set(true);
        runtime_receivers = true;
    }
    if let Some(exceptions) = listen_uncaught_exceptions(&sample) {
        sample.registrations.borrow_mut().push(exceptions);
        sample.exception_listener.set(true);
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
        let lease = Rc::new(NetworkLease::acquire(&sample.core, Buffers::default()));
        *sample.network_lease.borrow_mut() = Some(lease.clone());
        let weak = Rc::downgrade(&sample);
        lease.enable(move |ok| {
            if let Some(sample) = weak.upgrade().filter(|sample| sample.within_window()) {
                sample.network.acknowledged(ok);
            }
        });
    }
    sample.performance.dispatched(command(
        &sample.core,
        "Performance.enable",
        Rc::downgrade(&sample),
    ));
    let weak = Rc::downgrade(&sample);
    *sample.metrics_timer.borrow_mut() =
        super::schedule_browser_timeout(SECOND_METRICS_READ, move || {
            if let Some(sample) = weak.upgrade().filter(|sample| {
                sample.within_window()
                    && sample.performance.measured()
                    && sample.initial_metrics.get().is_some()
            }) {
                request_metrics(&sample, true);
            }
        });
    let keep = sample.clone();
    let timer = super::schedule_browser_timeout(SAMPLE_WINDOW, move || keep.finish());
    if let Some(timer) = timer {
        *sample.timer.borrow_mut() = Some(timer);
    } else {
        sample.cancel();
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
    fn only_allowlisted_metrics_exit_the_parser() {
        let read_node_count = |response| read_metrics(response).and_then(|metrics| metrics.nodes);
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
    fn performance_metrics_are_relative_bounded_and_joined_to_same_navigation() {
        let start = read_metrics(
            r#"{"metrics":[
            {"name":"NavigationStart","value":900.0},{"name":"DomContentLoaded","value":900.25},
            {"name":"TaskDuration","value":1000.0},{"name":"ScriptDuration","value":500.0},
            {"name":"AbsoluteSecret","value":"https://private.example/cookie"}]}"#,
        )
        .unwrap();
        let end = read_metrics(
            r#"{"metrics":[
            {"name":"NavigationStart","value":900.0},
            {"name":"TaskDuration","value":1000.012},{"name":"ScriptDuration","value":500.004}]}"#,
        )
        .unwrap();
        assert_eq!(start.dom_content_loaded_ms(), Some(250));
        assert_eq!(start.sample_deltas(end), (Some(12), Some(4)));
        let switched = MetricSnapshot {
            navigation_start: Some(999.0),
            ..end
        };
        assert_eq!(start.same_navigation(end), Some(true));
        assert_eq!(start.same_navigation(switched), Some(false));
        assert_eq!(start.sample_deltas(switched), (None, None));
        assert_eq!(
            start.sample_deltas(MetricSnapshot {
                task_duration: Some(1002.0),
                script_duration: Some(499.0),
                ..end
            }),
            (None, None)
        );
        assert_eq!(
            MetricSnapshot {
                dom_content_loaded: Some(1000.0),
                ..start
            }
            .dom_content_loaded_ms(),
            None
        );
        assert!(read_metrics(
            r#"{"metrics":[
            {"name":"TaskDuration","value":"untrusted"},
            {"name":"TaskDuration","value":1}]}"#
        )
        .is_none());
        assert!(read_metrics(&"x".repeat(MAX_METRICS_BYTES + 1)).is_none());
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
            console_api_level(r#"{"type":"assert","args":[{"value":"Authorization: secret"}]}"#),
            Some(LogLevel::Assertion)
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
    fn http_status_class_is_closed_and_counts_saturate() {
        for status in [400, 418, 499] {
            assert_eq!(http_error_class(status), Some(HttpErrorClass::Client));
        }
        for status in [500, 503, 599] {
            assert_eq!(http_error_class(status), Some(HttpErrorClass::Server));
        }
        for status in [-1, 0, 200, 399, 600] {
            assert_eq!(http_error_class(status), None);
        }
        let count = Cell::new(MAX_COUNT - 1);
        increment(&count);
        increment(&count);
        assert_eq!(count.get(), MAX_COUNT);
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
