//! V1-ported experimental design engine (`zeus_ab_experiment`):
//! - Deterministic seeded randomization (SplitMix64 + Fisher-Yates)
//! - Cartesian product parameter sweep (`sweep_params`, up to 4 dims / 16 arms)
//! - Adaptive early stopping (`stop_after_consecutive_failures`)
//! - Pause / resume / stop lifecycle & per-arm statistical summaries

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

pub const MAX_ARMS: usize = 16;
pub const MAX_TRIALS_PER_ARM: usize = 30;
pub const MAX_TOTAL_TRIALS: usize = 120;
pub const MAX_SWEEP_DIMENSIONS: usize = 4;
pub const MAX_CONSECUTIVE_FAILURES: u64 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrialOrder {
    Interleaved,
    Sequential,
    Randomized,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExperimentStatus {
    Running,
    Paused,
    Stopped,
    Completed,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ArmSpec {
    pub name: String,
    #[serde(default)]
    pub blocker_mode: Option<String>,
    #[serde(default)]
    pub params: Map<String, Value>,
    #[serde(default)]
    pub script: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TrialRecord {
    pub trial_index: usize,
    pub arm_name: String,
    pub epoch_ms: i64,
    pub ok: bool,
    pub metric_ms: Option<f64>,
    pub visibility_confounded: bool,
    pub error: Option<String>,
    pub detail: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExperimentPlan {
    pub experiment_id: String,
    pub tab_id: String,
    pub arms: Vec<ArmSpec>,
    pub trials_per_arm: usize,
    pub order: TrialOrder,
    pub seed: u64,
    pub stop_after_consecutive_failures: Option<u64>,
    pub metric_script: Option<String>,
    pub reload_between_trials: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExperimentState {
    pub plan: ExperimentPlan,
    pub schedule: Vec<usize>,
    pub cursor: usize,
    pub status: ExperimentStatus,
    pub consecutive_failures: u64,
    pub early_stop_reason: Option<String>,
    pub trials: Vec<TrialRecord>,
    pub started_at_ms: i64,
    pub updated_at_ms: i64,
}

struct SplitMix64(u64);

impl SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
}

pub fn expand_sweep_params(sweep: &Map<String, Value>) -> Result<Vec<ArmSpec>, String> {
    if sweep.is_empty() || sweep.len() > MAX_SWEEP_DIMENSIONS {
        return Err(format!(
            "sweep_params must have 1..={MAX_SWEEP_DIMENSIONS} dimensions"
        ));
    }
    let mut dims: Vec<(&String, Vec<Value>)> = Vec::with_capacity(sweep.len());
    let mut product: usize = 1;
    for (k, v) in sweep {
        let arr = v
            .as_array()
            .filter(|a| !a.is_empty() && a.len() <= MAX_ARMS)
            .ok_or_else(|| format!("sweep_params[{k}] must be a non-empty array"))?;
        product = product
            .checked_mul(arr.len())
            .filter(|&p| p <= MAX_ARMS)
            .ok_or_else(|| format!("sweep_params Cartesian product exceeds {MAX_ARMS} arms"))?;
        dims.push((k, arr.clone()));
    }
    dims.sort_by(|a, b| a.0.cmp(b.0));

    let mut combos: Vec<Map<String, Value>> = vec![Map::new()];
    for (key, values) in dims {
        let mut next = Vec::with_capacity(combos.len() * values.len());
        for base in &combos {
            for val in &values {
                let mut m = base.clone();
                m.insert(key.clone(), val.clone());
                next.push(m);
            }
        }
        combos = next;
    }

    Ok(combos
        .into_iter()
        .enumerate()
        .map(|(idx, params)| {
            let label = params
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join(",");
            let name = if label.len() <= 48 {
                label
            } else {
                format!("sweep_{}", idx + 1)
            };
            let blocker_mode = params
                .get("blocker_mode")
                .and_then(Value::as_str)
                .map(String::from);
            ArmSpec {
                name,
                blocker_mode,
                params,
                script: None,
            }
        })
        .collect())
}

pub fn build_schedule(arm_count: usize, trials_per_arm: usize, order: TrialOrder, seed: u64) -> Vec<usize> {
    let mut schedule = Vec::with_capacity(arm_count * trials_per_arm);
    match order {
        TrialOrder::Interleaved => {
            for _ in 0..trials_per_arm {
                for arm in 0..arm_count {
                    schedule.push(arm);
                }
            }
        }
        TrialOrder::Sequential => {
            for arm in 0..arm_count {
                for _ in 0..trials_per_arm {
                    schedule.push(arm);
                }
            }
        }
        TrialOrder::Randomized => {
            for _ in 0..trials_per_arm {
                for arm in 0..arm_count {
                    schedule.push(arm);
                }
            }
            let mut rng = SplitMix64(seed);
            for i in (1..schedule.len()).rev() {
                let j = (rng.next_u64() as usize) % (i + 1);
                schedule.swap(i, j);
            }
        }
    }
    schedule
}

impl ExperimentState {
    pub fn new(plan: ExperimentPlan, now_ms: i64) -> Result<Self, String> {
        if plan.arms.is_empty() || plan.arms.len() > MAX_ARMS {
            return Err(format!("arms must be 1..={MAX_ARMS}"));
        }
        if plan.trials_per_arm == 0 || plan.trials_per_arm > MAX_TRIALS_PER_ARM {
            return Err(format!("trials_per_arm must be 1..={MAX_TRIALS_PER_ARM}"));
        }
        if plan.arms.len() * plan.trials_per_arm > MAX_TOTAL_TRIALS {
            return Err(format!("total trials exceed {MAX_TOTAL_TRIALS}"));
        }
        if let Some(cap) = plan.stop_after_consecutive_failures
            && (cap == 0 || cap > MAX_CONSECUTIVE_FAILURES)
        {
            return Err(format!(
                "stop_after_consecutive_failures must be 1..={MAX_CONSECUTIVE_FAILURES}"
            ));
        }
        let schedule = build_schedule(plan.arms.len(), plan.trials_per_arm, plan.order, plan.seed);
        Ok(Self {
            plan,
            schedule,
            cursor: 0,
            status: ExperimentStatus::Running,
            consecutive_failures: 0,
            early_stop_reason: None,
            trials: Vec::new(),
            started_at_ms: now_ms,
            updated_at_ms: now_ms,
        })
    }

    pub fn next_arm(&self) -> Option<(usize, &ArmSpec)> {
        if self.status != ExperimentStatus::Running || self.cursor >= self.schedule.len() {
            return None;
        }
        let arm_idx = self.schedule[self.cursor];
        Some((self.cursor, &self.plan.arms[arm_idx]))
    }

    pub fn record_trial(&mut self, record: TrialRecord, now_ms: i64) {
        if record.ok {
            self.consecutive_failures = 0;
        } else {
            self.consecutive_failures += 1;
        }
        self.trials.push(record);
        self.cursor += 1;
        self.updated_at_ms = now_ms;

        if let Some(limit) = self.plan.stop_after_consecutive_failures
            && self.consecutive_failures >= limit
        {
            self.status = ExperimentStatus::Stopped;
            self.early_stop_reason = Some("consecutive_failures".into());
            return;
        }
        if self.cursor >= self.schedule.len() {
            self.status = ExperimentStatus::Completed;
        }
    }

    pub fn pause(&mut self, now_ms: i64) -> Result<(), String> {
        if self.status != ExperimentStatus::Running {
            return Err("experiment is not running".into());
        }
        self.status = ExperimentStatus::Paused;
        self.updated_at_ms = now_ms;
        Ok(())
    }

    pub fn resume(&mut self, now_ms: i64) -> Result<(), String> {
        if self.status != ExperimentStatus::Paused {
            return Err("experiment is not paused".into());
        }
        self.status = ExperimentStatus::Running;
        self.updated_at_ms = now_ms;
        Ok(())
    }

    pub fn stop(&mut self, now_ms: i64, reason: Option<String>) {
        if matches!(
            self.status,
            ExperimentStatus::Running | ExperimentStatus::Paused
        ) {
            self.status = ExperimentStatus::Stopped;
            self.early_stop_reason = reason.or_else(|| Some("user_stopped".into()));
            self.updated_at_ms = now_ms;
        }
    }

    pub fn summary(&self, include_raw_trials: bool) -> Value {
        let mut by_arm: BTreeMap<&str, Vec<&TrialRecord>> = BTreeMap::new();
        for arm in &self.plan.arms {
            by_arm.entry(arm.name.as_str()).or_default();
        }
        for t in &self.trials {
            by_arm.entry(t.arm_name.as_str()).or_default().push(t);
        }
        let mut arm_stats = Map::new();
        for (name, rows) in by_arm {
            let ok_count = rows.iter().filter(|r| r.ok).count();
            let confounded = rows.iter().filter(|r| r.visibility_confounded).count();
            let mut metrics: Vec<f64> = rows.iter().filter_map(|r| r.metric_ms).collect();
            metrics.sort_by(f64::total_cmp);
            let median = (!metrics.is_empty()).then(|| {
                let m = metrics.len() / 2;
                if metrics.len().is_multiple_of(2) {
                    (metrics[m - 1] + metrics[m]) / 2.0
                } else {
                    metrics[m]
                }
            });
            let mean = (!metrics.is_empty())
                .then(|| metrics.iter().sum::<f64>() / metrics.len() as f64);
            arm_stats.insert(
                name.to_owned(),
                json!({
                    "trials": rows.len(),
                    "ok_count": ok_count,
                    "failure_count": rows.len() - ok_count,
                    "visibility_confounded_count": confounded,
                    "median_metric_ms": median,
                    "mean_metric_ms": mean,
                }),
            );
        }
        let mut out = json!({
            "experiment_id": self.plan.experiment_id,
            "tab_id": self.plan.tab_id,
            "status": self.status,
            "order": self.plan.order,
            "seed": self.plan.seed,
            "total_trials": self.schedule.len(),
            "completed_trials": self.trials.len(),
            "pending_trials": self.schedule.len().saturating_sub(self.cursor),
            "consecutive_failures": self.consecutive_failures,
            "early_stop_reason": self.early_stop_reason,
            "arm_stats": arm_stats,
            "started_at_ms": self.started_at_ms,
            "updated_at_ms": self.updated_at_ms,
        });
        if include_raw_trials {
            out["trials"] = json!(self.trials);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cartesian_sweep_and_deterministic_seeded_randomization() {
        let mut sweep = Map::new();
        sweep.insert("blocker_mode".into(), json!(["baseline_default", "raw_mode"]));
        sweep.insert("delay_ms".into(), json!([0, 50]));
        let arms = expand_sweep_params(&sweep).unwrap();
        assert_eq!(arms.len(), 4);

        let s1 = build_schedule(4, 3, TrialOrder::Randomized, 42);
        let s2 = build_schedule(4, 3, TrialOrder::Randomized, 42);
        let s3 = build_schedule(4, 3, TrialOrder::Randomized, 99);
        assert_eq!(s1, s2);
        assert_ne!(s1, s3);
    }

    #[test]
    fn adaptive_stopping_and_pause_resume() {
        let plan = ExperimentPlan {
            experiment_id: "exp-1".into(),
            tab_id: "tab-1".into(),
            arms: vec![
                ArmSpec { name: "a".into(), blocker_mode: None, params: Map::new(), script: None },
                ArmSpec { name: "b".into(), blocker_mode: None, params: Map::new(), script: None },
            ],
            trials_per_arm: 3,
            order: TrialOrder::Interleaved,
            seed: 7,
            stop_after_consecutive_failures: Some(2),
            metric_script: None,
            reload_between_trials: false,
        };
        let mut state = ExperimentState::new(plan, 100).unwrap();
        state.pause(110).unwrap();
        assert!(state.next_arm().is_none());
        state.resume(120).unwrap();
        assert!(state.next_arm().is_some());

        for i in 0..2 {
            state.record_trial(
                TrialRecord {
                    trial_index: i,
                    arm_name: if i % 2 == 0 { "a" } else { "b" }.into(),
                    epoch_ms: 130 + i as i64,
                    ok: false,
                    metric_ms: None,
                    visibility_confounded: false,
                    error: Some("boom".into()),
                    detail: json!({}),
                },
                130 + i as i64,
            );
        }
        assert_eq!(state.status, ExperimentStatus::Stopped);
        assert_eq!(
            state.early_stop_reason.as_deref(),
            Some("consecutive_failures")
        );
        let summary = state.summary(false);
        assert_eq!(summary["completed_trials"], 2);
        assert_eq!(summary["pending_trials"], 4);
    }
}
