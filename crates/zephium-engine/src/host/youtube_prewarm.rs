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

use super::construction::{to_wry, NativeViewPurpose};
use super::permits::EventPermit;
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
    const muted = new Set();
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
        if ((event.type === 'loadstart' || event.type === 'play') && !video.muted) {
            muted.add(video);
            video.muted = true;
        }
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

    window.__zeusPrewarmPromote = (startSeconds) => {
        prewarmActive = false;
        for (const type of mediaEvents) document.removeEventListener(type, onMedia, true);
        for (const video of watched) unwatch(video);
        Object.defineProperty(prototype, 'visibilityState', visibility);
        Object.defineProperty(prototype, 'hidden', hidden);
        delete window.__zeusPrewarmPromote;
        for (const video of muted) video.muted = false;
        for (const video of heldRefs) {
            if (!video.isConnected) continue;
            if (typeof startSeconds === "number" && Number.isFinite(startSeconds) && startSeconds > 0) {
                video.currentTime = startSeconds;
            }
            if (video.paused) video.play().catch((error) => {
                if (error?.name === 'NotAllowedError') {
                    video.muted = true;
                    video.play().catch(() => {});
                }
            });
        }
        muted.clear();
        heldRefs.clear();
    };
})();
"#;
pub(crate) const PREWARM_PROMOTE_SCRIPT: &str = "try { window.__zeusPrewarmPromote?.(); } catch {}";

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

/// The native spare has no shell event permit. Admit exactly one explicit
/// watch navigation through the ordinary top-level blocker and focus checks.
#[derive(Clone)]
pub(super) struct PrewarmNavigation(Rc<PrewarmNavigationState>);

struct PrewarmNavigationState {
    url: RefCell<String>,
    armed: Cell<bool>,
    started: Cell<Option<wry::NavigationId>>,
    finished: Cell<bool>,
}

impl PrewarmNavigation {
    fn reset(&self, url: &str) {
        url.clone_into(&mut self.0.url.borrow_mut());
        self.0.armed.set(true);
        self.0.started.set(None);
        self.0.finished.set(false);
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
            self.0.finished.set(false);
        } else if self.0.started.get() == Some(event.id) {
            match event.phase {
                NavigationEventPhase::Finished => self.0.finished.set(true),
                NavigationEventPhase::Cancelled | NavigationEventPhase::Failed => {
                    self.0.finished.set(false);
                }
                _ => {}
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct PrewarmControl(Mutex<PrewarmControlState>);

#[derive(Default)]
struct PrewarmControlState {
    disabled: bool,
    activity: Weak<PrewarmActivity>,
    last_retarget_at: Option<Instant>,
}

struct PrewarmActivity {
    video_id: String,
    created_at: Instant,
    last_touched: Mutex<Instant>,
    revoked: AtomicBool,
}

impl PrewarmActivity {
    fn new(video_id: &str, now: Instant) -> Arc<Self> {
        Arc::new(Self {
            video_id: video_id.to_owned(),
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

    pub(crate) fn status(&self) -> serde_json::Value {
        let state = self.0.lock().unwrap_or_else(|error| error.into_inner());
        let activity = state
            .activity
            .upgrade()
            .filter(|activity| !activity.expired());
        serde_json::json!({
            "enabled": !state.disabled,
            "active": activity.is_some(),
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
    navigation.reset(url);
    let Some(epoch) = view.navigation.begin(url) else {
        return false;
    };
    if view.load_url(url).is_ok() {
        return true;
    }
    view.navigation.fail_synchronous(epoch);
    false
}

impl EngineHost {
    pub(crate) fn evict_expired_youtube_prewarm(&mut self) {
        if self.spare.as_ref().is_some_and(|spare| {
            spare.view.youtube_prewarm.as_ref().is_some_and(|prewarm| {
                prewarm.activity.expired()
                    || self.memory_pressure != MemoryPressure::Normal
                    || self.erasure_tombstones.contains(&spare.partition.profile())
            })
        }) {
            self.spare = None;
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
                    || parse_youtube_watch_video_id(url).as_deref()
                        != Some(prewarm.activity.video_id.as_str())
            })
        }) {
            self.spare = None;
            self.collect_pending_windows_cleanup_debts();
        }
    }

    pub(crate) fn zeus_prewarm_youtube(
        &mut self,
        profile: ProfileId,
        video_id: &str,
        control: &PrewarmControl,
        can_load: impl Fn() -> bool + 'static,
    ) -> bool {
        self.evict_expired_youtube_prewarm();
        let Some(url) = canonical_youtube_watch_url(video_id) else {
            return false;
        };
        if !control.enabled()
            || !can_load()
            || self.memory_pressure != MemoryPressure::Normal
            || self.erasure_tombstones.contains(&profile)
            || !self.has_live_profile_view(profile)
            || self.applied_content_policy(profile).is_none()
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
        if let Some(prewarm) = self.spare.as_mut().and_then(|spare| {
            (spare.partition == partition)
                .then_some(spare.view.youtube_prewarm.as_mut())
                .flatten()
        }) {
            if prewarm.activity.video_id == video_id && !prewarm.activity.expired() {
                let Some(expiry) = expiry_timer() else {
                    return false;
                };
                *prewarm
                    .activity
                    .last_touched
                    .lock()
                    .unwrap_or_else(|error| error.into_inner()) = now;
                prewarm.expiry = expiry;
                return true;
            }
            // Let the existing asynchronous registration settle before trying
            // to send this controller to a different watch page.
            if prewarm.shim_token.is_none() {
                return false;
            }
        }
        if !control.begin_retarget(now) {
            return false;
        }
        let Some(expiry) = expiry_timer() else {
            return false;
        };
        let activity = PrewarmActivity::new(video_id, now);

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
                self.spare = None;
                self.collect_pending_windows_cleanup_debts();
                return false;
            }
        }

        drop(self.spare.take());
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
            finished: Cell::new(false),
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
        self.spare = None;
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
        self.evict_mismatched_youtube_prewarm(Some(partition), url);
        let Spare {
            mut view, id: cell, ..
        } = self
            .spare
            .take_if(|spare| spare.view.youtube_prewarm.is_some())?;
        let prewarm = view.youtube_prewarm.take()?;
        let token = prewarm.shim_token?;
        let epoch = view.navigation.current_committed()?;
        let target = &*prewarm.navigation.0.url.borrow();
        if prewarm.activity.expired()
            || !prewarm.navigation.0.finished.get()
            || !view.navigation.matches_committed_snapshot(epoch, target)
            || crate::platform::imp::current_url(&view).as_ref() != Some(target)
            || view.set_bounds(to_wry(bounds)).is_err()
        {
            return None;
        }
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
        let core = view.view.webview();
        // SAFETY: remove the document-start registration from its original STA.
        unsafe { core.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(token)) }.ok()?;
        view.evaluate_script(PREWARM_PROMOTE_SCRIPT).ok()?;
        set_muted(&view, false)?;
        self.collect_pending_windows_cleanup_debts();
        if self.windows_view_admission_blocked(partition.profile())
            || !event_token.load(Ordering::Acquire)
            || prewarm.activity.expired()
        {
            return None;
        }
        cell.set(id);
        view.event_permit.bind_once(event_token).then_some(view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            "error?.name === 'NotAllowedError'",
            "video.muted = true;\n                    video.play().catch(() => {})",
        ] {
            assert!(PREWARM_DOCUMENT_START_SHIM.contains(marker), "{marker}");
        }
        assert_eq!(
            PREWARM_DOCUMENT_START_SHIM
                .matches("currentTime = 0")
                .count(),
            1
        );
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
            finished: Cell::new(false),
        }));
        assert!(!navigation.admit_once(&url));
        navigation.0.armed.set(true);
        assert!(!navigation.admit_once("https://example.com/"));
        assert!(navigation.admit_once(&url));
        assert!(!navigation.admit_once(&url));

        let next = canonical_youtube_watch_url("ABCDEFGHIJK").unwrap();
        navigation.0.finished.set(true);
        navigation.reset(&next);
        assert!(!navigation.0.finished.get());
        assert!(!navigation.admit_once(&url));
        assert!(navigation.admit_once(&next));
        assert!(!navigation.admit_once(&next));
    }
}
