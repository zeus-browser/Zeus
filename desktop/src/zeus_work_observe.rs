//! Zeus Native QA's Work-owned observation lifetime. **No live Observe
//! start, page reader, CDP, model/provider or UI command is exposed here.**
//!
//! Work owns this controller, not a page, extension or Svelte component.
//! Until a native Shell actor can attest an actual selected regular tab and
//! the owner has qualified the Windows Work/identity prerequisites, the
//! production build intentionally has no way to issue a new Observe grant.

use std::sync::Mutex;
use std::time::Duration;

use zephium_app::ZeusSelectedBrowseScope;
use zephium_core::ports::engine::EngineEvent;
use zephium_core::zeus_evidence::EvidenceBuffer;
use zephium_core::zeus_observe::{BrowseDocument, BrowseSource, ObserveAuthority};
use zephium_engine::ZeusNativeDocumentWitness;
use zephium_ipc::Projection;

// These are *individual* bounded actor/host requests, not a transaction.
// Repeating both witnesses does not make a future grant race-free: a
// privileged native document-change event gate is still mandatory.
const PROBE_WAIT: Duration = Duration::from_millis(350);

/// A conservative, native-only cancellation fence for the *read-only*
/// preflight. These are already-admitted engine events, so this does not
/// establish atomic navigation-start revocation for a future live grant.
/// Page content and identifiers never enter the Work model or diagnostics.
pub(crate) fn invalidates_engine_preflight(event: &EngineEvent) -> bool {
    matches!(
        event,
        EngineEvent::LoadingChanged { loading: true, .. }
            | EngineEvent::UrlChanged { .. }
            | EngineEvent::PresentationPending { .. }
            | EngineEvent::PresentationReady { .. }
            | EngineEvent::NavigationFailed { .. }
            | EngineEvent::NavigationFailureReported { .. }
            | EngineEvent::NavigationBlocked { .. }
            | EngineEvent::Crashed { .. }
            | EngineEvent::ViewCreationFailed { .. }
            | EngineEvent::ViewDiscarded { .. }
            | EngineEvent::ProfileProcessExited { .. }
            | EngineEvent::ProfileRestartRequired { .. }
            | EngineEvent::RuntimeRestartRequired
            | EngineEvent::SplitChanged { .. }
    )
}

/// Shell-owned selection, foreground, layout and profile projections can
/// invalidate a selected-tab witness before UI event delivery. Never use
/// these projections to attest a new user gesture or issue a grant.
pub(crate) fn invalidates_shell_preflight(projection: &Projection) -> bool {
    matches!(
        projection,
        Projection::Items(_)
            | Projection::Tab(_)
            | Projection::Layout(_)
            | Projection::Focus(_)
            | Projection::Profiles(_)
            | Projection::RuntimeStatus(_)
    )
}

#[derive(Default)]
struct Session {
    authority: ObserveAuthority,
    evidence: Option<EvidenceBuffer>,
    /// Invalidates an in-flight read-only preflight immediately on Stop.
    revocations: u64,
    retired: bool,
}

/// Native-only single Work owner. Closing Work or turning AI/Work OFF clears
/// all buffered evidence and permanently retires any previously issued
/// receipt, even when the document's URL returns to the same value.
#[derive(Default)]
pub(crate) struct WorkObserveOwner(Mutex<Session>);

impl WorkObserveOwner {
    fn revision(&self) -> Option<u64> {
        let session = self.0.lock().ok()?;
        (!session.retired).then_some(session.revocations)
    }

    fn revision_matches(&self, prior: u64) -> bool {
        self.revision() == Some(prior)
    }

    /// Idempotent immediate revocation. A poisoned owner must never be
    /// recovered to continue observation; it is kept disabled in-place.
    pub(crate) fn stop(&self) {
        if let Ok(mut session) = self.0.lock() {
            session.authority.stop();
            session.evidence = None;
            match session.revocations.checked_add(1) {
                Some(next) => session.revocations = next,
                None => session.retired = true,
            }
        }
    }

    /// The future native navigation/close/profile actor can call this before
    /// delivering any event. `None` is not a reusable observed document.
    #[allow(dead_code)] // Not wired until Shell attests navigation generations.
    pub(crate) fn invalidate_if_changed(&self, current: Option<BrowseDocument>) {
        if let Ok(mut session) = self.0.lock() {
            session.authority.invalidate_if_changed(current);
            // Retain no buffered metadata on **any** unexpected transition,
            // including begin-navigation, actor errors or layout detach.
            session.evidence = None;
            match session.revocations.checked_add(1) {
                Some(next) => session.revocations = next,
                None => session.retired = true,
            }
        }
    }

    /// Native read-only preflight; does not mint an ObserveReceipt and is
    /// intentionally not exposed to the frontend/IPC/model. The Shell actor
    /// supplies selected window/space/tab; the engine independently supplies
    /// exact committed main-frame generation and profile partition.
    ///
    /// This is NOT permission to start observation: the actors can advance
    /// again after the last recheck. Before actual Start, a trusted
    /// user-gesture and synchronous native navigation revocation gate are
    /// required. In particular this cannot be used as a cached capability.
    #[allow(dead_code)] // Awaiting privileged UI consent and native event gate.
    pub(crate) async fn preflight_selected(
        &self,
        shell: &zephium_app::Handle,
        engine: &zephium_engine::WebviewEngine,
    ) -> Option<BrowseDocument> {
        let serial = self.revision()?;
        let first = query_shell(shell).await?;
        let first_native = query_engine(engine, first).await?;
        let second = query_shell(shell).await?;
        if second != first {
            return None;
        }
        let second_native = query_engine(engine, second).await?;
        let third = query_shell(shell).await?;
        let candidate = join_read_only(first, first_native, second, second_native, third)?;
        self.revision_matches(serial).then_some(candidate)
    }
}

async fn query_shell(shell: &zephium_app::Handle) -> Option<ZeusSelectedBrowseScope> {
    let receive = shell.zeus_selected_browse_scope();
    tauri::async_runtime::spawn_blocking(move || receive.recv_timeout(PROBE_WAIT).ok().flatten())
        .await
        .ok()
        .flatten()
}

async fn query_engine(
    engine: &zephium_engine::WebviewEngine,
    scope: ZeusSelectedBrowseScope,
) -> Option<ZeusNativeDocumentWitness> {
    let (send, receive) = std::sync::mpsc::sync_channel(1);
    engine.zeus_native_document_witness(scope.tab, scope.profile, move |witness| {
        let _ = send.try_send(witness);
    });
    tauri::async_runtime::spawn_blocking(move || receive.recv_timeout(PROBE_WAIT).ok().flatten())
        .await
        .ok()
        .flatten()
}

/// An equality check over *real* query responses, never UI/model-provided
/// selectors. The native engine uses a single process-global committed epoch
/// as both epoch and generation, not two independently observed generations.
/// The input is deliberately not a runtime grant or provider request.
fn join_read_only(
    first: ZeusSelectedBrowseScope,
    first_native: ZeusNativeDocumentWitness,
    second: ZeusSelectedBrowseScope,
    second_native: ZeusNativeDocumentWitness,
    third: ZeusSelectedBrowseScope,
) -> Option<BrowseDocument> {
    if first != second
        || first != third
        || first_native != second_native
        || first.profile != first_native.profile
        || first.tab != first_native.tab
        || first_native.committed_epoch == 0
        || first_native.committed_epoch != first_native.committed_generation
    {
        return None;
    }
    Some(BrowseDocument {
        profile: first.profile,
        space: first.space,
        tab: first.tab,
        window: first.window,
        navigation_epoch: first_native.committed_epoch,
        document_generation: first_native.committed_generation,
        source: BrowseSource::Regular,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    use zephium_core::ids::{ItemId, ProfileId, SpaceId};
    use zephium_core::zeus_evidence::{ConsoleSeverity, EvidenceRefusal, SanitizedFact};
    use zephium_core::zeus_observe::{BrowseSource, DirectUserConsent};

    #[test]
    fn native_navigation_crash_and_restart_events_cancel_inflight_observation() {
        let tab = ItemId::from(99);
        assert!(invalidates_engine_preflight(&EngineEvent::LoadingChanged {
            id: tab,
            loading: true,
        }));
        assert!(invalidates_engine_preflight(&EngineEvent::UrlChanged {
            id: tab,
            url: "https://example.invalid".to_owned(),
        }));
        assert!(invalidates_engine_preflight(&EngineEvent::Crashed {
            id: tab
        }));
        assert!(invalidates_engine_preflight(
            &EngineEvent::RuntimeRestartRequired
        ));
        assert!(!invalidates_engine_preflight(
            &EngineEvent::LoadingChanged {
                id: tab,
                loading: false,
            }
        ));
        assert!(!invalidates_engine_preflight(&EngineEvent::TitleChanged {
            id: tab,
            title: "test".to_owned(),
        }));
    }

    #[test]
    fn unrelated_browser_ui_projection_does_not_revoke() {
        assert!(!invalidates_shell_preflight(&Projection::RaiseWindow));
        assert!(!invalidates_shell_preflight(&Projection::UiCommand(
            "theme.light".into(),
        )));
    }

    #[test]
    fn native_lifecycle_event_prevents_old_synthetic_grant_resurrection() {
        let owner = WorkObserveOwner::default();
        let now = Instant::now();
        let receipt = test_begin(&owner, now);
        let mut state = owner.0.lock().unwrap();
        assert!(state.authority.admits(receipt, Some(document()), now));
        drop(state);

        let event = EngineEvent::LoadingChanged {
            id: ItemId::from(8),
            loading: true,
        };
        if invalidates_engine_preflight(&event) {
            owner.stop();
        }
        let mut state = owner.0.lock().unwrap();
        assert!(state.evidence.is_none());
        assert!(!state.authority.admits(receipt, Some(document()), now));
    }

    fn shell_scope() -> ZeusSelectedBrowseScope {
        ZeusSelectedBrowseScope {
            profile: ProfileId::from(6),
            space: SpaceId::from(7),
            tab: ItemId::from(8),
            window: 9,
        }
    }

    fn engine_witness() -> ZeusNativeDocumentWitness {
        ZeusNativeDocumentWitness {
            profile: ProfileId::from(6),
            tab: ItemId::from(8),
            committed_epoch: 10,
            committed_generation: 10,
        }
    }

    #[test]
    fn three_shell_checks_and_two_native_checks_join_exactly_once() {
        let s = shell_scope();
        let w = engine_witness();
        let joined = join_read_only(s, w, s, w, s).expect("same native tab and document");
        assert_eq!(joined.profile, s.profile);
        assert_eq!(joined.tab, s.tab);
        assert_eq!(joined.window, s.window);
        assert_eq!(joined.space, s.space);
        assert_eq!(joined.navigation_epoch, 10);
        assert_eq!(joined.document_generation, 10);
        assert_eq!(joined.source, BrowseSource::Regular);
    }

    #[test]
    fn selection_profile_and_window_changes_fail_closed() {
        let s = shell_scope();
        let w = engine_witness();
        assert_eq!(
            join_read_only(
                s,
                w,
                ZeusSelectedBrowseScope {
                    tab: ItemId::from(77),
                    ..s
                },
                w,
                s
            ),
            None
        );
        assert_eq!(
            join_read_only(s, w, s, w, ZeusSelectedBrowseScope { window: 66, ..s }),
            None
        );
        assert_eq!(
            join_read_only(
                s,
                w,
                s,
                w,
                ZeusSelectedBrowseScope {
                    space: SpaceId::from(44),
                    ..s
                }
            ),
            None
        );
        assert_eq!(
            join_read_only(
                s,
                ZeusNativeDocumentWitness {
                    profile: ProfileId::from(44),
                    ..w
                },
                s,
                w,
                s
            ),
            None
        );
    }

    #[test]
    fn provisional_native_navigation_and_missing_generation_fail_closed() {
        let s = shell_scope();
        let w = engine_witness();
        assert_eq!(
            join_read_only(
                s,
                w,
                s,
                ZeusNativeDocumentWitness {
                    committed_epoch: 11,
                    committed_generation: 11,
                    ..w
                },
                s
            ),
            None
        );
        assert_eq!(
            join_read_only(
                s,
                ZeusNativeDocumentWitness {
                    committed_epoch: 0,
                    committed_generation: 0,
                    ..w
                },
                s,
                w,
                s
            ),
            None
        );
        assert_eq!(
            join_read_only(
                s,
                ZeusNativeDocumentWitness {
                    committed_generation: 11,
                    ..w
                },
                s,
                w,
                s
            ),
            None
        );
    }

    #[test]
    fn work_stop_and_tab_invalidation_retire_inflight_preflight_revision() {
        let owner = WorkObserveOwner::default();
        let snapshot = owner.revision().unwrap();
        owner.stop();
        assert!(!owner.revision_matches(snapshot));
        let snapshot = owner.revision().unwrap();
        owner.invalidate_if_changed(None);
        assert!(!owner.revision_matches(snapshot));
    }

    #[test]
    fn revision_overflow_permanently_refuses_future_preflight() {
        let owner = WorkObserveOwner::default();
        owner.0.lock().unwrap().revocations = u64::MAX;
        owner.stop();
        assert_eq!(owner.revision(), None);
        owner.stop();
        assert_eq!(owner.revision(), None);
    }

    fn document() -> BrowseDocument {
        BrowseDocument {
            profile: ProfileId::from(6),
            space: SpaceId::from(7),
            tab: ItemId::from(8),
            window: 9,
            navigation_epoch: 10,
            document_generation: 11,
            source: BrowseSource::Regular,
        }
    }

    // This synthetic issuer exists ONLY in Rust unit tests. No native
    // caller can mint this attestation from a Work/Svelte event today.
    fn test_begin(
        owner: &WorkObserveOwner,
        now: Instant,
    ) -> zephium_core::zeus_observe::ObserveReceipt {
        let mut session = owner.0.lock().unwrap();
        let receipt = session
            .authority
            .start(
                DirectUserConsent::SelectedBrowseTab,
                document(),
                now,
                Duration::from_secs(20),
            )
            .unwrap();
        let evidence =
            EvidenceBuffer::begin(&mut session.authority, receipt, Some(document()), now).unwrap();
        session.evidence = Some(evidence);
        receipt
    }

    #[test]
    fn starts_off_and_stop_is_safe_multiple_times() {
        let owner = WorkObserveOwner::default();
        owner.stop();
        owner.stop();
        assert!(owner.0.lock().unwrap().evidence.is_none());
    }

    #[test]
    fn work_disable_revokes_a_synthetic_active_grant_and_erases_evidence() {
        let owner = WorkObserveOwner::default();
        let now = Instant::now();
        let receipt = test_begin(&owner, now);
        {
            let mut state = owner.0.lock().unwrap();
            let Session {
                authority,
                evidence,
                ..
            } = &mut *state;
            evidence
                .as_mut()
                .unwrap()
                .record(
                    authority,
                    Some(document()),
                    now,
                    SanitizedFact::Console {
                        severity: ConsoleSeverity::Error,
                        count: 1,
                    },
                )
                .unwrap();
        }
        owner.stop();
        let mut state = owner.0.lock().unwrap();
        assert!(state.evidence.is_none());
        assert!(!state.authority.admits(receipt, Some(document()), now));
        assert!(matches!(
            EvidenceBuffer::begin(&mut state.authority, receipt, Some(document()), now),
            Err(EvidenceRefusal::NotAuthorized)
        ));
    }

    #[test]
    fn native_document_change_invalidates_without_allowing_reinstatement() {
        let owner = WorkObserveOwner::default();
        let now = Instant::now();
        let receipt = test_begin(&owner, now);
        owner.invalidate_if_changed(Some(BrowseDocument {
            navigation_epoch: 99,
            ..document()
        }));
        let mut state = owner.0.lock().unwrap();
        assert!(state.evidence.is_none());
        assert!(!state.authority.admits(receipt, Some(document()), now));
    }

    #[test]
    fn native_navigation_unknown_and_tab_closed_both_revoke() {
        let owner = WorkObserveOwner::default();
        let now = Instant::now();
        let receipt = test_begin(&owner, now);
        owner.invalidate_if_changed(None);
        let mut state = owner.0.lock().unwrap();
        assert!(state.evidence.is_none());
        assert!(!state.authority.admits(receipt, Some(document()), now));
    }
}
