use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use webview2_com::AddScriptToExecuteOnDocumentCreatedCompletedHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_8;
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
    const paused = new Set();
    const muted = new Set();
    const events = ['loadstart', 'loadeddata', 'canplay', 'timeupdate'];
    const hold = (event) => {
        const video = event.target;
        if (!prewarmActive || !(video instanceof HTMLVideoElement)) return;
        if (!video.muted) {
            muted.add(video);
            video.muted = true;
        }
        if (video.readyState >= 3 || (video.buffered && video.buffered.length > 0)) {
            paused.add(video);
            video.pause();
            if (video.currentTime !== 0) video.currentTime = 0;
        }
    };
    for (const type of events) document.addEventListener(type, hold, true);

    window.__zeusPrewarmPromote = () => {
        prewarmActive = false;
        for (const type of events) document.removeEventListener(type, hold, true);
        Object.defineProperty(prototype, 'visibilityState', visibility);
        Object.defineProperty(prototype, 'hidden', hidden);
        delete window.__zeusPrewarmPromote;
        for (const video of muted) video.muted = false;
        for (const video of paused) {
            if (!video.isConnected) continue;
            if (video.paused && video.currentTime <= 1) video.play().catch(() => {});
        }
        muted.clear();
        paused.clear();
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
    url: String,
    armed: Cell<bool>,
    started: Cell<Option<wry::NavigationId>>,
    finished: Cell<bool>,
}

impl PrewarmNavigation {
    pub(super) fn admit_once(&self, target: &str) -> bool {
        target == self.0.url && self.0.armed.replace(false)
    }

    pub(super) fn observe(&self, event: &wry::NavigationEvent) {
        use wry::NavigationEventPhase;
        if event.phase == NavigationEventPhase::Started && event.url == self.0.url {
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
}

struct PrewarmActivity {
    video_id: String,
    created_at: Instant,
    last_touched: Mutex<Instant>,
    revoked: AtomicBool,
}

impl PrewarmActivity {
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

/// Metadata lives on the existing warm controller so profile erasure, policy
/// replacement, pressure release, and renderer retirement own it as a spare.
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
        let Some(expiry) = expiry_timer() else {
            return false;
        };
        if let Some(prewarm) = self.spare.as_mut().and_then(|spare| {
            (spare.partition == partition)
                .then_some(spare.view.youtube_prewarm.as_mut())
                .flatten()
        }) {
            if prewarm.activity.video_id == video_id && !prewarm.activity.expired() {
                *prewarm
                    .activity
                    .last_touched
                    .lock()
                    .unwrap_or_else(|error| error.into_inner()) = now;
                prewarm.expiry = expiry;
                return true;
            }
        }

        self.spare = None;
        let id = ItemId::generate();
        let cell = Rc::new(Cell::new(id));
        let navigation = PrewarmNavigation(Rc::new(PrewarmNavigationState {
            url,
            armed: Cell::new(false),
            started: Cell::new(None),
            finished: Cell::new(false),
        }));
        let Some(mut view) = self.build_view(
            cell.clone(),
            partition,
            "about:blank",
            Rect::default(),
            EventPermit::inactive(),
            NativeViewPurpose::YouTubePrewarm(navigation.clone()),
        ) else {
            return false;
        };
        if !can_load() || set_muted(&view, true).is_none() {
            return false;
        }
        // build_view installs the current native blocker and document-start
        // scriptlets before returning this hidden controller.
        let core = view.view.webview();
        let activity = Arc::new(PrewarmActivity {
            video_id: video_id.to_owned(),
            created_at: now,
            last_touched: Mutex::new(now),
            revoked: AtomicBool::new(false),
        });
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
        let url = &prewarm.navigation.0.url;
        if let Some(token) = token.filter(|_| can_load && !prewarm.activity.expired()) {
            if let Some(epoch) = spare.view.navigation.begin(url) {
                prewarm.shim_token = Some(token);
                prewarm.navigation.0.armed.set(true);
                if spare.view.view.load_url(url).is_ok() {
                    return;
                }
                spare.view.navigation.fail_synchronous(epoch);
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
        let target = &prewarm.navigation.0.url;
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
            "currentTime = 0",
            "__zeusPrewarmPromote",
        ] {
            assert!(PREWARM_DOCUMENT_START_SHIM.contains(marker), "{marker}");
        }
    }

    #[test]
    fn idle_ttl_is_thirty_seconds() {
        assert_eq!(PREWARM_IDLE_TTL, Duration::from_secs(30));
    }

    #[test]
    fn inactive_navigation_grant_admits_only_the_requested_url_once() {
        let url = canonical_youtube_watch_url("Y_I_NOHVwzI").unwrap();
        let navigation = PrewarmNavigation(Rc::new(PrewarmNavigationState {
            url: url.clone(),
            armed: Cell::new(false),
            started: Cell::new(None),
            finished: Cell::new(false),
        }));
        assert!(!navigation.admit_once(&url));
        navigation.0.armed.set(true);
        assert!(!navigation.admit_once("https://example.com/"));
        assert!(navigation.admit_once(&url));
        assert!(!navigation.admit_once(&url));
    }
}
