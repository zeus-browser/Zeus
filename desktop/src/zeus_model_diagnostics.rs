//! QA-only native Zeus Developer Agent tool for the *existing* Work lead.
//! Sharing the selected tab's bounded numeric sample requires independent
//! native authorization through per-call consent or the trusted always mode.
//! In particular the earlier local-only consent never permits model egress.
//! No browser-supplied strings, URLs, IDs, raw CDP or credentials are returned.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::json;
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use zephium_app::work_lead::tools::{
    LeadRunView, LeadScope, LeadToolContext, LeadToolFuture, LeadToolOutcome, LeadToolSet,
};
use zephium_core::work::model::{WorkModelTool, WorkModelToolCall};
use zephium_core::zeus_evidence::{
    ConsoleSeverity, DomCategory, LatencyBucket, NetworkOutcome, NetworkResourceKind, SafeReport,
    SanitizedFact,
};

const TOOL_NAME: &str = "zeus_diagnose_selected_page";
const CONSENT_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DeniedPhase {
    InvalidArguments,
    RunCancelled,
    MainWindowAbsent,
    MainWindowScope,
    WorkOwnerAbsent,
    ShellAbsent,
    WorkPreflight,
    ConsentGateBusy,
    DocumentPreflight,
    ProfileOrConsent,
    RepeatAttempt,
    DialogRefused,
    DialogTimedOut,
    DialogUnavailable,
    DialogCancelled,
    DialogScopeRevoked,
    PostDialogScope,
    DocumentReattest,
    PostSampleScope,
    SampleUnavailable,
    ReportUnsupported,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ModelDenial {
    NotApproved,
    ScopeChanged,
    Unavailable,
    Cancelled,
}

impl DeniedPhase {
    // Local phase → model category. Only the broad category leaves the app;
    // loss of a valid scope makes any partial sample unusable.
    fn details(self) -> (&'static str, ModelDenial) {
        use ModelDenial::*;
        match self {
            Self::InvalidArguments => ("invalid_arguments", Unavailable),
            Self::RunCancelled => ("run_cancelled_or_shutdown", Cancelled),
            Self::MainWindowAbsent => ("main_window_absent", Unavailable),
            Self::MainWindowScope => ("main_window_not_authorized_or_unfocused", ScopeChanged),
            Self::WorkOwnerAbsent => ("work_owner_absent", Unavailable),
            Self::ShellAbsent => ("shell_absent", Unavailable),
            Self::WorkPreflight => ("work_preflight_refused", Unavailable),
            Self::ConsentGateBusy => ("consent_gate_busy", Unavailable),
            Self::DocumentPreflight => ("selected_document_preflight_refused", Unavailable),
            Self::ProfileOrConsent => ("profile_mismatch_or_consent_revoked", ScopeChanged),
            Self::RepeatAttempt => ("attempt_already_requested", Unavailable),
            Self::DialogRefused => ("dialog_refused", NotApproved),
            Self::DialogTimedOut => ("dialog_timed_out", NotApproved),
            Self::DialogUnavailable => ("dialog_unavailable", Unavailable),
            Self::DialogCancelled => ("dialog_cancelled", Cancelled),
            Self::DialogScopeRevoked => ("dialog_scope_revoked", ScopeChanged),
            Self::PostDialogScope => ("post_dialog_scope_revoked", ScopeChanged),
            Self::DocumentReattest => ("document_reattest_or_arm_refused", ScopeChanged),
            Self::PostSampleScope => ("post_sample_scope_revoked", ScopeChanged),
            Self::SampleUnavailable => ("sample_unavailable", Unavailable),
            Self::ReportUnsupported => ("report_unsupported", Unavailable),
        }
    }

    fn outcome(self, started: Instant) -> LeadToolOutcome {
        let (phase, category) = self.details();
        let elapsed_ms = started.elapsed().as_millis();
        super::work_provider::record_diagnostic(format_args!(
            "zeus: native_model_diagnostic denied={phase} elapsed_ms={elapsed_ms}"
        ));
        LeadToolOutcome::error(category.message())
    }
}

impl ModelDenial {
    fn message(self) -> &'static str {
        match self {
            Self::NotApproved => "not_approved: Approval was declined or timed out. No usable page measurements were obtained. The page state is unknown. Do not retry automatically.",
            Self::ScopeChanged => "scope_changed: The required page scope or permission could not be verified. No usable page measurements were obtained. The page state is unknown.",
            Self::Unavailable => "unavailable: The diagnosis could not be completed. No usable page measurements were obtained. The page state is unknown.",
            Self::Cancelled => "cancelled: The run stopped. No usable page measurements were obtained. The page state is unknown.",
        }
    }
}

async fn wait_for_consent(
    reply: tokio::sync::oneshot::Receiver<bool>,
    timeout: Duration,
    cancelled: impl std::future::Future<Output = ()>,
) -> Result<(), DeniedPhase> {
    let deadline = tokio::time::Instant::now() + timeout;
    tokio::select! {
        biased;
        _ = cancelled => Err(DeniedPhase::DialogCancelled),
        choice = tokio::time::timeout_at(deadline, reply) => match choice {
            _ if tokio::time::Instant::now() >= deadline => Err(DeniedPhase::DialogTimedOut),
            Ok(Ok(true)) => Ok(()),
            Ok(Ok(false)) => Err(DeniedPhase::DialogRefused),
            Ok(Err(_)) => Err(DeniedPhase::DialogUnavailable),
            Err(_) => Err(DeniedPhase::DialogTimedOut),
        },
    }
}

/// At most one native modal per Work attempt. Repeated model tool calls are
/// rejected without re-prompting the person. Bound memory across many runs.
#[derive(Default)]
struct AttemptGate(Mutex<Vec<String>>);

impl AttemptGate {
    fn enter(&self, attempt: String) -> bool {
        let Ok(mut seen) = self.0.lock() else {
            return false;
        };
        if seen.contains(&attempt) {
            return false;
        }
        if seen.len() == 64 {
            // These are opaque Work attempt IDs, never page identities.
            seen.remove(0);
        }
        seen.push(attempt);
        true
    }
}

/// The embedding owns this tool; no Tauri IPC caller, page, extension or
/// model response can register its implementation.
pub(crate) struct NativeDiagnosticTool {
    app: AppHandle,
    gate: AttemptGate,
}

impl NativeDiagnosticTool {
    pub(crate) fn new(app: AppHandle) -> Self {
        Self {
            app,
            gate: AttemptGate::default(),
        }
    }
}

impl LeadToolSet for NativeDiagnosticTool {
    fn tools(&self, scope: LeadScope, _run: &LeadRunView<'_>) -> Vec<WorkModelTool> {
        if scope != LeadScope::Lead {
            return Vec::new();
        }
        vec![WorkModelTool {
            name: TOOL_NAME.into(),
            description: "Diagnose the person's currently selected ordinary Zeus Browse tab only when explicitly requested. Zeus authorizes sharing bounded numeric DOM/Console/Network measurements with this Work AI through a native confirmation in ask mode or the user's prior numeric-only authorization in always mode. A valid native scope is required in both modes. No scripts, page text, URLs, request contents, credentials, or browser control. Never retry after a refusal in the same attempt. Treat unavailable metrics as unknown and zero observations as inconclusive about page health.".into(),
            schema: json!({"type":"object","properties":{},"additionalProperties":false}),
            strict: false,
        }]
    }

    fn call<'a>(
        &'a self,
        context: LeadToolContext<'a>,
        call: WorkModelToolCall,
    ) -> LeadToolFuture<'a> {
        Box::pin(async move {
            let started = Instant::now();
            if call.name != TOOL_NAME || call.arguments != json!({}) {
                return DeniedPhase::InvalidArguments.outcome(started);
            }
            self.diagnose(context, started).await
        })
    }
}

struct NativeStop<'a>(
    &'a super::work_product::WorkProductState,
    super::zeus_work_observe::LocalLeaseExpiry,
);

impl Drop for NativeStop<'_> {
    fn drop(&mut self) {
        // Synchronous receipt revocation is always paired with the WebView2
        // STA cancellation, including future cancellation/timeouts.
        self.0.developer_observe_stop_matching(self.1);
    }
}

impl NativeDiagnosticTool {
    async fn diagnose(&self, context: LeadToolContext<'_>, started: Instant) -> LeadToolOutcome {
        let denied = |phase: DeniedPhase| phase.outcome(started);
        if context.cancelled().await || super::shutdown_started(&self.app) {
            return denied(DeniedPhase::RunCancelled);
        }
        let Some(main) = self.app.get_webview_window(super::MAIN_LABEL) else {
            return denied(DeniedPhase::MainWindowAbsent);
        };
        // An unexpected/background model invocation cannot foreground a modal
        // over unrelated applications or act on an unseen Zeus selection.
        if !super::authorize(&main, super::CallerPolicy::Main, TOOL_NAME)
            || !main.is_focused().unwrap_or(false)
        {
            return denied(DeniedPhase::MainWindowScope);
        }
        let Some(work) = self
            .app
            .try_state::<super::work_product::WorkProductState>()
        else {
            return denied(DeniedPhase::WorkOwnerAbsent);
        };
        let Some(shell) = self.app.try_state::<zephium_app::Handle>() else {
            return denied(DeniedPhase::ShellAbsent);
        };
        if !work.operations.developer_observe_preflight_allowed() {
            return denied(DeniedPhase::WorkPreflight);
        }
        let Some(consent) = work.developer_observe.begin_native_consent() else {
            return denied(DeniedPhase::ConsentGateBusy);
        };
        let Some(before) = work.developer_observe_preflight(&shell).await else {
            return denied(DeniedPhase::DocumentPreflight);
        };
        // Work identity comes from the admitted native run, not from a
        // model-supplied tab or profile selector.
        if before.profile != context.profile()
            || !consent.current()
            || !main.is_focused().unwrap_or(false)
        {
            return denied(DeniedPhase::ProfileOrConsent);
        }
        // Transient preflight failures do not consume the invocation gate.
        // Even in auto-share mode, the same Work attempt cannot silently
        // collect the selected page twice.
        if !self.gate.enter(context.attempt().to_string()) {
            return denied(DeniedPhase::RepeatAttempt);
        }

        let auto = work.native_diagnostic_auto_share();
        // "always" skips only the modal, under the trusted numeric-only policy.
        if !auto {
            let (send, receive) = tokio::sync::oneshot::channel();
            self.app
                .dialog()
                .message(
                    "このタブを約2秒間診断し、要素数・警告・エラー・通信イベントの件数だけを、Zeus Workで選択したAIモデル（外部サービスの場合があります）へ送ります。\n\nページ本文・URL・パスワード・Cookie・通信内容は送りません。今回だけ許可しますか？\n\n毎回の確認は、Zeusの設定 → Workから変更できます。",
                )
                .title("Zeus — AIページ診断の許可")
                .kind(MessageDialogKind::Info)
                .buttons(MessageDialogButtons::OkCancelCustom(
                    "診断と共有を許可".into(),
                    "やめる".into(),
                ))
                .show(move |confirmed| {
                    let _ = send.send(confirmed);
                });
            let cancelled = async {
                while !context.cancelled().await {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            };
            if let Err(phase) = wait_for_consent(receive, CONSENT_TIMEOUT, cancelled).await {
                return denied(phase);
            }
        }
        if context.cancelled().await {
            return denied(DeniedPhase::RunCancelled);
        }
        if !consent.current() || !work.operations.developer_observe_preflight_allowed() {
            return denied(DeniedPhase::DialogScopeRevoked);
        }
        // Only the modal path steals focus. Auto-share keeps the existing
        // foreground window untouched; both paths must re-attest the exact
        // document after the authorization decision, as before.
        if !auto {
            let _ = main.set_focus();
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        if context.cancelled().await {
            return denied(DeniedPhase::RunCancelled);
        }
        if !consent.current() || !main.is_focused().unwrap_or(false) {
            return denied(DeniedPhase::PostDialogScope);
        }
        let Some(expiry) = work.developer_observe_arm(&shell, &consent, before).await else {
            return denied(DeniedPhase::DocumentReattest);
        };
        let _revoke = NativeStop(&work, expiry);
        let report = tokio::select! {
            result = tokio::time::timeout(
                Duration::from_secs(6), work.developer_observe_snapshot(&shell)
            ) => result.ok().flatten(),
            _ = async {
                loop {
                    if context.cancelled().await { break; }
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            } => None,
        };
        // No report can cross into the provider after the run is stopped or
        // the local authority is revoked. A report is always re-attested by
        // WorkObserveOwner immediately before it returns from native code.
        if context.cancelled().await {
            return denied(DeniedPhase::RunCancelled);
        }
        if !consent.current() {
            return denied(DeniedPhase::PostSampleScope);
        }
        let Some(report) = report else {
            return denied(DeniedPhase::SampleUnavailable);
        };
        match model_counts(&report) {
            Some(content) => {
                let elapsed_ms = started.elapsed().as_millis();
                super::work_provider::record_diagnostic(format_args!(
                    "zeus: native_model_diagnostic result=sanitized_counts elapsed_ms={elapsed_ms}"
                ));
                LeadToolOutcome::ok(content)
            }
            None => denied(DeniedPhase::ReportUnsupported),
        }
    }
}

/// Accepts only the existing sanitized, bounded fact vocabulary; an
/// unexpected category or duplicate is rejected instead of generalized into
/// arbitrary JSON. No untrusted page strings can enter the model response.
fn model_counts(report: &SafeReport) -> Option<String> {
    if report.events.len() > 48 || report.dropped_at_capacity != 0 {
        return None;
    }
    let mut nodes = None;
    let mut warnings = None;
    let mut errors = None;
    let mut requests = None;
    let mut failed = None;
    fn put(target: &mut Option<u16>, value: u16) -> Option<()> {
        if target.is_some() || value > 1024 {
            return None;
        }
        *target = Some(value);
        Some(())
    }
    for event in &report.events {
        match event.fact {
            SanitizedFact::Dom {
                category: DomCategory::NodeCount,
                count,
            } => put(&mut nodes, count)?,
            SanitizedFact::Console {
                severity: ConsoleSeverity::Warning,
                count,
            } => put(&mut warnings, count)?,
            SanitizedFact::Console {
                severity: ConsoleSeverity::Error,
                count,
            } => put(&mut errors, count)?,
            SanitizedFact::Network {
                resource: NetworkResourceKind::Other,
                outcome: NetworkOutcome::Unknown,
                latency: LatencyBucket::Unavailable,
                count,
            } => put(&mut requests, count)?,
            SanitizedFact::Network {
                resource: NetworkResourceKind::Other,
                outcome: NetworkOutcome::FailedOrCancelled,
                latency: LatencyBucket::Unavailable,
                count,
            } => put(&mut failed, count)?,
            _ => return None,
        }
    }
    if [nodes, warnings, errors, requests, failed]
        .into_iter()
        .all(|value| value.is_none())
    {
        return None;
    }
    Some(
        json!({
            "source": "zeus_native_webview2",
            "sample_window_ms": 1800,
            "dom_nodes": nodes,
            "console_warning_events": warnings,
            "console_error_events": errors,
            "network_request_events": requests,
            "network_failed_or_cancelled_events": failed,
            "measurement_note": "This is an approximately two-second sample of observed events only. Zero observations do not establish that the page is healthy. Background tabs may have throttled timers. Null means unavailable, not zero; browser Log and Runtime events may overlap; network failures include cancellations; the node count saturates at 1024.",
            "model_disclosure": "user_authorized_numeric_diagnostics"
        })
        .to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use zephium_core::zeus_evidence::SafeEvent;

    #[test]
    fn denial_phases_return_only_four_honest_model_categories() {
        use DeniedPhase::*;
        use ModelDenial::*;
        for (category, prefix, phases) in [
            (
                NotApproved,
                "not_approved:",
                &[DialogRefused, DialogTimedOut][..],
            ),
            (
                Cancelled,
                "cancelled:",
                &[RunCancelled, DialogCancelled][..],
            ),
            (
                ScopeChanged,
                "scope_changed:",
                &[
                    MainWindowScope,
                    ProfileOrConsent,
                    DialogScopeRevoked,
                    PostDialogScope,
                    DocumentReattest,
                    PostSampleScope,
                ][..],
            ),
            (
                Unavailable,
                "unavailable:",
                &[
                    InvalidArguments,
                    MainWindowAbsent,
                    WorkOwnerAbsent,
                    ShellAbsent,
                    WorkPreflight,
                    ConsentGateBusy,
                    DocumentPreflight,
                    RepeatAttempt,
                    DialogUnavailable,
                    SampleUnavailable,
                    ReportUnsupported,
                ][..],
            ),
        ] {
            for phase in phases {
                let (phase_code, model_denial) = phase.details();
                assert_eq!(model_denial, category, "{phase:?}");
                let message = model_denial.message();
                assert!(message.starts_with(prefix));
                assert!(message.contains("No usable page measurements were obtained."));
                assert!(message.contains("The page state is unknown."));
                assert!(!message.contains(phase_code));
            }
        }
    }

    #[tokio::test]
    async fn only_an_in_time_affirmative_dialog_reply_is_accepted() {
        for (choice, expected) in [
            (Some(true), Ok(())),
            (Some(false), Err(DeniedPhase::DialogRefused)),
            (None, Err(DeniedPhase::DialogUnavailable)),
        ] {
            let (reply, receive) = tokio::sync::oneshot::channel();
            if let Some(choice) = choice {
                reply.send(choice).unwrap();
            } else {
                drop(reply);
            }
            assert_eq!(
                wait_for_consent(receive, CONSENT_TIMEOUT, std::future::pending()).await,
                expected
            );
        }
    }

    #[tokio::test]
    async fn expired_or_cancelled_dialog_cannot_grant_late_approval() {
        let (late_reply, receive) = tokio::sync::oneshot::channel();
        assert_eq!(
            wait_for_consent(receive, Duration::ZERO, std::future::pending()).await,
            Err(DeniedPhase::DialogTimedOut)
        );
        assert_eq!(late_reply.send(true), Err(true));

        let (reply, receive) = tokio::sync::oneshot::channel();
        reply.send(true).unwrap();
        assert_eq!(
            wait_for_consent(receive, Duration::ZERO, std::future::pending()).await,
            Err(DeniedPhase::DialogTimedOut)
        );

        let (late_reply, receive) = tokio::sync::oneshot::channel();
        assert_eq!(
            wait_for_consent(receive, CONSENT_TIMEOUT, std::future::ready(())).await,
            Err(DeniedPhase::DialogCancelled)
        );
        assert_eq!(late_reply.send(true), Err(true));
    }

    #[test]
    fn model_cannot_repeat_native_consent_in_a_work_attempt() {
        let gate = AttemptGate::default();
        assert!(gate.enter("attempt-a".into()));
        assert!(!gate.enter("attempt-a".into()));
        assert!(gate.enter("attempt-b".into()));
    }

    #[test]
    fn model_only_receives_allowlisted_numeric_events() {
        let report = SafeReport {
            events: vec![
                SafeEvent {
                    elapsed_ms: 10,
                    fact: SanitizedFact::Dom {
                        category: DomCategory::NodeCount,
                        count: 41,
                    },
                },
                SafeEvent {
                    elapsed_ms: 1100,
                    fact: SanitizedFact::Network {
                        resource: NetworkResourceKind::Other,
                        outcome: NetworkOutcome::FailedOrCancelled,
                        latency: LatencyBucket::Unavailable,
                        count: 2,
                    },
                },
            ],
            dropped_at_capacity: 0,
        };
        let value: Value = serde_json::from_str(&model_counts(&report).unwrap()).unwrap();
        assert_eq!(value["dom_nodes"], 41);
        assert_eq!(value["network_failed_or_cancelled_events"], 2);
        assert!(value["console_warning_events"].is_null());
        assert_eq!(
            value["model_disclosure"],
            "user_authorized_numeric_diagnostics"
        );
        let note = value["measurement_note"].as_str().unwrap();
        assert!(note.contains("approximately two-second"));
        assert!(note.contains("Zero observations do not establish that the page is healthy"));
        assert!(note.contains("Background tabs may have throttled timers"));
        assert!(!value.to_string().contains("http"));
    }

    #[test]
    fn malformed_or_uninstrumented_report_is_not_released_to_model() {
        let mut report = SafeReport {
            events: vec![],
            dropped_at_capacity: 0,
        };
        assert!(model_counts(&report).is_none());
        report.events.push(SafeEvent {
            elapsed_ms: 0,
            fact: SanitizedFact::Dom {
                category: DomCategory::MutationCount,
                count: 2,
            },
        });
        assert!(model_counts(&report).is_none());
        report.events[0].fact = SanitizedFact::Dom {
            category: DomCategory::NodeCount,
            count: 1025,
        };
        assert!(model_counts(&report).is_none());
        report.events[0].fact = SanitizedFact::Dom {
            category: DomCategory::NodeCount,
            count: 8,
        };
        report.events.push(report.events[0]);
        assert!(model_counts(&report).is_none());
        report.events.truncate(1);
        report.dropped_at_capacity = 1;
        assert!(model_counts(&report).is_none());
    }
}
