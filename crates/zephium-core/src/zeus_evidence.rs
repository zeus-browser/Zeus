//! A no-secrets-by-construction evidence vocabulary for the Zeus Native
//! Developer Agent. This is **not** a WebView2/CDP implementation.
//!
//! No strings, URLs, selectors, attributes, page titles, text, raw messages,
//! request/response bodies, headers, cookie values, profile IDs or tab IDs
//! can enter a [`SanitizedFact`] or be exported from [`SafeReport`].
//! The native collector must first validate origin/profile/tab/epoch,
//! reduce untrusted web data to these *allowed* classifications, and recheck
//! the same receipt immediately before transferring the result to Work.

use std::time::Instant;

use crate::zeus_observe::{BrowseDocument, ObserveAuthority, ObserveReceipt};

pub const MAX_FACTS: usize = 48;
pub const MAX_EVENT_COUNT: u16 = 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DomCategory {
    /// CDP Performance.Nodes includes text and document nodes, not just
    /// elements. Never mislabel this as `ElementCount` in a developer report.
    NodeCount,
    ElementCount,
    MutationCount,
    ShadowRootCount,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConsoleSeverity {
    Warning,
    Error,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConsoleErrorKind {
    BrowserLog,
    JavaScriptError,
    JavaScriptAssertion,
    UncaughtException,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PerformanceMetric {
    DomContentLoaded,
    MainThreadTask,
    MainThreadScript,
}

impl PerformanceMetric {
    pub fn max_milliseconds(self) -> u16 {
        match self {
            // A duration since this document's navigation start can precede authorization.
            Self::DomContentLoaded => 60_000,
            // These deltas span a subset of the authorized 1.8-second window.
            Self::MainThreadTask | Self::MainThreadScript => 1800,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NetworkResourceKind {
    Document,
    Script,
    Style,
    Image,
    Media,
    Other,
}

/// Coarse status class rather than a URL, status text or raw headers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NetworkOutcome {
    Informational,
    Success,
    Redirect,
    ClientError,
    ServerError,
    ConnectionFailure,
    /// A CDP loadingFailed event may also represent intentional cancellation.
    /// Without reading its sensitive event payload, do not imply a transport
    /// failure or a completed request.
    FailedOrCancelled,
    Unknown,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LatencyBucket {
    Under100Milliseconds,
    Under500Milliseconds,
    Under2Seconds,
    TwoSecondsOrMore,
    Unavailable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SanitizedFact {
    Dom {
        category: DomCategory,
        count: u16,
    },
    Console {
        severity: ConsoleSeverity,
        count: u16,
    },
    ConsoleError {
        kind: ConsoleErrorKind,
        count: u16,
    },
    Performance {
        metric: PerformanceMetric,
        milliseconds: u16,
    },
    Network {
        resource: NetworkResourceKind,
        outcome: NetworkOutcome,
        latency: LatencyBucket,
        count: u16,
    },
}

impl SanitizedFact {
    fn bounded(self) -> bool {
        let count = match self {
            Self::Dom { count, .. }
            | Self::Console { count, .. }
            | Self::ConsoleError { count, .. }
            | Self::Network { count, .. } => count,
            Self::Performance {
                metric,
                milliseconds,
            } => return milliseconds <= metric.max_milliseconds(),
        };
        count <= MAX_EVENT_COUNT
    }
}

/// Numeric time since this one granted observation began. This is *not* a
/// wall-clock timestamp, which could accidentally correlate identity.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SafeEvent {
    pub elapsed_ms: u32,
    pub fact: SanitizedFact,
}

/// This report is deliberately free of arbitrary strings and raw metadata.
/// Producing one is not permission to send it to a model. The trusted Work
/// layer must enforce explicit provider disclosure consent separately.
#[derive(Debug, Eq, PartialEq)]
pub struct SafeReport {
    pub events: Vec<SafeEvent>,
    pub dropped_at_capacity: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EvidenceRefusal {
    NotAuthorized,
    InvalidCount,
    Full,
}

/// One in-memory, non-serializable buffer joined to a native Observe receipt.
/// It is never exposed through IPC. Every append and report delivery checks
/// the **current native snapshot** via the owning ObserveAuthority. Any
/// failed authorization wipes already-buffered evidence permanently.
pub struct EvidenceBuffer {
    receipt: ObserveReceipt,
    started: Instant,
    events: Vec<SafeEvent>,
    dropped_at_capacity: u16,
    retired: bool,
}

impl EvidenceBuffer {
    pub fn begin(
        authority: &mut ObserveAuthority,
        receipt: ObserveReceipt,
        current: Option<BrowseDocument>,
        now: Instant,
    ) -> Result<Self, EvidenceRefusal> {
        if !authority.admits(receipt, current, now) {
            return Err(EvidenceRefusal::NotAuthorized);
        }
        Ok(Self {
            receipt,
            started: now,
            events: Vec::with_capacity(8),
            dropped_at_capacity: 0,
            retired: false,
        })
    }

    fn guard(
        &mut self,
        authority: &mut ObserveAuthority,
        current: Option<BrowseDocument>,
        now: Instant,
    ) -> Result<u32, EvidenceRefusal> {
        if self.retired {
            return Err(EvidenceRefusal::NotAuthorized);
        }
        if !authority.admits(self.receipt, current, now) || now < self.started {
            self.retire();
            return Err(EvidenceRefusal::NotAuthorized);
        }
        let elapsed = now.duration_since(self.started);
        // Maximum grant duration is 60s; overflow here would indicate
        // malicious/untrusted timing or an implementation bug. Fail closed.
        u32::try_from(elapsed.as_millis())
            .map_err(|_| {
                self.retire();
                EvidenceRefusal::NotAuthorized
            })
            .and_then(|elapsed_ms| {
                if self
                    .events
                    .last()
                    .is_some_and(|event| elapsed_ms < event.elapsed_ms)
                {
                    self.retire();
                    Err(EvidenceRefusal::NotAuthorized)
                } else {
                    Ok(elapsed_ms)
                }
            })
    }

    pub fn record(
        &mut self,
        authority: &mut ObserveAuthority,
        current: Option<BrowseDocument>,
        now: Instant,
        fact: SanitizedFact,
    ) -> Result<(), EvidenceRefusal> {
        let elapsed_ms = self.guard(authority, current, now)?;
        if !fact.bounded() {
            return Err(EvidenceRefusal::InvalidCount);
        }
        if self.events.len() >= MAX_FACTS {
            self.dropped_at_capacity = self.dropped_at_capacity.saturating_add(1);
            return Err(EvidenceRefusal::Full);
        }
        self.events.push(SafeEvent { elapsed_ms, fact });
        Ok(())
    }

    /// Consumes the buffer, requiring **fresh native authority** immediately
    /// before handing the typed result to another trusted layer.
    pub fn finish(
        mut self,
        authority: &mut ObserveAuthority,
        current: Option<BrowseDocument>,
        now: Instant,
    ) -> Result<SafeReport, EvidenceRefusal> {
        self.guard(authority, current, now)?;
        Ok(SafeReport {
            events: std::mem::take(&mut self.events),
            dropped_at_capacity: self.dropped_at_capacity,
        })
    }

    pub fn clear(&mut self) {
        self.events.clear();
        self.dropped_at_capacity = 0;
    }

    fn retire(&mut self) {
        self.clear();
        self.retired = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{ItemId, ProfileId, SpaceId};
    use crate::zeus_observe::{BrowseSource, DirectUserConsent};
    use std::time::Duration;

    fn document() -> BrowseDocument {
        BrowseDocument {
            profile: ProfileId::from(1),
            space: SpaceId::from(2),
            tab: ItemId::from(3),
            window: 4,
            navigation_epoch: 5,
            document_generation: 6,
            source: BrowseSource::Regular,
        }
    }

    fn started() -> (ObserveAuthority, ObserveReceipt, EvidenceBuffer, Instant) {
        let now = Instant::now();
        let mut authority = ObserveAuthority::new();
        let receipt = authority
            .start(
                DirectUserConsent::SelectedBrowseTab,
                document(),
                now,
                Duration::from_secs(30),
            )
            .expect("direct native selection in pure test");
        let buffer = EvidenceBuffer::begin(&mut authority, receipt, Some(document()), now)
            .expect("matching fresh authority");
        (authority, receipt, buffer, now)
    }

    fn error() -> SanitizedFact {
        SanitizedFact::Console {
            severity: ConsoleSeverity::Error,
            count: 1,
        }
    }

    #[test]
    fn records_only_closed_classifications_and_monotonic_relative_time() {
        let (mut authority, _, mut buffer, now) = started();
        buffer
            .record(
                &mut authority,
                Some(document()),
                now + Duration::from_millis(150),
                SanitizedFact::Dom {
                    category: DomCategory::MutationCount,
                    count: 4,
                },
            )
            .unwrap();
        buffer
            .record(
                &mut authority,
                Some(document()),
                now + Duration::from_millis(260),
                error(),
            )
            .unwrap();
        buffer
            .record(
                &mut authority,
                Some(document()),
                now + Duration::from_millis(370),
                SanitizedFact::Network {
                    resource: NetworkResourceKind::Script,
                    outcome: NetworkOutcome::ServerError,
                    latency: LatencyBucket::Under500Milliseconds,
                    count: 1,
                },
            )
            .unwrap();
        let report = buffer
            .finish(
                &mut authority,
                Some(document()),
                now + Duration::from_millis(390),
            )
            .unwrap();
        assert_eq!(report.events.len(), 3);
        assert_eq!(report.events[0].elapsed_ms, 150);
        assert_eq!(report.events[2].elapsed_ms, 370);
        assert!(matches!(
            report.events[1].fact,
            SanitizedFact::Console {
                severity: ConsoleSeverity::Error,
                ..
            }
        ));
    }

    #[test]
    fn no_start_without_a_valid_grant() {
        let (mut authority, receipt, _buffer, now) = started();
        authority.stop();
        assert!(matches!(
            EvidenceBuffer::begin(&mut authority, receipt, Some(document()), now),
            Err(EvidenceRefusal::NotAuthorized)
        ));
    }

    #[test]
    fn navigation_change_revokes_and_clears_buffer_before_append() {
        let (mut authority, _, mut buffer, now) = started();
        buffer
            .record(&mut authority, Some(document()), now, error())
            .unwrap();
        let changed = BrowseDocument {
            navigation_epoch: 100,
            ..document()
        };
        assert_eq!(
            buffer.record(
                &mut authority,
                Some(changed),
                now + Duration::from_millis(10),
                error()
            ),
            Err(EvidenceRefusal::NotAuthorized)
        );
        assert!(buffer.events.is_empty());
        assert_eq!(
            buffer.record(
                &mut authority,
                Some(document()),
                now + Duration::from_millis(20),
                error()
            ),
            Err(EvidenceRefusal::NotAuthorized)
        );
    }

    #[test]
    fn page_close_or_profile_swap_refuses_delivery_even_if_records_were_valid() {
        let (mut authority, _, mut buffer, now) = started();
        buffer
            .record(&mut authority, Some(document()), now, error())
            .unwrap();
        assert_eq!(
            buffer.finish(&mut authority, None, now + Duration::from_millis(10)),
            Err(EvidenceRefusal::NotAuthorized)
        );
        let (mut authority, _, mut buffer, now) = started();
        buffer
            .record(&mut authority, Some(document()), now, error())
            .unwrap();
        let swapped = BrowseDocument {
            profile: ProfileId::from(9),
            ..document()
        };
        assert_eq!(
            buffer.finish(
                &mut authority,
                Some(swapped),
                now + Duration::from_millis(10)
            ),
            Err(EvidenceRefusal::NotAuthorized)
        );
    }

    #[test]
    fn explicit_stop_refuses_delivery_and_never_reveals_retired_events() {
        let (mut authority, _, mut buffer, now) = started();
        buffer
            .record(&mut authority, Some(document()), now, error())
            .unwrap();
        authority.stop();
        assert_eq!(
            buffer.finish(&mut authority, Some(document()), now),
            Err(EvidenceRefusal::NotAuthorized)
        );
    }

    #[test]
    fn expired_grant_refuses_delivery() {
        let (mut authority, _, mut buffer, now) = started();
        buffer
            .record(&mut authority, Some(document()), now, error())
            .unwrap();
        assert_eq!(
            buffer.finish(
                &mut authority,
                Some(document()),
                now + Duration::from_secs(30)
            ),
            Err(EvidenceRefusal::NotAuthorized)
        );
    }

    #[test]
    fn count_limit_is_checked_before_accepting_data() {
        let (mut authority, _, mut buffer, now) = started();
        let oversized = SanitizedFact::Dom {
            category: DomCategory::ElementCount,
            count: MAX_EVENT_COUNT + 1,
        };
        assert_eq!(
            buffer.record(&mut authority, Some(document()), now, oversized),
            Err(EvidenceRefusal::InvalidCount)
        );
        assert!(buffer.events.is_empty());
    }

    #[test]
    fn new_metric_bounds_reject_an_out_of_window_or_over_capacity_fact() {
        let (mut authority, _, mut buffer, now) = started();
        for fact in [
            SanitizedFact::ConsoleError {
                kind: ConsoleErrorKind::UncaughtException,
                count: MAX_EVENT_COUNT + 1,
            },
            SanitizedFact::Performance {
                metric: PerformanceMetric::DomContentLoaded,
                milliseconds: 60_001,
            },
            SanitizedFact::Performance {
                metric: PerformanceMetric::MainThreadTask,
                milliseconds: 1801,
            },
        ] {
            assert_eq!(
                buffer.record(&mut authority, Some(document()), now, fact),
                Err(EvidenceRefusal::InvalidCount)
            );
        }
        assert!(buffer.events.is_empty());
        assert!(buffer
            .record(
                &mut authority,
                Some(document()),
                now,
                SanitizedFact::Performance {
                    metric: PerformanceMetric::MainThreadScript,
                    milliseconds: 1800,
                },
            )
            .is_ok());
    }

    #[test]
    fn event_capacity_is_hard_bounded_and_does_not_evict_prior_evidence() {
        let (mut authority, _, mut buffer, now) = started();
        for _ in 0..MAX_FACTS {
            buffer
                .record(&mut authority, Some(document()), now, error())
                .unwrap();
        }
        assert_eq!(
            buffer.record(&mut authority, Some(document()), now, error()),
            Err(EvidenceRefusal::Full)
        );
        let report = buffer
            .finish(&mut authority, Some(document()), now)
            .unwrap();
        assert_eq!(report.events.len(), MAX_FACTS);
        assert_eq!(report.dropped_at_capacity, 1);
    }

    #[test]
    fn earlier_timestamp_refused_to_prevent_timing_replay() {
        let (mut authority, _, mut buffer, now) = started();
        assert_eq!(
            buffer.record(
                &mut authority,
                Some(document()),
                now - Duration::from_millis(1),
                error()
            ),
            Err(EvidenceRefusal::NotAuthorized)
        );
        assert!(buffer.events.is_empty());
    }

    #[test]
    fn out_of_order_producer_event_retires_buffer_without_leaking_data() {
        let (mut authority, _, mut buffer, now) = started();
        buffer
            .record(
                &mut authority,
                Some(document()),
                now + Duration::from_millis(250),
                error(),
            )
            .unwrap();
        assert_eq!(
            buffer.record(
                &mut authority,
                Some(document()),
                now + Duration::from_millis(150),
                error()
            ),
            Err(EvidenceRefusal::NotAuthorized)
        );
        assert!(buffer.events.is_empty());
        assert_eq!(
            buffer.record(
                &mut authority,
                Some(document()),
                now + Duration::from_millis(300),
                error()
            ),
            Err(EvidenceRefusal::NotAuthorized)
        );
    }

    #[test]
    fn no_untrusted_text_url_headers_or_raw_web_data_members_exist() {
        let (mut authority, _, mut buffer, now) = started();
        buffer
            .record(&mut authority, Some(document()), now, error())
            .unwrap();
        let report = buffer
            .finish(&mut authority, Some(document()), now)
            .unwrap();
        let diagnostic = format!("{report:?}");
        assert!(!diagnostic.contains("http"));
        assert!(!diagnostic.contains("Cookie"));
        assert!(!diagnostic.contains("Authorization"));
    }
}
