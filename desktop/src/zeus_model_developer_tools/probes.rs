//! Scoped, versioned diagnostic probe registry.
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use zephium_core::ids::ProfileId;
use zephium_core::work::model::WorkModelTool;
use zephium_core::work::WorkId;
use zephium_engine::ZeusPageExperiment;

pub(super) const NAME: &str = "zeus_probes";
pub(super) const OPS: &[&str] = &[
    "save", "list", "get", "delete", "history", "export", "import",
];
const MAX_PROBES_PER_SCOPE: usize = 32;
const MAX_SCOPES: usize = 48;
pub(super) const MAX_SCENARIO_STEPS: usize = 16;
pub(super) const MAX_COMPOSE: usize = 6;
pub(super) const MAX_CHAIN: usize = 8;
const MAX_HISTORY: usize = 128;
const MAX_PARAM_KEYS: usize = 32;
const MAX_PARAM_BYTES: usize = 4096;
const SCRIPT_FIELDS: &[&str] = &[
    "script",
    "metric_script",
    "target_ok_script",
    "stop_condition_script",
    "transition_script",
];
const PATTERN_FIELDS: &[&str] = &["capture_body_url_patterns", "block_url_patterns"];

pub(super) type Scope = (ProfileId, Option<WorkId>);

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ProbePreset {
    name: String,
    #[serde(default = "initial_version")]
    version: u32,
    #[serde(default)]
    updated_epoch_ms: u64,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    default_params: Option<Value>,
    #[serde(default)]
    compose: Vec<String>,
    #[serde(default)]
    preload_script: Option<String>,
    #[serde(default)]
    script: Option<String>,
    #[serde(default)]
    metric_script: Option<String>,
    #[serde(default)]
    target_ok_script: Option<String>,
    #[serde(default)]
    stop_condition_script: Option<String>,
    #[serde(default)]
    transition_script: Option<String>,
    #[serde(default)]
    capture_body_url_patterns: Vec<String>,
    #[serde(default)]
    block_url_patterns: Vec<String>,
    #[serde(default)]
    steps: Vec<Value>,
}

fn initial_version() -> u32 {
    1
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct ProbeVersion {
    name: String,
    version: u32,
}

pub(super) struct ResolvedProbe {
    fields: Map<String, Value>,
    preload_preamble: Option<String>,
    parameters: Value,
    pub(super) resolved_chain: Vec<ProbeVersion>,
}

#[derive(Default)]
struct State {
    scopes: HashMap<Scope, Vec<ProbePreset>>,
    history: HashMap<Scope, VecDeque<Value>>,
    history_order: VecDeque<Scope>,
    persist_path: Option<PathBuf>,
}

pub(crate) struct ProbeStore(Mutex<State>);

impl Default for ProbeStore {
    fn default() -> Self {
        #[cfg(test)]
        let path = None;
        #[cfg(not(test))]
        let path = std::env::var_os("LOCALAPPDATA")
            .filter(|dir| !dir.is_empty())
            .map(|dir| PathBuf::from(dir).join("Zeus").join("qa-probes.json"));
        Self::with_persistence_path(path)
    }
}

#[derive(Serialize, Deserialize)]
struct PersistedScope {
    profile: ProfileId,
    #[serde(default)]
    work: Option<WorkId>,
    probes: Vec<ProbePreset>,
}

#[derive(Serialize, Deserialize)]
struct PersistedProbes {
    version: u32,
    scopes: Vec<PersistedScope>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Bundle {
    schema_version: u32,
    probes: Vec<ProbePreset>,
}

#[derive(Debug)]
pub(super) enum Request {
    Save(ProbePreset),
    List,
    Get { name: String },
    Delete { name: String },
    History { name: Option<String>, limit: usize },
    Export { names: Option<Vec<String>> },
    Import(Bundle),
}

impl Request {
    pub(super) fn is_read_only(&self) -> bool {
        matches!(self, Self::List | Self::Get { .. } | Self::History { .. })
    }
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

fn valid_probe_name(name: &str) -> bool {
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

fn parse_name(raw: &Value) -> Result<String, String> {
    raw.as_str()
        .filter(|name| valid_probe_name(name))
        .map(str::to_owned)
        .ok_or_else(|| "Invalid probe name. Expected ^[a-z0-9][a-z0-9_-]{0,47}$.".to_owned())
}

fn parse_names(raw: &Value, max: usize) -> Result<Vec<String>, String> {
    raw.as_array()
        .filter(|names| names.len() <= max)
        .ok_or_else(|| format!("Expected an array of up to {max} probe names."))?
        .iter()
        .map(parse_name)
        .collect()
}

pub(super) fn names_schema(max: usize) -> Value {
    json!({"type":"array","maxItems":max,"items":{"type":"string","pattern":"^[a-z0-9][a-z0-9_-]{0,47}$"}})
}

pub(super) fn params_schema() -> Value {
    json!({"type":"object","maxProperties":MAX_PARAM_KEYS,
        "description":"JSON parameters, up to 4 KiB serialized. Credentials are rejected."})
}

pub(super) fn params(value: &Value) -> Result<&Map<String, Value>, String> {
    let map = value
        .as_object()
        .filter(|map| map.len() <= MAX_PARAM_KEYS && value.to_string().len() <= MAX_PARAM_BYTES)
        .ok_or("Probe parameters must be an object with up to 32 keys and 4 KiB serialized.")?;
    let mut redacted = value.clone();
    ZeusPageExperiment::redact_sensitive_json(&mut redacted);
    if &redacted != value {
        return Err("Probe parameters contain credential data.".into());
    }
    Ok(map)
}

#[derive(Default)]
pub(super) struct Selection {
    names: Vec<String>,
    params: Option<Value>,
}

impl Selection {
    pub(super) fn take(map: &mut Map<String, Value>) -> Result<Self, String> {
        let mut names = Vec::new();
        if let Some(raw) = map.remove("probe_name").filter(|v| !v.is_null()) {
            names.push(parse_name(&raw)?);
        }
        if let Some(raw) = map.remove("probe_names") {
            names.extend(parse_names(&raw, MAX_COMPOSE)?);
        }
        let overrides = map.remove("probe_params");
        if let Some(value) = &overrides {
            params(value)?;
        }
        Ok(Self {
            names,
            params: overrides,
        })
    }

    pub(super) fn combine(&self, arm: Self) -> Result<Self, String> {
        let mut names = self.names.clone();
        names.extend(arm.names);
        let params = match (&self.params, arm.params) {
            (Some(base), Some(arm)) => {
                let mut merged = params(base)?.clone();
                merged.extend(params(&arm)?.clone());
                let merged = Value::Object(merged);
                params(&merged)?;
                Some(merged)
            }
            (base, arm) => arm.or_else(|| base.clone()),
        };
        Ok(Self { names, params })
    }

    pub(super) fn expand(
        &self,
        store: &ProbeStore,
        scope: Option<Scope>,
        map: &mut Map<String, Value>,
    ) -> Result<Vec<ProbeVersion>, String> {
        self.expand_with(map, false, |names, params| {
            let scope = scope.ok_or("No regular Browse profile is available to resolve probes.")?;
            store.resolve_composed(scope, names, params)
        })
        .map(|(chain, _)| chain)
    }

    fn expand_with(
        &self,
        map: &mut Map<String, Value>,
        allow_inline_params: bool,
        resolve_probe: impl FnOnce(&[String], Option<&Value>) -> Result<ResolvedProbe, String>,
    ) -> Result<(Vec<ProbeVersion>, Value), String> {
        if self.names.is_empty() && (!allow_inline_params || self.params.is_none()) {
            return if self.params.is_some() {
                Err("probe_params requires at least one probe name.".into())
            } else {
                Ok((Vec::new(), json!({})))
            };
        }
        let mut resolved = resolve_probe(&self.names, self.params.as_ref())?;
        if map.get("transition_mode").and_then(Value::as_str) == Some("reload") {
            resolved.fields.remove("transition_script");
            resolved.fields.remove("transition_mode");
        }
        for (key, value) in resolved.fields {
            if map.get(&key).is_none_or(Value::is_null) {
                map.insert(key, value);
            } else if key == "preload_script" {
                // Keep the parameter setup when an inline preload replaces preset blocks.
                if let (Some(setup), Some(inline)) =
                    (&resolved.preload_preamble, map[&key].as_str())
                {
                    map.insert(key, json!(format!("{setup}\n{inline}")));
                }
            }
        }
        Ok((resolved.resolved_chain, resolved.parameters))
    }
}

fn validate_experiment_fields(fields: &Map<String, Value>) -> Result<(), String> {
    let mut native = fields.clone();
    if let Some(steps) = native.remove("steps") {
        parse_steps_value(&steps)?;
    }
    native.insert("mode".into(), json!("reload_benchmark"));
    if native.contains_key("transition_script") {
        native.insert("transition_mode".into(), json!("spa_navigate"));
    }
    if native
        .get("preload_script")
        .and_then(Value::as_str)
        .is_some_and(|s| s.len() > 16 * 1024)
        || ZeusPageExperiment::parse(&Value::Object(native)).is_none()
    {
        return Err("Probe scripts or URL patterns failed safety or size validation.".into());
    }
    Ok(())
}

impl ProbePreset {
    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        for (key, script) in [
            ("preload_script", &self.preload_script),
            ("script", &self.script),
            ("metric_script", &self.metric_script),
            ("target_ok_script", &self.target_ok_script),
            ("stop_condition_script", &self.stop_condition_script),
            ("transition_script", &self.transition_script),
        ] {
            if let Some(script) = script {
                fields.insert(key.into(), json!(script));
            }
        }
        for (key, values) in [
            ("capture_body_url_patterns", &self.capture_body_url_patterns),
            ("block_url_patterns", &self.block_url_patterns),
        ] {
            if !values.is_empty() {
                fields.insert(key.into(), json!(values));
            }
        }
        if !self.steps.is_empty() {
            fields.insert("steps".into(), json!(self.steps));
        }
        fields
    }

    fn validate(&self) -> Result<(), String> {
        if !valid_probe_name(&self.name) || self.version == 0 {
            return Err("Invalid probe name or version.".into());
        }
        if self
            .description
            .as_ref()
            .is_some_and(|s| s.chars().count() > 256)
            || self.tags.len() > 8
            || self
                .tags
                .iter()
                .any(|tag| tag.is_empty() || tag.chars().count() > 32)
        {
            return Err("Probe description or tags exceed their limits.".into());
        }
        if self.compose.len() > MAX_COMPOSE
            || self.compose.iter().any(|name| !valid_probe_name(name))
        {
            return Err("Invalid compose list. Expected up to six probe names.".into());
        }
        if self.compose.contains(&self.name) {
            return Err(format!("Probe '{}' cannot compose itself.", self.name));
        }
        if let Some(value) = &self.default_params {
            params(value)?;
        }
        let fields = self.fields();
        if fields.is_empty() && self.compose.is_empty() && self.default_params.is_none() {
            return Err(
                "A probe requires a script, pattern, scenario, parameters or dependency.".into(),
            );
        }
        validate_experiment_fields(&fields)
    }
}

type Registry = HashMap<Scope, Vec<ProbePreset>>;

fn lookup<'a>(registry: &'a Registry, scope: Scope, name: &str) -> Option<&'a ProbePreset> {
    let find = |scope| {
        registry
            .get(&scope)?
            .iter()
            .find(|probe| probe.name == name)
    };
    find(scope).or_else(|| find((scope.0, None)))
}

fn ordered_probes<'a>(
    registry: &'a Registry,
    scope: Scope,
    names: &[String],
) -> Result<Vec<&'a ProbePreset>, String> {
    fn visit<'a>(
        registry: &'a Registry,
        scope: Scope,
        name: &str,
        visiting: &mut HashSet<&'a str>,
        ordered: &mut Vec<&'a ProbePreset>,
    ) -> Result<(), String> {
        let probe = lookup(registry, scope, name)
            .ok_or_else(|| format!("Probe '{name}' was not found in this scope."))?;
        if ordered.iter().any(|item| item.name == name) {
            return Ok(());
        }
        if !visiting.insert(&probe.name) {
            return Err(format!("Probe composition cycle through '{name}'."));
        }
        if visiting.len() + ordered.len() > MAX_CHAIN {
            return Err("Probe composition exceeds eight unique probes.".into());
        }
        for dependency in &probe.compose {
            visit(registry, scope, dependency, visiting, ordered)?;
        }
        visiting.remove(probe.name.as_str());
        ordered.push(probe);
        Ok(())
    }

    let mut ordered = Vec::new();
    let mut visiting = HashSet::new();
    for name in names {
        visit(registry, scope, name, &mut visiting, &mut ordered)?;
    }
    Ok(ordered)
}

const PREAMBLE_START: &str = "Object.defineProperty(window, '__zeusProbeParams', ";

fn resolve(
    registry: &Registry,
    scope: Option<Scope>,
    names: &[String],
    override_params: Option<&Value>,
) -> Result<ResolvedProbe, String> {
    let ordered = if names.is_empty() {
        Vec::new()
    } else {
        let scope = scope.ok_or("No regular Browse profile is available to resolve probes.")?;
        ordered_probes(registry, scope, names)?
    };
    let mut fields = Map::new();
    let mut parameters = Map::new();
    let mut has_params = override_params.is_some();
    let mut preload = Vec::new();
    let mut steps = Vec::new();
    let mut resolved_chain = Vec::new();
    for probe in ordered {
        probe.validate()?;
        let mut source = probe.fields();
        resolved_chain.push(ProbeVersion {
            name: probe.name.clone(),
            version: probe.version,
        });
        if let Some(value) = &probe.default_params {
            has_params = true;
            parameters.extend(params(value)?.clone());
        }
        if let Some(script) = &probe.preload_script {
            preload.push(script);
        }
        steps.extend(probe.steps.iter().cloned());
        for &key in SCRIPT_FIELDS {
            if let Some(script) = source.remove(key) {
                fields.insert(key.into(), script);
            }
        }
        for &key in PATTERN_FIELDS {
            if let Some(patterns) = source.get(key).and_then(Value::as_array) {
                let merged = fields
                    .entry(key)
                    .or_insert_with(|| json!([]))
                    .as_array_mut()
                    .unwrap();
                for pattern in patterns {
                    if !merged.contains(pattern) {
                        merged.push(pattern.clone());
                    }
                }
            }
        }
    }
    if let Some(value) = override_params {
        parameters.extend(params(value)?.clone());
    }
    let parameters = Value::Object(parameters);
    let preload_preamble = if !preload.is_empty() || has_params {
        params(&parameters)?;
        // Parse a JSON string so special object keys retain JSON semantics.
        let literal = json!(parameters.to_string());
        let setup = format!(
            "{PREAMBLE_START}{{value:Object.freeze(JSON.parse({literal})),writable:false,configurable:true}});\nwindow.__zeusProbeContext = window.__zeusProbeContext || {{}};"
        );
        let mut composed = setup.clone();
        for script in preload {
            composed.push_str("\n(() => {\n");
            composed.push_str(script);
            composed.push_str("\n})();");
        }
        fields.insert("preload_script".into(), json!(composed));
        Some(setup)
    } else {
        None
    };
    if !steps.is_empty() {
        fields.insert("steps".into(), json!(steps));
    }
    validate_experiment_fields(&fields)?;
    if fields.contains_key("transition_script") {
        fields.insert("transition_mode".into(), json!("spa_navigate"));
    }
    Ok(ResolvedProbe {
        fields,
        preload_preamble,
        parameters,
        resolved_chain,
    })
}

fn load_persisted(path: &Path) -> Registry {
    let Some(parsed) = std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<PersistedProbes>(&raw).ok())
        .filter(|parsed| parsed.version == 1)
    else {
        return Registry::new();
    };
    let mut registry = Registry::new();
    for entry in parsed.scopes.into_iter().take(MAX_SCOPES) {
        let mut seen = HashSet::new();
        let valid = entry
            .probes
            .into_iter()
            .filter(|probe| probe.validate().is_ok() && seen.insert(probe.name.clone()))
            .take(MAX_PROBES_PER_SCOPE)
            .collect();
        registry.insert((entry.profile, entry.work), valid);
    }
    let mut checked = registry.clone();
    for (&scope, probes) in &mut checked {
        probes.retain(|probe| {
            resolve(
                &registry,
                Some(scope),
                std::slice::from_ref(&probe.name),
                None,
            )
            .is_ok()
        });
    }
    checked.retain(|_, probes| !probes.is_empty());
    checked
}

fn save_persisted(path: Option<&Path>, registry: &Registry) -> Result<(), String> {
    let Some(path) = path else {
        return Ok(());
    };
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let write = || -> Result<(), Box<dyn std::error::Error>> {
        std::fs::create_dir_all(parent)?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
        let payload = PersistedProbes {
            version: 1,
            scopes: registry
                .iter()
                .map(|(&(profile, work), probes)| PersistedScope {
                    profile,
                    work,
                    probes: probes.clone(),
                })
                .collect(),
        };
        serde_json::to_writer_pretty(tmp.as_file_mut(), &payload)?;
        tmp.flush()?;
        tmp.as_file().sync_all()?;
        tmp.persist(path)?;
        Ok(())
    };
    write().map_err(|_| "Unable to persist the probe registry.".to_owned())
}

pub(super) fn definition() -> WorkModelTool {
    WorkModelTool {
        name: NAME.into(),
        description: "Manage scoped, versioned diagnostic probes and execution history. Compose reusable probes in page and A/B experiments. Requires Developer full permission and browser control.".into(),
        schema: json!({
            "type":"object","required":["op"],"additionalProperties":false,
            "properties":{
                "op":{"type":"string","enum":OPS},
                "name":{"type":"string","pattern":"^[a-z0-9][a-z0-9_-]{0,47}$"},
                "description":{"type":"string","maxLength":256},
                "tags":{"type":"array","maxItems":8,"items":{"type":"string","minLength":1,"maxLength":32}},
                "default_params":params_schema(),
                "compose":names_schema(MAX_COMPOSE),
                "preload_script":{"type":"string","maxLength":16384},
                "script":{"type":"string","maxLength":16384},
                "metric_script":{"type":"string","maxLength":16384},
                "target_ok_script":{"type":"string","maxLength":8192},
                "stop_condition_script":{"type":"string","maxLength":8192},
                "transition_script":{"type":"string","maxLength":8192},
                "capture_body_url_patterns":{"type":"array","maxItems":8,"items":{"type":"string","minLength":1,"maxLength":256}},
                "block_url_patterns":{"type":"array","maxItems":32,"items":{"type":"string","minLength":1,"maxLength":256}},
                "steps":steps_schema(),
                "limit":{"type":"integer","minimum":1,"maximum":MAX_HISTORY,"default":50},
                "names":names_schema(MAX_PROBES_PER_SCOPE),
                "bundle_json":{"type":["string","object"],"description":"Schema version 1 probe bundle."}
            }
        }),
        strict: false,
    }
}

pub(super) fn parse(args: &Value) -> Result<Request, String> {
    let fields = args
        .as_object()
        .ok_or("zeus_probes arguments must be a JSON object.")?;
    let op = args["op"]
        .as_str()
        .ok_or("zeus_probes requires a string op.")?;
    let only = |keys: &[&str]| {
        fields
            .keys()
            .all(|key| key == "op" || keys.contains(&key.as_str()))
    };
    match op {
        "save" => {
            let mut fields = fields.clone();
            fields.remove("op");
            if fields.contains_key("version") || fields.contains_key("updated_epoch_ms") {
                return Err("Probe version and timestamp are assigned on save.".into());
            }
            for key in ["capture_body_url_patterns", "block_url_patterns", "steps"] {
                if fields.get(key).is_some_and(Value::is_null) {
                    fields.remove(key);
                }
            }
            let probe: ProbePreset = serde_json::from_value(Value::Object(fields))
                .map_err(|error| format!("Invalid probe preset: {error}"))?;
            probe.validate()?;
            Ok(Request::Save(probe))
        }
        "list" if only(&[]) => Ok(Request::List),
        "get" if only(&["name"]) => Ok(Request::Get {
            name: parse_name(&args["name"])?,
        }),
        "delete" if only(&["name"]) => Ok(Request::Delete {
            name: parse_name(&args["name"])?,
        }),
        "history" if only(&["name", "limit"]) => {
            let name = fields.get("name").map(parse_name).transpose()?;
            let limit = fields
                .get("limit")
                .map_or(Some(50), Value::as_u64)
                .filter(|limit| (1..=MAX_HISTORY as u64).contains(limit))
                .ok_or("History limit must be between 1 and 128.")?;
            Ok(Request::History {
                name,
                limit: limit as usize,
            })
        }
        "export" if only(&["names"]) => {
            let names = fields
                .get("names")
                .map(|raw| parse_names(raw, MAX_PROBES_PER_SCOPE))
                .transpose()?;
            Ok(Request::Export { names })
        }
        "import" if only(&["bundle_json"]) => {
            let raw = &args["bundle_json"];
            let bundle: Bundle = match raw {
                Value::String(raw) => serde_json::from_str(raw),
                _ => serde_json::from_value(raw.clone()),
            }
            .map_err(|_| "Invalid probe bundle JSON.")?;
            if bundle.schema_version != 1 || bundle.probes.len() > MAX_PROBES_PER_SCOPE {
                return Err("Unsupported probe bundle version or probe count.".into());
            }
            Ok(Request::Import(bundle))
        }
        _ => Err(format!(
            "Invalid zeus_probes operation or fields for '{op}'."
        )),
    }
}

impl ProbeStore {
    pub(super) fn with_persistence_path(path: Option<PathBuf>) -> Self {
        let scopes = path.as_deref().map_or_else(Registry::new, load_persisted);
        Self(Mutex::new(State {
            scopes,
            persist_path: path,
            ..State::default()
        }))
    }

    pub(super) fn resolve_composed(
        &self,
        scope: Scope,
        names: &[String],
        override_params: Option<&Value>,
    ) -> Result<ResolvedProbe, String> {
        let state = self.0.lock().map_err(|_| "Probe store is unavailable.")?;
        resolve(&state.scopes, Some(scope), names, override_params)
    }

    pub(super) fn expand_arms<'a>(
        &self,
        scope: Option<Scope>,
        arms: impl IntoIterator<Item = (Selection, &'a mut Map<String, Value>)>,
        sweep: bool,
    ) -> Result<Vec<(Vec<ProbeVersion>, Value)>, String> {
        // Every arm observes the same registry revision during preparation.
        let state = self.0.lock().map_err(|_| "Probe store is unavailable.")?;
        arms.into_iter()
            .map(|(selection, map)| {
                selection.expand_with(map, sweep, |names, params| {
                    resolve(&state.scopes, scope, names, params)
                })
            })
            .collect()
    }

    pub(super) fn count(&self, scope: Scope) -> usize {
        self.0
            .lock()
            .ok()
            .and_then(|state| state.scopes.get(&scope).map(Vec::len))
            .unwrap_or(0)
    }

    pub(super) fn execute(&self, scope: Scope, request: Request) -> Result<Value, String> {
        let mut state = self.0.lock().map_err(|_| "Probe store is unavailable.")?;
        let local = state.scopes.get(&scope).map_or(&[][..], Vec::as_slice);
        match request {
            Request::List => {
                let probes: Vec<_> = local.iter().map(|probe| json!({
                    "name":probe.name,"version":probe.version,"description":probe.description,
                    "tags":probe.tags,"compose":probe.compose,"has_default_params":probe.default_params.is_some(),
                    "has_preload":probe.preload_script.is_some(),"has_metric":probe.metric_script.is_some(),
                    "has_target_ok":probe.target_ok_script.is_some(),"has_stop_condition":probe.stop_condition_script.is_some(),
                    "has_transition":probe.transition_script.is_some(),"capture_body_url_patterns":probe.capture_body_url_patterns,
                    "updated_epoch_ms":probe.updated_epoch_ms
                })).collect();
                Ok(json!({"ok":true,"op":"list","count":probes.len(),"probes":probes}))
            }
            Request::Get { name } => {
                let probe = local
                    .iter()
                    .find(|probe| probe.name == name)
                    .ok_or_else(|| format!("Probe '{name}' was not found in this scope."))?;
                Ok(json!({"ok":true,"op":"get","probe":probe}))
            }
            Request::History { name, limit } => {
                let entries: Vec<_> = state
                    .history
                    .get(&scope)
                    .into_iter()
                    .flatten()
                    .rev()
                    .filter(|entry| {
                        name.as_ref().is_none_or(|name| {
                            entry["probe_chain"].as_array().is_some_and(|chain| {
                                chain
                                    .iter()
                                    .any(|probe| probe["name"].as_str() == Some(name))
                            })
                        })
                    })
                    .take(limit)
                    .collect();
                Ok(json!({"ok":true,"op":"history","count":entries.len(),"entries":entries}))
            }
            Request::Export { names } => {
                let names =
                    names.unwrap_or_else(|| local.iter().map(|probe| probe.name.clone()).collect());
                let mut seen = HashSet::new();
                let mut probes = Vec::new();
                for name in names {
                    for probe in ordered_probes(&state.scopes, scope, &[name])? {
                        if seen.insert(&probe.name) {
                            probes.push(probe.clone());
                        }
                    }
                }
                if probes.len() > MAX_PROBES_PER_SCOPE {
                    return Err(
                        "Export exceeds 32 probes including dependencies. Request fewer names."
                            .into(),
                    );
                }
                Ok(json!(Bundle {
                    schema_version: 1,
                    probes
                }))
            }
            Request::Save(mut probe) => {
                if let Some(old) = local.iter().find(|old| old.name == probe.name) {
                    probe.version = old
                        .version
                        .checked_add(1)
                        .ok_or("Probe version is exhausted.")?;
                }
                probe.updated_epoch_ms = now_epoch_ms();
                let mut next = local.to_vec();
                if let Some(old) = next.iter_mut().find(|old| old.name == probe.name) {
                    *old = probe.clone();
                } else {
                    next.push(probe.clone());
                }
                let count = next.len();
                commit_scope(&mut state, scope, next)?;
                Ok(
                    json!({"ok":true,"op":"save","name":probe.name,"version":probe.version,
                    "updated_epoch_ms":probe.updated_epoch_ms,"stored_probes":count}),
                )
            }
            Request::Delete { name } => {
                let next: Vec<_> = local
                    .iter()
                    .filter(|probe| probe.name != name)
                    .cloned()
                    .collect();
                if next.len() == local.len() {
                    return Err(format!("Probe '{name}' was not found in this scope."));
                }
                commit_scope(&mut state, scope, next)?;
                Ok(json!({"ok":true,"op":"delete","name":name,"deleted":true}))
            }
            Request::Import(bundle) => {
                let mut seen = HashSet::new();
                let mut incoming = state.scopes.clone();
                let incoming_scope = incoming.entry(scope).or_default();
                for probe in &bundle.probes {
                    probe.validate()?;
                    if !seen.insert(probe.name.clone()) {
                        return Err("Probe bundle contains duplicate names.".into());
                    }
                    incoming_scope.retain(|old| old.name != probe.name);
                    incoming_scope.push(probe.clone());
                }
                for probe in &bundle.probes {
                    resolve(
                        &incoming,
                        Some(scope),
                        std::slice::from_ref(&probe.name),
                        None,
                    )?;
                }
                let mut next = local.to_vec();
                let mut imported = Vec::new();
                let mut skipped = 0;
                for mut probe in bundle.probes {
                    if local.iter().any(|old| old.name == probe.name) {
                        skipped += 1;
                    } else {
                        probe.updated_epoch_ms = now_epoch_ms();
                        imported.push(ProbeVersion {
                            name: probe.name.clone(),
                            version: probe.version,
                        });
                        next.push(probe);
                    }
                }
                if !imported.is_empty() {
                    commit_scope(&mut state, scope, next)?;
                }
                Ok(json!({"ok":true,"imported":imported.len(),"skipped":skipped,"probes":imported}))
            }
        }
    }
}

fn commit_scope(state: &mut State, scope: Scope, next: Vec<ProbePreset>) -> Result<(), String> {
    if next.len() > MAX_PROBES_PER_SCOPE {
        return Err("Probe scope is full (32 presets). Delete an unused preset first.".into());
    }
    let mut registry = state.scopes.clone();
    if next.is_empty() {
        registry.remove(&scope);
    } else {
        registry.insert(scope, next);
    }
    if registry.len() > MAX_SCOPES {
        return Err("Probe registry is full (48 scopes).".into());
    }
    for (&other, probes) in &registry {
        if other == scope || (other.0 == scope.0 && scope.1.is_none()) {
            for probe in probes {
                resolve(
                    &registry,
                    Some(other),
                    std::slice::from_ref(&probe.name),
                    None,
                )?;
            }
        }
    }
    save_persisted(state.persist_path.as_deref(), &registry)?;
    state.scopes = registry;
    Ok(())
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ExecutionStatus {
    Ok,
    Failed,
    Aborted,
    NotExecuted,
}

impl ProbeStore {
    pub(super) fn record_execution(
        &self,
        scope: Scope,
        probe_chain: &[ProbeVersion],
        run_id: &str,
        duration_ms: u64,
        status: ExecutionStatus,
        error: Option<&str>,
    ) {
        if probe_chain.is_empty() {
            return;
        }
        let mut error = json!(error.map(|text| text.chars().take(256).collect::<String>()));
        ZeusPageExperiment::redact_sensitive_json(&mut error);
        let entry = json!({"layer":"probes","sub_kind":"execution","epoch_ms":now_epoch_ms(),
            "probe_chain":probe_chain,"run_id":run_id,"duration_ms":duration_ms,"status":status,"error":error});
        if let Ok(mut state) = self.0.lock() {
            if !state.history.contains_key(&scope) {
                if state.history_order.len() == MAX_SCOPES {
                    if let Some(old) = state.history_order.pop_front() {
                        state.history.remove(&old);
                    }
                }
                state.history_order.push_back(scope);
            }
            let history = state.history.entry(scope).or_default();
            if history.len() == MAX_HISTORY {
                history.pop_front();
            }
            history.push_back(entry.clone());
        }
        if let Ok(db) = super::research_db() {
            let _ = db.append_event(
                &super::runs_store::research_scope_key(scope),
                Some(run_id),
                &entry,
            );
        }
    }
}

pub(crate) struct Execution<'a> {
    store: &'a ProbeStore,
    runs: &'a super::runs_store::RunsStore,
    scope: Scope,
    chain: &'a [ProbeVersion],
    started: Instant,
    settled: bool,
}

impl<'a> Execution<'a> {
    pub(crate) fn new(
        work: &'a super::WorkProductState,
        scope: Scope,
        chain: &'a [ProbeVersion],
    ) -> Self {
        Self {
            store: &work.developer_probes,
            runs: &work.developer_runs,
            scope,
            chain,
            started: Instant::now(),
            settled: false,
        }
    }

    pub(super) fn finish(
        &mut self,
        run_id: Option<&str>,
        status: ExecutionStatus,
        error: Option<&str>,
    ) {
        self.settled = true;
        if !self.chain.is_empty() {
            let fallback;
            let run_id = match run_id {
                Some(run_id) => run_id,
                None => {
                    fallback = self.runs.reserve_id();
                    &fallback
                }
            };
            self.store.record_execution(
                self.scope,
                self.chain,
                run_id,
                self.started.elapsed().as_millis() as u64,
                status,
                error,
            );
        }
    }

    pub(super) fn page_reply(
        &mut self,
        work: &super::WorkProductState,
        tab: zephium_core::ids::ItemId,
        payload: Value,
    ) -> Result<String, String> {
        let reply = super::record_page_experiment(work, self.scope, tab, payload);
        self.finish_payload(&reply);
        super::diagnostic_reply(&reply)
    }

    pub(super) fn finish_reply(&mut self, reply: &str) {
        if self.chain.is_empty() {
            self.settled = true;
            return;
        }
        if let Ok(payload) = serde_json::from_str::<Value>(reply) {
            if payload["run_id"].is_string() {
                self.finish_payload(&payload);
                return;
            }
        }
        self.finish(
            None,
            ExecutionStatus::Aborted,
            Some("Experiment did not return a verified sample."),
        );
    }

    pub(super) fn finish_payload(&mut self, payload: &Value) {
        let ok = payload["runner_ok"]
            .as_bool()
            .unwrap_or(payload["ok"] == true);
        let (status, error) = if ok {
            (ExecutionStatus::Ok, None)
        } else {
            (
                ExecutionStatus::Failed,
                Some("Experiment runner reported failure."),
            )
        };
        self.finish(payload["run_id"].as_str(), status, error);
    }
}

impl Drop for Execution<'_> {
    fn drop(&mut self) {
        if !self.settled {
            self.finish(
                None,
                ExecutionStatus::Aborted,
                Some("Experiment execution was interrupted."),
            );
        }
    }
}

pub(super) fn steps_schema() -> Value {
    json!({
        "type": "array",
        "minItems": 1,
        "maxItems": MAX_SCENARIO_STEPS,
        "description": "Optional sequential scenario actions: navigate, reload, click, wait, wait_for_selector, eval_js.",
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
        return Err("Invalid steps: expected an array of step objects.".to_owned());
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
        if revoked.load(std::sync::atomic::Ordering::Acquire)
            || target.query(shell).await != Some(scope)
        {
            return Err((
                index,
                results,
                "Scenario tab scope or permission changed.".into(),
            ));
        }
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
                    None,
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
    fn is_read_only_classifies_probe_requests() {
        for (args, expected) in [
            (json!({"op":"list"}), true),
            (json!({"op":"get","name":"probe"}), true),
            (json!({"op":"history"}), true),
            (
                json!({"op":"save","name":"probe","metric_script":"1"}),
                false,
            ),
            (json!({"op":"delete","name":"probe"}), false),
            (json!({"op":"export"}), false),
            (
                json!({"op":"import","bundle_json":{"schema_version":1,"probes":[]}}),
                false,
            ),
        ] {
            assert_eq!(parse(&args).unwrap().is_read_only(), expected, "{args}");
        }
    }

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
        let map = args.as_object_mut().unwrap();
        let used = Selection::take(map)
            .unwrap()
            .expand(&store, Some(s1), map)
            .unwrap();
        assert_eq!(used[0].name, "yt_ump_probe");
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

    fn execute(store: &ProbeStore, scope: Scope, args: Value) -> Result<Value, String> {
        store.execute(scope, parse(&args)?)
    }

    #[test]
    fn zeus_model_probe_versions_and_legacy_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("qa-probes.json");
        let profile = ProfileId::from(78);
        let scope = (profile, None);
        std::fs::write(
            &path,
            json!({"version":1,"scopes":[{"profile":profile,"probes":[
                {"name":"legacy","metric_script":"({ ready: 1 })"}
            ]}]})
            .to_string(),
        )
        .unwrap();
        let store = ProbeStore::with_persistence_path(Some(path.clone()));
        let legacy = execute(&store, scope, json!({"op":"get","name":"legacy"})).unwrap();
        assert_eq!(legacy["probe"]["version"], 1);
        assert_eq!(legacy["probe"]["updated_epoch_ms"], 0);
        assert_eq!(legacy["probe"]["compose"], json!([]));
        let saved = execute(
            &store,
            scope,
            json!({"op":"save","name":"legacy","script":"1+1"}),
        )
        .unwrap();
        assert_eq!(saved["version"], 2);
        let store = ProbeStore::with_persistence_path(Some(path));
        let saved = execute(
            &store,
            scope,
            json!({"op":"save","name":"legacy","script":"1+2"}),
        )
        .unwrap();
        assert_eq!(saved["version"], 3);
    }

    #[test]
    fn zeus_model_probe_composition_merges_and_rejects_cycles() {
        let store = ProbeStore::default();
        let scope = (ProfileId::from(79), None);
        execute(
            &store,
            scope,
            json!({"op":"save","name":"base",
            "preload_script":"const count = 1; window.__zeusProbeContext.count = count;",
            "capture_body_url_patterns":["/shared","/base"],"block_url_patterns":["/blocked"],
            "metric_script":"({ value: 1 })","default_params":{"width":1,"label":"base"},
            "steps":[{"action":"wait","ms":100}]}),
        )
        .unwrap();
        execute(&store, scope, json!({"op":"save","name":"child","compose":["base"],
            "preload_script":"const count = window.__zeusProbeContext.count + 1;",
            "capture_body_url_patterns":["/shared","/child"],"block_url_patterns":["/blocked","/other"],
            "metric_script":"({ value: 2 })","default_params":{"width":2},
            "steps":[{"action":"wait","ms":200}]})).unwrap();
        assert!(execute(
            &store,
            scope,
            json!({"op":"save","name":"base","compose":["child"]})
        )
        .is_err());
        assert!(execute(
            &store,
            scope,
            json!({"op":"save","name":"self","compose":["self"]})
        )
        .is_err());
        let resolved = store
            .resolve_composed(
                scope,
                &["child".into(), "base".into()],
                Some(&json!({"width":3})),
            )
            .unwrap();
        assert_eq!(
            json!(resolved.resolved_chain),
            json!([{"name":"base","version":1},{"name":"child","version":1}])
        );
        assert_eq!(
            resolved.fields["capture_body_url_patterns"],
            json!(["/shared", "/base", "/child"])
        );
        assert_eq!(
            resolved.fields["block_url_patterns"],
            json!(["/blocked", "/other"])
        );
        assert_eq!(
            resolved.fields["steps"],
            json!([{"action":"wait","ms":100},{"action":"wait","ms":200}])
        );
        assert_eq!(resolved.fields["metric_script"], "({ value: 2 })");
        let preload = resolved.fields["preload_script"].as_str().unwrap();
        assert!(preload.starts_with(PREAMBLE_START));
        assert!(preload.contains(r#"{\"label\":\"base\",\"width\":3}"#));
        assert_eq!(preload.matches("(() => {\nconst count").count(), 2);
        assert!(store
            .resolve_composed(scope, &["child".into()], Some(&json!({"password":"bad"})))
            .is_err());
        // Resolve refuses cycles even if invalid storage reaches it.
        let mut registry = store.0.lock().unwrap().scopes.clone();
        registry.get_mut(&scope).unwrap()[0]
            .compose
            .push("child".into());
        assert!(resolve(&registry, Some(scope), &["child".into()], None).is_err());
    }

    #[test]
    fn zeus_model_probe_execution_history_and_filtered_sql() {
        let store = ProbeStore::default();
        let scope = (ProfileId::from(80), None);
        let probe = |name: &str| ProbeVersion {
            name: name.into(),
            version: 1,
        };
        for index in 0..130 {
            let chain = [probe(if index % 2 == 0 { "base" } else { "other" })];
            store.record_execution(
                scope,
                &chain,
                &format!("probe-test-{index}"),
                index,
                ExecutionStatus::Ok,
                None,
            );
        }
        let history = execute(&store, scope, json!({"op":"history","limit":128})).unwrap();
        assert_eq!(history["count"], 128);
        assert_eq!(history["entries"][127]["duration_ms"], 2);
        let filtered = execute(
            &store,
            scope,
            json!({"op":"history","name":"base","limit":2}),
        )
        .unwrap();
        assert_eq!(filtered["entries"][0]["run_id"], "probe-test-128");
        assert_eq!(filtered["entries"][1]["run_id"], "probe-test-126");
        assert_eq!(
            execute(&store, (ProfileId::from(81), None), json!({"op":"history"})).unwrap()["count"],
            0
        );
        let db = super::super::research_db().unwrap();
        let rows = db
            .query_sql(
                &super::super::runs_store::research_scope_key(scope),
                "SELECT run_id FROM v_events WHERE layer = 'probes' ORDER BY id DESC LIMIT 1",
                5,
                0,
            )
            .unwrap();
        assert!(rows.to_string().contains("probe-test-129"));
    }

    #[test]
    fn zeus_model_probe_export_import_validates_transactionally() {
        let store = ProbeStore::default();
        let from = (ProfileId::from(82), None);
        let to = (ProfileId::from(83), None);
        execute(
            &store,
            from,
            json!({"op":"save","name":"base","script":"1"}),
        )
        .unwrap();
        execute(
            &store,
            from,
            json!({"op":"save","name":"child","compose":["base"]}),
        )
        .unwrap();
        let bundle = execute(&store, from, json!({"op":"export","names":["child"]})).unwrap();
        assert_eq!(bundle["schema_version"], 1);
        assert_eq!(bundle["probes"].as_array().unwrap().len(), 2);
        let mut invalid = bundle.clone();
        invalid["probes"][1]["preload_script"] = json!("document.cookie");
        assert!(execute(&store, to, json!({"op":"import","bundle_json":invalid})).is_err());
        assert_eq!(store.count(to), 0);
        let imported = execute(
            &store,
            to,
            json!({"op":"import","bundle_json":bundle.to_string()}),
        )
        .unwrap();
        assert_eq!(imported["imported"], 2);
        let skipped = execute(&store, to, json!({"op":"import","bundle_json":bundle})).unwrap();
        assert_eq!(skipped["skipped"], 2);
        assert!(store.resolve_composed(to, &["child".into()], None).is_ok());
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
        assert!(reloaded
            .resolve_composed(scope, &["persisted_probe".into()], None)
            .is_ok());
        let _ = std::fs::remove_file(&path);
    }
}
