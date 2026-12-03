//! Zeus main-thread witness of an already existing browser view.
//! The witness does not invoke CDP. The gated diagnostics path delegates to
//! fixed native probes on the already committed document.
use std::sync::atomic::Ordering;

use zephium_core::ids::{ItemId, ProfileId};
use zephium_core::ports::engine::Partition;

use super::EngineHost;
use crate::ZeusDiagnosticCounts;
use crate::ZeusNativeDocumentWitness;

fn admits_document(
    partition: Partition,
    expected_profile: ProfileId,
    presentable: bool,
    presentation_permitted: bool,
) -> bool {
    matches!(
        partition,
        Partition::Default(profile) | Partition::Persistent(profile) if profile == expected_profile
    ) && presentable
        && presentation_permitted
}

impl EngineHost {
    #[cfg(feature = "zeus-qa-trace")]
    pub(crate) fn zeus_browse_tab_readiness(&self, id: ItemId, profile: ProfileId) -> (bool, bool) {
        if !matches!(self.partitions.get(&id), Some(Partition::Default(owner) | Partition::Persistent(owner)) if *owner == profile)
        {
            return (false, false);
        }
        self.views.get(&id).map_or((false, false), |view| {
            let committed = view
                .navigation
                .committed_snapshot()
                .is_some_and(|(epoch, target)| {
                    !view.navigation.document_replaced(epoch)
                        && url::Url::parse(&target)
                            .is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
                });
            (true, committed)
        })
    }

    #[cfg(feature = "zeus-qa-trace")]
    pub(crate) fn zeus_experiment_reload_committed(
        &self,
        expected: ZeusNativeDocumentWitness,
        reload: &crate::ZeusReloadWitness,
    ) -> bool {
        self.views.get(&expected.tab).is_some_and(|view| {
            view.navigation
                .zeus_reload_committed_epoch(&reload.original, reload.id, &reload.url)
                == Some(expected.committed_epoch)
                && view
                    .view
                    .url()
                    .ok()
                    .and_then(|url| url::Url::parse(&url).ok())
                    .as_ref()
                    == Some(&reload.url)
        })
    }

    #[cfg(feature = "zeus-qa-trace")]
    pub(crate) fn zeus_experiment_navigation_tracker(
        &self,
        id: ItemId,
    ) -> Option<crate::navigation_epoch::NavigationEpochTracker> {
        Some(self.views.get(&id)?.navigation.clone())
    }

    #[cfg(feature = "zeus-qa-trace")]
    pub(crate) fn zeus_live_developer_target(
        &self,
        expected: ZeusNativeDocumentWitness,
        revoked: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) -> Option<(&wry::WebView, impl Fn() -> bool + 'static)> {
        if self.zeus_native_document_witness(expected.tab, expected.profile) != Some(expected) {
            return None;
        }
        let view = self.views.get(&expected.tab)?;
        let navigation = view.navigation.clone();
        let permit = view.presentation_permit.clone();
        let current = move || {
            !revoked.load(Ordering::Acquire)
                && permit.load(Ordering::Acquire)
                && navigation.zeus_observe_committed_epoch() == Some(expected.committed_epoch)
        };
        current().then_some((&view.view, current))
    }

    #[cfg(feature = "zeus-qa-trace")]
    pub(crate) fn zeus_native_developer_telemetry(
        &mut self,
        id: ItemId,
        profile: ProfileId,
        epoch: u64,
        deadline: std::time::Instant,
        done: impl FnOnce(Option<serde_json::Value>) + Send + 'static,
    ) {
        if self
            .zeus_native_document_witness(id, profile)
            .is_none_or(|document| document.committed_epoch != epoch)
        {
            done(None);
            return;
        }
        let Some(view) = self.views.get(&id) else {
            done(None);
            return;
        };
        crate::platform::windows::zeus_developer_telemetry::sample(
            &view.view,
            deadline,
            move |data| {
                let _ = super::try_with(move |host| {
                    let still_same = host
                        .zeus_native_document_witness(id, profile)
                        .is_some_and(|document| document.committed_epoch == epoch);
                    done(if still_same { data } else { None });
                });
            },
        );
    }

    /// A fixed one-shot CDP metric sample from an existing, presentable
    /// regular tab. Both before dispatch and after the native callback the
    /// engine independently rechecks the same committed document epoch.
    /// Caller remains responsible for a separately granted Work Observe
    /// receipt and a second validation at report delivery time.
    pub(crate) fn zeus_native_diagnostic_snapshot(
        &mut self,
        id: ItemId,
        profile: ProfileId,
        epoch: u64,
        done: impl FnOnce(Option<ZeusDiagnosticCounts>) + Send + 'static,
    ) {
        if self
            .zeus_native_document_witness(id, profile)
            .is_none_or(|document| document.committed_epoch != epoch)
        {
            done(None);
            return;
        }
        let Some(view) = self.views.get(&id) else {
            done(None);
            return;
        };
        crate::platform::windows::zeus_diagnostics::snapshot(&view.view, move |counts| {
            // The source may navigate between WebView2 dispatch and its CDP
            // completion. Check the actual native view again before any data
            // may be returned to the privileged desktop Work owner.
            let _ = super::try_with(move |host| {
                let still_same = host
                    .zeus_native_document_witness(id, profile)
                    .is_some_and(|document| document.committed_epoch == epoch);
                done(if still_same { counts } else { None });
            });
        });
    }

    /// An independent, native identity witness for an *explicitly supplied*
    /// ordinary tab. This does NOT prove that the person selected the tab:
    /// the privileged Shell must validate selection/space/window in its own
    /// actor before and after any use. Never grant Observe directly from it.
    pub(crate) fn zeus_native_document_witness(
        &self,
        id: ItemId,
        expected_profile: ProfileId,
    ) -> Option<ZeusNativeDocumentWitness> {
        let partition = *self.partitions.get(&id)?;
        let view = self.views.get(&id)?;
        // A committed native document may still lack the exact browser
        // chrome/presentation permit. Never claim it safe while hidden under
        // a pending handoff or while an error document replaced it.
        if !admits_document(
            partition,
            expected_profile,
            view.presentable,
            view.presentation_permit.load(Ordering::Acquire),
        ) {
            return None;
        }
        let epoch = view.navigation.zeus_observe_committed_epoch()?;
        Some(ZeusNativeDocumentWitness {
            profile: expected_profile,
            tab: id,
            committed_epoch: epoch,
            // The native main-frame committed epoch is process-global and
            // cannot alias across replacement views; this is NOT an
            // independent DOM/frame generation and must not be described as
            // one. Future Shell attestation owns additional document joins.
            committed_generation: epoch,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zeus_witness_requires_a_matching_regular_presented_view() {
        let profile = ProfileId::from(1);
        let other = ProfileId::from(2);
        for partition in [Partition::Default(profile), Partition::Persistent(profile)] {
            assert!(admits_document(partition, profile, true, true));
            assert!(!admits_document(partition, other, true, true));
            assert!(!admits_document(partition, profile, false, true));
            assert!(!admits_document(partition, profile, true, false));
        }
        assert!(!admits_document(
            Partition::Ephemeral(profile),
            profile,
            true,
            true,
        ));
    }
}
