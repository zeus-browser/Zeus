//! Fixed startup sampling and a one-shot native reload witness.
use super::{
    bounded, developer_script_allowed, eval_js_expression, http_url, network,
    redact_sensitive_json, scriptlet_trace_event, youtube_timeline_event, Receiver, Target,
};
use crate::navigation_epoch::NavigationEpochTracker;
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZeusPageExperiment {
    reload: Option<(bool, Duration)>,
    script: Option<String>,
    block_url_patterns: Vec<String>,
    preload_script: Option<String>,
}

impl ZeusPageExperiment {
    pub fn parse(args: &Value) -> Option<Self> {
        let mode = args.get("mode")?.as_str()?;
        let reload = match mode {
            "measure_now"
                if args.get("ignore_cache").is_none()
                    && args.get("observe_ms").is_none()
                    && args.get("preload_script").is_none() =>
            {
                None
            }
            "reload_benchmark" => {
                let ignore_cache = match args.get("ignore_cache") {
                    Some(value) => value.as_bool()?,
                    None => false,
                };
                let millis = match args.get("observe_ms") {
                    Some(value) => value.as_u64()?.clamp(1500, 20_000),
                    None => 6000,
                };
                Some((ignore_cache, Duration::from_millis(millis)))
            }
            _ => return None,
        };
        if args.as_object()?.keys().any(|key| {
            !matches!(
                key.as_str(),
                "mode"
                    | "script"
                    | "observe_ms"
                    | "ignore_cache"
                    | "block_url_patterns"
                    | "preload_script"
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
        let block_url_patterns = match args.get("block_url_patterns") {
            None => Vec::new(),
            Some(value) if reload.is_some() => {
                let patterns = value.as_array()?;
                if patterns.len() > 32 {
                    return None;
                }
                patterns
                    .iter()
                    .map(|value| {
                        let pattern = value.as_str()?;
                        (!pattern.is_empty()
                            && pattern.chars().count() <= 256
                            && !pattern.chars().any(char::is_control))
                        .then(|| pattern.to_owned())
                    })
                    .collect::<Option<_>>()?
            }
            Some(_) => return None,
        };
        let preload_script = match args.get("preload_script") {
            None => None,
            Some(value) if reload.is_some() => {
                let source = value.as_str()?;
                developer_script_allowed(source)
                    .then(|| source.to_owned())?
                    .into()
            }
            Some(_) => return None,
        };
        Some(Self {
            reload,
            script,
            block_url_patterns,
            preload_script,
        })
    }

    pub fn has_script(&self) -> bool {
        self.script.is_some()
    }

    pub fn reload_options(&self) -> Option<(bool, Duration)> {
        self.reload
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
    has_blocks: bool,
    _network: Option<super::Domain>,
    preload_id: RefCell<Option<String>>,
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
        patterns: Vec<String>,
        preload_script: Option<String>,
        done: impl FnOnce(bool) + 'static,
    ) {
        if !target.active() || Self::occupied(&target.core) {
            done(false);
            return;
        }
        let has_blocks = !patterns.is_empty();
        let rules = Rc::new(Self {
            core: target.core.clone(),
            attempt,
            phase: Cell::new(BlockPhase::Applying),
            pending_clears: Cell::new(0),
            clear_failed: Cell::new(false),
            cleanup_replies: RefCell::default(),
            has_blocks,
            _network: has_blocks.then(|| super::Domain::acquire(&target.core, "Network.disable")),
            preload_id: RefCell::new(None),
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
                                  preload: Option<String>,
                                  done: Box<dyn FnOnce(bool)>| {
            let Some(source) = preload else {
                finish_install(rules, target, true, done);
                return;
            };
            let t2 = target.clone();
            target.command("Page.enable", json!({}), move |reply| {
                if reply.is_none() || !t2.active() {
                    finish_install(rules, t2, false, done);
                    return;
                }
                let t3 = t2.clone();
                t2.command(
                    "Page.addScriptToEvaluateOnNewDocument",
                    json!({"source": source}),
                    move |reply| {
                        let id = reply
                            .as_ref()
                            .and_then(|r| r.get("identifier"))
                            .and_then(Value::as_str)
                            .map(str::to_owned);
                        if let Some(identifier) = id {
                            *rules.preload_id.borrow_mut() = Some(identifier);
                            finish_install(rules, t3, true, done);
                        } else {
                            finish_install(rules, t3, false, done);
                        }
                    },
                );
            });
        };

        let done: Box<dyn FnOnce(bool)> = Box::new(done);
        if !has_blocks {
            apply_preload(rules, target, preload_script, done);
            return;
        }
        let t1 = target.clone();
        target.command("Network.enable", json!({}), move |reply| {
            if reply.is_none() || !t1.active() {
                finish_install(rules, t1, false, done);
                return;
            }
            let t2 = t1.clone();
            t1.command(
                "Network.setBlockedURLs",
                json!({"urls": patterns}),
                move |reply| {
                    if reply.is_none() || !t2.active() {
                        finish_install(rules, t2, false, done);
                        return;
                    }
                    apply_preload(rules, t2, preload_script, done);
                },
            );
        });
    }

    fn cleanup(self: &Rc<Self>) {
        drop(self.timeout.take());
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

    fn clear(self: &Rc<Self>) {
        let preload_id = self.preload_id.borrow_mut().take();
        // CDP can call back synchronously on dispatch failure. Reserve both
        // slots before either command can retire these rules.
        self.pending_clears.set(
            self.pending_clears.get() + u8::from(self.has_blocks) + u8::from(preload_id.is_some()),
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
        if let Some(identifier) = preload_id {
            let rules = self.clone();
            Target::command_on(
                &self.core,
                "Page.removeScriptToEvaluateOnNewDocument",
                json!({"identifier": identifier}),
                move |reply| {
                    if reply.is_none() {
                        eprintln!("Zeus QA temporary preload script cleanup was not acknowledged");
                    }
                    rules.clear_done(reply.is_some());
                },
            );
        }
        self.retire_if_cleared();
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

pub(crate) fn cleanup(attempt: &Arc<AtomicBool>, done: CleanupReply) {
    let rules = BLOCK_RULES.with_borrow(|active| {
        active
            .iter()
            .find(|rules| Arc::ptr_eq(attempt, &rules.attempt))
            .cloned()
    });
    if let Some(rules) = rules {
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
}

struct ReloadNetwork {
    trace: Arc<Mutex<network::Trace>>,
    finished: Arc<AtomicBool>,
    started: Rc<Cell<Option<Instant>>>,
    window: Duration,
    revoked: Arc<AtomicBool>,
    _receivers: Vec<Receiver>,
    _domain: super::Domain,
}

impl ReloadNetwork {
    fn install(
        core: &ICoreWebView2,
        scope: super::super::content_filter::AdblockViewScope,
        window: Duration,
        revoked: Arc<AtomicBool>,
    ) -> Option<Rc<Self>> {
        let trace = Arc::new(Mutex::new(network::Trace::for_scope(scope)));
        let finished = Arc::new(AtomicBool::new(false));
        let started = Rc::new(Cell::new(None::<Instant>));
        let mut receivers = Vec::new();
        for method in [network::REQUEST, network::RESPONSE, network::FAILED] {
            let trace = trace.clone();
            let armed = started.clone();
            let stopped = revoked.clone();
            let finished = finished.clone();
            receivers.push(network::listen(core, method, move |args| {
                if stopped.load(Ordering::Acquire)
                    || finished.load(Ordering::Acquire)
                    || !armed.get().is_some_and(|start| start.elapsed() <= window)
                {
                    return;
                }
                if let Some(item) = network::event(args) {
                    if let Ok(mut trace) = trace.lock() {
                        trace.record(method, &item, true);
                    }
                }
            })?);
        }
        Some(Rc::new(Self {
            trace,
            finished,
            started,
            window,
            revoked,
            _receivers: receivers,
            _domain: super::Domain::acquire(core, "Network.disable"),
        }))
    }

    fn watch(self: Rc<Self>, deadline: Instant) -> bool {
        if self.revoked.load(Ordering::Acquire)
            || self.finished.load(Ordering::Acquire)
            || self.started.get().map_or_else(
                || Instant::now() >= deadline,
                |start| start.elapsed() >= self.window,
            )
        {
            return true;
        }
        let timer = Rc::new(Cell::new(None));
        let fired = timer.clone();
        let handle = super::super::schedule_browser_timeout(Duration::from_millis(25), move || {
            fired.take();
            if !self.clone().watch(deadline) {
                self.finished.store(true, Ordering::Release);
            }
        });
        let installed = handle.is_some();
        timer.set(handle);
        installed
    }
}

struct NavigationListener(ICoreWebView2, i64);

impl Drop for NavigationListener {
    fn drop(&mut self) {
        // SAFETY: the registration and removal are confined to this WebView2 STA.
        let _ = unsafe { self.0.remove_NavigationStarting(self.1) };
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

enum ReloadStart {
    Pending,
    Started(NavigationId, Instant),
    Refused,
}

struct PendingReload {
    target: Target,
    _listener: NavigationListener,
    ack: Rc<Cell<Option<bool>>>,
    network: Rc<ReloadNetwork>,
    start: Rc<Cell<ReloadStart>>,
    original: NavigationEpochTracker,
    url: url::Url,
    revoked: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl PendingReload {
    fn finish(self, done: impl FnOnce(Option<ZeusReloadWitness>) + 'static) {
        use std::sync::atomic::Ordering;
        // The original document's permit ends when reload starts. The
        // operation's revocation fence remains authoritative across the load.
        if self.revoked.load(Ordering::Acquire)
            || Instant::now() >= self.target.deadline
            || self.ack.get() == Some(false)
        {
            done(None);
            return;
        }
        match self.start.replace(ReloadStart::Pending) {
            ReloadStart::Refused => done(None),
            ReloadStart::Started(id, started) if self.ack.get() == Some(true) => {
                done(Some(ZeusReloadWitness {
                    original: self.original.clone(),
                    id,
                    url: self.url.clone(),
                    started,
                    network: self.network.trace.clone(),
                    finished: self.network.finished.clone(),
                }));
            }
            start => {
                self.start.set(start);
                // A failed registration drops the captured callback and tells
                // the desktop caller that the result channel has closed.
                let timer = Rc::new(Cell::new(None));
                let fired = timer.clone();
                timer.set(super::super::schedule_browser_timeout(
                    Duration::from_millis(20),
                    move || {
                        fired.take();
                        self.finish(done);
                    },
                ));
            }
        }
    }
}

const SNAPSHOT: &str = r#"(cutoff, isYouTube) => {
    const nav = performance.getEntriesByType('navigation')[0];
    if (!nav) return null;
    const elapsed = performance.now();
    const timeOrigin = performance.timeOrigin;
    const within = t => Number.isFinite(t) && t > 0 && t <= cutoff;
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
        slow_resources:resources.slice(0, 10), resources_truncated:entries.length > 2500,
        clock_origin_epoch_ms:Math.round(timeOrigin), epoch_ms:Math.round(timeOrigin + elapsed),
        resource_count:entries.length, video_count:videos.length, sampled_at_ms:elapsed};
}"#;

const STARTUP_TIMELINE: &str = r#"(() => {
    const qa = window.__zeusQaYtTimeline;
    const st = window.__zeusQaScriptletTrace;
    return {
        events: qa?.events,
        startup: qa?.startup,
        scriptlet: Array.isArray(st?.events) ? st.events.slice(-120) : [],
        scriptlet_dropped: typeof st?.dropped === 'number' ? st.dropped : 0
    };
})()"#;

fn nonnegative(value: &Value) -> Option<f64> {
    value.as_f64().filter(|n| n.is_finite() && *n >= 0.0)
}

fn payload(
    raw: Value,
    qa: Value,
    script_result: Option<Value>,
    experiment: &ZeusPageExperiment,
    is_youtube: bool,
) -> Option<Value> {
    let reload = experiment.reload_options();
    let sampled_at_ms = nonnegative(&raw["sampled_at_ms"])?;
    let cutoff = reload.map_or(sampled_at_ms, |(_, window)| window.as_millis() as f64);
    if sampled_at_ms < cutoff {
        return None;
    }
    let within = |value: &Value| nonnegative(value).filter(|n| *n <= cutoff);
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
    let nav_to_playing = if events.is_some() {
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
                .take(120)
                .filter_map(scriptlet_trace_event)
                .collect()
        })
        .unwrap_or_default();
    let scriptlet_dropped = qa
        .get("scriptlet_dropped")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let yt_len = timeline.len();
    let st_len = scriptlet_trace.len();
    bounded(
        json!({
            "ok":true,"mode":if reload.is_some() {"reload_benchmark"} else {"measure_now"},
            "observe_ms":reload.map(|(_, window)| window.as_millis() as u64),
            "ignore_cache":reload.map(|(ignore_cache, _)| ignore_cache),
            "block_url_pattern_count":experiment.block_url_patterns.len(),
            "preload_script_active":experiment.preload_script.is_some(),
            "sampled_at_ms":sampled_at_ms,"script_result":script_result,
            "clock_origin_epoch_ms":raw["clock_origin_epoch_ms"].as_u64(),"epoch_ms":raw["epoch_ms"].as_u64(),
            "navigation":navigation,"media":media,"youtube_timeline":timeline,
            "youtube_timeline_available":events.is_some(),
            "youtube_timeline_may_be_truncated":events.is_some_and(|events| events.len() >= TIMELINE_LIMIT),
            "scriptlet_trace":scriptlet_trace,
            "scriptlet_trace_dropped":scriptlet_dropped,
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
                    "scriptlet_trace":st_len,
                    "slow_resources":slow_resources.len()
                },
                "dropped_counts":{
                    "scriptlet_trace":scriptlet_dropped
                },
                "truncated":raw["resources_truncated"] == true,
                "stop_reason":"completed"
            }
        }),
        &["youtube_timeline", "scriptlet_trace"],
    )
}

fn finish_sample(
    target: Target,
    raw: Value,
    qa: Value,
    experiment: ZeusPageExperiment,
    is_youtube: bool,
    deadline: Instant,
    done: super::Done,
) {
    let Some(script_src) = experiment.script.clone() else {
        done(payload(raw, qa, None, &experiment, is_youtube));
        return;
    };
    let still_current = target.clone();
    target.command(
        "Runtime.evaluate",
        json!({
            "expression": eval_js_expression(&script_src),
            "returnByValue": true,
            "awaitPromise": true,
            "silent": true,
            "timeout": deadline.saturating_duration_since(Instant::now()).as_millis() as u64
        }),
        move |mut reply| {
            if !still_current.active() {
                done(None);
                return;
            }
            let script_val = reply
                .as_mut()
                .filter(|r| r.get("exceptionDetails").is_none())
                .and_then(|r| r.pointer_mut("/result/value"))
                .map(Value::take)
                .map(|mut v| {
                    redact_sensitive_json(&mut v);
                    if v.get("ok").and_then(Value::as_bool) == Some(true) {
                        v.get("value").cloned().unwrap_or(Value::Null)
                    } else {
                        v
                    }
                });
            done(payload(raw, qa, script_val, &experiment, is_youtube));
        },
    );
}

pub(crate) fn sample(
    view: &wry::WebView,
    experiment: ZeusPageExperiment,
    reload: Option<ZeusReloadWitness>,
    deadline: Instant,
    current: impl Fn() -> bool + 'static,
    done: super::Done,
) {
    let Some(url) = view.url().ok().and_then(|url| http_url(&url)) else {
        done(None);
        return;
    };
    let (early_network_events, network_failures) = reload
        .as_ref()
        .map(|witness| {
            witness.finished.store(true, Ordering::Release);
            witness
                .network
                .lock()
                .map(|mut trace| trace.take())
                .unwrap_or_default()
        })
        .unwrap_or_default();
    let adblock = super::super::content_filter::AdblockViewScope::new(view);
    let done: super::Done = Box::new(move |result| {
        done(result.and_then(|mut payload| {
            payload["adblock_decisions"] = json!(adblock.recent());
            if reload.is_some() {
                payload["early_network_events"] = json!(early_network_events);
                payload["network_failures"] = json!(network_failures);
            }
            bounded(
                payload,
                &[
                    "slow_resources",
                    "youtube_timeline",
                    "adblock_decisions",
                    "early_network_events",
                    "network_failures",
                ],
            )
        }));
    });
    let is_youtube = matches!(url.host_str(), Some("www.youtube.com" | "m.youtube.com"));
    let cutoff = experiment
        .reload_options()
        .map_or(u64::MAX, |(_, window)| window.as_millis() as u64);
    let target = Target {
        core: view.webview(),
        deadline,
        current: Rc::new(current),
    };
    let expression = format!("({SNAPSHOT})({cutoff},{is_youtube})");
    // Ordinary DOM and Performance API reads run in an isolated world.
    // Only the fixed document-start record is read from the main world.
    let sample = target.clone();
    target.world(move |context| {
        let Some(context) = context else {
            done(None);
            return;
        };
        let timeline = sample.clone();
        sample.evaluate(context, expression, false, move |raw| {
            let Some(raw) = raw else {
                done(None);
                return;
            };
            let still_current = timeline.clone();
            let for_script = timeline.clone();
            timeline.command(
                "Runtime.evaluate",
                json!({
                    "expression":STARTUP_TIMELINE,"returnByValue":true,"silent":true,
                    "timeout":deadline.saturating_duration_since(Instant::now()).as_millis() as u64
                }),
                move |mut reply| {
                    if !still_current.active() {
                        done(None);
                        return;
                    }
                    let qa = reply
                        .as_mut()
                        .filter(|reply| reply.get("exceptionDetails").is_none())
                        .and_then(|reply| reply.pointer_mut("/result/value"))
                        .map(Value::take)
                        .unwrap_or(Value::Null);
                    finish_sample(for_script, raw, qa, experiment, is_youtube, deadline, done);
                },
            );
        });
    });
}

pub(crate) fn start_reload(
    view: &wry::WebView,
    original: NavigationEpochTracker,
    experiment: ZeusPageExperiment,
    revoked: Arc<AtomicBool>,
    deadline: Instant,
    current: impl Fn() -> bool + 'static,
    done: impl FnOnce(Option<ZeusReloadWitness>) + 'static,
) {
    let Some((ignore_cache, window)) = experiment.reload_options() else {
        done(None);
        return;
    };
    let Some(url) = view.url().ok().and_then(|url| http_url(&url)) else {
        done(None);
        return;
    };
    let target = Target {
        core: view.webview(),
        deadline,
        current: Rc::new(current),
    };
    if BlockRules::occupied(&target.core) {
        done(None);
        return;
    }
    let scope = super::super::content_filter::AdblockViewScope::new(view);
    let reload = {
        let target = target.clone();
        let revoked = revoked.clone();
        move |installed: bool| {
            if !installed {
                done(None);
                return;
            }
            reload_document(
                target,
                scope,
                url,
                original,
                (ignore_cache, window),
                revoked,
                done,
            );
        }
    };
    if !experiment.has_block_url_patterns() {
        reload(true);
    } else {
        let lifetime =
            deadline.saturating_duration_since(Instant::now()) + window + Duration::from_secs(10);
        BlockRules::install(
            target,
            revoked,
            lifetime,
            experiment.block_url_patterns,
            experiment.preload_script,
            reload,
        );
    }
}

fn reload_document(
    target: Target,
    scope: super::super::content_filter::AdblockViewScope,
    url: url::Url,
    original: NavigationEpochTracker,
    (ignore_cache, window): (bool, Duration),
    revoked: Arc<AtomicBool>,
    done: impl FnOnce(Option<ZeusReloadWitness>) + 'static,
) {
    let reload = target.clone();
    target.reload_loader(&url, {
        let url = url.clone();
        move |loader| {
            let Some(loader) = loader.filter(|_| reload.active()) else {
                done(None);
                return;
            };
            let start = Rc::new(Cell::new(ReloadStart::Pending));
            let observe = start.clone();
            let expected = url.clone();
            let handler = NavigationStartingEventHandler::create(Box::new(move |_, event| {
                let prior = observe.replace(ReloadStart::Refused);
                if let (ReloadStart::Pending, Some(id)) = (
                    prior,
                    event.as_ref().and_then(|event| reload_id(event, &expected)),
                ) {
                    observe.set(ReloadStart::Started(id, Instant::now()));
                }
                Ok(())
            }));
            let mut token = 0;
            // SAFETY: retain and remove the registration on this same STA.
            if unsafe { reload.core.add_NavigationStarting(&handler, &mut token) }.is_err() {
                done(None);
                return;
            }
            let Some(network) =
                ReloadNetwork::install(&reload.core, scope, window, revoked.clone())
            else {
                done(None);
                return;
            };
            let ack = Rc::new(Cell::new(None));
            let pending = PendingReload {
                target: reload.clone(),
                _listener: NavigationListener(reload.core.clone(), token),
                ack: ack.clone(),
                network,
                start,
                original,
                url,
                revoked,
            };
            let ready = reload.clone();
            reload.command("Network.enable", json!({}), move |reply| {
                if reply.is_none()
                    || !ready.active()
                    || !pending.network.clone().watch(ready.deadline)
                {
                    done(None);
                    return;
                }
                pending.network.started.set(Some(Instant::now()));
                ready.command(
                    "Page.reload",
                    json!({"ignoreCache":ignore_cache,"loaderId":loader}),
                    move |reply| ack.set(Some(reply.is_some())),
                );
                pending.finish(done);
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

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
            (Some(20_000), 20_000),
            (Some(20_001), 20_000),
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
            json!({"mode":"measure_now","observe_ms":5500}),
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
            "startup":{"first_playing_ms":730.25,"first_ad_showing_ms":1800.0}
        });
        let live = ZeusPageExperiment::parse(&json!({"mode":"measure_now"})).unwrap();
        let result = payload(input.clone(), timeline.clone(), None, &live, true).unwrap();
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
        let result = payload(input.clone(), timeline.clone(), None, &reload, true).unwrap();
        assert_eq!(result["ad_showing_seen"], false);
        assert_eq!(result["ttfb_ms"], 110.2);
        assert_eq!(result["dom_content_loaded_ms"], Value::Null);
        assert_eq!(result["youtube_timeline"].as_array().unwrap().len(), 1);
        let result = payload(input, timeline, None, &live, false).unwrap();
        assert_eq!(result["nav_to_playing_ms"], Value::Null);
        assert_eq!(result["ad_showing_seen"], Value::Null);
        assert_eq!(result["player_api_count"], Value::Null);
    }
}
