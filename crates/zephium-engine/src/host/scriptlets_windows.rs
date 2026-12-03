//! Each profile's scriptlet program on Windows: a script WebView2 runs as
//! each document of a view is created, kept in memory only. A view gets it
//! before its first navigation; a change of program or paused sites replaces
//! it on every view of the profile.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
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
    #[cfg(feature = "zeus-qa-trace")]
    override_expiries: HashMap<ProfileId, crate::platform::imp::ContentPolicyTimeout>,
    waits: HashMap<ProfileId, Wait>,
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
pub(super) struct ViewScriptlet(RefCell<Option<Installed>>);

struct Installed {
    digest: [u8; 32],
    add: u64,
    /// None until WebView2 confirms the add.
    id: Option<String>,
}

impl Scriptlets {
    pub(super) fn forget(&mut self, profile: ProfileId) {
        #[cfg(feature = "zeus-qa-trace")]
        self.override_expiries.remove(&profile);
        self.waits.remove(&profile);
    }
}

fn digest(source: &str) -> [u8; 32] {
    Sha256::digest(source.as_bytes()).into()
}

/// Records a finished add in its view's slot and returns a script to remove:
/// one a newer program replaced while it was being added. A failed add of the
/// current program empties the slot, so the next ensure or refresh adds it
/// again.
fn settle_add(slot: &mut Option<Installed>, add: u64, id: Option<String>) -> Option<String> {
    if slot.as_ref().is_none_or(|installed| installed.add != add) {
        return id;
    }
    match id {
        Some(id) => {
            if let Some(installed) = slot.as_mut() {
                installed.id = Some(id);
            }
        }
        None => *slot = None,
    }
    None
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

fn remove(view: &wry::WebView, id: &str) {
    // SAFETY: the view's core stays on its creating STA, where this runs.
    let _ = unsafe {
        view.webview()
            .RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(id))
    };
}

impl EngineHost {
    #[cfg(feature = "zeus-qa-trace")]
    fn scriptlet_install_trace(&self, profile: ProfileId, phase: InstallPhase) -> InstallTrace {
        InstallTrace {
            phase,
            generation: self
                .content_policies
                .get(&profile)
                .and_then(|policy| policy.applied.as_ref())
                .map_or(0, |policy| policy.generation.get()),
            started: Instant::now(),
        }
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
        let source = self.scriptlet_source(profile);
        let wanted = source.as_deref().map(digest);
        let current = slot.0.borrow().as_ref().map(|installed| installed.digest);
        if wanted == current {
            #[cfg(feature = "zeus-qa-trace")]
            trace.record(unchanged_install(slot.0.borrow().as_ref()));
            return;
        }
        if let Some(id) = slot.0.take().and_then(|installed| installed.id) {
            remove(view, &id);
        }
        let (Some(source), Some(digest)) = (source, wanted) else {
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
            let (outcome, late, core) = (outcome.clone(), late.clone(), core.clone());
            move |error, id| {
                let id = error.ok().map(|()| id);
                // An add that finished after the view moved on without it is
                // taken back, so the view never runs a program nothing tracks.
                if late.get() {
                    if let Some(id) = id {
                        // SAFETY: the view's core stays on its creating STA, where this runs.
                        let _ = unsafe {
                            core.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(id))
                        };
                    }
                } else {
                    outcome.replace(Some(id));
                }
                Ok(())
            }
        }));
        // SAFETY: the view's core stays on its creating STA, where this runs.
        let started =
            unsafe { core.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(source), &handler) };
        if started.is_ok() {
            let deadline = Instant::now() + READY_WITHIN;
            while outcome.borrow().is_none() && Instant::now() < deadline {
                pump_until(deadline);
            }
        }
        match outcome.take() {
            Some(Some(id)) => {
                slot.0.replace(Some(Installed {
                    digest,
                    add,
                    id: Some(id),
                }));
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
        self.partitions
            .iter()
            .filter(|(_, partition)| partition.profile() == profile)
            .filter_map(|(id, _)| self.views.get(id))
            .all(|view| match view.scriptlet.0.borrow().as_ref() {
                Some(slot) => slot.id.is_some() && Some(slot.digest) == wanted,
                None => wanted.is_none(),
            })
    }

    /// Replaces the program on every view of the profile whose program
    /// changed; true while WebView2 is still taking one.
    pub(super) fn refresh_profile_scriptlets(&mut self, profile: ProfileId) -> bool {
        #[cfg(feature = "zeus-qa-trace")]
        let trace = self.scriptlet_install_trace(profile, InstallPhase::Refresh);
        let source = self.scriptlet_source(profile);
        let wanted = source.as_deref().map(digest);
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
            let current = slot.0.borrow().as_ref().map(|installed| installed.digest);
            if current == wanted {
                #[cfg(feature = "zeus-qa-trace")]
                trace.record(unchanged_install(slot.0.borrow().as_ref()));
                continue;
            }
            if let Some(old) = slot.0.take().and_then(|installed| installed.id) {
                remove(&observed.view, &old);
            }
            let (Some(source), Some(digest)) = (source.as_ref(), wanted) else {
                #[cfg(feature = "zeus-qa-trace")]
                trace.record(InstallResult::NoSource);
                continue;
            };
            self.scriptlets.adds += 1;
            let add = self.scriptlets.adds;
            let handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(
                move |error, script| {
                    let script = error.ok().map(|()| script);
                    with_scriptlets(move |host| {
                        host.scriptlet_added(
                            profile,
                            id,
                            add,
                            script,
                            #[cfg(feature = "zeus-qa-trace")]
                            trace,
                        )
                    });
                    Ok(())
                },
            ));
            // SAFETY: the view's core stays on its creating STA, where this runs.
            let started = unsafe {
                observed
                    .view
                    .webview()
                    .AddScriptToExecuteOnDocumentCreated(&HSTRING::from(source.as_str()), &handler)
            };
            if started.is_ok() {
                slot.0.replace(Some(Installed {
                    digest,
                    add,
                    id: None,
                }));
                pending.push(add);
            } else {
                #[cfg(feature = "zeus-qa-trace")]
                trace.record(InstallResult::DispatchError);
                eprintln!("content blocker: the scriptlet program could not be replaced on a view");
            }
        }
        if pending.is_empty() {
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

    fn scriptlet_added(
        &mut self,
        profile: ProfileId,
        view: ItemId,
        add: u64,
        id: Option<String>,
        #[cfg(feature = "zeus-qa-trace")] trace: InstallTrace,
    ) {
        #[cfg(feature = "zeus-qa-trace")]
        {
            let is_current = self.views.get(&view).is_some_and(|observed| {
                observed
                    .scriptlet
                    .0
                    .borrow()
                    .as_ref()
                    .is_some_and(|slot| slot.add == add)
            });
            trace.record(if !is_current {
                InstallResult::Superseded
            } else if id.is_some() {
                InstallResult::Ok
            } else {
                InstallResult::CallbackError
            });
        }
        if let Some(observed) = self.views.get(&view) {
            if let Some(stale) = settle_add(&mut observed.scriptlet.0.borrow_mut(), add, id) {
                remove(&observed.view, &stale);
            }
        }
        let done = self.scriptlets.waits.get_mut(&profile).is_some_and(|wait| {
            wait.adds.retain(|pending| *pending != add);
            wait.adds.is_empty()
        });
        if done {
            self.release_scriptlet_wait(profile);
        }
    }

    /// Site changes finish applied even when a view missed the program, since
    /// their network side did; that miss is logged where it happens.
    fn release_scriptlet_wait(&mut self, profile: ProfileId) {
        if let Some(wait) = self.scriptlets.waits.remove(&profile) {
            if let Some(generation) = wait.generation {
                self.settle_applied_content_policy(profile, generation);
            }
            #[cfg(feature = "zeus-qa-trace")]
            for (wanted, done) in wait.qa {
                done(self.qa_scriptlets_ready(profile, wanted));
            }
            for site in wait.sites {
                site.finish(true);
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
            None => completion.finish(true),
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
        let Some(wait) = self.scriptlets.waits.get_mut(&profile) else {
            return false;
        };
        if let Some(replaced) = wait.generation.replace(generation) {
            self.settle_applied_content_policy(profile, replaced);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn a_failed_add_of_the_current_program_is_added_again() {
        let mut slot = installed(4);
        assert_eq!(settle_add(&mut slot, 4, None), None);
        assert!(slot.is_none());
    }

    #[test]
    fn a_finished_add_is_kept_and_a_replaced_one_removed() {
        let mut slot = installed(4);
        assert_eq!(settle_add(&mut slot, 4, Some("a".into())), None);
        assert_eq!(
            slot.as_ref().and_then(|installed| installed.id.as_deref()),
            Some("a")
        );
        assert_eq!(
            settle_add(&mut slot, 3, Some("old".into())).as_deref(),
            Some("old")
        );
        assert_eq!(settle_add(&mut slot, 3, None), None);
        assert!(slot.is_some());
    }
}
