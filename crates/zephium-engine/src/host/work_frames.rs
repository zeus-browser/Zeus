//! Latest person-facing frame per hosted Work page. Written on the main
//! thread after native captures, read by the application port. Frames are
//! replaced in place and dropped with their resource; nothing here is
//! model-visible or persisted.
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, OnceLock};
use zephium_agentic::{ContextId, WorkBrowserFrame};

#[derive(Default)]
struct WorkFrameStore {
    frames: HashMap<ContextId, Arc<WorkBrowserFrame>>,
    order: VecDeque<ContextId>,
}

impl WorkFrameStore {
    fn store(&mut self, id: ContextId, frame: WorkBrowserFrame) {
        if self.frames.contains_key(&id) {
            self.order.retain(|stored| *stored != id);
        } else if self.frames.len() >= zephium_agentic::MAX_LIVE_CONTEXTS {
            let oldest = self
                .order
                .pop_front()
                .expect("full store has an oldest frame");
            self.frames.remove(&oldest);
        }
        self.frames.insert(id, Arc::new(frame));
        self.order.push_back(id);
    }

    fn clear(&mut self, id: ContextId) {
        if self.frames.remove(&id).is_some() {
            self.order.retain(|stored| *stored != id);
        }
    }
}

fn frames() -> &'static Mutex<WorkFrameStore> {
    static FRAMES: OnceLock<Mutex<WorkFrameStore>> = OnceLock::new();
    FRAMES.get_or_init(Mutex::default)
}

pub(crate) fn store(id: ContextId, frame: WorkBrowserFrame) {
    if let Ok(mut store) = frames().lock() {
        store.store(id, frame);
    }
}

pub(crate) fn latest(id: ContextId) -> Option<Arc<WorkBrowserFrame>> {
    frames().lock().ok()?.frames.get(&id).cloned()
}

pub(crate) fn clear(id: ContextId) {
    if let Ok(mut store) = frames().lock() {
        store.clear(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_store_evicts_oldest_write_and_keeps_the_newest_frame() {
        let mut store = WorkFrameStore::default();
        let ids: Vec<_> = (0..=zephium_agentic::MAX_LIVE_CONTEXTS)
            .map(|_| ContextId::generate())
            .collect();
        let frame = |generation| WorkBrowserFrame {
            generation,
            width: 1,
            height: 1,
            png: Arc::default(),
        };
        for &id in &ids[..ids.len() - 1] {
            store.store(id, frame(1));
        }
        // Replacing a frame makes its write recent without evicting a peer.
        store.store(ids[0], frame(2));
        assert!(store.frames.contains_key(&ids[1]));

        let newest = *ids.last().unwrap();
        store.store(newest, frame(3));
        assert_eq!(store.frames.len(), zephium_agentic::MAX_LIVE_CONTEXTS);
        assert!(!store.frames.contains_key(&ids[1]));
        assert_eq!(store.frames[&ids[0]].generation, 2);
        assert_eq!(store.frames[&newest].generation, 3);
    }
}
