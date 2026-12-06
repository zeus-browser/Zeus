//! Zeus Native QA's Work-owned observation lifetime. A fixed, consented
//! WebView2 sampler serves local Work QA and, after separate
//! disclosure authorization, the existing Work diagnosis tool. It exposes
//! no arbitrary page reader or external port.
//!
//! Work owns this controller, not a page, extension or Svelte component.
//! Until a native Shell actor can attest an actual selected regular tab and
//! the owner has qualified the Windows Work/identity prerequisites, the
//! production build intentionally has no way to issue a new Observe grant.

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant};

use zephium_app::ZeusSelectedBrowseScope;
use zephium_core::ids::ProfileId;
use zephium_core::ports::engine::EngineEvent;
use zephium_core::zeus_evidence::{
    ConsoleErrorKind, ConsoleSeverity, DomCategory, EvidenceBuffer, LatencyBucket, NetworkOutcome,
    NetworkResourceKind, PerformanceMetric, SafeReport, SanitizedFact,
};
use zephium_core::zeus_observe::{
    BrowseDocument, BrowseSource, DirectUserConsent, ObserveAuthority, ObserveReceipt,
};
use zephium_engine::ZeusNativeDocumentWitness;
use zephium_ipc::Projection;

pub(crate) struct DiagnosticSnapshot {
    pub(crate) report: SafeReport,
    pub(crate) developer_telemetry: Option<serde_json::Value>,
}

// These are *individual* bounded actor/host requests, not a transaction.
// Repeating both witnesses does not make a future grant race-free: a
// privileged native document-change event gate is still mandatory.
const PROBE_WAIT: Duration = Duration::from_millis(350);
// A short local-only lease. Only the fixed QA diagnostic sample may
// consume its receipt; no provider or arbitrary page reader can consume it.
const LOCAL_LEASE_LIFETIME: Duration = Duration::from_secs(30);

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
            | Projection::Profiles(_)
            | Projection::RuntimeStatus(_)
    )
}

#[derive(Clone, Copy)]
enum ProbeScope {
    /// Before the first trusted Shell reply, any risky event must cancel.
    Unknown,
    /// Only the Shell actor can name this selected native tab and profile.
    Selected(ZeusSelectedBrowseScope),
}

pub(crate) fn engine_scope_affected(
    event: &EngineEvent,
    selected: Option<ZeusSelectedBrowseScope>,
) -> bool {
    engine_event_affects(
        event,
        selected.map_or(ProbeScope::Unknown, ProbeScope::Selected),
    )
}

pub(crate) fn shell_scope_affected(
    projection: &Projection,
    selected: Option<ZeusSelectedBrowseScope>,
    explicit_tab: bool,
) -> bool {
    shell_event_affects_target(
        projection,
        selected.map_or(ProbeScope::Unknown, ProbeScope::Selected),
        explicit_tab,
    )
}

/// A native-engine event may affect one tab, one profile, one window or the
/// entire engine. The event is never forwarded or logged to the Work model.
fn engine_event_affects(event: &EngineEvent, scope: ProbeScope) -> bool {
    if !invalidates_engine_preflight(event) {
        return false;
    }
    let ProbeScope::Selected(selected) = scope else {
        return true;
    };
    match event {
        EngineEvent::LoadingChanged { id, .. }
        | EngineEvent::UrlChanged { id, .. }
        | EngineEvent::PresentationPending { id, .. }
        | EngineEvent::PresentationReady { id, .. }
        | EngineEvent::NavigationFailed { id, .. }
        | EngineEvent::NavigationFailureReported { id, .. }
        | EngineEvent::NavigationBlocked { id, .. }
        | EngineEvent::Crashed { id }
        | EngineEvent::ViewCreationFailed { id }
        | EngineEvent::ViewDiscarded { id, .. } => *id == selected.tab,
        EngineEvent::ProfileProcessExited { profile, .. }
        | EngineEvent::ProfileRestartRequired { profile } => *profile == selected.profile,
        EngineEvent::SplitChanged { window, .. } => *window == selected.window,
        // Native runtime restart invalidates every WebView2 session.
        EngineEvent::RuntimeRestartRequired => true,
        _ => true, // fail closed if a new risk event is added in the future
    }
}

#[cfg(test)]
fn shell_event_affects(projection: &Projection, scope: ProbeScope) -> bool {
    shell_event_affects_target(projection, scope, false)
}

fn shell_event_affects_target(
    projection: &Projection,
    scope: ProbeScope,
    explicit_tab: bool,
) -> bool {
    if !invalidates_shell_preflight(projection) {
        return false;
    }
    let ProbeScope::Selected(selected) = scope else {
        return true;
    };
    match projection {
        Projection::Tab(tab) => tab.id == selected.tab.to_string(),
        Projection::Items(items) => {
            let selected_tab = selected.tab.to_string();
            let selected_profile = selected.profile.to_string();
            let selected_space = selected.space.to_string();
            let same_space = items.active_space_id.as_deref() == Some(selected_space.as_str());
            items.profile.as_ref().map(|p| p.id.as_str()) != Some(selected_profile.as_str())
                || items.split_group.is_some()
                || (same_space && !items.tabs.iter().any(|tab| tab.id == selected_tab))
                || (!explicit_tab
                    && (!same_space || items.active.as_deref() != Some(selected_tab.as_str())))
        }
        Projection::Layout(layout) => layout.work_pane.is_some(),
        // Profile summary and runtime status can change the trusted native
        // browsing context without a matching per-tab view update.
        Projection::Profiles(_) | Projection::RuntimeStatus(_) => true,
        _ => true,
    }
}

/// The only temporary candidate owner. Dropping an incomplete async future
/// clears the scope so a cancelled probe cannot block or influence another.
struct ProbeGuard<'a> {
    owner: &'a WorkObserveOwner,
    revision: u64,
}

/// A single, native-owned request from trusted Work chrome. Its generation
/// prevents a pending request from arming after revocation.
pub(crate) struct NativeConsentGuard<'a> {
    owner: &'a WorkObserveOwner,
    revision: u64,
    target: BrowseTarget,
}

impl NativeConsentGuard<'_> {
    pub(crate) fn current(&self) -> bool {
        self.owner.revision_matches(self.revision)
    }
}

impl Drop for NativeConsentGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut state) = self.owner.0.lock() {
            if state.revocations == self.revision {
                state.consent_pending = None;
            }
        }
    }
}

impl ProbeGuard<'_> {
    fn scope(&self, selected: ZeusSelectedBrowseScope) -> bool {
        let Ok(mut state) = self.owner.0.lock() else {
            return false;
        };
        if state.retired || state.revocations != self.revision {
            return false;
        }
        match state.preflight {
            Some(ProbeScope::Unknown) => state.preflight = Some(ProbeScope::Selected(selected)),
            Some(ProbeScope::Selected(previous)) if previous == selected => {}
            _ => return false,
        }
        true
    }

    fn current(&self) -> bool {
        self.owner.revision_matches(self.revision)
    }
}

impl Drop for ProbeGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut state) = self.owner.0.lock() {
            if state.revocations == self.revision {
                state.preflight = None;
            }
        }
    }
}

#[derive(Default)]
struct Session {
    authority: ObserveAuthority,
    evidence: Option<EvidenceBuffer>,
    preflight: Option<ProbeScope>,
    lease: Option<LocalLease>,
    consent_pending: Option<PendingConsent>,
    live_permit: Option<Arc<AtomicBool>>,
    /// Invalidates an in-flight read-only preflight immediately on Stop.
    revocations: u64,
    retired: bool,
}

#[derive(Clone, Copy)]
struct PendingConsent {
    target: BrowseTarget,
    requires_control: bool,
}

#[derive(Clone, Copy)]
struct LocalLease {
    document: BrowseDocument,
    scope: ZeusSelectedBrowseScope,
    receipt: ObserveReceipt,
    expires_at: Instant,
    target: BrowseTarget,
}

/// Native-only timer identity. Never serialize or forward this to a WebView,
/// frontend, Work actor or provider. The receipt prevents an old timer from
/// retiring a newer lease, even if their deadlines happen to be identical.
#[derive(Clone, Copy)]
pub(crate) struct LocalLeaseExpiry {
    receipt: ObserveReceipt,
    deadline: Instant,
}

impl LocalLeaseExpiry {
    pub(crate) fn deadline(self) -> Instant {
        self.deadline
    }
}

/// Native-only single Work owner. Closing Work or turning AI/Work OFF clears
/// all buffered evidence and permanently retires any previously issued
/// receipt, even when the document's URL returns to the same value.
#[derive(Default)]
pub(crate) struct WorkObserveOwner(Mutex<Session>);

#[derive(Clone, Copy)]
pub(crate) enum BrowseTarget {
    Selected {
        require_foreground: bool,
    },
    Tab {
        profile: ProfileId,
        tab: zephium_core::ids::ItemId,
    },
}

impl BrowseTarget {
    pub(crate) fn explicit_tab(self) -> bool {
        matches!(self, Self::Tab { .. })
    }

    fn require_foreground(self) -> bool {
        matches!(
            self,
            Self::Selected {
                require_foreground: true
            }
        )
    }

    pub(crate) async fn query_tab_scope(
        self,
        shell: &zephium_app::Handle,
    ) -> Option<ZeusSelectedBrowseScope> {
        let reply = match self {
            Self::Selected { require_foreground } => {
                shell.zeus_selected_browse_scope_with_readiness(require_foreground, true)
            }
            Self::Tab { profile, tab } => {
                shell.zeus_browse_scope_for_tab_with_readiness(profile, tab, true)
            }
        };
        receive_shell(reply).await
    }

    pub(crate) async fn query(
        self,
        shell: &zephium_app::Handle,
    ) -> Option<ZeusSelectedBrowseScope> {
        match self {
            Self::Selected { require_foreground } => query_shell(shell, require_foreground).await,
            Self::Tab { profile, tab } => {
                receive_shell(shell.zeus_browse_scope_for_tab(profile, tab)).await
            }
        }
    }
}

impl WorkObserveOwner {
    /// Serialize explicit arm requests across native document attestation.
    pub(crate) fn begin_native_consent(&self) -> Option<NativeConsentGuard<'_>> {
        self.begin_consent(
            BrowseTarget::Selected {
                require_foreground: true,
            },
            false,
        )
    }

    pub(crate) fn begin_live_tool_consent(
        &self,
        target: BrowseTarget,
    ) -> Option<NativeConsentGuard<'_>> {
        self.begin_consent(target, target.explicit_tab())
    }

    pub(crate) fn begin_tab_list_consent(
        &self,
        target: BrowseTarget,
    ) -> Option<NativeConsentGuard<'_>> {
        self.begin_consent(target, true)
    }

    fn begin_consent(
        &self,
        target: BrowseTarget,
        requires_control: bool,
    ) -> Option<NativeConsentGuard<'_>> {
        let mut state = self.0.lock().ok()?;
        if state.retired
            || state.consent_pending.is_some()
            || state.preflight.is_some()
            || state.lease.is_some()
        {
            return None;
        }
        state.consent_pending = Some(PendingConsent {
            target,
            requires_control,
        });
        Some(NativeConsentGuard {
            owner: self,
            revision: state.revocations,
            target,
        })
    }

    /// Revoke foreground-only requests and leases on focus loss.
    pub(crate) fn stop_on_window_focus_loss(&self) -> bool {
        let Ok(mut state) = self.0.lock() else {
            // A poisoned authority is never usable; cancel defensively.
            return true;
        };
        let had_lease = state.lease.is_some();
        if state
            .consent_pending
            .is_some_and(|consent| !consent.target.require_foreground())
            || state
                .lease
                .is_some_and(|lease| !lease.target.require_foreground())
        {
            return false;
        }
        if had_lease || state.preflight.is_some() || state.consent_pending.is_some() {
            Self::revoke(&mut state);
        }
        had_lease
    }

    fn begin_preflight(&self) -> Option<ProbeGuard<'_>> {
        let mut state = self.0.lock().ok()?;
        if state.retired || state.preflight.is_some() {
            return None;
        }
        state.preflight = Some(state.lease.map_or(ProbeScope::Unknown, |lease| {
            ProbeScope::Selected(lease.scope)
        }));
        Some(ProbeGuard {
            owner: self,
            revision: state.revocations,
        })
    }

    /// Event callbacks run before forwarding native changes to Shell/UI.
    /// Both in-flight candidates and locally armed leases are revoked on
    /// selected native lifecycle events. Return whether the diagnostic
    /// collector must also be cancelled on its own WebView2 STA.
    pub(crate) fn engine_event(&self, event: &EngineEvent) -> bool {
        let Ok(mut state) = self.0.lock() else {
            return true;
        };
        let invalidated = state
            .preflight
            .is_some_and(|scope| engine_event_affects(event, scope))
            || state.lease.is_some_and(|lease| {
                engine_event_affects(event, ProbeScope::Selected(lease.scope))
            });
        if invalidated {
            Self::revoke(&mut state);
        }
        invalidated
    }

    pub(crate) fn shell_projection(&self, projection: &Projection) -> bool {
        let Ok(mut state) = self.0.lock() else {
            return true;
        };
        let invalidated = state.preflight.is_some_and(|scope| {
            let explicit = state
                .lease
                .map(|lease| lease.target)
                .or(state.consent_pending.map(|consent| consent.target))
                .is_some_and(BrowseTarget::explicit_tab);
            shell_event_affects_target(projection, scope, explicit)
        }) || state.lease.is_some_and(|lease| {
            shell_event_affects_target(
                projection,
                ProbeScope::Selected(lease.scope),
                lease.target.explicit_tab(),
            )
        });
        if invalidated {
            Self::revoke(&mut state);
        }
        invalidated
    }

    fn revoke(state: &mut Session) {
        if let Some(permit) = state.live_permit.take() {
            permit.store(true, Ordering::Release);
        }
        state.authority.stop();
        state.evidence = None;
        state.preflight = None;
        state.lease = None;
        state.consent_pending = None;
        match state.revocations.checked_add(1) {
            Some(next) => state.revocations = next,
            None => state.retired = true,
        }
    }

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
            Self::revoke(&mut session);
        }
    }

    pub(crate) fn stop_tab_tools(&self) -> bool {
        let Ok(mut state) = self.0.lock() else {
            return true;
        };
        let had_explicit_lease = state.lease.is_some_and(|lease| lease.target.explicit_tab());
        if had_explicit_lease
            || state
                .consent_pending
                .is_some_and(|consent| consent.requires_control)
        {
            Self::revoke(&mut state);
        }
        had_explicit_lease
    }

    /// The future native navigation/close/profile actor can call this before
    /// delivering any event. `None` is not a reusable observed document.
    #[allow(dead_code)] // Not wired until Shell attests navigation generations.
    pub(crate) fn invalidate_if_changed(&self, current: Option<BrowseDocument>) {
        if let Ok(mut session) = self.0.lock() {
            session.authority.invalidate_if_changed(current);
            // Retain no buffered metadata on any unexpected native transition.
            Self::revoke(&mut session);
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
        require_foreground: bool,
    ) -> Option<BrowseDocument> {
        self.preflight_target(shell, engine, BrowseTarget::Selected { require_foreground })
            .await
    }

    pub(crate) async fn preflight_target(
        &self,
        shell: &zephium_app::Handle,
        engine: &zephium_engine::WebviewEngine,
        target: BrowseTarget,
    ) -> Option<BrowseDocument> {
        let guard = self.begin_preflight()?;
        Self::attest_selected(&guard, shell, engine, target).await
    }

    /// Re-attest the preflighted document before arming. Hold the revision
    /// guard through issuance under the same Work owner mutex.
    pub(crate) async fn arm_selected(
        &self,
        shell: &zephium_app::Handle,
        engine: &zephium_engine::WebviewEngine,
        consent: &NativeConsentGuard<'_>,
        preflight_document: BrowseDocument,
        budget: Option<Duration>,
    ) -> Option<LocalLeaseExpiry> {
        if !consent.current() {
            return None;
        }
        let Some(guard) = self.begin_preflight() else {
            return None;
        };
        if guard.revision != consent.revision {
            return None;
        }
        let Some(candidate) = Self::attest_selected(&guard, shell, engine, consent.target).await
        else {
            return None;
        };
        self.arm_after_consent(
            consent,
            &guard,
            preflight_document,
            candidate,
            Instant::now(),
            budget.unwrap_or_default().max(LOCAL_LEASE_LIFETIME),
        )
    }

    fn arm_after_consent(
        &self,
        consent: &NativeConsentGuard<'_>,
        guard: &ProbeGuard<'_>,
        preflight_document: BrowseDocument,
        candidate: BrowseDocument,
        now: Instant,
        lifetime: Duration,
    ) -> Option<LocalLeaseExpiry> {
        if candidate != preflight_document || !consent.current() {
            return None;
        }
        self.arm_attested(guard, candidate, now, lifetime)
    }

    fn arm_attested(
        &self,
        guard: &ProbeGuard<'_>,
        document: BrowseDocument,
        now: Instant,
        lifetime: Duration,
    ) -> Option<LocalLeaseExpiry> {
        let Ok(mut state) = self.0.lock() else {
            return None;
        };
        if state.retired || state.revocations != guard.revision || state.lease.is_some() {
            return None;
        }
        let Some(ProbeScope::Selected(scope)) = state.preflight else {
            return None;
        };
        if (scope.profile, scope.space, scope.tab, scope.window)
            != (
                document.profile,
                document.space,
                document.tab,
                document.window,
            )
        {
            return None;
        }
        let deadline = now.checked_add(lifetime)?;
        let target = state.consent_pending.map_or(
            BrowseTarget::Selected {
                require_foreground: true,
            },
            |consent| consent.target,
        );
        let Ok(receipt) = state.authority.start(
            if target.explicit_tab() {
                DirectUserConsent::SameProfileBrowseTab
            } else {
                DirectUserConsent::SelectedBrowseTab
            },
            document,
            now,
            lifetime,
        ) else {
            return None;
        };
        state.lease = Some(LocalLease {
            document,
            scope,
            receipt,
            expires_at: deadline,
            target,
        });
        Some(LocalLeaseExpiry { receipt, deadline })
    }

    /// Called by an independently scheduled *native* expiry task, even if
    /// the Work UI was hidden or JS polling stalled. The Work owner mutex
    /// revokes only the exact receipt issued with this timer, never a later
    /// session; no page read or outward signal is involved.
    pub(crate) fn expire_if_matching(&self, ticket: LocalLeaseExpiry, now: Instant) -> bool {
        let Ok(mut state) = self.0.lock() else {
            return false;
        };
        if state.lease.is_some_and(|lease| {
            lease.receipt == ticket.receipt
                && lease.expires_at == ticket.deadline
                && now >= ticket.deadline
        }) {
            Self::revoke(&mut state);
            return true;
        }
        false
    }

    /// Tool-call teardown is scoped to the exact receipt it armed. An older
    /// model future that finishes late must never revoke a newer local
    /// diagnostic or another separately approved tool invocation.
    pub(crate) fn stop_if_matching(&self, ticket: LocalLeaseExpiry) -> bool {
        let Ok(mut state) = self.0.lock() else {
            return true; // Poisoned native owner fails closed.
        };
        if state.lease.is_some_and(|lease| {
            lease.receipt == ticket.receipt && lease.expires_at == ticket.deadline
        }) {
            Self::revoke(&mut state);
            return true;
        }
        false
    }

    pub(crate) fn live_permit(&self, ticket: LocalLeaseExpiry) -> Option<Arc<AtomicBool>> {
        let mut state = self.0.lock().ok()?;
        let lease = state.lease?;
        if lease.receipt != ticket.receipt
            || lease.expires_at != ticket.deadline
            || Instant::now() >= ticket.deadline
            || lease.target.require_foreground()
            || state.live_permit.is_some()
            || state.preflight.is_some()
        {
            return None;
        }
        let permit = Arc::new(AtomicBool::new(false));
        state.live_permit = Some(permit.clone());
        Some(permit)
    }

    /// An informational status check, not a data admission. A positive
    /// response contains no tab ID, receipt, URL or page content. A future
    /// collector MUST recheck the native document in its own delivery path.
    pub(crate) async fn selected_lease_status(
        &self,
        shell: &zephium_app::Handle,
        engine: &zephium_engine::WebviewEngine,
    ) -> bool {
        // Pin the exact local lease to this status request. A pending status
        // callback must never revoke a *new* lease started after Stop.
        let expected = match self.0.lock() {
            Ok(state) => match state.lease {
                Some(lease) => lease,
                None => return false,
            },
            Err(_) => return false,
        };
        let Some(guard) = self.begin_preflight() else {
            // A concurrent status/preflight is not evidence of invalidity.
            return false;
        };
        let candidate = Self::attest_selected(&guard, shell, engine, expected.target).await;
        self.validate_expected_lease(expected, candidate, Instant::now())
    }

    /// Execute a real, read-only native sample under an already-authorized
    /// 30-second local lease. This is NOT consent to send any data to a model.
    /// In particular, the engine's CDP reply is provisional until a second
    /// trusted Shell/engine attestation and an authority check under the same
    /// Work-owner mutex. A Stop/navigation/expiry during the sample discards
    /// everything and never creates a report.
    pub(crate) async fn selected_diagnostic_snapshot(
        &self,
        shell: &zephium_app::Handle,
        engine: &zephium_engine::WebviewEngine,
        full: bool,
    ) -> Option<DiagnosticSnapshot> {
        let expected = {
            let state = self.0.lock().ok()?;
            state
                .lease
                .filter(|lease| lease.target.require_foreground())?
        };
        let guard = self.begin_preflight()?;
        let before = Self::attest_selected(&guard, shell, engine, expected.target).await?;
        if before != expected.document || !guard.current() {
            return None;
        }

        let (send, receive) = tokio::sync::oneshot::channel();
        engine.zeus_native_diagnostic_snapshot(
            expected.scope.tab,
            expected.scope.profile,
            expected.document.navigation_epoch,
            move |counts| {
                let _ = send.send(counts);
            },
        );
        // A dead WebView2 STA or absent CDP response can never hold Work's
        // lease open or cause a report to be issued after its expiry.
        let telemetry = async {
            if !full || !guard.current() {
                return None;
            }
            let deadline = Instant::now() + Duration::from_secs(2);
            let (send, receive) = tokio::sync::oneshot::channel();
            engine.zeus_native_developer_telemetry(
                expected.scope.tab,
                expected.scope.profile,
                expected.document.navigation_epoch,
                deadline,
                move |data| {
                    let _ = send.send(data);
                },
            );
            tokio::time::timeout_at(deadline.into(), receive)
                .await
                .ok()?
                .ok()?
        };
        let (counts, developer_telemetry) = tokio::join!(
            tokio::time::timeout(Duration::from_secs(4), receive),
            telemetry
        );
        let counts = counts.ok()?.ok()??;
        let after = Self::attest_selected(&guard, shell, engine, expected.target).await?;
        if after != expected.document || !guard.current() {
            return None;
        }
        Some(DiagnosticSnapshot {
            report: self.finish_snapshot(expected, counts, Instant::now())?,
            developer_telemetry,
        })
    }

    fn finish_snapshot(
        &self,
        expected: LocalLease,
        counts: zephium_engine::ZeusDiagnosticCounts,
        now: Instant,
    ) -> Option<SafeReport> {
        let mut state = self.0.lock().ok()?;
        let lease = state.lease?;
        if lease.receipt != expected.receipt
            || lease.document != expected.document
            || now >= lease.expires_at
            || state.retired
        {
            return None;
        }
        let mut evidence = EvidenceBuffer::begin(
            &mut state.authority,
            lease.receipt,
            Some(lease.document),
            now,
        )
        .ok()?;
        if let Some(nodes) = counts.dom_nodes {
            evidence
                .record(
                    &mut state.authority,
                    Some(lease.document),
                    now,
                    SanitizedFact::Dom {
                        category: DomCategory::NodeCount,
                        count: nodes,
                    },
                )
                .ok()?;
        }
        for (severity, count) in [
            (ConsoleSeverity::Warning, counts.console_warnings),
            (ConsoleSeverity::Error, counts.console_errors),
        ] {
            if let Some(count) = count {
                evidence
                    .record(
                        &mut state.authority,
                        Some(lease.document),
                        now,
                        SanitizedFact::Console { severity, count },
                    )
                    .ok()?;
            }
        }
        for (kind, count) in [
            (ConsoleErrorKind::BrowserLog, counts.browser_log_errors),
            (
                ConsoleErrorKind::JavaScriptError,
                counts.javascript_console_errors,
            ),
            (
                ConsoleErrorKind::JavaScriptAssertion,
                counts.javascript_console_assertions,
            ),
            (
                ConsoleErrorKind::UncaughtException,
                counts.uncaught_exceptions,
            ),
        ] {
            if let Some(count) = count {
                evidence
                    .record(
                        &mut state.authority,
                        Some(lease.document),
                        now,
                        SanitizedFact::ConsoleError { kind, count },
                    )
                    .ok()?;
            }
        }
        for (metric, milliseconds) in [
            (
                PerformanceMetric::DomContentLoaded,
                counts.dom_content_loaded_ms,
            ),
            (
                PerformanceMetric::MainThreadTask,
                counts.main_thread_task_ms,
            ),
            (
                PerformanceMetric::MainThreadScript,
                counts.main_thread_script_ms,
            ),
        ] {
            if let Some(milliseconds) = milliseconds {
                evidence
                    .record(
                        &mut state.authority,
                        Some(lease.document),
                        now,
                        SanitizedFact::Performance {
                            metric,
                            milliseconds,
                        },
                    )
                    .ok()?;
            }
        }
        // These are separate event totals with no resource subtype, request
        // identity or latency. In particular HTTP errors aren't loadingFailed.
        for (outcome, count) in [
            (NetworkOutcome::Unknown, counts.network_requests),
            (
                NetworkOutcome::FailedOrCancelled,
                counts.network_loading_failed_events,
            ),
            (
                NetworkOutcome::ClientError,
                counts.network_http_4xx_responses,
            ),
            (
                NetworkOutcome::ServerError,
                counts.network_http_5xx_responses,
            ),
        ] {
            if let Some(count) = count {
                evidence
                    .record(
                        &mut state.authority,
                        Some(lease.document),
                        now,
                        SanitizedFact::Network {
                            resource: NetworkResourceKind::Other,
                            outcome,
                            latency: LatencyBucket::Unavailable,
                            count,
                        },
                    )
                    .ok()?;
            }
        }
        evidence
            .finish(&mut state.authority, Some(lease.document), now)
            .ok()
    }

    #[cfg(test)]
    fn validate_local_lease(&self, candidate: Option<BrowseDocument>, now: Instant) -> bool {
        let expected = match self.0.lock() {
            Ok(state) => match state.lease {
                Some(lease) => lease,
                None => return false,
            },
            Err(_) => return false,
        };
        self.validate_expected_lease(expected, candidate, now)
    }

    /// Status checks can overlap Stop, a fresh Start, or UI unmount. Never
    /// invalidate a newer authority using an older request's snapshot.
    fn validate_expected_lease(
        &self,
        expected: LocalLease,
        candidate: Option<BrowseDocument>,
        now: Instant,
    ) -> bool {
        let Ok(mut state) = self.0.lock() else {
            return false;
        };
        let Some(lease) = state.lease else {
            return false;
        };
        if lease.receipt != expected.receipt {
            return false;
        }
        if candidate != Some(lease.document)
            || !state.authority.admits(lease.receipt, candidate, now)
        {
            Self::revoke(&mut state);
            return false;
        }
        true
    }

    async fn attest_selected(
        guard: &ProbeGuard<'_>,
        shell: &zephium_app::Handle,
        engine: &zephium_engine::WebviewEngine,
        target: BrowseTarget,
    ) -> Option<BrowseDocument> {
        let first = target.query(shell).await?;
        if !guard.scope(first) {
            return None;
        }
        let first_native = query_engine(engine, first).await?;
        let second = target.query(shell).await?;
        if second != first {
            return None;
        }
        let second_native = query_engine(engine, second).await?;
        let third = target.query(shell).await?;
        let candidate = join_read_only(first, first_native, second, second_native, third)?;
        guard.current().then_some(candidate)
    }
}

pub(crate) async fn query_shell(
    shell: &zephium_app::Handle,
    require_foreground: bool,
) -> Option<ZeusSelectedBrowseScope> {
    receive_shell(shell.zeus_selected_browse_scope(require_foreground)).await
}

pub(crate) async fn receive_shell<T: Send + 'static>(
    receive: std::sync::mpsc::Receiver<Option<T>>,
) -> Option<T> {
    tauri::async_runtime::spawn_blocking(move || receive.recv_timeout(PROBE_WAIT).ok().flatten())
        .await
        .ok()
        .flatten()
}

pub(crate) async fn query_engine(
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
    fn consent_cannot_arm_a_different_committed_document() {
        let owner = WorkObserveOwner::default();
        let consent = owner.begin_native_consent().unwrap();
        let guard = owner.begin_preflight().unwrap();
        assert!(guard.scope(shell_scope()));
        let now = Instant::now();
        let before = document();
        let after = BrowseDocument {
            navigation_epoch: before.navigation_epoch + 1,
            ..before
        };
        assert!(owner
            .arm_after_consent(&consent, &guard, before, after, now, LOCAL_LEASE_LIFETIME)
            .is_none());
        assert!(owner.0.lock().unwrap().lease.is_none());
        assert!(owner
            .arm_after_consent(&consent, &guard, before, before, now, LOCAL_LEASE_LIFETIME)
            .is_some());
    }

    #[test]
    fn native_consent_is_single_use_and_stop_invalidates_late_completion() {
        let owner = WorkObserveOwner::default();
        let gate = owner
            .begin_native_consent()
            .expect("one pending consent request");
        assert!(gate.current());
        assert!(
            owner.begin_native_consent().is_none(),
            "only one concurrent arm request"
        );
        owner.stop();
        assert!(!gate.current(), "a late completion must not undo Stop");
        drop(gate);
        let next = owner
            .begin_native_consent()
            .expect("new explicit attempt allowed");
        assert!(next.current());
    }

    #[test]
    fn focus_loss_revokes_pending_consent_and_cancels_an_active_lease() {
        let owner = WorkObserveOwner::default();
        let gate = owner.begin_native_consent().unwrap();
        assert!(
            !owner.stop_on_window_focus_loss(),
            "pending consent has no sample to cancel"
        );
        assert!(!gate.current(), "focus loss must invalidate the request");
        drop(gate);

        let now = Instant::now();
        let guard = owner.begin_preflight().unwrap();
        assert!(guard.scope(shell_scope()));
        assert!(owner
            .arm_attested(&guard, document(), now, LOCAL_LEASE_LIFETIME)
            .is_some());
        drop(guard);
        assert!(
            owner.stop_on_window_focus_loss(),
            "an authorized live sample needs its native STA cancellation"
        );
        assert!(owner.0.lock().unwrap().lease.is_none());
    }

    #[test]
    fn live_tool_consent_and_lease_survive_focus_loss_but_stop_revokes_them() {
        let owner = WorkObserveOwner::default();
        let consent = owner
            .begin_live_tool_consent(BrowseTarget::Selected {
                require_foreground: false,
            })
            .unwrap();
        let guard = owner.begin_preflight().unwrap();
        assert!(guard.scope(shell_scope()));
        assert!(!owner.stop_on_window_focus_loss());
        assert!(consent.current());
        assert!(guard.current());

        let document = document();
        let now = Instant::now();
        let expiry = owner
            .arm_after_consent(
                &consent,
                &guard,
                document,
                document,
                now,
                Duration::from_secs(65),
            )
            .unwrap();
        drop(guard);
        assert_eq!(expiry.deadline(), now + Duration::from_secs(65));
        let permit = owner.live_permit(expiry).unwrap();
        assert!(!owner.stop_on_window_focus_loss());
        assert!(!permit.load(Ordering::Acquire));
        owner.stop();
        assert!(!consent.current());
        assert!(permit.load(Ordering::Acquire));
    }

    #[test]
    fn idle_or_read_only_preflight_focus_loss_cannot_cancel_a_future_sample() {
        let owner = WorkObserveOwner::default();
        assert!(
            !owner.stop_on_window_focus_loss(),
            "idle means no CDP sample"
        );
        let candidate = owner.begin_preflight().expect("read-only preflight");
        assert!(candidate.scope(shell_scope()));
        assert!(
            !owner.stop_on_window_focus_loss(),
            "a preflight is not an active native CDP sample"
        );
        assert!(!candidate.current(), "the preflight must still be revoked");
        drop(candidate);
        assert!(
            owner.begin_native_consent().is_some(),
            "a fresh explicit consent remains possible"
        );
    }

    #[test]
    fn native_metric_snapshot_is_numeric_only_and_stop_or_expiry_denies_delivery() {
        let owner = WorkObserveOwner::default();
        let now = Instant::now();
        let guard = owner.begin_preflight().expect("fresh local preflight");
        assert!(guard.scope(shell_scope()));
        let _expiry = owner
            .arm_attested(&guard, document(), now, LOCAL_LEASE_LIFETIME)
            .expect("synthetic native lease");
        drop(guard);
        let lease = owner.0.lock().unwrap().lease.unwrap();
        let counts = zephium_engine::ZeusDiagnosticCounts {
            dom_nodes: Some(83),
            console_warnings: Some(2),
            console_errors: Some(1),
            uncaught_exceptions: Some(1),
            main_thread_task_ms: Some(37),
            network_requests: Some(17),
            network_loading_failed_events: Some(3),
            network_http_4xx_responses: Some(1),
            ..Default::default()
        };
        let report = owner
            .finish_snapshot(lease, counts, now + Duration::from_millis(30))
            .expect("same native receipt and document");
        assert_eq!(report.events.len(), 8);
        assert_eq!(
            report.events[0].fact,
            SanitizedFact::Dom {
                category: DomCategory::NodeCount,
                count: 83,
            }
        );
        assert_eq!(
            report.events[1].fact,
            SanitizedFact::Console {
                severity: ConsoleSeverity::Warning,
                count: 2
            }
        );
        assert_eq!(
            report.events[2].fact,
            SanitizedFact::Console {
                severity: ConsoleSeverity::Error,
                count: 1
            }
        );
        assert_eq!(
            report.events[3].fact,
            SanitizedFact::ConsoleError {
                kind: ConsoleErrorKind::UncaughtException,
                count: 1,
            }
        );
        assert_eq!(
            report.events[4].fact,
            SanitizedFact::Performance {
                metric: PerformanceMetric::MainThreadTask,
                milliseconds: 37,
            }
        );
        assert_eq!(
            report.events[5].fact,
            SanitizedFact::Network {
                resource: NetworkResourceKind::Other,
                outcome: NetworkOutcome::Unknown,
                latency: LatencyBucket::Unavailable,
                count: 17,
            }
        );
        assert_eq!(
            report.events[6].fact,
            SanitizedFact::Network {
                resource: NetworkResourceKind::Other,
                outcome: NetworkOutcome::FailedOrCancelled,
                latency: LatencyBucket::Unavailable,
                count: 3,
            }
        );
        assert_eq!(
            report.events[7].fact,
            SanitizedFact::Network {
                resource: NetworkResourceKind::Other,
                outcome: NetworkOutcome::ClientError,
                latency: LatencyBucket::Unavailable,
                count: 1,
            }
        );
        owner.stop();
        assert!(owner
            .finish_snapshot(lease, counts, now + Duration::from_millis(40))
            .is_none());

        let second = WorkObserveOwner::default();
        let guard = second.begin_preflight().unwrap();
        assert!(guard.scope(shell_scope()));
        second
            .arm_attested(&guard, document(), now, LOCAL_LEASE_LIFETIME)
            .unwrap();
        drop(guard);
        let stale = second.0.lock().unwrap().lease.unwrap();
        assert!(second
            .finish_snapshot(stale, counts, now + Duration::from_secs(31))
            .is_none());
    }

    #[test]
    fn stopped_request_does_not_clear_newer_consent_gate() {
        let owner = WorkObserveOwner::default();
        let old = owner.begin_native_consent().unwrap();
        owner.stop();
        let new = owner.begin_native_consent().unwrap();
        drop(old);
        assert!(new.current());
        assert!(owner.begin_native_consent().is_none());
        drop(new);
        assert!(owner.begin_native_consent().is_some());
    }

    #[test]
    fn local_qa_lease_is_bounded_to_one_document_and_expires_at_30_seconds() {
        let owner = WorkObserveOwner::default();
        let now = Instant::now();
        let guard = owner.begin_preflight().expect("single selected probe");
        assert!(guard.scope(shell_scope()));
        assert!(owner
            .arm_attested(&guard, document(), now, LOCAL_LEASE_LIFETIME)
            .is_some());
        drop(guard);
        assert!(owner.validate_local_lease(Some(document()), now + Duration::from_secs(29)));
        assert!(!owner.validate_local_lease(Some(document()), now + Duration::from_secs(30)));
        assert!(owner.0.lock().unwrap().lease.is_none());
        assert!(owner.0.lock().unwrap().evidence.is_none());
    }

    #[test]
    fn native_expiry_timer_revokes_without_any_ui_status_polling() {
        let owner = WorkObserveOwner::default();
        let now = Instant::now();
        let guard = owner.begin_preflight().unwrap();
        assert!(guard.scope(shell_scope()));
        let expiry = owner
            .arm_attested(&guard, document(), now, LOCAL_LEASE_LIFETIME)
            .unwrap();
        drop(guard);
        assert_eq!(expiry.deadline(), now + LOCAL_LEASE_LIFETIME);
        assert!(!owner.expire_if_matching(expiry, now + Duration::from_secs(29)));
        assert!(owner.0.lock().unwrap().lease.is_some());
        assert!(owner.expire_if_matching(expiry, now + Duration::from_secs(30)));
        assert!(owner.0.lock().unwrap().lease.is_none());
        assert!(owner.0.lock().unwrap().evidence.is_none());
        assert!(!owner.expire_if_matching(expiry, now + Duration::from_secs(31)));
    }

    #[test]
    fn expired_old_timer_cannot_revoke_a_new_grant_with_identical_deadline() {
        let owner = WorkObserveOwner::default();
        let now = Instant::now();
        let first = owner.begin_preflight().unwrap();
        assert!(first.scope(shell_scope()));
        let old = owner
            .arm_attested(&first, document(), now, LOCAL_LEASE_LIFETIME)
            .unwrap();
        drop(first);
        owner.stop();
        let second = owner.begin_preflight().unwrap();
        assert!(second.scope(shell_scope()));
        let current = owner
            .arm_attested(&second, document(), now, LOCAL_LEASE_LIFETIME)
            .unwrap();
        drop(second);
        assert_eq!(old.deadline(), current.deadline());
        assert_ne!(old.receipt, current.receipt);
        assert!(!owner.expire_if_matching(old, now + LOCAL_LEASE_LIFETIME));
        assert!(owner.0.lock().unwrap().lease.is_some());
        assert!(owner.expire_if_matching(current, now + LOCAL_LEASE_LIFETIME));
        assert!(owner.0.lock().unwrap().lease.is_none());
    }

    #[test]
    fn stale_model_tool_teardown_cannot_stop_a_new_diagnostic_lease() {
        let owner = WorkObserveOwner::default();
        let now = Instant::now();
        let first = owner.begin_preflight().unwrap();
        assert!(first.scope(shell_scope()));
        let old = owner
            .arm_attested(&first, document(), now, LOCAL_LEASE_LIFETIME)
            .unwrap();
        drop(first);
        assert!(owner.stop_if_matching(old));
        assert!(owner.0.lock().unwrap().lease.is_none());
        let second = owner.begin_preflight().unwrap();
        assert!(second.scope(shell_scope()));
        let new = owner
            .arm_attested(&second, document(), now, LOCAL_LEASE_LIFETIME)
            .unwrap();
        drop(second);
        assert_ne!(old.receipt, new.receipt);
        assert!(!owner.stop_if_matching(old));
        assert!(owner.0.lock().unwrap().lease.is_some());
        assert!(owner.stop_if_matching(new));
        assert!(owner.0.lock().unwrap().lease.is_none());
    }

    #[test]
    fn cancelled_expiry_worker_cannot_reopen_a_stopped_lease() {
        let owner = WorkObserveOwner::default();
        let now = Instant::now();
        let guard = owner.begin_preflight().unwrap();
        assert!(guard.scope(shell_scope()));
        let expiry = owner
            .arm_attested(&guard, document(), now, LOCAL_LEASE_LIFETIME)
            .unwrap();
        drop(guard);
        owner.stop();
        assert!(!owner.expire_if_matching(expiry, now + Duration::from_secs(40)));
        assert!(owner.0.lock().unwrap().lease.is_none());
    }

    #[test]
    fn local_qa_lease_denies_second_start_and_mismatched_document() {
        let owner = WorkObserveOwner::default();
        let now = Instant::now();
        let first = owner.begin_preflight().unwrap();
        assert!(first.scope(shell_scope()));
        assert!(owner
            .arm_attested(&first, document(), now, LOCAL_LEASE_LIFETIME)
            .is_some());
        assert!(owner
            .arm_attested(&first, document(), now, LOCAL_LEASE_LIFETIME)
            .is_none());
        drop(first);
        assert!(!owner.validate_local_lease(
            Some(BrowseDocument {
                navigation_epoch: 99,
                ..document()
            }),
            now,
        ));
        assert!(!owner.validate_local_lease(Some(document()), now));
    }

    #[test]
    fn local_qa_lease_survives_unrelated_tab_event_but_stops_on_selected_navigation() {
        let owner = WorkObserveOwner::default();
        let now = Instant::now();
        let guard = owner.begin_preflight().unwrap();
        assert!(guard.scope(shell_scope()));
        assert!(owner
            .arm_attested(&guard, document(), now, LOCAL_LEASE_LIFETIME)
            .is_some());
        drop(guard);
        owner.engine_event(&EngineEvent::LoadingChanged {
            id: ItemId::from(777),
            loading: true,
        });
        assert!(owner.validate_local_lease(Some(document()), now));
        owner.engine_event(&EngineEvent::LoadingChanged {
            id: shell_scope().tab,
            loading: true,
        });
        assert!(!owner.validate_local_lease(Some(document()), now));
    }

    #[test]
    fn local_qa_lease_stop_during_preflight_cannot_rearm_from_stale_guard() {
        let owner = WorkObserveOwner::default();
        let now = Instant::now();
        let guard = owner.begin_preflight().unwrap();
        assert!(guard.scope(shell_scope()));
        owner.stop();
        assert!(owner
            .arm_attested(&guard, document(), now, LOCAL_LEASE_LIFETIME)
            .is_none());
        drop(guard);
        assert!(owner.0.lock().unwrap().lease.is_none());
    }

    #[test]
    fn local_qa_lease_refuses_wrong_scope_and_leaves_no_receipt() {
        let owner = WorkObserveOwner::default();
        let guard = owner.begin_preflight().unwrap();
        assert!(guard.scope(shell_scope()));
        assert!(owner
            .arm_attested(
                &guard,
                BrowseDocument {
                    tab: ItemId::from(555),
                    ..document()
                },
                Instant::now(),
                LOCAL_LEASE_LIFETIME,
            )
            .is_none());
        drop(guard);
        assert!(owner.0.lock().unwrap().lease.is_none());
    }

    #[test]
    fn stale_status_failure_cannot_revoke_new_lease_after_stop_and_restart() {
        let owner = WorkObserveOwner::default();
        let now = Instant::now();
        let first_guard = owner.begin_preflight().unwrap();
        assert!(first_guard.scope(shell_scope()));
        assert!(owner
            .arm_attested(&first_guard, document(), now, LOCAL_LEASE_LIFETIME)
            .is_some());
        drop(first_guard);
        let first = owner.0.lock().unwrap().lease.unwrap();

        // The first status RPC has already captured this lease, but Stop
        // runs while its async Shell/engine witness requests are in flight.
        owner.stop();
        let next_guard = owner.begin_preflight().unwrap();
        assert!(next_guard.scope(shell_scope()));
        assert!(owner
            .arm_attested(&next_guard, document(), now, LOCAL_LEASE_LIFETIME)
            .is_some());
        drop(next_guard);
        let second = owner.0.lock().unwrap().lease.unwrap();
        assert_ne!(first.receipt, second.receipt);

        // A late invalid or even a late *matching-document* response from
        // the older RPC must not clear or reauthorize the new lease.
        assert!(!owner.validate_expected_lease(first, None, now));
        assert!(!owner.validate_expected_lease(first, Some(document()), now));
        assert!(owner.validate_expected_lease(second, Some(document()), now));
    }

    #[test]
    fn current_status_failure_still_revokes_matching_lease() {
        let owner = WorkObserveOwner::default();
        let now = Instant::now();
        let guard = owner.begin_preflight().unwrap();
        assert!(guard.scope(shell_scope()));
        assert!(owner
            .arm_attested(&guard, document(), now, LOCAL_LEASE_LIFETIME)
            .is_some());
        drop(guard);
        let expected = owner.0.lock().unwrap().lease.unwrap();

        assert!(!owner.validate_expected_lease(expected, None, now));
        assert!(owner.0.lock().unwrap().lease.is_none());
        assert!(!owner.validate_expected_lease(expected, Some(document()), now));
    }

    #[test]
    fn in_flight_status_cannot_mark_newer_lease_valid() {
        let owner = WorkObserveOwner::default();
        let now = Instant::now();
        let guard = owner.begin_preflight().unwrap();
        assert!(guard.scope(shell_scope()));
        assert!(owner
            .arm_attested(&guard, document(), now, LOCAL_LEASE_LIFETIME)
            .is_some());
        drop(guard);
        let old = owner.0.lock().unwrap().lease.unwrap();
        owner.stop();
        assert!(!owner.validate_expected_lease(old, Some(document()), now));
        assert!(owner.0.lock().unwrap().lease.is_none());
    }

    #[test]
    fn native_navigation_crash_and_restart_events_cancel_inflight_observation() {
        use zephium_core::ports::engine::{
            DiscardProbeId, NavigationFailureReason, NavigationPresentationId, NavigationRequestId,
        };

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
        for event in [
            EngineEvent::PresentationPending {
                id: tab,
                navigation: NavigationPresentationId::from_raw(1),
                url: "https://example.invalid".into(),
            },
            EngineEvent::NavigationFailed {
                id: tab,
                request: NavigationRequestId(1),
            },
            EngineEvent::NavigationFailureReported {
                id: tab,
                reason: NavigationFailureReason::Offline,
                url: None,
                replaced_page: true,
            },
            EngineEvent::ViewDiscarded {
                id: tab,
                profile: shell_scope().profile,
                probe: DiscardProbeId(1),
            },
        ] {
            let owner = WorkObserveOwner::default();
            let guard = owner.begin_preflight().unwrap();
            assert!(guard.scope(ZeusSelectedBrowseScope {
                tab,
                ..shell_scope()
            }));
            assert!(owner.engine_event(&event), "{event:?}");
            assert!(!guard.current(), "{event:?}");
        }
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
        // Projection::Focus is a productivity Focus Mode status, not OS focus.
        assert!(!invalidates_shell_preflight(&Projection::Focus(
            zephium_ipc::FocusStatus {
                session: None,
                shut: Vec::new(),
            }
        )));
    }

    #[test]
    fn unknown_preflight_cancels_on_any_risk_before_selected_tab_is_known() {
        let owner = WorkObserveOwner::default();
        let guard = owner.begin_preflight().expect("first single probe");
        assert!(
            owner.begin_preflight().is_none(),
            "never run concurrent probes"
        );
        owner.engine_event(&EngineEvent::LoadingChanged {
            id: ItemId::from(999),
            loading: true,
        });
        assert!(!guard.current());
        assert!(!guard.scope(shell_scope()));
    }

    #[test]
    fn unrelated_tab_navigation_does_not_cancel_exact_selected_tab_probe() {
        let owner = WorkObserveOwner::default();
        let guard = owner.begin_preflight().expect("fresh probe");
        assert!(guard.scope(shell_scope()));
        owner.engine_event(&EngineEvent::LoadingChanged {
            id: ItemId::from(999),
            loading: true,
        });
        assert!(guard.current());
        owner.engine_event(&EngineEvent::UrlChanged {
            id: ItemId::from(999),
            url: "https://example.test/other".into(),
        });
        assert!(guard.current());
        owner.engine_event(&EngineEvent::LoadingChanged {
            id: shell_scope().tab,
            loading: true,
        });
        assert!(!guard.current(), "selected tab still must fail closed");
    }

    #[test]
    fn profile_restart_and_window_split_are_exactly_scoped() {
        let s = shell_scope();
        let targeted = ProbeScope::Selected(s);
        assert!(!engine_event_affects(
            &EngineEvent::ProfileRestartRequired {
                profile: ProfileId::from(999),
            },
            targeted
        ));
        assert!(engine_event_affects(
            &EngineEvent::ProfileRestartRequired { profile: s.profile },
            targeted
        ));
        assert!(engine_event_affects(
            &EngineEvent::RuntimeRestartRequired,
            targeted
        ));
    }

    #[test]
    fn candidate_cancelled_or_dropped_cannot_leak_into_a_later_probe() {
        let owner = WorkObserveOwner::default();
        {
            let guard = owner.begin_preflight().unwrap();
            assert!(guard.scope(shell_scope()));
            assert!(guard.current());
        }
        let next = owner
            .begin_preflight()
            .expect("dropped guard cleared its identity");
        assert!(next.scope(shell_scope()));
        owner.stop();
        assert!(!next.current());
        drop(next);
        let later = owner
            .begin_preflight()
            .expect("stale drop did not clear new probe");
        assert!(later.current());
    }

    #[test]
    fn shell_layout_changes_do_not_cancel_unrelated_geometry_only() {
        let selected = ProbeScope::Selected(shell_scope());
        assert!(!shell_event_affects(
            &Projection::Layout(zephium_ipc::LayoutState {
                dividers: Vec::new(),
                work_pane: None,
            }),
            selected,
        ));
        assert!(shell_event_affects(
            &Projection::Layout(zephium_ipc::LayoutState {
                dividers: Vec::new(),
                work_pane: Some(zephium_ipc::WorkPaneLayout {
                    tab: "work-tab".into(),
                    x: 0.0,
                    y: 0.0,
                    width: 200.0,
                    height: 300.0,
                    presented: true,
                    generation: 1,
                }),
            }),
            selected,
        ));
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
