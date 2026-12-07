//! One worker with one pending lookup and script encoding job per tab.
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex};

use zephium_core::ids::ItemId;

type MainJob = Box<dyn FnOnce() + Send>;
type Job = Box<dyn FnOnce() -> Option<MainJob> + Send>;

#[derive(Default)]
struct QueueState {
    pending: HashMap<ItemId, Job>,
    order: VecDeque<ItemId>,
    unkeyed: VecDeque<Job>,
    closed: bool,
}

pub(super) struct StyleWorker {
    queue: Arc<(Mutex<QueueState>, Condvar)>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl StyleWorker {
    pub(super) fn new(dispatch: crate::MainThreadDispatch) -> std::io::Result<Self> {
        let queue = Arc::new((Mutex::new(QueueState::default()), Condvar::new()));
        let worker_queue = queue.clone();
        let thread = std::thread::Builder::new()
            .name("blocker-styles".into())
            .spawn(move || {
                let (state, ready) = &*worker_queue;
                loop {
                    let job = {
                        let mut state = ready
                            .wait_while(state.lock().unwrap(), |state| {
                                state.order.is_empty() && state.unkeyed.is_empty() && !state.closed
                            })
                            .unwrap();
                        if let Some(key) = state.order.pop_front() {
                            state.pending.remove(&key).expect("queued key has a job")
                        } else if let Some(job) = state.unkeyed.pop_front() {
                            job
                        } else {
                            break;
                        }
                    };
                    if let Ok(Some(completion)) =
                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(job))
                    {
                        let _ = dispatch(completion);
                    }
                }
            })?;
        Ok(Self {
            queue,
            thread: Some(thread),
        })
    }
    // Generic pulls own a separate delivery slot and must not replace a
    // document style job for the same tab.
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    pub(super) fn submit(&self, job: impl FnOnce() -> Option<MainJob> + Send + 'static) {
        let (state, ready) = &*self.queue;
        state.lock().unwrap().unkeyed.push_back(Box::new(job));
        ready.notify_one();
    }

    pub(super) fn submit_document(
        &self,
        key: ItemId,
        priority: bool,
        job: impl FnOnce() -> Option<MainJob> + Send + 'static,
    ) {
        let (state, ready) = &*self.queue;
        let replaced = {
            let mut state = state.lock().unwrap();
            let replaced = state.pending.insert(key, Box::new(job));
            if priority {
                if replaced.is_some() {
                    state.order.retain(|queued| *queued != key);
                }
                state.order.push_front(key);
            } else if replaced.is_none() {
                state.order.push_back(key);
            }
            replaced
        };
        ready.notify_one();
        // Dropping a Delivery can dispatch a refresh that submits again.
        drop(replaced);
    }
}
impl Drop for StyleWorker {
    fn drop(&mut self) {
        let (state, ready) = &*self.queue;
        state.lock().unwrap().closed = true;
        ready.notify_all();
        // Jobs contain pure bounded lookup/encoding and never wait for the UI.
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    };
    use std::time::Duration;

    #[test]
    fn preparation_and_native_completion_have_different_thread_owners() {
        let owner = std::thread::current().id();
        let (send, receive) = mpsc::sync_channel::<MainJob>(1);
        let worker = StyleWorker::new(Arc::new(move |job| send.try_send(job).is_ok())).unwrap();
        let completed = Arc::new(AtomicBool::new(false));
        let observed = completed.clone();
        worker.submit_document(ItemId::generate(), false, move || {
            assert_ne!(std::thread::current().id(), owner);
            Some(Box::new(move || {
                assert_eq!(std::thread::current().id(), owner);
                observed.store(true, Ordering::Release);
            }))
        });
        let completion = receive.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(!completed.load(Ordering::Acquire));
        completion();
        assert!(completed.load(Ordering::Acquire));
    }

    #[test]
    fn burst_drains_with_latest_job_per_tab_and_priority_first() {
        let (started, await_start) = mpsc::channel();
        let (unblock, blocked) = mpsc::channel();
        let (executed, results) = mpsc::channel();
        let worker = StyleWorker::new(Arc::new(|_| true)).unwrap();
        worker.submit_document(ItemId::generate(), false, move || {
            started.send(()).unwrap();
            blocked.recv_timeout(Duration::from_secs(5)).unwrap();
            None
        });
        await_start.recv_timeout(Duration::from_secs(2)).unwrap();

        let submit = |key, priority, value| {
            let executed = executed.clone();
            worker.submit_document(key, priority, move || {
                executed.send(value).unwrap();
                None
            });
        };
        let ids: Vec<_> = (0..64).map(|_| ItemId::generate()).collect();
        for (index, &id) in ids.iter().enumerate() {
            submit(id, false, index);
        }
        submit(ids[12], false, 100);
        submit(ids[63], true, 101);
        submit(ItemId::generate(), true, 102);

        unblock.send(()).unwrap();
        drop(worker);
        drop(executed);
        let expected: Vec<_> = [102, 101]
            .into_iter()
            .chain((0..63).map(|index| if index == 12 { 100 } else { index }))
            .collect();
        assert_eq!(results.into_iter().collect::<Vec<_>>(), expected);
    }
}
