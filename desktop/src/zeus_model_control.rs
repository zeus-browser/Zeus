//! Revocable Work Control for the selected Windows QA Browse tab.

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::json;
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use zephium_app::work_lead::tools::{
    LeadRunView, LeadScope, LeadToolContext, LeadToolFuture, LeadToolOutcome, LeadToolSet,
};
use zephium_app::{Handle, ZeusSelectedBrowseScope};
use zephium_core::ids::{ItemId, ProfileId};
use zephium_core::work::model::{WorkModelTool, WorkModelToolCall};
use zephium_core::work::runtime::{WorkExecutionStatus, WorkRuntimeProjection};
use zephium_core::work::{WorkAttemptId, WorkExecutionId, WorkId};
use zephium_engine::{
    WebviewEngine, ZeusNativeDocumentWitness, ZeusPageExperiment, ZeusScrollTarget,
};

use super::zeus_work_observe::{query_engine, query_shell, BrowseTarget};
mod focus;
use focus::{main_foreground, FocusWatch};

const TOOL_NAME: &str = "zeus_scroll_selected_page";
const DIALOG_TITLE: &str = "Zeus QA — スクロールの確認";
const MAX_DELTA_PX: i32 = 480;
const MAX_ATTEMPTS: usize = 256;
const MAX_LIVE_ACTIONS_PER_RUN: usize = 36;
const PROBE_TIMEOUT: Duration = Duration::from_millis(350);
const CONSENT_TIMEOUT: Duration = Duration::from_secs(30);
const APPLY_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScrollArguments {
    delta_px: i32,
}

fn valid_delta(value: i32) -> bool {
    value != 0 && (-MAX_DELTA_PX..=MAX_DELTA_PX).contains(&value)
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct WorkScope {
    profile: ProfileId,
    work: WorkId,
    execution: WorkExecutionId,
    attempt: WorkAttemptId,
}

impl From<LeadToolContext<'_>> for WorkScope {
    fn from(context: LeadToolContext<'_>) -> Self {
        Self {
            profile: context.profile(),
            work: context.work(),
            execution: context.execution(),
            attempt: context.attempt(),
        }
    }
}

struct Pending {
    run: Option<WorkScope>,
    revoked: Arc<AtomicBool>,
    selected: Option<ZeusSelectedBrowseScope>,
    explicit_tab: bool,
    modal_pending: bool,
    undo: Option<ZeusScrollTarget>,
    live_page_action: bool,
    benchmark_reload: bool,
}

struct ControlState {
    enabled: bool,
    prompted: Vec<WorkScope>,
    live_actions: std::collections::HashMap<WorkScope, usize>,
    pending: Option<Pending>,
    dialog_open: bool,
    recovery: Option<(Arc<AtomicBool>, Instant)>,
}

impl ControlState {
    fn new(enabled: bool) -> Self {
        Self {
            enabled,
            prompted: Vec::new(),
            live_actions: std::collections::HashMap::new(),
            pending: None,
            dialog_open: false,
            recovery: None,
        }
    }

    fn begin(&mut self, run: WorkScope) -> Option<Arc<AtomicBool>> {
        if self.prompted.contains(&run) || self.prompted.len() >= MAX_ATTEMPTS {
            return None;
        }
        self.begin_pending(Some(run), false)
    }

    fn begin_live_action(&mut self, run: WorkScope, steps: usize) -> Option<Arc<AtomicBool>> {
        let count = self.live_actions.get(&run).copied().unwrap_or_default();
        if count + steps > MAX_LIVE_ACTIONS_PER_RUN
            || (count == 0 && self.live_actions.len() >= MAX_ATTEMPTS)
        {
            return None;
        }
        let revoked = self.begin_pending(Some(run), true)?;
        self.live_actions.insert(run, count + steps);
        Some(revoked)
    }

    fn begin_pending(
        &mut self,
        run: Option<WorkScope>,
        live_page_action: bool,
    ) -> Option<Arc<AtomicBool>> {
        if !self.enabled
            || self
                .recovery
                .as_ref()
                .is_some_and(|(_, until)| Instant::now() < *until)
            || self.dialog_open
            || self.pending.is_some()
        {
            return None;
        }
        self.recovery = None;
        let revoked = Arc::new(AtomicBool::new(false));
        self.pending = Some(Pending {
            run,
            revoked: revoked.clone(),
            selected: None,
            explicit_tab: false,
            modal_pending: false,
            undo: None,
            live_page_action,
            benchmark_reload: false,
        });
        Some(revoked)
    }

    fn action(&mut self, revoked: &Arc<AtomicBool>) -> Option<&mut Pending> {
        self.pending.as_mut().filter(|action| {
            Arc::ptr_eq(&action.revoked, revoked) && !revoked.load(Ordering::Acquire)
        })
    }

    fn revoke_if(
        &mut self,
        predicate: impl FnOnce(&Pending) -> bool,
    ) -> Option<(ZeusScrollTarget, Arc<AtomicBool>)> {
        if !self.pending.as_ref().is_some_and(predicate) {
            return None;
        }
        let action = self.pending.take()?;
        // This fence is synchronous, even when the native host queue is busy.
        action.revoked.store(true, Ordering::Release);
        let target = action.undo?;
        // A vanished renderer may never acknowledge rollback. Give the old
        // apply's deadline time to pass. Later renderer sequences also reject
        // an old rollback, even if the native queue delivers it afterward.
        self.recovery = Some((action.revoked.clone(), Instant::now() + APPLY_TIMEOUT));
        Some((target, action.revoked))
    }

    fn finish_recovery(&mut self, revoked: &Arc<AtomicBool>) {
        if self
            .recovery
            .as_ref()
            .is_some_and(|(active, _)| Arc::ptr_eq(active, revoked))
        {
            self.recovery = None;
        }
    }
}

type ScrollRollback = dyn Fn(ZeusScrollTarget, Box<dyn FnOnce(bool) + Send>) + Send + Sync;

pub(crate) struct WorkControlOwner {
    rollback: Box<ScrollRollback>,
    state: Arc<Mutex<ControlState>>,
}

impl WorkControlOwner {
    pub(crate) fn new(engine: Arc<WebviewEngine>, enabled: bool) -> Self {
        Self {
            rollback: Box::new(move |target, done| {
                engine.zeus_native_scroll_rollback(target, done)
            }),
            state: Arc::new(Mutex::new(ControlState::new(enabled))),
        }
    }

    fn begin(&self, run: WorkScope) -> Option<ControlCall<'_>> {
        let revoked = self.state.lock().ok()?.begin(run)?;
        Some(ControlCall {
            owner: self,
            revoked,
            retain_undo: false,
        })
    }

    fn begin_live_action(&self, run: WorkScope, steps: usize) -> Option<ControlCall<'_>> {
        let revoked = self.state.lock().ok()?.begin_live_action(run, steps)?;
        Some(ControlCall {
            owner: self,
            revoked,
            retain_undo: false,
        })
    }

    pub(super) fn begin_work_scenario(
        &self,
        context: LeadToolContext<'_>,
        scope: ZeusSelectedBrowseScope,
        explicit_tab: bool,
        steps: usize,
    ) -> Option<ControlCall<'_>> {
        let call = self.begin_live_action(WorkScope::from(context), steps)?;
        call.select_target(scope, explicit_tab)?;
        call.arm_benchmark_reload()?;
        Some(call)
    }

    pub(super) fn begin_owner_batch(
        &self,
        scope: ZeusSelectedBrowseScope,
        explicit_tab: bool,
    ) -> Option<ControlCall<'_>> {
        let call = self.begin_owner_tab_action()?;
        call.select_target(scope, explicit_tab)?;
        Some(call)
    }

    pub(super) fn begin_owner_tab_action(&self) -> Option<ControlCall<'_>> {
        let revoked = self.state.lock().ok()?.begin_pending(None, true)?;
        Some(ControlCall {
            owner: self,
            revoked,
            retain_undo: false,
        })
    }

    pub(crate) fn stop_live_action(&self) {
        self.revoke(|pending| pending.live_page_action, false);
    }

    pub(crate) fn enabled(&self) -> bool {
        self.state.lock().is_ok_and(|state| state.enabled)
    }

    pub(crate) fn set_enabled(&self, enabled: bool) {
        if !enabled {
            self.disable();
        } else if let Ok(mut state) = self.state.lock() {
            state.enabled = true;
        }
    }

    fn disable(&self) {
        self.revoke(|_| true, true);
    }

    pub(crate) fn stop(&self) {
        self.revoke(|_| true, false);
    }

    pub(crate) fn stop_run(&self, profile: ProfileId, work: WorkId, execution: WorkExecutionId) {
        self.revoke(
            |action| {
                action.run.is_some_and(|run| {
                    run.profile == profile && run.work == work && run.execution == execution
                })
            },
            false,
        );
    }

    fn finish_run(&self, scope: WorkScope, retain_undo: bool) {
        if !retain_undo {
            self.revoke(|action| action.run == Some(scope), false);
        }
        if let Ok(mut state) = self.state.lock() {
            state.prompted.retain(|prompted| *prompted != scope);
            state.live_actions.remove(&scope);
        }
    }

    pub(crate) fn engine_event(&self, event: &zephium_core::ports::engine::EngineEvent) {
        use zephium_core::ports::engine::EngineEvent;
        self.revoke(
            |action| {
                // The approved reload ends its own document. The host joins
                // any fresh witness to the native reload identity before reading.
                !(action.benchmark_reload
                    && matches!(
                        event,
                        EngineEvent::LoadingChanged { .. }
                            | EngineEvent::PresentationPending { .. }
                            | EngineEvent::PresentationReady { .. }
                    ))
                    && super::zeus_work_observe::engine_scope_affected(event, action.selected)
            },
            false,
        );
    }

    pub(crate) fn shell_projection(&self, projection: &zephium_ipc::Projection) {
        self.revoke(
            |action| {
                !(action.benchmark_reload && matches!(projection, zephium_ipc::Projection::Tab(_)))
                    && super::zeus_work_observe::shell_scope_affected(
                        projection,
                        action.selected,
                        action.explicit_tab,
                    )
            },
            false,
        );
    }

    pub(crate) fn focus_lost(&self) {
        // An already-attached WinEvent watcher judges each foreground event
        // while consent transitions between the main window and its modal.
        self.revoke(
            |action| !action.modal_pending && !action.live_page_action,
            false,
        );
    }

    fn revoke(&self, predicate: impl FnOnce(&Pending) -> bool, disable: bool) {
        let target = self.state.lock().ok().and_then(|mut state| {
            if disable {
                state.enabled = false;
            }
            state.revoke_if(predicate)
        });
        if let Some((target, revoked)) = target {
            let state = self.state.clone();
            // The native host validates the same UUID and native epoch. The
            // target is retained before dispatch, even if apply never replies.
            (self.rollback)(
                target,
                Box::new(move |_| {
                    if let Ok(mut state) = state.lock() {
                        state.finish_recovery(&revoked);
                    }
                }),
            );
        }
    }
}

pub(super) struct ControlCall<'a> {
    owner: &'a WorkControlOwner,
    revoked: Arc<AtomicBool>,
    retain_undo: bool,
}

/// The OS can keep an already-revoked dialog open until it receives a reply.
/// Preserve the modal slot until the callback releases it.
struct ControlDialog(Arc<Mutex<ControlState>>);

impl Drop for ControlDialog {
    fn drop(&mut self) {
        if let Ok(mut state) = self.0.lock() {
            state.dialog_open = false;
        }
    }
}

impl ControlCall<'_> {
    pub(super) fn revocation(&self) -> Arc<AtomicBool> {
        self.revoked.clone()
    }

    pub(super) fn current(&self) -> bool {
        !self.revoked.load(Ordering::Acquire)
    }

    fn select(&self, scope: ZeusSelectedBrowseScope) -> Option<()> {
        self.select_target(scope, false)
    }

    fn select_target(&self, scope: ZeusSelectedBrowseScope, explicit_tab: bool) -> Option<()> {
        let mut state = self.owner.state.lock().ok()?;
        let action = state.action(&self.revoked)?;
        action.selected = Some(scope);
        action.explicit_tab = explicit_tab;
        Some(())
    }

    fn begin_prompt(&self, run: WorkScope) -> Option<ControlDialog> {
        let mut state = self.owner.state.lock().ok()?;
        if state.dialog_open
            || state.prompted.len() >= MAX_ATTEMPTS
            || state.prompted.contains(&run)
        {
            return None;
        }
        state.action(&self.revoked)?.modal_pending = true;
        state.prompted.push(run);
        state.dialog_open = true;
        Some(ControlDialog(self.owner.state.clone()))
    }

    fn finish_prompt(&self) -> Option<()> {
        self.owner
            .state
            .lock()
            .ok()?
            .action(&self.revoked)?
            .modal_pending = false;
        Some(())
    }

    pub(super) fn arm_benchmark_reload(&self) -> Option<()> {
        self.owner
            .state
            .lock()
            .ok()?
            .action(&self.revoked)?
            .benchmark_reload = true;
        Some(())
    }

    fn admit_rollback(&self, target: ZeusScrollTarget) -> Option<()> {
        let mut state = self.owner.state.lock().ok()?;
        let action = state.action(&self.revoked)?;
        if action.modal_pending || action.undo.is_some() {
            return None;
        }
        action.undo = Some(target);
        Some(())
    }
}

impl Drop for ControlCall<'_> {
    fn drop(&mut self) {
        if !self.retain_undo {
            self.owner
                .revoke(|action| Arc::ptr_eq(&action.revoked, &self.revoked), false);
        }
    }
}

pub(crate) struct NativeControlTool(AppHandle);

impl NativeControlTool {
    pub(crate) fn new(app: AppHandle) -> Self {
        Self(app)
    }

    pub(crate) fn watch_run(&self, profile: ProfileId, work: WorkId) -> ControlRun<'_> {
        ControlRun {
            app: &self.0,
            profile,
            work,
            scope: None,
            keep_undo: false,
        }
    }
}

/// Tied to the existing Work lead future, so an aborted lead also revokes
/// an action that already returned a result. Successful Work keeps one undo.
pub(crate) struct ControlRun<'a> {
    app: &'a AppHandle,
    profile: ProfileId,
    work: WorkId,
    scope: Option<WorkScope>,
    keep_undo: bool,
}

impl ControlRun<'_> {
    pub(crate) fn observe(&mut self, observer: &zephium_app::work_runtime::WorkAttemptObserver) {
        self.scope = Some(WorkScope {
            profile: self.profile,
            work: self.work,
            execution: observer.execution(),
            attempt: observer.attempt(),
        });
    }

    pub(crate) fn settled(&mut self, projection: &WorkRuntimeProjection) {
        self.keep_undo = self.scope.is_some_and(|scope| {
            projection.executions.iter().any(|execution| {
                execution.id == scope.execution
                    && matches!(
                        execution.status,
                        WorkExecutionStatus::Completed | WorkExecutionStatus::NeedsReview
                    )
            })
        });
    }
}

impl Drop for ControlRun<'_> {
    fn drop(&mut self) {
        if let (Some(scope), Some(owner)) = (
            self.scope,
            self.app
                .try_state::<super::work_product::WorkProductState>(),
        ) {
            owner.developer_control.finish_run(scope, self.keep_undo);
        }
    }
}

impl LeadToolSet for NativeControlTool {
    fn tools(&self, scope: LeadScope, run: &LeadRunView<'_>) -> Vec<WorkModelTool> {
        if scope != LeadScope::Lead
            || run.private()
            || !self
                .0
                .try_state::<super::work_product::WorkProductState>()
                .is_some_and(|work| work.developer_control.enabled())
        {
            return Vec::new();
        }
        vec![WorkModelTool {
            name: TOOL_NAME.into(),
            description: "On the selected Zeus native QA local scroll fixture only, propose one bounded vertical scroll when the person asks to reproduce a scroll. Each call requires a native confirmation. Returns numeric vertical positions or a fixed refusal. Do not retry after refusal or ask to bypass consent.".into(),
            schema: json!({
                "type": "object",
                "properties": {
                    "delta_px": {
                        "type": "integer", "minimum": -MAX_DELTA_PX, "maximum": MAX_DELTA_PX,
                        "description": "Nonzero signed vertical pixels. Positive scrolls down."
                    }
                },
                "required": ["delta_px"],
                "additionalProperties": false
            }),
            strict: false,
        }]
    }

    fn call<'a>(
        &'a self,
        context: LeadToolContext<'a>,
        call: WorkModelToolCall,
    ) -> LeadToolFuture<'a> {
        Box::pin(async move {
            if call.name != TOOL_NAME || context.part().is_some() {
                return denied("invalid_arguments");
            }
            let Ok(arguments) = serde_json::from_value::<ScrollArguments>(call.arguments) else {
                return denied("invalid_arguments");
            };
            if !valid_delta(arguments.delta_px) {
                return denied("invalid_arguments");
            }
            self.scroll(context, arguments.delta_px).await
        })
    }
}

fn denied(category: &'static str) -> LeadToolOutcome {
    LeadToolOutcome::error(json!({"status": "refused", "category": category}).to_string())
}

pub(crate) async fn witness(
    engine: &WebviewEngine,
    scope: ZeusSelectedBrowseScope,
) -> Option<ZeusNativeDocumentWitness> {
    let identity = query_engine(engine, scope).await?;
    (identity.profile == scope.profile
        && identity.tab == scope.tab
        && identity.committed_epoch != 0
        && identity.committed_epoch == identity.committed_generation)
        .then_some(identity)
}

async fn matches_scope(
    shell: &Handle,
    engine: &WebviewEngine,
    scope: ZeusSelectedBrowseScope,
    identity: ZeusNativeDocumentWitness,
    target: BrowseTarget,
) -> bool {
    target.query(shell).await == Some(scope)
        && witness(engine, scope).await == Some(identity)
        && target.query(shell).await == Some(scope)
}

async fn wait_approval(
    receive: tokio::sync::oneshot::Receiver<bool>,
    deadline: Instant,
    cancelled: impl std::future::Future<Output = ()>,
) -> bool {
    tokio::select! {
        biased;
        _ = cancelled => false,
        approved = tokio::time::timeout_at(tokio::time::Instant::from_std(deadline), receive) => {
           Instant::now() < deadline && matches!(approved, Ok(Ok(true)))
        }
    }
}

/// Live operations use the Full and Control settings as consent and share
/// the selected-document checks and synchronous Stop fence of QA scroll.
pub(crate) enum LivePageOperation {
    FocusTab(ItemId),
    Action(serde_json::Value),
    Benchmark(ZeusPageExperiment),
    OpenTab { url: String, background: bool },
}

pub(crate) async fn live_page_action(
    work: &super::work_product::WorkProductState,
    shell: &Handle,
    context: LeadToolContext<'_>,
    target: BrowseTarget,
    operation: LivePageOperation,
    observed_tab: &mut Option<ItemId>,
) -> LeadToolOutcome {
    let owner = &work.developer_control;
    let engine = work.developer_engine();
    if !owner.enabled() {
        return LeadToolOutcome::error("Browser control requires work.native-control=confirm");
    }
    let run = WorkScope::from(context);
    let steps = match &operation {
        LivePageOperation::Action(args) if args["action"] == "batch" => {
            args["steps"].as_array().expect("validated batch").len()
        }
        _ => 1,
    };
    let Some(call) = owner.begin_live_action(run, steps) else {
        return denied("unavailable");
    };
    if let LivePageOperation::FocusTab(tab) = operation {
        if context.cancelled().await || !live_control_allowed(work) || !call.current() {
            return denied("scope_changed");
        }
        let result = tokio::select! {
            biased;
            _ = context.probe().wait_cancelled() => return denied("cancelled"),
            result = dispatch_focus_tab(shell, run.profile, tab, &call) => result,
        };
        if context.cancelled().await
            || !live_control_allowed(work)
            || super::zeus_work_observe::receive_shell(shell.zeus_browse_profile())
                .await
                .is_none_or(|(profile, _)| profile != run.profile)
        {
            return denied("scope_changed");
        }
        return result.map_or_else(
            || denied("unavailable"),
            |value| LeadToolOutcome::ok(value.to_string()),
        );
    }
    let Some(scope) = target
        .query(shell)
        .await
        .filter(|scope| scope.profile == run.profile)
    else {
        return denied("scope_changed");
    };
    let opens_tab = matches!(operation, LivePageOperation::OpenTab { .. });
    if call
        .select_target(scope, target.explicit_tab() || opens_tab)
        .is_none()
    {
        return denied("scope_changed");
    }
    let Some(identity) = witness(engine, scope).await else {
        return denied("scope_changed");
    };
    if !matches_scope(shell, engine, scope, identity, target).await
        || context.cancelled().await
        || !live_control_allowed(work)
        || !call.current()
    {
        return denied("scope_changed");
    }
    *observed_tab = Some(identity.tab);
    let arguments = match operation {
        LivePageOperation::FocusTab(_) => unreachable!(),
        LivePageOperation::Action(arguments) => arguments,
        LivePageOperation::Benchmark(experiment) => {
            return reload_benchmark(&call, shell, context, (target, scope, identity), experiment, work)
                .await.map_or_else(
                    || LeadToolOutcome::error("Reload benchmark was interrupted or could not be verified. Check the page before trying again."),
                    |value| {
                        let reply = super::zeus_model_developer_tools::record_page_experiment(
                            work, (context.profile(), Some(context.work())), identity.tab, value,
                        );
                        super::zeus_model_developer_tools::diagnostic_outcome(reply)
                    },
                );
        }
        LivePageOperation::OpenTab { url, background } => {
            let deadline = Instant::now() + APPLY_TIMEOUT;
            let open = shell.zeus_open_browse_tab(
                scope,
                !target.explicit_tab(),
                url,
                background,
                call.revoked.clone(),
                deadline,
            );
            let tab = tokio::select! {
                biased;
                _ = context.probe().wait_cancelled() => return denied("cancelled"),
                result = tokio::time::timeout_at(deadline.into(), open) => result.ok().flatten(),
            };
            if context.cancelled().await || !live_control_allowed(work) || !call.current() {
                return denied("scope_changed");
            }
            return match tab {
                Some(tab) => LeadToolOutcome::ok(
                    json!({
                        "ok": true, "action": "open_tab", "tab_id": tab,
                    })
                    .to_string(),
                ),
                None => denied("unavailable"),
            };
        }
    };
    let batch = arguments["action"] == "batch";
    let screenshot = arguments["action"] == "screenshot";
    let deadline =
        Instant::now() + super::zeus_model_developer_tools::page_action_budget(&arguments);
    let (send, receive) = tokio::sync::oneshot::channel();
    engine.zeus_developer_page_action(
        identity,
        arguments,
        call.revoked.clone(),
        deadline,
        move |result| {
            let _ = send.send(result);
        },
    );
    let value = tokio::select! {
        biased;
        _ = context.probe().wait_cancelled() => return denied("cancelled"),
        reply = tokio::time::timeout_at(deadline.into(), receive) => reply.ok().and_then(Result::ok).flatten()
    };
    // Navigation and reload can replace their own document. Only a command
    // acknowledgement crosses this boundary, with no post-navigation data.
    let witnessed_delivery = screenshot
        || (batch
            && value
                .as_ref()
                .is_some_and(|reply| reply["navigation_boundary"] != true));
    if target.query(shell).await != Some(scope)
        || (witnessed_delivery
            && (witness(engine, scope).await != Some(identity) || !call.current()))
        || context.cancelled().await
        || !live_control_allowed(work)
    {
        return denied("scope_changed");
    }
    value.map_or_else(
        || LeadToolOutcome::error("Page action was refused or could not be confirmed. Check the current page state before issuing another action."),
        |value| LeadToolOutcome::ok(value.to_string()),
    )
}

pub(super) async fn dispatch_focus_tab(
    shell: &Handle,
    profile: ProfileId,
    tab: ItemId,
    call: &ControlCall<'_>,
) -> Option<serde_json::Value> {
    let deadline = Instant::now() + APPLY_TIMEOUT;
    tokio::time::timeout_at(
        deadline.into(),
        shell.zeus_focus_browse_tab(profile, tab, call.revocation(), deadline),
    )
    .await
    .ok()
    .flatten()?;
    Some(json!({"ok":true,"action":"focus_tab","tab_id":tab,"selected":true}))
}

fn live_control_allowed(work: &super::work_product::WorkProductState) -> bool {
    work.developer_control.enabled()
        && work.native_diagnostic_preference() == "full"
        && work.operations.native_developer_operations_available()
}

struct ReloadCleanup<'a> {
    engine: &'a WebviewEngine,
    attempt: Arc<AtomicBool>,
}

impl Drop for ReloadCleanup<'_> {
    fn drop(&mut self) {
        self.engine.zeus_experiment_cleanup(self.attempt.clone());
    }
}

async fn reload_benchmark(
    call: &ControlCall<'_>,
    shell: &Handle,
    context: LeadToolContext<'_>,
    target: (
        BrowseTarget,
        ZeusSelectedBrowseScope,
        ZeusNativeDocumentWitness,
    ),
    experiment: ZeusPageExperiment,
    work: &super::work_product::WorkProductState,
) -> Option<serde_json::Value> {
    let (target, scope, identity) = target;
    let (_, window) = experiment.reload_options()?;
    call.arm_benchmark_reload()?;
    let engine = work.developer_engine();
    let _cleanup = ReloadCleanup {
        engine,
        attempt: call.revoked.clone(),
    };
    let deadline = Instant::now() + APPLY_TIMEOUT;
    let (send, receive) = tokio::sync::oneshot::channel();
    engine.zeus_experiment_reload_detailed(
        identity,
        experiment.clone(),
        (scope.profile, Some(context.work())),
        call.revoked.clone(),
        deadline,
        move |result| {
            let _ = send.send(result);
        },
    );
    let interrupted = async {
        while call.current() && live_control_allowed(work) {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    };
    tokio::select! {
        biased;
        _ = context.probe().wait_cancelled() => None,
        _ = interrupted => None,
        value = async {
            let reload = match tokio::time::timeout_at(deadline.into(), receive).await.ok()?.ok()? {
                Ok(reload) => reload,
                Err(failure) => {
                    return (target.query(shell).await == Some(scope)
                        && !context.cancelled().await && call.current() && live_control_allowed(work))
                        .then_some(failure);
                }
            };
            let observe_until = reload.started_at() + window;
            let fresh = super::zeus_model_developer_tools::reload_sample_document(
                shell, engine, target, scope, identity, observe_until,
                experiment.stop_condition_script.is_some(),
            ).await?;
            let deadline = Instant::now().max(observe_until) + APPLY_TIMEOUT;
            tokio::time::timeout_at(deadline.into(), async {
                if !matches_scope(shell, engine, scope, fresh, target).await || !call.current()
                    || !live_control_allowed(work) || context.cancelled().await
                {
                    return None;
                }
                let (send, receive) = tokio::sync::oneshot::channel();
                engine.zeus_experiment_sample(fresh, (experiment, Some(context.work())), Some(reload), call.revoked.clone(), deadline, move |result| {
                    let _ = send.send(result);
                });
                let value = receive.await.ok()??;
                (matches_scope(shell, engine, scope, fresh, target).await && !context.cancelled().await
                    && call.current() && live_control_allowed(work)).then_some(value)
            }).await.ok().flatten()
        } => value,
    }
}

impl NativeControlTool {
    async fn scroll(&self, context: LeadToolContext<'_>, delta_px: i32) -> LeadToolOutcome {
        if context.cancelled().await || super::shutdown_started(&self.0) {
            return denied("cancelled");
        }
        let Some(main) = self.0.get_webview_window(super::MAIN_LABEL) else {
            return denied("unavailable");
        };
        if !super::authorize(&main, super::CallerPolicy::Main, TOOL_NAME) || !main_foreground(&main)
        {
            return denied("scope_changed");
        }
        let Some(work) = self.0.try_state::<super::work_product::WorkProductState>() else {
            return denied("unavailable");
        };
        let Some(shell) = self.0.try_state::<Handle>() else {
            return denied("unavailable");
        };
        let owner = &work.developer_control;
        let engine = work.developer_engine();
        let browse_target = BrowseTarget::Selected {
            require_foreground: true,
        };
        if !work.operations.native_developer_operations_available() || !owner.enabled() {
            return denied("not_enabled");
        }
        let run = WorkScope::from(context);
        let Some(mut call) = owner.begin(run) else {
            return denied("unavailable");
        };
        let Some(scope) = query_shell(&shell, true)
            .await
            .filter(|scope| scope.profile == run.profile)
        else {
            return denied("scope_changed");
        };
        if call.select(scope).is_none() {
            return denied("cancelled");
        }
        let Some(identity) = witness(engine, scope).await else {
            return denied("scope_changed");
        };
        let (send, receive) = tokio::sync::oneshot::channel();
        engine.zeus_native_scroll_prepare(
            scope.tab,
            scope.profile,
            identity.committed_epoch,
            move |target| {
                let _ = send.send(target);
            },
        );
        let Ok(Ok(Some(target))) = tokio::time::timeout(PROBE_TIMEOUT, receive).await else {
            return denied("scope_changed");
        };
        if context.cancelled().await
            || !matches_scope(&shell, engine, scope, identity, browse_target).await
            || !main_foreground(&main)
            || !work.operations.native_developer_operations_available()
        {
            return denied("scope_changed");
        }
        let Some(_focus_watch) =
            FocusWatch::attach(&main, call.revoked.clone(), DIALOG_TITLE).await
        else {
            return denied("unavailable");
        };
        let Some(dialog) = call.begin_prompt(run) else {
            return denied("cancelled");
        };
        if !call.current() {
            return denied("cancelled");
        }
        let deadline = Instant::now() + CONSENT_TIMEOUT;
        let (send, receive) = tokio::sync::oneshot::channel();
        let direction = if delta_px > 0 { "下" } else { "上" };
        self.0.dialog()
            .message(format!("選択中の Zeus QA ローカル検証ページを{direction}に {} ピクセル、一度だけスクロールします。移動前後の数値を Work のモデルに返します。今回の操作を許可しますか？", delta_px.unsigned_abs()))
            .title(DIALOG_TITLE)
            .kind(MessageDialogKind::Info)
            .buttons(MessageDialogButtons::OkCancel)
            .parent(&main)
            .show(move |confirmed| {
                drop(dialog);
                let _ = send.send(confirmed);
            });
        let (revoked, window) = (&call.revoked, &main);
        let cancelled = |during_dialog: bool| async move {
            let loses_foreground = async {
                while !revoked.load(Ordering::Acquire) && (during_dialog || main_foreground(window))
                {
                    tokio::time::sleep(Duration::from_millis(25)).await;
                }
            };
            tokio::select! {
                _ = loses_foreground => {},
                _ = context.probe().wait_cancelled() => {},
            }
        };
        if !wait_approval(receive, deadline, cancelled(true)).await {
            return denied("not_approved");
        }
        // Native dialogs may deliver their response before the parent has
        // regained focus. Do not force focus or extend the consent deadline.
        let focus_deadline = deadline.min(Instant::now() + PROBE_TIMEOUT);
        while !main_foreground(&main) && call.current() && Instant::now() < focus_deadline {
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
        if call.finish_prompt().is_none()
            || !main_foreground(&main)
            || !matches_scope(&shell, engine, scope, identity, browse_target).await
            || context.cancelled().await
            || Instant::now() >= deadline
            || !main_foreground(&main)
            || !work.operations.native_developer_operations_available()
            || call.admit_rollback(target.clone()).is_none()
        {
            return denied("scope_changed");
        }
        let (send, receive) = tokio::sync::oneshot::channel();
        let action_deadline = deadline.min(Instant::now() + APPLY_TIMEOUT);
        engine.zeus_native_scroll_apply(
            target,
            delta_px,
            call.revoked.clone(),
            action_deadline,
            move |result| {
                let _ = send.send(result);
            },
        );
        let result = tokio::select! {
            biased;
            _ = cancelled(false) => None,
            result = tokio::time::timeout_at(tokio::time::Instant::from_std(action_deadline), receive) => {
                result.ok().and_then(Result::ok).flatten()
            }
        };
        let Some(result) = result else {
            return denied("unavailable");
        };
        if !matches_scope(&shell, engine, scope, identity, browse_target).await
            || context.cancelled().await
            || !work.operations.native_developer_operations_available()
            || !main_foreground(&main)
            || !call.current()
            || Instant::now() >= action_deadline
        {
            return denied("scope_changed");
        }
        // A successful action keeps exactly one target for native Stop.
        call.retain_undo = true;
        LeadToolOutcome::ok(
            json!({
                "status": "scrolled",
                "before_px": result.before_px,
                "after_px": result.after_px
            })
            .to_string(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scope() -> WorkScope {
        WorkScope {
            profile: ProfileId::generate(),
            work: WorkId::generate(),
            execution: WorkExecutionId::generate(),
            attempt: WorkAttemptId::generate(),
        }
    }

    fn control_owner(enabled: bool) -> WorkControlOwner {
        WorkControlOwner {
            rollback: Box::new(|_, _| panic!("no scroll rollback should be needed")),
            state: Arc::new(Mutex::new(ControlState::new(enabled))),
        }
    }

    #[test]
    fn batch_steps_count_toward_the_existing_live_action_limit() {
        let owner = control_owner(true);
        let run = scope();
        for _ in 0..3 {
            drop(owner.begin_live_action(run, 12).unwrap());
        }
        assert!(owner.begin_live_action(run, 1).is_none());
    }

    #[test]
    fn focus_loss_preserves_live_actions_and_benchmarks_but_revokes_scroll() {
        let owner = control_owner(true);
        let run = scope();
        let scroll = owner.begin(run).unwrap();
        owner.focus_lost();
        assert!(!scroll.current());

        let live = owner.begin_live_action(run, 1).unwrap();
        owner.focus_lost();
        assert!(live.current());
        live.arm_benchmark_reload().unwrap();
        owner.focus_lost();
        assert!(live.current());
        owner.stop_live_action();
        assert!(!live.current());
    }

    #[test]
    fn settings_toggle_control_immediately_and_disabling_revokes_pending_action() {
        let owner = control_owner(false);
        let run = scope();
        assert!(!owner.enabled());
        assert!(owner.begin_live_action(run, 1).is_none());

        owner.set_enabled(true);
        assert!(owner.enabled());
        let pending = owner.begin_live_action(run, 1).unwrap();
        owner.set_enabled(true);
        assert!(pending.current());

        owner.set_enabled(false);
        assert!(!owner.enabled());
        assert!(!pending.current());
        assert!(owner.begin_live_action(run, 1).is_none());

        owner.set_enabled(true);
        let next = owner.begin_live_action(run, 1).unwrap();
        drop(pending);
        assert!(next.current());
        owner.stop_live_action();
        assert!(!next.current());
    }

    #[test]
    fn live_actions_are_sequential_and_bounded_independently_of_legacy_scroll() {
        let owner = control_owner(true);
        let run = scope();
        let scroll = owner.begin(run).unwrap();
        let modal = scroll.begin_prompt(run).unwrap();
        assert!(owner.begin_live_action(run, 1).is_none());
        drop(modal);
        scroll.finish_prompt().unwrap();
        drop(scroll);
        assert!(owner.begin(run).is_none());

        for _ in 0..36 {
            let action = owner.begin_live_action(run, 1).unwrap();
            assert!(owner.begin_live_action(run, 1).is_none());
            assert!(owner.begin_live_action(scope(), 1).is_none());
            assert!(owner.begin(scope()).is_none());
            drop(action);
        }
        assert!(owner.begin_live_action(run, 1).is_none());
        assert!(owner.begin(run).is_none());
        assert!(owner.begin_live_action(scope(), 1).is_some());

        owner.finish_run(run, false);
        let state = owner.state.lock().unwrap();
        assert!(!state.live_actions.contains_key(&run));
        assert!(!state.prompted.contains(&run));
    }

    #[test]
    fn applies_and_recovers_with_a_ten_second_deadline() {
        assert_eq!(APPLY_TIMEOUT, Duration::from_secs(10));
    }

    #[test]
    fn default_off_and_diagnostics_always_are_independent() {
        use zephium_core::preferences::{native_control_enabled, native_diagnostics_auto_share};
        assert!(native_diagnostics_auto_share(Some("always")));
        for saved in [None, Some("off"), Some("always")] {
            assert!(ControlState::new(native_control_enabled(saved))
                .begin(scope())
                .is_none());
        }
        assert!(ControlState::new(native_control_enabled(Some("confirm")))
            .begin(scope())
            .is_some());
    }

    #[test]
    fn stop_revokes_pending_and_old_identity_cannot_revoke_new_work() {
        let mut state = ControlState::new(true);
        let a = scope();
        let old = state.begin(a).unwrap();
        state.prompted.push(a);
        assert!(state.begin(scope()).is_none());
        state.revoke_if(|_| true);
        assert!(old.load(Ordering::Acquire));
        assert!(state.action(&old).is_none());
        assert!(state.begin(a).is_none());
        let live = state.begin(scope()).unwrap();
        state.revoke_if(|action| Arc::ptr_eq(&action.revoked, &old));
        assert!(!live.load(Ordering::Acquire));
        live.store(true, Ordering::Release);
        assert!(
            state.action(&live).is_none(),
            "the WinEvent fence refuses a late approval"
        );
    }

    #[test]
    fn lost_rollback_callback_cannot_block_control_or_clear_newer_recovery() {
        let now = Instant::now();
        let expired = Arc::new(AtomicBool::new(true));
        let active = Arc::new(AtomicBool::new(true));
        let mut state = ControlState::new(true);
        state.recovery = Some((expired.clone(), now - Duration::from_millis(1)));
        assert!(state.begin(scope()).is_some());
        state.revoke_if(|_| true);
        state.recovery = Some((active.clone(), now + Duration::from_secs(60)));
        state.finish_recovery(&expired);
        assert!(state.begin(scope()).is_none());
        state.finish_recovery(&active);
        assert!(state.begin(scope()).is_some());
    }

    #[test]
    fn delta_shape_and_bounds_are_closed() {
        for arguments in [
            json!({}),
            json!({"delta_px": 1, "script": "ignored"}),
            json!({"delta_px": "1"}),
            json!({"delta_px": 1.0}),
        ] {
            assert!(serde_json::from_value::<ScrollArguments>(arguments).is_err());
        }
        for value in [i32::MIN, -481, 0, 481, i32::MAX] {
            assert!(!valid_delta(value));
        }
        assert!(valid_delta(-480) && valid_delta(480));
    }

    #[tokio::test]
    async fn approval_after_deadline_or_stop_never_admits() {
        let (send, receive) = tokio::sync::oneshot::channel();
        send.send(true).unwrap();
        assert!(
            !wait_approval(
                receive,
                Instant::now() - Duration::from_millis(1),
                std::future::pending()
            )
            .await
        );
        let (send, receive) = tokio::sync::oneshot::channel();
        send.send(true).unwrap();
        assert!(
            !wait_approval(
                receive,
                Instant::now() + Duration::from_secs(1),
                std::future::ready(())
            )
            .await
        );
        let (send, receive) = tokio::sync::oneshot::channel();
        send.send(true).unwrap();
        assert!(
            wait_approval(
                receive,
                Instant::now() + Duration::from_secs(1),
                std::future::pending()
            )
            .await
        );
    }
}
