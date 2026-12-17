use super::*;
use serde_json::{Value, json};
use std::{sync::Mutex, time::Duration};
use tokio::time::timeout;
#[cfg(any(feature = "qa-bridge", test))]
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
#[cfg(not(any(feature = "qa-bridge", test)))]
use tokio::net::TcpListener;
use zeus_agent_core::*;
use zeus_engine::{CdpTransport, FetchRule, NetworkEntry, bound_network_url, wildcard_match};

pub struct AgentState {
    permission: Mutex<PermissionTier>,
    pub stop: StopSignal,
    db: Mutex<EvidenceDb>,
    active_run_id: Mutex<String>,
    mcp_url: String,
    mcp_token: String,
    discovery_path: Option<std::path::PathBuf>,
    #[cfg_attr(not(feature = "qa-bridge"), allow(dead_code))]
    pid: u32,
    #[cfg_attr(not(feature = "qa-bridge"), allow(dead_code))]
    listener: Option<TcpListener>,
    sessions: Mutex<std::collections::HashMap<(String, &'static str), String>>,
    experiments: Mutex<std::collections::HashMap<String, ExperimentState>>,
}

impl Drop for AgentState {
    fn drop(&mut self) {
        if let Some(path) = &self.discovery_path
            && let Ok(raw) = std::fs::read_to_string(path)
            && let Ok(parsed) = serde_json::from_str::<Value>(&raw)
            && parsed.get("pid").and_then(Value::as_u64) == Some(u64::from(self.pid))
        {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[cfg(feature = "qa-bridge")]
fn is_pid_alive(pid: u32) -> bool {
    use windows::Win32::{
        Foundation::{CloseHandle, STILL_ACTIVE},
        System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
    };
    if pid == 0 {
        return false;
    }
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut code = 0u32;
        let ok = GetExitCodeProcess(handle, &mut code).is_ok() && code == STILL_ACTIVE.0 as u32;
        let _ = CloseHandle(handle);
        ok
    }
}

#[cfg(feature = "qa-bridge")]
fn discovery_path() -> Option<std::path::PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    Some(
        std::path::PathBuf::from(local)
            .join("Zeus")
            .join("owner-mcp-bridge.json"),
    )
}

#[cfg(feature = "qa-bridge")]
fn write_v1_discovery(port: u16, token: &str, pid: u32) -> Option<std::path::PathBuf> {
    let path = discovery_path()?;
    if let Ok(raw) = std::fs::read_to_string(&path)
        && let Ok(parsed) = serde_json::from_str::<Value>(&raw)
        && let Some(existing_pid) = parsed.get("pid").and_then(Value::as_u64).map(|p| p as u32)
        && existing_pid != pid
        && is_pid_alive(existing_pid)
    {
        return Some(path);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).ok()?;
    }
    let tmp = path.with_extension(format!("json.{pid}.tmp"));
    let payload = json!({
        "port": port,
        "token": token,
        "pid": pid,
        "version": 2,
    });
    std::fs::write(&tmp, payload.to_string()).ok()?;
    std::fs::rename(&tmp, &path).ok()?;
    Some(path)
}

impl AgentState {
    pub async fn new(dir: &std::path::Path, initial_permission: PermissionTier) -> R<Arc<Self>> {
        let db = EvidenceDb::open(&dir.join("qa-research.db")).map_err(err)?;
        let run = db.create_run("startup", &json!({})).map_err(err)?;
        let pid = std::process::id();
        #[cfg(feature = "qa-bridge")]
        let (listener, mcp_url, mcp_token, discovery_path) = {
            let listener = TcpListener::bind("127.0.0.1:0").await.map_err(err)?;
            let addr = listener.local_addr().map_err(err)?;
            let token = ulid::Ulid::new().to_string();
            let discovery = write_v1_discovery(addr.port(), &token, pid);
            (Some(listener), format!("http://{addr}/mcp"), token, discovery)
        };
        #[cfg(not(feature = "qa-bridge"))]
        let (listener, mcp_url, mcp_token, discovery_path) =
            (None, String::new(), String::new(), None);
        Ok(Arc::new(Self {
            permission: Mutex::new(initial_permission),
            stop: StopSignal::new(),
            db: Mutex::new(db),
            active_run_id: Mutex::new(run),
            mcp_url,
            mcp_token,
            discovery_path,
            pid,
            listener,
            sessions: Mutex::default(),
            experiments: Mutex::default(),
        }))
    }
    pub fn status(&self) -> Value {
        let tier = self.permission.lock().ok().map(|t| *t);
        let run = self.active_run_id.lock().ok().map(|r| r.clone());
        json!({"permission_tier":tier,"stopped":self.stop.is_stopped(),"active_run_id":run,
            "mcp_url":self.mcp_url,"mcp_token":self.mcp_token})
    }
    pub fn set_permission(&self, app: AppHandle, tier: PermissionTier) -> R {
        *self.permission.lock().map_err(err)? = tier;
        let label = permission_label(tier).to_owned();
        let app_persist = app.clone();
        tauri::async_runtime::spawn(async move {
            let _ = dispatch(app_persist, move |b| {
                b.db.set_setting("work.permission", &label).map_err(err)
            })
            .await;
        });
        if tier != PermissionTier::Full {
            self.cleanup(app, true)?;
        }
        self.stop.reset();
        Ok(())
    }
    pub fn stop_all(&self, app: AppHandle) -> R {
        self.stop.trigger();
        if let Ok(mut exps) = self.experiments.lock() {
            let ts = now();
            for exp in exps.values_mut() {
                exp.stop(ts, Some("agent_stopped".into()));
            }
        }
        let app_reset = app.clone();
        tauri::async_runtime::spawn(async move {
            let _ = dispatch(app_reset, |b| {
                let _ = b.blocker.set_ablation_mode("baseline_default");
                let tab_ids: Vec<String> = b.state.tabs.iter().map(|t| t.id.clone()).collect();
                for tid in tab_ids {
                    let _ = b.engine.disable_cdp_capture(&tid);
                }
                b.changed()
            })
            .await;
        });
        self.cleanup(app, false)
    }
    fn cleanup(&self, app: AppHandle, fetch_only: bool) -> R {
        let pending: Vec<_> = self
            .sessions
            .lock()
            .map_err(err)?
            .extract_if(|(_, method), _| !fetch_only || *method == "Fetch.disable")
            .map(|(key, _)| key)
            .collect();
        if pending.is_empty() {
            return Ok(());
        }
        tauri::async_runtime::spawn(async move {
            if let Err(e) = dispatch(app, move |b| {
                for (id, method) in pending {
                    if b.index(&id).is_err() {
                        continue;
                    }
                    if method == "Fetch.disable" {
                        let _ = b.engine.clear_fetch_rule(&id);
                    }
                    if let Err(e) = b.engine.call(
                        &id,
                        method,
                        &json!({}),
                        Box::new(move |reply| {
                            if reply.is_err() {
                                eprintln!("Agent cleanup failed: {method}")
                            }
                        }),
                    ) {
                        eprintln!("Agent cleanup failed: {method}: {e}")
                    }
                }
                Ok(())
            })
            .await
            {
                eprintln!("Agent cleanup unavailable: {e}")
            }
        });
        Ok(())
    }
    fn running(&self) -> R {
        if self.stop.is_stopped() {
            Err("agent stopped".into())
        } else {
            Ok(())
        }
    }
}

struct Target {
    app: AppHandle,
    state: Arc<AgentState>,
    id: String,
}
impl Target {
    async fn cdp(&self, (method, params): Command) -> R<Value> {
        self.cdp_with_options(method, params, false).await
    }

    async fn cdp_trusted_probe(&self, method: &str, params: Value) -> R<Value> {
        self.cdp_with_options(method, params, true).await
    }

    async fn cdp_with_options(&self, method: &str, params: Value, trusted_probe: bool) -> R<Value> {
        let id = self.id.clone();
        let state = self.state.clone();
        let method_owned = method.to_owned();
        let (tx, rx) = oneshot::channel();
        let checked_url = dispatch(self.app.clone(), move |b| {
            state.running()?;
            let tab = &b.state.tabs[b.index(&id)?];
            let permission = state.permission.lock().map_err(err)?;
            let tier = *permission;
            let m = method_owned.as_str();
            let sensitive_operation = matches!(
                m,
                "Runtime.evaluate"
                    | "Page.captureScreenshot"
                    | "Fetch.enable"
                    | "Input.dispatchKeyEvent"
                    | "Network.getResponseBody"
            );
            if sensitive_operation
                && (tab.loading || tab.url.as_deref().is_none_or(is_sensitive_url))
            {
                return Err("sensitive or unsettled page".into());
            }
            if m == "Runtime.evaluate" {
                if trusted_probe {
                    if tier != PermissionTier::Full {
                        return Err("Full permission required".into());
                    }
                } else {
                    check_eval_js_allowed(tier, required(&params, "expression")?)?;
                }
            }
            if matches!(
                m,
                "Fetch.enable" | "Input.dispatchKeyEvent" | "Network.getResponseBody"
            ) && tier != PermissionTier::Full
            {
                return Err("Full permission required".into());
            }
            let mut sessions = state.sessions.lock().map_err(err)?;
            state.running()?;
            b.engine.call(
                &id,
                m,
                &params,
                Box::new(move |reply| {
                    let _ = tx.send(reply);
                }),
            )?;
            match m {
                "Fetch.enable" => {
                    sessions.insert((id, "Fetch.disable"), String::new());
                }
                "Tracing.start" => {
                    sessions.insert((id, "Tracing.end"), required(&params, "categories")?.into());
                }
                _ => {}
            }
            Ok(tab.url.clone().filter(|_| sensitive_operation))
        })
        .await?;
        let result = timeout(Duration::from_secs(30), rx)
            .await
            .map_err(err)?
            .map_err(err)??;
        self.state.running()?;
        if let Some(url) = checked_url {
            let id = self.id.clone();
            dispatch(self.app.clone(), move |b| {
                let tab = &b.state.tabs[b.index(&id)?];
                if tab.loading || tab.url.as_ref() != Some(&url) {
                    return Err("page changed during CDP call".into());
                }
                Ok(())
            })
            .await?;
            self.state.running()?;
        }
        if method == "Fetch.disable" {
            self.state
                .sessions
                .lock()
                .map_err(err)?
                .remove(&(self.id.clone(), "Fetch.disable"));
        }
        if matches!(
            method,
            "Runtime.evaluate"
                | "Fetch.enable"
                | "Input.dispatchKeyEvent"
                | "Network.getResponseBody"
        ) && *self.state.permission.lock().map_err(err)? != PermissionTier::Full
        {
            return Err("Full permission revoked".into());
        }
        Ok(result)
    }
    async fn heap(&self) -> R<Value> {
        let mut heap = self.cdp(get_heap_usage_command()).await?;
        let dom = self.cdp(get_dom_counters_command()).await?;
        heap.as_object_mut()
            .ok_or("invalid heap reply")?
            .extend(dom.as_object().ok_or("invalid DOM reply")?.clone());
        Ok(heap)
    }
}
async fn run_ab_experiment_loop(app: AppHandle, state: Arc<AgentState>, exp_id: String, run_id: String) {
    loop {
        if state.stop.is_stopped() {
            if let Ok(mut exps) = state.experiments.lock()
                && let Some(exp) = exps.get_mut(&exp_id)
            {
                exp.stop(now(), Some("agent_stopped".into()));
            }
            break;
        }
        let next = {
            let Ok(exps) = state.experiments.lock() else {
                break;
            };
            let Some(exp) = exps.get(&exp_id) else {
                break;
            };
            match exp.status {
                ExperimentStatus::Paused => Some(None),
                ExperimentStatus::Running => {
                    exp.next_arm().map(|(idx, arm)| {
                        Some((
                            idx,
                            arm.clone(),
                            exp.plan.tab_id.clone(),
                            exp.plan.metric_script.clone(),
                            exp.plan.reload_between_trials,
                        ))
                    })
                }
                ExperimentStatus::Stopped | ExperimentStatus::Completed => None,
            }
        };
        let Some(step) = next else {
            break;
        };
        let Some((trial_idx, arm, tab_id, metric_script, reload_between)) = step else {
            tokio::time::sleep(Duration::from_millis(200)).await;
            continue;
        };

        if let Some(mode) = arm.blocker_mode.clone() {
            let _ = dispatch(app.clone(), move |b| {
                let _ = b.blocker.set_ablation_mode(&mode);
                Ok(())
            })
            .await;
        }
        if reload_between {
            let tid = tab_id.clone();
            let _ = dispatch(app.clone(), move |b| b.engine.reload(&tid)).await;
            tokio::time::sleep(Duration::from_millis(800)).await;
        }

        let target = Target {
            app: app.clone(),
            state: state.clone(),
            id: tab_id.clone(),
        };
        let t0 = std::time::Instant::now();
        let mut ok = true;
        let mut error_msg: Option<String> = None;
        let mut metric_ms: Option<f64> = None;

        if let Some(script) = arm.script.as_deref()
            && let Err(e) = target
                .cdp((
                    "Runtime.evaluate",
                    json!({"expression": script, "returnByValue": true}),
                ))
                .await
        {
            ok = false;
            error_msg = Some(e);
        }
        if ok && let Some(mscript) = metric_script.as_deref() {
            match target
                .cdp((
                    "Runtime.evaluate",
                    json!({"expression": mscript, "returnByValue": true}),
                ))
                .await
            {
                Ok(v) => {
                    metric_ms = v["result"]["value"].as_f64();
                }
                Err(e) => {
                    ok = false;
                    error_msg = Some(e);
                }
            }
        }
        if metric_ms.is_none() && ok {
            metric_ms = Some(t0.elapsed().as_secs_f64() * 1000.0);
        }
        let prov = build_provenance(&target).await.unwrap_or_else(|_| json!({}));
        let visibility_confounded = prov["visibility_state"].as_str().is_some_and(|s| s != "visible");
        let ts = now();
        let record = TrialRecord {
            trial_index: trial_idx,
            arm_name: arm.name.clone(),
            epoch_ms: ts,
            ok,
            metric_ms,
            visibility_confounded,
            error: error_msg,
            detail: json!({"params": arm.params, "provenance": prov}),
        };
        if let Ok(db) = state.db.lock() {
            let _ = db.record_intervention(
                &run_id,
                ts,
                &tab_id,
                &arm.name,
                &json!({"experiment_id": exp_id, "params": arm.params, "blocker_mode": arm.blocker_mode}),
                &json!(record),
            );
        }
        if let Ok(mut exps) = state.experiments.lock()
            && let Some(exp) = exps.get_mut(&exp_id)
        {
            exp.record_trial(record, ts);
        }
        tokio::time::sleep(Duration::from_millis(120)).await;
    }
    let _ = dispatch(app, |b| {
        let _ = b.blocker.set_ablation_mode("baseline_default");
        Ok(())
    })
    .await;
}

const PAGE_ACTIONS: &[&str] = &[
    "list_tabs",
    "open_tab",
    "close_tab",
    "focus_tab",
    "navigate",
    "reload",
    "back",
    "forward",
    "click",
    "type",
    "press_key",
    "scroll",
    "wait",
    "wait_for_selector",
    "wait_for_condition",
    "ax_snapshot",
    "query_dom",
    "eval_js",
    "screenshot",
    "runtime_config",
    "adblock_log",
    "batch",
];

fn key_event_spec(key: &str) -> (String, String, u32, Option<String>) {
    match key {
        "Enter" => ("Enter".into(), "Enter".into(), 13, Some("\r".into())),
        "Escape" | "Esc" => ("Escape".into(), "Escape".into(), 27, None),
        "Tab" => ("Tab".into(), "Tab".into(), 9, None),
        "Backspace" => ("Backspace".into(), "Backspace".into(), 8, None),
        "Delete" => ("Delete".into(), "Delete".into(), 46, None),
        "ArrowUp" => ("ArrowUp".into(), "ArrowUp".into(), 38, None),
        "ArrowDown" => ("ArrowDown".into(), "ArrowDown".into(), 40, None),
        "ArrowLeft" => ("ArrowLeft".into(), "ArrowLeft".into(), 37, None),
        "ArrowRight" => ("ArrowRight".into(), "ArrowRight".into(), 39, None),
        "Space" | " " => (" ".into(), "Space".into(), 32, Some(" ".into())),
        other => {
            let vk = other
                .chars()
                .next()
                .map(|c| c.to_ascii_uppercase() as u32)
                .unwrap_or(0);
            let text = (other.chars().count() == 1).then(|| other.to_owned());
            (other.to_owned(), other.to_owned(), vk, text)
        }
    }
}

async fn resolve_target_tab(app: &AppHandle, args: &Value) -> R<String> {
    if let Some(tid) = args.get("tab_id").and_then(Value::as_str).filter(|s| !s.is_empty()) {
        return Ok(tid.to_owned());
    }
    dispatch(app.clone(), |b| {
        b.state
            .tabs
            .iter()
            .find(|t| t.id == b.state.active_tab_id && t.url.is_some())
            .or_else(|| b.state.tabs.iter().rev().find(|t| t.url.is_some()))
            .map(|t| t.id.clone())
            .ok_or_else(|| "Webページを開いているタブがありません".to_owned())
    })
    .await
}

fn required<'a>(args: &'a Value, key: &str) -> R<&'a str> {
    args[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("expected {key}"))
}

fn base64_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let mut buf = [0u8; 4];
        buf[1..=chunk.len()].copy_from_slice(chunk);
        let bits = u32::from_be_bytes(buf);
        for i in 0..4 {
            out.push(if i <= chunk.len() {
                ALPHABET[((bits >> (18 - 6 * i)) & 63) as usize] as char
            } else {
                '='
            });
        }
    }
    out
}

const INPUT_PROBE_SETUP: &str = r#"(selector, budget) => {
    const target = document.querySelector(selector);
    if (!target) return {status: 'missing'};
    const editable = target instanceof HTMLTextAreaElement ||
        (target instanceof HTMLInputElement && ['text', 'search'].includes(target.type));
    if (target.closest('input[type=password]') ||
        (editable ? target.disabled || target.readOnly : !target.isContentEditable)) {
        return {status: 'unsafe'};
    }
    const key = '__zeusInputLatencyProbe';
    if (window[key]) return {status: 'busy'};
    const previousFocus = document.activeElement;
    target.focus({preventScroll: true});
    const visibility_state = document.visibilityState;
    const state = {
        target, visibility_state, visibility_confounded: visibility_state !== 'visible',
        long_task_count: 0, long_task_durations_ms: [], event_durations_ms: [], observer_errors: [], observers: [],
        active() { return target.isConnected && document.activeElement === target; },
        caret() {
            if (editable) {
                return target.selectionStart === target.selectionEnd ? target.selectionStart : null;
            }
            const selection = window.getSelection();
            if (!selection?.isCollapsed || !target.contains(selection.anchorNode)) return null;
            const prefix = document.createRange();
            prefix.selectNodeContents(target);
            prefix.setEnd(selection.anchorNode, selection.anchorOffset);
            return prefix.toString().length;
        },
        content() { return editable ? target.value : target.textContent; },
        finish() {
            clearTimeout(state.timer);
            document.removeEventListener('visibilitychange', visibilityChanged);
            for (const [observer, collect] of state.observers) {
                collect(observer.takeRecords());
                observer.disconnect();
            }
            delete window[key];
            if (state.active() && previousFocus !== target) {
                if (previousFocus?.isConnected) previousFocus.focus({preventScroll: true});
                if (state.active()) target.blur();
            }
            const {long_task_count, long_task_durations_ms, event_durations_ms,
                visibility_state, visibility_confounded, observer_errors} = state;
            return {long_task_count, long_task_durations_ms, event_durations_ms,
                visibility_state, visibility_confounded, observer_errors};
        }
    };
    const visibilityChanged = () => { state.visibility_confounded = true; };
    window[key] = state;
    state.timer = setTimeout(() => state.finish(), budget);
    document.addEventListener('visibilitychange', visibilityChanged);
    for (const [type, durations] of [
        ['longtask', state.long_task_durations_ms], ['event', state.event_durations_ms]
    ]) {
        if (!globalThis.PerformanceObserver?.supportedEntryTypes?.includes(type)) {
            state.observer_errors.push(type + ' unavailable');
            continue;
        }
        const collect = entries => {
            for (const entry of entries) {
                if (type === 'longtask') state.long_task_count++;
                if (durations.length < 1024) durations.push(entry.duration);
            }
        };
        try {
            const observer = new PerformanceObserver(list => collect(list.getEntries()));
            observer.observe({type, durationThreshold: 16});
            state.observers.push([observer, collect]);
        } catch {
            state.observer_errors.push(type + ' observer setup failed');
        }
    }
    return {status: 'ready', page_epoch_ms: Date.now()};
}"#;

pub(crate) fn input_latency_summary(samples_ms: &[f64], long_task_durations_ms: &[f64]) -> Value {
    let mut samples = samples_ms.to_vec();
    samples.sort_by(f64::total_cmp);
    let median = (!samples.is_empty()).then(|| {
        let mid = samples.len() / 2;
        if samples.len().is_multiple_of(2) {
            (samples[mid - 1] + samples[mid]) / 2.0
        } else {
            samples[mid]
        }
    });
    let p95 = (!samples.is_empty()).then(|| samples[(samples.len() * 95).div_ceil(100) - 1]);
    let tbt_raw: f64 = long_task_durations_ms
        .iter()
        .map(|d| (d - 50.0).max(0.0))
        .sum();
    let tbt = if tbt_raw == 0.0 { 0.0 } else { tbt_raw };
    json!({
        "median_ms": median,
        "p95_ms": p95,
        "max_ms": samples.last(),
        "long_task_count": long_task_durations_ms.len(),
        "tbt_ms": tbt,
    })
}

fn truncate_str_bytes(s: &str, max_bytes: usize) -> (String, bool) {
    if s.len() <= max_bytes {
        return (s.to_owned(), false);
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    (s[..end].to_owned(), true)
}

#[derive(Clone, Copy)]
struct NetworkViewOpts<'a> {
    limit: usize,
    url_filter: Option<&'a str>,
    resource_type: Option<&'a str>,
    include_headers: bool,
    include_bodies: bool,
    max_body_bytes: usize,
    max_total_bytes: usize,
}

fn filter_and_bound_network_entries(
    entries: Vec<NetworkEntry>,
    opts: NetworkViewOpts<'_>,
) -> (Vec<NetworkEntry>, usize, usize, bool) {
    let total_buffered = entries.len();
    let filtered: Vec<NetworkEntry> = entries
        .into_iter()
        .filter(|e| {
            if let Some(rt) = opts.resource_type
                && !e.resource_type.eq_ignore_ascii_case(rt)
            {
                return false;
            }
            if let Some(pat) = opts.url_filter {
                let lower_url = e.url.to_ascii_lowercase();
                let lower_pat = pat.to_ascii_lowercase();
                let matched = if lower_pat.contains('*') || lower_pat.contains('?') {
                    wildcard_match(&lower_pat, &lower_url)
                } else {
                    lower_url.contains(&lower_pat)
                };
                if !matched {
                    return false;
                }
            }
            true
        })
        .collect();
    let matched_count = filtered.len();
    let skip = matched_count.saturating_sub(opts.limit);
    let mut out = Vec::new();
    let mut total_bytes = 0usize;
    let mut truncated_by_budget = skip > 0;
    for mut entry in filtered.into_iter().skip(skip) {
        entry.url = bound_network_url(&entry.url);
        if !opts.include_headers {
            entry.request_headers = Value::Null;
            entry.response_headers = Value::Null;
        }
        if !opts.include_bodies {
            entry.response_body = None;
            entry.body_truncated = false;
        } else if let Some(body) = entry.response_body.take() {
            let (bounded, was_trunc) = truncate_str_bytes(&body, opts.max_body_bytes);
            entry.response_body = Some(bounded);
            entry.body_truncated = entry.body_truncated || was_trunc;
        }
        let est = serde_json::to_string(&entry).map(|s| s.len()).unwrap_or(0) + 2;
        if total_bytes + est > opts.max_total_bytes && !out.is_empty() {
            truncated_by_budget = true;
            break;
        }
        total_bytes += est;
        out.push(entry);
    }
    (out, total_buffered, matched_count, truncated_by_budget)
}

async fn eval_probe(t: &Target, expression: String, await_promise: bool) -> R<Value> {
    let reply = t
        .cdp_trusted_probe(
            "Runtime.evaluate",
            json!({
                "expression": expression,
                "returnByValue": true,
                "awaitPromise": await_promise,
            }),
        )
        .await?;
    Ok(reply["result"]["value"].clone())
}

async fn build_provenance(t: &Target) -> R<Value> {
    let tid = t.id.clone();
    let tier = *t.state.permission.lock().map_err(err)?;
    let (blocker_mode, blocker_enabled, full_seed_loaded, cdp_attached, auto_capture_bodies) =
        dispatch(t.app.clone(), move |b| {
            let (attached, bodies) = b.engine.cdp_capture_state(&tid).unwrap_or((false, false));
            Ok((
                b.blocker.ablation_mode().to_owned(),
                b.blocker.is_enabled(),
                b.blocker.full_seed_loaded(),
                attached,
                bodies,
            ))
        })
        .await?;
    let visibility_state = if tier == PermissionTier::Full {
        eval_probe(t, "document.visibilityState".into(), false)
            .await
            .ok()
            .and_then(|v| v.as_str().map(String::from))
    } else {
        None
    };
    Ok(json!({
        "build_version": env!("CARGO_PKG_VERSION"),
        "epoch_ms": now(),
        "blocker_mode": blocker_mode,
        "blocker_enabled": blocker_enabled,
        "full_seed_loaded": full_seed_loaded,
        "cdp_attached": cdp_attached,
        "auto_capture_bodies": auto_capture_bodies,
        "permission_tier": permission_label(tier),
        "visibility_state": visibility_state,
    }))
}

async fn run_input_latency_probe(t: &Target, args: &Value, run: &str, arm: &str) -> R<Value> {
    let selector = required(args, "selector")?;
    let keystrokes = args["keystrokes"].as_u64().unwrap_or(12).clamp(1, 60) as u32;
    let inter_key_delay_ms = args["inter_key_delay_ms"].as_u64().unwrap_or(40).min(1000);
    let character = args["character"]
        .as_str()
        .and_then(|s| s.chars().next())
        .unwrap_or('a')
        .to_string();
    let epoch_ms = now();
    let budget_ms = (5000 + u64::from(keystrokes) * (inter_key_delay_ms + 250)).min(45000);
    let setup = eval_probe(
        t,
        format!("({INPUT_PROBE_SETUP})({}, {budget_ms})", json!(selector)),
        false,
    )
    .await?;
    match setup["status"].as_str() {
        Some("ready") => {}
        Some("missing") => return Err("Target composer selector not found.".into()),
        Some("busy") => return Err("An input latency probe is already running.".into()),
        _ => return Err("Target composer is not an editable text element.".into()),
    }
    let mut samples = Vec::with_capacity(keystrokes as usize);
    let measured: R<()> = async {
        for _ in 0..keystrokes {
            t.state.running()?;
            let ready = eval_probe(
                t,
                r#"(() => {
                    const state = window.__zeusInputLatencyProbe;
                    if (!state?.active() || state.caret() === null) return false;
                    state.before = state.content();
                    state.position = state.caret();
                    state.t0 = performance.now();
                    return true;
                })()"#
                    .into(),
                false,
            )
            .await?;
            if ready != true {
                return Err("Target composer focus or collapsed caret was lost.".into());
            }
            t.cdp_trusted_probe(
                "Input.dispatchKeyEvent",
                json!({"type":"keyDown","text":character,"key":character}),
            )
            .await?;
            t.cdp_trusted_probe(
                "Input.dispatchKeyEvent",
                json!({"type":"keyUp","key":character}),
            )
            .await?;
            let paint = eval_probe(
                t,
                format!(
                    r#"(() => {{
                        const state = window.__zeusInputLatencyProbe;
                        const frame = new Promise(resolve => {{
                            requestAnimationFrame(() => requestAnimationFrame(() =>
                                resolve(performance.now() - state.t0)));
                        }});
                        let timer;
                        const timeout = new Promise(resolve => {{ timer = setTimeout(() => resolve(null), 1000); }});
                        return Promise.race([frame, timeout]).then(latency => {{
                            clearTimeout(timer);
                            const after = state.content();
                            const caret = state.caret();
                            const inserted = state.active() && caret === state.position + 1 &&
                                after.length === state.before.length + 1 &&
                                after[caret - 1] === {} &&
                                after.slice(0, caret - 1) + after.slice(caret) === state.before;
                            return {{latency, inserted, unchanged: after === state.before}};
                        }});
                    }})()"#,
                    json!(character)
                ),
                true,
            )
            .await?;
            if paint["inserted"] == true {
                t.cdp_trusted_probe(
                    "Input.dispatchKeyEvent",
                    json!({"type":"keyDown","key":"Backspace","code":"Backspace","windowsVirtualKeyCode":8}),
                )
                .await?;
                t.cdp_trusted_probe(
                    "Input.dispatchKeyEvent",
                    json!({"type":"keyUp","key":"Backspace","code":"Backspace","windowsVirtualKeyCode":8}),
                )
                .await?;
            } else {
                return Err(if paint["unchanged"] == true {
                    "Synthetic input did not insert the requested character.".into()
                } else {
                    "Composer changed during synthetic input. Backspace was withheld.".into()
                });
            }
            let latency = paint["latency"]
                .as_f64()
                .ok_or("Paint frames did not complete.")?;
            samples.push(latency);
            if inter_key_delay_ms > 0 {
                tokio::time::sleep(Duration::from_millis(inter_key_delay_ms)).await;
            }
        }
        Ok(())
    }
    .await;
    let mut reply = eval_probe(
        t,
        "window.__zeusInputLatencyProbe?.finish() ?? null".into(),
        false,
    )
    .await?;
    if !reply.is_object() {
        return Err("Input probe observations are unavailable.".into());
    }
    let durations: Vec<f64> = reply["long_task_durations_ms"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_f64)
        .collect();
    let summary = input_latency_summary(&samples, &durations);
    for field in ["median_ms", "p95_ms", "max_ms", "tbt_ms"] {
        reply[field] = summary[field].clone();
    }
    reply["ok"] = json!(measured.is_ok());
    if let Err(e) = measured {
        reply["error"] = json!(e);
    }
    reply["op"] = json!("input_latency_probe");
    reply["epoch_ms"] = json!(epoch_ms);
    reply["clock_skew_ms"] = json!(
        setup["page_epoch_ms"]
            .as_i64()
            .map(|page| page - epoch_ms)
    );
    reply["samples_ms"] = json!(samples);
    if let Ok(prov) = build_provenance(t).await {
        reply["provenance"] = prov;
    }
    t.state
        .db
        .lock()
        .map_err(err)?
        .record_snapshot(run, epoch_ms, &t.id, arm, &reply)
        .map_err(err)?;
    Ok(reply)
}
pub async fn execute_tool(
    app: AppHandle,
    state: Arc<AgentState>,
    name: String,
    args: Value,
) -> R<Value> {
    match name.as_str() {
        "zeus_capabilities" => {
            let status = state.status();
            return Ok(json!({
                "ok": true,
                "version": "2.0.0",
                "permission_tier": status["permission_tier"],
                "stopped": status["stopped"],
                "active_run_id": status["active_run_id"],
                "v1_aliases": [
                    "zeus_capabilities",
                    "zeus_page_action",
                    "zeus_page_cdp_observe",
                    "zeus_cdp",
                    "zeus_data"
                ],
                "tools": tools().into_iter().filter_map(|t| t["name"].as_str().map(String::from)).collect::<Vec<_>>()
            }));
        }
        "zeus_data" => {
            let table = args
                .get("table")
                .and_then(Value::as_str)
                .unwrap_or("telemetry_snapshots");
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(50).min(1000) as u32;
            return Ok(json!({
                "ok": true,
                "table": table,
                "rows": state
                    .db
                    .lock()
                    .map_err(err)?
                    .query_recent(table, limit)
                    .map_err(err)?
            }));
        }
        "zeus_page_action" => {
            let action = required(&args, "action")?;
            let mapped = match action {
                "list_tabs" => return Box::pin(execute_tool(app, state, "list_tabs".into(), json!({}))).await,
                "open_tab" => return Box::pin(execute_tool(app, state, "open_tab".into(), args)).await,
                "close_tab" => "close_tab",
                "focus_tab" => "focus_tab",
                "navigate" => "navigate",
                "click" => "click_element",
                "type" => "type_text",
                "scroll" => "scroll_page",
                "eval_js" => "eval_js",
                "screenshot" => "screenshot",
                "wait" => {
                    let ms = args["duration_ms"].as_u64().unwrap_or(500).min(10_000);
                    tokio::time::sleep(Duration::from_millis(ms)).await;
                    return Ok(json!({"ok":true,"action":"wait","waited_ms":ms}));
                }
                "runtime_config" => {
                    let tier = *state.permission.lock().map_err(err)?;
                    return dispatch(app, move |b| {
                        Ok(json!({
                            "ok": true,
                            "action": "runtime_config",
                            "version": env!("CARGO_PKG_VERSION"),
                            "permission_tier": permission_label(tier),
                            "blocker_enabled": b.blocker.is_enabled(),
                            "blocker_mode": b.blocker.ablation_mode(),
                            "full_seed_loaded": b.blocker.full_seed_loaded(),
                            "blocked_count": b.blocker.blocked_count(),
                            "active_tab_id": b.state.active_tab_id,
                            "tab_count": b.state.tabs.len(),
                        }))
                    })
                    .await;
                }
                "adblock_log" => {
                    let tab_id = resolve_target_tab(&app, &args).await.ok();
                    let limit = args["limit"].as_u64().unwrap_or(50).clamp(1, 200) as usize;
                    return dispatch(app, move |b| {
                        let recent_blocked: Vec<Value> = tab_id
                            .as_deref()
                            .and_then(|tid| b.engine.network_logs(tid, false).ok())
                            .unwrap_or_default()
                            .into_iter()
                            .filter(|e| e.failed || e.status == Some(403))
                            .rev()
                            .take(limit)
                            .map(|e| {
                                json!({
                                    "epoch_ms": e.epoch_ms,
                                    "url": e.url,
                                    "resource_type": e.resource_type,
                                    "status": e.status,
                                    "error_text": e.error_text,
                                })
                            })
                            .collect();
                        Ok(json!({
                            "ok": true,
                            "action": "adblock_log",
                            "blocker_enabled": b.blocker.is_enabled(),
                            "blocker_mode": b.blocker.ablation_mode(),
                            "full_seed_loaded": b.blocker.full_seed_loaded(),
                            "blocked_count": b.blocker.blocked_count(),
                            "recent_blocked_count": recent_blocked.len(),
                            "recent_blocked": recent_blocked,
                        }))
                    })
                    .await;
                }
                "batch" => {
                    let steps = args["steps"]
                        .as_array()
                        .ok_or("expected steps array for batch")?;
                    if steps.is_empty() || steps.len() > 12 {
                        return Err("batch steps must contain 1..=12 items".into());
                    }
                    let shared_tab = args.get("tab_id").cloned();
                    let mut results = Vec::with_capacity(steps.len());
                    let mut all_ok = true;
                    for step in steps {
                        state.running()?;
                        let mut step_args = step.clone();
                        if step_args.get("tab_id").is_none()
                            && let Some(tid) = &shared_tab
                            && let Some(obj) = step_args.as_object_mut()
                        {
                            obj.insert("tab_id".into(), tid.clone());
                        }
                        match Box::pin(execute_tool(
                            app.clone(),
                            state.clone(),
                            "zeus_page_action".into(),
                            step_args,
                        ))
                        .await
                        {
                            Ok(res) => results.push(json!({"ok": true, "result": res})),
                            Err(e) => {
                                all_ok = false;
                                results.push(json!({"ok": false, "error": e}));
                                break;
                            }
                        }
                    }
                    return Ok(json!({
                        "ok": all_ok,
                        "action": "batch",
                        "total": steps.len(),
                        "completed": results.len(),
                        "results": results,
                    }));
                }
                "press_key" => {
                    let key = required(&args, "key")?;
                    let tab_id = resolve_target_tab(&app, &args).await?;
                    let t = Target { app, state, id: tab_id };
                    let (k, code, vk, text) = key_event_spec(key);
                    let mut down = json!({
                        "type": "keyDown",
                        "key": k,
                        "code": code,
                        "windowsVirtualKeyCode": vk,
                    });
                    if let Some(txt) = text {
                        down["text"] = json!(txt);
                    }
                    t.cdp_with_options("Input.dispatchKeyEvent", down, false).await?;
                    t.cdp_with_options(
                        "Input.dispatchKeyEvent",
                        json!({"type": "keyUp", "key": k, "code": code, "windowsVirtualKeyCode": vk}),
                        false,
                    )
                    .await?;
                    return Ok(json!({"ok": true, "action": "press_key", "key": key}));
                }
                "ax_snapshot" => {
                    let limit = args["limit"].as_u64().unwrap_or(80).clamp(1, 150);
                    let tab_id = resolve_target_tab(&app, &args).await?;
                    let t = Target { app, state, id: tab_id };
                    let expr = format!(
                        r#"(() => {{
                            const limit = {limit};
                            const refs = Object.create(null);
                            const nodes = [];
                            const selector = 'a,button,input,textarea,select,[role],[tabindex],h1,h2,h3,main,nav,form,video';
                            const all = document.querySelectorAll(selector);
                            let n = 0;
                            for (const el of all) {{
                                if (nodes.length >= limit) break;
                                if (el instanceof HTMLInputElement && el.type === 'password') continue;
                                const rect = el.getBoundingClientRect();
                                const visible = rect.width > 0 && rect.height > 0 && getComputedStyle(el).visibility !== 'hidden';
                                if (!visible) continue;
                                const ref = 'e' + (++n);
                                refs[ref] = el;
                                const tag = el.tagName.toLowerCase();
                                const role = el.getAttribute('role') || (tag === 'a' ? 'link' : tag === 'button' ? 'button' : tag === 'textarea' ? 'textbox' : tag);
                                const name = (el.getAttribute('aria-label') || el.getAttribute('title') || el.getAttribute('placeholder') || el.innerText || el.textContent || '').trim().slice(0, 120);
                                nodes.push({{
                                    ref, tag, role, name,
                                    id: el.id || null,
                                    disabled: !!el.disabled,
                                    rect: {{x: Math.round(rect.x), y: Math.round(rect.y), w: Math.round(rect.width), h: Math.round(rect.height)}}
                                }});
                            }}
                            window.__zeusRefs = refs;
                            return {{ok: true, action: 'ax_snapshot', url: location.origin + location.pathname, title: document.title, count: nodes.length, truncated: all.length > nodes.length, nodes}};
                        }})()"#
                    );
                    return eval_probe(&t, expr, false).await;
                }
                "query_dom" => {
                    let selector = required(&args, "selector")?;
                    let limit = args["limit"].as_u64().unwrap_or(40).clamp(1, 100);
                    let tab_id = resolve_target_tab(&app, &args).await?;
                    let t = Target { app, state, id: tab_id };
                    let sel_json = serde_json::to_string(selector).map_err(err)?;
                    let expr = format!(
                        r#"(() => {{
                            const all = document.querySelectorAll({sel_json});
                            const limit = {limit};
                            const items = [];
                            for (const el of all) {{
                                if (items.length >= limit) break;
                                const isSecret = el instanceof HTMLInputElement && el.type === 'password';
                                const rect = el.getBoundingClientRect();
                                const visible = rect.width > 0 && rect.height > 0 && getComputedStyle(el).visibility !== 'hidden';
                                items.push({{
                                    tag: el.tagName.toLowerCase(),
                                    id: el.id || null,
                                    className: typeof el.className === 'string' ? el.className.slice(0, 160) : null,
                                    role: el.getAttribute('role'),
                                    text: isSecret ? '[redacted]' : (el.innerText || el.textContent || '').trim().slice(0, 200),
                                    visible,
                                    rect: {{x: Math.round(rect.x), y: Math.round(rect.y), w: Math.round(rect.width), h: Math.round(rect.height)}}
                                }});
                            }}
                            return {{ok: true, action: 'query_dom', selector: {sel_json}, total_matched: all.length, count: items.length, truncated: all.length > items.length, items}};
                        }})()"#
                    );
                    return eval_probe(&t, expr, false).await;
                }
                "wait_for_selector" => {
                    let selector = required(&args, "selector")?;
                    let visible = args["visible"].as_bool().unwrap_or(true);
                    let timeout_ms = args["timeout_ms"].as_u64().unwrap_or(5000).clamp(200, 15_000);
                    let interval_ms = args["interval_ms"].as_u64().unwrap_or(200).clamp(50, 2000);
                    let tab_id = resolve_target_tab(&app, &args).await?;
                    let t = Target { app, state: state.clone(), id: tab_id };
                    let sel_json = serde_json::to_string(selector).map_err(err)?;
                    let started = std::time::Instant::now();
                    loop {
                        state.running()?;
                        let expr = format!(
                            r#"(() => {{
                                const el = document.querySelector({sel_json});
                                if (!el) return false;
                                if (!{visible}) return true;
                                const r = el.getBoundingClientRect();
                                return r.width > 0 && r.height > 0 && getComputedStyle(el).visibility !== 'hidden';
                            }})()"#
                        );
                        if eval_probe(&t, expr, false).await? == true {
                            return Ok(json!({
                                "ok": true,
                                "action": "wait_for_selector",
                                "selector": selector,
                                "elapsed_ms": started.elapsed().as_millis() as u64,
                            }));
                        }
                        if started.elapsed() >= Duration::from_millis(timeout_ms) {
                            return Ok(json!({
                                "ok": false,
                                "action": "wait_for_selector",
                                "selector": selector,
                                "timed_out": true,
                                "elapsed_ms": started.elapsed().as_millis() as u64,
                            }));
                        }
                        tokio::time::sleep(Duration::from_millis(interval_ms)).await;
                    }
                }
                "wait_for_condition" => {
                    let script = required(&args, "script")?;
                    let timeout_ms = args["timeout_ms"].as_u64().unwrap_or(5000).clamp(100, 30_000);
                    let interval_ms = args["interval_ms"].as_u64().unwrap_or(200).clamp(50, 5000);
                    let tab_id = resolve_target_tab(&app, &args).await?;
                    let t = Target { app, state: state.clone(), id: tab_id };
                    let started = std::time::Instant::now();
                    loop {
                        state.running()?;
                        let res = t
                            .cdp((
                                "Runtime.evaluate",
                                json!({"expression": format!("Boolean({script})"), "returnByValue": true}),
                            ))
                            .await?;
                        if res["result"]["value"] == true {
                            return Ok(json!({
                                "ok": true,
                                "action": "wait_for_condition",
                                "elapsed_ms": started.elapsed().as_millis() as u64,
                            }));
                        }
                        if started.elapsed() >= Duration::from_millis(timeout_ms) {
                            return Ok(json!({
                                "ok": false,
                                "action": "wait_for_condition",
                                "timed_out": true,
                                "elapsed_ms": started.elapsed().as_millis() as u64,
                            }));
                        }
                        tokio::time::sleep(Duration::from_millis(interval_ms)).await;
                    }
                }
                "reload" | "back" | "forward" => {
                    let tab_id = resolve_target_tab(&app, &args).await?;
                    let act = action.to_owned();
                    dispatch(app, move |b| {
                        match act.as_str() {
                            "reload" => b.engine.reload(&tab_id),
                            "back" => b.engine.back(&tab_id),
                            "forward" => b.engine.forward(&tab_id),
                            _ => Ok(()),
                        }
                    })
                    .await?;
                    return Ok(json!({"ok":true,"action":action}));
                }
                other => return Err(format!("unsupported zeus_page_action: {other}")),
            };
            return Box::pin(execute_tool(app, state, mapped.into(), args)).await;
        }
        "zeus_cdp" => {
            let op = required(&args, "op")?;
            return match op {
                "runtime_metrics" => Box::pin(execute_tool(app, state, "collect_metrics".into(), args)).await,
                "heap_gc_probe" => Box::pin(execute_tool(app, state, "collect_gc_heap".into(), args)).await,
                "input_latency_probe" => Box::pin(execute_tool(app, state, "measure_input_latency".into(), args)).await,
                "inspect_targets" => {
                    let tabs = Box::pin(execute_tool(app.clone(), state.clone(), "list_tabs".into(), json!({}))).await?;
                    let attach = Box::pin(execute_tool(app, state, "enable_ooipf_attach".into(), args)).await.ok();
                    Ok(json!({"ok":true,"tabs":tabs,"auto_attach":attach}))
                }
                "call" => {
                    let method = required(&args, "method")?.to_owned();
                    let params = args.get("params").cloned().unwrap_or_else(|| json!({}));
                    if !params.is_object() {
                        return Err("expected object params".into());
                    }
                    let id = if let Some(tid) = args.get("tab_id").and_then(Value::as_str) {
                        tid.to_owned()
                    } else {
                        dispatch(app.clone(), |b| {
                            b.state
                                .tabs
                                .iter()
                                .find(|t| t.id == b.state.active_tab_id && t.url.is_some())
                                .or_else(|| b.state.tabs.iter().rev().find(|t| t.url.is_some()))
                                .map(|t| t.id.clone())
                                .ok_or_else(|| "Webページを開いているタブがありません".to_owned())
                        })
                        .await?
                    };
                    let t = Target { app, state, id };
                    t.cdp_with_options(&method, params, false).await
                }
                other => Err(format!("unsupported zeus_cdp op: {other}")),
            };
        }
        "stop_all" => {
            state.stop_all(app)?;
            return Ok(json!({"stopped":true}));
        }
        "list_tabs" => {
            return dispatch(app, |b| {
                let mut tabs = b.state.tabs.clone();
                for tab in &mut tabs {
                    tab.favicon_url = None;
                    if let Some(raw) = &tab.url {
                        if is_sensitive_url(raw) {
                            tab.title.clear();
                            tab.url = None;
                        } else {
                            tab.url = web_url(raw).ok().map(|url| {
                                url.split(['?', '#']).next().unwrap_or_default().to_owned()
                            });
                        }
                    }
                }
                Ok(json!({"tabs":tabs,"active_tab_id":b.state.active_tab_id}))
            })
            .await;
        }
        "query_research_db" => {
            let limit = match args.get("limit") {
                None => 50,
                Some(v) => v.as_u64().filter(|n| *n <= 1000).ok_or("invalid limit")? as u32,
            };
            return Ok(json!(
                state
                    .db
                    .lock()
                    .map_err(err)?
                    .query_recent(required(&args, "table")?, limit)
                    .map_err(err)?
            ));
        }
        _ => state.running()?,
    }
    let run = state.active_run_id.lock().map_err(err)?.clone();
    if name == "sample_os_processes" {
        let source = WindowsProcessTreeSource::new(std::process::id());
        let sample = source.sample()?;
        state
            .db
            .lock()
            .map_err(err)?
            .record_process_sample(&run, now(), source.name(), &sample)
            .map_err(err)?;
        return Ok(sample);
    }
    if name == "zeus_ab_experiment" {
        let op = required(&args, "op")?;
        return match op {
            "list" => {
                let exps = state.experiments.lock().map_err(err)?;
                let list: Vec<Value> = exps.values().map(|e| e.summary(false)).collect();
                Ok(json!({"ok": true, "experiments": list}))
            }
            "status" => {
                let id = required(&args, "experiment_id")?;
                let raw = args["include_raw_trials"].as_bool().unwrap_or(false);
                let exps = state.experiments.lock().map_err(err)?;
                let exp = exps.get(id).ok_or("unknown experiment_id")?;
                Ok(exp.summary(raw))
            }
            "pause" => {
                let id = required(&args, "experiment_id")?;
                let mut exps = state.experiments.lock().map_err(err)?;
                let exp = exps.get_mut(id).ok_or("unknown experiment_id")?;
                exp.pause(now())?;
                Ok(exp.summary(false))
            }
            "resume" => {
                let id = required(&args, "experiment_id")?;
                let mut exps = state.experiments.lock().map_err(err)?;
                let exp = exps.get_mut(id).ok_or("unknown experiment_id")?;
                exp.resume(now())?;
                Ok(exp.summary(false))
            }
            "stop" => {
                let id = required(&args, "experiment_id")?;
                let mut exps = state.experiments.lock().map_err(err)?;
                let exp = exps.get_mut(id).ok_or("unknown experiment_id")?;
                exp.stop(now(), Some("user_stopped".into()));
                Ok(exp.summary(false))
            }
            "start" => {
                let arms = if let Some(sweep) = args.get("sweep_params").and_then(Value::as_object) {
                    expand_sweep_params(sweep)?
                } else if let Some(arr) = args.get("arms").and_then(Value::as_array) {
                    arr.iter()
                        .map(|a| serde_json::from_value::<ArmSpec>(a.clone()).map_err(err))
                        .collect::<R<Vec<_>>>()?
                } else {
                    return Err("expected arms or sweep_params".into());
                };
                let trials_per_arm = args["trials_per_arm"].as_u64().unwrap_or(3) as usize;
                let order = match args["order"].as_str().unwrap_or("interleaved") {
                    "sequential" => TrialOrder::Sequential,
                    "randomized" => TrialOrder::Randomized,
                    _ => TrialOrder::Interleaved,
                };
                let seed = args["seed"].as_u64().unwrap_or_else(|| now().max(0) as u64);
                let stop_after = args["stop_after_consecutive_failures"].as_u64();
                let metric_script = args["metric_script"].as_str().map(String::from);
                let reload_between_trials = args["reload_between_trials"].as_bool().unwrap_or(false);
                let tab_id = if let Some(tid) = args.get("tab_id").and_then(Value::as_str) {
                    tid.to_owned()
                } else {
                    dispatch(app.clone(), |b| {
                        b.state
                            .tabs
                            .iter()
                            .find(|t| t.id == b.state.active_tab_id && t.url.is_some())
                            .or_else(|| b.state.tabs.iter().rev().find(|t| t.url.is_some()))
                            .map(|t| t.id.clone())
                            .ok_or_else(|| "Webページを開いているタブがありません".to_owned())
                    })
                    .await?
                };
                let exp_id = ulid::Ulid::new().to_string();
                let plan = ExperimentPlan {
                    experiment_id: exp_id.clone(),
                    tab_id,
                    arms,
                    trials_per_arm,
                    order,
                    seed,
                    stop_after_consecutive_failures: stop_after,
                    metric_script,
                    reload_between_trials,
                };
                let exp = ExperimentState::new(plan, now())?;
                let summary = exp.summary(false);
                state.experiments.lock().map_err(err)?.insert(exp_id.clone(), exp);
                let app_run = app.clone();
                let state_run = state.clone();
                let run_clone = run.clone();
                tauri::async_runtime::spawn(async move {
                    run_ab_experiment_loop(app_run, state_run, exp_id, run_clone).await;
                });
                Ok(summary)
            }
            other => Err(format!("unsupported zeus_ab_experiment op: {other}")),
        };
    }
    if name == "analyze_async_causality" {
        let stacks = args["stacks"]
            .as_array()
            .ok_or("expected stacks array")?;
        let nav_id = args["nav_id"].as_str().unwrap_or("current");
        let depth_enabled = args["depth_enabled"].as_bool().unwrap_or(true);
        let mut ev = AsyncEvidence::new(depth_enabled);
        let mut leaf_ids = Vec::new();
        for s in stacks {
            if let Some(id) = ev.record_stack(s, nav_id, now().max(0) as u64, None) {
                leaf_ids.push(id);
            }
        }
        let target_chain = leaf_ids
            .last()
            .map(|id| ev.trace_confirmed_ancestors(id))
            .unwrap_or_default();
        let mut report = ev.finalize();
        report["confirmed_ancestor_chain"] = json!(target_chain);
        return Ok(report);
    }
    if name == "set_blocker_ablation" {
        let mode = required(&args, "mode")?.to_owned();
        let arm = args["arm"].as_str().unwrap_or(&mode).to_owned();
        let (prev, next) = dispatch(app, move |b| {
            let prev = b.blocker.ablation_mode().to_owned();
            let next = b.blocker.set_ablation_mode(&mode)?.to_owned();
            let _ = b.changed();
            Ok((prev, next))
        })
        .await?;
        let result = json!({
            "ok": true,
            "previous_mode": prev,
            "mode": next,
            "epoch_ms": now(),
        });
        state
            .db
            .lock()
            .map_err(err)?
            .record_intervention(&run, now(), "global", &arm, &json!({"mode": next}), &result)
            .map_err(err)?;
        return Ok(result);
    }
    if name == "open_tab" {
        let url = args
            .get("url")
            .map(|_| web_url(required(&args, "url")?))
            .transpose()?;
        let activate = args["activate"].as_bool().unwrap_or(true);
        return dispatch(app, move |b| {
            state.running()?;
            Ok(json!(b.create(url, activate)?))
        })
        .await;
    }
    let id = if args.get("tab_id").is_some() {
        required(&args, "tab_id")?.to_owned()
    } else {
        dispatch(app.clone(), |b| {
            let active = b
                .state
                .tabs
                .iter()
                .find(|t| t.id == b.state.active_tab_id && t.url.is_some());
            if let Some(t) = active {
                return Ok(t.id.clone());
            }
            if let Some(web) = b.state.tabs.iter().rev().find(|t| t.url.is_some()) {
                return Ok(web.id.clone());
            }
            Err("Webページを開いているタブがありません".into())
        })
        .await?
    };
    let t = Target {
        app: app.clone(),
        state: state.clone(),
        id: id.clone(),
    };
    let arm = args["arm"].as_str().unwrap_or("default");
    match name.as_str() {
        "close_tab" => tab_close(app, id).await?,
        "focus_tab" => tab_select(app, id).await?,
        "navigate" => tab_navigate(app, id, web_url(required(&args, "url")?)?).await?,
        "enable_ooipf_attach" => return t.cdp(ooipf_auto_attach_command()).await,
        "enable_page_capture" => {
            let capture_bodies = args["capture_bodies"].as_bool().unwrap_or(false);
            let tid = id.clone();
            dispatch(app.clone(), move |b| {
                b.engine.enable_cdp_capture(&tid, capture_bodies)
            })
            .await?;
            return Ok(json!({
                "ok": true,
                "tab_id": id,
                "cdp_attached": true,
                "auto_capture_bodies": capture_bodies,
            }));
        }
        "disable_page_capture" => {
            let tid = id.clone();
            dispatch(app.clone(), move |b| b.engine.disable_cdp_capture(&tid)).await?;
            return Ok(json!({
                "ok": true,
                "tab_id": id,
                "cdp_attached": false,
                "auto_capture_bodies": false,
            }));
        }
        "collect_metrics" | "collect_gc_heap" => {
            let provenance = build_provenance(&t).await?;
            let data = if name == "collect_metrics" {
                t.cdp(("Performance.enable", json!({}))).await?;
                let metrics = t.cdp(performance_get_metrics_command()).await?;
                let dom = t.cdp(get_dom_counters_command()).await?;
                let heap = t.cdp(get_heap_usage_command()).await?;
                json!({"performance":metrics,"dom":dom,"heap":heap,"provenance":provenance})
            } else {
                let pre = t.heap().await?;
                t.cdp(("HeapProfiler.enable", json!({}))).await?;
                t.cdp(collect_garbage_command()).await?;
                let post = t.heap().await?;
                json!({"pre":pre,"post":post,"gc_heap_delta":gc_delta(&pre,&post),"provenance":provenance})
            };
            state
                .db
                .lock()
                .map_err(err)?
                .record_snapshot(&run, now(), &id, arm, &data)
                .map_err(err)?;
            return Ok(data);
        }
        "start_trace" => {
            let tid = id.clone();
            dispatch(app.clone(), move |b| b.engine.reset_trace(&tid)).await?;
            return t
                .cdp(tracing_start_command(args["categories"].as_str()))
                .await;
        }
        "stop_trace" => {
            let reply = t.cdp(tracing_end_command()).await?;
            let categories = state
                .sessions
                .lock()
                .map_err(err)?
                .remove(&(id.clone(), "Tracing.end"))
                .unwrap_or_default();
            for _ in 0..40 {
                let tid = id.clone();
                if dispatch(app.clone(), move |b| b.engine.is_trace_complete(&tid))
                    .await
                    .unwrap_or(false)
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            let tid = id.clone();
            let drain = dispatch(app.clone(), move |b| b.engine.drain_trace(&tid)).await?;
            let summary = summarize_trace_events(&drain.events);
            let sample_events: Vec<Value> = drain.events.iter().take(50).cloned().collect();
            let provenance = build_provenance(&t).await?;
            let data = json!({
                "reply": reply,
                "events_observed": true,
                "complete": drain.complete,
                "event_count": drain.events.len(),
                "dropped": drain.dropped,
                "summary": summary,
                "sample_events": sample_events,
                "provenance": provenance,
            });
            state
                .db
                .lock()
                .map_err(err)?
                .record_trace(&run, now(), &id, &categories, drain.events.len() as u64, &data)
                .map_err(err)?;
            return Ok(data);
        }
        "set_fetch_intervention" => {
            let pattern = required(&args, "url_pattern")?.to_owned();
            let block = args["block"].as_bool().unwrap_or(false);
            let delay_ms = args["delay_ms"].as_u64().unwrap_or(0).min(10_000);
            let override_status = args["override_status"].as_u64().map(|v| v as u16);
            let override_body_base64 = args["override_body"]
                .as_str()
                .map(|s| base64_encode(s.as_bytes()));
            let rule = FetchRule {
                url_pattern: pattern.clone(),
                block,
                delay_ms,
                override_status,
                override_body_base64,
            };
            let config = json!({
                "url_pattern": pattern,
                "block": block,
                "delay_ms": delay_ms,
                "override_status": override_status,
            });
            let tid = id.clone();
            dispatch(app.clone(), move |b| b.engine.set_fetch_rule(&tid, rule)).await?;
            let reply = t
                .cdp(("Fetch.enable", json!({"patterns":[{"urlPattern":pattern}]})))
                .await?;
            let data = json!({"reply":reply,"request_events_observed":true,"rule":config});
            state
                .db
                .lock()
                .map_err(err)?
                .record_intervention(&run, now(), &id, arm, &config, &data)
                .map_err(err)?;
            return Ok(data);
        }
        "clear_fetch_intervention" => {
            let tid = id.clone();
            let hits = dispatch(app.clone(), move |b| b.engine.clear_fetch_rule(&tid)).await?;
            let reply = t.cdp(FetchIntervention::fetch_disable_command()).await?;
            let result = json!({
                "reply": reply,
                "intercepted_hits": hits,
                "cleared_at_ms": now(),
                "request_events_observed": true,
            });
            let _ = state
                .db
                .lock()
                .map_err(err)?
                .update_latest_intervention(&run, &id, &result);
            return Ok(result);
        }
        "get_console_logs" => {
            let clear = args["clear"].as_bool().unwrap_or(false);
            let tid = id.clone();
            let (entries, attached) = dispatch(app.clone(), move |b| {
                let (attached, _) = b.engine.cdp_capture_state(&tid).unwrap_or((false, false));
                Ok((b.engine.console_logs(&tid, clear)?, attached))
            })
            .await?;
            return Ok(json!({
                "tab_id": id,
                "cdp_attached": attached,
                "count": entries.len(),
                "entries": entries,
            }));
        }
        "get_network_logs" => {
            let clear = args["clear"].as_bool().unwrap_or(false);
            let tier = *state.permission.lock().map_err(err)?;
            let include_bodies = args["include_bodies"].as_bool().unwrap_or(false)
                && tier == PermissionTier::Full;
            let include_headers = args["include_headers"].as_bool().unwrap_or(true);
            let limit = args["limit"].as_u64().unwrap_or(100).clamp(1, 200) as usize;
            let max_body_bytes = args["max_body_bytes"]
                .as_u64()
                .unwrap_or(4096)
                .clamp(256, 65_536) as usize;
            let max_total_bytes = args["max_total_bytes"]
                .as_u64()
                .unwrap_or(150_000)
                .clamp(4096, 300_000) as usize;
            let url_filter = args["url_filter"].as_str().filter(|s| !s.is_empty());
            let resource_type = args["resource_type"].as_str().filter(|s| !s.is_empty());
            let tid = id.clone();
            let (raw, attached, auto_bodies) = dispatch(app.clone(), move |b| {
                let (attached, auto_bodies) =
                    b.engine.cdp_capture_state(&tid).unwrap_or((false, false));
                Ok((b.engine.network_logs(&tid, clear)?, attached, auto_bodies))
            })
            .await?;
            let (entries, total_buffered, matched_count, truncated_by_budget) =
                filter_and_bound_network_entries(
                    raw,
                    NetworkViewOpts {
                        limit,
                        url_filter,
                        resource_type,
                        include_headers,
                        include_bodies,
                        max_body_bytes,
                        max_total_bytes,
                    },
                );
            return Ok(json!({
                "tab_id": id,
                "cdp_attached": attached,
                "auto_capture_bodies": auto_bodies,
                "total_buffered": total_buffered,
                "matched_count": matched_count,
                "count": entries.len(),
                "truncated_by_budget": truncated_by_budget,
                "include_headers": include_headers,
                "include_bodies": include_bodies,
                "entries": entries,
            }));
        }
        "get_response_body" => {
            let request_id = required(&args, "request_id")?;
            return t
                .cdp_with_options(
                    "Network.getResponseBody",
                    json!({"requestId": request_id}),
                    false,
                )
                .await;
        }
        "measure_input_latency" => {
            return run_input_latency_probe(&t, &args, &run, arm).await;
        }
        "zeus_page_cdp_observe" => {
            let clear = args["clear"].as_bool().unwrap_or(false);
            let attach = args["attach"].as_bool().unwrap_or(true);
            let tier = *state.permission.lock().map_err(err)?;
            let include_bodies = args["include_bodies"].as_bool().unwrap_or(false)
                && tier == PermissionTier::Full;
            let include_headers = args["include_headers"].as_bool().unwrap_or(false);
            let limit = args["limit"].as_u64().unwrap_or(50).clamp(1, 200) as usize;
            let max_body_bytes = args["max_body_bytes"]
                .as_u64()
                .unwrap_or(2048)
                .clamp(256, 32_768) as usize;
            let url_filter = args["url_filter"].as_str().filter(|s| !s.is_empty());
            let tid0 = id.clone();
            let cdp_was_attached = dispatch(app.clone(), move |b| {
                let (was, _) = b.engine.cdp_capture_state(&tid0).unwrap_or((false, false));
                if attach && !was {
                    b.engine.enable_cdp_capture(&tid0, include_bodies)?;
                }
                Ok(was)
            })
            .await?;
            let provenance = build_provenance(&t).await?;
            t.cdp(("Performance.enable", json!({}))).await?;
            let performance = t.cdp(performance_get_metrics_command()).await?;
            let dom = t.cdp(get_dom_counters_command()).await?;
            let heap = t.cdp(get_heap_usage_command()).await?;
            let tid1 = id.clone();
            let console = dispatch(app.clone(), move |b| b.engine.console_logs(&tid1, clear)).await?;
            let tid2 = id.clone();
            let raw_network =
                dispatch(app.clone(), move |b| b.engine.network_logs(&tid2, clear)).await?;
            let (network, network_total, network_matched, network_truncated) =
                filter_and_bound_network_entries(
                    raw_network,
                    NetworkViewOpts {
                        limit,
                        url_filter,
                        resource_type: None,
                        include_headers,
                        include_bodies,
                        max_body_bytes,
                        max_total_bytes: 150_000,
                    },
                );
            let data = json!({
                "ok": true,
                "tab_id": id,
                "cdp_was_attached": cdp_was_attached,
                "provenance": provenance,
                "performance": performance,
                "dom": dom,
                "heap": heap,
                "console_count": console.len(),
                "console": console,
                "network_total": network_total,
                "network_matched": network_matched,
                "network_count": network.len(),
                "network_truncated": network_truncated,
                "include_headers": include_headers,
                "include_bodies": include_bodies,
                "network": network,
            });
            state
                .db
                .lock()
                .map_err(err)?
                .record_snapshot(&run, now(), &id, arm, &data)
                .map_err(err)?;
            return Ok(data);
        }
        "eval_js" => {
            return t
                .cdp((
                    "Runtime.evaluate",
                    json!({"expression":required(&args,"script")?,"returnByValue":true}),
                ))
                .await;
        }
        "screenshot" => {
            return t
                .cdp(("Page.captureScreenshot", json!({"format":"png"})))
                .await;
        }
        "click_element" => {
            let expr = if let Some(r) = args.get("ref").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                let ref_json = serde_json::to_string(r).map_err(err)?;
                format!(
                    "(() => {{ const el = window.__zeusRefs?.[{ref_json}]; if (!el || !el.isConnected) return {{ok:false,error:'ref_not_found'}}; el.scrollIntoView({{block:'center'}}); el.click(); return {{ok:true,tag:el.tagName.toLowerCase()}}; }})()"
                )
            } else {
                let selector = serde_json::to_string(required(&args, "selector")?).map_err(err)?;
                format!(
                    "(() => {{ const el = document.querySelector({selector}); if (!el) return {{ok:false,error:'not_found'}}; el.scrollIntoView({{block:'center'}}); el.click(); return {{ok:true,tag:el.tagName.toLowerCase()}}; }})()"
                )
            };
            return eval_probe(&t, expr, false).await;
        }
        "type_text" => {
            let text = serde_json::to_string(required(&args, "text")?).map_err(err)?;
            let lookup = if let Some(r) = args.get("ref").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                let ref_json = serde_json::to_string(r).map_err(err)?;
                format!("window.__zeusRefs?.[{ref_json}]")
            } else {
                let selector = serde_json::to_string(required(&args, "selector")?).map_err(err)?;
                format!("document.querySelector({selector})")
            };
            let expr = format!(
                "(() => {{ const el = {lookup}; if (!el || !el.isConnected) return {{ok:false,error:'not_found'}}; if (el.type === 'password') return {{ok:false,error:'sensitive_control_blocked'}}; el.focus(); if ('value' in el) {{ el.value = {text}; }} else if (el.isContentEditable) {{ el.textContent = {text}; }} el.dispatchEvent(new Event('input', {{bubbles:true}})); return {{ok:true}}; }})()"
            );
            return eval_probe(&t, expr, false).await;
        }
        "scroll_page" => {
            let dx = args["x"].as_f64().unwrap_or(0.0);
            let dy = args["y"].as_f64().unwrap_or(400.0);
            let expr = format!("(() => {{ window.scrollBy({dx}, {dy}); return {{ok:true,scrollX:window.scrollX,scrollY:window.scrollY}}; }})()");
            return t
                .cdp(("Runtime.evaluate", json!({"expression":expr,"returnByValue":true})))
                .await;
        }
        _ => return Err("unknown tool".into()),
    }
    Ok(json!({"ok":true}))
}

fn tool_description(name: &str) -> &'static str {
    match name {
        "list_tabs" => "List open browser tabs and active tab id.",
        "open_tab" => "Open a new browser tab, optionally navigating to a URL.",
        "close_tab" => "Close a browser tab by tab_id.",
        "focus_tab" => "Activate and focus a browser tab by tab_id.",
        "navigate" => "Navigate a tab to a web URL.",
        "stop_all" => "Trigger immediate agent Stop and clean up active Fetch/Tracing sessions.",
        "sample_os_processes" => "Sample Zeus + WebView2 OS process tree memory, CPU, and handles.",
        "enable_ooipf_attach" => "Enable CDP Target.setAutoAttach for OOPIFs and workers.",
        "collect_metrics" => "Collect CDP Performance.getMetrics, DOM counters, and JS heap usage.",
        "collect_gc_heap" => "Run HeapProfiler.collectGarbage and return pre/post GC heap and DOM deltas.",
        "start_trace" => "Start CDP Tracing event collection on a tab.",
        "stop_trace" => "Stop CDP Tracing, drain Tracing.dataCollected events, summarize, and persist.",
        "set_fetch_intervention" => "Enable CDP Fetch request interception (block/override) on a tab.",
        "clear_fetch_intervention" => "Disable CDP Fetch interception and return intercepted hit count.",
        "enable_page_capture" => "Attach on-demand CDP Runtime/Network capture to a tab (optional response body capture).",
        "disable_page_capture" => "Detach CDP Runtime/Network capture from a tab for zero-observer baseline runs.",
        "set_blocker_ablation" => "Switch native blocker ablation mode (baseline_default, no_network_block, no_scriptlets, raw_mode).",
        "get_console_logs" => "Return buffered Runtime.consoleAPICalled entries and cdp_attached state for a tab.",
        "get_network_logs" => "Return continuously buffered Network events and redacted headers/bodies for a tab.",
        "get_response_body" => "Fetch a specific Network request response body by request_id (Full permission).",
        "measure_input_latency" => "Run deterministic synthetic typing INP and Long Task TBT benchmark on an editable selector.",
        "eval_js" => "Evaluate non-sensitive diagnostic JavaScript on a tab (Full permission).",
        "screenshot" => "Capture a PNG screenshot of a non-sensitive tab.",
        "click_element" => "Click a DOM element matching a CSS selector.",
        "type_text" => "Type text into a non-password input or contenteditable element.",
        "scroll_page" => "Scroll the active page by (x, y) pixels.",
        "query_research_db" => "Query recent rows from qa-research.db.",
        "zeus_capabilities" => "V1-compatible capability and tool catalog summary for Zeus.",
        "zeus_page_action" => "V1-compatible page and tab action dispatcher.",
        "zeus_page_cdp_observe" => "V1-compatible combined CDP metrics, DOM, heap, console, and network observation.",
        "zeus_cdp" => "V1-compatible CDP operations (call, runtime_metrics, heap_gc_probe, input_latency_probe, inspect_targets).",
        "zeus_data" => "V1-compatible qa-research.db query alias.",
        "zeus_ab_experiment" => "V1-compatible seeded A/B & Cartesian sweep experiment planner/runner (start, status, pause, resume, stop, list).",
        "analyze_async_causality" => "Build V1 async causal graph with confirmed/unknown certainty and cdp_boundary_limit/impl_loss/depth_cap_hit loss taxonomy.",
        _ => "Zeus V2 browser tool.",
    }
}

fn tool_annotations(name: &str) -> Value {
    let read_only = matches!(
        name,
        "list_tabs"
            | "sample_os_processes"
            | "collect_metrics"
            | "get_console_logs"
            | "get_network_logs"
            | "get_response_body"
            | "query_research_db"
            | "zeus_capabilities"
            | "zeus_page_cdp_observe"
            | "zeus_data"
            | "screenshot"
    );
    let destructive = matches!(
        name,
        "close_tab"
            | "stop_all"
            | "set_fetch_intervention"
            | "eval_js"
            | "click_element"
            | "type_text"
            | "zeus_page_action"
            | "zeus_cdp"
    );
    let open_world = !matches!(
        name,
        "query_research_db" | "zeus_data" | "zeus_capabilities" | "sample_os_processes"
    );
    json!({
        "readOnlyHint": read_only,
        "destructiveHint": destructive,
        "openWorldHint": open_world,
    })
}

#[cfg(any(feature = "qa-bridge", test))]
fn catalog_hash(tool_list: &[Value]) -> String {
    let encoded = serde_json::to_vec(tool_list).unwrap_or_default();
    let hash = encoded
        .into_iter()
        .fold(0xcbf29ce484222325u64, |h, byte| {
            (h ^ u64::from(byte)).wrapping_mul(0x100000001b3)
        });
    format!("{hash:016x}")
}

fn permission_label(tier: PermissionTier) -> &'static str {
    match tier {
        PermissionTier::Ask => "ask",
        PermissionTier::Always => "always",
        PermissionTier::Full => "full",
    }
}

fn tools() -> Vec<Value> {
    let string = json!({"type":"string"});
    let tab = json!({"tab_id":string});
    let mut list = Vec::new();
    let mut add = |name: &str, properties: Value, required: &[&str]| {
        list.push(json!({
            "name": name,
            "description": tool_description(name),
            "inputSchema": {
                "type": "object",
                "properties": properties,
                "required": required,
                "additionalProperties": false
            },
            "annotations": tool_annotations(name)
        }))
    };
    for name in ["list_tabs", "stop_all", "sample_os_processes"] {
        add(name, json!({}), &[])
    }
    for name in [
        "close_tab",
        "focus_tab",
        "enable_ooipf_attach",
        "stop_trace",
        "clear_fetch_intervention",
        "screenshot",
    ] {
        add(name, tab.clone(), &[])
    }
    for name in ["collect_metrics", "collect_gc_heap"] {
        add(name, json!({"tab_id":string,"arm":string}), &[])
    }
    add(
        "open_tab",
        json!({"url":string,"activate":{"type":"boolean"}}),
        &[],
    );
    add("navigate", json!({"tab_id":string,"url":string}), &["url"]);
    add(
        "start_trace",
        json!({"tab_id":string,"categories":string}),
        &[],
    );
    add(
        "set_fetch_intervention",
        json!({
            "tab_id": string,
            "arm": string,
            "url_pattern": string,
            "block": {"type": "boolean"},
            "delay_ms": {"type": "integer", "minimum": 0, "maximum": 10000},
            "override_status": {"type": "integer", "minimum": 100, "maximum": 599},
            "override_body": string
        }),
        &["url_pattern"],
    );
    add(
        "enable_page_capture",
        json!({"tab_id": string, "capture_bodies": {"type": "boolean"}}),
        &[],
    );
    add("disable_page_capture", tab.clone(), &[]);
    add(
        "set_blocker_ablation",
        json!({
            "mode": {"enum": ["baseline_default", "no_network_block", "no_scriptlets", "raw_mode"]},
            "arm": string
        }),
        &["mode"],
    );
    add(
        "get_console_logs",
        json!({"tab_id": string, "clear": {"type": "boolean"}}),
        &[],
    );
    add(
        "get_network_logs",
        json!({
            "tab_id": string,
            "clear": {"type": "boolean"},
            "limit": {"type": "integer", "minimum": 1, "maximum": 200},
            "url_filter": string,
            "resource_type": string,
            "include_headers": {"type": "boolean"},
            "include_bodies": {"type": "boolean"},
            "max_body_bytes": {"type": "integer", "minimum": 256, "maximum": 65536},
            "max_total_bytes": {"type": "integer", "minimum": 4096, "maximum": 300000}
        }),
        &[],
    );
    add(
        "get_response_body",
        json!({"tab_id": string, "request_id": string}),
        &["request_id"],
    );
    add(
        "measure_input_latency",
        json!({
            "tab_id": string,
            "arm": string,
            "selector": string,
            "keystrokes": {"type": "integer", "minimum": 1, "maximum": 60},
            "inter_key_delay_ms": {"type": "integer", "minimum": 0, "maximum": 1000},
            "character": string
        }),
        &["selector"],
    );
    add("zeus_capabilities", json!({}), &[]);
    add(
        "zeus_page_action",
        json!({
            "action": {"enum": PAGE_ACTIONS},
            "tab_id": string,
            "url": string,
            "selector": string,
            "ref": string,
            "key": string,
            "text": string,
            "script": string,
            "limit": {"type": "integer", "minimum": 1, "maximum": 200},
            "visible": {"type": "boolean"},
            "duration_ms": {"type": "integer"},
            "timeout_ms": {"type": "integer"},
            "interval_ms": {"type": "integer"},
            "steps": {"type": "array"},
            "x": {"type": "number"},
            "y": {"type": "number"},
            "activate": {"type": "boolean"}
        }),
        &["action"],
    );
    add(
        "zeus_page_cdp_observe",
        json!({
            "tab_id": string,
            "arm": string,
            "clear": {"type": "boolean"},
            "attach": {"type": "boolean"},
            "limit": {"type": "integer", "minimum": 1, "maximum": 200},
            "url_filter": string,
            "include_headers": {"type": "boolean"},
            "include_bodies": {"type": "boolean"},
            "max_body_bytes": {"type": "integer", "minimum": 256, "maximum": 32768}
        }),
        &[],
    );
    add(
        "zeus_cdp",
        json!({
            "op": string,
            "tab_id": string,
            "arm": string,
            "method": string,
            "params": {"type": "object"},
            "selector": string,
            "keystrokes": {"type": "integer"},
            "inter_key_delay_ms": {"type": "integer"},
            "character": string
        }),
        &["op"],
    );
    add(
        "zeus_data",
        json!({"table": string, "limit": {"type": "integer", "minimum": 0, "maximum": 1000}}),
        &[],
    );
    add(
        "zeus_ab_experiment",
        json!({
            "op": {"enum": ["start", "status", "pause", "resume", "stop", "list"]},
            "experiment_id": string,
            "tab_id": string,
            "arms": {"type": "array"},
            "sweep_params": {"type": "object"},
            "trials_per_arm": {"type": "integer", "minimum": 1, "maximum": 30},
            "order": {"enum": ["interleaved", "sequential", "randomized"]},
            "seed": {"type": "integer", "minimum": 0},
            "stop_after_consecutive_failures": {"type": "integer", "minimum": 1, "maximum": 10},
            "metric_script": string,
            "reload_between_trials": {"type": "boolean"},
            "include_raw_trials": {"type": "boolean"}
        }),
        &["op"],
    );
    add(
        "analyze_async_causality",
        json!({
            "stacks": {"type": "array"},
            "nav_id": string,
            "depth_enabled": {"type": "boolean"}
        }),
        &["stacks"],
    );
    add(
        "eval_js",
        json!({"tab_id":string,"script":string}),
        &["script"],
    );
    add(
        "click_element",
        json!({"tab_id":string,"selector":string}),
        &["selector"],
    );
    add(
        "type_text",
        json!({"tab_id":string,"selector":string,"text":string}),
        &["selector", "text"],
    );
    add(
        "scroll_page",
        json!({"tab_id":string,"x":{"type":"number"},"y":{"type":"number"}}),
        &[],
    );
    add(
        "query_research_db",
        json!({"table":{"enum":["runs","telemetry_snapshots","process_samples","trace_events","intervention_trials"]},"limit":{"type":"integer","minimum":0,"maximum":1000}}),
        &["table"],
    );
    list
}

#[cfg(any(feature = "qa-bridge", test))]
const BAD: &str = "400 Bad Request";
#[cfg(any(feature = "qa-bridge", test))]
const AUTH: &str = "401 Unauthorized";
#[cfg(any(feature = "qa-bridge", test))]
const OK: &str = "200 OK";
#[cfg(any(feature = "qa-bridge", test))]
enum Request {
    Health,
    V1Tools,
    V1Tool { name: String, arguments: Value },
    Rpc(Value),
}
#[cfg(any(feature = "qa-bridge", test))]
async fn read_request(
    mut stream: impl AsyncRead + Unpin,
    token: &str,
) -> Result<Request, &'static str> {
    let mut buf = Vec::new();
    let mut chunk = [0; 2048];
    let end = loop {
        let n = stream.read(&mut chunk).await.map_err(|_| BAD)?;
        if n == 0 {
            return Err(BAD);
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        if buf.len() >= 8192 {
            return Err(BAD);
        }
    };
    let mut lines = std::str::from_utf8(&buf[..end - 4])
        .map_err(|_| BAD)?
        .split("\r\n");
    let route = lines.next().ok_or(BAD)?;
    let mut parts = route.split_whitespace();
    let http_method = parts.next().unwrap_or("");
    let http_path = parts.next().unwrap_or("");
    if (http_method, http_path) == ("GET", "/health") {
        return Ok(Request::Health);
    }
    let mut length = None;
    let mut authorized = false;
    for line in lines {
        let (key, value) = line.split_once(':').ok_or(BAD)?;
        let value = value.trim();
        if key.eq_ignore_ascii_case("authorization") {
            if authorized || value.strip_prefix("Bearer ") != Some(token) {
                return Err(AUTH);
            }
            authorized = true;
        } else if key.eq_ignore_ascii_case("content-length") {
            if length.is_some() {
                return Err(BAD);
            }
            length = Some(value.parse::<usize>().map_err(|_| BAD)?)
        } else if key.eq_ignore_ascii_case("transfer-encoding") {
            return Err(BAD);
        }
    }
    if !authorized {
        return Err(AUTH);
    }
    if (http_method, http_path) == ("GET", "/tools") {
        return Ok(Request::V1Tools);
    }
    let is_v1_tool = (http_method, http_path) == ("POST", "/tool");
    if !is_v1_tool && (http_method, http_path) != ("POST", "/mcp") {
        return Err("404 Not Found");
    }
    let len = length.ok_or(BAD)?;
    if len > 1024 * 1024 {
        return Err("413 Payload Too Large");
    }
    let have = buf.len();
    if have > end + len {
        return Err(BAD);
    }
    buf.resize(end + len, 0);
    stream.read_exact(&mut buf[have..]).await.map_err(|_| BAD)?;
    let parsed: Value = serde_json::from_slice(&buf[end..]).map_err(|_| "parse error")?;
    if is_v1_tool {
        let name = parsed
            .get("name")
            .and_then(Value::as_str)
            .ok_or(BAD)?
            .to_owned();
        let arguments = parsed.get("arguments").cloned().unwrap_or_else(|| json!({}));
        Ok(Request::V1Tool { name, arguments })
    } else {
        Ok(Request::Rpc(parsed))
    }
}

#[cfg(any(feature = "qa-bridge", test))]
fn rpc_error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}
#[cfg(any(feature = "qa-bridge", test))]
async fn rpc(app: AppHandle, state: Arc<AgentState>, req: Value) -> Value {
    let id = &req["id"];
    if req["jsonrpc"] != "2.0"
        || !req["method"].is_string()
        || !(id.is_null() || id.is_number() || id.is_string())
    {
        return rpc_error(&Value::Null, -32600, "Invalid Request");
    }
    let result = match req["method"].as_str() {
        Some("initialize") => {
            json!({"serverInfo":{"name":"zeus-v2-mcp","version":"2.0.0"},"protocolVersion":"2024-11-05","capabilities":{"tools":{}}})
        }
        Some("tools/list") => json!({"tools":tools()}),
        Some("tools/call") => {
            let p = &req["params"];
            let Some(name) = p["name"].as_str() else {
                return rpc_error(id, -32602, "Invalid params");
            };
            let args = p.get("arguments").cloned().unwrap_or_else(|| json!({}));
            if !args.is_object() {
                return rpc_error(id, -32602, "Invalid arguments");
            }
            let (failed, text) = match execute_tool(app, state, name.to_owned(), args).await {
                Ok(v) => (false, v.to_string()),
                Err(e) => (true, e),
            };
            json!({"content":[{"type":"text","text":text}],"isError":failed})
        }
        _ => return rpc_error(id, -32601, "Method not found"),
    };
    json!({"jsonrpc":"2.0","id":id,"result":result})
}

#[cfg(any(feature = "qa-bridge", test))]
async fn serve(
    mut socket: TcpStream,
    app: AppHandle,
    state: Arc<AgentState>,
) -> std::io::Result<()> {
    let (status, body) = match timeout(
        Duration::from_secs(5),
        read_request(&mut socket, &state.mcp_token),
    )
    .await
    {
        Err(_) => ("408 Request Timeout", Value::Null),
        Ok(Err("parse error")) => (OK, rpc_error(&Value::Null, -32700, "Parse error")),
        Ok(Err(status)) => (status, Value::Null),
        Ok(Ok(Request::Health)) => {
            let tool_list = tools();
            let hash = catalog_hash(&tool_list);
            let tier = state
                .permission
                .lock()
                .map(|t| permission_label(*t))
                .unwrap_or("ask");
            (
                OK,
                json!({
                    "ok": true,
                    "api_version": 2,
                    "version": 2,
                    "pid": state.pid,
                    "server": "zeus-v2-mcp",
                    "catalog_hash": hash,
                    "tool_count": tool_list.len(),
                    "permission": tier,
                    "native_diagnostics": tier,
                    "native_control": true,
                    "operations_available": true,
                }),
            )
        }
        Ok(Ok(Request::V1Tools)) => {
            let tool_list = tools();
            let hash = catalog_hash(&tool_list);
            let tier = state
                .permission
                .lock()
                .map(|t| permission_label(*t))
                .unwrap_or("ask");
            (
                OK,
                json!({
                    "ok": true,
                    "api_version": 2,
                    "catalog_hash": hash,
                    "tool_count": tool_list.len(),
                    "permissions": {
                        "native_diagnostics": tier,
                        "native_control": true,
                        "operations_available": true,
                    },
                    "tools": tool_list,
                }),
            )
        }
        Ok(Ok(Request::V1Tool { name, arguments })) => {
            match execute_tool(app, state, name, arguments).await {
                Ok(result) => (
                    OK,
                    json!({"ok": true, "output": result.to_string(), "result": result}),
                ),
                Err(error) => (
                    OK,
                    json!({"ok": false, "output": error, "error": error}),
                ),
            }
        }
        Ok(Ok(Request::Rpc(req))) => {
            let notification =
                req.get("id").is_none() && req["method"].is_string() && req["jsonrpc"] == "2.0";
            let result = rpc(app, state, req).await;
            if notification {
                ("202 Accepted", Value::Null)
            } else {
                (OK, result)
            }
        }
    };
    let body = if body.is_null() {
        String::new()
    } else {
        body.to_string()
    };
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    socket.write_all(header.as_bytes()).await?;
    socket.write_all(body.as_bytes()).await
}
#[cfg(feature = "qa-bridge")]
pub fn start_mcp_server(app: AppHandle, state: Arc<AgentState>) {
    let heartbeat_state = state.clone();
    tauri::async_runtime::spawn(async move {
        let Some(port) = heartbeat_state
            .listener
            .as_ref()
            .and_then(|l| l.local_addr().ok())
            .map(|a| a.port())
        else {
            return;
        };
        let mut interval = tokio::time::interval(Duration::from_secs(3));
        loop {
            interval.tick().await;
            let _ = write_v1_discovery(port, &heartbeat_state.mcp_token, heartbeat_state.pid);
        }
    });
    tauri::async_runtime::spawn(async move {
        let Some(listener) = state.listener.as_ref() else {
            return;
        };
        let slots = Arc::new(tokio::sync::Semaphore::new(32));
        loop {
            let Ok(permit) = slots.clone().acquire_owned().await else {
                break;
            };
            let (socket, _) = match listener.accept().await {
                Ok(pair) => pair,
                Err(e) => {
                    eprintln!("MCP accept failed: {e}");
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    continue;
                }
            };
            let app = app.clone();
            let state = state.clone();
            tauri::async_runtime::spawn(async move {
                let _permit = permit;
                let _ = serve(socket, app, state).await;
            });
        }
    });
}

#[cfg(not(feature = "qa-bridge"))]
pub fn start_mcp_server(_app: AppHandle, _state: Arc<AgentState>) {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bearer_auth_and_tools_list() {
        tauri::async_runtime::block_on(async {
            let body = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
            for auth in [
                "",
                "Authorization: Bearer wrong\r\n",
                "Authorization: Bearer valid\r\n",
            ] {
                let wire = format!(
                    "POST /mcp HTTP/1.1\r\n{auth}Content-Length: {}\r\n\r\n{body}",
                    body.len()
                );
                let request = read_request(wire.as_bytes(), "valid").await;
                if auth.contains("valid") {
                    assert!(
                        matches!(request,Ok(Request::Rpc(v)) if v["method"]=="tools/list" && v["id"]==1)
                    )
                } else {
                    assert!(matches!(request, Err("401 Unauthorized")))
                }
            }
        });
    }
    #[test]
    fn deep_observability_tools() {
        let list = tools();
        assert_eq!(list.len(), 34);
        for name in [
            "enable_ooipf_attach",
            "enable_page_capture",
            "disable_page_capture",
            "set_blocker_ablation",
            "zeus_ab_experiment",
            "analyze_async_causality",
            "start_trace",
            "stop_trace",
            "sample_os_processes",
            "set_fetch_intervention",
            "get_console_logs",
            "get_network_logs",
            "get_response_body",
            "measure_input_latency",
            "zeus_capabilities",
            "zeus_page_action",
            "zeus_page_cdp_observe",
            "zeus_cdp",
            "zeus_data",
        ] {
            assert!(
                list.iter().any(|v| {
                    v["name"] == name
                        && v["description"].as_str().is_some_and(|d| !d.is_empty())
                        && v["inputSchema"]["type"] == "object"
                        && v["annotations"].is_object()
                }),
                "missing or incomplete tool schema: {name}"
            )
        }
        let hash = catalog_hash(&list);
        assert_eq!(hash.len(), 16);
        assert_ne!(hash, "[]");

        // Verify zeus_page_action schema enum matches every implemented V1 action.
        let pa = list.iter().find(|v| v["name"] == "zeus_page_action").unwrap();
        let enum_vals: Vec<&str> = pa["inputSchema"]["properties"]["action"]["enum"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        for required_act in [
            "ax_snapshot",
            "query_dom",
            "batch",
            "wait_for_selector",
            "wait_for_condition",
            "press_key",
            "runtime_config",
            "adblock_log",
        ] {
            assert!(
                enum_vals.contains(&required_act),
                "missing zeus_page_action enum entry: {required_act}"
            );
        }
        assert_eq!(key_event_spec("Enter").2, 13);
        assert_eq!(key_event_spec("Escape").2, 27);
    }

    #[test]
    fn input_latency_percentiles_and_tbt() {
        let summary = input_latency_summary(&[10.0, 20.0, 30.0, 40.0, 100.0], &[45.0, 80.0, 120.0]);
        assert_eq!(summary["median_ms"], 30.0);
        assert_eq!(summary["p95_ms"], 100.0);
        assert_eq!(summary["max_ms"], 100.0);
        assert_eq!(summary["long_task_count"], 3);
        assert_eq!(summary["tbt_ms"], 100.0);
        let zero_summary = input_latency_summary(&[12.0], &[]);
        let tbt_zero = zero_summary["tbt_ms"].as_f64().unwrap();
        assert_eq!(tbt_zero, 0.0);
        assert!(!tbt_zero.is_sign_negative());
        assert_eq!(base64_encode(b"zeus"), "emV1cw==");
    }

    #[test]
    fn network_logs_filter_and_budget_cap() {
        let mk = |i: usize, url: &str, body_len: usize| NetworkEntry {
            epoch_ms: i as u64,
            request_id: format!("r-{i}"),
            url: url.into(),
            method: "GET".into(),
            resource_type: "Fetch".into(),
            status: Some(200),
            mime_type: Some("application/json".into()),
            failed: false,
            error_text: None,
            request_headers: json!({"Accept": "application/json"}),
            response_headers: json!({"Content-Type": "application/json"}),
            response_body: Some("x".repeat(body_len)),
            body_truncated: false,
        };
        let raw = vec![
            mk(1, "https://www.youtube.com/youtubei/v1/get_watch", 10_000),
            mk(2, "https://www.youtube.com/other", 10_000),
            mk(3, "https://www.youtube.com/youtubei/v1/player", 10_000),
        ];
        let (items, total, matched, truncated) = filter_and_bound_network_entries(
            raw,
            NetworkViewOpts {
                limit: 10,
                url_filter: Some("youtubei"),
                resource_type: Some("fetch"),
                include_headers: false,
                include_bodies: true,
                max_body_bytes: 512,
                max_total_bytes: 4096,
            },
        );
        assert_eq!(total, 3);
        assert_eq!(matched, 2);
        assert_eq!(items.len(), 2);
        assert!(!truncated);
        assert!(items[0].request_headers.is_null());
        assert_eq!(items[0].response_body.as_ref().unwrap().len(), 512);
        assert!(items[0].body_truncated);
    }
}
