//! Zeus Native QA's Work-owned observation lifetime. **No live Observe
//! start, page reader, CDP, model/provider or UI command is exposed here.**
//!
//! Work owns this controller, not a page, extension or Svelte component.
//! Until a native Shell actor can attest an actual selected regular tab and
//! the owner has qualified the Windows Work/identity prerequisites, the
//! production build intentionally has no way to issue a new Observe grant.

use std::sync::Mutex;

use zephium_core::zeus_evidence::EvidenceBuffer;
use zephium_core::zeus_observe::{BrowseDocument, ObserveAuthority};

#[derive(Default)]
struct Session {
    authority: ObserveAuthority,
    evidence: Option<EvidenceBuffer>,
}

/// Native-only single Work owner. Closing Work or turning AI/Work OFF clears
/// all buffered evidence and permanently retires any previously issued
/// receipt, even when the document's URL returns to the same value.
#[derive(Default)]
pub(crate) struct WorkObserveOwner(Mutex<Session>);

impl WorkObserveOwner {
    /// Idempotent immediate revocation. A poisoned owner must never be
    /// recovered to continue observation; it is kept disabled in-place.
    pub(crate) fn stop(&self) {
        if let Ok(mut session) = self.0.lock() {
            session.authority.stop();
            session.evidence = None;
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
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    use zephium_core::ids::{ItemId, ProfileId, SpaceId};
    use zephium_core::zeus_evidence::{ConsoleSeverity, EvidenceRefusal, SanitizedFact};
    use zephium_core::zeus_observe::{BrowseSource, DirectUserConsent};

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
