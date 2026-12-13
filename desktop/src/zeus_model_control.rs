//! Revocable Work Control for the selected Windows QA Browse tab.

use std::sync::{
    atomic::{AtomicBool, AtomicU8, Ordering},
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
const ACTION_QUEUE_TIMEOUT: Duration =
    Duration::from_millis(zephium_engine::ZEUS_MAX_OBSERVE_MS + 15_000);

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
    page_navigation: bool,
    profile_scoped_tab_close: bool,
    revocation_kind: Arc<AtomicU8>,
}

#[repr(u8)]
#[derive(Clone, Copy)]
enum RevocationKind {
    Stopped = 1,
    Permission,
    Scope,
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
            page_navigation: false,
            profile_scoped_tab_close: false,
            revocation_kind: Arc::new(AtomicU8::new(0)),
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
        kind: RevocationKind,
    ) -> Option<(ZeusScrollTarget, Arc<AtomicBool>)> {
        if !self.pending.as_ref().is_some_and(predicate) {
            return None;
        }
        let action = self.pending.take()?;
        // This fence is synchronous, even when the native host queue is busy.
        action.revocation_kind.store(kind as u8, Ordering::Relaxed);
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
    action_gate: tokio::sync::Mutex<()>,
    action_stop: tokio::sync::watch::Sender<()>,
}

impl WorkControlOwner {
    pub(crate) fn new(engine: Arc<WebviewEngine>, enabled: bool) -> Self {
        Self {
            rollback: Box::new(move |target, done| {
                engine.zeus_native_scroll_rollback(target, done)
            }),
            state: Arc::new(Mutex::new(ControlState::new(enabled))),
            action_gate: tokio::sync::Mutex::new(()),
            action_stop: tokio::sync::watch::Sender::new(()),
        }
    }

    async fn wait_for_action(
        &self,
        cancelled: impl std::future::Future,
    ) -> Result<tokio::sync::MutexGuard<'_, ()>, &'static str> {
        let mut stop = self.action_stop.subscribe();
        tokio::select! {
            biased;
            _ = stop.changed() => Err("cancelled"),
            _ = cancelled => Err("cancelled"),
            guard = tokio::time::timeout(ACTION_QUEUE_TIMEOUT, self.action_gate.lock()) => {
                guard.map_err(|_| "action_queue_timeout")
            }
        }
    }

    fn begin(&self, run: WorkScope) -> Option<ControlCall<'_>> {
        let mut state = self.state.lock().ok()?;
        let revoked = state.begin(run)?;
        Some(ControlCall {
            owner: self,
            revocation_kind: state.action(&revoked)?.revocation_kind.clone(),
            revoked,
            retain_undo: false,
        })
    }

    fn begin_live_action(&self, run: WorkScope, steps: usize) -> Option<ControlCall<'_>> {
        let mut state = self.state.lock().ok()?;
        let revoked = state.begin_live_action(run, steps)?;
        Some(ControlCall {
            owner: self,
            revocation_kind: state.action(&revoked)?.revocation_kind.clone(),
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
        let mut state = self.state.lock().ok()?;
        let revoked = state.begin_pending(None, true)?;
        Some(ControlCall {
            owner: self,
            revocation_kind: state.action(&revoked)?.revocation_kind.clone(),
            revoked,
            retain_undo: false,
        })
    }

    pub(crate) fn revoke_live_permission(&self) {
        self.revoke_with(
            |pending| pending.live_page_action,
            RevocationKind::Permission,
            false,
        );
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
        self.revoke(|_| true, RevocationKind::Permission);
    }

    pub(crate) fn stop(&self) {
        self.revoke(|_| true, RevocationKind::Stopped);
        self.action_stop.send_replace(());
    }

    pub(crate) fn stop_run(&self, profile: ProfileId, work: WorkId, execution: WorkExecutionId) {
        self.revoke(
            |action| {
                action.run.is_some_and(|run| {
                    run.profile == profile && run.work == work && run.execution == execution
                })
            },
            RevocationKind::Stopped,
        );
    }

    fn finish_run(&self, scope: WorkScope, retain_undo: bool) {
        if !retain_undo {
            self.revoke(|action| action.run == Some(scope), RevocationKind::Stopped);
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
                let document_event = matches!(
                    event,
                    EngineEvent::LoadingChanged { .. }
                        | EngineEvent::PresentationPending { .. }
                        | EngineEvent::PresentationReady { .. }
                );
                !action.profile_scoped_tab_close
                    && !(action.benchmark_reload && document_event
                        || action.page_navigation
                            && (document_event
                                || matches!(
                                    event,
                                    EngineEvent::UrlChanged { .. }
                                        | EngineEvent::NavigationFailed { .. }
                                        | EngineEvent::NavigationFailureReported { .. }
                                        | EngineEvent::NavigationBlocked { .. }
                                )))
                    && super::zeus_work_observe::engine_scope_affected(event, action.selected)
            },
            RevocationKind::Scope,
        );
    }

    pub(crate) fn shell_projection(&self, projection: &zephium_ipc::Projection) {
        self.revoke(
            |action| {
                !action.profile_scoped_tab_close
                    && !((action.benchmark_reload || action.page_navigation)
                        && matches!(projection, zephium_ipc::Projection::Tab(_)))
                    && super::zeus_work_observe::shell_scope_affected(
                        projection,
                        action.selected,
                        action.explicit_tab,
                    )
            },
            RevocationKind::Scope,
        );
    }

    pub(crate) fn focus_lost(&self) {
        // An already-attached WinEvent watcher judges each foreground event
        // while consent transitions between the main window and its modal.
        self.revoke(
            |action| !action.modal_pending && !action.live_page_action,
            RevocationKind::Scope,
        );
    }

    fn revoke(&self, predicate: impl FnOnce(&Pending) -> bool, kind: RevocationKind) {
        self.revoke_with(predicate, kind, matches!(kind, RevocationKind::Permission));
    }

    fn revoke_with(
        &self,
        predicate: impl FnOnce(&Pending) -> bool,
        kind: RevocationKind,
        disable: bool,
    ) {
        let target = self.state.lock().ok().and_then(|mut state| {
            if disable {
                state.enabled = false;
            }
            state.revoke_if(predicate, kind)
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
    revocation_kind: Arc<AtomicU8>,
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
        action.page_navigation = false;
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

    fn permit_page_navigation(
        &self,
        scope: ZeusSelectedBrowseScope,
        explicit_tab: bool,
    ) -> Option<()> {
        let mut state = self.owner.state.lock().ok()?;
        let action = state.action(&self.revoked)?;
        action.selected = Some(scope);
        action.explicit_tab = explicit_tab;
        action.page_navigation = true;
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

    fn arm_tab_close(&self) -> Option<()> {
        let mut state = self.owner.state.lock().ok()?;
        // Closing changes the view and item projections itself. The Shell
        // checks profile and tab ownership at dispatch; delivery rechecks the
        // profile. Stop and permission changes still revoke this call.
        state.action(&self.revoked)?.profile_scoped_tab_close = true;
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
            self.owner.revoke(
                |action| Arc::ptr_eq(&action.revoked, &self.revoked),
                RevocationKind::Stopped,
            );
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
    CloseTab(ItemId),
    Action(serde_json::Value),
    Benchmark(ZeusPageExperiment),
    OpenTab { url: String, background: bool },
}

fn is_mutating_page_operation(operation: &LivePageOperation) -> bool {
    match operation {
        LivePageOperation::OpenTab { .. }
        | LivePageOperation::CloseTab(_)
        | LivePageOperation::FocusTab(_)
        | LivePageOperation::Benchmark(_) => true,
        LivePageOperation::Action(args) => matches!(
            args["action"].as_str(),
            Some(
                "navigate"
                    | "reload"
                    | "back"
                    | "forward"
                    | "click"
                    | "type"
                    | "press_key"
                    | "batch"
                    | "scroll"
            )
        ),
    }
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
    // Acquire before reserving the single pending slot. The call drops before
    // the gate guard, so the next action can reserve the slot on wakeup.
    let _action_guard = if is_mutating_page_operation(&operation) {
        match owner
            .wait_for_action(context.probe().wait_cancelled())
            .await
        {
            Ok(guard) => Some(guard),
            Err(reason) => return denied(reason),
        }
    } else {
        None
    };
    let engine = work.developer_engine();
    let closing_tab = matches!(operation, LivePageOperation::CloseTab(_));
    if !owner.enabled() {
        if closing_tab {
            return super::zeus_model_developer_tools::diagnostic_outcome(close_tab_denied());
        }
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
        if closing_tab {
            return super::zeus_model_developer_tools::diagnostic_outcome(close_tab_denied());
        }
        return denied("unavailable");
    };
    if let LivePageOperation::FocusTab(tab) = operation {
        if context.cancelled().await || !live_control_allowed(work) || !call.current() {
            return denied("scope_changed");
        }
        let result = tokio::select! {
            biased;
            _ = context.probe().wait_cancelled() => return denied("cancelled"),
            result = focus_tab_with_gate_held(shell, run.profile, tab, &call) => result,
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
    let operation = match operation {
        LivePageOperation::Benchmark(experiment) => {
            let Some(scope) = target
                .query(shell)
                .await
                .filter(|scope| scope.profile == run.profile)
            else {
                return denied("scope_changed");
            };
            if call.select_target(scope, target.explicit_tab()).is_none() {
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
        operation => operation,
    };
    let result = tokio::select! {
        biased;
        _ = context.probe().wait_cancelled() => {
            if closing_tab { close_tab_denied() } else { page_scope_error("stopped") }
        },
        result = dispatch_page_operation(work, shell, (run.profile, Some(run.work)), target, &call, operation, observed_tab) => result,
    };
    if context.cancelled().await {
        let refusal = if closing_tab {
            close_tab_denied()
        } else {
            page_scope_error("stopped")
        };
        return super::zeus_model_developer_tools::diagnostic_outcome(refusal);
    }
    super::zeus_model_developer_tools::diagnostic_outcome(result)
}

type PageValue = serde_json::Value;

fn page_scope_error(kind: &str) -> PageValue {
    json!({"ok":false,"error":"Page action scope or permission changed.","error_kind":kind})
}

fn page_failure(kind: &str, error: &str) -> PageValue {
    json!({"ok":false, "error_kind":kind,"error":error})
}

pub(super) fn close_tab_denied() -> PageValue {
    json!({"ok":false,"action":"close_tab","error_kind":"permission_revoked",
        "error":"Browser control is required and the request must remain in the admitted Browse scope."})
}

fn close_tab_reply(outcome: zephium_app::ZeusCloseBrowseTabOutcome) -> PageValue {
    use zephium_app::ZeusCloseBrowseTabOutcome::*;

    match outcome {
        Closed {
            closed_tab_id,
            remaining_tabs,
            active_tab_id,
        } => json!({
            "ok":true, "action":"close_tab", "closed_tab_id":closed_tab_id,
            "remaining_tabs":remaining_tabs, "active_tab_id":active_tab_id
        }),
        CannotCloseLastTab => {
            json!({"ok":false,"action":"close_tab","error_kind":"cannot_close_last_tab",
            "error":"The tab is the last ordinary tab in its window."})
        }
        NotFound => json!({"ok":false,"action":"close_tab","error_kind":"tab_not_found",
            "error":"The ordinary tab was not found in the admitted profile."}),
        Denied => close_tab_denied(),
    }
}

pub(super) fn document_id(witness: ZeusNativeDocumentWitness) -> String {
    format!(
        "{}:{}:{}",
        witness.tab, witness.committed_epoch, witness.committed_generation
    )
}

async fn tab_row(
    shell: &Handle,
    profile: ProfileId,
    tab: ItemId,
) -> Option<zephium_app::ZeusBrowseTab> {
    super::zeus_work_observe::receive_shell(shell.zeus_browse_tabs(profile))
        .await?
        .into_iter()
        .find(|row| row.tab_id == tab)
}

async fn page_scope_error_if_changed(
    work: &super::work_product::WorkProductState,
    shell: &Handle,
    call: &ControlCall<'_>,
    target: BrowseTarget,
    scope: ZeusSelectedBrowseScope,
) -> Option<PageValue> {
    let current_scope = target.query_tab_scope(shell).await;
    let profile = super::zeus_work_observe::receive_shell(shell.zeus_browse_profile()).await;
    let missing =
        if current_scope != Some(scope) && profile.is_some_and(|(id, _)| id == scope.profile) {
            super::zeus_work_observe::receive_shell(shell.zeus_browse_tabs(scope.profile))
                .await
                .is_some_and(|rows| rows.iter().all(|row| row.tab_id != scope.tab))
        } else {
            false
        };
    let revoked = !call.current();
    let reason = call.revocation_kind.load(Ordering::Relaxed);
    if !live_control_allowed(work) || reason == RevocationKind::Permission as u8 {
        Some(page_scope_error("permission_revoked"))
    } else if reason == RevocationKind::Stopped as u8 {
        Some(page_scope_error("stopped"))
    } else if missing {
        Some(page_scope_error("tab_closed"))
    } else if current_scope != Some(scope)
        || profile.is_none_or(|(id, _)| id != scope.profile)
        || revoked
    {
        Some(page_scope_error("scope_lost"))
    } else {
        None
    }
}

async fn committed_page(
    shell: &Handle,
    engine: &WebviewEngine,
    target: BrowseTarget,
    scope: ZeusSelectedBrowseScope,
) -> Option<(ZeusNativeDocumentWitness, zephium_app::ZeusBrowseTab)> {
    if target.query(shell).await != Some(scope) {
        return None;
    }
    let identity = witness(engine, scope).await?;
    let row = tab_row(shell, scope.profile, scope.tab)
        .await
        .filter(|row| row.committed)?;
    (witness(engine, scope).await == Some(identity)).then_some((identity, row))
}

fn navigation_receipt(
    out: &mut PageValue,
    tab: ItemId,
    post: Option<(ZeusNativeDocumentWitness, &zephium_app::ZeusBrowseTab)>,
) {
    out["tab_id"] = json!(tab);
    out["committed"] = json!(post.is_some());
    if let Some((identity, row)) = post {
        out["document_id"] = json!(document_id(identity));
        out["final_url"] = json!(row.url_origin_path);
        out["query_redacted"] = json!(row.query_redacted);
    }
}

fn uses_shell_navigation(open: Option<bool>, name: &str) -> bool {
    open.is_some() || name == "navigate"
}

fn navigation_changed(
    before: Option<ZeusNativeDocumentWitness>,
    baseline_url: Option<u64>,
    identity: ZeusNativeDocumentWitness,
    row: &zephium_app::ZeusBrowseTab,
) -> bool {
    Some(identity) != before || (baseline_url.is_some() && row.url_revision != baseline_url)
}

fn reconcile_navigation(
    name: &str,
    tab: ItemId,
    before: Option<ZeusNativeDocumentWitness>,
    baseline_url: Option<u64>,
    post: Option<(ZeusNativeDocumentWitness, &zephium_app::ZeusBrowseTab)>,
    timed_out: bool,
    failure: PageValue,
) -> PageValue {
    let mut out = if post.is_some_and(|(id, row)| navigation_changed(before, baseline_url, id, row))
    {
        json!({"ok":true,"action":name})
    } else if timed_out || failure["timed_out"] == true {
        json!({"ok":false,"action":name,"error_kind":"navigation_timeout","timed_out":true,
            "error":"Navigation did not commit before the deadline."})
    } else {
        failure
    };
    navigation_receipt(&mut out, tab, post);
    out
}

fn pending_open_receipt(tab: ItemId, background: bool) -> PageValue {
    let mut out = json!({"ok":true,"action":"open_tab","background":background,"loading":true});
    navigation_receipt(&mut out, tab, None);
    out
}

fn navigated_receipt(
    name: &str,
    out: PageValue,
    before: ZeusNativeDocumentWitness,
    post: (ZeusNativeDocumentWitness, &zephium_app::ZeusBrowseTab),
) -> PageValue {
    // Results tied to the old document must never cross the delivery fence.
    let steps = out["results"].as_array().map(|results| {
        results
            .iter()
            .map(|entry| {
                let mut receipt =
                    json!({"ok":entry["ok"],"action":entry["action"],"payload_omitted":true});
                if let Some(duration) = entry.get("duration_ms") {
                    receipt["duration_ms"] = duration.clone();
                }
                if entry["value_kind"] == "navigation_interrupted" {
                    receipt["value_kind"] = json!("navigation_interrupted");
                }
                receipt
            })
            .collect::<Vec<_>>()
    });
    let interrupted = steps.as_ref().is_some_and(|steps| {
        steps
            .iter()
            .any(|step| step["value_kind"] == "navigation_interrupted")
    });
    let mut reply = json!({"ok":!interrupted,"action":name,"navigated":true,"effect_status":"navigated",
        "action_acknowledged":!out.is_null(),
        "pre_document_id":document_id(before),"post_document_id":document_id(post.0),
        "post_url":post.1.url_origin_path,"stale_refs":true});
    if name == "batch" {
        reply["navigation_boundary"] = json!(true);
        if let Some(steps) = steps {
            reply["completed"] = json!(steps.len());
            reply["results"] = json!(steps);
            reply["total"] = out["total"].clone();
        }
    }
    navigation_receipt(&mut reply, before.tab, Some(post));
    reply
}

pub(super) async fn dispatch_page_operation(
    work: &super::work_product::WorkProductState,
    shell: &Handle,
    research_scope: (ProfileId, Option<WorkId>),
    target: BrowseTarget,
    call: &ControlCall<'_>,
    operation: LivePageOperation,
    observed_tab: &mut Option<ItemId>,
) -> PageValue {
    let (profile, _) = research_scope;
    if let LivePageOperation::CloseTab(tab) = operation {
        if !live_control_allowed(work) || call.arm_tab_close().is_none() {
            return close_tab_denied();
        }
        let deadline = Instant::now() + APPLY_TIMEOUT;
        let Ok(outcome) = tokio::time::timeout_at(
            deadline.into(),
            shell.zeus_close_browse_tab(profile, tab, call.revocation(), deadline),
        )
        .await
        else {
            return close_tab_denied();
        };
        let current = super::zeus_work_observe::receive_shell(shell.zeus_browse_profile()).await;
        if current.is_none_or(|(current_profile, _)| current_profile != profile)
            || !live_control_allowed(work)
            || !call.current()
        {
            return close_tab_denied();
        }
        if matches!(
            outcome,
            zephium_app::ZeusCloseBrowseTabOutcome::Closed { .. }
        ) {
            *observed_tab = Some(tab);
        }
        return close_tab_reply(outcome);
    }
    let Some(scope) = target
        .query_tab_scope(shell)
        .await
        .filter(|scope| scope.profile == profile)
    else {
        let kind = if !live_control_allowed(work) {
            "permission_revoked"
        } else if !call.current()
            && call.revocation_kind.load(Ordering::Relaxed) == RevocationKind::Stopped as u8
        {
            "stopped"
        } else {
            "scope_lost"
        };
        return page_scope_error(kind);
    };
    let (name, arguments, open) = match operation {
        LivePageOperation::OpenTab { url, background } => {
            ("open_tab".to_owned(), json!({"url":url}), Some(background))
        }
        LivePageOperation::Action(args) => (
            args["action"].as_str().unwrap_or_default().to_owned(),
            args,
            None,
        ),
        _ => unreachable!("only page actions arrive here"),
    };
    let lifecycle = matches!(
        name.as_str(),
        "open_tab" | "navigate" | "reload" | "back" | "forward"
    );
    let incidental = matches!(name.as_str(), "click" | "type" | "press_key" | "batch");
    let can_navigate = lifecycle || incidental;
    let wait_for_ready = target.explicit_tab()
        && matches!(name.as_str(), "wait_for_selector" | "wait_for_condition");
    let capture_beyond_viewport = arguments["capture_beyond_viewport"]
        .as_bool()
        .unwrap_or(false);
    if can_navigate || wait_for_ready {
        let _ = call.permit_page_navigation(scope, target.explicit_tab() || open.is_some());
    } else {
        let _ = call.select_target(scope, target.explicit_tab());
    }
    if let Some(error) = page_scope_error_if_changed(work, shell, call, target, scope).await {
        return error;
    }
    *observed_tab = Some(scope.tab);
    let engine = work.developer_engine();
    let readiness_deadline = wait_for_ready.then(|| {
        Instant::now() + super::zeus_model_developer_tools::page_action_budget(&arguments)
    });
    let mut before = if open.is_none() && target.query(shell).await == Some(scope) {
        witness(engine, scope).await
    } else {
        None
    };
    if let Some(readiness_deadline) = readiness_deadline {
        while before.is_none() && Instant::now() < readiness_deadline {
            tokio::time::sleep_until(
                readiness_deadline
                    .min(Instant::now() + Duration::from_millis(40))
                    .into(),
            )
            .await;
            if let Some(error) = page_scope_error_if_changed(work, shell, call, target, scope).await
            {
                return error;
            }
            before = committed_page(shell, engine, target, scope)
                .await
                .map(|(id, _)| id);
        }
        // Once there is a document, normal document-change revocation applies.
        let _ = call.select_target(scope, true);
    }
    let baseline_url = if (can_navigate || name == "wait_for_condition") && before.is_some() {
        tab_row(shell, profile, scope.tab)
            .await
            .and_then(|row| row.url_revision)
    } else {
        None
    };
    if let Some(error) = page_scope_error_if_changed(work, shell, call, target, scope).await {
        return error;
    }
    let shell_navigation = uses_shell_navigation(open, &name);
    let deadline = if shell_navigation {
        Instant::now() + APPLY_TIMEOUT
    } else {
        readiness_deadline.unwrap_or_else(|| {
            Instant::now() + super::zeus_model_developer_tools::page_action_budget(&arguments)
        })
    };
    let mut result = None;
    let mut tab = scope.tab;
    let mut delivery_target = target;
    let mut delivery_scope = scope;
    let timed_out;
    if shell_navigation {
        let url = arguments["url"]
            .as_str()
            .expect("validated navigation URL")
            .to_owned();
        let admitted = tokio::time::timeout_at(
            deadline.into(),
            shell.zeus_navigate_browse_tab(
                scope,
                !target.explicit_tab(),
                url,
                open,
                call.revocation(),
                deadline,
            ),
        )
        .await;
        timed_out = admitted.is_err();
        if let Ok(Some(id)) = admitted {
            tab = id;
            *observed_tab = Some(id);
            result = Some(json!({"ok":true,"action":name}));
            if let Some(background) = open {
                result.as_mut().unwrap()["background"] = json!(background);
                delivery_target = BrowseTarget::Tab { profile, tab };
                delivery_scope = ZeusSelectedBrowseScope { tab, ..scope };
                if !background {
                    // Foreground opens use the focused window's placement.
                    if let Some(opened) = delivery_target.query_tab_scope(shell).await {
                        delivery_scope = opened;
                    }
                }
                let _ = call.permit_page_navigation(delivery_scope, true);
            }
        }
    } else if let Some(identity) = before {
        let (send, receive) = tokio::sync::oneshot::channel();
        let archive = (name == "screenshot"
            || (name == "batch"
                && arguments["steps"]
                    .as_array()
                    .is_some_and(|steps| steps.iter().any(|step| step["action"] == "screenshot"))))
        .then(|| {
            let execution_id = call.owner.state.lock().ok().and_then(|mut state| {
                state
                    .action(&call.revoked)?
                    .run
                    .map(|run| run.execution.to_string())
            });
            super::zeus_model_developer_tools::screenshot_archive(
                research_scope,
                identity,
                execution_id,
            )
        });
        engine.zeus_developer_page_action(
            identity,
            arguments,
            archive,
            call.revocation(),
            deadline,
            move |value| {
                let _ = send.send(value);
            },
        );
        let reply = tokio::time::timeout_at(deadline.into(), receive).await;
        timed_out = reply.is_err();
        result = reply.ok().and_then(Result::ok).flatten();
    } else {
        return page_failure(
            "document_unavailable",
            "Target tab has no committed document witness.",
        );
    }
    if let Some(error) =
        page_scope_error_if_changed(work, shell, call, delivery_target, delivery_scope).await
    {
        if name == "wait_for_condition"
            && error["error_kind"] == "scope_lost"
            && target.query_tab_scope(shell).await == Some(scope)
            && (witness(engine, scope).await != before
                || (baseline_url.is_some()
                    && tab_row(shell, profile, scope.tab)
                        .await
                        .and_then(|row| row.url_revision)
                        != baseline_url))
        {
            return json!({"ok":false,"action":name,"value_kind":"navigation_interrupted",
                "error_kind":"document_changed"});
        }
        return error;
    }
    let failure = || {
        if name == "eval_js" {
            if timed_out {
                json!({"ok":false,"action":"eval_js","value_kind":"timeout","error":"JavaScript evaluation timed out."})
            } else {
                json!({"ok":false,"action":"eval_js","value_kind":"exception",
                    "exception_message":"JavaScript evaluation could not be confirmed."})
            }
        } else if name == "screenshot" {
            json!({"ok":false,"action":name,"screenshot_error_kind":"capture_failed",
                "capture_beyond_viewport":capture_beyond_viewport,
                "error":"Screenshot capture could not be confirmed."})
        } else if name == "wait_for_condition" {
            json!({"ok":false,"action":name,"value_kind":"evaluation_unavailable",
                "error_kind":"action_failed","error":"Condition evaluation could not be confirmed."})
        } else {
            page_failure(
                "action_failed",
                "Page action failed or could not be confirmed.",
            )
        }
    };
    if !can_navigate {
        if witness(engine, scope).await != before {
            if name == "wait_for_condition" {
                return json!({"ok":false,"action":name,"value_kind":"navigation_interrupted",
                    "error_kind":"document_changed"});
            }
            return page_failure(
                "document_changed",
                "The document changed during the page action.",
            );
        }
        let mut out = result.unwrap_or_else(failure);
        if name == "ax_snapshot" && out["ok"] == true {
            super::zeus_model_developer_tools::project_snapshot_url(shell, profile, tab, &mut out)
                .await;
            if witness(engine, scope).await != before {
                return page_failure(
                    "document_changed",
                    "The document changed during the page action.",
                );
            }
        }
        return page_scope_error_if_changed(work, shell, call, target, scope)
            .await
            .unwrap_or(out);
    }
    if lifecycle && result.as_ref().is_none_or(|out| out["ok"] != true) {
        let out = result.unwrap_or_else(failure);
        if name != "open_tab" {
            let post = committed_page(shell, engine, delivery_target, delivery_scope).await;
            if let Some(error) =
                page_scope_error_if_changed(work, shell, call, delivery_target, delivery_scope)
                    .await
            {
                return error;
            }
            return reconcile_navigation(
                &name,
                tab,
                before,
                baseline_url,
                post.as_ref().map(|(id, row)| (*id, row)),
                timed_out || Instant::now() >= deadline,
                out,
            );
        }
        return out;
    }

    let commit_deadline = Instant::now() + APPLY_TIMEOUT;
    let detect_deadline = Instant::now() + Duration::from_millis(400);
    let mut document_transition = false;
    loop {
        if let Some(error) =
            page_scope_error_if_changed(work, shell, call, delivery_target, delivery_scope).await
        {
            return error;
        }
        let post = committed_page(shell, engine, delivery_target, delivery_scope).await;
        if let Some((identity, row)) = post.as_ref() {
            if navigation_changed(before, baseline_url, *identity, row) {
                if let Some(error) =
                    page_scope_error_if_changed(work, shell, call, delivery_target, delivery_scope)
                        .await
                {
                    return error;
                }
                if let Some(before) = before.filter(|_| incidental) {
                    return navigated_receipt(
                        &name,
                        result.unwrap_or_default(),
                        before,
                        (*identity, row),
                    );
                }
                let mut out = result.unwrap_or_else(failure);
                navigation_receipt(&mut out, tab, Some((*identity, row)));
                return out;
            }
        } else {
            document_transition = true;
        }
        // An observed transition can take longer to commit than it takes to
        // detect whether an otherwise successful click stayed in place.
        let waiting_for_commit = lifecycle || document_transition;
        if Instant::now()
            >= if waiting_for_commit {
                commit_deadline
            } else {
                detect_deadline
            }
        {
            if incidental && !document_transition {
                let mut out = result.unwrap_or_else(failure);
                // The old result is still fenced by the original document.
                if witness(engine, scope).await != before {
                    return page_failure(
                        "document_changed",
                        "The document changed during the page action.",
                    );
                }
                if let Some(after) = out.get_mut("after") {
                    if let Some((_, row)) = post {
                        after["url"] = json!(row.url_origin_path);
                        after["query_redacted"] = json!(row.query_redacted);
                    }
                }
                return page_scope_error_if_changed(work, shell, call, target, scope)
                    .await
                    .unwrap_or(out);
            }
            let out = if let Some(background) = open {
                // The shell admitted the open. The native document is still
                // awaiting readiness and can be targeted by tab ID.
                pending_open_receipt(tab, background)
            } else if lifecycle {
                reconcile_navigation(
                    &name,
                    tab,
                    before,
                    baseline_url,
                    post.as_ref().map(|(id, row)| (*id, row)),
                    true,
                    PageValue::Null,
                )
            } else {
                let mut out = page_failure(
                    "readiness_timeout",
                    "Target tab did not reach a committed document before the readiness deadline.",
                );
                navigation_receipt(&mut out, tab, None);
                out
            };
            return page_scope_error_if_changed(work, shell, call, delivery_target, delivery_scope)
                .await
                .unwrap_or(out);
        }
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
}

pub(super) async fn dispatch_focus_tab(
    shell: &Handle,
    profile: ProfileId,
    tab: ItemId,
    call: &ControlCall<'_>,
) -> Option<serde_json::Value> {
    let _guard = call
        .owner
        .wait_for_action(std::future::pending::<()>())
        .await
        .ok()?;
    focus_tab_with_gate_held(shell, profile, tab, call).await
}

async fn focus_tab_with_gate_held(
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
    let until = deadline.min(Instant::now() + Duration::from_millis(500));
    let mut actual_tab = None;
    while call.current() && Instant::now() < until {
        let Ok(selected) = tokio::time::timeout_at(
            until.into(),
            BrowseTarget::Selected {
                require_foreground: false,
            }
            .query_tab_scope(shell),
        )
        .await
        else {
            break;
        };
        if !call.current() {
            return None;
        }
        actual_tab = selected
            .filter(|scope| scope.profile == profile)
            .map(|scope| scope.tab);
        if actual_tab == Some(tab) {
            return Some(json!({"ok":true,"action":"focus_tab","tab_id":tab,
                "selected":true,"verified":true}));
        }
        tokio::time::sleep_until(until.min(Instant::now() + Duration::from_millis(25)).into())
            .await;
    }
    call.current().then(|| {
        json!({"ok":false,"action":"focus_tab","tab_id":tab,
        "selected":false,"actual_selected_tab_id":actual_tab,"error_kind":"focus_not_confirmed",
        "error":"Tab focus was admitted but browser selection did not switch to the target tab."})
    })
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

    #[test]
    fn only_mutating_page_operations_use_the_action_gate() {
        assert!(is_mutating_page_operation(&LivePageOperation::OpenTab {
            url: "https://example.com".into(),
            background: false,
        }));
        for action in [
            "navigate",
            "reload",
            "back",
            "forward",
            "click",
            "type",
            "press_key",
            "batch",
            "scroll",
        ] {
            assert!(
                is_mutating_page_operation(&LivePageOperation::Action(json!({"action": action}),)),
                "{action}"
            );
        }
        for action in [
            "list_tabs",
            "eval_js",
            "ax_snapshot",
            "query_dom",
            "adblock_log",
            "screenshot",
            "wait_for_selector",
            "wait_for_condition",
        ] {
            assert!(
                !is_mutating_page_operation(&LivePageOperation::Action(json!({"action": action}),)),
                "{action}"
            );
        }
    }

    #[test]
    fn open_tab_readiness_deadline_reports_the_admitted_tab_as_loading() {
        let tab = ItemId::generate();
        assert_eq!(
            pending_open_receipt(tab, false),
            json!({
                "ok": true, "action": "open_tab", "background": false,
                "tab_id": tab, "committed": false, "loading": true
            })
        );
    }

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
            action_gate: tokio::sync::Mutex::new(()),
            action_stop: tokio::sync::watch::Sender::new(()),
        }
    }

    #[tokio::test]
    async fn live_actions_admit_in_fifo_order() {
        let owner = control_owner(true);
        let run = scope();
        let order = Mutex::new(Vec::new());
        let action = |index| {
            let (owner, order) = (&owner, &order);
            async move {
                let _guard = owner
                    .wait_for_action(std::future::pending::<()>())
                    .await
                    .unwrap();
                let call = owner.begin_live_action(run, 1).unwrap();
                tokio::task::yield_now().await;
                assert!(call.current());
                order.lock().unwrap().push(index);
            }
        };
        let initial_guard = owner.action_gate.lock().await;
        tokio::join!(
            biased;
            action(1),
            action(2),
            async { drop(initial_guard) },
        );
        assert_eq!(*order.lock().unwrap(), [1, 2]);
    }

    #[tokio::test]
    async fn stop_cancels_queued_live_action() {
        let owner = control_owner(true);
        let _guard = owner.action_gate.lock().await;
        let (result, ()) = tokio::join!(
            biased;
            owner.wait_for_action(std::future::pending::<()>()),
            async { owner.stop() },
        );
        assert_eq!(result.err(), Some("cancelled"));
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
    fn zeus_model_page_navigation_survives_document_events_but_stop_still_revokes() {
        use zephium_core::ports::engine::EngineEvent;
        let owner = control_owner(true);
        let scope = ZeusSelectedBrowseScope {
            profile: ProfileId::from(1),
            space: zephium_core::ids::SpaceId::from(1),
            window: 1,
            tab: ItemId::generate(),
        };
        let call = owner.begin_owner_tab_action().unwrap();
        call.permit_page_navigation(scope, false).unwrap();
        owner.engine_event(&EngineEvent::LoadingChanged {
            id: scope.tab,
            loading: true,
        });
        assert!(call.current());
        owner.stop();
        assert!(!call.current());
        assert_eq!(
            call.revocation_kind.load(Ordering::Relaxed),
            RevocationKind::Stopped as u8
        );

        let call = owner.begin_owner_tab_action().unwrap();
        call.permit_page_navigation(scope, false).unwrap();
        owner.engine_event(&EngineEvent::Crashed { id: scope.tab });
        assert!(!call.current());
        assert_eq!(
            call.revocation_kind.load(Ordering::Relaxed),
            RevocationKind::Scope as u8
        );

        let call = owner.begin_owner_tab_action().unwrap();
        call.permit_page_navigation(scope, false).unwrap();
        owner.set_enabled(false);
        owner.set_enabled(true);
        assert!(!call.current());
        assert_eq!(
            call.revocation_kind.load(Ordering::Relaxed),
            RevocationKind::Permission as u8
        );
    }

    #[test]
    fn zeus_model_close_tab_survives_successor_loading_but_remains_revocable() {
        use zephium_core::ports::engine::EngineEvent;

        let owner = control_owner(true);
        let call = owner.begin_owner_tab_action().unwrap();
        call.arm_tab_close().unwrap();
        owner.engine_event(&EngineEvent::LoadingChanged {
            id: ItemId::generate(),
            loading: true,
        });
        assert!(call.current());
        owner.stop();
        assert!(!call.current());

        let call = owner.begin_live_action(scope(), 1).unwrap();
        call.arm_tab_close().unwrap();
        owner.set_enabled(false);
        assert!(!call.current());
    }

    #[test]
    fn shell_navigation_includes_existing_tabs() {
        assert!(uses_shell_navigation(None, "navigate"));
        assert!(uses_shell_navigation(Some(false), "open_tab"));
        assert!(uses_shell_navigation(Some(true), "open_tab"));
        assert!(!uses_shell_navigation(None, "reload"));
    }

    #[test]
    fn navigation_timeout_reports_current_document_or_recovers_commit() {
        let tab = ItemId::generate();
        let id = ZeusNativeDocumentWitness {
            profile: ProfileId::from(1),
            tab,
            committed_epoch: 5,
            committed_generation: 5,
        };
        let row = zephium_app::ZeusBrowseTab {
            tab_id: tab,
            title: String::new(),
            url_origin_path: Some("https://example.test/".into()),
            query_redacted: false,
            url_revision: Some(2),
            selected: true,
            webview_ready: true,
            committed: true,
        };
        let reconcile = |before, revision, timeout| {
            reconcile_navigation(
                "navigate",
                tab,
                Some(before),
                Some(revision),
                Some((id, &row)),
                timeout,
                json!({"ok":false,"error_kind":"action_failed"}),
            )
        };
        let out = reconcile(id, 2, true);
        assert_eq!(out["ok"], false);
        assert_eq!(out["error_kind"], "navigation_timeout");
        assert_eq!(out["timed_out"], true);
        assert_eq!(out["committed"], true);
        assert_eq!(out["final_url"], "https://example.test/");
        assert_eq!(reconcile(id, 2, false)["error_kind"], "action_failed");
        for out in [
            reconcile(id, 1, true),
            reconcile(
                ZeusNativeDocumentWitness {
                    committed_epoch: 4,
                    ..id
                },
                2,
                false,
            ),
        ] {
            assert_eq!(out["ok"], true);
            assert_eq!(out["document_id"], document_id(id));
            assert!(out.get("error_kind").is_none());
        }
    }

    #[test]
    fn zeus_model_navigation_receipt_discards_stale_document_data() {
        let tab = ItemId::generate();
        let before = ZeusNativeDocumentWitness {
            profile: ProfileId::from(1),
            tab,
            committed_epoch: 5,
            committed_generation: 5,
        };
        let after = ZeusNativeDocumentWitness {
            committed_epoch: 6,
            committed_generation: 6,
            ..before
        };
        let row = zephium_app::ZeusBrowseTab {
            tab_id: tab,
            title: "Search".into(),
            url_origin_path: Some("https://example.test/?q=fox".into()),
            query_redacted: true,
            url_revision: Some(123),
            selected: true,
            webview_ready: true,
            committed: true,
        };
        let stale = json!({"total":3,"results":[{"ok":true,"action":"ax_snapshot","elements":["private document data"]},{"ok":true,"action":"click"}]});
        let out = navigated_receipt("batch", stale, before, (after, &row));
        assert_eq!(out["ok"], true);
        assert_eq!(out["effect_status"], "navigated");
        assert_eq!(out["stale_refs"], true);
        assert_ne!(out["pre_document_id"], out["post_document_id"]);
        assert_eq!(out["final_url"], "https://example.test/?q=fox");
        assert_eq!(out["query_redacted"], true);
        assert_eq!(out["completed"], 2);
        assert_eq!(out["total"], 3);
        assert!(!out.to_string().contains("private document data"));
        assert!(!out.to_string().contains("url_revision"));

        let interrupted = json!({"total":2,"results":[{"ok":false,"action":"wait_for_condition",
            "value_kind":"navigation_interrupted","duration_ms":30,"last_value":"stale"}]});
        let out = navigated_receipt("batch", interrupted, before, (after, &row));
        assert_eq!(out["ok"], false);
        assert_eq!(out["results"][0]["value_kind"], "navigation_interrupted");
        assert_eq!(out["results"][0]["duration_ms"], 30);
        assert!(out["results"][0].get("last_value").is_none());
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
        owner.stop();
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
        owner.stop();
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
        state.revoke_if(|_| true, RevocationKind::Stopped);
        assert!(old.load(Ordering::Acquire));
        assert!(state.action(&old).is_none());
        assert!(state.begin(a).is_none());
        let live = state.begin(scope()).unwrap();
        state.revoke_if(
            |action| Arc::ptr_eq(&action.revoked, &old),
            RevocationKind::Stopped,
        );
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
        state.revoke_if(|_| true, RevocationKind::Stopped);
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
