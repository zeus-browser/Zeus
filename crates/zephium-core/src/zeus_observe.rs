//! Zeus Native Developer Agent's **dormant, read-only authorization contract**.
//!
//! A future trusted Rust UI/Work composition root must attest the selected
//! ordinary Browse document **and** direct user authorization before calling
//! [`ObserveAuthority::start`]. Only that root can hold this authority; do not
//! expose it as an IPC command or hand its receipt to a model/provider.
//! No DOM, CDP, WebView2, network, cookie, credential or filesystem operation
//! is implemented here. Both Zeus profiles compile this contract. Only the
//! isolated Windows QA desktop registers the native Observe commands.

use std::fmt;
use std::num::NonZeroU64;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::ids::{ItemId, ProfileId, SpaceId, WindowId};

/// Maximum per-user Observe consent for a single document. A new grant needs
/// another direct user action; page code, models and existing Work leases may
/// not silently renew it.
const MAX_OBSERVE_LIFETIME: Duration = Duration::from_secs(60);
// One process-wide non-repeating receipt sequence. A fresh Work/authority
// instance must never re-admit a stale receipt from an earlier instance.
// No token survives a process restart: receipt is not serializable or IPC.
static NEXT_OBSERVE_RECEIPT: AtomicU64 = AtomicU64::new(1);

/// A trusted native Browser state projection, not an untrusted page attribute.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BrowseSource {
    Regular,
    Private,
    Work,
    Extension,
}

/// The current native document, as witnessed by the owning browser Shell.
/// Navigation generation and document generation must each be monotonic and
/// never reused within their actual native tab lifetime.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BrowseDocument {
    pub profile: ProfileId,
    pub space: SpaceId,
    pub tab: ItemId,
    pub window: WindowId,
    pub navigation_epoch: u64,
    pub document_generation: u64,
    pub source: BrowseSource,
}

impl BrowseDocument {
    fn valid(self) -> bool {
        self.profile.bytes() != [0; 16]
            && self.space.bytes() != [0; 16]
            && self.tab.bytes() != [0; 16]
            && self.window != 0
            && self.navigation_epoch != 0
            && self.document_generation != 0
    }
}

/// **Not** a runtime confirmation of a click. The future trusted UI owns
/// proving a direct user selection and must not construct this from model
/// text, a site event, an already-open Work pane or page JS.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DirectUserConsent {
    No,
    SelectedBrowseTab,
    /// Developer full permission and browser control cover this regular-profile tab.
    SameProfileBrowseTab,
}

/// The receipt is never serialized or logged and grants no methods itself.
/// Its identity is generated only by its owning native authority.
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct ObserveReceipt(NonZeroU64);

impl fmt::Debug for ObserveReceipt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ObserveReceipt(<redacted>)")
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StartRefusal {
    NoUserConsent,
    NotRegularBrowseTab,
    NoCommittedDocument,
    InvalidLifetime,
    AnotherTabAlreadyObserved,
    LeaseSequenceExhausted,
}

struct ActiveObserve {
    receipt: ObserveReceipt,
    document: BrowseDocument,
    issued_at: Instant,
    expires_at: Instant,
}

/// A single-user, single-tab native authority. Own it inside the trusted
/// Rust session; dropping it revokes all receipts. No Clone/Serialize/IPC.
/// All checks require the **latest** browser document (or None when hidden,
/// closed or pending navigation) and a time supplied by the native actor.
#[derive(Default)]
pub struct ObserveAuthority {
    active: Option<ActiveObserve>,
}

impl ObserveAuthority {
    pub fn new() -> Self {
        Self::default()
    }

    /// Called only by a future privileged direct-user Work action. A grant
    /// does not borrow a Work-owned browser lease or a page's CDP port.
    pub fn start(
        &mut self,
        consent: DirectUserConsent,
        document: BrowseDocument,
        now: Instant,
        lifetime: Duration,
    ) -> Result<ObserveReceipt, StartRefusal> {
        // Refuse a replacement observation until the person explicitly stops
        // the current lease; expiration itself permits a new direct consent.
        if self
            .active
            .as_ref()
            .is_some_and(|grant| now < grant.expires_at)
        {
            return Err(StartRefusal::AnotherTabAlreadyObserved);
        }
        self.active = None;
        if !matches!(
            consent,
            DirectUserConsent::SelectedBrowseTab | DirectUserConsent::SameProfileBrowseTab
        ) {
            return Err(StartRefusal::NoUserConsent);
        }
        if document.source != BrowseSource::Regular {
            return Err(StartRefusal::NotRegularBrowseTab);
        }
        if !document.valid() {
            return Err(StartRefusal::NoCommittedDocument);
        }
        if lifetime.is_zero() || lifetime > MAX_OBSERVE_LIFETIME {
            return Err(StartRefusal::InvalidLifetime);
        }
        let Some(expires_at) = now.checked_add(lifetime) else {
            return Err(StartRefusal::InvalidLifetime);
        };
        let Some(next) = NEXT_OBSERVE_RECEIPT
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |current| {
                current.checked_add(1)
            })
            .ok()
            .and_then(NonZeroU64::new)
        else {
            return Err(StartRefusal::LeaseSequenceExhausted);
        };
        let receipt = ObserveReceipt(next);
        self.active = Some(ActiveObserve {
            receipt,
            document,
            issued_at: now,
            expires_at,
        });
        Ok(receipt)
    }

    /// A denial is **terminal for this receipt**, including if navigation
    /// later returns to exactly the same URL/DOM. Stale observations can
    /// never become valid again after a profile/tab/document mismatch.
    pub fn admits(
        &mut self,
        receipt: ObserveReceipt,
        current: Option<BrowseDocument>,
        now: Instant,
    ) -> bool {
        let Some(grant) = self.active.as_ref() else {
            return false;
        };
        if now < grant.issued_at || now >= grant.expires_at || current != Some(grant.document) {
            self.active = None;
            return false;
        }
        grant.receipt == receipt
    }

    /// Close, navigation begin, account/profile/space change, renderer crash
    /// and explicit Stop must invoke this immediately, not only on next read.
    pub fn stop(&mut self) {
        self.active = None;
    }

    /// A native browser event invalidates the authority if it changed the
    /// selected document. The caller must supply its **current** snapshot,
    /// never the cached snapshot from initial consent.
    pub fn invalidate_if_changed(&mut self, current: Option<BrowseDocument>) {
        if self
            .active
            .as_ref()
            .is_some_and(|grant| Some(grant.document) != current)
        {
            self.stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document() -> BrowseDocument {
        BrowseDocument {
            profile: ProfileId::from(11),
            space: SpaceId::from(12),
            tab: ItemId::from(13),
            window: 14,
            navigation_epoch: 15,
            document_generation: 16,
            source: BrowseSource::Regular,
        }
    }

    fn issued() -> (ObserveAuthority, ObserveReceipt, Instant, BrowseDocument) {
        let mut authority = ObserveAuthority::new();
        let now = Instant::now();
        let target = document();
        let receipt = authority
            .start(
                DirectUserConsent::SelectedBrowseTab,
                target,
                now,
                Duration::from_secs(30),
            )
            .expect("trusted direct selection");
        (authority, receipt, now, target)
    }

    #[test]
    fn direct_regular_document_is_accepted_and_only_for_selected_snapshot() {
        let (mut authority, receipt, now, target) = issued();
        assert!(authority.admits(receipt, Some(target), now));
        assert!(authority.admits(receipt, Some(target), now + Duration::from_secs(29)));
    }

    #[test]
    fn no_user_selection_never_issues_a_grant() {
        let mut authority = ObserveAuthority::new();
        assert!(matches!(
            authority.start(
                DirectUserConsent::No,
                document(),
                Instant::now(),
                Duration::from_secs(30)
            ),
            Err(StartRefusal::NoUserConsent)
        ));
    }

    #[test]
    fn work_private_extension_sources_are_refused() {
        let mut authority = ObserveAuthority::new();
        for source in [
            BrowseSource::Private,
            BrowseSource::Work,
            BrowseSource::Extension,
        ] {
            assert!(matches!(
                authority.start(
                    DirectUserConsent::SelectedBrowseTab,
                    BrowseDocument {
                        source,
                        ..document()
                    },
                    Instant::now(),
                    Duration::from_secs(20),
                ),
                Err(StartRefusal::NotRegularBrowseTab)
            ));
        }
    }

    #[test]
    fn uncommitted_or_absent_native_epoch_is_refused() {
        for target in [
            BrowseDocument {
                window: 0,
                ..document()
            },
            BrowseDocument {
                profile: ProfileId::from(0),
                ..document()
            },
            BrowseDocument {
                tab: ItemId::from(0),
                ..document()
            },
            BrowseDocument {
                space: SpaceId::from(0),
                ..document()
            },
        ] {
            let mut authority = ObserveAuthority::new();
            assert!(matches!(
                authority.start(
                    DirectUserConsent::SelectedBrowseTab,
                    target,
                    Instant::now(),
                    Duration::from_secs(1)
                ),
                Err(StartRefusal::NoCommittedDocument)
            ));
        }
        let mut authority = ObserveAuthority::new();
        for target in [
            BrowseDocument {
                navigation_epoch: 0,
                ..document()
            },
            BrowseDocument {
                document_generation: 0,
                ..document()
            },
        ] {
            assert!(matches!(
                authority.start(
                    DirectUserConsent::SelectedBrowseTab,
                    target,
                    Instant::now(),
                    Duration::from_secs(1)
                ),
                Err(StartRefusal::NoCommittedDocument)
            ));
        }
    }

    #[test]
    fn no_zero_length_or_oversized_grants() {
        let mut authority = ObserveAuthority::new();
        for ttl in [Duration::ZERO, Duration::from_secs(61)] {
            assert!(matches!(
                authority.start(
                    DirectUserConsent::SelectedBrowseTab,
                    document(),
                    Instant::now(),
                    ttl
                ),
                Err(StartRefusal::InvalidLifetime)
            ));
        }
    }

    #[test]
    fn only_one_tab_is_admitted_and_cannot_be_replaced_silently() {
        let (mut authority, receipt, now, target) = issued();
        assert_eq!(
            authority.start(
                DirectUserConsent::SelectedBrowseTab,
                BrowseDocument {
                    tab: ItemId::from(22),
                    ..target
                },
                now,
                Duration::from_secs(30),
            ),
            Err(StartRefusal::AnotherTabAlreadyObserved)
        );
        assert!(authority.admits(receipt, Some(target), now));
    }

    #[test]
    fn profile_tab_space_window_navigation_and_document_change_permanently_revoke() {
        let mutations = [
            BrowseDocument {
                profile: ProfileId::from(99),
                ..document()
            },
            BrowseDocument {
                tab: ItemId::from(99),
                ..document()
            },
            BrowseDocument {
                space: SpaceId::from(99),
                ..document()
            },
            BrowseDocument {
                window: 99,
                ..document()
            },
            BrowseDocument {
                navigation_epoch: 99,
                ..document()
            },
            BrowseDocument {
                document_generation: 99,
                ..document()
            },
            BrowseDocument {
                source: BrowseSource::Private,
                ..document()
            },
        ];
        for other in mutations {
            let (mut authority, receipt, now, target) = issued();
            assert!(!authority.admits(receipt, Some(other), now));
            assert!(!authority.admits(receipt, Some(target), now));
        }
    }

    #[test]
    fn pending_navigation_hidden_page_and_closed_tab_fail_closed() {
        let (mut authority, receipt, now, target) = issued();
        authority.invalidate_if_changed(None);
        assert!(!authority.admits(receipt, Some(target), now));
        let (mut authority, receipt, now, target) = issued();
        assert!(!authority.admits(receipt, None, now));
        assert!(!authority.admits(receipt, Some(target), now));
    }

    #[test]
    fn expiry_boundary_is_closed_and_never_revives() {
        let (mut authority, receipt, now, target) = issued();
        assert!(!authority.admits(receipt, Some(target), now + Duration::from_secs(30)));
        assert!(!authority.admits(receipt, Some(target), now + Duration::from_secs(1)));
    }

    #[test]
    fn stop_revokes_even_without_navigation() {
        let (mut authority, receipt, now, target) = issued();
        authority.stop();
        assert!(!authority.admits(receipt, Some(target), now));
    }

    #[test]
    fn old_lease_cannot_access_new_lease_of_same_document() {
        let (mut authority, previous, now, target) = issued();
        authority.stop();
        let fresh = authority
            .start(
                DirectUserConsent::SelectedBrowseTab,
                target,
                now + Duration::from_secs(1),
                Duration::from_secs(30),
            )
            .expect("new explicit consent");
        assert!(!authority.admits(previous, Some(target), now + Duration::from_secs(1)));
        assert!(authority.admits(fresh, Some(target), now + Duration::from_secs(1)));
    }

    #[test]
    fn authority_recreation_never_reissues_the_old_receipt() {
        let (mut old_owner, stale, now, target) = issued();
        old_owner.stop();
        drop(old_owner);
        let mut fresh_owner = ObserveAuthority::new();
        let fresh = fresh_owner
            .start(
                DirectUserConsent::SelectedBrowseTab,
                target,
                now + Duration::from_secs(1),
                Duration::from_secs(30),
            )
            .expect("distinct owner requires direct consent");
        assert_ne!(stale, fresh);
        assert!(!fresh_owner.admits(stale, Some(target), now + Duration::from_secs(1)));
        assert!(fresh_owner.admits(fresh, Some(target), now + Duration::from_secs(1)));
    }

    #[test]
    fn replacing_an_expired_grant_still_requires_new_direct_consent() {
        let (mut authority, previous, now, target) = issued();
        assert!(matches!(
            authority.start(
                DirectUserConsent::No,
                target,
                now + Duration::from_secs(31),
                Duration::from_secs(20)
            ),
            Err(StartRefusal::NoUserConsent)
        ));
        assert!(!authority.admits(previous, Some(target), now + Duration::from_secs(31)));
        let fresh = authority
            .start(
                DirectUserConsent::SelectedBrowseTab,
                target,
                now + Duration::from_secs(32),
                Duration::from_secs(20),
            )
            .expect("fresh direct selection");
        assert_ne!(previous, fresh);
    }
}
