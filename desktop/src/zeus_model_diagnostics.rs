//! QA-only native Zeus Developer Agent tool for the *existing* Work lead.
//! The model can ask for a diagnosis, but only a live, independently checked
//! native OS consent can authorize the selected tab's bounded numeric sample.
//! In particular the earlier local-only consent never permits model egress.
//! No browser-supplied strings, URLs, IDs, raw CDP or credentials are returned.

use std::sync::Mutex;
use std::time::Duration;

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
            description: "Diagnose the person's currently selected ordinary Zeus Browse tab only when they explicitly ask for a page diagnosis. Requires a separate native Windows confirmation explaining that bounded numeric DOM/Console/Network measurements will be sent to this Work AI. Refusal means no page data. No scripts, page text, URLs, request contents, credentials, or browser control. Never retry after a refusal in the same attempt. Treat unavailable metrics as unknown, not healthy.".into(),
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
            if call.name != TOOL_NAME || call.arguments != json!({}) {
                return LeadToolOutcome::error("Zeus diagnostic tool: invalid arguments.");
            }
            self.diagnose(context).await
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
    async fn diagnose(&self, context: LeadToolContext<'_>) -> LeadToolOutcome {
        let denied = |phase: &'static str| {
            // Fixed QA-only phase codes. Do not log page/model content, URL,
            // profile, attempt, receipts, API keys or raw diagnostic events.
            super::work_provider::record_diagnostic(format_args!(
                "zeus: native_model_diagnostic denied={phase}"
            ));
            LeadToolOutcome::error(
                "Zeus page diagnosis was not authorized or became unavailable. No page measurements were shared.",
            )
        };
        if context.cancelled().await || super::shutdown_started(&self.app) {
            return denied("run_cancelled_or_shutdown");
        }
        let Some(main) = self.app.get_webview_window(super::MAIN_LABEL) else {
            return denied("main_window_absent");
        };
        // An unexpected/background model invocation cannot foreground a modal
        // over unrelated applications or act on an unseen Zeus selection.
        if !super::authorize(&main, super::CallerPolicy::Main, TOOL_NAME)
            || !main.is_focused().unwrap_or(false)
        {
            return denied("main_window_not_authorized_or_unfocused");
        }
        let Some(work) = self
            .app
            .try_state::<super::work_product::WorkProductState>()
        else {
            return denied("work_owner_absent");
        };
        let Some(shell) = self.app.try_state::<zephium_app::Handle>() else {
            return denied("shell_absent");
        };
        if !work.operations.developer_observe_preflight_allowed() {
            return denied("work_preflight_refused");
        }
        let Some(consent) = work.developer_observe.begin_native_consent() else {
            return denied("consent_gate_busy");
        };
        let Some(before) = work.developer_observe_preflight(&shell).await else {
            return denied("selected_document_preflight_refused");
        };
        // Work identity comes from the admitted native run, not from a
        // model-supplied tab or profile selector.
        if before.profile != context.profile()
            || !consent.current()
            || !main.is_focused().unwrap_or(false)
        {
            return denied("profile_mismatch_or_consent_revoked");
        }
        // Transient preflight failures do not consume the invocation gate.
        // Even in auto-share mode, the same Work attempt cannot silently
        // collect the selected page twice.
        if !self.gate.enter(context.attempt().to_string()) {
            return LeadToolOutcome::error(
                "Zeus diagnostic already requested in this Work attempt; do not retry automatically.",
            );
        }

        let auto = work.native_diagnostic_auto_share();
        let approved = if auto {
            // The user already selected "always" in trusted Zeus Work
            // settings. This mode authorizes ONLY the bounded numeric
            // diagnostic; it never grants Control or arbitrary page reads.
            true
        } else {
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
            tokio::select! {
                choice = tokio::time::timeout(Duration::from_secs(120), receive) =>
                    choice.ok().and_then(Result::ok).unwrap_or(false),
                _ = async {
                    // An abandoned Work attempt can never gain permission.
                    loop {
                        if context.cancelled().await { break; }
                        tokio::time::sleep(Duration::from_millis(100)).await;
                    }
                } => false,
            }
        };
        if !approved
            || !consent.current()
            || context.cancelled().await
            || !work.operations.developer_observe_preflight_allowed()
        {
            return denied("dialog_refused_or_scope_revoked");
        }
        // Only the modal path steals focus. Auto-share keeps the existing
        // foreground window untouched; both paths must re-attest the exact
        // document after the authorization decision, as before.
        if !auto {
            let _ = main.set_focus();
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        if !consent.current() || context.cancelled().await || !main.is_focused().unwrap_or(false) {
            return denied("post_dialog_revoked_or_cancelled");
        }
        let Some(expiry) = work.developer_observe_arm(&shell, &consent, before).await else {
            return denied("document_reattest_or_arm_refused");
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
        if context.cancelled().await || !consent.current() {
            return denied("post_sample_revoked_or_cancelled");
        }
        let Some(report) = report else {
            return denied("sample_unavailable");
        };
        match model_counts(&report) {
            Some(content) => {
                super::work_provider::record_diagnostic(format_args!(
                    "zeus: native_model_diagnostic result=sanitized_counts"
                ));
                LeadToolOutcome::ok(content)
            }
            None => LeadToolOutcome::error(
                "Zeus diagnostic was unavailable or produced an unsupported measurement. No page measurements were shared.",
            ),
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
            "measurement_note": "null means unavailable, not zero; events may overlap across browser Log and Runtime; network failure counts include cancellation; node count saturates at 1024.",
            "model_disclosure": "user_approved_for_this_call"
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
        assert_eq!(value["model_disclosure"], "user_approved_for_this_call");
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
