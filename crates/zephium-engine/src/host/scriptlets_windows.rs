//! Each profile's scriptlet program on Windows: a script WebView2 runs as
//! each document of a view is created, kept in memory only. A view gets it
//! before its first navigation; a change of program or paused sites replaces
//! it on every view of the profile.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use webview2_com::AddScriptToExecuteOnDocumentCreatedCompletedHandler;
use windows_core::HSTRING;
use wry::WebViewExtWindows;
use zephium_core::blocker::ContentPolicyGeneration;
use zephium_core::ids::{ItemId, ProfileId};
use zephium_core::ports::engine::BlockerSiteCompletion;

use super::dispatch::with_scriptlets;
use super::EngineHost;

/// How long a policy's settlement, a site change or a view's first
/// navigation waits for its views to take the new program.
const READY_WITHIN: Duration = Duration::from_secs(2);

#[cfg(feature = "zeus-qa-trace")]
#[derive(Clone, Copy)]
enum InstallPhase {
    BeforeLoad,
    Refresh,
}

#[cfg(feature = "zeus-qa-trace")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InstallResult {
    Ok,
    NoSource,
    Reused,
    Pending,
    DispatchError,
    CallbackError,
    Timeout,
    TimerUnavailable,
    Superseded,
    CleanupPending,
}

#[cfg(feature = "zeus-qa-trace")]
#[derive(Clone, Copy)]
struct InstallTrace {
    phase: InstallPhase,
    generation: u64,
    started: Instant,
}

#[cfg(feature = "zeus-qa-trace")]
impl InstallTrace {
    fn write(
        self,
        mut out: impl std::io::Write,
        result: InstallResult,
        elapsed_ms: u128,
    ) -> std::io::Result<()> {
        let phase = match self.phase {
            InstallPhase::BeforeLoad => "before_load",
            InstallPhase::Refresh => "refresh",
        };
        // Use fixed registration states. Script source and registration IDs
        // can contain private information and are never used as previews.
        let previews = match result {
            InstallResult::Ok => Some(("pending", "registered")),
            InstallResult::Reused => Some(("registered", "registered")),
            InstallResult::Pending => Some(("pending", "pending")),
            _ => None,
        };
        let result = match result {
            InstallResult::Ok => "ok",
            InstallResult::NoSource => "no_source",
            InstallResult::Reused => "reused",
            InstallResult::Pending => "pending",
            InstallResult::DispatchError => "dispatch_error",
            InstallResult::CallbackError => "callback_error",
            InstallResult::Timeout => "timeout",
            InstallResult::TimerUnavailable => "timer_unavailable",
            InstallResult::Superseded => "superseded",
            InstallResult::CleanupPending => "cleanup_pending",
        };
        let generation = self.generation;
        write!(
            out,
            "zeus: blocker phase={phase} generation={generation} scriptlet_install={result} elapsed_ms={elapsed_ms}"
        )?;
        if let Some((before, after)) = previews {
            write!(
                out,
                " target=document_start_scriptlets op=register caller={phase} before_preview={before} after_preview={after}"
            )?;
        }
        writeln!(out)
    }

    fn record(self, result: InstallResult) {
        let _ = self.write(
            std::io::stderr().lock(),
            result,
            self.started.elapsed().as_millis(),
        );
    }
}

#[cfg(feature = "zeus-qa-trace")]
fn unchanged_install(slot: Option<&Installed>) -> InstallResult {
    match slot {
        None => InstallResult::NoSource,
        Some(slot) if slot.id.is_none() => InstallResult::Pending,
        Some(_) => InstallResult::Reused,
    }
}

#[derive(Default)]
pub(super) struct Scriptlets {
    adds: u64,
    #[cfg(any(test, not(feature = "zeus-qa-trace")))]
    cached_sources: HashMap<ProfileId, CachedScriptletProgram>,
    #[cfg(feature = "zeus-qa-trace")]
    override_expiries: HashMap<ProfileId, crate::platform::imp::ContentPolicyTimeout>,
    waits: HashMap<ProfileId, Wait>,
    scriptlet_degraded: HashSet<ProfileId>,
}

#[cfg(any(test, not(feature = "zeus-qa-trace")))]
#[derive(PartialEq, Eq)]
struct CacheKey {
    generation: u64,
    paused_sites_digest: [u8; 32],
    qa_override_digest: [u8; 32],
}

type CompiledProgram = ([u8; 32], HSTRING);

#[cfg(feature = "zeus-qa-trace")]
fn annotate_scriptlet_source_for_qa(source: &str, digest: &[u8; 32]) -> String {
    if source.contains("//# sourceURL=") {
        return source.to_owned();
    }
    let [a, b, c, d, ..] = *digest;
    format!(
        "{source}\n//# sourceURL=zeus-scriptlet://scriptlets/profile-program-{a:02x}{b:02x}{c:02x}{d:02x}.js"
    )
}

#[cfg(any(test, not(feature = "zeus-qa-trace")))]
struct CachedScriptletProgram {
    key: CacheKey,
    program: Option<CompiledProgram>,
}

#[cfg(any(test, not(feature = "zeus-qa-trace")))]
impl CachedScriptletProgram {
    fn new(key: CacheKey, source: Option<String>) -> Self {
        Self {
            key,
            program: source.map(|source| (digest(&source), HSTRING::from(source))),
        }
    }
}

/// A policy's settlement and site changes waiting for the profile's views to
/// take the program that knows them, so the page reload that follows runs it.
#[derive(Default)]
struct Wait {
    adds: Vec<u64>,
    generation: Option<ContentPolicyGeneration>,
    sites: Vec<BlockerSiteCompletion>,
    #[cfg(feature = "zeus-qa-trace")]
    qa: Vec<QaWait>,
    timeout: Option<crate::platform::imp::ContentPolicyTimeout>,
}

#[cfg(feature = "zeus-qa-trace")]
type QaWait = (Option<[u8; 32]>, Box<dyn FnOnce(bool) + Send>);

/// The script one view runs.
#[derive(Default)]
pub(super) struct ViewScriptlet(Rc<RefCell<RegistrationState>>);

#[derive(Default)]
struct RegistrationState {
    installed: Option<Installed>,
    retired_adds: Vec<u64>,
    pending_removals: Vec<(String, u64)>,
    #[cfg(feature = "zeus-qa-trace")]
    diagnostics: RemovalDiagnostics,
}

#[cfg(feature = "zeus-qa-trace")]
#[derive(Default)]
struct RemovalDiagnostics {
    last_removal_error: Option<RemovalError>,
    stale_registration_detected: bool,
}

#[cfg(feature = "zeus-qa-trace")]
struct RemovalError {
    hresult: i32,
    message: String,
    generation: u64,
}

struct Installed {
    digest: [u8; 32],
    add: u64,
    /// None until WebView2 confirms the add.
    id: Option<String>,
}

impl Scriptlets {
    #[cfg(any(test, not(feature = "zeus-qa-trace")))]
    fn cached_program(
        &self,
        profile: ProfileId,
        key: &CacheKey,
    ) -> Option<&Option<CompiledProgram>> {
        self.cached_sources
            .get(&profile)
            .filter(|cached| cached.key == *key)
            .map(|cached| &cached.program)
    }

    fn mark_wait_timed_out(&mut self, profile: ProfileId) {
        if self
            .waits
            .get(&profile)
            .is_some_and(|wait| !wait.adds.is_empty())
        {
            self.scriptlet_degraded.insert(profile);
            eprintln!(
                "engine: scriptlet registration timed out; profile marked degraded until completion"
            );
        }
    }

    fn finish_sync(&mut self, profile: ProfileId, ready: bool) {
        if ready {
            self.scriptlet_degraded.remove(&profile);
        }
    }

    pub(super) fn forget(&mut self, profile: ProfileId) {
        self.scriptlet_degraded.remove(&profile);
        #[cfg(any(test, not(feature = "zeus-qa-trace")))]
        self.cached_sources.remove(&profile);
        #[cfg(feature = "zeus-qa-trace")]
        self.override_expiries.remove(&profile);
        self.waits.remove(&profile);
    }
}

fn digest(source: &str) -> [u8; 32] {
    Sha256::digest(source.as_bytes()).into()
}

#[cfg(any(test, not(feature = "zeus-qa-trace")))]
fn digest_names(present: bool, names: impl IntoIterator<Item = impl AsRef<str>>) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update([u8::from(present)]);
    for name in names {
        let bytes = name.as_ref().as_bytes();
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    }
    hash.finalize().into()
}

impl RegistrationState {
    fn retire(&mut self, generation: u64) {
        if let Some(installed) = self.installed.take() {
            match installed.id {
                Some(id) => self.pending_removals.push((id, generation)),
                None => self.retired_adds.push(installed.add),
            }
        }
    }

    fn settle(&mut self, add: u64, id: Option<String>, generation: u64) {
        self.retired_adds.retain(|pending| *pending != add);
        if let Some(current) = self.installed.as_mut().filter(|slot| slot.add == add) {
            if current.id.is_none() {
                match id {
                    Some(id) => current.id = Some(id),
                    None => self.installed = None,
                }
                return;
            }
        }
        if let Some(id) = id {
            #[cfg(feature = "zeus-qa-trace")]
            {
                self.diagnostics.stale_registration_detected = true;
            }
            // A repeated completion can report the active ID again. It still
            // refers to the same registration and must not be unregistered.
            if !self
                .installed
                .as_ref()
                .is_some_and(|slot| slot.id.as_ref() == Some(&id))
                && !self
                    .pending_removals
                    .iter()
                    .any(|(pending, _)| pending == &id)
            {
                self.pending_removals.push((id, generation));
            }
        }
    }

    fn retry_removals(&mut self, mut remove: impl FnMut(&str) -> Result<(), (i32, String)>) {
        self.pending_removals
            .retain(|(id, _generation)| match remove(id) {
                Ok(()) => false,
                Err((_hresult, _message)) => {
                    #[cfg(feature = "zeus-qa-trace")]
                    {
                        self.diagnostics.stale_registration_detected = true;
                        self.diagnostics.last_removal_error = Some(RemovalError {
                            hresult: _hresult,
                            message: _message,
                            generation: *_generation,
                        });
                    }
                    true
                }
            });
    }

    fn cleanup_pending(&self) -> bool {
        !self.pending_removals.is_empty() || !self.retired_adds.is_empty()
    }

    fn ready(&self, wanted: Option<[u8; 32]>) -> bool {
        !self.cleanup_pending()
            && match self.installed.as_ref() {
                Some(slot) => slot.id.is_some() && Some(slot.digest) == wanted,
                None => wanted.is_none(),
            }
    }

    #[cfg(feature = "zeus-qa-trace")]
    fn trace_cleanup(&self, trace: InstallTrace) {
        if self.cleanup_pending() || self.diagnostics.stale_registration_detected {
            let state = serde_json::json!({
                "pending_removal_count": self.pending_removals.len(),
                "last_removal_error": self.diagnostics.last_removal_error.as_ref().map(|error| serde_json::json!({
                    "hresult": error.hresult,
                    "message": error.message,
                    "generation": error.generation,
                })),
                "stale_registration_detected": self.diagnostics.stale_registration_detected,
            });
            let _ = std::io::Write::write_fmt(
                &mut std::io::stderr().lock(),
                format_args!(
                    "zeus: scriptlet_registration generation={} {state}\n",
                    trace.generation
                ),
            );
        }
    }
}

/// Handles the window messages that deliver WebView2's completions, waiting
/// for one at most until `deadline`.
fn pump_until(deadline: Instant) {
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, MsgWaitForMultipleObjectsEx, PeekMessageW, TranslateMessage, MSG,
        MWMO_INPUTAVAILABLE, PM_REMOVE, QS_ALLINPUT,
    };
    let mut message = MSG::default();
    // SAFETY: plain message handling on the view's own STA.
    unsafe {
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        let left = deadline.saturating_duration_since(Instant::now());
        let wait = u32::try_from(left.as_millis()).unwrap_or(u32::MAX).min(20);
        MsgWaitForMultipleObjectsEx(None, wait, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
    }
}

fn remove(view: &wry::WebView, id: &str) -> Result<(), (i32, String)> {
    remove_from_core(&view.webview(), id)
}

fn remove_from_core(
    core: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2,
    id: &str,
) -> Result<(), (i32, String)> {
    // SAFETY: the view's core stays on its creating STA, where this runs.
    unsafe { core.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(id)) }.map_err(|error| {
        // COM error text may embed page data or registration identifiers.
        (
            error.code().0,
            "WebView2 scriptlet registration removal failed".to_owned(),
        )
    })
}

impl EngineHost {
    fn scriptlet_generation(&self, profile: ProfileId) -> u64 {
        self.content_policies
            .get(&profile)
            .and_then(|policy| policy.applied.as_ref())
            .map_or(0, |policy| policy.generation.get())
    }

    #[cfg(not(feature = "zeus-qa-trace"))]
    fn compiled_scriptlet_program(&mut self, profile: ProfileId) -> Option<CompiledProgram> {
        let sites = self.blocker_sites.get(&profile).map(|slot| slot.borrow());
        // Paused sites are already sorted by the preferences' BTreeSet.
        let paused_sites = sites.as_deref().and_then(Option::as_ref);
        let key = CacheKey {
            generation: self.scriptlet_generation(profile),
            paused_sites_digest: digest_names(
                paused_sites.is_some(),
                paused_sites.into_iter().flat_map(|sites| {
                    sites
                        .paused_sites()
                        .map(zephium_core::blocker::BlockerSite::as_str)
                }),
            ),
            qa_override_digest: [0; 32],
        };
        drop(sites);
        if let Some(program) = self.scriptlets.cached_program(profile, &key) {
            return program.clone();
        }
        let cached = CachedScriptletProgram::new(key, self.scriptlet_source(profile));
        let program = cached.program.clone();
        self.scriptlets.cached_sources.insert(profile, cached);
        program
    }

    #[cfg(feature = "zeus-qa-trace")]
    fn compiled_scriptlet_program(&self, profile: ProfileId) -> Option<CompiledProgram> {
        // The QA override can change off the host thread. Cache keys and
        // source generation must consume the same snapshot before caching here.
        self.scriptlet_source(profile).map(|source| {
            let digest = digest(&source);
            let source = annotate_scriptlet_source_for_qa(&source, &digest);
            (digest, HSTRING::from(source))
        })
    }

    #[cfg(feature = "zeus-qa-trace")]
    fn scriptlet_install_trace(&self, profile: ProfileId, phase: InstallPhase) -> InstallTrace {
        InstallTrace {
            phase,
            generation: self.scriptlet_generation(profile),
            started: Instant::now(),
        }
    }

    fn scriptlet_cleanup_pending(&self, profile: ProfileId) -> bool {
        self.partitions
            .iter()
            .filter(|(_, partition)| partition.profile() == profile)
            .filter_map(|(id, _)| self.views.get(id))
            .any(|view| view.scriptlet.0.borrow().cleanup_pending())
    }

    /// Puts the profile's program on a view about to navigate, waiting for
    /// WebView2 to take it so the first document runs it.
    pub(super) fn ensure_view_scriptlets(
        &mut self,
        profile: ProfileId,
        view: &wry::WebView,
        slot: &ViewScriptlet,
    ) {
        #[cfg(feature = "zeus-qa-trace")]
        let trace = self.scriptlet_install_trace(profile, InstallPhase::BeforeLoad);
        let generation = self.scriptlet_generation(profile);
        let program = self.compiled_scriptlet_program(profile);
        let wanted = program.as_ref().map(|(digest, _)| *digest);
        {
            let mut state = slot.0.borrow_mut();
            let unchanged = wanted == state.installed.as_ref().map(|installed| installed.digest);
            if !unchanged {
                state.retire(generation);
            }
            state.retry_removals(|id| remove(view, id));
            #[cfg(feature = "zeus-qa-trace")]
            state.trace_cleanup(trace);
            if unchanged || state.cleanup_pending() {
                #[cfg(feature = "zeus-qa-trace")]
                trace.record(if state.cleanup_pending() {
                    InstallResult::CleanupPending
                } else {
                    unchanged_install(state.installed.as_ref())
                });
                return;
            }
        }
        let Some((digest, wide)) = program else {
            #[cfg(feature = "zeus-qa-trace")]
            trace.record(InstallResult::NoSource);
            return;
        };
        self.scriptlets.adds += 1;
        let add = self.scriptlets.adds;
        let core = view.webview();
        // None while WebView2 is adding it, then the script's id if it took it.
        let outcome: Rc<RefCell<Option<Option<String>>>> = Rc::default();
        let late = Rc::new(Cell::new(false));
        let handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new({
            let (outcome, late, core, state) =
                (outcome.clone(), late.clone(), core.clone(), slot.0.clone());
            move |error, id| {
                let id = error.ok().map(|()| id);
                // Keep a late add tracked while it is still the view's
                // installed program; settle retires and removes it only if a
                // newer generation superseded it.
                if late.get() {
                    let mut state = state.borrow_mut();
                    state.settle(add, id, generation);
                    state.retry_removals(|id| remove_from_core(&core, id));
                    #[cfg(feature = "zeus-qa-trace")]
                    state.trace_cleanup(trace);
                } else {
                    outcome.replace(Some(id));
                }
                Ok(())
            }
        }));
        // SAFETY: the view's core stays on its creating STA, where this runs.
        let started = unsafe { core.AddScriptToExecuteOnDocumentCreated(&wide, &handler) };
        if started.is_ok() {
            let deadline = Instant::now() + READY_WITHIN;
            while outcome.borrow().is_none() && Instant::now() < deadline {
                pump_until(deadline);
            }
        }
        match outcome.take() {
            Some(Some(id)) => {
                slot.0.borrow_mut().installed = Some(Installed {
                    digest,
                    add,
                    id: Some(id),
                });
                #[cfg(feature = "zeus-qa-trace")]
                trace.record(InstallResult::Ok);
            }
            Some(None) => {
                #[cfg(feature = "zeus-qa-trace")]
                trace.record(InstallResult::CallbackError);
                eprintln!("content blocker: the scriptlet program was not added to a view")
            }
            None => {
                late.set(true);
                if started.is_ok() {
                    slot.0.borrow_mut().installed = Some(Installed {
                        digest,
                        add,
                        id: None,
                    });
                }
                #[cfg(feature = "zeus-qa-trace")]
                trace.record(if started.is_ok() {
                    InstallResult::Timeout
                } else {
                    InstallResult::DispatchError
                });
                eprintln!(
                    "content blocker: a view navigates without the scriptlet program, which WebView2 had not taken in time"
                );
            }
        }
    }

    #[cfg(feature = "zeus-qa-trace")]
    pub(crate) fn zeus_refresh_profile_scriptlets(
        &mut self,
        profile: ProfileId,
        done: Box<dyn FnOnce(bool) + Send>,
    ) {
        use crate::platform::windows::{blocker_override_expiry, reset_blocker_override};

        self.scriptlets.override_expiries.remove(&profile);
        let mut expiry_armed = true;
        if let Some(expiry) = blocker_override_expiry(profile) {
            let delay = expiry
                .saturating_duration_since(Instant::now())
                .max(Duration::from_millis(1));
            if let Some(timer) = crate::platform::imp::schedule_browser_timeout(delay, move || {
                with_scriptlets(move |host| {
                    host.zeus_refresh_profile_scriptlets(profile, Box::new(|_| {}))
                });
            }) {
                self.scriptlets.override_expiries.insert(profile, timer);
            } else {
                reset_blocker_override(Some(profile));
                expiry_armed = false;
            }
        }
        self.refresh_profile_document_styles(profile);
        let wanted = self.scriptlet_source(profile).as_deref().map(digest);
        self.refresh_profile_scriptlets(profile);
        if let Some(wait) = self
            .scriptlets
            .waits
            .get_mut(&profile)
            .filter(|w| w.timeout.is_some())
        {
            wait.qa
                .push((wanted, Box::new(move |ready| done(ready && expiry_armed))));
        } else {
            done(expiry_armed && self.qa_scriptlets_ready(profile, wanted));
        }
    }

    #[cfg(feature = "zeus-qa-trace")]
    fn qa_scriptlets_ready(&self, profile: ProfileId, wanted: Option<[u8; 32]>) -> bool {
        if self.scriptlet_source(profile).as_deref().map(digest) != wanted {
            return false;
        }
        self.profile_scriptlets_ready(profile, wanted)
    }

    fn profile_scriptlets_ready(&self, profile: ProfileId, wanted: Option<[u8; 32]>) -> bool {
        self.partitions
            .iter()
            .filter(|(_, partition)| partition.profile() == profile)
            .filter_map(|(id, _)| self.views.get(id))
            .all(|view| view.scriptlet.0.borrow().ready(wanted))
    }

    /// Replaces the program on every view of the profile whose program
    /// changed; true while WebView2 is still taking one.
    pub(super) fn refresh_profile_scriptlets(&mut self, profile: ProfileId) -> bool {
        #[cfg(feature = "zeus-qa-trace")]
        let trace = self.scriptlet_install_trace(profile, InstallPhase::Refresh);
        let generation = self.scriptlet_generation(profile);
        let program = self.compiled_scriptlet_program(profile);
        let wanted = program.as_ref().map(|(digest, _)| *digest);
        let ids: Vec<ItemId> = self
            .partitions
            .iter()
            .filter_map(|(id, partition)| (partition.profile() == profile).then_some(*id))
            .collect();
        let mut pending = Vec::new();
        for id in ids {
            let Some(observed) = self.views.get(&id) else {
                continue;
            };
            let slot = &observed.scriptlet;
            {
                let mut state = slot.0.borrow_mut();
                let unchanged =
                    wanted == state.installed.as_ref().map(|installed| installed.digest);
                if !unchanged {
                    state.retire(generation);
                }
                state.retry_removals(|id| remove(&observed.view, id));
                #[cfg(feature = "zeus-qa-trace")]
                state.trace_cleanup(trace);
                if unchanged || !state.pending_removals.is_empty() {
                    #[cfg(feature = "zeus-qa-trace")]
                    trace.record(if state.cleanup_pending() {
                        InstallResult::CleanupPending
                    } else {
                        unchanged_install(state.installed.as_ref())
                    });
                    continue;
                }
            }
            let Some((digest, wide)) = program.as_ref() else {
                #[cfg(feature = "zeus-qa-trace")]
                trace.record(InstallResult::NoSource);
                continue;
            };
            self.scriptlets.adds += 1;
            let add = self.scriptlets.adds;
            let core = observed.view.webview();
            let state = slot.0.clone();
            let handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new({
                let core = core.clone();
                move |error, script| {
                    let mut state = state.borrow_mut();
                    let script = error.ok().map(|()| script);
                    #[cfg(feature = "zeus-qa-trace")]
                    let result = if !state
                        .installed
                        .as_ref()
                        .is_some_and(|slot| slot.add == add && slot.id.is_none())
                    {
                        InstallResult::Superseded
                    } else if script.is_some() {
                        InstallResult::Ok
                    } else {
                        InstallResult::CallbackError
                    };
                    let registered = script.is_some();
                    state.settle(add, script, generation);
                    state.retry_removals(|id| remove_from_core(&core, id));
                    #[cfg(feature = "zeus-qa-trace")]
                    {
                        state.trace_cleanup(trace);
                        trace.record(if state.cleanup_pending() {
                            InstallResult::CleanupPending
                        } else {
                            result
                        });
                    }
                    drop(state);
                    with_scriptlets(move |host| host.scriptlet_added(profile, add, registered));
                    Ok(())
                }
            }));
            slot.0.borrow_mut().installed = Some(Installed {
                digest: *digest,
                add,
                id: None,
            });
            // SAFETY: the view's core stays on its creating STA, where this runs.
            let started = unsafe { core.AddScriptToExecuteOnDocumentCreated(wide, &handler) };
            if started.is_ok() {
                pending.push(add);
            } else {
                slot.0.borrow_mut().settle(add, None, generation);
                #[cfg(feature = "zeus-qa-trace")]
                trace.record(InstallResult::DispatchError);
                eprintln!("content blocker: the scriptlet program could not be replaced on a view");
            }
        }
        if pending.is_empty() {
            if self.scriptlets.scriptlet_degraded.contains(&profile) {
                let ready = self.profile_scriptlets_ready(profile, wanted);
                self.scriptlets.finish_sync(profile, ready);
            }
            return false;
        }
        let wait = self.scriptlets.waits.entry(profile).or_default();
        wait.adds.extend(pending);
        // Armed once, so changes arriving in a stream cannot hold the wait open.
        if wait.timeout.is_none() {
            wait.timeout =
                crate::platform::imp::schedule_browser_timeout(READY_WITHIN, move || {
                    with_scriptlets(move |host| {
                        #[cfg(feature = "zeus-qa-trace")]
                        trace.record(InstallResult::Timeout);
                        eprintln!(
                            "content blocker: the scriptlet program was not on every view in time"
                        );
                        host.scriptlets.mark_wait_timed_out(profile);
                        host.release_scriptlet_wait(profile);
                    });
                });
            #[cfg(feature = "zeus-qa-trace")]
            if wait.timeout.is_none() {
                trace.record(InstallResult::TimerUnavailable);
            }
        }
        true
    }

    fn scriptlet_added(&mut self, profile: ProfileId, add: u64, registered: bool) {
        let done = self.scriptlets.waits.get_mut(&profile).is_some_and(|wait| {
            wait.adds.retain(|pending| *pending != add);
            wait.adds.is_empty()
        });
        if done {
            self.release_scriptlet_wait(profile);
        }
        if registered && self.scriptlets.scriptlet_degraded.contains(&profile) {
            // Refresh compares the installed digest against the current program,
            // including changes in policy generation since this add started.
            self.refresh_profile_scriptlets(profile);
        }
    }

    /// Preserve the existing bounded wait for an add. Retiring a stale
    /// registration is a separate requirement for acknowledging the update.
    fn release_scriptlet_wait(&mut self, profile: ProfileId) {
        if let Some(wait) = self.scriptlets.waits.remove(&profile) {
            let clean = !self.scriptlet_cleanup_pending(profile);
            #[cfg(feature = "zeus-qa-trace")]
            for (wanted, done) in wait.qa {
                done(self.qa_scriptlets_ready(profile, wanted));
            }
            for site in wait.sites {
                site.finish(clean);
            }
            if let Some(generation) = wait.generation {
                self.settle_windows_scriptlet_policy(profile, generation, clean);
            }
        }
    }

    /// Finishes a site change now, or once its views took the program that
    /// knows it.
    pub(crate) fn finish_site_change(
        &mut self,
        profile: ProfileId,
        completion: BlockerSiteCompletion,
    ) {
        match self.scriptlets.waits.get_mut(&profile) {
            Some(wait) => wait.sites.push(completion),
            None => completion.finish(!self.scriptlet_cleanup_pending(profile)),
        }
    }

    /// Reports the policy applied once the profile's open views run its
    /// program too; true when that waits on WebView2. New views take the
    /// program before they navigate.
    pub(super) fn wait_for_scriptlets(
        &mut self,
        profile: ProfileId,
        generation: ContentPolicyGeneration,
    ) -> bool {
        self.refresh_profile_scriptlets(profile);
        // A generation joins the wait still open from an earlier change; the
        // one it replaces settles now.
        let clean = !self.scriptlet_cleanup_pending(profile);
        let Some(wait) = self.scriptlets.waits.get_mut(&profile) else {
            if !clean {
                self.settle_windows_scriptlet_policy(profile, generation, false);
            }
            return !clean;
        };
        if let Some(replaced) = wait.generation.replace(generation) {
            self.settle_windows_scriptlet_policy(profile, replaced, clean);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registration_timeout_degrades_profile_until_registration_completes() {
        let mut scriptlets = Scriptlets::default();
        let profile = ProfileId::generate();
        let other = ProfileId::generate();
        let digest = [1; 32];
        let mut registration = RegistrationState {
            installed: Some(Installed {
                digest,
                add: 1,
                id: None,
            }),
            ..RegistrationState::default()
        };
        scriptlets.waits.entry(profile).or_default().adds.push(1);

        scriptlets.mark_wait_timed_out(profile);
        scriptlets.waits.remove(&profile);
        scriptlets.finish_sync(profile, registration.ready(Some(digest)));
        assert!(scriptlets.scriptlet_degraded.contains(&profile));
        assert!(!scriptlets.scriptlet_degraded.contains(&other));

        registration.settle(1, Some("script-id".to_owned()), 1);
        scriptlets.finish_sync(profile, registration.ready(Some(digest)));
        assert!(!scriptlets.scriptlet_degraded.contains(&profile));
    }

    #[cfg(feature = "zeus-qa-trace")]
    #[test]
    fn qa_scriptlet_source_url_uses_digest_prefix_and_preserves_existing_directive() {
        let source = "globalThis.scriptlet = true;";
        let mut digest = [0xff; 32];
        digest[..4].copy_from_slice(&[0x00, 0x0a, 0xbc, 0xde]);
        let annotated = annotate_scriptlet_source_for_qa(source, &digest);
        assert_eq!(
            annotated,
            "globalThis.scriptlet = true;\n//# sourceURL=zeus-scriptlet://scriptlets/profile-program-000abcde.js"
        );
        assert_eq!(
            annotate_scriptlet_source_for_qa(&annotated, &digest),
            annotated
        );
        let existing = "globalThis.scriptlet = true;\n//# sourceURL=existing.js";
        assert_eq!(
            annotate_scriptlet_source_for_qa(existing, &digest),
            existing
        );
    }

    #[test]
    fn scriptlet_program_cache_reuses_buffer_and_invalidates_inputs() {
        let mut scriptlets = Scriptlets::default();
        let profile = ProfileId::generate();
        let key = |generation| CacheKey {
            generation,
            paused_sites_digest: digest_names(true, std::iter::empty::<&str>()),
            qa_override_digest: digest_names(false, std::iter::empty::<&str>()),
        };
        let source = "globalThis.scriptlet = true;";
        scriptlets.cached_sources.insert(
            profile,
            CachedScriptletProgram::new(key(1), Some(source.to_owned())),
        );
        let original = scriptlets.cached_sources[&profile]
            .program
            .as_ref()
            .unwrap();
        let (cached_digest, wide) = scriptlets
            .cached_program(profile, &key(1))
            .unwrap()
            .clone()
            .unwrap();
        assert_eq!(cached_digest, digest(source));
        assert_eq!(wide.as_ptr(), original.1.as_ptr());
        assert!(scriptlets.cached_program(profile, &key(2)).is_none());
        assert!(scriptlets
            .cached_program(
                profile,
                &CacheKey {
                    paused_sites_digest: digest_names(true, ["example.com"]),
                    ..key(1)
                }
            )
            .is_none());
        assert!(scriptlets
            .cached_program(
                profile,
                &CacheKey {
                    qa_override_digest: digest_names(false, ["spotify"]),
                    ..key(1)
                }
            )
            .is_none());
        assert!(scriptlets
            .cached_program(ProfileId::generate(), &key(1))
            .is_none());
        scriptlets.forget(profile);
        assert!(!scriptlets.cached_sources.contains_key(&profile));
    }

    fn installed(add: u64) -> Option<Installed> {
        Some(Installed {
            digest: [1; 32],
            add,
            id: None,
        })
    }

    #[cfg(feature = "zeus-qa-trace")]
    #[test]
    fn qa_scriptlet_trace_reports_fixed_registration_states() {
        let trace = InstallTrace {
            phase: InstallPhase::BeforeLoad,
            generation: 7,
            started: Instant::now(),
        };
        let mut line = Vec::new();
        trace
            .write(&mut line, InstallResult::DispatchError, 15)
            .unwrap();
        assert_eq!(line, b"zeus: blocker phase=before_load generation=7 scriptlet_install=dispatch_error elapsed_ms=15\n");
        line.clear();
        InstallTrace {
            phase: InstallPhase::Refresh,
            ..trace
        }
        .write(&mut line, InstallResult::Timeout, 2001)
        .unwrap();
        assert_eq!(
            line,
            b"zeus: blocker phase=refresh generation=7 scriptlet_install=timeout elapsed_ms=2001\n"
        );

        line.clear();
        trace.write(&mut line, InstallResult::Ok, 6).unwrap();
        assert!(line.ends_with(
            b" target=document_start_scriptlets op=register caller=before_load before_preview=pending after_preview=registered\n"
        ));

        let mut slot = installed(4).unwrap();
        assert_eq!(unchanged_install(None), InstallResult::NoSource);
        assert_eq!(unchanged_install(Some(&slot)), InstallResult::Pending);
        // The WebView2 registration id classifies the slot and is never logged.
        slot.id = Some("private-registration-id".into());
        assert_eq!(unchanged_install(Some(&slot)), InstallResult::Reused);
    }

    #[test]
    fn scriptlet_add_failure_allows_retry() {
        let mut state = RegistrationState {
            installed: installed(4),
            ..Default::default()
        };
        state.settle(4, None, 1);
        assert!(state.installed.is_none());
    }

    #[test]
    fn scriptlet_register_replace_and_remove() {
        let mut state = RegistrationState {
            installed: installed(1),
            ..Default::default()
        };
        state.settle(1, Some("old".into()), 1);
        assert!(state.ready(Some([1; 32])));
        state.retire(2);
        assert!(!state.ready(None));
        state.retry_removals(|id| {
            assert_eq!(id, "old");
            Ok(())
        });
        state.installed = installed(2);
        state.settle(2, Some("new".into()), 2);
        assert!(state.ready(Some([1; 32])));
        state.retire(3);
        state.retry_removals(|id| {
            assert_eq!(id, "new");
            Ok(())
        });
        assert!(state.ready(None));
    }

    #[test]
    fn scriptlet_removal_failure_retains_id_until_success() {
        let mut state = RegistrationState {
            installed: installed(1),
            ..Default::default()
        };
        state.settle(1, Some("old".into()), 1);
        state.retire(2);
        state.retry_removals(|_| Err((-2147467259, "sanitized".into())));
        assert_eq!(state.pending_removals, [("old".to_owned(), 2)]);
        assert!(!state.ready(None));
        #[cfg(feature = "zeus-qa-trace")]
        {
            let error = state.diagnostics.last_removal_error.as_ref().unwrap();
            assert_eq!(
                (error.hresult, error.message.as_str(), error.generation),
                (-2147467259, "sanitized", 2)
            );
            assert!(state.diagnostics.stale_registration_detected);
        }
        state.retry_removals(|id| {
            assert_eq!(id, "old");
            Ok(())
        });
        assert!(state.ready(None));
    }

    #[test]
    fn scriptlet_late_callback_retains_failed_removal_and_marks_stale() {
        let mut state = RegistrationState {
            installed: installed(1),
            ..Default::default()
        };
        state.retire(2);
        assert!(!state.ready(None));
        state.settle(1, Some("late".into()), 1);
        state.retry_removals(|_| Err((-1, "sanitized".into())));
        assert_eq!(state.pending_removals, [("late".to_owned(), 1)]);
        assert!(!state.ready(None));
        #[cfg(feature = "zeus-qa-trace")]
        assert!(state.diagnostics.stale_registration_detected);
    }

    #[test]
    fn scriptlet_duplicate_completion_preserves_active_id_and_retires_extra_id_once() {
        let mut state = RegistrationState {
            installed: installed(1),
            ..Default::default()
        };
        state.settle(1, Some("active".into()), 1);
        state.settle(1, Some("active".into()), 1);
        assert!(state.ready(Some([1; 32])));
        state.settle(1, Some("extra".into()), 1);
        state.settle(1, Some("extra".into()), 1);
        assert!(!state.ready(Some([1; 32])));
        #[cfg(feature = "zeus-qa-trace")]
        assert!(state.diagnostics.stale_registration_detected);
        assert_eq!(state.pending_removals, [("extra".to_owned(), 1)]);
        state.retry_removals(|id| {
            assert_eq!(id, "extra");
            Ok(())
        });
        assert!(state.ready(Some([1; 32])));
    }
}
