//! Zeus QA-only main-thread read of an already existing browser view.
//! No navigation, page script, DOM, page URL, credentials or CDP invocation.
use std::sync::atomic::Ordering;

use zephium_core::ids::{ItemId, ProfileId};
use zephium_core::ports::engine::Partition;

use super::EngineHost;
use crate::ZeusNativeDocumentWitness;

impl EngineHost {
    /// An independent, native identity witness for an *explicitly supplied*
    /// ordinary tab. This does NOT prove that the person selected the tab:
    /// the privileged Shell must validate selection/space/window in its own
    /// actor before and after any use. Never grant Observe directly from it.
    pub(crate) fn zeus_native_document_witness(
        &self,
        id: ItemId,
        expected_profile: ProfileId,
    ) -> Option<ZeusNativeDocumentWitness> {
        match self.partitions.get(&id)? {
            Partition::Default(profile) | Partition::Persistent(profile)
                if *profile == expected_profile => {}
            _ => return None,
        }
        let view = self.views.get(&id)?;
        // A committed native document may still lack the exact browser
        // chrome/presentation permit. Never claim it safe while hidden under
        // a pending handoff or while an error document replaced it.
        if !view.presentable || !view.presentation_permit.load(Ordering::Acquire) {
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
