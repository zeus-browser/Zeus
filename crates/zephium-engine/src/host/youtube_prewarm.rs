use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use webview2_com::AddScriptToExecuteOnDocumentCreatedCompletedHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_8;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows_core::{Interface, HSTRING};
use wry::WebViewExtWindows;
use zephium_core::geometry::Rect;
use zephium_core::ids::{ItemId, ProfileId};
use zephium_core::ports::engine::{MemoryPressure, Partition};

use crate::navigation_epoch::{NavigationEpoch, NavigationEpochTracker};

use super::construction::{
    install_youtube_prewarm_receiver, is_youtube_web_message_origin, to_wry, NativeViewPurpose,
};
use super::permits::{queue_navigation_commit, queue_navigation_completion, EventPermit};
use super::resources::{NativeResourceAdmissionError, NativeResourceClass};
use super::{EngineHost, ObservedView, Spare};

pub(crate) const PREWARM_IDLE_TTL: Duration = Duration::from_secs(30);
pub(crate) const PREWARM_RETARGET_COOLDOWN: Duration = Duration::from_millis(1500);
const PREWARM_FALLBACK_BOUNDS: Rect = Rect {
    x: 0.0,
    y: 0.0,
    width: 1280.0,
    height: 720.0,
};
pub(crate) const PREWARM_DOCUMENT_START_SHIM: &str = r#"
(() => {
    if (location.origin !== "https://www.youtube.com" || window !== window.top) return;

    const prototype = Document.prototype;
    const visibility = Object.getOwnPropertyDescriptor(prototype, 'visibilityState');
    const hidden = Object.getOwnPropertyDescriptor(prototype, 'hidden');
    if (!visibility?.configurable || !hidden?.configurable) return;

    Object.defineProperty(prototype, 'visibilityState', {...visibility, get: () => 'visible'});
    Object.defineProperty(prototype, 'hidden', {...hidden, get: () => false});

    let prewarmActive = true;
    const held = new WeakSet();
    const heldRefs = new Set();
    const seekingGuard = new WeakSet();
    const watched = new Set();
    const watchEvents = ['canplay', 'timeupdate'];
    const mediaEvents = ['loadstart', 'loadeddata', 'play'];
    const unwatch = (video) => {
        if (!watched.delete(video)) return;
        for (const type of watchEvents) video.removeEventListener(type, onBuffer);
    };
    const hold = (video) => {
        if (!prewarmActive || held.has(video)) return;
        const buffered = video.buffered;
        if (!(video.readyState >= 3 && buffered && buffered.length > 0
            && buffered.end(0) >= 1.5)) return;
        held.add(video);
        heldRefs.add(video);
        unwatch(video);
        video.pause();
        if (!seekingGuard.has(video) && !video.seeking && video.currentTime > 0.25) {
            seekingGuard.add(video);
            video.currentTime = 0;
        }
    };
    const onBuffer = (event) => hold(event.currentTarget);
    const onMedia = (event) => {
        const video = event.target;
        if (!prewarmActive || !(video instanceof HTMLVideoElement)) return;
        if (held.has(video)) {
            if (event.type === 'play' && !video.paused) video.pause();
            return;
        }
        if (!watched.has(video)) {
            watched.add(video);
            for (const type of watchEvents) video.addEventListener(type, onBuffer);
        }
        hold(video);
    };
    for (const type of mediaEvents) document.addEventListener(type, onMedia, true);

    const tryPlay = (video, retried) => {
        video.play().catch((error) => {
            if (!retried && error?.name === 'AbortError') {
                const retry = () => {
                    clearTimeout(timer);
                    video.removeEventListener('canplay', retry);
                    video.removeEventListener('loadeddata', retry);
                    if (video.isConnected && video.paused) tryPlay(video, true);
                };
                const timer = setTimeout(retry, 120);
                video.addEventListener('canplay', retry);
                video.addEventListener('loadeddata', retry);
                return;
            }
            if (error?.name === 'NotAllowedError') {
                try {
                    document.getElementById('movie_player')?.playVideo?.();
                } catch {
                    // Report the original rejection even if the player API throws.
                }
            }
            console.warn('[zeus-prewarm] play rejected', error?.name || String(error));
        });
    };

    window.__zeusPrewarmPromote = (startSeconds) => {
        prewarmActive = false;
        for (const type of mediaEvents) document.removeEventListener(type, onMedia, true);
        for (const video of watched) unwatch(video);
        Object.defineProperty(prototype, 'visibilityState', visibility);
        Object.defineProperty(prototype, 'hidden', hidden);
        delete window.__zeusPrewarmPromote;
        window.dispatchEvent(new Event("zeus-youtube-prewarm-promoted"));
        if (typeof startSeconds === "number" && Number.isFinite(startSeconds) && startSeconds > 0) {
            const seek = (video) => { video.currentTime = startSeconds; };
            const video = document.querySelector('video.html5-main-video')
                ?? document.querySelector('video');
            if (video?.readyState >= 1) {
                seek(video);
            } else {
                const promotedId = new URLSearchParams(location.search).get('v');
                const seekOnMetadata = (event) => {
                    if (!(event.target instanceof HTMLVideoElement)) return;
                    document.removeEventListener('loadedmetadata', seekOnMetadata, true);
                    if (promotedId && new URLSearchParams(location.search).get('v') !== promotedId) return;
                    seek(event.target);
                };
                document.addEventListener('loadedmetadata', seekOnMetadata, true);
                document.addEventListener('yt-navigate-start', () => {
                    document.removeEventListener('loadedmetadata', seekOnMetadata, true);
                }, { once: true });
            }
        }
        for (const video of heldRefs) {
            if (!video.isConnected) continue;
            if (video.paused) {
                try {
                    const player = document.getElementById('movie_player');
                    let userWantedMuted = false;
                    for (const store of [localStorage, sessionStorage]) {
                        try {
                            const raw = store.getItem('yt-player-volume');
                            if (!raw) continue;
                            const outer = JSON.parse(raw);
                            const inner = typeof outer?.data === 'string' ? JSON.parse(outer.data) : outer?.data;
                            if (inner && inner.muted === true) {
                                userWantedMuted = true;
                                break;
                            }
                        } catch {}
                    }
                    if (!userWantedMuted && player?.isMuted?.()) {
                        player.unMute?.();
                    }
                } catch {}
                tryPlay(video, false);
            }
        }
        heldRefs.clear();
    };
})();
"#;
fn promote_script(start_seconds: Option<u64>) -> String {
    let argument = start_seconds.map_or_else(String::new, |seconds| seconds.to_string());
    format!("try {{ window.__zeusPrewarmPromote?.({argument}); }} catch {{}}")
}

pub(crate) fn is_valid_youtube_video_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

pub(crate) fn parse_youtube_watch_video_id(url: &str) -> Option<String> {
    if !url.starts_with("https://www.youtube.com/watch?") {
        return None;
    }
    let url = url::Url::parse(url).ok()?;
    let mut ids = url.query_pairs().filter(|(key, _)| key == "v");
    let (_, id) = ids.next()?;
    (is_valid_youtube_video_id(&id) && ids.next().is_none()).then(|| id.into_owned())
}

pub(crate) fn canonical_youtube_watch_url(video_id: &str) -> Option<String> {
    is_valid_youtube_video_id(video_id)
        .then(|| format!("https://www.youtube.com/watch?v={video_id}"))
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct YouTubeWatchTarget {
    pub video_id: String,
    pub mix_list: Option<String>,
    pub start_radio: bool,
    pub rv: Option<String>,
    pub start_seconds: Option<u64>,
}

impl YouTubeWatchTarget {
    pub(super) fn canonical_url(&self) -> String {
        let mut url = format!("https://www.youtube.com/watch?v={}", self.video_id);
        if let Some(list) = &self.mix_list {
            url.push_str("&list=");
            url.push_str(list);
        }
        if self.start_radio {
            url.push_str("&start_radio=1");
        }
        if let Some(rv) = &self.rv {
            url.push_str("&rv=");
            url.push_str(rv);
        }
        super::navigation::maybe_append_youtube_cold_pp(
            &url,
            super::navigation::youtube_pp_eafg_enabled(),
        )
        .into_owned()
    }

    pub(super) fn readiness_key(&self) -> String {
        match &self.mix_list {
            Some(list) => format!("{}|{list}", self.video_id),
            None => self.video_id.clone(),
        }
    }
}

pub(super) fn parse_youtube_watch_adoption_target(url: &str) -> Option<YouTubeWatchTarget> {
    let video_id = parse_youtube_watch_video_id(url)?;
    let url = url::Url::parse(url).ok()?;
    let mut target = YouTubeWatchTarget {
        video_id,
        mix_list: None,
        start_radio: false,
        rv: None,
        start_seconds: None,
    };
    for (key, value) in url.query_pairs() {
        if value.is_empty() {
            continue;
        }
        match key.as_ref() {
            "index" => return None,
            "list" => {
                if target.mix_list.is_some()
                    || !value.starts_with("RD")
                    || !(4..=64).contains(&value.len())
                    || !value
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
                {
                    return None;
                }
                target.mix_list = Some(value.into_owned());
            }
            "start_radio" if value == "1" => target.start_radio = true,
            "start_radio" => return None,
            "rv" => {
                if target.rv.is_some() || !is_valid_youtube_video_id(&value) {
                    return None;
                }
                target.rv = Some(value.into_owned());
            }
            "t" if target.start_seconds.is_none() => {
                target.start_seconds = parse_youtube_start_seconds(&value);
            }
            _ => {}
        }
    }
    Some(target)
}

fn parse_youtube_start_seconds(mut value: &str) -> Option<u64> {
    if !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()) {
        return value.parse().ok();
    }
    let original = value;
    let mut seconds = 0_u64;
    for (unit, multiplier) in [('h', 3600), ('m', 60), ('s', 1)] {
        if let Some((digits, rest)) = value.split_once(unit) {
            if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            let amount = digits.parse::<u64>().ok()?.checked_mul(multiplier)?;
            seconds = seconds.checked_add(amount)?;
            value = rest;
        }
    }
    (!original.is_empty() && value.is_empty()).then_some(seconds)
}

/// The native spare has no shell event permit. Admit exactly one explicit
/// watch navigation through the ordinary top-level blocker and focus checks.
#[derive(Clone)]
pub(super) struct PrewarmNavigation(Rc<PrewarmNavigationState>);

struct PrewarmNavigationState {
    url: RefCell<String>,
    armed: Cell<bool>,
    started: Cell<Option<wry::NavigationId>>,
}

impl PrewarmNavigation {
    fn reset(&self, url: &str) {
        url.clone_into(&mut self.0.url.borrow_mut());
        self.0.armed.set(true);
        self.0.started.set(None);
    }

    pub(super) fn admit_once(&self, target: &str) -> bool {
        target == self.0.url.borrow().as_str() && self.0.armed.replace(false)
    }

    pub(super) fn observe(&self, event: &wry::NavigationEvent) {
        use wry::NavigationEventPhase;
        if event.phase == NavigationEventPhase::Started
            && event.url == self.0.url.borrow().as_str()
            && !self.0.armed.get()
        {
            self.0.started.set(Some(event.id));
        } else if self.0.started.get() == Some(event.id)
            && matches!(
                event.phase,
                NavigationEventPhase::Cancelled | NavigationEventPhase::Failed
            )
        {
            self.0.started.set(None);
        }
    }
}

#[derive(Default)]
pub(crate) struct PrewarmControl(Mutex<PrewarmControlState>);

#[derive(Default)]
struct PrewarmControlState {
    disabled: bool,
    pending_intent: Option<PendingPrewarmIntent>,
    intent_scheduled: bool,
    activity: Weak<PrewarmActivity>,
    last_retarget_at: Option<Instant>,
    adopted_new_tab_count: u64,
    adopted_in_tab_count: u64,
    adopt_fallback_count: u64,
}

pub(super) struct PendingPrewarmIntent {
    pub(super) profile: ProfileId,
    pub(super) target: YouTubeWatchTarget,
    pub(super) tab: ItemId,
    pub(super) epoch: NavigationEpoch,
    pub(super) token: Arc<AtomicBool>,
    pub(super) navigation: NavigationEpochTracker,
}

struct PrewarmActivity {
    video_id: String,
    canonical_url: String,
    readiness_key: String,
    created_at: Instant,
    last_touched: Mutex<Instant>,
    revoked: AtomicBool,
}

impl PrewarmActivity {
    fn new(target: &YouTubeWatchTarget, canonical_url: String, now: Instant) -> Arc<Self> {
        Arc::new(Self {
            video_id: target.video_id.clone(),
            canonical_url,
            readiness_key: target.readiness_key(),
            created_at: now,
            last_touched: Mutex::new(now),
            revoked: AtomicBool::new(false),
        })
    }

    fn expired(&self) -> bool {
        self.revoked.load(Ordering::Acquire)
            || self
                .last_touched
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .elapsed()
                >= PREWARM_IDLE_TTL
    }
}

impl PrewarmControl {
    pub(super) fn queue_intent(&self, intent: PendingPrewarmIntent) -> bool {
        let mut state = self.0.lock().unwrap_or_else(|error| error.into_inner());
        if state.disabled {
            return false;
        }
        state.pending_intent = Some(intent);
        if state.intent_scheduled {
            return false;
        }
        state.intent_scheduled = true;
        true
    }

    pub(super) fn take_pending_intent(&self) -> Option<PendingPrewarmIntent> {
        let mut state = self.0.lock().unwrap_or_else(|error| error.into_inner());
        state.intent_scheduled = false;
        state.pending_intent.take()
    }

    fn begin_retarget(&self, now: Instant) -> bool {
        let mut state = self.0.lock().unwrap_or_else(|error| error.into_inner());
        if state.disabled
            || state
                .last_retarget_at
                .is_some_and(|last| now.saturating_duration_since(last) < PREWARM_RETARGET_COOLDOWN)
        {
            return false;
        }
        state.last_retarget_at = Some(now);
        true
    }

    pub(crate) fn enabled(&self) -> bool {
        !self
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .disabled
    }

    pub(crate) fn set_enabled(&self, enabled: bool) {
        let mut state = self.0.lock().unwrap_or_else(|error| error.into_inner());
        state.disabled = !enabled;
        if !enabled {
            state.pending_intent = None;
            state.intent_scheduled = false;
            if let Some(activity) = state.activity.upgrade() {
                activity.revoked.store(true, Ordering::Release);
            }
            state.activity = Weak::new();
        }
    }

    fn publish(&self, activity: &Arc<PrewarmActivity>) -> bool {
        let mut state = self.0.lock().unwrap_or_else(|error| error.into_inner());
        if state.disabled {
            return false;
        }
        state.activity = Arc::downgrade(activity);
        true
    }

    pub(super) fn record_new_tab_adoption(&self) {
        let mut state = self.0.lock().unwrap_or_else(|error| error.into_inner());
        state.adopted_new_tab_count = state.adopted_new_tab_count.saturating_add(1);
    }

    pub(super) fn record_in_tab_adoption(&self) {
        let mut state = self.0.lock().unwrap_or_else(|error| error.into_inner());
        state.adopted_in_tab_count = state.adopted_in_tab_count.saturating_add(1);
    }

    pub(super) fn record_adopt_fallback(&self) {
        let mut state = self.0.lock().unwrap_or_else(|error| error.into_inner());
        state.adopt_fallback_count = state.adopt_fallback_count.saturating_add(1);
    }

    pub(crate) fn status(&self) -> serde_json::Value {
        let state = self.0.lock().unwrap_or_else(|error| error.into_inner());
        let activity = state
            .activity
            .upgrade()
            .filter(|activity| !activity.expired());
        serde_json::json!({
            "enabled": !state.disabled,
            "active": activity.is_some(),
            "adopted_new_tab_count": state.adopted_new_tab_count,
            "adopted_in_tab_count": state.adopted_in_tab_count,
            "adopt_fallback_count": state.adopt_fallback_count,
            "video_id": activity.as_ref().map(|activity| &activity.video_id),
            "age_ms": activity.map(|activity| u64::try_from(activity.created_at.elapsed().as_millis()).unwrap_or(u64::MAX)),
        })
    }
}

/// Metadata for the hidden controller's current watch navigation.
pub(super) struct YouTubePrewarm {
    activity: Arc<PrewarmActivity>,
    navigation: PrewarmNavigation,
    shim_token: Option<String>,
    expiry: crate::platform::imp::ContentPolicyTimeout,
    pending_youtube_prewarm_promote: Option<Option<u64>>,
    readiness_partition: Option<Partition>,
}

impl Drop for YouTubePrewarm {
    fn drop(&mut self) {
        let Some(partition) = self.readiness_partition.take() else {
            return;
        };
        // The shared spare can also be dropped by profile and host lifecycle code.
        super::dispatch::best_effort_with(move |host| {
            if !host.spare.as_ref().is_some_and(|spare| {
                spare.partition == partition && spare.view.youtube_prewarm.is_some()
            }) {
                host.broadcast_youtube_prewarm_ready(partition, None);
            }
        });
    }
}

pub(super) fn promote_adopted_youtube_prewarm(view: &mut ObservedView) {
    let Some(start_seconds) = view
        .youtube_prewarm
        .as_mut()
        .and_then(|prewarm| prewarm.pending_youtube_prewarm_promote.take())
    else {
        return;
    };
    let _ = set_muted(view, false);
    let script = promote_script(start_seconds);
    let params = serde_json::json!({
        "expression": script,
        "userGesture": true,
        "awaitPromise": false,
        "returnByValue": false,
    });
    let handler =
        webview2_com::CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
    // SAFETY: the adopted WebView2 controller is owned by the current STA.
    let result = unsafe {
        view.view.webview().CallDevToolsProtocolMethod(
            &HSTRING::from("Runtime.evaluate"),
            &HSTRING::from(params.to_string()),
            &handler,
        )
    };
    if result.is_err() {
        let _ = view.evaluate_script(&script);
    }
    view.youtube_prewarm = None;
}

fn expiry_timer() -> Option<crate::platform::imp::ContentPolicyTimeout> {
    crate::platform::imp::schedule_browser_timeout(PREWARM_IDLE_TTL, || {
        super::dispatch::best_effort_with(EngineHost::evict_expired_youtube_prewarm);
    })
}

fn set_muted(view: &ObservedView, muted: bool) -> Option<()> {
    let observer = view.audio_observer.as_ref()?;
    let core = view.view.webview().cast::<ICoreWebView2_8>().ok()?;
    // Keep the installed audio observer's mute intent in sync with the native bit.
    observer.set_muted(muted);
    // SAFETY: the profile's controller is owned by the current WebView2 STA.
    unsafe { core.SetIsMuted(muted) }.ok()
}

fn navigate_prewarm(view: &ObservedView, navigation: &PrewarmNavigation, url: &str) -> bool {
    if !is_youtube_web_message_origin(url) {
        return false;
    }
    let Some(settings) = view.youtube_message_settings.get() else {
        return false;
    };
    navigation.reset(url);
    let Some(epoch) = view.navigation.begin(url) else {
        return false;
    };
    // SAFETY: the prewarm controller and settings are live on the owning STA.
    if unsafe { settings.SetIsWebMessageEnabled(true) }.is_ok() && view.load_url(url).is_ok() {
        return true;
    }
    view.navigation.fail_synchronous(epoch);
    false
}

fn install_promoted_youtube_receiver(
    view: &mut ObservedView,
    partition: Partition,
    id: Rc<Cell<ItemId>>,
    authority: Arc<crate::NativeOpenAuthority>,
) -> windows::core::Result<()> {
    let receiver = install_youtube_prewarm_receiver(
        &view.view,
        partition.profile(),
        id,
        view.event_permit.clone(),
        view.navigation.clone(),
        authority,
    )?;
    // SAFETY: this controller is live on its owning STA at a committed YouTube URL.
    let settings = unsafe { view.view.webview().Settings()? };
    unsafe { settings.SetIsWebMessageEnabled(true)? };
    let _ = view.youtube_message_settings.set(settings);
    view.youtube_prewarm_receiver = Some(receiver);
    Ok(())
}

fn logical_view_bounds(view: &ObservedView) -> Option<Rect> {
    let bounds = view.view.bounds().ok()?;
    // SAFETY: the live WebView owns this window on the current STA.
    let dpi = unsafe { GetDpiForWindow(view.view.hwnd()) };
    if dpi == 0 {
        return None;
    }
    let scale = f64::from(dpi) / 96.0;
    let position = bounds.position.to_logical::<f64>(scale);
    let size = bounds.size.to_logical::<f64>(scale);
    (size.width > 0.0 && size.height > 0.0)
        .then(|| Rect::new(position.x, position.y, size.width, size.height))
}

impl EngineHost {
    pub(super) fn broadcast_youtube_prewarm_ready(
        &self,
        partition: Partition,
        readiness_key: Option<&str>,
    ) {
        let script = match readiness_key {
            Some(id)
                if !id.is_empty()
                    && id.bytes().all(|byte| {
                        byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'|')
                    }) =>
            {
                format!("window.__zeusPrewarmReadyId = \"{id}\";")
            }
            Some(_) => return,
            None => "window.__zeusPrewarmReadyId = null;".to_owned(),
        };
        for (id, view) in &self.views {
            if self.partitions.get(id) == Some(&partition)
                && view.event_permit.active_token().is_some()
                && crate::platform::imp::current_url(view)
                    .as_deref()
                    .is_some_and(is_youtube_web_message_origin)
            {
                let _ = view.evaluate_script(&script);
            }
        }
    }

    pub(super) fn notify_youtube_prewarm_committed(&mut self, spare_id: ItemId) {
        let Some(spare) = self
            .spare
            .as_ref()
            .filter(|spare| spare.id.get() == spare_id)
        else {
            return;
        };
        let Some(prewarm) = spare.view.youtube_prewarm.as_ref() else {
            return;
        };
        let target = prewarm.navigation.0.url.borrow();
        if !prewarm.activity.expired()
            && prewarm.navigation.0.started.get().is_some()
            && spare
                .view
                .navigation
                .current_committed()
                .is_some_and(|epoch| {
                    spare
                        .view
                        .navigation
                        .matches_committed_snapshot(epoch, &target)
                })
            && crate::platform::imp::current_url(&spare.view).as_deref() == Some(target.as_str())
        {
            self.broadcast_youtube_prewarm_ready(
                spare.partition,
                Some(&prewarm.activity.readiness_key),
            );
        }
    }

    fn take_spare_clearing_youtube_readiness(&mut self) -> Option<Spare> {
        let mut spare = self.spare.take()?;
        if let Some(prewarm) = spare.view.youtube_prewarm.as_mut() {
            prewarm.readiness_partition = None;
            self.broadcast_youtube_prewarm_ready(spare.partition, None);
        }
        Some(spare)
    }

    pub(crate) fn evict_expired_youtube_prewarm(&mut self) {
        if self.spare.as_ref().is_some_and(|spare| {
            spare.view.youtube_prewarm.as_ref().is_some_and(|prewarm| {
                prewarm.activity.expired()
                    || self.memory_pressure != MemoryPressure::Normal
                    || self.erasure_tombstones.contains(&spare.partition.profile())
            })
        }) {
            drop(self.take_spare_clearing_youtube_readiness());
            self.collect_pending_windows_cleanup_debts();
        }
    }

    pub(super) fn evict_mismatched_youtube_prewarm(
        &mut self,
        partition: Option<Partition>,
        url: &str,
    ) {
        self.evict_expired_youtube_prewarm();
        if self.spare.as_ref().is_some_and(|spare| {
            spare.view.youtube_prewarm.as_ref().is_some_and(|prewarm| {
                Some(spare.partition) != partition
                    || !parse_youtube_watch_adoption_target(url).is_some_and(|target| {
                        target.canonical_url() == prewarm.activity.canonical_url
                    })
            })
        }) {
            drop(self.take_spare_clearing_youtube_readiness());
            self.collect_pending_windows_cleanup_debts();
        }
    }

    pub(super) fn drain_pending_youtube_prewarm(
        &mut self,
        control: &PrewarmControl,
        retirement: &Arc<Mutex<crate::RetirementGate>>,
    ) {
        let Some(intent) = control.take_pending_intent() else {
            return;
        };
        let retirement = retirement.clone();
        let can_load = move || {
            intent.navigation.current() == Some(intent.epoch)
                && intent.navigation.current_committed() == Some(intent.epoch)
                && crate::lock_retirement_gate(&retirement)
                    .allows_item_token(intent.tab, &intent.token)
        };
        self.prewarm_youtube_target(intent.profile, &intent.target, control, can_load);
    }

    pub(crate) fn zeus_prewarm_youtube(
        &mut self,
        profile: ProfileId,
        video_id: &str,
        control: &PrewarmControl,
        can_load: impl Fn() -> bool + 'static,
    ) -> bool {
        let Some(target) = canonical_youtube_watch_url(video_id)
            .and_then(|url| parse_youtube_watch_adoption_target(&url))
        else {
            return false;
        };
        self.prewarm_youtube_target(profile, &target, control, can_load)
    }

    fn prewarm_youtube_target(
        &mut self,
        profile: ProfileId,
        target: &YouTubeWatchTarget,
        control: &PrewarmControl,
        can_load: impl Fn() -> bool + 'static,
    ) -> bool {
        self.evict_expired_youtube_prewarm();
        let url = target.canonical_url();
        if !control.enabled()
            || !can_load()
            || self.memory_pressure != MemoryPressure::Normal
            || self.erasure_tombstones.contains(&profile)
            || !self.has_live_profile_view(profile)
            || !self.youtube_protection_active(profile)
            || self.spare_serves_a_call()
        {
            return false;
        }
        let Some(partition) = self.partitions.iter().find_map(|(id, partition)| {
            (partition.profile() == profile
                && !matches!(partition, Partition::Ephemeral(_))
                && self.views.contains_key(id))
            .then_some(*partition)
        }) else {
            return false;
        };
        let now = Instant::now();
        let retargeting = if let Some((prewarm, navigation)) = self
            .spare
            .as_mut()
            .filter(|spare| spare.partition == partition)
            .and_then(|spare| {
                let view = &mut spare.view;
                Some((view.youtube_prewarm.as_mut()?, &view.navigation))
            }) {
            if prewarm.activity.canonical_url == url && !prewarm.activity.expired() {
                let Some(expiry) = expiry_timer() else {
                    return false;
                };
                *prewarm
                    .activity
                    .last_touched
                    .lock()
                    .unwrap_or_else(|error| error.into_inner()) = now;
                prewarm.expiry = expiry;
                if navigation
                    .current_committed()
                    .is_some_and(|epoch| navigation.matches_committed_snapshot(epoch, &url))
                {
                    let readiness_key = prewarm.activity.readiness_key.clone();
                    self.broadcast_youtube_prewarm_ready(partition, Some(&readiness_key));
                }
                return true;
            }
            // Let the existing asynchronous registration settle before trying
            // to send this controller to a different watch page.
            if prewarm.shim_token.is_none() {
                return false;
            }
            true
        } else {
            false
        };
        if !retargeting && self.windows_view_admission_blocked(profile) {
            return false;
        }
        if !control.begin_retarget(now) {
            return false;
        }
        let Some(expiry) = expiry_timer() else {
            return false;
        };
        let activity = PrewarmActivity::new(target, url.clone(), now);

        if retargeting {
            self.broadcast_youtube_prewarm_ready(partition, None);
        }
        if let Some(spare) = self
            .spare
            .as_mut()
            .filter(|spare| spare.partition == partition)
        {
            if let Some(prewarm) = spare
                .view
                .youtube_prewarm
                .as_mut()
                .filter(|prewarm| prewarm.shim_token.is_some())
            {
                if !control.publish(&activity) {
                    return false;
                }
                prewarm.activity = activity;
                prewarm.expiry = expiry;
                let navigation = prewarm.navigation.clone();
                if navigate_prewarm(&spare.view, &navigation, &url) {
                    return true;
                }
                drop(self.take_spare_clearing_youtube_readiness());
                self.collect_pending_windows_cleanup_debts();
                return false;
            }
        }

        drop(self.take_spare_clearing_youtube_readiness());
        self.collect_pending_windows_cleanup_debts();
        if self.windows_view_admission_blocked(profile) {
            return false;
        }
        let bounds = self
            .views
            .iter()
            .filter(|(id, _)| {
                self.partitions.get(id) == Some(&partition)
                    && self.stages.values().any(|stage| stage.wants_visible(**id))
            })
            .find_map(|(_, view)| {
                let bounds = view.view.bounds().ok()?;
                // SAFETY: This live WebView owns the child window on this STA.
                let dpi = unsafe { GetDpiForWindow(view.view.hwnd()) };
                if dpi == 0 {
                    return None;
                }
                let size = bounds.size.to_logical::<f64>(f64::from(dpi) / 96.0);
                (size.width > 0.0 && size.height > 0.0)
                    .then(|| Rect::new(0.0, 0.0, size.width, size.height))
            })
            .unwrap_or(PREWARM_FALLBACK_BOUNDS);
        let id = ItemId::generate();
        let cell = Rc::new(Cell::new(id));
        let navigation = PrewarmNavigation(Rc::new(PrewarmNavigationState {
            url: RefCell::new(url),
            armed: Cell::new(false),
            started: Cell::new(None),
        }));
        let Some(mut view) = self.build_view(
            cell.clone(),
            partition,
            "about:blank",
            bounds,
            EventPermit::inactive(),
            NativeViewPurpose::YouTubePrewarm(navigation.clone()),
        ) else {
            return false;
        };
        if !can_load() || set_muted(&view, true).is_none() {
            drop(view);
            self.collect_pending_windows_cleanup_debts();
            return false;
        }
        // build_view installs the current native blocker and document-start
        // scriptlets before returning this hidden controller.
        let core = view.view.webview();
        let callback = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(
            move |error, token| {
                let token = error.ok().map(|()| token).filter(|token| !token.is_empty());
                super::dispatch::best_effort_with(move |host| {
                    host.complete_youtube_prewarm_registration(id, token, can_load());
                });
                Ok(())
            },
        ));
        // SAFETY: registration and its callback run on the controller's STA.
        if unsafe {
            core.AddScriptToExecuteOnDocumentCreated(
                &HSTRING::from(PREWARM_DOCUMENT_START_SHIM),
                &callback,
            )
        }
        .is_err()
            || !control.publish(&activity)
        {
            drop(view);
            self.collect_pending_windows_cleanup_debts();
            return false;
        }
        view.youtube_prewarm = Some(YouTubePrewarm {
            activity,
            navigation,
            shim_token: None,
            expiry,
            pending_youtube_prewarm_promote: None,
            readiness_partition: Some(partition),
        });
        self.spare = Some(Spare {
            partition,
            view,
            id: cell,
        });
        true
    }

    fn complete_youtube_prewarm_registration(
        &mut self,
        id: ItemId,
        token: Option<String>,
        can_load: bool,
    ) {
        self.evict_expired_youtube_prewarm();
        let Some(spare) = self.spare.as_mut().filter(|spare| spare.id.get() == id) else {
            return;
        };
        let Some(prewarm) = spare.view.youtube_prewarm.as_mut() else {
            return;
        };
        if let Some(token) = token.filter(|_| can_load && !prewarm.activity.expired()) {
            prewarm.shim_token = Some(token);
            let navigation = prewarm.navigation.clone();
            let url = navigation.0.url.borrow().clone();
            if navigate_prewarm(&spare.view, &navigation, &url) {
                return;
            }
        }
        drop(self.take_spare_clearing_youtube_readiness());
        self.collect_pending_windows_cleanup_debts();
    }

    pub(super) fn try_adopt_youtube_prewarm(
        &mut self,
        id: ItemId,
        partition: Partition,
        url: &str,
        bounds: Rect,
        event_token: &Arc<AtomicBool>,
    ) -> Option<ObservedView> {
        self.evict_expired_youtube_prewarm();
        let Some((token, start_seconds)) = self.youtube_prewarm_adoption(partition, url, bounds)
        else {
            // create_view's ordinary spare fallback accepts any same-partition
            // spare. Keep it from reusing a muted, prewarm-registered WebView.
            if self.spare.as_ref().is_some_and(|spare| {
                spare.partition == partition && spare.view.youtube_prewarm.is_some()
            }) {
                drop(self.take_spare_clearing_youtube_readiness());
                self.collect_pending_windows_cleanup_debts();
            }
            return None;
        };
        let Spare {
            mut view, id: cell, ..
        } = self.take_spare_clearing_youtube_readiness()?;
        let prepared = (|| {
            self.transfer_youtube_prewarm_to_tab(&mut view)?;
            let core = view.view.webview();
            // SAFETY: remove the document-start registration from its original STA.
            unsafe { core.RemoveScriptToExecuteOnDocumentCreated(&token) }.ok()?;
            self.collect_pending_windows_cleanup_debts();
            let prewarm = view.youtube_prewarm.as_mut()?;
            if self.windows_view_admission_blocked(partition.profile())
                || !event_token.load(Ordering::Acquire)
                || prewarm.activity.expired()
            {
                return None;
            }
            prewarm.activity.revoked.store(true, Ordering::Release);
            prewarm.pending_youtube_prewarm_promote = Some(start_seconds);
            cell.set(id);
            if !view.event_permit.bind_once(event_token) {
                return None;
            }
            install_promoted_youtube_receiver(
                &mut view,
                partition,
                cell,
                self.native_open_authority.clone(),
            )
            .ok()?;
            Some(())
        })();
        if prepared.is_none() {
            drop(view);
            self.collect_pending_windows_cleanup_debts();
            return None;
        }
        Some(view)
    }

    fn transfer_youtube_prewarm_to_tab(&mut self, view: &mut ObservedView) -> Option<()> {
        let transfer = view
            .native_resource
            .as_mut()
            .ok_or(NativeResourceAdmissionError::AccountingInvariant)
            .and_then(|lease| lease.reclassify(NativeResourceClass::Tab));
        if let Err(error) = transfer {
            if error == NativeResourceAdmissionError::AccountingInvariant {
                self.native_resource_accounting_failed = true;
            }
            eprintln!("engine: rejected YouTube pre-warm resource transfer: {error:?}");
            return None;
        }
        Some(())
    }

    pub(super) fn adopt_youtube_prewarm_into_tab(
        &mut self,
        tab_id: ItemId,
        target_url: &str,
    ) -> bool {
        let Some(adopted_video_id) = parse_youtube_watch_video_id(target_url) else {
            return false;
        };
        self.evict_expired_youtube_prewarm();
        let Some((partition, event_token, old_url, shim_token, start_seconds)) = (|| {
            let old_view = self.views.get(&tab_id)?;
            let event_token = old_view.event_permit.active_token()?;
            let partition = *self.partitions.get(&tab_id)?;
            if matches!(partition, Partition::Ephemeral(_)) {
                return None;
            }
            let old_url = crate::platform::imp::current_url(old_view)
                .filter(|url| is_youtube_web_message_origin(url))?;
            let bounds = logical_view_bounds(old_view).unwrap_or(PREWARM_FALLBACK_BOUNDS);
            let (shim_token, start_seconds) =
                self.youtube_prewarm_adoption(partition, target_url, bounds)?;
            Some((partition, event_token, old_url, shim_token, start_seconds))
        })() else {
            return false;
        };

        if self.windows_view_admission_blocked(partition.profile()) {
            return false;
        }
        let Some(Spare {
            mut view, id: cell, ..
        }) = self.take_spare_clearing_youtube_readiness()
        else {
            return false;
        };
        let Some(epoch) = view.navigation.current_committed() else {
            drop(view);
            self.collect_pending_windows_cleanup_debts();
            return false;
        };
        let core = view.view.webview();
        // SAFETY: remove the registration from its original STA.
        if unsafe { core.RemoveScriptToExecuteOnDocumentCreated(&shim_token) }.is_err() {
            drop(view);
            self.collect_pending_windows_cleanup_debts();
            return false;
        }
        cell.set(tab_id);
        if !view.event_permit.bind_once(&event_token)
            || install_promoted_youtube_receiver(
                &mut view,
                partition,
                cell,
                self.native_open_authority.clone(),
            )
            .is_err()
        {
            drop(view);
            self.collect_pending_windows_cleanup_debts();
            return false;
        }
        let Some(prewarm) = view.youtube_prewarm.as_mut() else {
            drop(view);
            self.collect_pending_windows_cleanup_debts();
            return false;
        };
        if prewarm.activity.expired()
            || !event_token.load(Ordering::Acquire)
            || view.navigation.current_committed() != Some(epoch)
        {
            drop(view);
            self.collect_pending_windows_cleanup_debts();
            return false;
        }
        prewarm.activity.revoked.store(true, Ordering::Release);
        prewarm.pending_youtube_prewarm_promote = Some(start_seconds);
        view.prewarm_back_url = Some((epoch, adopted_video_id, old_url));

        if self.windows_view_admission_blocked(partition.profile()) {
            drop(view);
            self.collect_pending_windows_cleanup_debts();
            return false;
        }
        for stage in self.stages.values() {
            if stage.contains_item(tab_id) || stage.has_view(tab_id) {
                stage.remove_view(tab_id);
            }
        }
        drop(self.views.remove(&tab_id));
        self.collect_pending_windows_cleanup_debts();
        if self.transfer_youtube_prewarm_to_tab(&mut view).is_none()
            || self.windows_view_admission_blocked(partition.profile())
        {
            drop(view);
            self.collect_pending_windows_cleanup_debts();
            self.close(tab_id);
            return false;
        }
        let permit = view.event_permit.clone();
        let navigation = view.navigation.clone();
        self.views.insert(tab_id, view);
        if !self.replace_view_in_stages(tab_id) || !event_token.load(Ordering::Acquire) {
            self.close(tab_id);
            return false;
        }
        queue_navigation_commit(tab_id, &permit, &navigation, epoch);
        queue_navigation_completion(tab_id, &permit, &navigation, epoch);
        true
    }

    fn youtube_prewarm_adoption(
        &self,
        partition: Partition,
        url: &str,
        bounds: Rect,
    ) -> Option<(HSTRING, Option<u64>)> {
        if !self.youtube_protection_active(partition.profile()) {
            return None;
        }
        let target = parse_youtube_watch_adoption_target(url)?;
        let spare = self
            .spare
            .as_ref()
            .filter(|spare| spare.partition == partition)?;
        let view = &spare.view;
        let prewarm = view.youtube_prewarm.as_ref()?;
        let token = prewarm.shim_token.as_ref()?;
        let epoch = view.navigation.current_committed()?;
        let canonical_url = &prewarm.activity.canonical_url;
        if prewarm.activity.expired()
            || prewarm.activity.readiness_key != target.readiness_key()
            || *canonical_url != target.canonical_url()
            || prewarm.navigation.0.started.get().is_none()
            || !view
                .navigation
                .matches_committed_snapshot(epoch, canonical_url)
            || crate::platform::imp::current_url(view).as_deref() != Some(canonical_url.as_str())
        {
            return None;
        }
        view.set_bounds(to_wry(bounds)).ok()?;
        Some((HSTRING::from(token), target.start_seconds))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coalesces_pending_intents_and_rearms_after_take() {
        let control = PrewarmControl::default();
        let navigation = NavigationEpochTracker::new();
        let epoch = navigation.begin("https://www.youtube.com/").unwrap();
        let profile = ProfileId::generate();
        let tab = ItemId::generate();
        let token = Arc::new(AtomicBool::new(true));
        let intent = |video_id: &str, tab| PendingPrewarmIntent {
            profile,
            target: parse_youtube_watch_adoption_target(
                &canonical_youtube_watch_url(video_id).unwrap(),
            )
            .unwrap(),
            tab,
            epoch,
            token: token.clone(),
            navigation: navigation.clone(),
        };
        let latest_tab = ItemId::generate();

        assert!(control.queue_intent(intent("Y_I_NOHVwzI", tab)));
        assert!(!control.queue_intent(intent("Y_I_NOHVwzI", tab)));
        assert!(!control.queue_intent(intent("abcdefghijk", latest_tab)));
        let latest = control.take_pending_intent().unwrap();
        assert_eq!(latest.target.video_id, "abcdefghijk");
        assert_eq!(latest.tab, latest_tab);
        assert!(control.queue_intent(intent("Y_I_NOHVwzI", tab)));

        control.set_enabled(false);
        assert!(!control.queue_intent(intent("abcdefghijk", latest_tab)));
        assert!(control.0.lock().unwrap().pending_intent.is_none());
        control.set_enabled(true);
        assert!(control.queue_intent(intent("Y_I_NOHVwzI", tab)));
        assert_eq!(control.take_pending_intent().unwrap().tab, tab);
    }

    #[test]
    fn status_counts_adoption_outcomes() {
        let control = PrewarmControl::default();
        let initial = control.status();
        assert_eq!(initial["adopted_new_tab_count"], 0);
        assert_eq!(initial["adopted_in_tab_count"], 0);
        assert_eq!(initial["adopt_fallback_count"], 0);

        control.record_new_tab_adoption();
        control.record_in_tab_adoption();
        control.record_in_tab_adoption();
        control.record_adopt_fallback();
        control.record_adopt_fallback();
        control.record_adopt_fallback();

        let status = control.status();
        assert_eq!(status["adopted_new_tab_count"], 1);
        assert_eq!(status["adopted_in_tab_count"], 2);
        assert_eq!(status["adopt_fallback_count"], 3);
    }

    #[test]
    fn preserves_watch_start_time_when_adopting() {
        for (query, seconds) in [("90", 90), ("90s", 90), ("1m30s", 90), ("1h2m3s", 3723)] {
            let url = format!("https://www.youtube.com/watch?v=Y_I_NOHVwzI&t={query}");
            assert_eq!(
                parse_youtube_watch_adoption_target(&url)
                    .unwrap()
                    .start_seconds,
                Some(seconds)
            );
        }
    }

    #[test]
    fn preserves_mix_and_radio_context_when_adopting() {
        let canonical = "https://www.youtube.com/watch?v=Y_I_NOHVwzI&list=RDY_I_NOHVwzI&start_radio=1&rv=ABCDEFGHIJK";
        let target =
            parse_youtube_watch_adoption_target(&format!("{canonical}&t=90s&pp=eAFgAQ")).unwrap();
        let expected = |url| {
            super::super::navigation::maybe_append_youtube_cold_pp(
                url,
                super::super::navigation::youtube_pp_eafg_enabled(),
            )
        };
        assert_eq!(target.canonical_url(), expected(canonical));
        assert_eq!(target.readiness_key(), "Y_I_NOHVwzI|RDY_I_NOHVwzI");
        assert_eq!(target.start_seconds, Some(90));

        let radio = "https://www.youtube.com/watch?v=Y_I_NOHVwzI&start_radio=1";
        let target = parse_youtube_watch_adoption_target(radio).unwrap();
        assert_eq!(target.canonical_url(), expected(radio));
        assert_eq!(target.readiness_key(), "Y_I_NOHVwzI");
    }

    #[test]
    fn rejects_playlist_context_when_adopting() {
        for query in [
            "list=PL123",
            "index=2",
            "list=&list=PL123",
            "list=RD1",
            "list=RD12%7C",
            "list=RD12&index=1",
            "list=PL123&start_radio=1",
            "start_radio=0",
            "rv=short",
        ] {
            let url = format!("https://www.youtube.com/watch?v=Y_I_NOHVwzI&{query}");
            assert_eq!(parse_youtube_watch_adoption_target(&url), None);
        }
    }

    #[test]
    fn promotion_passes_the_optional_start_time() {
        assert!(promote_script(Some(90)).contains("__zeusPrewarmPromote?.(90)"));
        assert!(promote_script(None).contains("__zeusPrewarmPromote?.()"));
    }

    #[test]
    fn parses_only_unambiguous_youtube_watch_targets() {
        assert_eq!(
            parse_youtube_watch_video_id("https://www.youtube.com/watch?v=Y_I_NOHVwzI&t=10s")
                .as_deref(),
            Some("Y_I_NOHVwzI")
        );
        for url in [
            "https://example.com/watch?v=Y_I_NOHVwzI",
            "https://www.youtube.com.example.com/watch?v=Y_I_NOHVwzI",
            "http://www.youtube.com/watch?v=Y_I_NOHVwzI",
            "https://www.youtube.com/watch?v=short",
            "https://www.youtube.com/watch?v=Y.I.NOHVwzI",
            "https://www.youtube.com/embed/Y_I_NOHVwzI",
            "https://www.youtube.com/iframe_api?v=Y_I_NOHVwzI",
            "https://www.youtube.com/watch?v=Y_I_NOHVwzI&v=ABCDEFGHIJK",
        ] {
            assert_eq!(parse_youtube_watch_video_id(url), None, "{url}");
        }
        assert_eq!(
            canonical_youtube_watch_url("Y_I_NOHVwzI").as_deref(),
            Some("https://www.youtube.com/watch?v=Y_I_NOHVwzI")
        );
        assert_eq!(canonical_youtube_watch_url("short"), None);
    }

    #[test]
    fn shim_restores_visibility_and_releases_held_video() {
        for marker in [
            "window !== window.top",
            "visibilityState",
            "hidden",
            "const held = new WeakSet()",
            "const heldRefs = new Set()",
            "const seekingGuard = new WeakSet()",
            "held.has(video)",
            "held.add(video)",
            "buffered.end(0) >= 1.5",
            "unwatch(video)",
            "!video.seeking && video.currentTime > 0.25",
            "currentTime = 0",
            "__zeusPrewarmPromote = (startSeconds)",
            "Number.isFinite(startSeconds) && startSeconds > 0",
            "video.currentTime = startSeconds",
            "tryPlay(video, false)",
            "yt-player-volume",
            "player.unMute?.()",
            "AbortError",
            "playVideo",
            "[zeus-prewarm] play rejected",
        ] {
            assert!(PREWARM_DOCUMENT_START_SHIM.contains(marker), "{marker}");
        }
        assert!(!PREWARM_DOCUMENT_START_SHIM.contains("video.muted"));
        assert_eq!(
            PREWARM_DOCUMENT_START_SHIM
                .matches("currentTime = 0")
                .count(),
            1
        );
    }

    #[test]
    fn shim_removes_metadata_seek_on_navigation_start() {
        assert!(PREWARM_DOCUMENT_START_SHIM.contains(concat!(
            "document.addEventListener('yt-navigate-start', () => {\n",
            "                    document.removeEventListener('loadedmetadata', seekOnMetadata, true);\n",
            "                }, { once: true });",
        )));
        assert!(PREWARM_DOCUMENT_START_SHIM.contains(
            "if (promotedId && new URLSearchParams(location.search).get('v') !== promotedId) return;"
        ));
    }

    #[test]
    fn retarget_cooldown_applies_across_requests() {
        let control = PrewarmControl::default();
        let now = Instant::now();
        assert_eq!(PREWARM_RETARGET_COOLDOWN, Duration::from_millis(1500));
        assert!(control.begin_retarget(now));
        assert!(!control.begin_retarget(now + Duration::from_millis(1499)));
        assert!(control.begin_retarget(now + PREWARM_RETARGET_COOLDOWN));
        assert!(!control.begin_retarget(now + PREWARM_RETARGET_COOLDOWN));
    }

    #[test]
    fn fallback_bounds_have_a_nonzero_viewport() {
        assert_eq!(PREWARM_FALLBACK_BOUNDS, Rect::new(0.0, 0.0, 1280.0, 720.0));
    }

    #[test]
    fn idle_ttl_is_thirty_seconds() {
        assert_eq!(PREWARM_IDLE_TTL, Duration::from_secs(30));
    }

    #[test]
    fn inactive_navigation_grant_admits_only_the_requested_url_once() {
        let url = canonical_youtube_watch_url("Y_I_NOHVwzI").unwrap();
        let navigation = PrewarmNavigation(Rc::new(PrewarmNavigationState {
            url: RefCell::new(url.clone()),
            armed: Cell::new(false),
            started: Cell::new(None),
        }));
        assert!(!navigation.admit_once(&url));
        navigation.0.armed.set(true);
        assert!(!navigation.admit_once("https://example.com/"));
        assert!(navigation.admit_once(&url));
        assert!(!navigation.admit_once(&url));

        let next = canonical_youtube_watch_url("ABCDEFGHIJK").unwrap();
        navigation
            .0
            .started
            .set(Some(wry::NavigationId::from_raw(1)));
        navigation.reset(&next);
        assert!(navigation.0.started.get().is_none());
        assert!(!navigation.admit_once(&url));
        assert!(navigation.admit_once(&next));
        assert!(!navigation.admit_once(&next));
    }
}
