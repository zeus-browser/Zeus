//! Privileged Work intent transport. Serialized data cannot create an attempt.
use tauri::{Manager, WebviewWindow};
use zephium_core::work::{WorkCommandId, WorkId};
use zephium_core::{ids::ProfileId, work::WorkError};
use zephium_ipc::work::{WorkCallV1, WorkResponseV1};
use zephium_ipc::work::{WorkOperationResponseV1, WorkOperationStateV1, WorkOperationV1};

#[cfg(feature = "work-product")]
pub(crate) struct WorkProductState {
    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    store: std::sync::Arc<zephium_store::SqliteStore>,
    pub(crate) operations: super::work_operations::WorkOperations,
    providers: std::sync::Arc<super::work_provider::WorkProviders>,
    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    pub(crate) developer_observe: super::zeus_work_observe::WorkObserveOwner,
    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    pub(crate) developer_control: super::zeus_model_control::WorkControlOwner,
    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    pub(crate) developer_jobs: super::zeus_model_developer_tools::Jobs,
    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    pub(crate) developer_ab_experiments: super::zeus_model_developer_tools::Experiments,
    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    pub(crate) developer_runs: super::zeus_model_developer_tools::RunsStore,
    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    pub(crate) developer_probes: super::zeus_model_developer_tools::ProbeStore,
    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    pub(crate) native_control_generation: std::sync::Mutex<u64>,
    // Borrow the SAME engine as Work providers; no second WebView, profile,
    // background window or native diagnostics worker is created.
    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    native_observe_engine: std::sync::Arc<zephium_engine::WebviewEngine>,
    /// Immediately reflects an admitted Work settings choice while its
    /// persisted store operation settles. 0=ask, 1=always, 2=full.
    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    diagnostic_mode: std::sync::atomic::AtomicU8,
}

#[cfg(all(
    target_os = "windows",
    feature = "zeus-native-qa",
    feature = "work-product"
))]
fn diagnostic_mode(value: &str) -> u8 {
    match value {
        "full" => 2,
        "always" => 1,
        _ => 0,
    }
}
#[cfg(feature = "work-product")]
impl WorkProductState {
    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    pub fn multi_tab_concurrency_preference(&self) -> usize {
        use zephium_core::ports::store::Store;
        zephium_core::preferences::work_multi_tab_concurrency(
            self.store
                .app_setting("work.multi-tab-concurrency")
                .as_deref(),
        )
    }

    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    pub fn parallel_workers_preference(&self) -> usize {
        use zephium_core::ports::store::Store;
        zephium_core::preferences::work_parallel_workers(
            self.store.app_setting("work.parallel-workers").as_deref(),
        )
    }

    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    pub(crate) fn native_diagnostic_preference(&self) -> &'static str {
        use std::sync::atomic::Ordering;
        match self.diagnostic_mode.load(Ordering::Acquire) {
            2 => "full",
            1 => "always",
            _ => "ask",
        }
    }

    /// The only native policy mutation comes from an admitted trusted-chrome
    /// settings write. A downgrade revokes even an active diagnostic before
    /// asynchronous settings persistence completes.
    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    pub(crate) fn native_diagnostic_policy_admitted(&self, value: &str) {
        use std::sync::atomic::Ordering;
        let next = diagnostic_mode(value);
        let previous = self.diagnostic_mode.swap(next, Ordering::AcqRel);
        if next == 0 || next < previous {
            self.developer_observe_stop();
        }
        if previous == 2 && next != 2 {
            self.developer_control.revoke_live_permission();
        }
    }
    /// Synchronous Work-owner grant revocation followed by a queued native
    /// WebView2 STA collector cancellation. Even if the latter is delayed,
    /// no data can pass the Rust receipt check after the first operation.
    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    pub(crate) fn developer_observe_stop(&self) {
        self.reset_native_blocker_override();
        self.developer_observe.stop();
        self.developer_jobs.revoke(false);
        self.native_observe_engine.zeus_native_diagnostic_cancel();
    }

    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    pub(crate) fn developer_observe_cancel_sample(&self) {
        self.native_observe_engine.zeus_native_diagnostic_cancel();
    }

    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    pub(crate) fn probe_execution<'a>(
        &'a self,
        scope: (ProfileId, Option<WorkId>),
        chain: &'a [super::zeus_model_developer_tools::ProbeVersion],
    ) -> super::zeus_model_developer_tools::ProbeExecution<'a> {
        super::zeus_model_developer_tools::ProbeExecution::new(self, scope, chain)
    }

    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    pub(crate) fn developer_engine(&self) -> &zephium_engine::WebviewEngine {
        &self.native_observe_engine
    }

    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    pub(crate) fn developer_observe_stop_matching(
        &self,
        ticket: super::zeus_work_observe::LocalLeaseExpiry,
    ) {
        if self.developer_observe.stop_if_matching(ticket) {
            self.native_observe_engine.zeus_native_diagnostic_cancel();
        }
    }

    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    pub(crate) fn developer_control_set_enabled(&self, enabled: bool) {
        self.developer_control.set_enabled(enabled);
        if !enabled {
            self.reset_native_blocker_override();
            self.developer_jobs.revoke(true);
        }
        if !enabled && self.developer_observe.stop_tab_tools() {
            self.native_observe_engine.zeus_native_diagnostic_cancel();
        }
    }

    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    pub(crate) fn native_control_generation(&self) -> Option<u64> {
        self.native_control_generation
            .lock()
            .ok()
            .map(|generation| *generation)
    }

    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    fn reset_native_blocker_override(&self) {
        let mut generation = self
            .native_control_generation
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *generation = generation.wrapping_add(1);
        self.developer_ab_experiments.revoke();
        self.native_observe_engine
            .zeus_reset_blocker_override(None, |_| {});
    }

    /// A QA-only local lease issued from the trusted Work chrome.
    /// The native owner checks a fresh selected browser document and holds
    /// its revocation mutex through issuance. No token reaches JS or Work AI.
    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    pub(crate) async fn developer_observe_arm(
        &self,
        shell: &zephium_app::Handle,
        consent: &super::zeus_work_observe::NativeConsentGuard<'_>,
        preflight_document: zephium_core::zeus_observe::BrowseDocument,
        budget: Option<std::time::Duration>,
    ) -> Option<super::zeus_work_observe::LocalLeaseExpiry> {
        if !self.operations.developer_observe_preflight_allowed() {
            return None;
        }
        let armed = self
            .developer_observe
            .arm_selected(
                shell,
                &self.native_observe_engine,
                consent,
                preflight_document,
                budget,
            )
            .await;
        if !self.operations.developer_observe_preflight_allowed() {
            self.developer_observe_stop();
            return None;
        }
        armed
    }

    /// UI-only boolean, always rechecks the same native scope/document;
    /// even true does not itself perform a diagnostic read, permit arbitrary
    /// CDP, screenshots or disclose any model data.
    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    pub(crate) async fn developer_observe_status(&self, shell: &zephium_app::Handle) -> bool {
        if !self.operations.developer_observe_preflight_allowed() {
            self.developer_observe_stop();
            return false;
        }
        let valid = self
            .developer_observe
            .selected_lease_status(shell, &self.native_observe_engine)
            .await;
        if !self.operations.developer_observe_preflight_allowed() {
            self.developer_observe_stop();
            return false;
        }
        valid
    }

    /// Read-only diagnostic sample joined to Work's current native 30-second
    /// consent lease. This sampler serves trusted chrome and the native AI
    /// tool, which enforces model-sharing authorization.
    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    pub(crate) async fn developer_observe_snapshot(
        &self,
        shell: &zephium_app::Handle,
        full: bool,
    ) -> Option<super::zeus_work_observe::DiagnosticSnapshot> {
        if !self.operations.developer_observe_preflight_allowed() {
            self.developer_observe_stop();
            return None;
        }
        let full = full && self.native_diagnostic_preference() == "full";
        let sampled = self
            .developer_observe
            .selected_diagnostic_snapshot(shell, &self.native_observe_engine, full)
            .await;
        if !self.operations.developer_observe_preflight_allowed() {
            self.developer_observe_stop();
            return None;
        }
        let mut sampled = sampled?;
        if self.native_diagnostic_preference() != "full" {
            sampled.developer_telemetry = None;
        }
        Some(sampled)
    }

    /// Work-side read-only native identity preflight, deliberately NOT
    /// exposed as a Tauri command/JS/model tool. This is not user consent.
    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    #[allow(dead_code)] // Explicit user-gesture admission is still missing.
    pub(crate) async fn developer_observe_preflight(
        &self,
        shell: &zephium_app::Handle,
        require_foreground: bool,
    ) -> Option<zephium_core::zeus_observe::BrowseDocument> {
        if !self.operations.developer_observe_preflight_allowed() {
            return None;
        }
        let result = self
            .developer_observe
            .preflight_selected(shell, &self.native_observe_engine, require_foreground)
            .await;
        self.operations
            .developer_observe_preflight_allowed()
            .then_some(result)
            .flatten()
    }

    pub(crate) fn page_frame(
        &self,
        attempt: zephium_core::work::WorkAttemptId,
        step: zephium_core::work::WorkStepId,
    ) -> Option<std::sync::Arc<Vec<u8>>> {
        self.providers.activity.frame(attempt, step)
    }
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    pub(crate) fn clear_website_data(&self, profile: ProfileId) -> std::sync::mpsc::Receiver<bool> {
        self.providers.clear_website_data(profile)
    }
}
/// Admits a Work run that Rust itself starts (the Ask panel's "Run in
/// Work"), through the same operation owner as the panel's own runs.
#[cfg(feature = "work-product")]
pub(crate) fn admit_run(
    app: &tauri::AppHandle,
    profile: ProfileId,
    operation: WorkCommandId,
    input: WorkOperationV1,
) -> Result<WorkOperationStateV1, WorkError> {
    let owner = app
        .try_state::<WorkProductState>()
        .ok_or(WorkError::Unavailable)?;
    let provider = owner.providers.clone();
    let shell = app.state::<zephium_app::Handle>().inner().clone();
    let task_input = input.clone();
    owner
        .operations
        .admit((profile, operation), input, async move {
            provider.run(shell, profile, task_input).await
        })
}

/// Durable last frames of pages the agent read, managed beside the media blobs.
pub(crate) struct WorkFrames(pub(crate) std::sync::Arc<zephium_store::WorkFrameStore>);

#[cfg(feature = "work-product")]
pub(crate) fn install(
    app: &tauri::AppHandle,
    engine: std::sync::Arc<zephium_engine::WebviewEngine>,
    store: std::sync::Arc<zephium_store::SqliteStore>,
    frames: Option<std::sync::Arc<zephium_store::WorkFrameStore>>,
) -> bool {
    use zephium_core::ports::store::Store;
    #[cfg(feature = "work-development-traces")]
    super::work_diagnostics::install(app);
    #[cfg(feature = "work-integration-qa")]
    super::work_captures::install(app);
    zephium_app::work_screenshots::initialize(store.app_setting_readback("work.screenshots"));
    let ai_enabled = store.app_setting("ai.enabled").as_deref() != Some("false");
    let work_enabled = store.app_setting("work.enabled").as_deref() != Some("false");
    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    let native_observe_engine = engine.clone();
    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    let diagnostics = diagnostic_mode(
        store
            .app_setting("work.native-diagnostics")
            .as_deref()
            .unwrap_or("ask"),
    );
    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    let native_control_enabled = zephium_core::preferences::native_control_enabled(
        store.app_setting("work.native-control").as_deref(),
    );
    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    let preference_store = store.clone();
    let providers = std::sync::Arc::new(super::work_provider::WorkProviders::new(
        #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
        app.clone(),
        engine,
        store,
        frames,
    ));
    {
        let app = app.clone();
        providers
            .activity
            .set_page_observer(std::sync::Arc::new(move |change| {
                super::emit_to_privileged(&app, super::MAIN_LABEL, "zephium:work-changed", &change);
            }));
    }
    {
        let app = app.clone();
        super::work_decision::set_observer(Box::new(move |change| {
            super::emit_to_privileged(
                &app,
                super::MAIN_LABEL,
                "zephium:work-decision-preference-changed",
                &change,
            );
        }));
    }
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        let app = app.clone();
        let alerts = alerts::WorkAlerts::default();
        providers
            .browser
            .set_human_page_observer(std::sync::Arc::new(move |change| {
                super::emit_to_privileged(
                    &app,
                    super::MAIN_LABEL,
                    "zephium:work-human-changed",
                    &change,
                );
                alerts.refresh(&app);
            }));
    }
    app.manage(WorkProductState {
        #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
        store: preference_store,
        operations: super::work_operations::WorkOperations::with_enablement(
            ai_enabled,
            work_enabled,
        ),
        providers,
        #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
        developer_observe: super::zeus_work_observe::WorkObserveOwner::default(),
        #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
        developer_control: super::zeus_model_control::WorkControlOwner::new(
            native_observe_engine.clone(),
            native_control_enabled,
        ),
        #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
        native_observe_engine,
        #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
        developer_jobs: Default::default(),
        #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
        developer_ab_experiments: Default::default(),
        #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
        developer_runs: Default::default(),
        #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
        developer_probes: Default::default(),
        #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
        native_control_generation: Default::default(),
        #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
        diagnostic_mode: std::sync::atomic::AtomicU8::new(diagnostics),
    })
}

pub(crate) fn preference_processed(
    app: &tauri::AppHandle,
    disposition: &zephium_ipc::OperationDisposition,
) {
    #[cfg(feature = "work-product")]
    if let Some(owner) = app.try_state::<WorkProductState>() {
        owner.operations.preference_processed(disposition);
    }
    #[cfg(not(feature = "work-product"))]
    let _ = (app, disposition);
}

async fn selected_work(
    app: &tauri::AppHandle,
    profile: &str,
    work: WorkId,
) -> Result<ProfileId, WorkError> {
    if super::shutdown_started(app) {
        return Err(WorkError::Shutdown);
    }
    let profile = ProfileId::parse(profile)
        .filter(|id| id.to_string() == profile)
        .ok_or(WorkError::Invalid)?;
    let shell = app.state::<zephium_app::Handle>();
    let response = tokio::time::timeout(
        std::time::Duration::from_secs(8),
        admit("projection", None, || shell.work_projection(profile, work)).await?,
    )
    .await
    .map_err(|_| WorkError::Unavailable)??;
    if response.profile != profile {
        return Err(WorkError::ProfileUnavailable);
    }
    Ok(profile)
}

/// Saves a plan's calendar where the person chooses. Only a calendar: the
/// text must be one, and the name stays a plain file name.
#[tauri::command]
#[specta::specta]
pub(crate) async fn work_save_calendar(caller: WebviewWindow, name: String, text: String) -> bool {
    use tauri_plugin_dialog::DialogExt;
    if !super::authorize(&caller, super::CallerPolicy::Main, "work_save_calendar")
        || !calendar_file(&name, &text)
    {
        return false;
    }
    let app = caller.app_handle().clone();
    let picked = tokio::task::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_file_name(&name)
            .add_filter("Calendar", &["ics"])
            .blocking_save_file()
    })
    .await
    .ok()
    .flatten();
    let Some(path) = picked.and_then(|picked| picked.into_path().ok()) else {
        return false;
    };
    matches!(
        tokio::task::spawn_blocking(move || std::fs::write(path, text)).await,
        Ok(Ok(()))
    )
}

fn calendar_file(name: &str, text: &str) -> bool {
    name.len() <= 120
        && name.ends_with(".ics")
        && !name.starts_with('.')
        && !name
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\' | ':'))
        && text.len() <= 1024 * 1024
        && text.starts_with("BEGIN:VCALENDAR\r\n")
        && text.trim_end().ends_with("END:VCALENDAR")
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn work_activity(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    expected_profile: String,
    work: WorkId,
) -> zephium_ipc::work::WorkActivityResponseV1 {
    let result = async {
        if !super::authorize(&caller, super::CallerPolicy::Main, "work_activity")
            || super::shutdown_started(&app)
        {
            return Err(WorkError::Unavailable);
        }
        let profile = ProfileId::parse(&expected_profile)
            .filter(|id| id.to_string() == expected_profile)
            .ok_or(WorkError::Invalid)?;
        let response = tokio::time::timeout(
            std::time::Duration::from_secs(8),
            app.state::<zephium_app::Handle>()
                .work_projection(profile, work)?,
        )
        .await
        .map_err(|_| WorkError::Unavailable)??;
        if response.profile != profile {
            return Err(WorkError::ProfileUnavailable);
        }
        let zephium_core::work::port::WorkReply::Runtime(state) = response.reply else {
            return Err(WorkError::Invalid);
        };
        #[cfg(feature = "work-product")]
        {
            let activity = &app.state::<WorkProductState>().providers.activity;
            Ok((activity.read(&state), activity.read_pages(&state)))
        }
        #[cfg(not(feature = "work-product"))]
        {
            let _ = state;
            Err(WorkError::Unavailable)
        }
    }
    .await;
    let (signals, pages, error) = match result {
        Ok((signals, pages)) => (signals, pages, None),
        Err(error) => (Vec::new(), Vec::new(), Some(error.into())),
    };
    zephium_ipc::work::WorkActivityResponseV1 {
        version: 1,
        profile: expected_profile,
        work,
        signals,
        pages,
        error,
    }
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn work_operation(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    expected_profile: String,
    operation: WorkCommandId,
    input: WorkOperationV1,
) -> WorkOperationResponseV1 {
    let result = async {
        if !super::authorize(&caller, super::CallerPolicy::Main, "work_operation") {
            return Err(WorkError::Unavailable);
        }
        if serde_json::to_vec(&input).map_or(true, |bytes| {
            bytes.len() > zephium_core::work::MAX_WORK_REQUEST_BYTES
        }) {
            return Err(WorkError::Capacity);
        }
        let profile = selected_work(&app, &expected_profile, input.work()).await?;
        #[cfg(feature = "work-product")]
        {
            let owner = app.state::<WorkProductState>();
            let provider = owner.providers.clone();
            let shell = app.state::<zephium_app::Handle>().inner().clone();
            let task_input = input.clone();
            owner
                .operations
                .admit((profile, operation), input, async move {
                    provider.run(shell, profile, task_input).await
                })
        }
        #[cfg(not(feature = "work-product"))]
        {
            let _ = profile;
            Err(WorkError::Unavailable)
        }
    }
    .await;
    WorkOperationResponseV1 {
        version: 1,
        profile: expected_profile,
        operation,
        state: result.unwrap_or_else(|error| WorkOperationStateV1::Refused {
            error: error.into(),
        }),
    }
}

/// Persist only the user's draft body. The original agent artifact and a live
/// execution remain unchanged; the returned user revision can be preserved.
#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn work_edit_draft(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    expected_profile: String,
    work: WorkId,
    expected_revision: zephium_core::work::WorkRevision,
    command: WorkCommandId,
    execution: zephium_core::work::WorkExecutionId,
    artifact: zephium_core::work::WorkArtifactId,
    body: String,
) -> WorkResponseV1 {
    use zephium_core::work::{
        artifact::WorkArtifactDataV1, port::WorkReply, runtime::WorkRuntimeIntent,
    };
    let result = async {
        if !super::authorize(&caller, super::CallerPolicy::Main, "work_edit_draft")
            || super::shutdown_started(&app)
            || body.len() > 16_000
        {
            return Err(WorkError::Invalid);
        }
        let profile = ProfileId::parse(&expected_profile)
            .filter(|id| id.to_string() == expected_profile)
            .ok_or(WorkError::Invalid)?;
        let response = tokio::time::timeout(
            std::time::Duration::from_secs(8),
            app.state::<zephium_app::Handle>()
                .work_projection(profile, work)?,
        )
        .await
        .map_err(|_| WorkError::Unavailable)??;
        if response.profile != profile {
            return Err(WorkError::ProfileUnavailable);
        }
        let WorkReply::Runtime(projection) = response.reply else {
            return Err(WorkError::Invalid);
        };
        if projection.work.revision != expected_revision {
            return Err(WorkError::Conflict);
        }
        let execution = projection
            .executions
            .iter()
            .find(|e| e.id == execution)
            .ok_or(WorkError::NotFound)?;
        let original = execution
            .artifacts
            .iter()
            .find(|a| a.id == artifact)
            .ok_or(WorkError::NotFound)?;
        let edited = execution
            .user_artifacts
            .iter()
            .find(|u| u.artifact == artifact && u.edited_data.is_some());
        let mut data = edited
            .and_then(|u| u.edited_data.clone())
            .unwrap_or_else(|| original.data.clone());
        let WorkArtifactDataV1::Draft { body: current, .. } = &mut data else {
            return Err(WorkError::Invalid);
        };
        *current = body;
        let evidence = edited.map_or_else(|| original.evidence.clone(), |u| u.evidence.clone());
        data.validate(evidence.len())?;
        Ok(WorkCallV1::Execute {
            command: zephium_ipc::work::WorkCommandV1 {
                version: 1,
                work,
                expected_revision,
                command,
                intent: WorkRuntimeIntent::EditArtifact {
                    execution: execution.id,
                    artifact,
                    data,
                    evidence,
                },
            },
        })
    }
    .await;
    match result {
        Ok(call) => work_call(caller, app, expected_profile, call).await,
        Err(error) => WorkResponseV1 {
            version: 1,
            profile: expected_profile,
            reply: zephium_ipc::work::WorkReplyV1::Error {
                error: error.into(),
            },
        },
    }
}

/// Manifest preview for the composer. Bodies never cross this boundary.
#[tauri::command]
#[specta::specta]
pub(crate) async fn work_context_preview(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    expected_profile: String,
    purpose: zephium_core::work::context::WorkContextPurpose,
    selection: zephium_core::work::context::WorkContextSelectionV1,
) -> zephium_ipc::work::WorkContextPreviewV1 {
    use zephium_ipc::work::WorkContextPreviewV1;
    let result = async {
        if !super::authorize(&caller, super::CallerPolicy::Main, "work_context_preview")
            || super::shutdown_started(&app)
        {
            return Err(WorkError::Unavailable);
        }
        let profile = ProfileId::parse(&expected_profile)
            .filter(|id| id.to_string() == expected_profile)
            .ok_or(WorkError::Invalid)?;
        selection.validate()?;
        #[cfg(feature = "work-product")]
        {
            let shell = app.state::<zephium_app::Handle>().inner().clone();
            tokio::time::timeout(
                std::time::Duration::from_secs(10),
                zephium_app::work_context::WorkContextAdmission::new(shell)
                    .preview(profile, purpose, &selection),
            )
            .await
            .map_err(|_| WorkError::Unavailable)?
        }
        #[cfg(not(feature = "work-product"))]
        {
            let _ = (profile, purpose);
            Err(WorkError::Unavailable)
        }
    }
    .await;
    match result {
        Ok(disclosure) => WorkContextPreviewV1::Admitted { disclosure },
        Err(error) => WorkContextPreviewV1::Refused {
            error: error.into(),
        },
    }
}

/// Whether turning Work off would stop work that is running now.
#[tauri::command]
#[specta::specta]
pub(crate) fn work_running(caller: WebviewWindow, app: tauri::AppHandle) -> bool {
    if !super::authorize(&caller, super::CallerPolicy::Main, "work_running") {
        return false;
    }
    #[cfg(feature = "work-product")]
    {
        app.try_state::<WorkProductState>()
            .is_some_and(|owner| owner.operations.running())
    }
    #[cfg(not(feature = "work-product"))]
    {
        let _ = app;
        false
    }
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn work_operation_status(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    expected_profile: String,
    work: WorkId,
    operation: WorkCommandId,
    acknowledge: bool,
) -> WorkOperationResponseV1 {
    let result = async {
        if !super::authorize(&caller, super::CallerPolicy::Main, "work_operation_status") {
            return Err(WorkError::Unavailable);
        }
        let profile = selected_work(&app, &expected_profile, work).await?;
        #[cfg(feature = "work-product")]
        {
            app.state::<WorkProductState>().operations.observe(
                (profile, operation),
                work,
                acknowledge,
            )
        }
        #[cfg(not(feature = "work-product"))]
        {
            let _ = (profile, acknowledge);
            Err(WorkError::Unavailable)
        }
    }
    .await;
    WorkOperationResponseV1 {
        version: 1,
        profile: expected_profile,
        operation,
        state: result.unwrap_or_else(|error| WorkOperationStateV1::Refused {
            error: error.into(),
        }),
    }
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn work_call(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    expected_profile: String,
    call: WorkCallV1,
) -> WorkResponseV1 {
    // Invalid scope is echoed only as correlation, never used as an owner.
    let failed = |error: WorkError| WorkResponseV1 {
        version: 1,
        profile: expected_profile.clone(),
        reply: zephium_ipc::work::WorkReplyV1::Error {
            error: error.into(),
        },
    };
    if !super::authorize(&caller, super::CallerPolicy::Main, "work_call")
        || super::shutdown_started(&app)
    {
        return failed(WorkError::Unavailable);
    }
    let Some(profile) =
        ProfileId::parse(&expected_profile).filter(|id| id.to_string() == expected_profile)
    else {
        return failed(WorkError::Invalid);
    };
    if serde_json::to_vec(&call).map_or(true, |bytes| {
        bytes.len() > zephium_core::work::MAX_WORK_REQUEST_BYTES
    }) {
        return failed(WorkError::Capacity);
    }
    if !super::resource_close::touch(&app, caller.label()) {
        return failed(WorkError::Unavailable);
    }
    #[cfg(all(target_os = "windows", feature = "zeus-native-qa"))]
    if let WorkCallV1::Execute { command } = &call {
        use zephium_core::work::runtime::WorkRuntimeIntent;
        let Some(owner) = app.try_state::<WorkProductState>() else {
            return failed(WorkError::Unavailable);
        };
        if command.version == 1 {
            if let WorkRuntimeIntent::Cancel { execution, .. } = &command.intent {
                // Fence a matching native action before the durable cancel waits.
                owner
                    .developer_control
                    .stop_run(profile, command.work, *execution);
            }
        }
    }
    let shell = app.state::<zephium_app::Handle>();
    let name = call_name(&call);
    let request = match admit(name, call_fault(&call), || {
        shell.work_call(profile, call.clone())
    })
    .await
    {
        Ok(request) => request,
        Err(error) => return failed(error),
    };
    // An admitted Store operation may commit after observation expires. Its
    // stable command identity remains replayable through the original Store.
    let response =
        match tokio::time::timeout(std::time::Duration::from_secs(8), request.response(profile))
            .await
        {
            Ok(response) => response,
            Err(_) => failed(WorkError::OutcomeUnknown),
        };
    if let zephium_ipc::work::WorkReplyV1::Error { error } = &response.reply {
        if name.starts_with("environment:c") {
            trace(format_args!("work: phase=call call={name} error={error:?}"));
        }
    }
    response
}

/// The application admits four Work documents at a time. A refusal at that
/// bound is a queue, not an answer: wait briefly for a permit before refusing.
async fn admit<T>(
    name: &str,
    fault: Option<&'static str>,
    mut submit: impl FnMut() -> Result<T, WorkError>,
) -> Result<T, WorkError> {
    const WAIT: std::time::Duration = std::time::Duration::from_secs(4);
    let mut waited = std::time::Duration::ZERO;
    let mut delay = std::time::Duration::from_millis(25);
    loop {
        match submit() {
            Err(WorkError::Capacity) if waited < WAIT => {
                tokio::time::sleep(delay).await;
                waited += delay;
                delay = (delay * 2).min(std::time::Duration::from_millis(400));
            }
            result => {
                if let Err(error) = &result {
                    trace(format_args!("{}", refusal(name, *error, fault, waited)));
                } else if !waited.is_zero() {
                    trace(format_args!(
                        "work: phase=call call={name} waited_ms={}",
                        waited.as_millis()
                    ));
                }
                return result;
            }
        }
    }
}

fn refusal(
    name: &str,
    error: WorkError,
    fault: Option<&'static str>,
    waited: std::time::Duration,
) -> String {
    let fault = match (error, fault) {
        (WorkError::Invalid, Some(fault)) => format!(" fault={fault}"),
        _ => String::new(),
    };
    format!(
        "work: phase=call call={name} refused={error:?}{fault} waited_ms={}",
        waited.as_millis()
    )
}

/// The bound a refused checkpoint view broke, named for the log.
fn call_fault(call: &WorkCallV1) -> Option<&'static str> {
    use zephium_core::work::environment::WorkEnvironmentCall;
    match call {
        WorkCallV1::Environment {
            request: WorkEnvironmentCall::Checkpoint { view, .. },
            ..
        } => view.fault().map(|fault| fault.name()),
        _ => None,
    }
}

fn trace(arguments: std::fmt::Arguments<'_>) {
    #[cfg(feature = "work-development-traces")]
    super::work_diagnostics::record(arguments);
    #[cfg(not(feature = "work-development-traces"))]
    super::write_diagnostic(arguments);
}

fn call_name(call: &WorkCallV1) -> &'static str {
    use zephium_core::work::environment::WorkEnvironmentCall;
    match call {
        WorkCallV1::Environment { request, .. } => match request {
            WorkEnvironmentCall::Checkpoint { .. } => "environment:checkpoint",
            WorkEnvironmentCall::Command { .. } => "environment:command",
            WorkEnvironmentCall::Open { .. } => "environment:open",
            WorkEnvironmentCall::Read { .. } => "environment:read",
            WorkEnvironmentCall::List { .. } => "environment:list",
        },
        WorkCallV1::Query { .. } => "query",
        WorkCallV1::Author { .. } => "author",
        WorkCallV1::Execute { .. } => "execute",
    }
}

#[cfg(all(
    feature = "work-product",
    any(target_os = "macos", target_os = "windows")
))]
#[path = "work_alerts.rs"]
mod alerts;
#[path = "work_human.rs"]
pub(crate) mod human;

pub(crate) fn release_human_presentations(app: &tauri::AppHandle) {
    #[cfg(all(
        feature = "work-product",
        any(target_os = "macos", target_os = "windows")
    ))]
    if let Some(owner) = app.try_state::<WorkProductState>() {
        owner.providers.browser.release_presented_human_pages();
    }
    #[cfg(not(all(
        feature = "work-product",
        any(target_os = "macos", target_os = "windows")
    )))]
    let _ = app;
}

#[cfg(test)]
mod admission_tests {
    use super::*;
    #[test]
    fn a_busy_admission_waits_for_a_permit_instead_of_refusing() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .expect("runtime");
        let mut refusals = 2;
        let admitted = runtime.block_on(admit("query", None, || {
            if refusals > 0 {
                refusals -= 1;
                Err(WorkError::Capacity)
            } else {
                Ok(7)
            }
        }));
        assert_eq!(admitted, Ok(7));
        let other = runtime.block_on(admit::<u8>("query", None, || Err(WorkError::Invalid)));
        assert_eq!(other, Err(WorkError::Invalid));
    }

    #[test]
    fn a_refused_checkpoint_names_the_bound_its_view_broke() {
        use zephium_core::work::environment::{
            WorkElementPlacement, WorkEnvironmentCall, WorkEnvironmentView,
        };
        let mut view = WorkEnvironmentView::default();
        view.placements.push(WorkElementPlacement {
            element: 1.into(),
            x: 0,
            y: 0,
            width: 280,
            height: 60,
            revision: 2,
        });
        let call = WorkCallV1::Environment {
            version: 1,
            request: WorkEnvironmentCall::Checkpoint {
                id: 1.into(),
                expected: view.revision,
                view,
            },
        };
        let fault = call_fault(&call);
        assert_eq!(fault, Some("placement_size"));
        let zero = std::time::Duration::ZERO;
        assert_eq!(
            refusal("environment:checkpoint", WorkError::Invalid, fault, zero),
            "work: phase=call call=environment:checkpoint refused=Invalid fault=placement_size waited_ms=0"
        );
        assert_eq!(
            refusal("environment:checkpoint", WorkError::Conflict, fault, zero),
            "work: phase=call call=environment:checkpoint refused=Conflict waited_ms=0"
        );
    }
}

#[cfg(test)]
mod calendar_tests {
    #[test]
    fn only_a_calendar_under_a_plain_name_is_saved() {
        let ics = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nEND:VCALENDAR\r\n";
        assert!(super::calendar_file("CS exam plan.ics", ics));
        assert!(!super::calendar_file("../plan.ics", ics));
        assert!(!super::calendar_file(".plan.ics", ics));
        assert!(!super::calendar_file("plan.sh", ics));
        assert!(!super::calendar_file("plan.ics", "#!/bin/sh\n"));
    }
}
