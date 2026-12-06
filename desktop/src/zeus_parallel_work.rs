use serde_json::Value;
use std::{
    collections::HashMap,
    future::Future,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use tokio::task::JoinSet;

pub const MAX_WORK_SUBTASKS: usize = 24;
pub const MAX_PARALLEL_WORKERS: usize = 6;
pub const DEFAULT_PARALLEL_WORKERS: usize = 4;

pub struct WorkSubtaskSpec {
    pub subtask_id: String,
    pub tab_id: Option<String>,
    pub objective: String,
}

pub struct InheritedSafetyPolicy {
    pub profile_id: String,
    pub native_diagnostics: String,
    pub native_control: String,
    pub block_cookies_passwords_payments: bool,
}

impl InheritedSafetyPolicy {
    pub fn validate_for_subtask(&self) -> Result<(), String> {
        if !self.block_cookies_passwords_payments {
            return Err("Work subtasks must block cookies, passwords, and payments".into());
        }
        if self.profile_id.trim().is_empty() {
            return Err("Work subtasks require a non-empty profile_id".into());
        }
        Ok(())
    }
}

pub struct SubtaskOutcome {
    pub subtask_id: String,
    pub tab_id: Option<String>,
    pub status: SubtaskStatus,
    pub duration_ms: u64,
    pub output: Option<Value>,
    pub error: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SubtaskStatus {
    Succeeded,
    Failed,
    Cancelled,
}

pub struct ParallelBatchReport {
    pub total: usize,
    pub workers_used: usize,
    pub succeeded: usize,
    pub failed: usize,
    pub cancelled: usize,
    pub results: Vec<SubtaskOutcome>,
}

pub struct ParallelWorkScheduler;

impl ParallelWorkScheduler {
    /// Runners should keep async work inside their returned future so dropping
    /// it on Stop also cancels that work.
    pub async fn execute<F, Fut>(
        subtasks: Vec<WorkSubtaskSpec>,
        requested_workers: Option<usize>,
        persisted_workers_pref: Option<&str>,
        policy: InheritedSafetyPolicy,
        stop_flag: Arc<AtomicBool>,
        runner: F,
    ) -> Result<ParallelBatchReport, String>
    where
        F: Fn(WorkSubtaskSpec, &InheritedSafetyPolicy, Arc<AtomicBool>) -> Fut
            + Send
            + Sync
            + 'static,
        Fut: Future<Output = Result<Value, String>> + Send + 'static,
    {
        let total = subtasks.len();
        if !(1..=MAX_WORK_SUBTASKS).contains(&total) {
            return Err(format!(
                "Work batch requires 1 to {MAX_WORK_SUBTASKS} subtasks, got {total}"
            ));
        }
        policy.validate_for_subtask()?;
        let workers = requested_workers
            .unwrap_or_else(|| {
                zephium_core::preferences::work_parallel_workers(persisted_workers_pref)
            })
            .clamp(1, MAX_PARALLEL_WORKERS);

        let policy = Arc::new(policy);
        let runner = Arc::new(runner);
        let mut results: Vec<_> = subtasks
            .iter()
            .map(|subtask| SubtaskOutcome {
                subtask_id: subtask.subtask_id.clone(),
                tab_id: subtask.tab_id.clone(),
                status: SubtaskStatus::Cancelled,
                duration_ms: 0,
                output: None,
                error: None,
            })
            .collect();
        let mut queued = subtasks.into_iter().enumerate();
        let mut active = JoinSet::new();
        let mut slots = HashMap::new();
        let mut workers_used = 0;
        // AtomicBool stores do not wake async tasks. Check Stop independently
        // of runner progress, including when all runners are pending.
        let mut stop_check = tokio::time::interval(Duration::from_millis(5));
        stop_check.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        loop {
            while active.len() < workers && !stop_flag.load(Ordering::SeqCst) {
                let Some((index, subtask)) = queued.next() else {
                    break;
                };
                let policy = Arc::clone(&policy);
                let stop = Arc::clone(&stop_flag);
                let runner = Arc::clone(&runner);
                let task = active.spawn(async move {
                    if stop.load(Ordering::SeqCst) {
                        return None;
                    }
                    let result = runner(subtask, &policy, Arc::clone(&stop)).await;
                    (!stop.load(Ordering::SeqCst)).then_some(result)
                });
                slots.insert(task.id(), (index, Instant::now()));
                workers_used = workers_used.max(active.len());
            }
            if active.is_empty() {
                break;
            }
            let joined = if stop_flag.load(Ordering::SeqCst) {
                active.abort_all();
                active.join_next_with_id().await
            } else {
                tokio::select! {
                    joined = active.join_next_with_id() => joined,
                    _ = stop_check.tick() => continue,
                }
            };
            if let Some(joined) = joined {
                let (id, result) = match joined {
                    Ok((id, result)) => (id, result),
                    Err(error) if error.is_cancelled() => (error.id(), None),
                    Err(error) => (error.id(), Some(Err("Work subtask runner panicked".into()))),
                };
                let (index, started) = slots.remove(&id).expect("active subtask slot");
                let outcome = &mut results[index];
                outcome.duration_ms = elapsed_ms(started);
                match result {
                    Some(Ok(output)) => {
                        outcome.status = SubtaskStatus::Succeeded;
                        outcome.output = Some(output);
                    }
                    Some(Err(error)) => {
                        outcome.status = SubtaskStatus::Failed;
                        outcome.error = Some(error);
                    }
                    None => {}
                }
            }
        }
        let mut report = ParallelBatchReport {
            total,
            workers_used,
            succeeded: 0,
            failed: 0,
            cancelled: 0,
            results,
        };
        for outcome in &report.results {
            match outcome.status {
                SubtaskStatus::Succeeded => report.succeeded += 1,
                SubtaskStatus::Failed => report.failed += 1,
                SubtaskStatus::Cancelled => report.cancelled += 1,
            }
        }
        Ok(report)
    }
}

fn elapsed_ms(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{future, sync::atomic::AtomicUsize};
    use tokio::sync::Semaphore;

    fn subtasks(count: usize) -> Vec<WorkSubtaskSpec> {
        (0..count)
            .map(|index| WorkSubtaskSpec {
                subtask_id: index.to_string(),
                tab_id: Some(format!("tab-{index}")),
                objective: format!("Objective {index}"),
            })
            .collect()
    }

    fn policy() -> InheritedSafetyPolicy {
        InheritedSafetyPolicy {
            profile_id: "profile".into(),
            native_diagnostics: "ask".into(),
            native_control: "confirm".into(),
            block_cookies_passwords_payments: true,
        }
    }

    #[tokio::test]
    async fn zeus_parallel_work_enforces_worker_cap_and_subtask_limit() {
        for count in [0, MAX_WORK_SUBTASKS + 1] {
            let result = ParallelWorkScheduler::execute(
                subtasks(count),
                None,
                None,
                policy(),
                Arc::default(),
                |_, _, _| async { panic!("invalid batch admitted") },
            )
            .await;
            assert!(result.err().unwrap().contains(&format!("got {count}")));
        }

        for (requested, preference, expected) in [
            (None, None, DEFAULT_PARALLEL_WORKERS),
            (None, Some("6"), 6),
            (Some(99), None, MAX_PARALLEL_WORKERS),
            (Some(0), Some("6"), 1),
        ] {
            let running = Arc::new(AtomicUsize::new(0));
            let peak = Arc::new(AtomicUsize::new(0));
            let report = ParallelWorkScheduler::execute(
                subtasks(12),
                requested,
                preference,
                policy(),
                Arc::default(),
                {
                    let running = Arc::clone(&running);
                    let peak = Arc::clone(&peak);
                    move |subtask, policy, _| {
                        assert_eq!(policy.profile_id, "profile");
                        assert_eq!(policy.native_diagnostics, "ask");
                        assert_eq!(policy.native_control, "confirm");
                        assert!(policy.block_cookies_passwords_payments);
                        let running = Arc::clone(&running);
                        let peak = Arc::clone(&peak);
                        async move {
                            let concurrent = running.fetch_add(1, Ordering::SeqCst) + 1;
                            peak.fetch_max(concurrent, Ordering::SeqCst);
                            if subtask.subtask_id == "0" {
                                tokio::time::sleep(Duration::from_millis(10)).await;
                            } else {
                                tokio::task::yield_now().await;
                            }
                            running.fetch_sub(1, Ordering::SeqCst);
                            if subtask.subtask_id == "3" {
                                return Err("worker failed".into());
                            }
                            Ok(Value::String(subtask.objective))
                        }
                    }
                },
            )
            .await
            .unwrap();
            assert_eq!(report.workers_used, expected);
            assert!((expected.min(2)..=expected).contains(&peak.load(Ordering::SeqCst)));
            assert_eq!(
                (
                    report.total,
                    report.succeeded,
                    report.failed,
                    report.cancelled
                ),
                (12, 11, 1, 0)
            );
            for (index, result) in report.results.iter().enumerate() {
                assert_eq!(result.subtask_id, index.to_string());
                assert_eq!(result.tab_id, Some(format!("tab-{index}")));
                if index == 3 {
                    assert_eq!(result.status, SubtaskStatus::Failed);
                    assert_eq!(result.error.as_deref(), Some("worker failed"));
                } else {
                    assert_eq!(result.status, SubtaskStatus::Succeeded);
                    assert_eq!(
                        result.output,
                        Some(Value::String(format!("Objective {index}")))
                    );
                }
            }
        }
    }

    #[tokio::test]
    async fn zeus_parallel_work_parent_stop_cancels_all_workers_immediately() {
        struct DropSignal(Arc<AtomicUsize>);
        impl Drop for DropSignal {
            fn drop(&mut self) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }

        let stop = Arc::new(AtomicBool::new(false));
        let started = Arc::new(Semaphore::new(0));
        let dropped = Arc::new(AtomicUsize::new(0));
        let batch = ParallelWorkScheduler::execute(
            subtasks(12),
            Some(2),
            None,
            policy(),
            Arc::clone(&stop),
            {
                let started = Arc::clone(&started);
                let dropped = Arc::clone(&dropped);
                let stop = Arc::clone(&stop);
                move |subtask, _, worker_stop| {
                    assert!(Arc::ptr_eq(&stop, &worker_stop));
                    let started = Arc::clone(&started);
                    let dropped = Arc::clone(&dropped);
                    async move {
                        if subtask.subtask_id == "0" {
                            return Ok(Value::Bool(true));
                        }
                        let _signal = DropSignal(dropped);
                        started.add_permits(1);
                        future::pending().await
                    }
                }
            },
        );
        let stop_after_admission = async {
            started.acquire_many(2).await.unwrap().forget();
            stop.store(true, Ordering::SeqCst);
        };
        let (report, _) = tokio::time::timeout(Duration::from_secs(1), async {
            tokio::join!(batch, stop_after_admission)
        })
        .await
        .expect("Stop must cancel pending runners");
        let report = report.unwrap();
        assert_eq!(dropped.load(Ordering::SeqCst), 2);
        assert_eq!(
            (report.succeeded, report.failed, report.cancelled),
            (1, 0, 11)
        );
        assert_eq!(report.results[0].status, SubtaskStatus::Succeeded);
        assert!(report.results[1..]
            .iter()
            .all(|result| result.status == SubtaskStatus::Cancelled));
        assert!(report.results[3..]
            .iter()
            .all(|result| result.duration_ms == 0));
    }

    #[tokio::test]
    async fn zeus_parallel_work_enforces_inherited_safety_policy() {
        for (profile_id, block, expected) in [
            ("", false, "must block"),
            ("profile", false, "must block"),
            (" ", true, "non-empty profile_id"),
        ] {
            let mut inherited = policy();
            inherited.profile_id = profile_id.into();
            inherited.block_cookies_passwords_payments = block;
            inherited.native_diagnostics = "full".into();
            let calls = Arc::new(AtomicUsize::new(0));
            let result = ParallelWorkScheduler::execute(
                subtasks(1),
                None,
                None,
                inherited,
                Arc::default(),
                {
                    let calls = Arc::clone(&calls);
                    move |_, _, _| {
                        calls.fetch_add(1, Ordering::SeqCst);
                        async { Ok(Value::Null) }
                    }
                },
            )
            .await;
            assert!(result.err().unwrap().contains(expected));
            assert_eq!(calls.load(Ordering::SeqCst), 0);
        }
    }
}
