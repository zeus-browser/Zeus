use super::{
    apply_visibility_confounded, jobs::Owner, live_tools_allowed, receive_shell, witness,
    BrowseTarget, WorkProductState, TAB_ID_DESCRIPTION,
};
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use tokio::sync::{oneshot, Notify};
use zephium_app::{work_runtime::WorkAttemptProbe, Handle, ZeusSelectedBrowseScope};
use zephium_core::{ids::ProfileId, work::model::WorkModelTool};
use zephium_engine::{
    WebviewEngine, ZeusBlockerOverride, ZeusNativeDocumentWitness, ZeusPageExperiment,
};

use super::probes::{self, ExecutionStatus, ProbeVersion};
use super::runs_store::{epoch_ms, Kind, RunFilters, RunsStore, TrialMetadata};

pub(super) const NAME: &str = "zeus_ab_experiment";
const MAX_ARMS: usize = 16;
const MAX_TRIALS_PER_ARM: u64 = 30;
const MAX_TOTAL_TRIALS: usize = 120;
const MAX_SWEEP_DIMENSIONS: usize = 4;
const MAX_CONSECUTIVE_FAILURES: u64 = 10;
const OPS: &[&str] = &["start", "status", "pause", "resume", "stop", "list"];
const ORDERS: &[&str] = &["interleaved", "sequential", "randomized"];
const MAX_EXPERIMENTS: usize = 6;
const MAX_BLOCKER_OVERRIDE_MS: u64 = 120_000;
const RESTORE_TIMEOUT: Duration = Duration::from_secs(4);
const SCOPE_CHANGED: &str = "The experiment tab or document changed.";
const UNAVAILABLE: &str = "The experiment is unavailable or outside the current scope.";
const ARM_OVERRIDES: &[&str] = &[
    "ignore_cache",
    "preload_script",
    "block_url_patterns",
    "clear_cache",
    "disable_cache",
    "capture_body_url_patterns",
    "transition_mode",
    "transition_script",
];
const PLAN_SCRIPTS: &[&str] = &[
    "script",
    "metric_script",
    "stop_condition_script",
    "target_ok_script",
];

pub(super) fn capabilities() -> Value {
    json!({
        "ops": OPS, "orders": ORDERS, "seed": "Optional u64. Defaults to start epoch in milliseconds.",
        "sweep_params": {"max_dimensions": MAX_SWEEP_DIMENSIONS, "max_combinations": MAX_ARMS},
        "limits": {"arms": [1, MAX_ARMS], "trials_per_arm": [1, MAX_TRIALS_PER_ARM],
            "total_trials": MAX_TOTAL_TRIALS, "steps": [1, probes::MAX_SCENARIO_STEPS],
            "stop_after_consecutive_failures": [1, MAX_CONSECUTIVE_FAILURES]}
    })
}

pub(super) fn definition() -> WorkModelTool {
    let arms = json!({"type":"array","maxItems":MAX_ARMS,"description":"One or more explicit arms for start, or omit/leave empty with sweep_params. The first arm is the baseline. Names must be unique.",
    "items":{"type":"object","required":["name"],"additionalProperties":false,"properties":{
        "name":{"type":"string","minLength":1,"maxLength":48},
        "raw_mode":{"type":"boolean","default":false},
        "disable_network_blocking":{"type":"boolean","default":false},
        "disable_scriptlets":{"type":"boolean","default":false},
        "disabled_scriptlets":{"type":"array","maxItems":16,"items":{"type":"string","minLength":1,"maxLength":64,"pattern":"^[A-Za-z0-9_-]+$"}},
        "disable_cosmetics":{"type":"boolean","default":false},
        "bypass_hosts":{"type":"array","maxItems":16,"items":{"type":"string","minLength":1,"maxLength":253}},
        "block_url_patterns":{"type":"array","maxItems":32,"items":{"type":"string","minLength":1,"maxLength":256}},
        "preload_script":{"type":"string","maxLength":16384},
        "clear_cache":{"type":"boolean"},
        "disable_cache":{"type":"boolean"},
        "capture_body_url_patterns":{"type":"array","maxItems":8,"items":{"type":"string","minLength":1,"maxLength":256}},
        "transition_mode":{"type":"string","enum":["reload","spa_navigate"],"description":"Override the plan mode. reload discards an inherited transition_script."},
        "transition_script":{"type":"string","minLength":1,"maxLength":8192,"description":"Override the plan script. Required after inheritance for spa_navigate only."},
        "probe_name":{"type":"string","minLength":1,"maxLength":48,"pattern":"^[a-z0-9][a-z0-9_-]{0,47}$","description":"Optional saved zeus_probes preset name for this arm."},
        "probe_names":probes::names_schema(probes::MAX_COMPOSE),
        "probe_params":probes::params_schema(),
        "steps":super::probes::steps_schema(),
        "ignore_cache":{"type":"boolean","default":false}
    }}});
    WorkModelTool {
        name: NAME.into(),
        description: "Run interleaved, sequential or seeded randomized reload or same-document SPA trials on one ordinary Zeus QA tab. Start returns an experiment ID immediately. Poll status for live statistics, pause between trials, resume, stop, or list archived runs. Status returns lightweight trial IDs. Use zeus_data get_run with a trial ID for full observation details. runner_ok measures execution and restoration. target_ok measures the configured boolean script. Requires Developer full permission and browser control. Keep the Work run open while its experiment is active.".into(),
        schema: super::capture_limit_schema(json!({
            "type":"object","required":["op"],"additionalProperties":false,
            "properties":{
                "op":{"type":"string","enum":OPS},
                "tab_id":{"type":"string","minLength":26,"maxLength":26,"description":TAB_ID_DESCRIPTION},
                "arms":arms,
                "sweep_params":{"type":"object","minProperties":1,"maxProperties":MAX_SWEEP_DIMENSIONS,
                    "additionalProperties":{"type":"array","minItems":1,"maxItems":MAX_ARMS,
                        "items":{"type":["null","boolean","number","string"]}},
                    "description":"Cartesian probe parameters for start. The product must fit within 16 arms."},
                "order":{"type":"string","enum":ORDERS},
                "seed":{"type":"integer","minimum":0},
                "stop_after_consecutive_failures":{"type":"integer","minimum":1,"maximum":MAX_CONSECUTIVE_FAILURES},
                "offset":{"type":"integer","minimum":0,"description":"Archive offset for list."},
                "limit":{"type":"integer","minimum":1,"maximum":200,"default":50,"description":"Archive page size for list."},
                "probe_name":{"type":"string","minLength":1,"maxLength":48,"pattern":"^[a-z0-9][a-z0-9_-]{0,47}$","description":"Optional saved zeus_probes preset name shared by all arms."},
                "probe_names":probes::names_schema(probes::MAX_COMPOSE),
                "probe_params":probes::params_schema(),
                "script":{"type":"string","maxLength":16384},
                "preload_script":{"type":"string","maxLength":16384},
                "block_url_patterns":{"type":"array","maxItems":32,"items":{"type":"string","minLength":1,"maxLength":256}},
                "ignore_cache":{"type":"boolean"},
                "steps":super::probes::steps_schema(),
                "clear_cache":{"type":"boolean","default":false,"description":"Default for all arms."},
                "disable_cache":{"type":"boolean","default":false,"description":"Default for all arms."},
                "capture_body_url_patterns":{"type":"array","maxItems":8,"items":{"type":"string","minLength":1,"maxLength":256},"description":"Default for all arms. An empty array on an arm disables capture for that arm."},
                "transition_mode":{"type":"string","enum":["reload","spa_navigate"],"default":"reload","description":"Default transition mode for all arms."},
                "transition_script":{"type":"string","minLength":1,"maxLength":8192,"description":"Required for a spa_navigate plan and inherited by its SPA arms. Omit for a reload plan. Guarded script up to 8192 bytes."},
                "metric_script":{"type":"string","maxLength":16384,"description":"Shared diagnostic metrics script evaluated at sample time."},
                "stop_condition_script":{"type":"string","maxLength":8192,"description":"Shared diagnostic script. A truthy result ends the trial early."},
                "target_ok_script":{"type":"string","maxLength":8192,"description":"Shared diagnostic script. Return a boolean for target success at sample time."},
                "trials_per_arm":{"type":"integer","minimum":1,"maximum":MAX_TRIALS_PER_ARM,"default":3},
                "observe_ms":{"type":"integer","minimum":1500,"maximum":super::ZEUS_MAX_OBSERVE_MS,"default":6000},
                "ensure_visible":{"type":"boolean","default":false,"description":"Select the target tab before each trial and report observed visibility confounds."},
                "interleave":{"type":"boolean","description":"Legacy order selector when order is omitted."},
                "experiment_id":{"type":"string","pattern":"^[0-9A-Fa-f]{32}$","description":"Required for status, pause, resume and stop."},
                "include_raw_trials":{"type":"boolean","default":false,"description":"Status only."}
            }
        })),
        strict: false,
    }
}

pub(super) enum Request {
    Start(Plan),
    Status {
        id: String,
        include_raw_trials: bool,
    },
    Stop {
        id: String,
    },
    Pause {
        id: String,
    },
    Resume {
        id: String,
    },
    List {
        offset: usize,
        limit: usize,
    },
}

pub(super) struct Plan {
    arms: Vec<Arm>,
    trials_per_arm: usize,
    observe_ms: u64,
    ensure_visible: bool,
    order: Order,
    seed: Option<u64>,
    sweep_params: Value,
    stop_after_consecutive_failures: Option<usize>,
}

struct Arm {
    name: String,
    blocker: ZeusBlockerOverride,
    reload: ZeusPageExperiment,
    steps: Vec<probes::ScenarioStep>,
    probe_chain: Vec<ProbeVersion>,
    probe_params: Value,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Order {
    Interleaved,
    Sequential,
    Randomized,
}

fn expand_sweep(plan: &mut Map<String, Value>) -> Result<(), String> {
    let Some(sweep) = plan.get("sweep_params") else {
        return Ok(());
    };
    if plan
        .get("arms")
        .is_some_and(|arms| !arms.as_array().is_some_and(Vec::is_empty))
    {
        return Err("Provide either explicit arms or sweep_params, not both.".into());
    }
    let dimensions = probes::params(sweep)?;
    if !(1..=MAX_SWEEP_DIMENSIONS).contains(&dimensions.len()) {
        return Err("sweep_params requires one to four dimensions.".into());
    }
    let mut combinations = vec![Map::new()];
    for (key, raw) in dimensions.iter().collect::<BTreeMap<_, _>>() {
        let values = raw
            .as_array()
            .filter(|values| {
                !values.is_empty()
                    && values
                        .iter()
                        .all(|value| !value.is_array() && !value.is_object())
            })
            .ok_or(
                "Each sweep_params dimension requires a non-empty array of JSON scalar values.",
            )?;
        if values.len() > MAX_ARMS / combinations.len() {
            return Err("sweep_params exceeds the 16-arm Cartesian limit.".into());
        }
        combinations = combinations
            .iter()
            .flat_map(|combination| {
                values.iter().map(|value| {
                    let mut next = combination.clone();
                    next.insert(key.clone(), value.clone());
                    next
                })
            })
            .collect();
    }
    let labels: Vec<_> = combinations
        .iter()
        .map(|combination| {
            combination
                .iter()
                .collect::<BTreeMap<_, _>>()
                .into_iter()
                .map(|(key, value)| {
                    let label = value.as_str().filter(|s| {
                        !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || "-_.".contains(c))
                    });
                    match label {
                        Some(label) => format!("{key}={label}"),
                        None => format!("{key}={value}"),
                    }
                })
                .collect::<Vec<_>>()
                .join(",")
        })
        .collect();
    let use_labels = labels
        .iter()
        .all(|label| !label.chars().any(char::is_control) && label.chars().count() <= 48)
        && labels.iter().collect::<HashSet<_>>().len() == labels.len();
    let arms = combinations
        .into_iter()
        .zip(labels)
        .enumerate()
        .map(|(i, (params, label))| {
            let name = if use_labels {
                label
            } else {
                format!("sweep {}", i + 1)
            };
            json!({"name":name,"probe_params":params})
        })
        .collect::<Vec<_>>();
    plan.insert("arms".into(), json!(arms));
    Ok(())
}

pub(super) fn prepare_probes(
    store: &probes::ProbeStore,
    scope: Option<probes::Scope>,
    plan: &mut serde_json::Map<String, Value>,
) -> Result<Vec<(Vec<ProbeVersion>, Value)>, String> {
    expand_sweep(plan)?;
    let sweep = plan.contains_key("sweep_params");
    let shared = probes::Selection::take(plan)?;
    let defaults: Vec<_> = ARM_OVERRIDES
        .iter()
        .copied()
        .chain(["steps"])
        .filter_map(|key| plan.get(key).map(|value| (key.to_owned(), value.clone())))
        .collect();
    let arms = plan
        .get_mut("arms")
        .and_then(Value::as_array_mut)
        .filter(|arms| (1..=MAX_ARMS).contains(&arms.len()))
        .ok_or("A/B experiment requires one to sixteen arms.")?;
    let selections = arms
        .iter_mut()
        .map(|arm| {
            let arm = arm
                .as_object_mut()
                .ok_or("Each A/B arm must be an object.")?;
            if PLAN_SCRIPTS.iter().any(|key| arm.contains_key(*key)) {
                return Err("Use plan-level scripts or a named probe for an A/B arm.".into());
            }
            let selection = shared.combine(probes::Selection::take(arm)?)?;
            for (key, value) in &defaults {
                if key == "transition_script"
                    && arm.get("transition_mode").and_then(Value::as_str) == Some("reload")
                {
                    continue;
                }
                arm.entry(key.clone()).or_insert_with(|| value.clone());
            }
            Ok::<_, String>((selection, arm))
        })
        .collect::<Result<Vec<_>, _>>()?;
    store.expand_arms(scope, selections, sweep)
}

pub(super) fn parse(args: &Value) -> Option<Request> {
    parse_prepared(args, Vec::new())
}

pub(super) fn parse_prepared(
    args: &Value,
    prepared_arms: Vec<(Vec<ProbeVersion>, Value)>,
) -> Option<Request> {
    let fields = args.as_object()?;
    let keys = |allowed: &[&str]| {
        fields
            .keys()
            .all(|key| key == "op" || allowed.contains(&key.as_str()))
    };
    let id = || {
        let id = args["experiment_id"].as_str()?;
        (id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| id.to_ascii_lowercase())
    };
    match args["op"].as_str()? {
        "start" => {
            let mut allowed = vec![
                "arms",
                "trials_per_arm",
                "observe_ms",
                "ensure_visible",
                "interleave",
                "order",
                "seed",
                "sweep_params",
                "stop_after_consecutive_failures",
                "steps",
            ];
            allowed.extend_from_slice(ARM_OVERRIDES);
            allowed.extend_from_slice(PLAN_SCRIPTS);
            allowed.extend(zephium_engine::ZeusBodyCaptureLimits::PROPERTIES.map(|(key, ..)| key));
            if !keys(&allowed) {
                return None;
            }
            let plan_steps = match args.get("steps") {
                None | Some(Value::Null) => Vec::new(),
                Some(raw) => super::probes::parse_steps_value(raw).ok()?,
            };
            let arms = args["arms"].as_array()?;
            if !(1..=MAX_ARMS).contains(&arms.len())
                || (args.get("sweep_params").is_some() && prepared_arms.is_empty())
            {
                return None;
            }
            let trials_per_arm =
                bounded_number(args, "trials_per_arm", 3, 1..=MAX_TRIALS_PER_ARM)? as usize;
            if arms.len() * trials_per_arm > MAX_TOTAL_TRIALS {
                return None;
            }
            let interleave = optional_bool(args, "interleave", true)?;
            let order = match args.get("order") {
                None if interleave => Order::Interleaved,
                None => Order::Sequential,
                Some(value) => match value.as_str()? {
                    "interleaved" => Order::Interleaved,
                    "sequential" => Order::Sequential,
                    "randomized" => Order::Randomized,
                    _ => return None,
                },
            };
            let seed = if args.get("seed").is_some() {
                Some(args["seed"].as_u64()?)
            } else {
                None
            };
            let stop_after_consecutive_failures =
                if args.get("stop_after_consecutive_failures").is_some() {
                    Some(bounded_number(
                        args,
                        "stop_after_consecutive_failures",
                        1,
                        1..=MAX_CONSECUTIVE_FAILURES,
                    )? as usize)
                } else {
                    None
                };
            let observe_ms =
                bounded_number(args, "observe_ms", 6000, 1500..=super::ZEUS_MAX_OBSERVE_MS)?;
            let mut defaults = json!({"mode":"reload_benchmark","observe_ms":observe_ms});
            for key in ARM_OVERRIDES
                .iter()
                .chain(PLAN_SCRIPTS)
                .copied()
                .chain(zephium_engine::ZeusBodyCaptureLimits::PROPERTIES.map(|(key, ..)| key))
            {
                if let Some(value) = args.get(key) {
                    defaults[key] = value.clone();
                }
            }
            ZeusPageExperiment::parse(&defaults)?;
            if !prepared_arms.is_empty() && prepared_arms.len() != arms.len() {
                return None;
            }
            let mut prepared_arms = prepared_arms.into_iter();
            let arms = arms
                .iter()
                .map(|arm| {
                    parse_arm(
                        arm,
                        defaults.clone(),
                        &plan_steps,
                        prepared_arms
                            .next()
                            .unwrap_or_else(|| (Vec::new(), json!({}))),
                    )
                })
                .collect::<Option<Vec<_>>>()?;
            if arms
                .iter()
                .map(|arm| &arm.name)
                .collect::<HashSet<_>>()
                .len()
                != arms.len()
            {
                return None;
            }
            Some(Request::Start(Plan {
                arms,
                trials_per_arm,
                observe_ms,
                ensure_visible: optional_bool(args, "ensure_visible", false)?,
                order,
                seed,
                sweep_params: args["sweep_params"].clone(),
                stop_after_consecutive_failures,
            }))
        }
        "status" if keys(&["experiment_id", "include_raw_trials"]) => Some(Request::Status {
            id: id()?,
            include_raw_trials: optional_bool(args, "include_raw_trials", false)?,
        }),
        "stop" if keys(&["experiment_id"]) => Some(Request::Stop { id: id()? }),
        "pause" if keys(&["experiment_id"]) => Some(Request::Pause { id: id()? }),
        "resume" if keys(&["experiment_id"]) => Some(Request::Resume { id: id()? }),
        "list" if keys(&["offset", "limit"]) => Some(Request::List {
            offset: bounded_number(args, "offset", 0, 0..=i64::MAX as u64)? as usize,
            limit: bounded_number(args, "limit", 50, 1..=200)? as usize,
        }),
        _ => None,
    }
}

fn optional_bool(value: &Value, key: &str, default: bool) -> Option<bool> {
    value.get(key).map_or(Some(default), Value::as_bool)
}

fn bounded_number(
    value: &Value,
    key: &str,
    default: u64,
    range: std::ops::RangeInclusive<u64>,
) -> Option<u64> {
    let number = value.get(key).map_or(Some(default), Value::as_u64)?;
    range.contains(&number).then_some(number)
}

fn parse_arm(
    value: &Value,
    mut reload: Value,
    plan_steps: &[super::probes::ScenarioStep],
    (probe_chain, probe_params): (Vec<ProbeVersion>, Value),
) -> Option<Arm> {
    let fields = value.as_object()?;
    if value["transition_mode"] == "reload" {
        reload.as_object_mut()?.remove("transition_script");
    }
    let mut arm_steps = plan_steps.to_vec();
    let mut blocker = json!({"op":"blocker_override"});
    for (key, value) in fields {
        match key.as_str() {
            "name" => {}
            "steps" => {
                arm_steps = if value.is_null() {
                    Vec::new()
                } else {
                    super::probes::parse_steps_value(value).ok()?
                };
            }
            "ignore_cache"
            | "block_url_patterns"
            | "preload_script"
            | "clear_cache"
            | "disable_cache"
            | "capture_body_url_patterns"
            | "transition_mode"
            | "transition_script" => reload[key] = value.clone(),
            key if PLAN_SCRIPTS.contains(&key) && !probe_chain.is_empty() => {
                reload
                    .as_object_mut()?
                    .entry(key)
                    .or_insert_with(|| value.clone());
            }
            "raw_mode"
            | "disable_network_blocking"
            | "disable_scriptlets"
            | "disabled_scriptlets"
            | "disable_cosmetics"
            | "bypass_hosts" => blocker[key] = value.clone(),
            _ => return None,
        }
    }
    let name = value["name"].as_str()?;
    if name.trim().is_empty() || name.chars().count() > 48 || name.chars().any(char::is_control) {
        return None;
    }
    let super::NativeControl::BlockerOverride {
        raw_mode,
        disable_network_blocking,
        disable_scriptlets,
        disabled_scriptlets,
        disable_cosmetics,
        bypass_hosts,
        ..
    } = serde_json::from_value(blocker).ok()?
    else {
        return None;
    };
    if disabled_scriptlets.len() > 16
        || bypass_hosts.len() > 16
        || disabled_scriptlets.iter().any(|name| {
            name.is_empty()
                || name.len() > 64
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        })
        || bypass_hosts.iter().any(|host| {
            host.is_empty()
                || host.len() > 253
                || host
                    .chars()
                    .any(|c| c.is_whitespace() || c.is_control() || "/\\@?#%".contains(c))
        })
    {
        return None;
    }
    Some(Arm {
        name: name.to_owned(),
        blocker: ZeusBlockerOverride {
            raw_mode,
            disable_network_blocking,
            disable_scriptlets,
            disabled_scriptlets,
            disable_cosmetics,
            bypass_hosts,
        },
        // Uses the native developer_script_allowed and URL pattern validation.
        reload: ZeusPageExperiment::parse(&reload)?,
        steps: arm_steps,
        probe_chain,
        probe_params,
    })
}

fn schedule(arms: usize, trials: usize, order: Order, mut seed: u64) -> Vec<(usize, usize)> {
    let mut scheduled: Vec<_> = (0..arms * trials)
        .map(|index| {
            if order == Order::Sequential {
                (index / trials, index % trials + 1)
            } else {
                (index % arms, index / arms + 1)
            }
        })
        .collect();
    if order == Order::Randomized {
        for index in (1..scheduled.len()).rev() {
            // SplitMix64 with fixed-width wrapping arithmetic for reproducibility.
            seed = seed.wrapping_add(0x9e3779b97f4a7c15);
            let mut value = seed;
            value = (value ^ (value >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
            value = (value ^ (value >> 27)).wrapping_mul(0x94d049bb133111eb);
            value ^= value >> 31;
            scheduled.swap(index, (value % (index as u64 + 1)) as usize);
        }
    }
    scheduled
}

#[derive(Serialize)]
struct TrialOutcome {
    arm: String,
    trial_index: usize,
    ok: bool,
    runner_ok: bool,
    target_ok: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    trial_run_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    nav_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    navigation_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    page_session_id: Option<String>,
    #[serde(skip_serializing_if = "Value::is_null")]
    spa_transitions: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    failure_stage: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    failure_reason: Option<String>,
    #[serde(skip_serializing_if = "Value::is_null")]
    observer_diagnostics: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    visibility_confounded: Option<bool>,
    epoch_ms: u64,
    nav_to_playing_ms: Option<f64>,
    spa_transition_to_playing_ms: Option<f64>,
    ttfb_ms: Option<f64>,
    dom_content_loaded_ms: Option<f64>,
    player_api_max_ms: Option<f64>,
    ad_showing_seen: Option<bool>,
    network_failure_count: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    captured_body_ids: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    captured_bodies: Vec<Value>,
    #[serde(skip_serializing_if = "Value::is_null")]
    custom_metrics: Value,
    #[serde(skip_serializing_if = "Value::is_null")]
    script_errors: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    stop_condition_matched_ms: Option<u64>,
    adblock_blocked_count: usize,
    adblock_bypassed_count: usize,
    error: Option<&'static str>,
}

impl TrialOutcome {
    fn new(arm: &str, trial_index: usize, result: Result<&Value, &'static str>) -> Self {
        let (sample, error) = match result {
            Ok(value) if value["runner_ok"].as_bool().unwrap_or(value["ok"] == true) => {
                (value, None)
            }
            Ok(value) => (value, Some("The native benchmark did not yield a sample.")),
            Err(error) => (&Value::Null, Some(error)),
        };
        let time_origin = sample["clock_origin_epoch_ms"].as_u64();
        let time_end = sample["epoch_ms"].as_u64();
        let adblock_count = |decision: &str, applied: bool| {
            sample["adblock_decisions"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|row| {
                    row["decision"] == decision
                        && (!applied || row["applied"] == true)
                        && matches!((row["epoch_ms"].as_u64(), time_origin, time_end),
                       (Some(time), Some(start), Some(end)) if (start..=end).contains(&time))
                })
                .count()
        };
        Self {
            arm: arm.to_owned(),
            trial_index,
            ok: error.is_none(),
            runner_ok: error.is_none(),
            target_ok: sample["target_ok"].as_bool(),
            trial_run_id: None,
            nav_id: sample["nav_id"].as_str().map(str::to_owned),
            navigation_kind: sample["navigation_kind"].as_str().map(str::to_owned),
            page_session_id: sample["page_session_id"].as_str().map(str::to_owned),
            spa_transitions: sample["spa_transitions"].clone(),
            failure_stage: sample["failure_stage"].as_str().map(str::to_owned),
            failure_reason: sample["failure_reason"].as_str().map(str::to_owned),
            observer_diagnostics: sample["observer_diagnostics"].clone(),
            visibility_confounded: sample["visibility_confounded"].as_bool(),
            epoch_ms: time_end.unwrap_or_else(epoch_ms),
            nav_to_playing_ms: sample["nav_to_playing_ms"].as_f64(),
            spa_transition_to_playing_ms: number(&sample["spa_transition_to_playing_ms"]),
            ttfb_ms: sample["ttfb_ms"].as_f64(),
            dom_content_loaded_ms: sample["dom_content_loaded_ms"].as_f64(),
            player_api_max_ms: sample["player_api_max_ms"].as_f64(),
            ad_showing_seen: sample["ad_showing_seen"].as_bool(),
            network_failure_count: sample["network_failures"].as_array().map_or(0, Vec::len),
            captured_body_ids: sample["captured_bodies"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|body| body["body_id"].as_str().map(str::to_owned))
                .collect(),
            captured_bodies: sample["captured_bodies"]
                .as_array()
                .cloned()
                .unwrap_or_default(),
            custom_metrics: sample["custom_metrics"].clone(),
            script_errors: sample["script_errors"].clone(),
            stop_condition_matched_ms: sample["stop_condition_matched_ms"].as_u64(),
            adblock_blocked_count: adblock_count("blocked", true),
            adblock_bypassed_count: adblock_count("bypassed_qa_override", false),
            error,
        }
    }
}

#[derive(Serialize)]
struct MetricStats {
    n: usize,
    missing: usize,
    min: Option<f64>,
    median: Option<f64>,
    mean: Option<f64>,
    p95: Option<f64>,
    max: Option<f64>,
    stddev: Option<f64>,
}

fn summarize(mut values: Vec<f64>, trials: usize) -> MetricStats {
    values.sort_unstable_by(f64::total_cmp);
    let n = values.len();
    let percentile = |p: f64| {
        let rank = p * n.checked_sub(1)? as f64;
        let low = rank.floor() as usize;
        let high = rank.ceil() as usize;
        let span = values[high] - values[low];
        Some(if span.is_finite() {
            values[low] + span * rank.fract()
        } else {
            values[low] * (1.0 - rank.fract()) + values[high] * rank.fract()
        })
    };
    let mean = (n > 0).then(|| {
        let sum = values.iter().sum::<f64>();
        if sum.is_finite() {
            sum / n as f64
        } else {
            values
                .iter()
                .map(|value| value / n as f64)
                .sum::<f64>()
                .clamp(values[0], values[n - 1])
        }
    });
    MetricStats {
        n,
        missing: trials - n,
        min: values.first().copied(),
        median: percentile(0.5),
        mean,
        p95: percentile(0.95),
        max: values.last().copied(),
        // Population standard deviation of the recorded trials.
        stddev: mean.map(|mean| {
            let deviation = |scale: f64| {
                (values
                    .iter()
                    .map(|value| (value / scale - mean / scale).powi(2))
                    .sum::<f64>()
                    / n as f64)
                    .sqrt()
            };
            let direct = deviation(1.0);
            if direct.is_finite() && direct != 0.0 {
                return direct;
            }
            let scale = values[0].abs().max(values[n - 1].abs());
            if scale == 0.0 {
                0.0
            } else {
                deviation(scale).min(1.0) * scale
            }
        }),
    }
}

fn delta(treatment: Option<f64>, baseline: Option<f64>) -> Option<f64> {
    let value = treatment? - baseline?;
    value.is_finite().then_some(value)
}

fn numeric_summary(stats: &MetricStats, baseline: Option<&MetricStats>) -> Value {
    let mut summary = json!(stats);
    let fields = summary
        .as_object_mut()
        .expect("metric statistics are an object");
    fields.remove("n");
    fields.insert("count".into(), json!(stats.n));
    if let Some(base) = baseline {
        summary["deltas_vs_baseline"] = json!({
            "min": delta(stats.min, base.min),
            "median": delta(stats.median, base.median),
            "mean": delta(stats.mean, base.mean),
            "p95": delta(stats.p95, base.p95),
            "max": delta(stats.max, base.max),
            "stddev": delta(stats.stddev, base.stddev)
        });
    }
    summary
}

#[derive(Clone, Copy, PartialEq)]
enum MetricType {
    Number,
    Boolean,
    Mixed,
}

fn number(value: &Value) -> Option<f64> {
    value.as_f64().filter(|value| value.is_finite())
}

fn custom_metric_types(outcomes: &[TrialOutcome]) -> BTreeMap<&str, MetricType> {
    let mut types = BTreeMap::new();
    for trial in outcomes {
        for (key, value) in trial.custom_metrics.as_object().into_iter().flatten() {
            let kind = if number(value).is_some() {
                MetricType::Number
            } else if value.is_boolean() {
                MetricType::Boolean
            } else {
                continue;
            };
            types
                .entry(key.as_str())
                .and_modify(|existing| {
                    if *existing != kind {
                        *existing = MetricType::Mixed;
                    }
                })
                .or_insert(kind);
        }
    }
    types
}

fn custom_metrics_stats(
    trials: &[&TrialOutcome],
    baseline: Option<&[&TrialOutcome]>,
    types: &BTreeMap<&str, MetricType>,
) -> Value {
    let mut metrics = serde_json::Map::new();
    for (&key, kind) in types {
        let numeric = |rows: &[&TrialOutcome]| {
            summarize(
                rows.iter()
                    .filter_map(|trial| trial.custom_metrics.get(key).and_then(number))
                    .collect(),
                rows.len(),
            )
        };
        let boolean = |rows: &[&TrialOutcome]| {
            let (mut count, mut true_count) = (0, 0);
            for value in rows
                .iter()
                .filter_map(|trial| trial.custom_metrics[key].as_bool())
            {
                count += 1;
                true_count += usize::from(value);
            }
            (
                count,
                true_count,
                (count > 0).then(|| true_count as f64 / count as f64),
            )
        };
        let summary = match kind {
            MetricType::Number => numeric_summary(&numeric(trials), baseline.map(numeric).as_ref()),
            MetricType::Boolean => {
                let (count, true_count, rate) = boolean(trials);
                let mut summary = json!({
                    "count":count,"true_count":true_count,"true_rate":rate,"missing":trials.len() - count
                });
                if let Some(base) = baseline {
                    summary["delta_true_rate"] = json!(delta(rate, boolean(base).2));
                }
                summary
            }
            // A metric whose script changes its result type has no comparable statistic.
            MetricType::Mixed => continue,
        };
        metrics.insert(key.to_owned(), summary);
    }
    Value::Object(metrics)
}

#[derive(Serialize)]
struct ArmStats<'a> {
    arm: &'a str,
    trials_completed: usize,
    success_count: usize,
    failure_count: usize,
    success_rate: Option<f64>,
    runner_ok_rate: Option<f64>,
    target_ok_rate: Option<f64>,
    target_ok_count: usize,
    target_ok_missing: usize,
    trial_run_ids: Vec<String>,
    nav_to_playing_ms: MetricStats,
    spa_transition_to_playing_ms: Value,
    ttfb_ms: MetricStats,
    dom_content_loaded_ms: MetricStats,
    player_api_max_ms: MetricStats,
    ad_showing_rate: Option<f64>,
    stop_condition_matched_ms: Value,
    custom_metrics_stats: Value,
}

fn compute_arm_stats<'a>(arms: &'a [String], outcomes: &[TrialOutcome]) -> Vec<ArmStats<'a>> {
    let by_arm: Vec<Vec<_>> = arms
        .iter()
        .map(|arm| outcomes.iter().filter(|trial| &trial.arm == arm).collect())
        .collect();
    let types = custom_metric_types(outcomes);
    let stop = |trials: &[&TrialOutcome]| {
        summarize(
            trials
                .iter()
                .filter_map(|trial| trial.stop_condition_matched_ms.map(|ms| ms as f64))
                .collect(),
            trials.len(),
        )
    };
    let baseline_stop = by_arm.first().map(|trials| stop(trials));
    let spa = |trials: &[&TrialOutcome]| {
        summarize(
            trials
                .iter()
                .filter_map(|trial| trial.spa_transition_to_playing_ms)
                .collect(),
            trials.len(),
        )
    };
    let baseline_spa = by_arm.first().map(|trials| spa(trials));
    arms.iter()
        .zip(&by_arm)
        .enumerate()
        .map(|(index, (arm, trials))| {
            let n = trials.len();
            let rate = |count| (n > 0).then(|| count as f64 / n as f64);
            let metric = |get: fn(&TrialOutcome) -> Option<f64>| {
                summarize(trials.iter().filter_map(|trial| get(trial)).collect(), n)
            };
            let success_count = trials.iter().filter(|trial| trial.runner_ok).count();
            let targets = trials.iter().filter_map(|trial| trial.target_ok);
            let target_count = targets.clone().count();
            let target_ok_count = targets.filter(|&ok| ok).count();
            ArmStats {
                arm,
                trials_completed: n,
                success_count,
                failure_count: n - success_count,
                success_rate: rate(success_count),
                runner_ok_rate: rate(success_count),
                target_ok_rate: (target_count > 0)
                    .then(|| target_ok_count as f64 / target_count as f64),
                target_ok_count,
                target_ok_missing: n - target_count,
                trial_run_ids: trials
                    .iter()
                    .filter_map(|trial| trial.trial_run_id.clone())
                    .collect(),
                nav_to_playing_ms: metric(|trial| trial.nav_to_playing_ms),
                spa_transition_to_playing_ms: numeric_summary(
                    &spa(trials),
                    baseline_spa.as_ref().filter(|_| index != 0),
                ),
                ttfb_ms: metric(|trial| trial.ttfb_ms),
                dom_content_loaded_ms: metric(|trial| trial.dom_content_loaded_ms),
                player_api_max_ms: metric(|trial| trial.player_api_max_ms),
                stop_condition_matched_ms: numeric_summary(
                    &stop(trials),
                    baseline_stop.as_ref().filter(|_| index != 0),
                ),
                custom_metrics_stats: custom_metrics_stats(
                    trials,
                    (index != 0).then(|| by_arm[0].as_slice()),
                    &types,
                ),
                ad_showing_rate: rate(
                    trials
                        .iter()
                        .filter(|trial| trial.ad_showing_seen == Some(true))
                        .count(),
                ),
            }
        })
        .collect()
}

fn compute_deltas(stats: &[ArmStats<'_>]) -> Vec<Value> {
    let Some((baseline, treatments)) = stats.split_first() else {
        return Vec::new();
    };
    treatments.iter().map(|treatment| json!({
        "arm": treatment.arm, "vs": baseline.arm,
        "delta_nav_to_playing_median_ms": delta(treatment.nav_to_playing_ms.median, baseline.nav_to_playing_ms.median),
        "delta_ttfb_median_ms": delta(treatment.ttfb_ms.median, baseline.ttfb_ms.median),
        "delta_success_rate": delta(treatment.success_rate, baseline.success_rate),
        "delta_runner_ok_rate": delta(treatment.runner_ok_rate, baseline.runner_ok_rate),
        "delta_target_ok_rate": delta(treatment.target_ok_rate, baseline.target_ok_rate),
    })).collect()
}

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    Running,
    Paused,
    Completed,
    Stopped,
    Failed,
}

impl Status {
    fn active(self) -> bool {
        matches!(self, Self::Running | Self::Paused)
    }
}

struct Progress {
    status: Status,
    restored: bool,
    trials: Vec<TrialOutcome>,
    trial_attempt: Option<Arc<AtomicBool>>,
    consecutive_failures: usize,
    early_stop_reason: Option<&'static str>,
}

struct Experiment {
    id: String,
    run_id: String,
    tab: zephium_core::ids::ItemId,
    owner: Owner,
    runs: RunsStore,
    arms: Vec<String>,
    total_trials: usize,
    seed: u64,
    order: Order,
    sweep_params: Value,
    plan_summary: Value,
    stop_after_consecutive_failures: Option<usize>,
    generation: u64,
    cancelled: Arc<AtomicBool>,
    wake: Notify,
    progress: Mutex<Progress>,
}

impl Experiment {
    fn progress(&self) -> MutexGuard<'_, Progress> {
        self.progress
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn set_paused(&self, paused: bool) -> Result<Value, &'static str> {
        let mut progress = self.progress();
        let (from, to, error) = if paused {
            (
                Status::Running,
                Status::Paused,
                "Only a running experiment can be paused.",
            )
        } else {
            (
                Status::Paused,
                Status::Running,
                "Only a paused experiment can be resumed.",
            )
        };
        if progress.status != from || self.cancelled.load(Ordering::Acquire) {
            return Err(error);
        }
        progress.status = to;
        if !paused {
            self.wake.notify_one();
        }
        Ok(
            json!({"ok":true,"experiment_id":self.id,"state":to,"status":to,
            "restored":progress.restored,"trial_in_flight":progress.trial_attempt.is_some()}),
        )
    }

    fn begin_trial(&self) -> Option<Arc<AtomicBool>> {
        let mut progress = self.progress();
        if progress.status != Status::Running || self.cancelled.load(Ordering::Acquire) {
            return None;
        }
        let attempt = Arc::new(AtomicBool::new(false));
        progress.trial_attempt = Some(attempt.clone());
        progress.restored = false;
        Some(attempt)
    }

    fn stop(&self) {
        let progress = self.progress();
        if !progress.status.active() {
            return;
        }
        self.cancelled.store(true, Ordering::Release);
        if let Some(attempt) = &progress.trial_attempt {
            attempt.store(true, Ordering::Release);
        }
        self.wake.notify_one();
    }

    fn record_trial(
        &self,
        arm: &str,
        index: usize,
        result: Result<Value, &'static str>,
        restored: bool,
    ) -> (String, bool) {
        let mut trial = TrialOutcome::new(arm, index, result.as_ref().map_err(|&error| error));
        if !restored {
            trial.runner_ok = false;
            trial.ok = false;
            trial.error = Some("WebView2 did not confirm trial restoration.");
        }
        let mut detail = result.unwrap_or_else(|_| json!({}));
        if !detail.is_object() {
            detail = json!({"sample":detail});
        }
        detail["tab_id"] = json!(self.tab.to_string());
        detail["epoch_ms"] = json!(trial.epoch_ms);
        detail["runner_ok"] = json!(trial.runner_ok);
        detail["target_ok"] = json!(trial.target_ok);
        detail["restored"] = json!(restored);
        detail["error"] = json!(trial.error);
        let mut progress = self.progress();
        let run_id = self.runs.record_child(
            (self.owner.profile, self.owner.work),
            TrialMetadata {
                parent_run_id: Some(self.run_id.clone()),
                trial_index: Some(index),
                arm_name: Some(arm.to_owned()),
                nav_id: trial.nav_id.clone(),
            },
            &detail,
        );
        trial.trial_run_id = Some(run_id.clone());
        let runner_ok = trial.runner_ok;
        progress.consecutive_failures = if runner_ok && trial.target_ok != Some(false) {
            0
        } else {
            progress.consecutive_failures + 1
        };
        progress.trials.push(trial);
        (run_id, runner_ok)
    }

    fn should_stop_early(&self) -> bool {
        let mut progress = self.progress();
        if self
            .stop_after_consecutive_failures
            .is_some_and(|limit| progress.consecutive_failures >= limit)
            && progress.trials.len() < self.total_trials
        {
            progress.early_stop_reason = Some("consecutive_failures");
            true
        } else {
            false
        }
    }

    fn finish(&self, status: Status, restored: bool) {
        let mut progress = self.progress();
        if !progress.status.active() {
            return;
        }
        progress.restored = restored;
        progress.trial_attempt = None;
        progress.status = if !restored {
            Status::Failed
        } else if self.cancelled.load(Ordering::Acquire) && status == Status::Completed {
            Status::Stopped
        } else {
            status
        };
        let mut summary = self.summarize_progress(&progress, false);
        summary["captured_body_ids"] = json!(progress
            .trials
            .iter()
            .flat_map(|trial| &trial.captured_body_ids)
            .collect::<Vec<_>>());
        self.runs.record_reserved(
            (self.owner.profile, self.owner.work),
            self.run_id.clone(),
            Kind::AbExperiment,
            &summary,
        );
    }

    fn summary(&self, include_raw_trials: bool) -> Value {
        self.summarize_progress(&self.progress(), include_raw_trials)
    }

    fn summarize_progress(&self, progress: &Progress, include_raw_trials: bool) -> Value {
        let stats = compute_arm_stats(&self.arms, &progress.trials);
        let status = if progress.status.active() && self.cancelled.load(Ordering::Acquire) {
            json!("stopping")
        } else {
            json!(progress.status)
        };
        let mut value = json!({
            "ok":true,"experiment_id":self.id,"run_id":self.run_id,"status":status,"state":progress.status,"tab_id":self.tab.to_string(),
            "total_trials":self.total_trials,"trials_completed":progress.trials.len(),
            "completed_trials":progress.trials.len(),"pending_trials":self.total_trials - progress.trials.len(),
            "trial_in_flight":progress.trial_attempt.is_some(),
            "seed":self.seed,"order":self.order,"sweep_params":self.sweep_params,
            "plan_summary":self.plan_summary,"early_stop_reason":progress.early_stop_reason,
            "arms":stats,"comparisons":compute_deltas(&stats),"restored":progress.restored,
            "runner_ok":progress.status == Status::Completed && progress.restored && progress.trials.iter().all(|trial| trial.runner_ok),
            "trial_run_ids":progress.trials.iter().filter_map(|trial| trial.trial_run_id.as_deref()).collect::<Vec<_>>()
        });
        if self.plan_summary["ensure_visible"] == true {
            value["ensure_visible"] = json!(true);
            value["visibility_confounded"] = json!(progress
                .trials
                .iter()
                .any(|trial| trial.visibility_confounded == Some(true)));
        }
        if include_raw_trials {
            let mut remaining_metrics_bytes = 48 * 1024;
            let mut omitted = 0;
            let rows: Vec<_> = progress
                .trials
                .iter()
                .map(|trial| {
                    let mut row = json!(trial);
                    if !trial.custom_metrics.is_null() {
                        let size = trial.custom_metrics.to_string().len();
                        if size > remaining_metrics_bytes {
                            row.as_object_mut()
                                .expect("serialized trial is an object")
                                .remove("custom_metrics");
                            omitted += 1;
                        } else {
                            remaining_metrics_bytes -= size;
                        }
                    }
                    row
                })
                .collect();
            value["raw_trials"] = json!(rows);
            if omitted > 0 {
                value["raw_trial_metrics_omitted"] = json!(omitted);
            }
        }
        value
    }
}

#[derive(Default)]
pub(crate) struct Experiments(Mutex<VecDeque<Arc<Experiment>>>);

impl Experiments {
    fn entries(&self) -> MutexGuard<'_, VecDeque<Arc<Experiment>>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(super) fn running(&self) -> bool {
        // There is at most one active experiment, always at the back.
        self.entries()
            .back()
            .is_some_and(|experiment| experiment.progress().status.active())
    }

    fn insert(&self, experiment: Arc<Experiment>) -> Result<(), &'static str> {
        let mut entries = self.entries();
        if entries
            .back()
            .is_some_and(|experiment| experiment.progress().status.active())
        {
            return Err("An A/B experiment is already running, paused or restoring.");
        }
        if entries.len() == MAX_EXPERIMENTS {
            entries.pop_front();
        }
        entries.push_back(experiment);
        Ok(())
    }

    fn get(&self, id: &str, owner: Owner) -> Result<Arc<Experiment>, &'static str> {
        self.entries()
            .iter()
            .find(|experiment| experiment.id == id && experiment.owner == owner)
            .cloned()
            .ok_or(UNAVAILABLE)
    }

    fn list(
        &self,
        runs: &RunsStore,
        owner: Owner,
        offset: usize,
        limit: usize,
    ) -> (Vec<Value>, usize) {
        // Keep the active run from moving into the archive while paging both sources.
        let entries = self.entries();
        let active = entries
            .back()
            .filter(|experiment| experiment.owner == owner);
        let progress = active.map(|experiment| experiment.progress());
        let active_row = active
            .zip(progress.as_deref())
            .and_then(|(experiment, progress)| {
                progress
                    .status
                    .active()
                    .then(|| experiment.summarize_progress(progress, false))
            });
        let active_count = usize::from(active_row.is_some());
        let mut rows = active_row
            .into_iter()
            .skip(offset)
            .take(limit)
            .collect::<Vec<_>>();
        let (archive, total) = runs.list_filtered(
            (owner.profile, owner.work),
            RunFilters {
                kind: Some(Kind::AbExperiment),
                ..Default::default()
            },
            offset.saturating_sub(active_count),
            limit - rows.len(),
        );
        rows.extend(archive);
        (rows, total.saturating_add(active_count))
    }

    pub(crate) fn revoke(&self) {
        if let Some(experiment) = self.entries().back() {
            experiment.stop();
        }
    }
}

pub(super) async fn execute(
    app: &AppHandle,
    work: &WorkProductState,
    shell: &Handle,
    owner: Owner,
    target: BrowseTarget,
    request: Request,
    probe: Option<WorkAttemptProbe>,
) -> Result<Value, &'static str> {
    let allowed = || live_tools_allowed(work, true) && !super::super::shutdown_started(app);
    if !allowed() {
        return Err(super::NATIVE_CONTROL_REQUIRED);
    }
    match request {
        Request::Start(plan) => {
            let generation = work.native_control_generation().ok_or(UNAVAILABLE)?;
            let scope = tokio::time::timeout(Duration::from_secs(2), target.query_tab_scope(shell))
                .await
                .ok()
                .flatten()
                .filter(|scope| scope.profile == owner.profile)
                .ok_or(SCOPE_CHANGED)?;
            let mut random = [0u8; 16];
            getrandom::fill(&mut random).map_err(|_| UNAVAILABLE)?;
            let id = random
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>();
            let arms = plan
                .arms
                .iter()
                .map(|arm| arm.name.clone())
                .collect::<Vec<_>>();
            let total_trials = arms.len() * plan.trials_per_arm;
            let seed = plan.seed.unwrap_or_else(epoch_ms);
            let mut plan_summary = json!({
                "arms":plan.arms.iter().map(|arm| json!({
                    "name":arm.name,"probe_params":arm.probe_params,"probe_chain":arm.probe_chain,
                    "steps":arm.steps.len()
                })).collect::<Vec<_>>(),
                "baseline":arms.first(),"trials_per_arm":plan.trials_per_arm,"observe_ms":plan.observe_ms,
                "stop_after_consecutive_failures":plan.stop_after_consecutive_failures
            });
            if plan.ensure_visible {
                plan_summary["ensure_visible"] = json!(true);
            }
            let experiment = Arc::new(Experiment {
                id: id.clone(),
                run_id: work.developer_runs.reserve_id(),
                tab: scope.tab,
                owner,
                runs: work.developer_runs.clone(),
                arms: arms.clone(),
                total_trials,
                seed,
                order: plan.order,
                sweep_params: plan.sweep_params.clone(),
                plan_summary,
                stop_after_consecutive_failures: plan.stop_after_consecutive_failures,
                generation,
                cancelled: Arc::new(AtomicBool::new(false)),
                wake: Notify::new(),
                progress: Mutex::new(Progress {
                    status: Status::Running,
                    restored: false,
                    trials: Vec::with_capacity(total_trials),
                    trial_attempt: None,
                    consecutive_failures: 0,
                    early_stop_reason: None,
                }),
            });
            let current = work
                .native_control_generation
                .lock()
                .map_err(|_| UNAVAILABLE)?;
            if *current != generation
                || !allowed()
                || probe
                    .as_ref()
                    .is_some_and(|probe| probe.cached_cancellation().is_some())
            {
                return Err(super::CANCELLED);
            }
            if work
                .developer_engine()
                .zeus_blocker_override_status(scope.profile)["active"]
                == true
            {
                return Err("Reset the active blocker override before starting an A/B experiment.");
            }
            work.developer_ab_experiments.insert(experiment.clone())?;
            drop(current);
            tauri::async_runtime::spawn(run(
                app.clone(),
                experiment.clone(),
                target,
                scope,
                plan,
                probe,
            ));
            Ok(
                json!({"ok":true,"experiment_id":id,"run_id":experiment.run_id,"status":"running","state":"running",
                    "seed":seed,"order":experiment.order,"total_trials":total_trials,"arms":arms}),
            )
        }
        Request::Status {
            id,
            include_raw_trials,
        } => {
            let experiment = work.developer_ab_experiments.get(&id, owner)?;
            let value = experiment.summary(include_raw_trials);
            allowed().then_some(value).ok_or(super::CANCELLED)
        }
        Request::Pause { id } => work
            .developer_ab_experiments
            .get(&id, owner)?
            .set_paused(true),
        Request::Resume { id } => work
            .developer_ab_experiments
            .get(&id, owner)?
            .set_paused(false),
        Request::List { offset, limit } => {
            let (experiments, total_matched) =
                work.developer_ab_experiments
                    .list(&work.developer_runs, owner, offset, limit);
            allowed()
                .then(|| {
                    json!({"ok":true,"experiments":experiments,
                "offset":offset,"limit":limit,"total_matched":total_matched})
                })
                .ok_or(super::CANCELLED)
        }
        Request::Stop { id } => {
            let experiment = work.developer_ab_experiments.get(&id, owner)?;
            experiment.stop();
            let progress = experiment.progress();
            Ok(json!({
                "ok":true,"experiment_id":id,"restored":progress.restored,"state":progress.status,
                "status":if progress.status.active() { json!("stopping") } else { json!(progress.status) }
            }))
        }
    }
}

// Reset removes the override synchronously and schedules profile scriptlet
// restoration. A callback acknowledges that the profile refresh has settled.
struct TrialCleanup<'a> {
    engine: &'a WebviewEngine,
    profile: ProfileId,
    attempt: Arc<AtomicBool>,
    replies: Option<(oneshot::Sender<bool>, oneshot::Sender<bool>)>,
}

impl Drop for TrialCleanup<'_> {
    fn drop(&mut self) {
        if let Some((cdp, restored)) = self.replies.take() {
            self.engine
                .zeus_experiment_cleanup_acknowledged(self.attempt.clone(), move |ok| {
                    let _ = cdp.send(ok);
                });
            self.engine
                .zeus_reset_blocker_override(Some(self.profile), move |ok| {
                    let _ = restored.send(ok);
                });
        }
    }
}

// Keep a final rollback even if the background future unwinds or is dropped.
struct FinalCleanup<'a> {
    engine: &'a WebviewEngine,
    experiment: Arc<Experiment>,
    armed: bool,
}

impl Drop for FinalCleanup<'_> {
    fn drop(&mut self) {
        if self.armed {
            let experiment = self.experiment.clone();
            self.engine.zeus_reset_blocker_override(
                Some(experiment.owner.profile),
                move |restored| {
                    experiment.finish(Status::Failed, restored);
                },
            );
        }
    }
}

async fn acknowledged(receiver: oneshot::Receiver<bool>) -> bool {
    matches!(
        tokio::time::timeout(RESTORE_TIMEOUT, receiver).await,
        Ok(Ok(true))
    )
}

async fn native_reply<T>(deadline: Instant, receiver: oneshot::Receiver<Option<T>>) -> Option<T> {
    tokio::time::timeout_at(deadline.into(), receiver)
        .await
        .ok()?
        .ok()?
}

async fn run(
    app: AppHandle,
    experiment: Arc<Experiment>,
    target: BrowseTarget,
    scope: ZeusSelectedBrowseScope,
    plan: Plan,
    probe: Option<WorkAttemptProbe>,
) {
    let Some(work) = app.try_state::<WorkProductState>() else {
        experiment.finish(Status::Failed, false);
        return;
    };
    let engine = work.developer_engine();
    let permitted = || {
        !experiment.cancelled.load(Ordering::Acquire)
            && !super::super::shutdown_started(&app)
            && live_tools_allowed(&work, true)
            && probe
                .as_ref()
                .is_none_or(|probe| probe.cached_cancellation().is_none())
    };
    let initial = async {
        let shell = app.try_state::<Handle>().ok_or("scope_changed")?;
        let check_scope = || async {
            if tokio::time::timeout(Duration::from_secs(2), target.query_tab_scope(&shell))
                .await
                .ok()
                .flatten()
                == Some(scope)
            {
                Ok(())
            } else {
                Err("scope_changed")
            }
        };
        check_scope().await?;
        let resolve = || async {
            tokio::time::timeout(Duration::from_secs(5), witness(engine, scope))
                .await
                .ok()
                .flatten()
        };
        let mut document = resolve().await;
        if document.is_none() && plan.ensure_visible && permitted() {
            check_scope().await?;
            let deadline = Instant::now() + Duration::from_secs(5);
            if permitted()
                && tokio::time::timeout_at(
                    deadline.into(),
                    shell.zeus_focus_browse_tab(
                        scope.profile,
                        scope.tab,
                        experiment.cancelled.clone(),
                        deadline,
                    ),
                )
                .await
                .ok()
                .flatten()
                    == Some(scope.tab)
            {
                document = resolve().await;
            }
        }
        check_scope().await?;
        document.ok_or("document_unavailable")
    };
    let mut document = match initial.await {
        _ if !permitted() => {
            experiment.finish(Status::Stopped, true);
            return;
        }
        Ok(document) => document,
        Err(reason) => {
            experiment.progress().early_stop_reason = Some(reason);
            experiment.finish(Status::Failed, true);
            return;
        }
    };
    let mut final_cleanup = FinalCleanup {
        engine,
        experiment: experiment.clone(),
        armed: true,
    };
    let mut status = Status::Failed;
    let mut cdp_restored = true;
    if let Some(shell) = app.try_state::<Handle>() {
        let interrupted = async {
            loop {
                // The committed-tab query briefly returns None during our own reload.
                if !permitted()
                    || receive_shell(shell.zeus_browse_profile())
                        .await
                        .map(|(profile, _)| profile)
                        != Some(scope.profile)
                    || target
                        .query(&shell)
                        .await
                        .is_some_and(|current| current != scope)
                {
                    return;
                }
                tokio::select! {
                    _ = experiment.wake.notified() => {}
                    _ = tokio::time::sleep(Duration::from_millis(150)) => {}
                }
            }
        };
        let work_stopped = async {
            if let Some(probe) = &probe {
                probe.wait_cancelled().await;
            } else {
                std::future::pending::<()>().await;
            }
        };
        tokio::pin!(interrupted, work_stopped);
        status = Status::Completed;
        'trials: for (index, trial_index) in schedule(
            plan.arms.len(),
            plan.trials_per_arm,
            plan.order,
            experiment.seed,
        ) {
            let attempt = loop {
                if !permitted() {
                    status = Status::Stopped;
                    break 'trials;
                }
                if target.query(&shell).await != Some(scope)
                    || witness(engine, scope).await != Some(document)
                {
                    status = Status::Failed;
                    break 'trials;
                }
                if let Some(attempt) = experiment.begin_trial() {
                    break attempt;
                }
                tokio::select! {
                    _ = &mut work_stopped => {
                        status = Status::Stopped;
                        break 'trials;
                    }
                    _ = experiment.wake.notified() => {}
                    _ = tokio::time::sleep(Duration::from_millis(150)) => {}
                }
            };
            let arm = &plan.arms[index];
            let mut history = work.probe_execution(
                (experiment.owner.profile, experiment.owner.work),
                &arm.probe_chain,
            );
            let (restored, restoration) = oneshot::channel();
            let (cdp, cdp_cleanup) = oneshot::channel();
            let cleanup = TrialCleanup {
                engine,
                profile: scope.profile,
                attempt,
                replies: Some((cdp, restored)),
            };
            let mut trial_dispatched = false;
            let result = tokio::select! {
                biased;
                _ = &mut work_stopped => None,
                _ = &mut interrupted => None,
                result = async {
                    if plan.ensure_visible {
                        let deadline = Instant::now() + Duration::from_secs(10);
                        let focused = tokio::time::timeout_at(
                            deadline.into(),
                            shell.zeus_focus_browse_tab(
                                scope.profile,
                                scope.tab,
                                cleanup.attempt.clone(),
                                deadline,
                            ),
                        )
                        .await
                        .ok()
                        .flatten();
                        if focused != Some(scope.tab) || !permitted() {
                            return Err("The experiment tab could not be selected.");
                        }
                    }
                    let sample_ttl_ms = plan.observe_ms + 20_000;
                    let ttl_ms = if arm.steps.is_empty() {
                        sample_ttl_ms
                    } else {
                        MAX_BLOCKER_OVERRIDE_MS
                    };
                    apply_override(&work, &experiment, arm, (ttl_ms, false), &permitted).await?;
                    let current = wait_for_document(&shell, engine, target, scope).await.ok_or(SCOPE_CHANGED)?;
                    if current != document || !permitted() {
                        return Err(SCOPE_CHANGED);
                    }
                    trial_dispatched = true;
                    let mut current = current;
                    let step_results = if !arm.steps.is_empty() {
                        match super::probes::run_scenario_steps(
                            &shell,
                            engine,
                            target,
                            scope,
                            current,
                            &arm.steps,
                            cleanup.attempt.clone(),
                        )
                        .await
                        {
                            Ok((fresh, results)) => {
                                current = fresh;
                                apply_override(&work, &experiment, arm, (sample_ttl_ms, true), &permitted).await?;
                                Some(results)
                            }
                            Err((failed_index, results, reason)) => {
                                return Ok((
                                    None,
                                    json!({
                                        "ok": false,
                                        "runner_ok": false,
                                        "failure_stage": "scenario_step",
                                        "failed_step_index": failed_index,
                                        "failure_reason": reason,
                                        "step_results": results
                                    }),
                                ));
                            }
                        }
                    } else {
                        None
                    };
                    let (fresh, mut payload) = sample_trial(&shell, target, scope, current, &cleanup, (&arm.reload, experiment.owner), &permitted).await?;
                    if let Some(results) = step_results {
                        payload["step_results"] = json!(results);
                    }
                    Ok((fresh, payload))
                } => Some(result),
            };
            if result.is_none() {
                experiment.stop();
            }
            drop(cleanup);
            let (restored, cdp_clean) =
                tokio::join!(acknowledged(restoration), acknowledged(cdp_cleanup));
            cdp_restored = cdp_clean;
            {
                let mut progress = experiment.progress();
                progress.trial_attempt = None;
                progress.restored = restored && cdp_restored;
            }
            let Some(result) = result.filter(|_| permitted()) else {
                history.finish(
                    None,
                    if trial_dispatched {
                        ExecutionStatus::Aborted
                    } else {
                        ExecutionStatus::NotExecuted
                    },
                    Some("A/B trial was stopped or its permission was revoked."),
                );
                status = Status::Stopped;
                break;
            };
            let (mut payload, abort) = match result {
                Ok((Some(fresh), payload)) => {
                    document = fresh;
                    (Ok(payload), false)
                }
                Ok((None, failure)) => (Ok(failure), true),
                Err(error) => (Err(error), trial_dispatched || error == SCOPE_CHANGED),
            };
            if let Ok(payload) = &mut payload {
                apply_visibility_confounded(payload, plan.ensure_visible);
            }
            let (run_id, runner_ok) =
                experiment.record_trial(&arm.name, trial_index, payload, restored && cdp_restored);
            let (outcome, error) = if runner_ok {
                (ExecutionStatus::Ok, None)
            } else if !trial_dispatched {
                (
                    ExecutionStatus::NotExecuted,
                    Some("A/B trial setup failed."),
                )
            } else {
                (
                    ExecutionStatus::Failed,
                    Some("A/B trial or restoration failed."),
                )
            };
            history.finish(Some(&run_id), outcome, error);
            if !restored || !cdp_restored || abort {
                status = Status::Failed;
                break;
            }
            if experiment.should_stop_early() {
                status = Status::Stopped;
                break;
            }
        }
    }
    let (restored, restoration) = oneshot::channel();
    engine.zeus_reset_blocker_override(Some(scope.profile), move |ok| {
        let _ = restored.send(ok);
    });
    let restored = acknowledged(restoration).await;
    if !permitted() {
        status = Status::Stopped;
    }
    experiment.finish(status, restored && cdp_restored);
    final_cleanup.armed = false;
}

async fn apply_override(
    work: &WorkProductState,
    experiment: &Experiment,
    arm: &Arm,
    (ttl_ms, renew): (u64, bool),
    permitted: impl Fn() -> bool,
) -> Result<(), &'static str> {
    let (send, receive) = oneshot::channel();
    {
        let generation = work
            .native_control_generation
            .lock()
            .map_err(|_| UNAVAILABLE)?;
        if *generation != experiment.generation || !permitted() {
            return Err(super::CANCELLED);
        }
        let blocker = &arm.blocker;
        let profile = experiment.owner.profile;
        let engine = work.developer_engine();
        if renew && engine.zeus_blocker_override_status(profile)["active"] != true {
            return Err("The blocker override expired during scenario setup.");
        }
        engine
            .zeus_set_blocker_override(
                profile,
                ZeusBlockerOverride {
                    raw_mode: blocker.raw_mode,
                    disable_network_blocking: blocker.disable_network_blocking,
                    disable_scriptlets: blocker.disable_scriptlets,
                    disabled_scriptlets: blocker.disabled_scriptlets.clone(),
                    disable_cosmetics: blocker.disable_cosmetics,
                    bypass_hosts: blocker.bypass_hosts.clone(),
                },
                ttl_ms,
            )
            .ok_or("The experiment blocker override was rejected.")?;
        engine.zeus_refresh_profile_scriptlets(profile, move |ok| {
            let _ = send.send(ok);
        });
    }
    acknowledged(receive)
        .await
        .then_some(())
        .ok_or("WebView2 did not confirm the trial configuration.")
}

async fn wait_for_document(
    shell: &Handle,
    engine: &WebviewEngine,
    target: BrowseTarget,
    scope: ZeusSelectedBrowseScope,
) -> Option<ZeusNativeDocumentWitness> {
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if let Some(current) = target.query(shell).await {
                if current != scope {
                    return None;
                }
                if let Some(document) = witness(engine, scope).await {
                    return Some(document);
                }
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .ok()
    .flatten()
}

async fn sample_trial(
    shell: &Handle,
    target: BrowseTarget,
    scope: ZeusSelectedBrowseScope,
    original: ZeusNativeDocumentWitness,
    cleanup: &TrialCleanup<'_>,
    (options, owner): (&ZeusPageExperiment, Owner),
    permitted: impl Fn() -> bool,
) -> Result<(Option<ZeusNativeDocumentWitness>, Value), &'static str> {
    let engine = cleanup.engine;
    let attempt = &cleanup.attempt;
    let (fresh, reload, deadline) = if let Some((_, window)) = options.reload_options() {
        let deadline = Instant::now() + Duration::from_secs(6);
        let (send, receive) = oneshot::channel();
        engine.zeus_experiment_reload_detailed(
            original,
            options.clone(),
            (owner.profile, owner.work),
            attempt.clone(),
            deadline,
            move |reply| {
                let _ = send.send(reply);
            },
        );
        let started = tokio::time::timeout_at(deadline.into(), receive).await;
        let reload = match started {
            Ok(Ok(Ok(reload))) => reload,
            Ok(Ok(Err(failure))) => {
                if target.query(shell).await != Some(scope) || !permitted() {
                    return Err(SCOPE_CHANGED);
                }
                return Ok((None, failure));
            }
            _ => return Err("The trial reload did not start."),
        };
        let observe_until = reload.started_at() + window;
        let fresh = super::reload_sample_document(
            shell,
            engine,
            target,
            scope,
            original,
            observe_until,
            options.stop_condition_script.is_some(),
        )
        .await
        .ok_or(SCOPE_CHANGED)?;
        (
            fresh,
            Some(reload),
            Instant::now().max(observe_until) + Duration::from_secs(10),
        )
    } else {
        (
            original,
            None,
            Instant::now() + super::experiment_sample_budget(options),
        )
    };
    if !permitted() {
        return Err(super::CANCELLED);
    }
    let (send, receive) = oneshot::channel();
    engine.zeus_experiment_sample(
        fresh,
        (options.clone(), owner.work),
        reload,
        attempt.clone(),
        deadline,
        move |reply| {
            let _ = send.send(reply);
        },
    );
    let payload = native_reply(deadline, receive)
        .await
        .ok_or("The trial document could not be sampled.")?;
    if !permitted()
        || target.query(shell).await != Some(scope)
        || witness(engine, scope).await != Some(fresh)
        || !permitted()
    {
        return Err(SCOPE_CHANGED);
    }
    if engine.zeus_blocker_override_status(scope.profile)["active"] != true {
        return Err("The blocker override expired before the trial sample settled.");
    }
    Ok((Some(fresh), payload))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ab_experiment_parses_ensure_visible() {
        let mut args = json!({"op":"start","arms":[{"name":"baseline"},{"name":"treatment"}]});
        let Some(Request::Start(defaults)) = parse(&args) else {
            panic!("valid A/B plan");
        };
        assert!(!defaults.ensure_visible);
        args["ensure_visible"] = json!(true);
        let Some(Request::Start(opt_in)) = parse(&args) else {
            panic!("valid A/B plan with visibility guard");
        };
        assert!(opt_in.ensure_visible);
        args["ensure_visible"] = json!("true");
        assert!(parse(&args).is_none());
    }

    #[test]
    fn zeus_model_ab_experiment_parse_validates_operation_and_bounds() {
        let make = |count: usize| {
            json!((0..count)
                .map(|i| json!({"name":format!("arm {i}")}))
                .collect::<Vec<_>>())
        };
        for (count, expected) in [(0, false), (1, true), (2, true), (16, true), (17, false)] {
            assert_eq!(
                parse(&json!({"op":"start","arms":make(count)})).is_some(),
                expected
            );
        }
        let args = json!({"op":"start","arms":make(2)});
        let Some(Request::Start(defaults)) = parse(&args) else {
            panic!("valid start");
        };
        assert_eq!(
            (defaults.trials_per_arm, defaults.observe_ms, defaults.order),
            (3, 6000, Order::Interleaved)
        );
        for (field, valid, invalid) in [
            ("trials_per_arm", [1, 30], [0, 31]),
            ("stop_after_consecutive_failures", [1, 10], [0, 11]),
            ("observe_ms", [1500, 60_000], [1499, 60_001]),
        ] {
            for (value, expected) in valid
                .into_iter()
                .map(|v| (v, true))
                .chain(invalid.into_iter().map(|v| (v, false)))
            {
                let mut args = args.clone();
                args[field] = json!(value);
                assert_eq!(parse(&args).is_some(), expected, "{field}: {value}");
            }
        }
        let mut duplicate = args.clone();
        duplicate["arms"][1] = duplicate["arms"][0].clone();
        assert!(parse(&duplicate).is_none());
        for field in [
            json!({"name":"x","preload_script":"document.cookie"}),
            json!({"name":"x","preload_script":"z".repeat(16385)}),
            json!({"name":"x","disabled_scriptlets":["bad name"]}),
            json!({"name":"x","block_url_patterns":vec!["*"; 33]}),
        ] {
            let mut invalid = args.clone();
            invalid["arms"][1] = field;
            assert!(parse(&invalid).is_none());
        }
        assert!(parse(&json!({"op":"status"})).is_none());
        assert!(parse(&json!({"op":"status","experiment_id":"n".repeat(32)})).is_none());
        assert!(parse(
            &json!({"op":"stop","experiment_id":"0".repeat(32),"include_raw_trials":true})
        )
        .is_none());
        assert!(
            matches!(parse(&json!({"op":"status","experiment_id":"F".repeat(32),"include_raw_trials":true})),
            Some(Request::Status { id, include_raw_trials: true }) if id == "f".repeat(32))
        );
    }

    #[test]
    fn zeus_model_ab_experiment_validates_the_total_trial_cap_and_seed() {
        let arms: Vec<_> = (0..16)
            .map(|i| json!({"name":format!("arm {i}")}))
            .collect();
        assert!(parse(&json!({"op":"start","arms":arms,"trials_per_arm":7})).is_some());
        assert!(parse(&json!({"op":"start","arms":arms,"trials_per_arm":8})).is_none());
        let mut args = json!({"op":"start","arms":&arms[..4],"trials_per_arm":30,
            "order":"randomized","seed":u64::MAX});
        let Some(Request::Start(plan)) = parse(&args) else {
            panic!("valid 120-trial plan");
        };
        assert_eq!(plan.seed, Some(u64::MAX));
        assert_eq!(plan.order, Order::Randomized);
        args["seed"] = json!(-1);
        assert!(parse(&args).is_none());
    }

    #[test]
    fn zeus_model_ab_experiment_expands_cartesian_sweeps_and_injects_parameters() {
        let store = probes::ProbeStore::default();
        let mut args = json!({"op":"start","arms":[],
            "sweep_params":{"workers":[1,2],"mode":["fast","slow"]},
            "probe_params":{"workers":0,"constant":true},
            "preload_script":"window.test = window.__zeusProbeParams.workers;"});
        let prepared = prepare_probes(&store, None, args.as_object_mut().unwrap()).unwrap();
        assert_eq!(prepared.len(), 4);
        assert_eq!(
            prepared[0].1,
            json!({"mode":"fast","workers":1,"constant":true})
        );
        assert_eq!(
            prepared[3].1,
            json!({"mode":"slow","workers":2,"constant":true})
        );
        let preload = args["arms"][3]["preload_script"].as_str().unwrap();
        assert!(preload.contains(r#"\"workers\":2"#));
        assert!(preload.contains("window.test = window.__zeusProbeParams.workers;"));
        let Some(Request::Start(plan)) = parse_prepared(&args, prepared) else {
            panic!("valid sweep");
        };
        assert_eq!(plan.arms[0].name, "mode=fast,workers=1");
        assert_eq!(plan.arms[3].probe_params["workers"], 2);

        let mut limit = json!({"op":"start","sweep_params":{"a":[1,2,3,4],"b":[1,2,3,4]}});
        assert_eq!(
            prepare_probes(&store, None, limit.as_object_mut().unwrap())
                .unwrap()
                .len(),
            16
        );
        let mut excess = json!({"op":"start","sweep_params":{"a":[1,2,3,4,5],"b":[1,2,3,4]}});
        assert!(
            prepare_probes(&store, None, excess.as_object_mut().unwrap())
                .unwrap_err()
                .contains("16-arm")
        );
        let mut conflict = json!({"op":"start","arms":[{"name":"base"}],"sweep_params":{"a":[1]}});
        assert!(
            prepare_probes(&store, None, conflict.as_object_mut().unwrap())
                .unwrap_err()
                .contains("not both")
        );
        for invalid in [
            json!({}),
            json!({"a":[]}),
            json!({"a":[{}]}),
            json!({"a":[[]]}),
            json!({"a":[1],"b":[1],"c":[1],"d":[1],"e":[1]}),
        ] {
            let mut args = json!({"op":"start","sweep_params":invalid});
            assert!(prepare_probes(&store, None, args.as_object_mut().unwrap()).is_err());
        }
    }

    #[test]
    fn zeus_model_ab_experiment_randomized_schedule_is_seeded_and_complete() {
        let first = schedule(4, 5, Order::Randomized, 0);
        assert_eq!(first, schedule(4, 5, Order::Randomized, 0));
        assert_ne!(first, schedule(4, 5, Order::Randomized, 1));
        let mut sorted = first;
        sorted.sort_unstable();
        assert_eq!(sorted, schedule(4, 5, Order::Sequential, 0));
    }

    #[test]
    fn zeus_model_ab_experiment_inherits_reload_options_with_explicit_overrides() {
        let args = json!({
            "op":"start",
            "clear_cache":true,"disable_cache":true,
            "capture_body_url_patterns":["/metrics.json"],
            "metric_script":"({duration: 5})","stop_condition_script":"true","target_ok_script":"false",
            "arms":[{"name":"baseline"},{"name":"treatment","clear_cache":false,
                "disable_cache":false,"capture_body_url_patterns":[]}]
        });
        let Some(Request::Start(plan)) = parse(&args) else {
            panic!("valid plan");
        };
        let baseline = &plan.arms[0].reload;
        let treatment = &plan.arms[1].reload;
        assert!(baseline.clear_cache && baseline.disable_cache);
        assert_eq!(baseline.capture_body_url_patterns, ["/metrics.json"]);
        assert!(!treatment.clear_cache && !treatment.disable_cache);
        assert!(treatment.capture_body_url_patterns.is_empty());
        for arm in &plan.arms {
            assert_eq!(arm.reload.metric_script.as_deref(), Some("({duration: 5})"));
            assert_eq!(arm.reload.stop_condition_script.as_deref(), Some("true"));
            assert_eq!(arm.reload.target_ok_script.as_deref(), Some("false"));
        }
        for (key, value) in [
            ("clear_cache", json!("true")),
            ("capture_body_url_patterns", json!(vec!["pattern"; 9])),
            ("metric_script", json!("document.cookie")),
            ("stop_condition_script", json!("x".repeat(8193))),
            ("target_ok_script", json!("x".repeat(8193))),
            ("target_ok_script", json!("document.cookie")),
        ] {
            let mut invalid = args.clone();
            invalid[key] = value;
            assert!(parse(&invalid).is_none(), "{key}");
        }
        let mut invalid = args;
        invalid["arms"][1]["metric_script"] = json!("true");
        assert!(parse(&invalid).is_none());
    }

    #[test]
    fn zeus_model_ab_experiment_aggregates_numeric_boolean_and_stop_metrics() {
        let arms = ["baseline", "treatment", "unstarted"].map(str::to_owned);
        let trial = |arm, index, custom, stop| {
            TrialOutcome::new(
                arm,
                index,
                Ok(&json!({
                    "ok":true,"custom_metrics":custom,"stop_condition_matched_ms":stop,
                    "captured_bodies":[{"body_id":"b2","mime_type":"application/json"}]
                })),
            )
        };
        let outcomes = [
            trial(
                "baseline",
                1,
                json!({"duration":10,"ready":true,"mixed":3}),
                Some(100),
            ),
            trial(
                "baseline",
                2,
                json!({"duration":30,"ready":false,"mixed":true}),
                Some(300),
            ),
            TrialOutcome::new("baseline", 3, Err("failed")),
            trial(
                "treatment",
                1,
                json!({"duration":15,"ready":true,"treatment_only":2}),
                Some(150),
            ),
            trial("treatment", 2, json!({"duration":"unknown"}), None),
        ];
        let stats = json!(compute_arm_stats(&arms, &outcomes));
        let base = &stats[0]["custom_metrics_stats"];
        let treatment = &stats[1]["custom_metrics_stats"];
        assert_eq!(
            base["duration"],
            json!({
                "count":2,"missing":1,"min":10.0,"median":20.0,"mean":20.0,"p95":29.0,"max":30.0,"stddev":10.0
            })
        );
        assert_eq!(
            base["ready"],
            json!({"count":2,"true_count":1,"true_rate":0.5,"missing":1})
        );
        assert_eq!(treatment["duration"]["missing"], 1);
        assert_eq!(
            treatment["duration"]["deltas_vs_baseline"],
            json!({
                "min":5.0,"median":-5.0,"mean":-5.0,"p95":-14.0,"max":-15.0,"stddev":-10.0
            })
        );
        assert_eq!(
            treatment["ready"],
            json!({
                "count":1,"true_count":1,"true_rate":1.0,"missing":1,"delta_true_rate":0.5
            })
        );
        assert!(base.get("mixed").is_none());
        assert_eq!(base["treatment_only"]["missing"], 3);
        assert!(treatment["treatment_only"]["deltas_vs_baseline"]["median"].is_null());
        assert!(stats[2]["custom_metrics_stats"]["ready"]["delta_true_rate"].is_null());
        assert_eq!(stats[0]["stop_condition_matched_ms"]["median"], 200.0);
        assert_eq!(stats[1]["stop_condition_matched_ms"]["missing"], 1);
        assert_eq!(
            stats[1]["stop_condition_matched_ms"]["deltas_vs_baseline"]["median"],
            -50.0
        );
        assert_eq!(json!(outcomes[0])["captured_bodies"][0]["body_id"], "b2");
    }

    #[test]
    fn zeus_model_ab_experiment_resolves_spa_modes_and_scripts() {
        let args = json!({
            "op":"start","transition_mode":"spa_navigate","transition_script":"history.back()",
            "arms":[{"name":"base"},{"name":"reload","transition_mode":"reload"},
                    {"name":"next","transition_script":"history.forward()"}]
        });
        let Some(Request::Start(plan)) = parse(&args) else {
            panic!("expected a mixed plan");
        };
        assert_eq!(
            plan.arms[0].reload.transition_script.as_deref(),
            Some("history.back()")
        );
        assert!(plan.arms[0].reload.reload_options().is_none());
        assert!(plan.arms[1].reload.reload_options().is_some());
        assert_eq!(plan.arms[1].reload.transition_script, None);
        assert_eq!(
            plan.arms[2].reload.transition_script.as_deref(),
            Some("history.forward()")
        );

        let arm_only = json!({"op":"start","arms":[{"name":"base"},{"name":"spa",
            "transition_mode":"spa_navigate","transition_script":"history.back()"}]});
        assert!(parse(&arm_only).is_some());
        for invalid in [
            Value::Null,
            json!(""),
            json!(" ".repeat(4)),
            json!("x".repeat(8193)),
        ] {
            let mut bad_plan = args.clone();
            bad_plan["transition_script"] = invalid.clone();
            assert!(parse(&bad_plan).is_none());
            let mut bad_arm = arm_only.clone();
            bad_arm["arms"][1]["transition_script"] = invalid;
            assert!(parse(&bad_arm).is_none());
        }
        let mut missing = arm_only.clone();
        missing["arms"][1]
            .as_object_mut()
            .unwrap()
            .remove("transition_script");
        assert!(parse(&missing).is_none());
        let mut wrong_mode = arm_only;
        wrong_mode["arms"][1]["transition_mode"] = json!("reload");
        assert!(parse(&wrong_mode).is_none());
        let schema = definition().schema;
        assert_eq!(schema["properties"]["transition_mode"]["default"], "reload");
        assert_eq!(
            schema["properties"]["arms"]["items"]["properties"]["transition_script"]["maxLength"],
            8192
        );
    }

    #[test]
    fn zeus_model_ab_experiment_aggregates_spa_timing_and_keeps_trial_diagnostics() {
        let trial = |arm, index, timing| {
            TrialOutcome::new(
                arm,
                index,
                Ok(&json!({
                    "ok":true, "spa_transition_to_playing_ms":timing, "navigation_kind":"spa_transition",
                    "page_session_id":"ps-original", "spa_transitions":[{"seq":1}],
                    "observer_diagnostics":{"degraded":true,"degraded_reasons":["zero_events_captured"]}
                })),
            )
        };
        let failure = TrialOutcome::new(
            "next",
            2,
            Ok(&json!({
                "ok":false, "failure_stage":"transition_trigger", "failure_reason":"transition_script_failed"
            })),
        );
        let outcomes = [
            trial("base", 0, 20),
            trial("next", 0, 10),
            trial("next", 1, 30),
            failure,
        ];
        let arms = ["base".to_owned(), "next".to_owned()];
        let stats = compute_arm_stats(&arms, &outcomes);
        let metric = &stats[1].spa_transition_to_playing_ms;
        assert_eq!(
            metric,
            &json!({
                "count":2, "missing":1, "min":10.0, "median":20.0, "mean":20.0,
                "p95":29.0, "max":30.0, "stddev":10.0,
                "deltas_vs_baseline":{"min":-10.0,"median":0.0,"mean":0.0,"p95":9.0,"max":10.0,"stddev":10.0}
            })
        );
        let summary = json!(outcomes[0]);
        assert_eq!(summary["navigation_kind"], "spa_transition");
        assert_eq!(summary["page_session_id"], "ps-original");
        assert_eq!(summary["spa_transitions"], json!([{"seq":1}]));
        assert_eq!(summary["observer_diagnostics"]["degraded"], true);
        assert_eq!(
            summary["observer_diagnostics"]["degraded_reasons"],
            json!(["zero_events_captured"])
        );
        let failed_summary = json!(outcomes[3]);
        assert_eq!(failed_summary["runner_ok"], false);
        assert_eq!(failed_summary["failure_stage"], "transition_trigger");
        assert_eq!(failed_summary["failure_reason"], "transition_script_failed");
    }

    #[test]
    fn zeus_model_ab_experiment_schedule_preserves_arm_and_trial_order() {
        assert_eq!(
            schedule(3, 2, Order::Interleaved, 0),
            [(0, 1), (1, 1), (2, 1), (0, 2), (1, 2), (2, 2)]
        );
        assert_eq!(
            schedule(3, 2, Order::Sequential, 0),
            [(0, 1), (0, 2), (1, 1), (1, 2), (2, 1), (2, 2)]
        );
    }

    #[test]
    fn zeus_model_ab_experiment_stats_count_missing_and_compare_with_arm_zero() {
        let arms = ["baseline", "treatment", "unstarted"].map(str::to_owned);
        let recorded = |arm, index, nav, ttfb, ad| {
            TrialOutcome::new(
                arm,
                index,
                Ok(&json!({
                    "ok":true, "nav_to_playing_ms":nav, "ttfb_ms":ttfb, "ad_showing_seen":ad
                })),
            )
        };
        let stats = compute_arm_stats(
            &arms,
            &[
                recorded("baseline", 1, 10.0, Some(6.0), true),
                recorded("baseline", 2, 30.0, Some(10.0), false),
                TrialOutcome::new("baseline", 3, Err("failed")),
                recorded("treatment", 1, 15.0, Some(5.0), false),
            ],
        );
        let metric = &stats[0].nav_to_playing_ms;
        assert_eq!((metric.n, metric.missing), (2, 1));
        assert_eq!(
            (
                metric.min,
                metric.median,
                metric.mean,
                metric.p95,
                metric.max,
                metric.stddev
            ),
            (
                Some(10.0),
                Some(20.0),
                Some(20.0),
                Some(29.0),
                Some(30.0),
                Some(10.0)
            )
        );
        assert_eq!(stats[0].ad_showing_rate, Some(1.0 / 3.0));
        assert_eq!(stats[0].failure_count, 1);
        assert_eq!(stats[0].player_api_max_ms.missing, 3);
        assert_eq!(stats[1].nav_to_playing_ms.stddev, Some(0.0));
        let comparisons = compute_deltas(&stats);
        assert_eq!(comparisons[0]["vs"], "baseline");
        assert_eq!(comparisons[0]["delta_nav_to_playing_median_ms"], -5.0);
        assert_eq!(comparisons[0]["delta_ttfb_median_ms"], -3.0);
        assert!(
            (comparisons[0]["delta_success_rate"].as_f64().unwrap() - 1.0 / 3.0).abs()
                < f64::EPSILON
        );
        assert_eq!(comparisons[1]["delta_success_rate"], Value::Null);
        assert_eq!(comparisons[1]["delta_ttfb_median_ms"], Value::Null);
    }

    #[test]
    fn zeus_model_ab_experiment_only_counts_trial_local_blocker_decisions() {
        let trial = TrialOutcome::new(
            "baseline",
            1,
            Ok(&json!({
                "ok":true, "clock_origin_epoch_ms":100, "epoch_ms":150,
                "network_failures":[{}],
                "adblock_decisions":[
                    {"decision":"blocked","applied":true,"epoch_ms":99},
                    {"decision":"blocked","applied":false,"epoch_ms":100},
                    {"decision":"blocked","applied":true,"epoch_ms":101},
                    {"decision":"bypassed_qa_override","applied":false,"epoch_ms":150},
                    {"decision":"bypassed_qa_override","applied":false,"epoch_ms":151}
                ]
            })),
        );
        assert_eq!(
            (
                trial.network_failure_count,
                trial.adblock_blocked_count,
                trial.adblock_bypassed_count
            ),
            (1, 1, 1)
        );
    }

    fn test_experiment(id: usize, owner: Owner, runs: &RunsStore) -> Arc<Experiment> {
        Arc::new(Experiment {
            tab: zephium_core::ids::ItemId::from(2),
            id: id.to_string(),
            run_id: runs.reserve_id(),
            owner,
            runs: runs.clone(),
            arms: vec!["baseline".into(), "treatment".into()],
            total_trials: 6,
            seed: 1,
            order: Order::Randomized,
            sweep_params: Value::Null,
            plan_summary: json!({}),
            stop_after_consecutive_failures: Some(2),
            generation: 0,
            cancelled: Arc::new(AtomicBool::new(false)),
            wake: Notify::new(),
            progress: Mutex::new(Progress {
                status: Status::Running,
                restored: false,
                trials: Vec::new(),
                trial_attempt: None,
                consecutive_failures: 0,
                early_stop_reason: None,
            }),
        })
    }

    #[test]
    fn zeus_model_ab_experiment_list_includes_new_running_experiment() {
        let registry = Experiments::default();
        let runs = RunsStore::default();
        let owner = Owner {
            profile: ProfileId::from(1),
            work: None,
        };
        let experiment = test_experiment(0, owner, &runs);
        registry.insert(experiment.clone()).unwrap();

        let (rows, total) = registry.list(&runs, owner, 0, 1);
        assert_eq!(total, 1);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["experiment_id"], experiment.id);
        assert_eq!(rows[0]["run_id"], experiment.run_id);
        assert_eq!(rows[0]["status"], "running");

        experiment.finish(Status::Failed, true);
        let (rows, total) = registry.list(&runs, owner, 0, 1);
        assert_eq!(total, 1);
        assert_eq!(rows[0]["run_id"], experiment.run_id);
    }

    #[test]
    fn zeus_model_ab_experiment_separates_runner_and_target_and_links_complete_trial_runs() {
        let runs = RunsStore::default();
        let owner = Owner {
            profile: ProfileId::from(1),
            work: None,
        };
        let scope = (owner.profile, owner.work);
        let experiment = test_experiment(0, owner, &runs);
        let detail = json!({"ok":true,"runner_ok":true,"target_ok":false,"nav_id":"n1",
            "network_failures":[{"reason":"example"}],"scriptlets":[{"name":"example"}],
            "custom_metrics":{"ready":false,"latency":10}});
        experiment.record_trial("baseline", 1, Ok(detail.clone()), true);
        experiment.record_trial("baseline", 2, Err("sampling failed"), true);
        experiment.record_trial(
            "treatment",
            1,
            Ok(json!({"ok":true,"runner_ok":true,
            "target_ok":true,"custom_metrics":{"ready":true,"latency":5}})),
            false,
        );
        experiment.finish(Status::Failed, false);

        let status = experiment.summary(false);
        assert!(status.get("raw_trials").is_none());
        assert_eq!(status["trial_run_ids"], json!(["r2", "r3", "r4"]));
        assert_eq!(status["arms"][0]["trial_run_ids"], json!(["r2", "r3"]));
        assert_eq!(status["arms"][0]["runner_ok_rate"], 0.5);
        assert_eq!(status["arms"][0]["target_ok_rate"], 0.0);
        assert_eq!(status["arms"][0]["target_ok_missing"], 1);
        assert!(status["arms"][0].get("network_failures").is_none());
        assert_eq!(status["arms"][1]["runner_ok_rate"], 0.0);
        assert_eq!(status["arms"][1]["target_ok_rate"], 1.0);
        assert_eq!(status["comparisons"][0]["delta_target_ok_rate"], 1.0);
        assert_eq!(
            status["arms"][1]["custom_metrics_stats"]["ready"]["true_rate"],
            1.0
        );
        let raw = experiment.summary(true);
        assert_eq!(raw["raw_trials"][0]["trial_run_id"], "r2");
        assert_eq!(raw["raw_trials"][0]["nav_id"], "n1");
        let stored = json!(runs.get(scope, "r2").unwrap());
        assert_eq!(stored["parent_run_id"], "r1");
        assert_eq!(
            stored["summary"]["network_failures"],
            detail["network_failures"]
        );
        assert_eq!(stored["summary"]["scriptlets"], detail["scriptlets"]);
        assert_eq!(
            json!(runs.get(scope, "r4").unwrap())["summary"]["runner_ok"],
            false
        );
        assert_eq!(
            json!(runs.get(scope, "r1").unwrap())["summary"]["trial_run_ids"],
            status["trial_run_ids"]
        );
    }

    #[test]
    fn zeus_model_ab_experiment_pause_resume_and_stop_are_cooperative() {
        let runs = RunsStore::default();
        let owner = Owner {
            profile: ProfileId::from(1),
            work: None,
        };
        let experiment = test_experiment(0, owner, &runs);
        let registry = Experiments::default();
        registry.insert(experiment.clone()).unwrap();
        assert!(experiment.set_paused(false).is_err());
        let attempt = experiment.begin_trial().unwrap();
        assert_eq!(experiment.set_paused(true).unwrap()["state"], "paused");
        assert!(!attempt.load(Ordering::Acquire));
        assert!(experiment.begin_trial().is_none());
        assert!(experiment.set_paused(true).is_err());
        assert!(registry.running());
        assert!(registry.insert(test_experiment(1, owner, &runs)).is_err());
        assert_eq!(experiment.summary(false)["pending_trials"], 6);
        assert_eq!(experiment.set_paused(false).unwrap()["state"], "running");
        assert!(experiment.set_paused(false).is_err());
        experiment.set_paused(true).unwrap();
        registry.revoke();
        assert!(attempt.load(Ordering::Acquire));
        assert!(experiment.set_paused(false).is_err());
        experiment.finish(Status::Stopped, true);
        assert_eq!(experiment.summary(false)["state"], "stopped");
        assert!(experiment.set_paused(true).is_err());
        assert!(!registry.running());
    }

    #[test]
    fn zeus_model_ab_experiment_adaptive_stop_archives_summary() {
        let runs = RunsStore::default();
        let owner = Owner {
            profile: ProfileId::from(1),
            work: None,
        };
        let experiment = test_experiment(0, owner, &runs);
        let failed_target = || Ok(json!({"runner_ok":true,"target_ok":false}));
        experiment.record_trial("baseline", 1, failed_target(), true);
        assert!(!experiment.should_stop_early());
        experiment.record_trial("baseline", 2, Ok(json!({"runner_ok":true})), true);
        experiment.record_trial("baseline", 3, Err("setup failed"), true);
        assert!(!experiment.should_stop_early());
        experiment.record_trial("treatment", 1, failed_target(), true);
        assert!(experiment.should_stop_early());
        experiment.finish(Status::Stopped, true);
        let scope = (owner.profile, owner.work);
        let stored = json!(runs.get(scope, &experiment.run_id).unwrap());
        assert_eq!(stored["kind"], "ab_experiment");
        let summary = &stored["summary"];
        assert_eq!(summary["seed"], 1);
        assert_eq!(summary["order"], "randomized");
        assert_eq!(summary["early_stop_reason"], "consecutive_failures");
        assert_eq!(summary["completed_trials"], 4);
        assert_eq!(summary["pending_trials"], 2);
        assert_eq!(
            summary["comparisons"],
            experiment.summary(false)["comparisons"]
        );
        let (archive, total) = runs.list_filtered(
            scope,
            RunFilters {
                kind: Some(Kind::AbExperiment),
                ..Default::default()
            },
            0,
            50,
        );
        assert_eq!(total, 1);
        assert_eq!(archive[0]["run_id"], experiment.run_id);
    }

    #[test]
    fn zeus_model_ab_experiment_stop_revokes_trial_and_keeps_registry_slot_until_restoration() {
        let registry = Experiments::default();
        let owner = Owner {
            profile: ProfileId::from(1),
            work: None,
        };
        let trial_attempt = Arc::new(AtomicBool::new(false));
        let runs = RunsStore::default();
        let make = |id| test_experiment(id, owner, &runs);
        let active = make(0);
        active.progress().trial_attempt = Some(trial_attempt.clone());
        registry.insert(active.clone()).unwrap();
        registry.revoke();
        assert!(trial_attempt.load(Ordering::Acquire));
        assert!(registry.insert(make(1)).is_err());
        assert_eq!(active.summary(false)["status"], "stopping");
        assert!(active.summary(false).get("raw_trials").is_none());
        active.finish(Status::Stopped, true);
        active.finish(Status::Failed, false);
        assert_eq!(active.summary(true)["restored"], true);
        assert_eq!(active.summary(true)["raw_trials"], json!([]));
        assert_eq!(runs.stats((owner.profile, owner.work))["ab_experiment"], 1);
        assert_eq!(
            json!(runs.get((owner.profile, owner.work), "r1").unwrap())["summary"]["status"],
            "stopped"
        );
        for id in 1..=MAX_EXPERIMENTS {
            let experiment = make(id);
            registry.insert(experiment.clone()).unwrap();
            experiment.finish(Status::Completed, true);
        }
        assert!(registry.get("0", owner).is_err());
        assert!(registry.get("1", owner).is_ok());
        assert!(registry
            .get(
                "1",
                Owner {
                    profile: ProfileId::from(2),
                    ..owner
                }
            )
            .is_err());
    }

    #[test]
    fn zeus_owner_mcp_bridge_zeus_model_ab_experiment_catalog_requires_full_and_confirm() {
        for (mode, available, control, expected) in [
            ("ask", true, true, false),
            ("always", true, true, false),
            ("full", false, true, false),
            ("full", true, false, false),
            ("full", true, true, true),
        ] {
            let catalog = super::super::owner_bridge_tool_catalog_for_permissions(
                Some(mode),
                available,
                control,
            );
            let definition = catalog.iter().find(|tool| tool["name"] == NAME);
            assert_eq!(definition.is_some(), expected);
            if let Some(definition) = definition {
                assert_eq!(definition["inputSchema"]["required"], json!(["op"]));
                assert_eq!(definition["annotations"]["readOnlyHint"], false);
                assert_eq!(definition["inputSchema"], super::definition().schema);
            }
        }
    }
}
