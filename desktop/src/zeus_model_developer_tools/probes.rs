//! Scoped AI self-extensible probe preset registry and multi-step scenario validator.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use zephium_core::ids::ProfileId;
use zephium_core::work::model::WorkModelTool;
use zephium_core::work::WorkId;
use zephium_engine::ZeusPageExperiment;

pub(super) const NAME: &str = "zeus_probes";
const MAX_PROBES_PER_SCOPE: usize = 32;
const MAX_SCOPES: usize = 48;
const MAX_DESCRIPTION_BYTES: usize = 256;
const MAX_SCENARIO_STEPS: usize = 8;

pub(super) type Scope = (ProfileId, Option<WorkId>);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct StoredProbe {
    pub(super) name: String,
    pub(super) description: Option<String>,
    pub(super) preload_script: Option<String>,
    pub(super) metric_script: Option<String>,
    pub(super) target_ok_script: Option<String>,
    pub(super) stop_condition_script: Option<String>,
    pub(super) transition_script: Option<String>,
    pub(super) capture_body_url_patterns: Vec<String>,
    pub(super) updated_epoch_ms: u64,
}

#[derive(Default)]
struct State {
    scopes: HashMap<Scope, Vec<StoredProbe>>,
    order: Vec<Scope>,
    persist_path: Option<PathBuf>,
}

pub(crate) struct ProbeStore(Mutex<State>);

impl Default for ProbeStore {
    fn default() -> Self {
        #[cfg(test)]
        let path = None;
        #[cfg(not(test))]
        let path = default_persist_path();
        Self::with_persistence_path(path)
    }
}

#[cfg(not(test))]
fn default_persist_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(|dir| PathBuf::from(dir).join("Zeus").join("qa-probes.json"))
}

#[derive(Serialize, Deserialize)]
struct PersistedScope {
    profile: ProfileId,
    probes: Vec<StoredProbe>,
}

#[derive(Serialize, Deserialize)]
struct PersistedProbes {
    version: u32,
    scopes: Vec<PersistedScope>,
}

fn load_persisted(path: &PathBuf) -> State {
    let mut state = State {
        persist_path: Some(path.clone()),
        ..State::default()
    };
    let Ok(raw) = std::fs::read_to_string(path) else {
        return state;
    };
    let Ok(parsed) = serde_json::from_str::<PersistedProbes>(&raw) else {
        return state;
    };
    for entry in parsed.scopes.into_iter().take(MAX_SCOPES) {
        let scope = (entry.profile, None);
        let valid: Vec<StoredProbe> = entry
            .probes
            .into_iter()
            .filter(|p| valid_probe_name(&p.name) && validate_probe_scripts(p).is_ok())
            .take(MAX_PROBES_PER_SCOPE)
            .collect();
        if !valid.is_empty() {
            state.order.push(scope);
            state.scopes.insert(scope, valid);
        }
    }
    state
}

fn save_persisted(state: &State) {
    let Some(path) = &state.persist_path else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut merged: HashMap<ProfileId, Vec<StoredProbe>> = HashMap::new();
    for ((profile, _), probes) in &state.scopes {
        let entry = merged.entry(*profile).or_default();
        for probe in probes {
            if let Some(existing) = entry.iter_mut().find(|p| p.name == probe.name) {
                *existing = probe.clone();
            } else if entry.len() < MAX_PROBES_PER_SCOPE {
                entry.push(probe.clone());
            }
        }
    }
    let payload = PersistedProbes {
        version: 1,
        scopes: merged
            .into_iter()
            .map(|(profile, probes)| PersistedScope { profile, probes })
            .collect(),
    };
    if let Ok(json) = serde_json::to_string_pretty(&payload) {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }
}

impl ProbeStore {
    pub(super) fn with_persistence_path(path: Option<PathBuf>) -> Self {
        let state = match path {
            Some(p) => load_persisted(&p),
            None => State::default(),
        };
        Self(Mutex::new(state))
    }
}

#[derive(Debug)]
pub(super) enum Request {
    Save(StoredProbe),
    List,
    Get { name: String },
    Delete { name: String },
}

#[derive(Clone, Debug)]
pub(super) enum ScenarioStep {
    Wait { ms: u64 },
    PageAction { action: String, args: Value },
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

pub(super) fn valid_probe_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    (1..=48).contains(&bytes.len())
        && bytes[0]
            .is_ascii_lowercase()
            .then_some(())
            .or_else(|| bytes[0].is_ascii_digit().then_some(()))
            .is_some()
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_' || *b == b'-')
}

fn validate_probe_scripts(probe: &StoredProbe) -> Result<(), String> {
    let mut candidate = json!({
        "mode": "reload_benchmark",
        "observe_ms": 1500
    });
    let map = candidate.as_object_mut().expect("object");
    if let Some(script) = &probe.preload_script {
        map.insert("preload_script".into(), json!(script));
    }
    if let Some(script) = &probe.metric_script {
        map.insert("metric_script".into(), json!(script));
    }
    if let Some(script) = &probe.target_ok_script {
        map.insert("target_ok_script".into(), json!(script));
    }
    if let Some(script) = &probe.stop_condition_script {
        map.insert("stop_condition_script".into(), json!(script));
    }
    if !probe.capture_body_url_patterns.is_empty() {
        map.insert(
            "capture_body_url_patterns".into(),
            json!(probe.capture_body_url_patterns),
        );
    }
    if let Some(script) = &probe.transition_script {
        map.insert("transition_mode".into(), json!("spa_navigate"));
        map.insert("transition_script".into(), json!(script));
    }
    if ZeusPageExperiment::parse(&candidate).is_none() {
        return Err(
            "Probe scripts or capture_body_url_patterns failed safety or size validation."
                .to_owned(),
        );
    }
    Ok(())
}

pub(super) fn definition() -> WorkModelTool {
    WorkModelTool {
        name: NAME.into(),
        description: "Save, list, inspect, or delete reusable named diagnostic probe presets in the current Zeus QA scope. Saved probes bundle preload_script, metric_script, target_ok_script, stop_condition_script, transition_script, and capture_body_url_patterns under a short probe_name so zeus_page_experiment and zeus_ab_experiment can reuse them in one parameter without resending scripts. All scripts enforce the same credential/cookie/password guard. Requires Developer full permission and browser control.".into(),
        schema: json!({
            "type": "object",
            "required": ["op"],
            "additionalProperties": false,
            "properties": {
                "op": {
                    "type": "string",
                    "enum": ["save", "list", "get", "delete"]
                },
                "name": {
                    "type": "string",
                    "minLength": 1,
                    "maxLength": 48,
                    "pattern": "^[a-z0-9][a-z0-9_-]{0,47}$",
                    "description": "Required for save, get, and delete."
                },
                "description": {
                    "type": "string",
                    "maxLength": 256,
                    "description": "Save only. Optional short summary of what this probe measures."
                },
                "preload_script": {
                    "type": "string",
                    "maxLength": 16384,
                    "description": "Save only. Optional document_start instrumentation script."
                },
                "metric_script": {
                    "type": "string",
                    "maxLength": 16384,
                    "description": "Save only. Optional JS expression returning custom metric values."
                },
                "target_ok_script": {
                    "type": "string",
                    "maxLength": 8192,
                    "description": "Save only. Optional JS expression returning boolean target_ok."
                },
                "stop_condition_script": {
                    "type": "string",
                    "maxLength": 8192,
                    "description": "Save only. Optional JS expression polled every 250ms to end early."
                },
                "transition_script": {
                    "type": "string",
                    "maxLength": 8192,
                    "description": "Save only. Optional SPA transition trigger script."
                },
                "capture_body_url_patterns": {
                    "type": "array",
                    "maxItems": 8,
                    "items": { "type": "string", "minLength": 1, "maxLength": 256 },
                    "description": "Save only. Optional URL substring patterns to capture into body_store."
                }
            }
        }),
        strict: false,
    }
}

pub(super) fn parse(args: &Value) -> Result<Request, String> {
    let Some(fields) = args.as_object() else {
        return Err("zeus_probes arguments must be a JSON object.".to_owned());
    };
    let Some(op) = fields.get("op").and_then(Value::as_str) else {
        return Err("zeus_probes requires string field 'op' (save|list|get|delete).".to_owned());
    };
    match op {
        "list" => {
            if fields.len() != 1 {
                return Err("zeus_probes op='list' does not accept extra fields.".to_owned());
            }
            Ok(Request::List)
        }
        "get" | "delete" => {
            if fields.keys().any(|k| k != "op" && k != "name") {
                return Err(format!("zeus_probes op='{op}' only accepts 'name'."));
            }
            let name = fields
                .get("name")
                .and_then(Value::as_str)
                .filter(|n| valid_probe_name(n))
                .ok_or_else(|| {
                    "Invalid probe name: expected ^[a-z0-9][a-z0-9_-]{0,47}$.".to_owned()
                })?;
            Ok(if op == "get" {
                Request::Get {
                    name: name.to_owned(),
                }
            } else {
                Request::Delete {
                    name: name.to_owned(),
                }
            })
        }
        "save" => {
            const ALLOWED: &[&str] = &[
                "op",
                "name",
                "description",
                "preload_script",
                "metric_script",
                "target_ok_script",
                "stop_condition_script",
                "transition_script",
                "capture_body_url_patterns",
            ];
            if let Some(unknown) = fields.keys().find(|k| !ALLOWED.contains(&k.as_str())) {
                return Err(format!("Unknown field for zeus_probes save: '{unknown}'."));
            }
            let name = fields
                .get("name")
                .and_then(Value::as_str)
                .filter(|n| valid_probe_name(n))
                .ok_or_else(|| {
                    "Invalid probe name: expected ^[a-z0-9][a-z0-9_-]{0,47}$.".to_owned()
                })?
                .to_owned();
            let opt_str = |key: &str, max_len: usize| -> Result<Option<String>, String> {
                match fields.get(key) {
                    None | Some(Value::Null) => Ok(None),
                    Some(Value::String(s)) if !s.trim().is_empty() && s.len() <= max_len => {
                        Ok(Some(s.clone()))
                    }
                    _ => Err(format!(
                        "Invalid '{key}': expected non-empty string up to {max_len} bytes."
                    )),
                }
            };
            let description = opt_str("description", MAX_DESCRIPTION_BYTES)?;
            let preload_script = opt_str("preload_script", 16 * 1024)?;
            let metric_script = opt_str("metric_script", 16 * 1024)?;
            let target_ok_script = opt_str("target_ok_script", 8 * 1024)?;
            let stop_condition_script = opt_str("stop_condition_script", 8 * 1024)?;
            let transition_script = opt_str("transition_script", 8 * 1024)?;
            let capture_body_url_patterns = match fields.get("capture_body_url_patterns") {
                None | Some(Value::Null) => Vec::new(),
                Some(Value::Array(items)) if items.len() <= 8 => items
                    .iter()
                    .map(|item| {
                        item.as_str()
                            .filter(|s| !s.is_empty() && s.len() <= 256)
                            .map(str::to_owned)
                            .ok_or_else(|| {
                                "Invalid capture_body_url_patterns item: expected 1..=256 char string."
                                    .to_owned()
                            })
                    })
                    .collect::<Result<Vec<_>, _>>()?,
                _ => {
                    return Err(
                        "Invalid capture_body_url_patterns: expected array of at most 8 strings."
                            .to_owned(),
                    );
                }
            };
            if preload_script.is_none()
                && metric_script.is_none()
                && target_ok_script.is_none()
                && stop_condition_script.is_none()
                && transition_script.is_none()
                && capture_body_url_patterns.is_empty()
            {
                return Err(
                    "Probe save requires at least one script or capture_body_url_patterns."
                        .to_owned(),
                );
            }
            let probe = StoredProbe {
                name,
                description,
                preload_script,
                metric_script,
                target_ok_script,
                stop_condition_script,
                transition_script,
                capture_body_url_patterns,
                updated_epoch_ms: now_epoch_ms(),
            };
            validate_probe_scripts(&probe)?;
            Ok(Request::Save(probe))
        }
        _ => Err(format!(
            "Invalid zeus_probes op '{op}': expected save, list, get, or delete."
        )),
    }
}

impl ProbeStore {
    pub(super) fn execute(&self, scope: Scope, request: Request) -> Result<Value, String> {
        match request {
            Request::Save(probe) => {
                let mut state = self
                    .0
                    .lock()
                    .map_err(|_| "Probe store is unavailable.".to_owned())?;
                if !state.scopes.contains_key(&scope) {
                    if state.order.len() >= MAX_SCOPES {
                        let evicted = state.order.remove(0);
                        state.scopes.remove(&evicted);
                    }
                    state.order.push(scope);
                }
                let list = state.scopes.entry(scope).or_default();
                let name = probe.name.clone();
                let updated = probe.updated_epoch_ms;
                if let Some(existing) = list.iter_mut().find(|item| item.name == name) {
                    *existing = probe;
                } else {
                    if list.len() >= MAX_PROBES_PER_SCOPE {
                        list.remove(0);
                    }
                    list.push(probe);
                }
                let stored = list.len();
                save_persisted(&state);
                Ok(json!({
                    "ok": true,
                    "op": "save",
                    "name": name,
                    "updated_epoch_ms": updated,
                    "stored_probes": stored
                }))
            }
            Request::List => {
                let state = self
                    .0
                    .lock()
                    .map_err(|_| "Probe store is unavailable.".to_owned())?;
                let probes: Vec<Value> = state
                    .scopes
                    .get(&scope)
                    .into_iter()
                    .flatten()
                    .map(|p| {
                        json!({
                            "name": p.name,
                            "description": p.description,
                            "has_preload": p.preload_script.is_some(),
                            "has_metric": p.metric_script.is_some(),
                            "has_target_ok": p.target_ok_script.is_some(),
                            "has_stop_condition": p.stop_condition_script.is_some(),
                            "has_transition": p.transition_script.is_some(),
                            "capture_body_url_patterns": p.capture_body_url_patterns,
                            "updated_epoch_ms": p.updated_epoch_ms
                        })
                    })
                    .collect();
                Ok(json!({
                    "ok": true,
                    "op": "list",
                    "count": probes.len(),
                    "probes": probes
                }))
            }
            Request::Get { name } => {
                let state = self
                    .0
                    .lock()
                    .map_err(|_| "Probe store is unavailable.".to_owned())?;
                let probe = state
                    .scopes
                    .get(&scope)
                    .and_then(|list| list.iter().find(|p| p.name == name))
                    .ok_or_else(|| format!("Probe '{name}' was not found in this scope."))?;
                Ok(json!({
                    "ok": true,
                    "op": "get",
                    "probe": probe
                }))
            }
            Request::Delete { name } => {
                let mut state = self
                    .0
                    .lock()
                    .map_err(|_| "Probe store is unavailable.".to_owned())?;
                let removed = state.scopes.get_mut(&scope).is_some_and(|list| {
                    let before = list.len();
                    list.retain(|p| p.name != name);
                    list.len() < before
                });
                if !removed {
                    return Err(format!("Probe '{name}' was not found in this scope."));
                }
                save_persisted(&state);
                Ok(json!({
                    "ok": true,
                    "op": "delete",
                    "name": name,
                    "deleted": true
                }))
            }
        }
    }

    pub(super) fn get(&self, scope: Scope, name: &str) -> Option<StoredProbe> {
        let state = self.0.lock().ok()?;
        state
            .scopes
            .get(&scope)
            .and_then(|list| list.iter().find(|p| p.name == name))
            .or_else(|| {
                state
                    .scopes
                    .get(&(scope.0, None))
                    .and_then(|list| list.iter().find(|p| p.name == name))
            })
            .cloned()
    }

    pub(super) fn count(&self, scope: Scope) -> usize {
        self.0
            .lock()
            .ok()
            .and_then(|s| s.scopes.get(&scope).map(Vec::len))
            .unwrap_or(0)
    }

    /// Expands `probe_name` on a JSON object (experiment args or A/B arm),
    /// filling only fields not explicitly provided.
    pub(super) fn expand_probe_into_object(
        &self,
        scope: Scope,
        obj: &mut serde_json::Map<String, Value>,
    ) -> Result<Option<String>, String> {
        let Some(raw) = obj.remove("probe_name") else {
            return Ok(None);
        };
        if raw.is_null() {
            return Ok(None);
        }
        let Some(name) = raw.as_str().filter(|n| valid_probe_name(n)) else {
            return Err("Invalid probe_name: expected ^[a-z0-9][a-z0-9_-]{0,47}$.".to_owned());
        };
        let probe = self
            .get(scope, name)
            .ok_or_else(|| format!("Probe '{name}' was not found in this scope."))?;
        let fill_str =
            |map: &mut serde_json::Map<String, Value>, key: &str, val: &Option<String>| {
                if let Some(s) = val {
                    if !map.contains_key(key) || map.get(key).is_some_and(Value::is_null) {
                        map.insert(key.to_owned(), json!(s));
                    }
                }
            };
        fill_str(obj, "preload_script", &probe.preload_script);
        fill_str(obj, "metric_script", &probe.metric_script);
        fill_str(obj, "target_ok_script", &probe.target_ok_script);
        fill_str(obj, "stop_condition_script", &probe.stop_condition_script);
        if obj.get("transition_mode").and_then(Value::as_str) != Some("reload") {
            fill_str(obj, "transition_script", &probe.transition_script);
            if probe.transition_script.is_some()
                && (!obj.contains_key("transition_mode")
                    || obj.get("transition_mode").is_some_and(Value::is_null))
            {
                obj.insert("transition_mode".to_owned(), json!("spa_navigate"));
            }
        }
        if !probe.capture_body_url_patterns.is_empty()
            && (!obj.contains_key("capture_body_url_patterns")
                || obj
                    .get("capture_body_url_patterns")
                    .is_some_and(Value::is_null))
        {
            obj.insert(
                "capture_body_url_patterns".to_owned(),
                json!(probe.capture_body_url_patterns),
            );
        }
        Ok(Some(name.to_owned()))
    }
}

pub(super) fn steps_schema() -> Value {
    json!({
        "type": "array",
        "minItems": 1,
        "maxItems": MAX_SCENARIO_STEPS,
        "description": "Optional multi-step scenario (1 to 8 steps) run sequentially before/with measurement: navigate, reload, click, wait, wait_for_selector, eval_js.",
        "items": {
            "type": "object",
            "required": ["action"],
            "additionalProperties": false,
            "properties": {
                "action": {
                    "type": "string",
                    "enum": ["navigate", "reload", "click", "wait", "wait_for_selector", "eval_js"]
                },
                "url": { "type": "string", "maxLength": 2048 },
                "selector": { "type": "string", "maxLength": 512 },
                "ms": { "type": "integer", "minimum": 50, "maximum": 5000 },
                "timeout_ms": { "type": "integer", "minimum": 100, "maximum": 5000 },
                "script": { "type": "string", "maxLength": 16384 }
            }
        }
    })
}

pub(super) fn take_and_parse_steps(
    obj: &mut serde_json::Map<String, Value>,
) -> Result<Vec<ScenarioStep>, String> {
    let Some(raw) = obj.remove("steps") else {
        return Ok(Vec::new());
    };
    if raw.is_null() {
        return Ok(Vec::new());
    }
    parse_steps_value(&raw)
}

pub(super) fn parse_steps_value(raw: &Value) -> Result<Vec<ScenarioStep>, String> {
    let Some(items) = raw.as_array() else {
        return Err("Invalid steps: expected an array of 1 to 8 step objects.".to_owned());
    };
    if items.is_empty() || items.len() > MAX_SCENARIO_STEPS {
        return Err(format!(
            "Invalid steps: expected 1 to {MAX_SCENARIO_STEPS} steps."
        ));
    }
    let mut parsed = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let Some(map) = item.as_object() else {
            return Err(format!("steps[{index}] must be a JSON object."));
        };
        let Some(action) = map.get("action").and_then(Value::as_str) else {
            return Err(format!("steps[{index}] requires string 'action'."));
        };
        match action {
            "wait" => {
                if map.keys().any(|k| k != "action" && k != "ms") {
                    return Err(format!("steps[{index}] wait only accepts 'ms'."));
                }
                let Some(ms) = map
                    .get("ms")
                    .and_then(Value::as_u64)
                    .filter(|ms| (50..=5000).contains(ms))
                else {
                    return Err(format!(
                        "steps[{index}] wait requires 'ms' between 50 and 5000."
                    ));
                };
                parsed.push(ScenarioStep::Wait { ms });
            }
            "navigate" | "reload" | "click" | "wait_for_selector" | "eval_js" => {
                if action == "wait_for_selector" {
                    if let Some(timeout) = map.get("timeout_ms").and_then(Value::as_u64) {
                        if !(100..=5000).contains(&timeout) {
                            return Err(format!(
                                "steps[{index}] wait_for_selector timeout_ms must be 100..=5000."
                            ));
                        }
                    }
                }
                if !zephium_engine::WebviewEngine::zeus_validate_developer_page_action(item) {
                    return Err(format!(
                        "steps[{index}] ('{action}') failed page action safety or schema validation."
                    ));
                }
                parsed.push(ScenarioStep::PageAction {
                    action: action.to_owned(),
                    args: item.clone(),
                });
            }
            _ => {
                return Err(format!("steps[{index}] has unsupported action '{action}'."));
            }
        }
    }
    Ok(parsed)
}

pub(super) async fn run_scenario_steps(
    shell: &zephium_app::Handle,
    engine: &zephium_engine::WebviewEngine,
    target: super::BrowseTarget,
    scope: zephium_app::ZeusSelectedBrowseScope,
    mut identity: zephium_engine::ZeusNativeDocumentWitness,
    steps: &[ScenarioStep],
    revoked: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> Result<(zephium_engine::ZeusNativeDocumentWitness, Vec<Value>), (usize, Vec<Value>, String)> {
    let mut results = Vec::with_capacity(steps.len());
    for (index, step) in steps.iter().enumerate() {
        let started = std::time::Instant::now();
        match step {
            ScenarioStep::Wait { ms } => {
                tokio::time::sleep(std::time::Duration::from_millis(*ms)).await;
                if target.query(shell).await != Some(scope) {
                    let err = "Scenario tab scope changed during wait.".to_owned();
                    results.push(json!({
                        "index": index,
                        "action": "wait",
                        "ok": false,
                        "duration_ms": started.elapsed().as_millis() as u64,
                        "error": err
                    }));
                    return Err((index, results, err));
                }
                if let Some(fresh) = super::witness(engine, scope).await {
                    identity = fresh;
                }
                results.push(json!({
                    "index": index,
                    "action": "wait",
                    "ok": true,
                    "duration_ms": started.elapsed().as_millis() as u64
                }));
            }
            ScenarioStep::PageAction { action, args } => {
                if let Some(fresh) = super::witness(engine, scope).await {
                    identity = fresh;
                }
                let budget = super::page_action_budget(args);
                let deadline = std::time::Instant::now() + budget;
                let (send, receive) = tokio::sync::oneshot::channel();
                engine.zeus_developer_page_action(
                    identity,
                    args.clone(),
                    revoked.clone(),
                    deadline,
                    move |value| {
                        let _ = send.send(value);
                    },
                );
                let out = tokio::time::timeout_at(deadline.into(), receive)
                    .await
                    .ok()
                    .and_then(Result::ok)
                    .flatten();
                let duration_ms = started.elapsed().as_millis() as u64;
                let Some(value) = out else {
                    let err = format!("Scenario step {index} ('{action}') failed or timed out.");
                    results.push(json!({
                        "index": index,
                        "action": action,
                        "ok": false,
                        "duration_ms": duration_ms,
                        "error": err
                    }));
                    return Err((index, results, err));
                };
                let ok = value["ok"].as_bool().unwrap_or(true);
                if !ok {
                    let err = value["error"]
                        .as_str()
                        .unwrap_or("Scenario step action returned ok=false.")
                        .to_owned();
                    results.push(json!({
                        "index": index,
                        "action": action,
                        "ok": false,
                        "duration_ms": duration_ms,
                        "error": err
                    }));
                    return Err((index, results, err));
                }
                if matches!(action.as_str(), "navigate" | "reload") {
                    // Brief settle for new document witness after navigation/reload step.
                    let settle_until =
                        std::time::Instant::now() + std::time::Duration::from_secs(3);
                    while std::time::Instant::now() < settle_until {
                        if let Some(fresh) = super::witness(engine, scope).await {
                            if fresh != identity {
                                identity = fresh;
                                break;
                            }
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
                    }
                } else if let Some(fresh) = super::witness(engine, scope).await {
                    identity = fresh;
                }
                results.push(json!({
                    "index": index,
                    "action": action,
                    "ok": true,
                    "duration_ms": duration_ms
                }));
            }
        }
    }
    Ok((identity, results))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zeus_model_probes_save_list_get_delete_and_scope_isolation() {
        let store = ProbeStore::default();
        let s1 = (ProfileId::from(1), None);
        let s2 = (ProfileId::from(2), None);

        let req = parse(&json!({
            "op": "save",
            "name": "yt_ump_probe",
            "description": "Checks UMP backoff",
            "metric_script": "({ ready: 1 })",
            "capture_body_url_patterns": ["/videoplayback"]
        }))
        .unwrap();
        let saved = store.execute(s1, req).unwrap();
        assert_eq!(saved["ok"], true);
        assert_eq!(saved["name"], "yt_ump_probe");

        let listed = store
            .execute(s1, parse(&json!({"op": "list"})).unwrap())
            .unwrap();
        assert_eq!(listed["count"], 1);
        assert_eq!(listed["probes"][0]["has_metric"], true);

        assert!(store
            .execute(
                s2,
                parse(&json!({"op": "get", "name": "yt_ump_probe"})).unwrap()
            )
            .is_err());

        let mut args = json!({
            "mode": "reload_benchmark",
            "probe_name": "yt_ump_probe",
            "metric_script": "({ override: 2 })"
        });
        let used = store
            .expand_probe_into_object(s1, args.as_object_mut().unwrap())
            .unwrap();
        assert_eq!(used.as_deref(), Some("yt_ump_probe"));
        assert_eq!(args["metric_script"], "({ override: 2 })");
        assert_eq!(args["capture_body_url_patterns"], json!(["/videoplayback"]));

        let deleted = store
            .execute(
                s1,
                parse(&json!({"op": "delete", "name": "yt_ump_probe"})).unwrap(),
            )
            .unwrap();
        assert_eq!(deleted["deleted"], true);
        assert_eq!(store.count(s1), 0);
    }

    #[test]
    fn zeus_model_probes_rejects_secret_scripts_and_invalid_steps() {
        assert!(parse(&json!({
            "op": "save",
            "name": "bad_probe",
            "metric_script": "document.cookie"
        }))
        .is_err());
        assert!(parse_steps_value(&json!([])).is_err());
        assert!(parse_steps_value(&json!([{"action": "wait", "ms": 10}])).is_err());
        assert!(
            parse_steps_value(&json!([{"action": "eval_js", "script": "document.cookie"}]))
                .is_err()
        );
        let ok = parse_steps_value(&json!([
            {"action": "navigate", "url": "https://example.test/"},
            {"action": "wait", "ms": 200},
            {"action": "click", "selector": "#play"},
            {"action": "eval_js", "script": "1 + 1"}
        ]))
        .unwrap();
        assert_eq!(ok.len(), 4);
    }

    #[test]
    fn zeus_model_probes_persist_and_reload_across_instances() {
        let path = std::env::temp_dir().join(format!("zeus-probes-test-{}.json", now_epoch_ms()));
        let _ = std::fs::remove_file(&path);
        let scope = (ProfileId::from(77), None);
        {
            let store = ProbeStore::with_persistence_path(Some(path.clone()));
            let req = parse(&json!({
                "op": "save",
                "name": "persisted_probe",
                "metric_script": "({ ok: true })"
            }))
            .unwrap();
            store.execute(scope, req).unwrap();
        }
        let reloaded = ProbeStore::with_persistence_path(Some(path.clone()));
        assert!(reloaded.get(scope, "persisted_probe").is_some());
        let _ = std::fs::remove_file(&path);
    }
}
