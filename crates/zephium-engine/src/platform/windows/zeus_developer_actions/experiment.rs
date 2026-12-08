//! Fixed startup sampling and a one-shot native reload witness.

use super::super::zeus_developer_telemetry::{
    capture_runtime_diagnostics, clock_skew_ms, correlate_data_consumptions_with_network,
    correlate_scriptlet_trace_with_network, event_loss, media_pipeline, navigation_transitions,
    next_event_id, next_nav_id, page_capture_script, page_session_id, preserve_caller_stacks,
    scriptlet_observer_overhead, scriptlet_trace_dropped_range, MAX_SCRIPTLET_TRACE_EVENTS,
};
use super::async_trace;
use super::timeline_expression;
use super::{
    add_navigation, body_store, bounded, developer_script_allowed, eval_js_expression, failure,
    http_url, mark_zero_events, network, redact_sensitive_json, runtime_evaluation, sample_failure,
    script_evaluation, scriptlet_trace_event, start_page_capture, stop_page_capture, unavailable,
    youtube_timeline_event, BodyCaptures, CleanupDiagnostics, Receiver, Target,
};
use crate::navigation_epoch::NavigationEpochTracker;
use crate::ZeusPageExperiment;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2, ICoreWebView2NavigationStartingEventArgs,
    ICoreWebView2NavigationStartingEventArgs3, COREWEBVIEW2_NAVIGATION_KIND,
    COREWEBVIEW2_NAVIGATION_KIND_RELOAD,
};
use webview2_com::NavigationStartingEventHandler;
use windows_core::{Interface, PWSTR};
use wry::{NavigationId, WebViewExtWindows};

const RESOURCE_LIMIT: usize = 2500;
const TIMELINE_LIMIT: usize = 200;
const MAX_TARGET_SCRIPT_BYTES: usize = 8 * 1024;
const MAX_TRANSITION_SCRIPT_BYTES: usize = 8 * 1024;
const SPA_SAMPLE_RESERVE: Duration = Duration::from_millis(750);

impl ZeusPageExperiment {
    /// Apply the same credentials redaction used for experiment evidence.
    pub fn redact_sensitive_json(value: &mut Value) {
        redact_sensitive_json(value);
    }

    pub fn parse(args: &Value) -> Option<Self> {
        let mode = args.get("mode")?.as_str()?;
        let observe_ms = match args.get("observe_ms") {
            Some(value) => Some(value.as_u64()?),
            None => None,
        };
        let reload = match mode {
            "measure_now"
                if args.get("ignore_cache").is_none()
                    && observe_ms
                        .is_none_or(|ms| (1500..=crate::ZEUS_MAX_OBSERVE_MS).contains(&ms))
                    && args.get("preload_script").is_none() =>
            {
                None
            }
            "reload_benchmark" => {
                let ignore_cache = match args.get("ignore_cache") {
                    Some(value) => value.as_bool()?,
                    None => false,
                };
                let millis = observe_ms
                    .unwrap_or(6000)
                    .clamp(1500, crate::ZEUS_MAX_OBSERVE_MS);
                Some((ignore_cache, Duration::from_millis(millis)))
            }
            _ => return None,
        };
        if args.as_object()?.keys().any(|key| {
            !crate::ZeusBodyCaptureLimits::PROPERTIES
                .iter()
                .any(|(name, ..)| key == name)
                && !matches!(
                    key.as_str(),
                    "mode"
                        | "script"
                        | "observe_ms"
                        | "ignore_cache"
                        | "block_url_patterns"
                        | "preload_script"
                        | "clear_cache"
                        | "disable_cache"
                        | "capture_body_url_patterns"
                        | "metric_script"
                        | "target_ok_script"
                        | "stop_condition_script"
                        | "transition_mode"
                        | "transition_script"
                        | "capture_async_causality"
                        | "min_timer_ms"
                )
        }) {
            return None;
        }
        let script = match args.get("script") {
            None => None,
            Some(value) => {
                let source = value.as_str()?;
                developer_script_allowed(source)
                    .then(|| source.to_owned())?
                    .into()
            }
        };
        let patterns = |key, limit| match args.get(key) {
            None => Some(Vec::new()),
            Some(value) if reload.is_some() => {
                let patterns = value.as_array()?;
                (patterns.len() <= limit).then_some(())?;
                patterns
                    .iter()
                    .map(|value| {
                        let pattern = value.as_str()?;
                        (!pattern.is_empty()
                            && pattern.chars().count() <= 256
                            && !pattern.chars().any(char::is_control))
                        .then(|| pattern.to_owned())
                    })
                    .collect()
            }
            Some(_) => None,
        };
        let flag = |key| match args.get(key) {
            None => Some(false),
            Some(value) if reload.is_some() => value.as_bool(),
            Some(_) => None,
        };
        let trial_script = |key, limit| match args.get(key) {
            None => Some(None),
            Some(value) if reload.is_some() => {
                let source = value.as_str()?;
                (source.len() <= limit && developer_script_allowed(source))
                    .then(|| Some(source.to_owned()))
            }
            Some(_) => None,
        };
        let transition_mode = match args.get("transition_mode") {
            None => None,
            Some(value) if reload.is_some() => {
                let mode = value.as_str()?;
                Some(matches!(mode, "reload" | "spa_navigate").then(|| mode.to_owned())?)
            }
            Some(_) => return None,
        };
        let transition_script = trial_script("transition_script", MAX_TRANSITION_SCRIPT_BYTES)?;
        let spa = transition_mode.as_deref() == Some("spa_navigate");
        if spa != transition_script.is_some() {
            return None;
        }
        let capture_body_url_patterns = patterns("capture_body_url_patterns", 8)?;
        Some(Self {
            reload,
            script,
            block_url_patterns: patterns("block_url_patterns", 32)?,
            preload_script: trial_script("preload_script", usize::MAX)?,
            clear_cache: flag("clear_cache")?,
            disable_cache: flag("disable_cache")?,
            capture_body_url_patterns,
            body_capture_limits: crate::ZeusBodyCaptureLimits::parse(args)?,
            async_capture: crate::ZeusAsyncCapture::parse(args)?,
            page_capture_id: None,
            metric_script: trial_script("metric_script", 16 * 1024)?,
            target_ok_script: trial_script("target_ok_script", MAX_TARGET_SCRIPT_BYTES)?,
            stop_condition_script: trial_script("stop_condition_script", 8 * 1024)?,
            transition_mode,
            transition_script,
        })
    }

    pub fn has_script(&self) -> bool {
        self.script.is_some()
            || self.metric_script.is_some()
            || self.target_ok_script.is_some()
            || self.stop_condition_script.is_some()
            || self.transition_script.is_some()
            || self.is_spa()
    }

    pub fn reload_options(&self) -> Option<(bool, Duration)> {
        // SPA trials sample the current document through the script-authorized
        // path. Only full reloads need the desktop's fresh-document receipt.
        self.reload.filter(|_| !self.is_spa())
    }

    fn is_spa(&self) -> bool {
        self.transition_mode.as_deref() == Some("spa_navigate")
    }

    pub fn has_block_url_patterns(&self) -> bool {
        !self.block_url_patterns.is_empty() || self.preload_script.is_some()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BlockPhase {
    Applying,
    CancelledWhileApplying,
    Active,
    Clearing,
}

type CleanupReply = Box<dyn FnOnce(bool)>;

struct BlockRules {
    core: ICoreWebView2,
    attempt: Arc<AtomicBool>,
    phase: Cell<BlockPhase>,
    pending_clears: Cell<u8>,
    clear_failed: Cell<bool>,
    cleanup_replies: RefCell<Vec<CleanupReply>>,
    cleanup_diagnostics: CleanupDiagnostics,
    has_blocks: bool,
    disable_cache: bool,
    network: Option<super::NetworkLease>,
    preload_ids: RefCell<Vec<String>>,
    timeout: Cell<Option<super::super::ContentPolicyTimeout>>,
}

thread_local! {
    static BLOCK_RULES: RefCell<Vec<Rc<BlockRules>>> = const { RefCell::new(Vec::new()) };
}

impl BlockRules {
    fn occupied(core: &ICoreWebView2) -> bool {
        BLOCK_RULES.with_borrow(|rules| rules.iter().any(|rules| &rules.core == core))
    }

    fn install(
        target: Target,
        attempt: Arc<AtomicBool>,
        lifetime: Duration,
        (experiment, cleanup_diagnostics, capture_preload): (
            ZeusPageExperiment,
            CleanupDiagnostics,
            Option<String>,
        ),
        done: impl FnOnce(bool) + 'static,
    ) {
        if !target.active() || Self::occupied(&target.core) {
            done(false);
            return;
        }
        let buffers = super::network_buffers(
            experiment.body_capture_limits,
            !experiment.capture_body_url_patterns.is_empty(),
        );
        let ZeusPageExperiment {
            block_url_patterns: patterns,
            preload_script,
            clear_cache,
            disable_cache,
            ..
        } = experiment;
        let preloads = capture_preload.into_iter().chain(preload_script).collect();
        let has_blocks = !patterns.is_empty();
        let needs_network = has_blocks || clear_cache || disable_cache;
        let rules = Rc::new(Self {
            core: target.core.clone(),
            attempt,
            phase: Cell::new(BlockPhase::Applying),
            pending_clears: Cell::new(0),
            clear_failed: Cell::new(false),
            cleanup_replies: RefCell::default(),
            cleanup_diagnostics,
            has_blocks,
            disable_cache,
            network: needs_network.then(|| super::NetworkLease::acquire(&target.core, buffers)),
            preload_ids: RefCell::default(),
            timeout: Cell::new(None),
        });
        let weak = Rc::downgrade(&rules);
        let Some(timeout) = super::super::schedule_browser_timeout(lifetime, move || {
            if let Some(rules) = weak.upgrade() {
                rules.cleanup();
            }
        }) else {
            done(false);
            return;
        };
        rules.timeout.set(Some(timeout));
        BLOCK_RULES.with_borrow_mut(|active| active.push(rules.clone()));

        let finish_install =
            move |rules: Rc<Self>, target: Target, ok: bool, done: Box<dyn FnOnce(bool)>| {
                let cancelled =
                    rules.phase.replace(BlockPhase::Active) == BlockPhase::CancelledWhileApplying;
                let installed = !cancelled && ok && target.active();
                if !installed {
                    rules.cleanup();
                }
                done(installed);
            };

        let apply_preload = move |rules: Rc<Self>,
                                  target: Target,
                                  preloads: std::collections::VecDeque<String>,
                                  done: Box<dyn FnOnce(bool)>| {
            if preloads.is_empty() {
                finish_install(rules, target, true, done);
                return;
            }
            let t2 = target.clone();
            target.command("Page.enable", json!({}), move |reply| {
                if reply.is_none() || !t2.active() {
                    finish_install(rules, t2, false, done);
                    return;
                }
                let installing = rules.clone();
                let target = t2.clone();
                rules.install_preloads(
                    t2,
                    preloads,
                    Box::new(move |ok| {
                        finish_install(installing, target, ok, done);
                    }),
                );
            });
        };

        let done: Box<dyn FnOnce(bool)> = Box::new(done);
        if !needs_network {
            apply_preload(rules, target, preloads, done);
            return;
        }
        let mut commands = std::collections::VecDeque::new();
        if clear_cache {
            commands.push_back(("Network.clearBrowserCache", json!({})));
        }
        if disable_cache {
            commands.push_back(("Network.setCacheDisabled", json!({"cacheDisabled":true})));
        }
        if has_blocks {
            commands.push_back(("Network.setBlockedURLs", json!({"urls":patterns})));
        }
        let applying = rules.clone();
        rules
            .network
            .as_ref()
            .expect("network overrides need a lease")
            .enable(move |enabled| {
                if !enabled || !target.active() {
                    finish_install(applying, target, false, done);
                    return;
                }
                apply_network_settings(target, commands, move |target, ok| {
                    if ok {
                        apply_preload(applying, target, preloads, done);
                    } else {
                        finish_install(applying, target, false, done);
                    }
                });
            });
    }

    fn cleanup(self: &Rc<Self>) {
        drop(self.timeout.take());
        self.attempt.store(true, Ordering::Release);
        match self.phase.get() {
            BlockPhase::Applying => {
                self.phase.set(BlockPhase::CancelledWhileApplying);
                self.clear();
            }
            BlockPhase::Active => {
                self.phase.set(BlockPhase::Clearing);
                self.clear();
            }
            BlockPhase::CancelledWhileApplying | BlockPhase::Clearing => {}
        }
    }

    fn install_preloads(
        self: &Rc<Self>,
        target: Target,
        mut sources: std::collections::VecDeque<String>,
        done: Box<dyn FnOnce(bool)>,
    ) {
        let Some(source) = sources.pop_front() else {
            done(true);
            return;
        };
        let rules = self.clone();
        let pending = target.clone();
        target.command(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({"source":source}),
            move |reply| {
                let id = reply.as_ref().and_then(|r| r["identifier"].as_str());
                if let Some(id) = id {
                    rules.preload_ids.borrow_mut().push(id.to_owned());
                }
                if id.is_some() && pending.active() && rules.phase.get() == BlockPhase::Applying {
                    rules.install_preloads(pending, sources, done);
                } else {
                    done(false);
                }
            },
        );
    }

    fn clear(self: &Rc<Self>) {
        let preload_ids = self.preload_ids.take();
        // CDP can call back synchronously on dispatch failure. Reserve all
        // slots before a command can retire these rules.
        self.pending_clears.set(
            self.pending_clears.get()
                + u8::from(self.has_blocks)
                + u8::from(self.disable_cache)
                + preload_ids.len() as u8,
        );
        if self.has_blocks {
            let rules = self.clone();
            Target::command_on(
                &self.core,
                "Network.setBlockedURLs",
                json!({"urls":[]}),
                move |reply| {
                    if reply.is_none() {
                        eprintln!("Zeus QA temporary URL block cleanup was not acknowledged");
                    }
                    rules.clear_done(reply.is_some());
                },
            );
        }
        if self.disable_cache {
            let rules = self.clone();
            Target::command_on(
                &self.core,
                "Network.setCacheDisabled",
                json!({"cacheDisabled":false}),
                move |reply| rules.clear_done(reply.is_some()),
            );
        }
        self.remove_preloads(preload_ids, Box::new(|| {}));
        self.retire_if_cleared();
    }

    fn remove_preloads(self: &Rc<Self>, mut ids: Vec<String>, done: Box<dyn FnOnce()>) {
        if let Some(id) = ids.pop() {
            let rules = self.clone();
            self.remove_preload(id, move || rules.remove_preloads(ids, done));
        } else {
            done();
        }
    }

    fn remove_preload(self: &Rc<Self>, identifier: String, done: impl FnOnce() + 'static) {
        let rules = self.clone();
        Target::command_raw(
            &self.core,
            "Page.removeScriptToEvaluateOnNewDocument",
            json!({"identifier": identifier}),
            move |reply| {
                let (ok, hresult) = preload_removal_result(reply);
                if !ok {
                    rules.cleanup_diagnostics.record(
                        "Page.removeScriptToEvaluateOnNewDocument",
                        hresult,
                        "CDP preload unregistration failed",
                    );
                }
                rules.clear_done(ok);
                done();
            },
        );
    }

    fn clear_done(self: &Rc<Self>, ok: bool) {
        self.clear_failed.set(self.clear_failed.get() || !ok);
        self.pending_clears.set(self.pending_clears.get() - 1);
        self.retire_if_cleared();
    }

    fn retire_if_cleared(self: &Rc<Self>) {
        if self.phase.get() != BlockPhase::Clearing || self.pending_clears.get() != 0 {
            return;
        }
        BLOCK_RULES.with_borrow_mut(|active| active.retain(|entry| !Rc::ptr_eq(entry, self)));
        let replies = self.cleanup_replies.take();
        for reply in replies {
            reply(!self.clear_failed.get());
        }
    }
}

fn preload_removal_result(reply: super::RawReply) -> (bool, Option<i32>) {
    match reply {
        Err(error) | Ok((Some(error), _)) => (false, Some(error.code().0)),
        Ok((None, data)) => (
            data.len() <= super::MAX_REPLY_BYTES
                && serde_json::from_str::<Value>(&data)
                    .is_ok_and(|value| value.is_object() && value.get("error").is_none()),
            None,
        ),
    }
}

// Retire the preload before delivering the receipt so its asynchronous error
// can be included. The existing attempt cleanup still owns cache and URL rules.
fn retire_preload(attempt: &Arc<AtomicBool>, done: impl FnOnce() + 'static) {
    if let Some(rules) = active_rules(attempt) {
        if rules.phase.get() != BlockPhase::Active {
            rules
                .cleanup_replies
                .borrow_mut()
                .push(Box::new(|_| done()));
            return;
        }
        let ids = rules.preload_ids.take();
        if !ids.is_empty() {
            rules
                .pending_clears
                .set(rules.pending_clears.get() + ids.len() as u8);
            rules.remove_preloads(ids, Box::new(done));
            return;
        }
    }
    done();
}

fn apply_network_settings(
    target: Target,
    mut commands: std::collections::VecDeque<(&'static str, Value)>,
    done: impl FnOnce(Target, bool) + 'static,
) {
    let Some((method, params)) = commands.pop_front() else {
        done(target, true);
        return;
    };
    let next = target.clone();
    target.command(method, params, move |reply| {
        if reply.is_some() && next.active() {
            apply_network_settings(next, commands, done);
        } else {
            done(next, false);
        }
    });
}

fn active_rules(attempt: &Arc<AtomicBool>) -> Option<Rc<BlockRules>> {
    BLOCK_RULES.with_borrow(|active| {
        active
            .iter()
            .find(|rules| Arc::ptr_eq(attempt, &rules.attempt))
            .cloned()
    })
}

pub(crate) fn cleanup(attempt: &Arc<AtomicBool>, done: CleanupReply) {
    if let Some(rules) = active_rules(attempt) {
        rules.cleanup_replies.borrow_mut().push(done);
        rules.cleanup();
    } else {
        done(true);
    }
}

pub struct ZeusReloadWitness {
    pub(crate) original: NavigationEpochTracker,
    pub(crate) id: NavigationId,
    pub(crate) url: url::Url,
    started: Instant,
    network: Arc<Mutex<network::Trace>>,
    finished: Arc<AtomicBool>,
    bodies: Arc<Mutex<BodyCaptures>>,
    body_scope: body_store::Scope,
    cleanup: CleanupDiagnostics,
    attempt: Arc<AtomicBool>,
    page_capture_id: Option<String>,
}

impl Drop for ZeusReloadWitness {
    fn drop(&mut self) {
        self.finished.store(true, Ordering::Release);
    }
}

impl ZeusReloadWitness {
    pub fn started_at(&self) -> Instant {
        self.started
    }

    pub(crate) fn body_scope(&self) -> body_store::Scope {
        self.body_scope
    }
}

enum NetworkDocument {
    Reload {
        old_loader: String,
        start: Rc<Cell<ReloadStart>>,
    },
    Spa {
        loader: String,
        target: Target,
    },
}

impl NetworkDocument {
    fn accepts_response(&self, item: &Value) -> bool {
        item["loaderId"].as_str().is_some_and(|loader| {
            !loader.is_empty()
                && match self {
                    Self::Reload { old_loader, .. } => loader != old_loader,
                    Self::Spa {
                        loader: expected, ..
                    } => loader == expected,
                }
        })
    }
}

struct ReloadNetwork {
    trace: Arc<Mutex<network::Trace>>,
    bodies: Arc<Mutex<BodyCaptures>>,
    finished: Arc<AtomicBool>,
    started: Rc<Cell<Option<Instant>>>,
    window: Duration,
    revoked: Arc<AtomicBool>,
    receivers: RefCell<Vec<Receiver>>,
    navigation_listener: RefCell<Option<NavigationListener>>,
    domain: super::NetworkLease,
    async_lease: RefCell<Option<async_trace::Lease>>,
}

thread_local! {
    // The witness is Send, while the receiver and navigation tokens belong to this STA.
    static RELOAD_COLLECTORS: RefCell<Vec<std::rc::Weak<ReloadNetwork>>> = const { RefCell::new(Vec::new()) };
}

impl ReloadNetwork {
    fn for_witness(witness: &ZeusReloadWitness) -> Option<Rc<Self>> {
        RELOAD_COLLECTORS.with_borrow(|collectors| {
            collectors
                .iter()
                .filter_map(std::rc::Weak::upgrade)
                .find(|collector| Arc::ptr_eq(&collector.finished, &witness.finished))
        })
    }

    fn install(
        core: &ICoreWebView2,
        scope: super::super::content_filter::AdblockViewScope,
        window: Duration,
        revoked: Arc<AtomicBool>,
        (patterns, document, limits): (Vec<String>, NetworkDocument, crate::ZeusBodyCaptureLimits),
        (cleanup, async_capture): (&CleanupDiagnostics, crate::ZeusAsyncCapture),
    ) -> Option<Rc<Self>> {
        let trace = Arc::new(Mutex::new(network::Trace::for_scope(scope)));
        let finished = Arc::new(AtomicBool::new(false));
        let started = Rc::new(Cell::new(None::<Instant>));
        let mut receivers = Vec::new();
        let buffers = super::network_buffers(limits, !patterns.is_empty());
        let bodies = Arc::new(Mutex::new(BodyCaptures {
            limits,
            ..BodyCaptures::default()
        }));
        let capture = Rc::new((patterns, Rc::new(document)));
        let live = {
            let revoked = revoked.clone();
            let finished = finished.clone();
            let document = capture.1.clone();
            move || {
                !revoked.load(Ordering::Acquire)
                    && !finished.load(Ordering::Acquire)
                    && match document.as_ref() {
                        NetworkDocument::Reload { start, .. } => {
                            matches!(start.get(), ReloadStart::Started(..))
                        }
                        NetworkDocument::Spa { target, .. } => target.active(),
                    }
            }
        };
        let active = {
            let bodies = bodies.clone();
            let live = live.clone();
            let started = started.clone();
            let spa = matches!(capture.1.as_ref(), NetworkDocument::Spa { .. });
            move || {
                live()
                    && started.get().map_or(spa, |start| start.elapsed() <= window)
                    && bodies
                        .lock()
                        .is_ok_and(|bodies| bodies.drain_window.is_none())
            }
        };
        if async_capture != crate::ZeusAsyncCapture::default() {
            for method in async_trace::SCRIPT_EVENTS {
                let trace = trace.clone();
                let active = active.clone();
                let event_core = core.clone();
                if let Some(receiver) = network::listen(core, method, cleanup, move |args| {
                    if active() {
                        if let (Some(params), Ok(mut trace)) = (network::event(args), trace.lock())
                        {
                            let nav_id = trace.nav_id().to_owned();
                            trace.async_evidence.record_cdp_script(
                                method,
                                params,
                                &nav_id,
                                &event_core,
                            );
                        }
                    }
                }) {
                    receivers.push(receiver);
                }
            }
        }
        for method in [network::REQUEST, network::RESPONSE, network::FAILED] {
            let trace = trace.clone();
            let active = active.clone();
            let capture = capture.clone();
            let bodies = bodies.clone();
            let live = live.clone();
            receivers.push(network::listen(core, method, cleanup, move |args| {
                if !active() {
                    if method == network::FAILED && live() {
                        if let Some(id) =
                            network::event(args).as_ref().and_then(network::request_id)
                        {
                            if let Ok(mut bodies) = bodies.lock() {
                                bodies.fail_waiting(id);
                            }
                        }
                    }
                    return;
                }
                let started = Instant::now();
                if let Some(item) = network::event(args) {
                    if let Ok(mut trace) = trace.lock() {
                        let timing = trace.record(method, &item, true);
                        if let Ok(mut bodies) = bodies.lock() {
                            if let Some(timing) =
                                timing.filter(|_| capture.1.accepts_response(&item))
                            {
                                bodies.record(&capture.0, &item, timing);
                            } else if method == network::FAILED {
                                if let Some(id) = network::request_id(&item) {
                                    bodies.fail_waiting(id);
                                }
                            }
                        }
                    }
                }
                if let Ok(mut trace) = trace.lock() {
                    trace.overhead += started.elapsed();
                }
            })?);
        }
        {
            let core_for_body = core.clone();
            let all_bodies = bodies.clone();
            let finish_trace = trace.clone();
            let finished = finished.clone();
            let revoked = revoked.clone();
            receivers.push(network::listen(
                core,
                network::FINISHED,
                cleanup,
                move |args| {
                    if !live() {
                        return;
                    }
                    let started = Instant::now();
                    let Some(item) = network::event(args) else {
                        return;
                    };
                    let Some(id) = network::request_id(&item).map(str::to_owned) else {
                        return;
                    };
                    let fetch = if let Ok(mut trace) = finish_trace.lock() {
                        let fetch = all_bodies
                            .lock()
                            .is_ok_and(|mut bodies| bodies.begin(&item, &trace));
                        if active() || fetch {
                            trace.finish_request(&item);
                            trace.overhead += started.elapsed();
                        }
                        fetch
                    } else {
                        false
                    };
                    if !fetch {
                        return;
                    }
                    let bodies = all_bodies.clone();
                    let finished = finished.clone();
                    let revoked = revoked.clone();
                    let capture = capture.clone();
                    Target::command_raw(
                        &core_for_body,
                        "Network.getResponseBody",
                        json!({"requestId":id}),
                        move |reply| {
                            if !finished.load(Ordering::Acquire) {
                                let current = !revoked.load(Ordering::Acquire)
                                    && match capture.1.as_ref() {
                                        NetworkDocument::Reload { start, .. } => {
                                            matches!(start.get(), ReloadStart::Started(..))
                                        }
                                        NetworkDocument::Spa { target, .. } => (target.current)(),
                                    };
                                if let Ok(mut bodies) = bodies.lock() {
                                    bodies.complete(
                                        id,
                                        super::epoch_ms(),
                                        super::body_reply(reply, current),
                                    );
                                }
                            }
                        },
                    );
                },
            )?);
        }
        Some(Rc::new(Self {
            trace,
            bodies,
            finished,
            started,
            window,
            revoked,
            receivers: RefCell::new(receivers),
            navigation_listener: RefCell::new(None),
            domain: super::NetworkLease::acquire(core, buffers),
            async_lease: RefCell::default(),
        }))
    }

    fn enable_async(
        self: &Rc<Self>,
        target: &Target,
        options: crate::ZeusAsyncCapture,
        frame: (String, String),
        reload: bool,
        cleanup: CleanupDiagnostics,
        done: impl FnOnce() + 'static,
    ) {
        if options == crate::ZeusAsyncCapture::default() {
            done();
            return;
        }
        let network = self.clone();
        async_trace::enable(
            target,
            cleanup,
            options.enabled,
            move |lease, status, diagnostics| {
                if !network.finished.load(Ordering::Acquire) {
                    if let Ok(mut trace) = network.trace.lock() {
                        trace.async_setup(
                            options.enabled && status == "available",
                            (status, diagnostics),
                            frame,
                            reload,
                        );
                    }
                    *network.async_lease.borrow_mut() = lease;
                }
                done();
            },
        );
    }

    fn stop(&self) {
        drop(self.async_lease.take());
        self.finished.store(true, Ordering::Release);
        RELOAD_COLLECTORS.with_borrow_mut(|collectors| {
            collectors
                .retain(|collector| collector.as_ptr() != self && collector.strong_count() != 0);
        });
        self.stop_receivers();
    }

    fn stop_receivers(&self) {
        drop(self.navigation_listener.take());
        drop(self.receivers.take());
    }

    fn watch(self: Rc<Self>, deadline: Instant) -> bool {
        if self.revoked.load(Ordering::Acquire) || self.finished.load(Ordering::Acquire) {
            self.stop();
            return true;
        }
        if let Some(start) = self.started.get() {
            let end = start + self.window;
            if Instant::now() >= end {
                let done = self.bodies.lock().is_ok_and(|mut bodies| {
                    let pending = bodies.pending();
                    let prior = bodies.drain_window;
                    let window = bodies.close_admission(super::BodyDrainWindow {
                        started: end,
                        cutoff: end + super::BODY_DRAIN_GRACE,
                    });
                    if !pending || bodies.drain_expired() {
                        bodies.background_drain_waited = Some(if pending || prior.is_some() {
                            window.started.elapsed()
                        } else {
                            Duration::ZERO
                        });
                        true
                    } else {
                        false
                    }
                });
                if done {
                    // Freeze network events while keeping the debugger available to the sampler.
                    let awaiting_sample = Instant::now() < deadline
                        && self.async_lease.borrow().is_some()
                        && self
                            .trace
                            .lock()
                            .is_ok_and(|trace| trace.async_evidence.has_pending_continuations());
                    if !awaiting_sample {
                        self.stop();
                        return true;
                    }
                    self.stop_receivers();
                }
            }
        } else if Instant::now() >= deadline {
            self.stop();
            return true;
        }
        let timer = Rc::new(Cell::new(None));
        let fired = timer.clone();
        let handle = super::super::schedule_browser_timeout(Duration::from_millis(25), move || {
            fired.take();
            if !self.clone().watch(deadline) {
                if let Ok(mut bodies) = self.bodies.lock() {
                    bodies.drain_timer_failed = true;
                }
                self.stop();
            }
        });
        let installed = handle.is_some();
        timer.set(handle);
        installed
    }
}

struct NavigationListener {
    core: ICoreWebView2,
    token: Option<i64>,
    listening: Rc<Cell<bool>>,
    cleanup: CleanupDiagnostics,
}

impl Drop for NavigationListener {
    fn drop(&mut self) {
        self.listening.set(false);
        // SAFETY: the registration and removal are confined to this WebView2 STA.
        self.cleanup
            .unregister(&mut self.token, "NavigationStarting", |token| unsafe {
                self.core.remove_NavigationStarting(token)
            });
    }
}

fn reload_id(
    args: &ICoreWebView2NavigationStartingEventArgs,
    expected: &url::Url,
) -> Option<NavigationId> {
    let mut id = 0;
    let mut kind = COREWEBVIEW2_NAVIGATION_KIND::default();
    let mut uri = PWSTR::null();
    let typed = args
        .cast::<ICoreWebView2NavigationStartingEventArgs3>()
        .ok()?;
    // SAFETY: callback-scoped COM event and initialized, writable output slots.
    unsafe {
        typed.NavigationKind(&mut kind).ok()?;
        args.NavigationId(&mut id).ok()?;
    }
    if kind != COREWEBVIEW2_NAVIGATION_KIND_RELOAD {
        return None;
    }
    let read = unsafe { args.Uri(&mut uri) };
    let uri = super::super::take_pwstr_bounded(uri, 2048, 2048);
    read.ok()?;
    (http_url(&uri?)?.eq(expected)).then_some(NavigationId::from_raw(id))
}

#[derive(Clone, Copy)]
enum ReloadStart {
    Pending,
    Started(NavigationId, Instant),
    Refused,
}

struct PendingReload {
    target: Target,
    ack: Rc<Cell<Option<bool>>>,
    network: Rc<ReloadNetwork>,
    cleanup: CleanupDiagnostics,
    start: Rc<Cell<ReloadStart>>,
    original: NavigationEpochTracker,
    url: url::Url,
    body_scope: body_store::Scope,
    revoked: std::sync::Arc<std::sync::atomic::AtomicBool>,
    page_capture_id: Option<String>,
}

type ReloadResult = Result<ZeusReloadWitness, Value>;

impl PendingReload {
    fn finish(self, done: impl FnOnce(ReloadResult) + 'static) {
        // The original document permit ends when reload starts. Revocation
        // remains authoritative while the new document is being committed.
        if self.revoked.load(Ordering::Acquire) {
            done(Err(super::failure_payload(
                "scope_changed",
                "reload_revoked",
            )));
            return;
        }
        if self.ack.get() == Some(false) {
            done(Err(super::failure_payload(
                "transition_trigger",
                "reload_command_failed",
            )));
            return;
        }
        if Instant::now() >= self.target.deadline {
            done(Err(super::failure_payload(
                "reload_timeout",
                "reload_start_not_confirmed",
            )));
            return;
        }
        match self.start.get() {
            ReloadStart::Refused => done(Err(super::failure_payload(
                "scope_changed",
                "unexpected_navigation",
            ))),
            ReloadStart::Started(id, started) if self.ack.get() == Some(true) => {
                self.network.started.set(Some(started));
                done(Ok(ZeusReloadWitness {
                    original: self.original.clone(),
                    id,
                    url: self.url.clone(),
                    started,
                    network: self.network.trace.clone(),
                    finished: self.network.finished.clone(),
                    bodies: self.network.bodies.clone(),
                    body_scope: self.body_scope,
                    cleanup: self.cleanup.clone(),
                    attempt: self.revoked.clone(),
                    page_capture_id: self.page_capture_id,
                }));
            }
            _ => {
                let timer = Rc::new(Cell::new(None));
                let fired = timer.clone();
                let pending = Rc::new(RefCell::new(Some(done)));
                let callback = pending.clone();
                let handle =
                    super::super::schedule_browser_timeout(Duration::from_millis(20), move || {
                        fired.take();
                        let done = callback.borrow_mut().take();
                        if let Some(done) = done {
                            self.finish(done);
                        }
                    });
                if handle.is_none() {
                    let done = pending.borrow_mut().take();
                    if let Some(done) = done {
                        done(Err(super::failure_payload(
                            "reload_timeout",
                            "timer_registration_failed",
                        )));
                    }
                }
                timer.set(handle);
            }
        }
    }
}

const SNAPSHOT: &str = r#"(since, cutoff, isYouTube) => {
    const nav = performance.getEntriesByType('navigation')[0];
    if (!nav) return null;
    const elapsed = performance.now();
    const timeOrigin = performance.timeOrigin;
    const within = t => Number.isFinite(t) && t > since && t <= cutoff;
    const videos = document.querySelectorAll('video');
    const media = [];
    for (let i = 0; i < Math.min(videos.length, 4); i++) {
        const v = videos[i];
        media.push({paused:v.paused, ended:v.ended, ready_state:v.readyState,
            network_state:v.networkState, current_time:v.currentTime,
            t_ms:elapsed, epoch_ms:Math.round(timeOrigin + elapsed)});
    }
    const entries = performance.getEntriesByType('resource');
    const playerTimings = [];
    const resources = [];
    for (let i = Math.max(0, entries.length - 2500); i < entries.length; i++) {
        const entry = entries[i];
        if (!within(entry.responseEnd) || !Number.isFinite(entry.duration) || entry.duration < 0) continue;
        try {
            const url = new URL(entry.name);
            if (url.protocol !== 'http:' && url.protocol !== 'https:') continue;
            const player = isYouTube &&
                (url.hostname === 'www.youtube.com' || url.hostname === 'm.youtube.com' ||
                 url.hostname === 'youtubei.googleapis.com') &&
                /^\/youtubei\/v1\/(player|next)(?:\/|$)/.test(url.pathname);
            if (player) playerTimings.push(entry.duration);
            resources.push({origin:url.origin.slice(0, 260), duration_ms:entry.duration,
                initiator:entry.initiatorType.slice(0, 32), player_api:player,
                t_ms:entry.responseEnd, epoch_ms:Math.round(timeOrigin + entry.responseEnd)});
        } catch {}
    }
    resources.sort((a, b) => b.duration_ms - a.duration_ms);
    return {navigation:{ttfb_ms:within(nav.responseStart) ? nav.responseStart : null,
        dom_content_loaded_ms:within(nav.domContentLoadedEventEnd) ? nav.domContentLoadedEventEnd : null},
        media,
        ad_showing_now:isYouTube && elapsed <= cutoff &&
            document.getElementById('movie_player')?.classList.contains('ad-showing') === true,
        player_timings:playerTimings,
        document_visibility:document.visibilityState,
        has_focus:document.hasFocus(),
        slow_resources:resources.slice(0, 10), resources_truncated:entries.length > 2500,
        page_epoch_ms:Date.now(),
        clock_origin_epoch_ms:Math.round(timeOrigin), epoch_ms:Math.round(timeOrigin + elapsed),
        resource_count:entries.length, video_count:videos.length, sampled_at_ms:elapsed};
}"#;

pub(super) const STARTUP_TIMELINE: &str = r#"((captureId) => {
    const qa = window.__zeusQaYtTimeline;
    const st = window.__zeusQaScriptletTrace;
    const pipeline = window.__zeusQaMediaPipeline;
    const nav = window.__zeusQaNavTransitions;
    const vis = window.__zeusQaVisibility;
    const runtime = window.__zeusQaRuntimeDiag;
    const configured = captureId !== null && runtime?.capture_id === captureId;
    const scriptlet = st?.summary;
    const media = pipeline?.summary;
    const timers = runtime?.long_timers_summary;
    const loss = summary => ({
        dropped_events_count:summary?.dropped_events_count ?? null,
        truncated_fields_count:summary?.truncated_fields_count ?? null,
        omitted_fields:summary?.omitted_fields ?? null,
        init_events_preserved:summary?.init_events_preserved ?? null
    });
    return {
        caller_stacks:window.__zeusQaCallerStacks?.snapshot()?.stacks ?? null,
        caller_stacks_total:window.__zeusQaCallerStacks?.count?.() ?? null,
        events: qa?.events,
        startup: qa?.startup,
        initial_visibility:vis?.initial_visibility ?? document.visibilityState,
        final_visibility:document.visibilityState,
        visibility_changes:vis?.changes ?? [],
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
                         buffer_appends:pipeline?.buffer_appends, append_summary:pipeline?.append_summary},
        scriptlet: scriptlet?.events ?? st?.events,
        scriptlet_loss:loss(scriptlet),
        scriptlet_dropped: st?.dropped,
        scriptlet_dropped_range: st?.droppedRange,
        scriptlet_observer_overhead: st?.overhead
    };
})"#;

fn nonnegative(value: &Value) -> Option<f64> {
    value.as_f64().filter(|n| n.is_finite() && *n >= 0.0)
}

fn visibility_state(value: &Value) -> Option<&str> {
    value
        .as_str()
        .filter(|state| matches!(*state, "visible" | "hidden"))
}

fn payload(
    raw: Value,
    qa: Value,
    script_result: Option<Value>,
    experiment: &ZeusPageExperiment,
    is_youtube: bool,
    (since, cutoff): (f64, f64),
) -> Option<Value> {
    let sampled_at_ms = nonnegative(&raw["sampled_at_ms"])?;
    let visibility_changes: Vec<_> = qa["visibility_changes"]
        .as_array()
        .into_iter()
        .flatten()
        .take(32)
        .filter_map(|change| {
            Some(json!({
                "state": visibility_state(&change["state"])?,
                "t_ms": change["t_ms"].as_u64()?,
                "epoch_ms": change["epoch_ms"].as_u64()?,
            }))
        })
        .collect();
    let within = |value: &Value| nonnegative(value).filter(|n| *n >= since && *n <= cutoff);
    let reload = experiment.reload;
    let navigation = json!({
        "ttfb_ms":within(&raw["navigation"]["ttfb_ms"]),
        "dom_content_loaded_ms":within(&raw["navigation"]["dom_content_loaded_ms"]),
    });
    let media: Vec<_> = raw
        .get("media")?
        .as_array()?
        .iter()
        .take(4)
        .filter_map(|item| {
            let paused = item.get("paused")?.as_bool()?;
            let ended = item.get("ended")?.as_bool()?;
            let ready = item
                .get("ready_state")?
                .as_u64()
                .filter(|state| *state <= 4)?;
            Some(json!({
                "paused":paused,"ended":ended,"playing":!paused && !ended && ready >= 3,
                "ready_state":ready,
                "network_state":item["network_state"].as_u64().filter(|state| *state <= 3),
                "current_time":nonnegative(&item["current_time"]),
                "t_ms":nonnegative(&item["t_ms"]),"epoch_ms":item["epoch_ms"].as_u64()
            }))
        })
        .collect();
    let events = qa
        .get("events")
        .and_then(Value::as_array)
        .filter(|_| is_youtube);
    let timeline: Vec<_> = events
        .into_iter()
        .flatten()
        .take(TIMELINE_LIMIT)
        .filter(|item| within(&item["t_ms"]).is_some())
        .filter_map(youtube_timeline_event)
        .collect();
    let first_playing = timeline
        .iter()
        .filter(|item| item["kind"] == "media_events" && item["ev"] == "playing")
        .filter_map(|item| nonnegative(&item["t_ms"]))
        .min_by(f64::total_cmp);
    let nav_to_playing = if events.is_some() && !experiment.is_spa() {
        within(&qa["startup"]["first_playing_ms"]).or(first_playing)
    } else {
        None
    };
    let ad_showing_seen = events.is_some().then(|| {
        within(&qa["startup"]["first_ad_showing_ms"]).is_some()
            || raw["ad_showing_now"] == true
            || timeline
                .iter()
                .any(|item| item["kind"] == "ad_state" && item["ad_showing"] == true)
    });
    let (player_api_count, player_api_max_ms) = if is_youtube {
        let durations = raw
            .get("player_timings")?
            .as_array()?
            .iter()
            .take(RESOURCE_LIMIT)
            .filter_map(nonnegative);
        (
            Some(durations.clone().count()),
            durations.max_by(f64::total_cmp),
        )
    } else {
        (None, None)
    };
    let slow_resources: Vec<_> = raw
        .get("slow_resources")?
        .as_array()?
        .iter()
        .take(10)
        .filter_map(|item| {
            let origin = http_url(item.get("origin")?.as_str()?)?
                .origin()
                .ascii_serialization();
            let initiator = match item.get("initiator").and_then(Value::as_str) {
                Some(
                    kind @ ("audio" | "video" | "script" | "link" | "fetch" | "xmlhttprequest"
                    | "img" | "css" | "iframe"),
                ) => kind,
                _ => "other",
            };
            Some(json!({"origin":origin, "initiator":initiator,
            "player_api":is_youtube && item["player_api"] == true,
            "duration_ms":nonnegative(&item["duration_ms"])?,
            "t_ms":nonnegative(&item["t_ms"]),"epoch_ms":item["epoch_ms"].as_u64()}))
        })
        .collect();
    let scriptlet_trace: Vec<_> = qa
        .get("scriptlet")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .take(MAX_SCRIPTLET_TRACE_EVENTS)
                .filter_map(scriptlet_trace_event)
                .filter(|item| {
                    since == 0.0
                        || within(&item["t_ms"]).is_some()
                        || nonnegative(&item["t_ms"])
                            .zip(item["first_epoch_ms"].as_u64())
                            .zip(item["last_epoch_ms"].as_u64())
                            .is_some_and(|((first, from), to)| {
                                first <= cutoff && first + to.saturating_sub(from) as f64 >= since
                            })
                })
                .collect()
        })
        .unwrap_or_default();
    let scriptlet_dropped = qa
        .get("scriptlet_dropped")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let pipeline = media_pipeline(&qa["media_pipeline"], Some((since, cutoff)));
    let media_len = pipeline["events"].as_array().map_or(0, Vec::len);
    let media_dropped = pipeline["dropped"].as_u64().unwrap_or(0);
    let yt_len = timeline.len();
    let st_len = scriptlet_trace.len();
    let mut result = json!({
        "ok":true,"runner_ok":true,"mode":if reload.is_some() {"reload_benchmark"} else {"measure_now"},
        "observe_ms":reload.map(|(_, window)| window.as_millis() as u64),
        "ignore_cache":reload.map(|(ignore_cache, _)| ignore_cache),
        "clear_cache":experiment.clear_cache,
        "disable_cache":experiment.disable_cache,
        "block_url_pattern_count":experiment.block_url_patterns.len(),
        "preload_script_active":experiment.preload_script.is_some(),
        "sampled_at_ms":sampled_at_ms,"script_result":script_result,
        "clock_origin_epoch_ms":raw["clock_origin_epoch_ms"].as_u64(),"epoch_ms":raw["epoch_ms"].as_u64(),
        "navigation":navigation,"media":media,"youtube_timeline":timeline,
        "page_state":{"source":"page_observed","media":media},
        "media_pipeline":pipeline,
        "runtime_diagnostics":capture_runtime_diagnostics(&qa["runtime_diagnostics"], Some((since, cutoff)),
            experiment.async_capture, experiment.page_capture_id.as_deref()),
        "youtube_timeline_available":events.is_some(),
        "youtube_timeline_may_be_truncated":events.is_some_and(|events| events.len() >= TIMELINE_LIMIT),
        "scriptlet_trace":scriptlet_trace,
        "scriptlet_trace_dropped":scriptlet_dropped,
        "scriptlet_trace_dropped_range":scriptlet_trace_dropped_range(&qa["scriptlet_dropped_range"], scriptlet_dropped),
        "observer_diagnostics":{
            "scriptlet_observer_overhead":scriptlet_observer_overhead(&qa["scriptlet_observer_overhead"])
        },
        "nav_to_playing_ms":nav_to_playing,"ttfb_ms":navigation["ttfb_ms"],
        "dom_content_loaded_ms":navigation["dom_content_loaded_ms"],
        "ad_showing_seen":ad_showing_seen,"player_api_count":player_api_count,
        "player_api_max_ms":player_api_max_ms,"slow_resources":slow_resources,
        "resources_truncated":raw["resources_truncated"] == true,
        "completeness":{
            "ended_epoch_ms":raw["epoch_ms"].as_u64(),
            "clock_origin_epoch_ms":raw["clock_origin_epoch_ms"].as_u64(),
            "recorded_counts":{
                "youtube_timeline":yt_len,
                "media_pipeline":media_len,
                "scriptlet_trace":st_len,
                "slow_resources":slow_resources.len()
            },
            "dropped_counts":{
                "scriptlet_trace":scriptlet_dropped,
                "media_pipeline":media_dropped
            },
            "truncated":media_dropped > 0 || raw["resources_truncated"] == true,
            "stop_reason":"completed"
        }
    });
    result["document_visibility"] = json!(visibility_state(&raw["document_visibility"]));
    result["has_focus"] = json!(raw["has_focus"].as_bool());
    result["initial_visibility"] = json!(visibility_state(&qa["initial_visibility"]));
    result["final_visibility"] = json!(visibility_state(&qa["final_visibility"]));
    result["visibility_changes"] = json!(visibility_changes);
    let scriptlet_projection_drops = qa["scriptlet"].as_array().map_or(0, |rows| {
        rows.len().saturating_sub(MAX_SCRIPTLET_TRACE_EVENTS)
    });
    result["scriptlet_trace_loss"] = Value::Object(event_loss(
        &qa["scriptlet_loss"],
        scriptlet_projection_drops as u64,
        &["caller_stack", "primary_caller"],
    ));
    result["caller_stacks"] = Value::Null;
    result["caller_stacks_total"] = Value::Null;
    preserve_caller_stacks(&mut result, &qa);
    Some(result)
}

fn finish_sample(
    target: Target,
    raw: Value,
    qa: Value,
    experiment: ZeusPageExperiment,
    is_youtube: bool,
    window: (f64, f64),
    done: super::Done,
) {
    let done: super::Done = {
        let target = target.clone();
        let source = experiment.target_ok_script.clone();
        Box::new(move |result| {
            let Some(mut result) = result else {
                done(failure("snapshot_eval", "invalid_snapshot"));
                return;
            };
            let Some(source) = source else {
                result["target_ok"] = Value::Null;
                done(Some(result));
                return;
            };
            // Coerce in the renderer so only the predicate's boolean leaves it.
            let expression = format!(
                "({}).then(result => result.ok ? {{ok:true,value:!!result.value}} : result)",
                eval_js_expression(&source)
            );
            let current = target.clone();
            evaluate_trial(
                &target,
                expression,
                target.deadline.saturating_duration_since(Instant::now()),
                move |value| {
                    let ok = match value.map(script_evaluation) {
                        Some(Ok(Value::Bool(ok))) => ok,
                        outcome => {
                            done(script_failure(
                                &current,
                                "target_eval",
                                "predicate_evaluation_failed",
                                "target_ok_script",
                                outcome.and_then(Result::err),
                            ));
                            return;
                        }
                    };
                    result["target_ok"] = json!(ok);
                    done(Some(result));
                },
            );
        })
    };
    let Some(script_src) = experiment.script.clone() else {
        done(payload(raw, qa, None, &experiment, is_youtube, window));
        return;
    };
    let current = target.clone();
    evaluate_trial(
        &target,
        eval_js_expression(&script_src),
        target.deadline.saturating_duration_since(Instant::now()),
        move |reply| {
            let mut result = match reply.map(script_evaluation) {
                Some(Ok(value)) => value,
                outcome => {
                    done(script_failure(
                        &current,
                        "script_eval",
                        "evaluation_failed",
                        "script",
                        outcome.and_then(Result::err),
                    ));
                    return;
                }
            };
            redact_sensitive_json(&mut result);
            done(payload(
                raw,
                qa,
                Some(result),
                &experiment,
                is_youtube,
                window,
            ));
        },
    );
}

fn script_failure(
    target: &Target,
    stage: &'static str,
    reason: &'static str,
    script: &'static str,
    error: Option<Value>,
) -> Option<Value> {
    let mut payload = sample_failure(target, stage, reason)?;
    if let Some(error) = error.filter(|_| payload["failure_stage"] == stage) {
        payload["script_errors"][script] = error;
    }
    Some(payload)
}

fn evaluate_trial(
    target: &Target,
    expression: String,
    timeout: Duration,
    done: impl FnOnce(Option<Result<Value, Value>>) + 'static,
) {
    let current = target.clone();
    let done: super::Completion<Result<Value, Value>> = Rc::new(RefCell::new(Some(Box::new(done))));
    let expired = done.clone();
    let Some(timer) = super::super::schedule_browser_timeout(timeout, move || {
        super::settle(&expired, None);
    }) else {
        super::settle(&done, None);
        return;
    };
    target.command(
        "Runtime.evaluate",
        json!({
            "expression":expression,
            "returnByValue":true,"awaitPromise":true,"silent":true,
            "timeout":timeout.as_millis().max(1) as u64,
        }),
        move |reply| {
            drop(timer);
            let value = reply
                .filter(|_| current.active())
                .and_then(runtime_evaluation);
            super::settle(&done, value);
        },
    );
}

type StopError = (&'static str, Option<Value>);
type StopReply = Box<dyn FnOnce(Result<Option<u64>, StopError>, Duration)>;

struct StopPoll {
    target: Target,
    expression: Option<String>,
    started: Instant,
    ends: Instant,
    evaluation_started: Cell<Option<Instant>>,
    overhead: Cell<Duration>,
    finish: RefCell<Option<StopReply>>,
    timeout: Cell<Option<super::super::ContentPolicyTimeout>>,
}

impl StopPoll {
    fn settle(&self, matched: Result<Option<u64>, StopError>) {
        drop(self.timeout.take());
        let finish = self.finish.borrow_mut().take();
        if let Some(finish) = finish {
            self.record_evaluation_time();
            finish(matched, self.overhead.get());
        }
    }

    fn record_evaluation_time(&self) {
        if let Some(started) = self.evaluation_started.take() {
            self.overhead.set(self.overhead.get() + started.elapsed());
        }
    }

    fn check(self: Rc<Self>) {
        if self.finish.borrow().is_none() {
            return;
        }
        let now = Instant::now();
        if now >= self.ends || !self.target.active() {
            self.settle(Ok(None));
            return;
        }
        let Some(expression) = self.expression.clone() else {
            self.schedule_check(Duration::from_millis(50));
            return;
        };
        let next = self.clone();
        self.evaluation_started.set(Some(now));
        evaluate_trial(&self.target, expression, self.ends - now, move |value| {
            if next.finish.borrow().is_none() {
                return;
            }
            next.record_evaluation_time();
            if Instant::now() >= next.ends {
                next.settle(Ok(None));
                return;
            }
            match value.map(script_evaluation) {
                Some(Ok(Value::Bool(true))) => {
                    next.settle(Ok(Some(next.started.elapsed().as_millis() as u64)));
                }
                Some(Ok(Value::Bool(false))) => {
                    next.schedule_check(Duration::from_millis(250).saturating_sub(now.elapsed()));
                }
                outcome => next.settle(Err((
                    "predicate_evaluation_failed",
                    outcome.and_then(Result::err),
                ))),
            }
        });
    }

    fn schedule_check(self: &Rc<Self>, delay: Duration) {
        let timer = Rc::new(Cell::new(None));
        let fired = timer.clone();
        let poll = self.clone();
        let handle = super::super::schedule_browser_timeout(
            delay.max(Duration::from_millis(1)),
            move || {
                fired.take();
                poll.check();
            },
        );
        if handle.is_none() {
            self.settle(Err(("timer_registration_failed", None)));
        }
        timer.set(handle);
    }
}

const MAX_CUSTOM_METRICS_BYTES: usize = 16 * 1024;

fn metric_key_allowed(key: &str) -> bool {
    !key.is_empty() && key.chars().count() <= 128 && !body_store::text_has_credentials(key)
}

fn bound_metric(value: &mut Value, levels: u8) -> bool {
    match value {
        Value::Object(map) if levels > 0 => {
            map.retain(|key, value| metric_key_allowed(key) && bound_metric(value, levels - 1));
            true
        }
        Value::Array(items) if levels > 0 => {
            items.iter_mut().all(|item| bound_metric(item, levels - 1))
        }
        Value::String(text) if body_store::text_has_credentials(text) => {
            *text = "[redacted]".to_owned();
            true
        }
        Value::String(text) => text.chars().count() <= 1024,
        Value::Number(_) => value.as_f64().is_some_and(f64::is_finite),
        Value::Bool(_) | Value::Null => true,
        _ => false,
    }
}

fn custom_metrics(value: Value) -> Option<Value> {
    let Value::Object(map) = value else {
        return None;
    };
    let mut metrics = serde_json::Map::new();
    let mut bytes = 2; // Object braces.
    for (key, mut value) in map {
        if !metric_key_allowed(&key) || value.is_null() || !bound_metric(&mut value, 3) {
            continue;
        }
        let mut entry = json!({key.clone():value});
        redact_sensitive_json(&mut entry);
        let entry_bytes = entry.to_string().len() - 2 + usize::from(!metrics.is_empty());
        if bytes + entry_bytes <= MAX_CUSTOM_METRICS_BYTES {
            bytes += entry_bytes;
            let value = entry[key.as_str()].take();
            metrics.insert(key, value);
            if metrics.len() == 64 {
                break;
            }
        }
    }
    Some(Value::Object(metrics))
}

pub(super) struct TransitionClock {
    time_origin: f64,
    t0: f64,
    baseline_seq: u64,
    transitions: Vec<(f64, u64)>,
}

impl TransitionClock {
    pub(super) fn phase(&self, request_epoch: Option<f64>) -> &'static str {
        if request_epoch.is_some_and(|epoch| epoch >= self.time_origin + self.t0) {
            "post_transition"
        } else {
            "pre_transition"
        }
    }

    pub(super) fn seq(&self, request_epoch: Option<f64>) -> u64 {
        self.transitions
            .iter()
            .filter(|(time, _)| request_epoch.is_some_and(|epoch| epoch >= self.time_origin + time))
            .map(|(_, seq)| *seq)
            .max()
            .unwrap_or(self.baseline_seq)
    }

    pub(super) fn tag(&self, row: &mut Value, request_epoch: Option<f64>) {
        row["transition_phase"] = json!(self.phase(request_epoch));
        row["spa_nav_seq"] = json!(self.seq(request_epoch));
        row["request_start_observed"] = json!(request_epoch.is_some());
    }
}

struct SpaTrial {
    started: Instant,
    clock: TransitionClock,
    body_scope: body_store::Scope,
    page_id: String,
    network: Rc<ReloadNetwork>,
}

struct MeasureScripts {
    nav_id: String,
    evidence: Rc<RefCell<async_trace::Evidence>>,
    receivers: Vec<Receiver>,
    lease: Option<async_trace::Lease>,
}

impl MeasureScripts {
    fn start(target: &Target, cleanup: CleanupDiagnostics, done: impl FnOnce(Self) + 'static) {
        let nav_id = next_nav_id();
        let evidence = Rc::new(RefCell::new(async_trace::Evidence::default()));
        let receivers = async_trace::SCRIPT_EVENTS
            .into_iter()
            .filter_map(|method| {
                let evidence = evidence.clone();
                let nav_id = nav_id.clone();
                let current = target.clone();
                network::listen(&target.core, method, &cleanup, move |args| {
                    if current.active() {
                        if let Some(params) = network::event(args) {
                            evidence.borrow_mut().record_cdp_script(
                                method,
                                params,
                                &nav_id,
                                &current.core,
                            );
                        }
                    }
                })
            })
            .collect();
        async_trace::enable(target, cleanup, false, move |lease, status, diagnostics| {
            evidence.borrow_mut().setup_status = Some(status);
            evidence.borrow_mut().initialization_diagnostics = diagnostics;
            done(Self {
                nav_id,
                evidence,
                receivers,
                lease,
            });
        });
    }
}

enum Trial {
    Measure(Option<MeasureScripts>),
    Reload(ZeusReloadWitness),
    Spa(SpaTrial),
}

impl Trial {
    fn started_at(&self) -> Option<Instant> {
        match self {
            Self::Measure(_) => None,
            Self::Reload(witness) => Some(witness.started_at()),
            Self::Spa(trial) => Some(trial.started),
        }
    }
}

pub(crate) fn sample(
    view: &wry::WebView,
    (mut experiment, body_scope): (ZeusPageExperiment, body_store::Scope),
    reload: Option<ZeusReloadWitness>,
    deadline: Instant,
    current: impl Fn() -> bool + 'static,
    done: super::Done,
) {
    let trial_options = experiment.reload.is_some();
    if experiment.metric_script.as_ref().is_some_and(|script| {
        !trial_options || script.len() > 16 * 1024 || !developer_script_allowed(script)
    }) || experiment.target_ok_script.as_ref().is_some_and(|script| {
        !trial_options
            || script.len() > MAX_TARGET_SCRIPT_BYTES
            || !developer_script_allowed(script)
    }) || experiment
        .stop_condition_script
        .as_ref()
        .is_some_and(|script| {
            !trial_options || script.len() > 8 * 1024 || !developer_script_allowed(script)
        })
    {
        done(failure("validation", "invalid_trial_script"));
        return;
    }
    let Some(url) = view.url().ok().and_then(|url| http_url(&url)) else {
        done(failure("scope_changed", "http_document_unavailable"));
        return;
    };
    let target = Target {
        core: view.webview(),
        deadline,
        current: Rc::new(current),
    };
    let adblock = super::super::content_filter::AdblockViewScope::new(view);
    let is_youtube = matches!(url.host_str(), Some("www.youtube.com" | "m.youtube.com"));
    experiment.page_capture_id = match &reload {
        Some(witness) => witness.page_capture_id.clone(),
        None => {
            (experiment.async_capture != crate::ZeusAsyncCapture::default()).then(next_event_id)
        }
    };
    let setup_id = reload
        .is_none()
        .then(|| experiment.page_capture_id.clone())
        .flatten();
    let cleanup_id = experiment.page_capture_id.clone();
    let cleanup_target = target.clone();
    let current = target.current.clone();
    let (diagnostics, attempt) = reload.as_ref().map_or_else(
        || (CleanupDiagnostics::default(), None),
        |witness| (witness.cleanup.clone(), Some(witness.attempt.clone())),
    );
    let collector = reload.as_ref().and_then(ReloadNetwork::for_witness);
    let measure_cleanup = diagnostics.clone();
    let done: super::Done = Box::new(move |result| {
        stop_page_capture(&cleanup_target, cleanup_id.as_deref());
        if let Some(collector) = collector {
            collector.stop();
        }
        let deliver = move || {
            let result = if current() {
                result
            } else {
                failure("scope_changed", "document_or_permission_changed")
            };
            done(with_cleanup(result, &diagnostics));
        };
        if let Some(attempt) = attempt {
            retire_preload(&attempt, deliver);
        } else {
            deliver();
        }
    });
    let pending = target.clone();
    let capture_id = experiment
        .page_capture_id
        .clone()
        .filter(|_| experiment.async_capture.enabled);
    start_page_capture(
        &target,
        setup_id.as_deref(),
        experiment.async_capture,
        deadline.saturating_duration_since(Instant::now()),
        move || {
            let done: super::Done = if let Some(id) = capture_id {
                let drain = async_trace::PageDrain::start(pending.clone(), id);
                Box::new(move |mut result| {
                    let capture = drain.clone();
                    drain.finish(move || {
                        if let Some(payload) = &mut result {
                            capture.attach(payload);
                            async_trace::finalize_status(payload);
                        }
                        done(result);
                    });
                })
            } else {
                done
            };
            if experiment.is_spa() {
                let target = pending.clone();
                target.main_frame(&url, move |frame| {
                    if let Some(frame) = frame.filter(|_| pending.active()) {
                        start_spa(
                            (pending, adblock),
                            (experiment, body_scope),
                            frame,
                            is_youtube,
                            done,
                        );
                    } else {
                        done(sample_failure(
                            &pending,
                            "cdp_enable",
                            "spa_loader_unavailable",
                        ));
                    }
                });
            } else {
                let target = pending.clone();
                let capture = experiment.async_capture;
                let sample = move |trial| {
                    sample_window((pending, adblock), experiment, trial, is_youtube, done);
                };
                if let Some(witness) = reload {
                    sample(Trial::Reload(witness));
                } else if capture != crate::ZeusAsyncCapture::default() {
                    MeasureScripts::start(&target, measure_cleanup, move |scripts| {
                        sample(Trial::Measure(Some(scripts)));
                    });
                } else {
                    sample(Trial::Measure(None));
                }
            }
        },
    );
}

fn with_cleanup(mut result: Option<Value>, cleanup: &CleanupDiagnostics) -> Option<Value> {
    if let Some(payload) = &mut result {
        cleanup.report(&mut payload["observer_diagnostics"]);
    }
    result
}

fn sample_window(
    (target, adblock): (Target, super::super::content_filter::AdblockViewScope),
    experiment: ZeusPageExperiment,
    trial: Trial,
    is_youtube: bool,
    done: super::Done,
) {
    let spa = matches!(trial, Trial::Spa(_));
    let timing = trial
        .started_at()
        .zip(experiment.reload)
        .map(|(started, (_, window))| {
            let ends = started + window;
            // Some existing callers have a shorter overall deadline than observe_ms.
            let ends = if spa {
                ends.min(
                    target
                        .deadline
                        .checked_sub(SPA_SAMPLE_RESERVE)
                        .unwrap_or(started),
                )
            } else {
                ends
            };
            (started, ends)
        });
    if let Some((started, ends)) = timing.filter(|(_, ends)| {
        (spa || experiment.stop_condition_script.is_some()) && *ends > Instant::now()
    }) {
        let source = experiment.stop_condition_script.as_ref().map(|source| {
            format!(
                "({}).then(result => result.ok ? {{ok:true,value:Boolean(result.value)}} : result)",
                eval_js_expression(source)
            )
        });
        let sample_target = target.clone();
        let finish: StopReply = Box::new(move |matched, poll_overhead| {
            let matched = match matched {
                Ok(matched) => matched,
                Err((reason, error)) => {
                    done(script_failure(
                        &sample_target,
                        "stop_condition_eval",
                        reason,
                        "stop_condition_script",
                        error,
                    ));
                    return;
                }
            };
            sample_now(
                (sample_target, adblock),
                experiment,
                trial,
                is_youtube,
                (matched, poll_overhead),
                done,
            );
        });
        let poll = Rc::new(StopPoll {
            target,
            expression: source,
            started,
            ends,
            evaluation_started: Cell::new(None),
            overhead: Cell::new(Duration::ZERO),
            finish: RefCell::new(Some(finish)),
            timeout: Cell::new(None),
        });
        let on_timeout = poll.clone();
        let timer = super::super::schedule_browser_timeout(
            ends.saturating_duration_since(Instant::now())
                .max(Duration::from_millis(1)),
            move || on_timeout.settle(Ok(None)),
        );
        if timer.is_some() {
            poll.timeout.set(timer);
            poll.check();
        } else {
            poll.settle(Err(("timer_registration_failed", None)));
        }
        return;
    }
    sample_now(
        (target, adblock),
        experiment,
        trial,
        is_youtube,
        (None, Duration::ZERO),
        done,
    );
}

fn start_spa(
    (target, adblock): (Target, super::super::content_filter::AdblockViewScope),
    (mut experiment, body_scope): (ZeusPageExperiment, body_store::Scope),
    frame: (String, String),
    is_youtube: bool,
    done: super::Done,
) {
    let Some((ignore_cache, window)) = experiment.reload else {
        done(failure("validation", "missing_observation_window"));
        return;
    };
    let Some(source) = experiment.transition_script.as_deref().filter(|source| {
        source.len() <= MAX_TRANSITION_SCRIPT_BYTES && developer_script_allowed(source)
    }) else {
        done(failure("validation", "invalid_transition_script"));
        return;
    };
    let expression = format!(
        r#"(async () => {{
            const nav = window.__zeusQaNavTransitions;
            if (!nav) return {{ missing_probe: true }};
            const t0 = performance.now();
            const seq = nav.spa_nav_seq;
            const page_id = nav.page_session_id;
            const result = await ({});
            return {{ t0, time_origin: performance.timeOrigin, seq, page_id, ok: result.ok }};
        }})()"#,
        eval_js_expression(source)
    );
    // Document-start registration would run on a different document. Apply
    // the requested setup once in this document before taking the baseline.
    let preload = experiment.preload_script.clone();
    experiment.disable_cache |= ignore_cache;
    let mut overrides = experiment.clone();
    overrides.preload_script = None;
    let installed_target = target.clone();
    let attempt = Arc::new(AtomicBool::new(false));
    let cleanup_attempt = attempt.clone();
    let diagnostics = CleanupDiagnostics::default();
    let reply_diagnostics = diagnostics.clone();
    let current_after_cleanup = target.current.clone();
    let done: super::Done = Box::new(move |result| {
        cleanup(
            &cleanup_attempt,
            Box::new(move |restored| {
                let result = if !restored {
                    failure("cleanup", "overrides_not_restored")
                } else if !(current_after_cleanup)() {
                    failure("scope_changed", "document_or_permission_changed")
                } else {
                    result
                };
                done(with_cleanup(result, &reply_diagnostics));
            }),
        );
    });
    let capture_attempt = attempt.clone();
    let capture_diagnostics = diagnostics.clone();
    let after_install = move |installed: bool| {
        let target = installed_target;
        if !installed || !target.active() {
            done(sample_failure(
                &target,
                "cdp_enable",
                "overrides_unavailable",
            ));
            return;
        }
        let Some(network) = ReloadNetwork::install(
            &target.core,
            adblock.clone(),
            window,
            capture_attempt,
            (
                experiment.capture_body_url_patterns.clone(),
                NetworkDocument::Spa {
                    loader: frame.1.clone(),
                    target: target.clone(),
                },
                experiment.body_capture_limits,
            ),
            (&capture_diagnostics, experiment.async_capture),
        ) else {
            done(failure("cdp_enable", "network_receivers_unavailable"));
            return;
        };
        let ready = target.clone();
        let installing = network.clone();
        let collector = Rc::downgrade(&network);
        let done: super::Done = Box::new(move |result| {
            if let Some(collector) = collector.upgrade() {
                collector.stop();
            }
            done(result);
        });
        let ready_to_enable = installing.clone();
        let options = experiment.async_capture;
        let on_enabled = move |enabled: bool| {
            if !enabled || !ready.active() {
                done(sample_failure(
                    &ready,
                    "cdp_enable",
                    "network_enable_failed",
                ));
                return;
            }
            let trigger_target = ready.clone();
            let trigger = move |done: super::Done| {
                let started = Instant::now();
                network.started.set(Some(started));
                let after = trigger_target.clone();
                evaluate_trial(
                    &trigger_target,
                    expression,
                    window.min(
                        trigger_target
                            .deadline
                            .saturating_duration_since(started)
                            .saturating_sub(SPA_SAMPLE_RESERVE),
                    ),
                    move |value| {
                        let value = value.and_then(Result::ok).unwrap_or(Value::Null);
                        if value["missing_probe"] == true {
                            done(failure(
                                "transition_trigger",
                                "navigation_probe_unavailable",
                            ));
                            return;
                        }
                        let (Some(t0), Some(time_origin), Some(seq), Some(page_id)) = (
                            nonnegative(&value["t0"]),
                            nonnegative(&value["time_origin"]),
                            value["seq"].as_u64(),
                            page_session_id(&value["page_id"]),
                        ) else {
                            done(sample_failure(
                                &after,
                                "transition_trigger",
                                "transition_evaluation_failed",
                            ));
                            return;
                        };
                        if value["ok"] != true {
                            done(failure("transition_trigger", "transition_script_failed"));
                            return;
                        }
                        let trial = Trial::Spa(SpaTrial {
                            started,
                            clock: TransitionClock {
                                time_origin,
                                t0,
                                baseline_seq: seq,
                                transitions: Vec::new(),
                            },
                            body_scope,
                            page_id: page_id.to_owned(),
                            network,
                        });
                        sample_window((after, adblock), experiment, trial, is_youtube, done);
                    },
                );
            };
            if let Some(preload) = preload {
                let current = ready.clone();
                let expression = format!(
                    "({}).then(result => result.ok)",
                    eval_js_expression(&preload)
                );
                evaluate_trial(
                    &ready,
                    expression,
                    ready.deadline.saturating_duration_since(Instant::now()),
                    move |value| {
                        if matches!(value, Some(Ok(Value::Bool(true)))) {
                            trigger(done);
                        } else {
                            done(sample_failure(
                                &current,
                                "preload_eval",
                                "evaluation_failed",
                            ));
                        }
                    },
                );
            } else {
                trigger(done);
            }
        };
        installing.enable_async(
            &target,
            options,
            frame,
            false,
            capture_diagnostics,
            move || {
                ready_to_enable.domain.enable(on_enabled);
            },
        );
    };
    if BlockRules::occupied(&target.core) {
        after_install(false);
    } else if overrides.has_block_url_patterns() || overrides.clear_cache || overrides.disable_cache
    {
        let lifetime = target.deadline.saturating_duration_since(Instant::now());
        BlockRules::install(
            target,
            attempt,
            lifetime,
            (overrides, diagnostics, None),
            after_install,
        );
    } else {
        after_install(true);
    }
}

fn sample_now(
    (target, adblock): (Target, super::super::content_filter::AdblockViewScope),
    experiment: ZeusPageExperiment,
    trial: Trial,
    is_youtube: bool,
    (matched, poll_overhead): (Option<u64>, Duration),
    done: super::Done,
) {
    let captures = match &trial {
        Trial::Reload(witness) => Some((witness.bodies.clone(), witness.finished.clone())),
        Trial::Spa(spa) => Some((spa.network.bodies.clone(), spa.network.finished.clone())),
        Trial::Measure(_) => None,
    };
    let elapsed = trial.started_at().map(|started| started.elapsed());
    let collect = {
        let target = target.clone();
        move |drain| {
            collect_sample(
                (target, adblock),
                experiment,
                trial,
                is_youtube,
                (matched, poll_overhead),
                (drain, elapsed),
                done,
            )
        }
    };
    if let Some((bodies, finished)) = captures {
        let mut drain = super::BodyDrainWindow::new(target.deadline);
        if let Ok(mut bodies) = bodies.lock() {
            drain = bodies.close_admission(drain);
        }
        super::drain_bodies(
            drain,
            target,
            move || {
                !finished.load(Ordering::Acquire)
                    && bodies.lock().is_ok_and(|bodies| bodies.pending())
            },
            collect,
        );
    } else {
        collect(super::BodyDrain {
            waited: Duration::ZERO,
            reason: super::BodyFailure::Unknown,
        });
    }
}

fn collect_sample(
    (target, adblock): (Target, super::super::content_filter::AdblockViewScope),
    experiment: ZeusPageExperiment,
    trial: Trial,
    is_youtube: bool,
    (matched, poll_overhead): (Option<u64>, Duration),
    (drain, elapsed_at_stop): (super::BodyDrain, Option<Duration>),
    done: super::Done,
) {
    if !target.active() {
        done(sample_failure(
            &target,
            "snapshot_eval",
            "sampling_deadline_elapsed",
        ));
        return;
    }
    let sampling_started = Instant::now();
    let mut async_lease = None;
    let trace = match &trial {
        Trial::Measure(_) => None,
        Trial::Reload(witness) => {
            if let Some(collector) = ReloadNetwork::for_witness(witness) {
                async_lease = collector.async_lease.take();
                collector.stop();
            }
            Some(&witness.network)
        }
        Trial::Spa(spa) => {
            async_lease = spa.network.async_lease.take();
            spa.network.stop();
            Some(&spa.network.trace)
        }
    };
    let network = trace.and_then(|trace| {
        let mut trace = trace.lock().ok()?;
        let completeness = trace.completeness();
        let retries = trace.retry_summary();
        let (events, failures) = trace.take();
        let async_evidence = std::mem::take(&mut trace.async_evidence);
        Some((
            trace.nav_id().to_owned(),
            trace.overhead,
            completeness,
            events,
            failures,
            retries,
            async_evidence,
        ))
    });
    let nav_id = match &trial {
        Trial::Measure(Some(scripts)) => scripts.nav_id.clone(),
        _ => network
            .as_ref()
            .map_or_else(next_nav_id, |(id, ..)| id.clone()),
    };
    let since = match &trial {
        Trial::Spa(spa) => spa.clock.t0,
        _ => 0.0,
    };
    let elapsed = matched.map_or_else(
        || {
            experiment
                .reload
                .map_or(u64::MAX, |(_, window)| window.as_millis() as u64)
        },
        |ms| ms,
    );
    let elapsed = if matches!(trial, Trial::Spa(_)) {
        elapsed.min(elapsed_at_stop.unwrap_or_default().as_millis() as u64)
    } else {
        elapsed
    };
    let window = (since, since + elapsed as f64);
    let had_trial = !matches!(trial, Trial::Measure(_));
    let spa_baseline = match &trial {
        Trial::Spa(spa) => Some((spa.page_id.clone(), spa.clock.baseline_seq)),
        _ => None,
    };
    let spa_baseline_seen = spa_baseline.is_some();
    let skew = Rc::new(Cell::new(None));
    let sampled_skew = skew.clone();
    let deadline = target.deadline;
    let current = target.clone();
    let done: super::Done = Box::new(move |result| {
        let async_lease = async_lease;
        if !current.active() {
            done(sample_failure(
                &current,
                "snapshot_eval",
                "sampling_deadline_elapsed",
            ));
            return;
        }
        let Some(mut payload) = result else {
            done(failure("snapshot_eval", "invalid_snapshot"));
            return;
        };
        if payload["ok"] == false {
            done(Some(payload));
            return;
        }
        payload["adblock_decisions"] = json!(adblock.recent());
        let mut network_completeness = Value::Null;
        let mut async_evidence = async_trace::Evidence::default();
        let mut overhead = poll_overhead;
        let mut trial = trial;
        if let Trial::Measure(scripts) = &mut trial {
            if let Some(scripts) = scripts.take() {
                drop(scripts.receivers);
                drop(scripts.lease);
                async_evidence = scripts.evidence.take();
            }
        }
        if let Trial::Spa(spa) = &mut trial {
            spa.clock.transitions = payload["spa_transitions"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|event| Some((event["t_ms"].as_f64()?, event["seq"].as_u64()?)))
                .collect();
        }
        let spa = match &trial {
            Trial::Spa(spa) => Some(&spa.clock),
            _ => None,
        };
        if let Some((
            _,
            network_overhead,
            completeness,
            mut events,
            mut failures,
            retries,
            evidence,
        )) = network
        {
            overhead += network_overhead;
            if completeness["truncated"] == true {
                payload["completeness"]["truncated"] = json!(true);
            }
            network_completeness = completeness;
            async_evidence = evidence;
            payload["runtime_diagnostics"]["retry_summary"] = retries;
            if let Some(spa) = spa {
                for row in events.iter_mut().chain(&mut failures) {
                    let epoch = row["request_started_epoch_ms"].as_f64();
                    spa.tag(row, epoch);
                }
            }
            if let Some(scriptlet_trace) = payload["scriptlet_trace"].as_array_mut() {
                correlate_scriptlet_trace_with_network(scriptlet_trace, &events);
            }
            correlate_data_consumptions_with_network(&mut payload["runtime_diagnostics"], &events);
            payload["early_network_events"] = json!(events);
            payload["network_failures"] = json!(failures);
        }
        let bodies = match &trial {
            Trial::Reload(witness) => Some((witness.body_scope, &witness.bodies)),
            Trial::Spa(spa) => Some((spa.body_scope, &spa.network.bodies)),
            Trial::Measure(_) => None,
        };
        let (truncated_bodies, drain_diagnostics) = bodies
            .and_then(|(scope, bodies)| {
                let page_session_id = payload["page_session_id"].as_str();
                let spa_nav_seq = payload["spa_nav_seq"].as_u64().or_else(|| {
                    (matches!(trial, Trial::Reload(_)) && page_session_id.is_some()).then_some(0)
                });
                body_store::backfill_navigation(scope, &nav_id, page_session_id, spa_nav_seq);
                let captures = std::mem::take(&mut *bodies.lock().ok()?);
                let captures = body_store::with_capture_navigation(
                    scope,
                    &nav_id,
                    page_session_id,
                    spa_nav_seq,
                    || captures.store(scope, &nav_id, spa, 0, drain),
                );
                Some(captures.write(&mut payload))
            })
            .unwrap_or_default();
        payload["nav_id"] = json!(nav_id);
        let scriptlet_overhead =
            payload["observer_diagnostics"]["scriptlet_observer_overhead"].take();
        payload["observer_diagnostics"] = network::observer_diagnostics(
            &nav_id,
            skew.get(),
            overhead + sampling_started.elapsed(),
            &network_completeness,
            truncated_bodies,
        );
        payload["observer_diagnostics"]["scriptlet_trace_dropped"] =
            payload["scriptlet_trace_dropped"].clone();
        payload["observer_diagnostics"]["scriptlet_trace_dropped_range"] =
            payload["scriptlet_trace_dropped_range"].clone();
        payload["observer_diagnostics"]["scriptlet_observer_overhead"] = scriptlet_overhead;
        payload["observer_diagnostics"]["body_drain_waited_ms"] = drain_diagnostics
            .get("body_drain_waited_ms")
            .cloned()
            .unwrap_or(json!(0));
        payload["observer_diagnostics"]["body_in_flight_at_end"] = drain_diagnostics
            .get("body_in_flight_at_end")
            .cloned()
            .unwrap_or(json!(0));
        let has_events = [
            "early_network_events",
            "network_failures",
            "youtube_timeline",
            "scriptlet_trace",
            "spa_transitions",
        ]
        .iter()
        .any(|key| {
            payload[*key]
                .as_array()
                .is_some_and(|events| !events.is_empty())
        }) || payload["media_pipeline"]["events"]
            .as_array()
            .is_some_and(|events| !events.is_empty());
        if had_trial && !has_events {
            mark_zero_events(&mut payload["observer_diagnostics"]);
        }
        if had_trial && network_completeness.is_null() {
            unavailable(
                &mut payload["observer_diagnostics"],
                "network_cdp_unavailable",
            );
        } else if !network_completeness.is_null() {
            payload["completeness"]["network"] = network_completeness;
        }
        if payload["page_session_id"].is_null() {
            unavailable(
                &mut payload["observer_diagnostics"],
                "page_session_unavailable",
            );
        }
        if spa_baseline_seen {
            payload["effective_observe_ms"] = json!(elapsed);
            if matched.is_none()
                && payload["observe_ms"]
                    .as_u64()
                    .is_some_and(|requested| elapsed < requested)
            {
                payload["completeness"]["stop_reason"] = json!("observation_deadline_budget");
            }
        }
        if let Some(ms) = matched {
            payload["stop_condition_matched_ms"] = json!(ms);
            payload["completeness"]["stop_reason"] = json!("stop_condition_matched");
        }
        let mut result = bounded(
            payload,
            &[
                "slow_resources",
                "youtube_timeline",
                "adblock_decisions",
                "network_failures",
                "scriptlet_trace",
                "spa_transitions",
                "media_pipeline",
                "early_network_events",
            ],
            super::MAX_CAPTURE_BYTES - super::CLEANUP_REPORT_RESERVE,
        );
        if let Some(payload) = &mut result {
            if let Some(dropped) = payload
                .pointer("/completeness/output_dropped_counts/scriptlet_trace")
                .and_then(Value::as_u64)
                .filter(|count| *count > 0)
            {
                let loss = &mut payload["scriptlet_trace_loss"];
                loss["dropped_events_count"] = json!(loss["dropped_events_count"]
                    .as_u64()
                    .map(|count| count.saturating_add(dropped)));
                loss["events_complete"] = json!(false);
                loss["lossless"] = json!(false);
            }
        }
        let capture = experiment.async_capture;
        let target = current.clone();
        let finish = move |evidence: async_trace::Evidence| {
            drop(async_lease);
            if !(current.current)() {
                done(failure("scope_changed", "document_or_permission_changed"));
                return;
            }
            if let Some(payload) = &mut result {
                if capture != crate::ZeusAsyncCapture::default() {
                    evidence.attach(capture, payload);
                }
            }
            done(result);
        };
        if capture != crate::ZeusAsyncCapture::default()
            && async_evidence.has_pending_continuations()
            && (target.current)()
        {
            let evidence = Rc::new(RefCell::new(async_evidence));
            async_trace::drain_continuations(target, evidence.clone(), move || {
                finish(evidence.take());
            });
        } else {
            finish(async_evidence);
        }
    });
    let (since, cutoff) = window;
    let expression = format!("({SNAPSHOT})({since},{cutoff},{is_youtube})");
    // Ordinary DOM and Performance API reads run in an isolated world.
    // Only the fixed document-start record is read from the main world.
    let sample = target.clone();
    target.world(move |context| {
        let Some(context) = context else {
            done(sample_failure(
                &sample,
                "snapshot_eval",
                "isolated_world_unavailable",
            ));
            return;
        };
        let timeline = sample.clone();
        sample.evaluate(context, expression, false, move |raw| {
            let Some(raw) = raw.filter(Value::is_object) else {
                done(sample_failure(
                    &timeline,
                    "snapshot_eval",
                    "evaluation_failed",
                ));
                return;
            };
            sampled_skew.set(clock_skew_ms(&raw["page_epoch_ms"]));
            let still_current = timeline.clone();
            let for_script = timeline.clone();
            timeline.command(
                "Runtime.evaluate",
                json!({
                    "expression":timeline_expression(STARTUP_TIMELINE, experiment.page_capture_id.as_deref()),
                    "returnByValue":true,"silent":true,
                    "timeout":deadline.saturating_duration_since(Instant::now()).as_millis() as u64
                }),
                move |mut reply| {
                    if !still_current.active() {
                        done(sample_failure(
                            &still_current,
                            "timeline_eval",
                            "sampling_deadline_elapsed",
                        ));
                        return;
                    }
                    let Some(qa) = reply
                        .as_mut()
                        .filter(|reply| reply.get("exceptionDetails").is_none())
                        .and_then(|reply| reply.pointer_mut("/result/value"))
                        .map(Value::take)
                        .filter(Value::is_object)
                    else {
                        done(failure("timeline_eval", "evaluation_failed"));
                        return;
                    };
                    let navigation = qa["navigation"].clone();
                    let mut transitions = navigation_transitions(&navigation);
                    if let Some((page_id, previous_seq)) = spa_baseline {
                        if page_session_id(&navigation["page_session_id"]) != Some(page_id.as_str())
                        {
                            done(failure("scope_changed", "page_session_changed"));
                            return;
                        }
                        transitions.retain(|event| {
                            event["seq"].as_u64().is_some_and(|seq| seq > previous_seq)
                                && event["t_ms"]
                                    .as_f64()
                                    .is_some_and(|t| t >= since && t <= cutoff)
                        });
                        if transitions.is_empty() {
                            done(failure("transition_trigger", "no_spa_transition_observed"));
                            return;
                        }
                    }
                    let spa_to_playing = transitions.iter().find_map(|transition| {
                        let session = transition["first_playing_session_id"].as_str()?;
                        if transition["pre_transition_session_id"] == session
                            || transition["awaiting_new_session"] != false
                        {
                            return None;
                        }
                        let t = transition["t_ms"].as_f64()?;
                        let duration = transition["first_playing_since_transition_ms"].as_f64()?;
                        (t + duration <= cutoff).then_some(duration)
                    });
                    let fresh_reload = experiment.reload_options().is_some();
                    let is_spa = experiment.is_spa();
                    let done: super::Done = Box::new(move |result| {
                        done(result.map(|mut payload| {
                            if payload["ok"] == true {
                                add_navigation(
                                    &mut payload,
                                    &navigation,
                                    transitions,
                                    fresh_reload,
                                );
                                if is_spa {
                                    payload["spa_transition_to_playing_ms"] = json!(spa_to_playing);
                                }
                            }
                            payload
                        }));
                    });
                    let Some(source) = experiment.metric_script.as_ref() else {
                        finish_sample(for_script, raw, qa, experiment, is_youtube, window, done);
                        return;
                    };
                    let expression = eval_js_expression(source);
                    let next = for_script.clone();
                    evaluate_trial(
                        &for_script,
                        expression,
                        deadline.saturating_duration_since(Instant::now()),
                        move |value| {
                            let Some(value) = value else {
                                done(sample_failure(&next, "metric_eval", "evaluation_failed"));
                                return;
                            };
                            let done: super::Done = Box::new(move |result| {
                                done(result.map(|mut payload| {
                                    match script_evaluation(value) {
                                        Ok(value) => {
                                            payload["custom_metrics"] = json!(custom_metrics(value))
                                        }
                                        Err(error) => {
                                            payload["script_errors"]["metric_script"] = error
                                        }
                                    }
                                    payload
                                }));
                            });
                            finish_sample(next, raw, qa, experiment, is_youtube, window, done);
                        },
                    );
                },
            );
        });
    });
}

pub(crate) fn start_reload(
    view: &wry::WebView,
    original: NavigationEpochTracker,
    (experiment, body_scope): (ZeusPageExperiment, body_store::Scope),
    revoked: Arc<AtomicBool>,
    deadline: Instant,
    current: impl Fn() -> bool + 'static,
    done: impl FnOnce(ReloadResult) + 'static,
) {
    if experiment.capture_body_url_patterns.len() > 8
        || experiment.capture_body_url_patterns.iter().any(|pattern| {
            pattern.is_empty()
                || pattern.chars().count() > 256
                || pattern.chars().any(char::is_control)
        })
        || experiment
            .metric_script
            .as_ref()
            .is_some_and(|script| script.len() > 16 * 1024 || !developer_script_allowed(script))
        || experiment.target_ok_script.as_ref().is_some_and(|script| {
            script.len() > MAX_TARGET_SCRIPT_BYTES || !developer_script_allowed(script)
        })
        || experiment
            .stop_condition_script
            .as_ref()
            .is_some_and(|script| script.len() > 8 * 1024 || !developer_script_allowed(script))
    {
        done(Err(super::failure_payload(
            "validation",
            "invalid_benchmark_options",
        )));
        return;
    }
    let Some((ignore_cache, window)) = experiment.reload_options() else {
        done(Err(super::failure_payload(
            "validation",
            "reload_mode_required",
        )));
        return;
    };
    let Some(url) = view.url().ok().and_then(|url| http_url(&url)) else {
        done(Err(super::failure_payload(
            "scope_changed",
            "http_document_unavailable",
        )));
        return;
    };
    let target = Target {
        core: view.webview(),
        deadline,
        current: Rc::new(current),
    };
    if BlockRules::occupied(&target.core) {
        done(Err(super::failure_payload(
            "cdp_enable",
            "other_experiment_active",
        )));
        return;
    }
    let scope = super::super::content_filter::AdblockViewScope::new(view);
    let patterns = experiment.capture_body_url_patterns.clone();
    let limits = experiment.body_capture_limits;
    let async_capture = experiment.async_capture;
    let page_capture_id = (async_capture != crate::ZeusAsyncCapture::default()).then(next_event_id);
    let capture_preload = page_capture_id.as_ref().map(|id| {
        let lifetime = window.min(deadline.saturating_duration_since(Instant::now()));
        page_capture_script(id, async_capture, lifetime, true)
    });
    let diagnostics = CleanupDiagnostics::default();
    let reload = {
        let target = target.clone();
        let revoked = revoked.clone();
        let diagnostics = diagnostics.clone();
        move |installed: bool| {
            let attempt = revoked.clone();
            let reply_diagnostics = diagnostics.clone();
            let cleanup_target = target.clone();
            let cleanup_id = page_capture_id.clone();
            let done = move |result: ReloadResult| match result {
                Ok(witness) => done(Ok(witness)),
                Err(mut failure) => {
                    stop_page_capture(&cleanup_target, cleanup_id.as_deref());
                    retire_preload(&attempt, move || {
                        reply_diagnostics.report(&mut failure["observer_diagnostics"]);
                        done(Err(failure));
                    });
                }
            };
            if !installed {
                done(Err(super::failure_payload(
                    "cdp_enable",
                    "overrides_unavailable",
                )));
                return;
            }
            reload_document(
                target,
                (scope, body_scope),
                url,
                original,
                (ignore_cache, window),
                (
                    patterns,
                    revoked,
                    limits,
                    diagnostics,
                    async_capture,
                    page_capture_id,
                ),
                done,
            );
        }
    };
    if capture_preload.is_none()
        && !experiment.has_block_url_patterns()
        && !experiment.clear_cache
        && !experiment.disable_cache
    {
        reload(true);
    } else {
        let lifetime =
            deadline.saturating_duration_since(Instant::now()) + window + Duration::from_secs(10);
        BlockRules::install(
            target,
            revoked,
            lifetime,
            (experiment, diagnostics, capture_preload),
            reload,
        );
    }
}

fn reload_document(
    target: Target,
    (scope, body_scope): (
        super::super::content_filter::AdblockViewScope,
        body_store::Scope,
    ),
    url: url::Url,
    original: NavigationEpochTracker,
    (ignore_cache, window): (bool, Duration),
    (patterns, revoked, limits, diagnostics, async_capture, page_capture_id): (
        Vec<String>,
        Arc<AtomicBool>,
        crate::ZeusBodyCaptureLimits,
        CleanupDiagnostics,
        crate::ZeusAsyncCapture,
        Option<String>,
    ),
    done: impl FnOnce(ReloadResult) + 'static,
) {
    let setup_started = Instant::now();
    let reload = target.clone();
    target.main_frame(&url, {
        let url = url.clone();
        move |frame| {
            let Some(frame) = frame.filter(|_| reload.active()) else {
                done(Err(super::failure_payload(
                    "snapshot_eval",
                    "reload_loader_unavailable",
                )));
                return;
            };
            let start = Rc::new(Cell::new(ReloadStart::Pending));
            let observe = start.clone();
            let listening = Rc::new(Cell::new(true));
            let accepts_events = listening.clone();
            let expected = url.clone();
            let handler = NavigationStartingEventHandler::create(Box::new(move |_, event| {
                if !accepts_events.get() {
                    return Ok(());
                }
                let id = event.as_ref().and_then(|event| reload_id(event, &expected));
                match (observe.get(), id) {
                    (ReloadStart::Pending, Some(id)) => {
                        observe.set(ReloadStart::Started(id, Instant::now()));
                    }
                    (ReloadStart::Started(current, _), Some(id)) if current == id => {}
                    _ => observe.set(ReloadStart::Refused),
                }
                Ok(())
            }));
            let mut token = 0;
            // SAFETY: retain and remove the registration on this same STA.
            if unsafe { reload.core.add_NavigationStarting(&handler, &mut token) }.is_err() {
                done(Err(super::failure_payload(
                    "transition_trigger",
                    "navigation_listener_unavailable",
                )));
                return;
            }
            let listener = NavigationListener {
                core: reload.core.clone(),
                token: Some(token),
                listening,
                cleanup: diagnostics.clone(),
            };
            let Some(network) = ReloadNetwork::install(
                &reload.core,
                scope,
                window,
                revoked.clone(),
                (
                    patterns,
                    NetworkDocument::Reload {
                        old_loader: frame.1.clone(),
                        start: start.clone(),
                    },
                    limits,
                ),
                (&diagnostics, async_capture),
            ) else {
                drop(listener);
                done(Err(super::failure_payload(
                    "cdp_enable",
                    "network_receivers_unavailable",
                )));
                return;
            };
            *network.navigation_listener.borrow_mut() = Some(listener);
            RELOAD_COLLECTORS
                .with_borrow_mut(|collectors| collectors.push(Rc::downgrade(&network)));
            let ack = Rc::new(Cell::new(None));
            let pending = PendingReload {
                page_capture_id,
                target: reload.clone(),
                ack: ack.clone(),
                network,
                cleanup: diagnostics.clone(),
                start,
                original,
                url,
                body_scope,
                revoked,
            };
            let ready = reload.clone();
            let installing = pending.network.clone();
            let collector = Rc::downgrade(&installing);
            let done = move |result: ReloadResult| {
                if result.is_err() {
                    if let Some(collector) = collector.upgrade() {
                        collector.stop();
                    }
                }
                done(result);
            };
            let ready_to_enable = installing.clone();
            let loader = frame.1.clone();
            let on_enabled = move |enabled: bool| {
                if !enabled || !ready.active() || !pending.network.clone().watch(ready.deadline) {
                    done(Err(super::failure_payload(
                        "cdp_enable",
                        "network_enable_or_timer_failed",
                    )));
                    return;
                }
                if let Ok(mut trace) = pending.network.trace.lock() {
                    trace.overhead += setup_started.elapsed();
                }
                pending.network.started.set(Some(Instant::now()));
                ready.command(
                    "Page.reload",
                    json!({"ignoreCache":ignore_cache,"loaderId":loader}),
                    move |reply| ack.set(Some(reply.is_some())),
                );
                pending.finish(done);
            };
            installing.enable_async(
                &reload,
                async_capture,
                frame,
                true,
                diagnostics,
                move || {
                    ready_to_enable.domain.enable(on_enabled);
                },
            );
        }
    });
}

#[cfg(test)]
mod cleanup_tests {
    use super::*;

    #[test]
    fn experiment_scripts_expose_visibility_and_focus() {
        assert!(SNAPSHOT.contains("document_visibility:document.visibilityState"));
        assert!(SNAPSHOT.contains("has_focus:document.hasFocus()"));
        assert!(STARTUP_TIMELINE.contains("initial_visibility:vis?.initial_visibility"));
        assert!(STARTUP_TIMELINE.contains("final_visibility:document.visibilityState"));
        assert!(STARTUP_TIMELINE.contains("visibility_changes:vis?.changes ?? []"));
    }

    #[test]
    fn preload_cleanup_distinguishes_transport_hresult_and_protocol_failure() {
        let denied = windows_core::HRESULT(0x80070005_u32 as i32);
        assert_eq!(
            preload_removal_result(Ok((None, "{}".into()))),
            (true, None)
        );
        assert_eq!(
            preload_removal_result(Err(denied.into())),
            (false, Some(denied.0))
        );
        assert_eq!(
            preload_removal_result(Ok((Some(denied.into()), String::new()))),
            (false, Some(denied.0))
        );
        assert_eq!(
            preload_removal_result(Ok((
                None,
                json!({"error":{"message":"private"}}).to_string()
            ))),
            (false, None)
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measure_now_accepts_and_ignores_valid_observe_ms() {
        let experiment = ZeusPageExperiment::parse(&json!({
            "mode": "measure_now", "observe_ms": 1500
        }))
        .unwrap();
        assert!(experiment.reload.is_none());
        assert!(ZeusPageExperiment::parse(&json!({
            "mode": "measure_now", "observe_ms": "bad"
        }))
        .is_none());
    }

    #[test]
    fn startup_payload_preserves_loss_metadata_and_caller_pool() {
        let experiment = ZeusPageExperiment::parse(&json!({"mode":"measure_now"})).unwrap();
        let raw = json!({"sampled_at_ms":10,"media":[],"slow_resources":[],
                         "document_visibility":"hidden","has_focus":false});
        let visibility_change = json!({"state":"hidden","t_ms":5,"epoch_ms":105});
        let stack = json!({
            "stack_hash":"stk_0123456789abcdef","frame_count":1,
            "frames":[{
                "fn_name":"tick","origin":"https://example.test","path":"/app.js",
                "line":42,"col":7,"script_origin_kind":"same_origin_page","role":"subject"
            }]
        });
        let loss = json!({
            "dropped_events_count":3,"truncated_fields_count":2,
            "omitted_fields":["caller_stack"],"init_events_preserved":1
        });
        for observed in [true, false] {
            let loss = if observed { loss.clone() } else { json!({}) };
            let stacks = observed.then(|| vec![stack.clone()]);
            let total = observed.then_some(1);
            let qa = json!({
                "initial_visibility":"visible","final_visibility":"hidden",
                "visibility_changes":[visibility_change, {"state":"invalid","t_ms":6,"epoch_ms":106}],
                "caller_stacks":stacks,"caller_stacks_total":total,
                "media_pipeline":loss,"scriptlet_loss":loss,
                "runtime_diagnostics":{"long_timers_summary":loss}
            });
            let result = payload(raw.clone(), qa, None, &experiment, false, (0.0, 10.0)).unwrap();
            assert_eq!(result["document_visibility"], "hidden");
            assert_eq!(result["has_focus"], false);
            assert_eq!(result["initial_visibility"], "visible");
            assert_eq!(result["final_visibility"], "hidden");
            assert_eq!(result["visibility_changes"], json!([visibility_change]));
            assert_eq!(result["caller_stacks"], json!(stacks));
            assert_eq!(result["caller_stacks_total"], json!(total));
            for report in [
                &result["media_pipeline"],
                &result["scriptlet_trace_loss"],
                &result["runtime_diagnostics"]["timers"],
            ] {
                for field in [
                    "dropped_events_count",
                    "truncated_fields_count",
                    "omitted_fields",
                    "init_events_preserved",
                ] {
                    assert_eq!(report.get(field), Some(&loss[field]), "{field}");
                }
                assert_eq!(report["lossless"], false);
            }
        }
    }

    #[test]
    fn spa_trial_requires_a_guarded_trigger_and_uses_the_script_authorized_path() {
        let mut args = json!({
            "mode":"reload_benchmark", "transition_mode":"spa_navigate",
            "transition_script":"history.pushState({}, '', '/next')",
            "observe_ms":1500, "disable_cache":true
        });
        let spa = ZeusPageExperiment::parse(&args).unwrap();
        assert!(spa.is_spa());
        assert!(spa.has_script());
        assert_eq!(spa.reload_options(), None);
        assert_eq!(spa.reload, Some((false, Duration::from_millis(1500))));
        for invalid in [
            json!(null),
            json!("document.cookie"),
            json!("a".repeat(8193)),
        ] {
            args["transition_script"] = invalid;
            assert!(ZeusPageExperiment::parse(&args).is_none());
        }
        args["transition_script"] = json!("history.back()");
        args["transition_mode"] = json!("reload");
        assert!(ZeusPageExperiment::parse(&args).is_none());
    }

    #[test]
    fn experiment_accepts_only_bounded_read_only_inputs() {
        let measure = ZeusPageExperiment::parse(&json!({
            "mode":"measure_now","script":"performance.now()"
        }))
        .unwrap();
        assert_eq!(measure.reload_options(), None);
        for (supplied, expected) in [
            (None, 6000),
            (Some(1), 1500),
            (Some(60_000), 60_000),
            (Some(60_001), 60_000),
        ] {
            let mut args = json!({"mode":"reload_benchmark","ignore_cache":true});
            if let Some(ms) = supplied {
                args["observe_ms"] = json!(ms);
            }
            assert_eq!(
                ZeusPageExperiment::parse(&args).unwrap().reload_options(),
                Some((true, Duration::from_millis(expected)))
            );
        }
        for invalid in [
            json!({}),
            json!({"mode":"measure_now","ignore_cache":false}),
            json!({"mode":"measure_now","observe_ms":-1}),
            json!({"mode":"measure_now","observe_ms":1499}),
            json!({"mode":"measure_now","observe_ms":60_001}),
            json!({"mode":"measure_now","preload_script":"console.log(1)"}),
            json!({"mode":"reload_benchmark","observe_ms":-1}),
            json!({"mode":"reload_benchmark","ignore_cache":"true"}),
            json!({"mode":"reload_benchmark","tab":"other"}),
        ] {
            assert!(ZeusPageExperiment::parse(&invalid).is_none());
        }
        assert!(ZeusPageExperiment::parse(&json!({
            "mode":"reload_benchmark",
            "preload_script":"window.__probe = true;"
        }))
        .unwrap()
        .has_block_url_patterns());
        for forbidden in [
            "document.cookie",
            "localStorage.length",
            "sessionStorage.length",
            "indexedDB.databases()",
            "navigator.credentials.get()",
            "document.querySelector('input[type=\"password\"]')",
            &format!("{}performance.now()", " ".repeat(16_385)),
        ] {
            for mode in ["measure_now", "reload_benchmark"] {
                assert!(
                    ZeusPageExperiment::parse(&json!({"mode":mode,"script":forbidden})).is_none()
                );
            }
        }
        assert!(ZeusPageExperiment::parse(&json!({
            "mode":"measure_now",
            "script":"document.querySelector('#movie_player')?.getDebugText()"
        }))
        .is_some());
    }

    #[test]
    fn trial_options_validate_new_limits_and_guards() {
        let valid = json!({
            "mode":"reload_benchmark","clear_cache":true,"disable_cache":true,
            "capture_body_url_patterns":["/data.json"],"metric_script":"({measure: 4})",
            "stop_condition_script":"document.readyState === 'complete'"
        });
        let trial = ZeusPageExperiment::parse(&valid).unwrap();
        assert!(trial.clear_cache && trial.disable_cache);
        assert_eq!(trial.capture_body_url_patterns, ["/data.json"]);
        assert!(trial.has_script());
        for (key, invalid) in [
            ("clear_cache", json!("true")),
            ("disable_cache", json!(null)),
            ("capture_body_url_patterns", json!(vec!["/data"; 9])),
            ("capture_body_url_patterns", json!([""])),
            ("metric_script", json!("document.cookie")),
            ("metric_script", json!("x".repeat(16 * 1024 + 1))),
            ("stop_condition_script", json!("x".repeat(8 * 1024 + 1))),
            ("stop_condition_script", json!("localStorage.length")),
        ] {
            let mut args = valid.clone();
            args[key] = invalid;
            assert!(ZeusPageExperiment::parse(&args).is_none(), "{key}");
        }
        let mut wrong_mode = valid;
        wrong_mode["mode"] = json!("measure_now");
        assert!(ZeusPageExperiment::parse(&wrong_mode).is_none());
    }

    #[test]
    fn target_predicate_is_optional_and_uses_the_trial_script_guard() {
        assert!(ZeusPageExperiment::default().target_ok_script.is_none());
        let parse = |mode, source| {
            ZeusPageExperiment::parse(&json!({"mode":mode,"target_ok_script":source}))
        };
        let valid = format!("{}false", " ".repeat(MAX_TARGET_SCRIPT_BYTES - 5));
        let trial = parse("reload_benchmark", valid.as_str()).unwrap();
        assert_eq!(trial.target_ok_script.as_deref(), Some(valid.as_str()));
        assert!(trial.has_script());
        assert!(parse("measure_now", "true").is_none());
        for blocked in [
            "document.cookie",
            "localStorage.length",
            "navigator.credentials",
            "document.querySelector('input[type=\"password\"]')",
            &format!("{valid} "),
        ] {
            assert!(parse("reload_benchmark", blocked).is_none());
        }
    }

    #[test]
    fn spa_captures_use_request_start_and_report_each_failure() {
        use zephium_core::ids::{ProfileId, WorkId};

        let profile = ProfileId::from(9812);
        let scope = (profile, Some(WorkId::from(43_u128)));
        let args = json!({
            "mode":"reload_benchmark","transition_mode":"spa_navigate",
            "transition_script":"history.pushState({}, '', '/next')",
            "capture_body_url_patterns":["/player"]
        });
        let options = ZeusPageExperiment::parse(&args).unwrap();
        let patterns = &options.capture_body_url_patterns;
        let mut trace = network::Trace::default();
        let mut bodies = BodyCaptures::default();
        let clock = TransitionClock {
            time_origin: 1000.0,
            t0: 10.5,
            baseline_seq: 4,
            transitions: vec![(12.0, 5)],
        };
        let response = |id: &str, mime: &str, loader: &str| {
            json!({
                "requestId":id, "loaderId":loader, "timestamp":1.020,
                "response":{"url":"https://example.test/player?token=hidden","status":200,"mimeType":mime}
            })
        };
        let mut record = |id: &str, started: f64, mime| {
            trace.record(
                network::REQUEST,
                &json!({
                    "requestId":id, "loaderId":"same", "timestamp":started, "wallTime":started,
                    "request":{"url":"https://example.test/player","method":"GET"}
                }),
                true,
            );
            let item = response(id, mime, "same");
            let timing = trace.record(network::RESPONSE, &item, true).unwrap();
            bodies.record(patterns, &item, timing);
        };
        record("pre", 1.0104, "application/json");
        record("post", 1.013, "application/vnd.yt-ump");
        record("late", 1.011, "application/json");
        record("bad64", 1.013, "application/vnd.yt-ump");
        record("cdp", 1.013, "application/json");
        record("large", 1.013, "application/json");
        record("private", 1.013, "text/plain");
        record("aborted", 1.013, "application/json");
        record("pending", 1.013, "application/json");
        for (id, reply) in [
            (
                "pre",
                Ok(json!({"body":r#"{"ok":true,"password":"secret"}"#})),
            ),
            ("post", Ok(json!({"body":"FQH/","base64Encoded":true}))),
            ("bad64", Ok(json!({"body":"!!!!","base64Encoded":true}))),
            (
                "cdp",
                super::super::body_reply(
                    Ok((
                        None,
                        json!({
                            "error":{"code":-32602,"message":"Unexpected parameter"}
                        })
                        .to_string(),
                    )),
                    true,
                ),
            ),
            (
                "large",
                Ok(json!({"body":"x".repeat(body_store::MAX_SINGLE_BODY_BYTES + 1)})),
            ),
            ("private", Ok(json!({"body":"Cookie: SID=private"}))),
        ] {
            assert!(bodies.begin(
                &json!({"requestId":id,"timestamp":1.030,"encodedDataLength":2.0}),
                &trace
            ));
            bodies.complete(id.to_owned(), super::super::epoch_ms(), reply);
        }
        bodies.fail_waiting("aborted");
        assert!(bodies.begin(&json!({"requestId":"pending"}), &trace));
        let output = body_store::with_capture_navigation(
            scope,
            "nav_trial",
            Some("ps_trial"),
            Some(5),
            || {
                bodies.store(
                    scope,
                    "nav_trial",
                    Some(&clock),
                    0,
                    super::super::BodyDrain {
                        waited: Duration::from_millis(1500),
                        reason: super::super::BodyFailure::CaptureDeadlineExceeded,
                    },
                )
            },
        );
        let mut payload = json!({});
        let (oversized, diagnostics) = output.write(&mut payload);
        assert_eq!(oversized, 1);
        assert_eq!(diagnostics["body_in_flight_at_end"], 1);
        assert_eq!(diagnostics["body_drain_waited_ms"], 1500);
        assert_eq!(payload["completeness"]["body_reads_pending_at_stop"], 1);
        let captured = payload["captured_bodies"].as_array().unwrap();
        assert_eq!(captured.len(), 2);
        assert!(captured
            .iter()
            .all(|body| body["page_session_id"] == "ps_trial"));
        assert_eq!(captured[0]["nav_id"], "nav_trial");
        assert_eq!(captured[0]["url"], "https://example.test/player");
        assert_eq!(captured[0]["source"], "server_raw");
        assert_eq!(captured[0]["transition_phase"], "pre_transition");
        assert_eq!(captured[0]["spa_nav_seq"], 4);
        assert_eq!(captured[1]["transition_phase"], "post_transition");
        assert_eq!(captured[1]["spa_nav_seq"], 5);
        assert_eq!(captured[1]["detected_format"], "ump");
        assert_eq!(captured[1]["encoded_data_length"], 2);
        assert_eq!(captured[1]["decoded_body_bytes"], 3);
        let lifecycle = &captured[1]["resource_lifecycle"];
        assert_eq!(lifecycle["request_sent_epoch_ms"], 1013);
        assert_eq!(lifecycle["response_received_epoch_ms"], 1020);
        assert_eq!(lifecycle["loading_finished_epoch_ms"], 1030);
        assert!(lifecycle["body_fetch_started_epoch_ms"].is_u64());
        assert!(
            lifecycle["body_fetch_finished_epoch_ms"].as_u64().unwrap()
                >= lifecycle["body_fetch_started_epoch_ms"].as_u64().unwrap()
        );
        let stored_binary = body_store::list(scope)
            .into_iter()
            .find(|body| body["request_id"] == "post")
            .unwrap();
        assert_eq!(stored_binary["resource_lifecycle"], *lifecycle);
        assert_eq!(captured[1]["binary_summary"]["media_bytes"], 1);
        assert!(captured[0].get("body").is_none());
        let id = captured[0]["body_id"].as_str().unwrap();
        assert!(body_store::get((profile, None), id, None, None, 0, 128).is_none());
        let stored = body_store::get(scope, id, None, None, 0, 128).unwrap();
        assert!(stored.to_string().contains("[redacted]"));
        assert!(!stored.to_string().contains("secret"));
        let failures = payload["body_capture_failures"].as_array().unwrap();
        assert_eq!(failures.len(), 7);
        for (id, reason) in [
            ("late", "capture_deadline_exceeded"),
            ("bad64", "parse_failed"),
            ("cdp", "cdp_error"),
            ("large", "size_or_count_limit_exceeded"),
            ("private", "credential_redacted"),
            ("aborted", "unknown"),
            ("pending", "capture_deadline_exceeded"),
        ] {
            let row = failures.iter().find(|row| row["request_id"] == id).unwrap();
            assert_eq!(row["reason"], reason);
            if id == "cdp" {
                assert_eq!(row["cdp_error_code"], -32602);
                assert_eq!(row["cdp_error_message"], "Unexpected parameter");
                assert_eq!(row["encoded_data_length"], 2);
                assert!(row["decoded_body_bytes"].is_null());
            }
            if id == "large" {
                assert_eq!(
                    row["decoded_body_bytes"],
                    body_store::MAX_SINGLE_BODY_BYTES + 1
                );
            }
            if reason == "capture_deadline_exceeded" {
                assert_eq!(row["loading_finished"], id == "pending");
                assert_eq!(row["drain_waited_ms"], 1500);
            }
            assert_eq!(row["url"], "https://example.test/player");
            assert_eq!(row["status"], 200);
            assert_eq!(row["transition_phase"], "post_transition");
            assert_eq!(row["spa_nav_seq"], if id == "late" { 4 } else { 5 });
        }
        let (rows, _) = trace.take();
        let mut pre = rows
            .into_iter()
            .find(|row| row["request_id"] == "pre")
            .unwrap();
        let request_epoch = pre["request_started_epoch_ms"].as_f64();
        clock.tag(&mut pre, request_epoch);
        assert_eq!(pre["transition_phase"], "pre_transition");
        assert!(pre["response_epoch_ms"].as_u64().unwrap() > 1011);
        assert!(!NetworkDocument::Reload {
            old_loader: "same".into(),
            start: Rc::new(Cell::new(ReloadStart::Pending)),
        }
        .accepts_response(&response("pre", "application/json", "same")));
    }

    #[test]
    fn custom_metrics_bound_fields_and_redact_sensitive_values() {
        let metrics = custom_metrics(json!({
            "number":42,"bool":true,"text":"ready",
            "object":{"array":[{"secret":"synthetic","ready":true}],"deep":{"again":{"omitted":{}}}},
            "array":[1,null],"missing":null,"long":"x".repeat(1025),"text_limit":"x".repeat(1024),
            "auth_token":"sensitive"
        }))
        .unwrap();
        assert_eq!(
            metrics,
            json!({"number":42,"bool":true,"text":"ready","text_limit":"x".repeat(1024),
                "object":{"array":[{"secret":"[redacted]","ready":true}],"deep":{"again":{}}},
                "array":[1,null],"auth_token":"[redacted]"})
        );
        let too_many = Value::Object((0..70).map(|n| (format!("entry_{n}"), json!(n))).collect());
        assert_eq!(
            custom_metrics(too_many).unwrap().as_object().unwrap().len(),
            64
        );
        let oversized = Value::Object(
            (0..64)
                .map(|n| (format!("entry_{n}"), json!("x".repeat(1024))))
                .collect(),
        );
        let bounded = custom_metrics(oversized).unwrap();
        assert!(bounded.to_string().len() <= MAX_CUSTOM_METRICS_BYTES);
        assert_eq!(bounded.as_object().unwrap().len(), 15);
    }

    #[test]
    fn url_block_patterns_require_reload_and_have_bounded_entries() {
        let experiment = ZeusPageExperiment::parse(&json!({
            "mode":"reload_benchmark",
            "block_url_patterns":["https://example.test/assets/*"]
        }))
        .unwrap();
        assert!(experiment.has_block_url_patterns());
        assert_eq!(
            experiment.block_url_patterns,
            ["https://example.test/assets/*"]
        );
        assert!(ZeusPageExperiment::parse(&json!({
            "mode":"measure_now", "block_url_patterns":[]
        }))
        .is_none());
        for patterns in [
            json!(null),
            json!([17]),
            json!([""]),
            json!(["*\n"]),
            json!(["é".repeat(257)]),
            json!(vec!["*/asset"; 33]),
        ] {
            assert!(ZeusPageExperiment::parse(&json!({
                "mode":"reload_benchmark", "block_url_patterns":patterns
            }))
            .is_none());
        }
    }

    #[test]
    fn startup_summary_uses_first_playing_and_ad_seen_within_the_window() {
        let input = json!({
            "navigation":{"ttfb_ms":110.2,"dom_content_loaded_ms":2200},
            "media":[{"paused":false,"ended":false,"ready_state":3,"current_time":3}],
            "player_timings":[12.5,77.25,null,-2],
            "slow_resources":[{"origin":"https://example.test/path?token=hidden",
                "duration_ms":77.25,"initiator":"fetch"}],
            "sampled_at_ms":1900.0,"clock_origin_epoch_ms":1_700_000_000_000u64,
            "epoch_ms":1_700_000_001_900u64
        });
        let timeline = json!({
            "events":[
                {"kind":"media_events","ev":"playing","t_ms":1000,"rs":4,"ns":2,"ct":1},
                {"kind":"ad_state","t_ms":1800,"ad_showing":true,"ad_interrupting":false}
            ],
            "startup":{"first_playing_ms":730.25,"first_ad_showing_ms":1800.0},
            "media_pipeline":{"events":[
                {"kind":"media_element","tag":"audio","ev":"playing","t_ms":1000,"epoch_ms":1_700_000_001_000u64},
                {"kind":"mse","op":"endOfStream","t_ms":1800,"epoch_ms":1_700_000_001_800u64}
            ],"dropped":2}
        });
        let live = ZeusPageExperiment::parse(&json!({"mode":"measure_now"})).unwrap();
        let result = payload(
            input.clone(),
            timeline.clone(),
            None,
            &live,
            true,
            (0.0, f64::MAX),
        )
        .unwrap();
        assert_eq!(result["clock_origin_epoch_ms"], 1_700_000_000_000u64);
        assert_eq!(result["epoch_ms"], 1_700_000_001_900u64);
        assert_eq!(result["nav_to_playing_ms"], 730.25);
        assert_eq!(result["player_api_count"], 2);
        assert_eq!(result["player_api_max_ms"], 77.25);
        assert_eq!(result["ad_showing_seen"], true);
        assert_eq!(result["media"][0]["playing"], true);
        assert_eq!(
            result["slow_resources"][0]["origin"],
            "https://example.test"
        );
        assert!(!result.to_string().contains("hidden"));
        let reload = ZeusPageExperiment::parse(&json!({
            "mode":"reload_benchmark","observe_ms":1500
        }))
        .unwrap();
        let result = payload(
            input.clone(),
            timeline.clone(),
            None,
            &reload,
            true,
            (0.0, 1500.0),
        )
        .unwrap();
        assert_eq!(result["ad_showing_seen"], false);
        assert_eq!(result["ttfb_ms"], 110.2);
        assert_eq!(result["dom_content_loaded_ms"], Value::Null);
        assert_eq!(result["youtube_timeline"].as_array().unwrap().len(), 1);
        let generic_reload = payload(
            input.clone(),
            timeline.clone(),
            None,
            &reload,
            false,
            (0.0, 1500.0),
        )
        .unwrap();
        assert_eq!(
            generic_reload["media_pipeline"]["events"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            generic_reload["media_pipeline"]["events"][0]["tag"],
            "audio"
        );
        assert_eq!(generic_reload["media_pipeline"]["dropped"], 2);
        let result = payload(input, timeline, None, &live, false, (0.0, f64::MAX)).unwrap();
        assert_eq!(
            result["media_pipeline"]["events"].as_array().unwrap().len(),
            2
        );
        assert_eq!(result["nav_to_playing_ms"], Value::Null);
        assert_eq!(result["ad_showing_seen"], Value::Null);
        assert_eq!(result["player_api_count"], Value::Null);
    }
}
