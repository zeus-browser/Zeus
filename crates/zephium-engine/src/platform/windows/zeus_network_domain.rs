//! WebView2 STA ownership for the shared CDP Network domain.
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use serde_json::json;
use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;
use windows::core::HSTRING;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Buffers {
    pub total: usize,
    pub resource: usize,
}

impl Buffers {
    fn max(self, other: Self) -> Self {
        Self {
            total: self.total.max(other.total),
            resource: self.resource.max(other.resource),
        }
    }

    fn covers(self, request: Self) -> bool {
        self.max(request) == self
    }
}

type Ready = Box<dyn FnOnce(bool)>;

struct Holder {
    buffers: Buffers,
    ready: RefCell<Option<Ready>>,
}

#[derive(Default)]
struct State {
    holders: Vec<Weak<Holder>>,
    applied: Option<Buffers>,
    pending: bool,
}

struct Network {
    core: ICoreWebView2,
    state: RefCell<State>,
}

thread_local! {
    static NETWORKS: RefCell<Vec<Rc<Network>>> = const { RefCell::new(Vec::new()) };
}

pub(super) struct NetworkLease {
    network: Rc<Network>,
    holder: Option<Rc<Holder>>,
}

impl NetworkLease {
    pub(super) fn acquire(core: &ICoreWebView2, buffers: Buffers) -> Self {
        let network = NETWORKS.with_borrow_mut(|networks| {
            if let Some(network) = networks.iter().find(|network| network.core == *core) {
                return network.clone();
            }
            let network = Rc::new(Network {
                core: core.clone(),
                state: RefCell::default(),
            });
            networks.push(network.clone());
            network
        });
        let holder = Rc::new(Holder {
            buffers,
            ready: RefCell::default(),
        });
        network
            .state
            .borrow_mut()
            .holders
            .push(Rc::downgrade(&holder));
        Self {
            network,
            holder: Some(holder),
        }
    }

    pub(super) fn enable(&self, ready: impl FnOnce(bool) + 'static) {
        let holder = self.holder.as_ref().expect("live Network lease");
        let network = self.network.clone();
        *holder.ready.borrow_mut() = Some(Box::new(ready));
        network.advance();
    }
}

impl Drop for NetworkLease {
    fn drop(&mut self) {
        self.holder.take();
        self.network.advance();
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Next {
    Idle,
    Retire,
    Disable,
    Enable(Buffers),
}

impl State {
    fn advance(&mut self) -> (Next, Vec<Ready>) {
        if self.pending {
            return (Next::Idle, Vec::new());
        }
        self.holders.retain(|holder| holder.strong_count() != 0);
        if self.holders.is_empty() {
            if self.applied.take().is_some() {
                self.pending = true;
                return (Next::Disable, Vec::new());
            }
            return (Next::Retire, Vec::new());
        }
        let mut ready = Vec::new();
        let mut requested: Option<Buffers> = None;
        for holder in self.holders.iter().filter_map(Weak::upgrade) {
            let mut callback = holder.ready.borrow_mut();
            if callback.is_none() {
                continue;
            }
            if self
                .applied
                .is_some_and(|applied| applied.covers(holder.buffers))
            {
                ready.extend(callback.take());
            } else {
                requested = Some(requested.unwrap_or_default().max(holder.buffers));
            }
        }
        if let Some(buffers) = requested {
            self.pending = true;
            // Keep the high-water mark until the last holder leaves.
            (
                Next::Enable(self.applied.unwrap_or_default().max(buffers)),
                ready,
            )
        } else {
            (Next::Idle, ready)
        }
    }

    fn completed(&mut self, buffers: Option<Buffers>, ok: bool) -> Vec<Ready> {
        self.pending = false;
        if ok {
            self.applied = buffers;
        }
        let mut failed = Vec::new();
        if buffers.is_some() && !ok {
            for holder in self.holders.iter().filter_map(Weak::upgrade) {
                if !self
                    .applied
                    .is_some_and(|applied| applied.covers(holder.buffers))
                {
                    failed.extend(holder.ready.borrow_mut().take());
                }
            }
        }
        failed
    }
}

impl Network {
    fn advance(self: &Rc<Self>) {
        let (next, ready) = self.state.borrow_mut().advance();
        match next {
            Next::Idle => {}
            Next::Retire => NETWORKS.with_borrow_mut(|networks| {
                networks.retain(|network| !Rc::ptr_eq(network, self));
            }),
            Next::Disable => self.dispatch(None),
            Next::Enable(buffers) => self.dispatch(Some(buffers)),
        }
        for done in ready {
            done(true);
        }
    }

    fn dispatch(self: &Rc<Self>, buffers: Option<Buffers>) {
        let (method, params) = match buffers {
            Some(buffers) if buffers != Buffers::default() => (
                "Network.enable",
                json!({"maxTotalBufferSize":buffers.total,"maxResourceBufferSize":buffers.resource}),
            ),
            Some(_) => ("Network.enable", json!({})),
            None => ("Network.disable", json!({})),
        };
        let network = self.clone();
        let handler =
            CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |status, data| {
                let ok = status.is_ok()
                    && serde_json::from_str::<serde_json::Value>(&data)
                        .is_ok_and(|reply| reply.is_object() && reply.get("error").is_none());
                network.completed(buffers, ok);
                Ok(())
            }));
        // SAFETY: leases, dispatch and replies all live on the owning WebView2 STA.
        if unsafe {
            self.core.CallDevToolsProtocolMethod(
                &HSTRING::from(method),
                &HSTRING::from(params.to_string()),
                &handler,
            )
        }
        .is_err()
        {
            self.completed(buffers, false);
        }
    }

    fn completed(self: &Rc<Self>, buffers: Option<Buffers>, ok: bool) {
        let failed = self.state.borrow_mut().completed(buffers, ok);
        for done in failed {
            done(false);
        }
        self.advance();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hold(state: &mut State, buffers: Buffers) -> Rc<Holder> {
        let holder = Rc::new(Holder {
            buffers,
            ready: RefCell::new(Some(Box::new(|_| {}))),
        });
        state.holders.push(Rc::downgrade(&holder));
        holder
    }

    #[test]
    fn zeus_developer_network_leases_raise_each_buffer_and_disable_only_after_the_final_release() {
        let mut state = State::default();
        let first = Buffers {
            total: 32,
            resource: 8,
        };
        let initial = hold(&mut state, first);
        assert_eq!(state.advance().0, Next::Enable(first));
        let numeric = hold(&mut state, Buffers::default());
        let next = hold(
            &mut state,
            Buffers {
                total: 64,
                resource: 4,
            },
        );
        assert_eq!(state.advance().0, Next::Idle);
        assert!(state.completed(Some(first), true).is_empty());
        let (command, ready) = state.advance();
        let grown = Buffers {
            total: 64,
            resource: 8,
        };
        assert_eq!(command, Next::Enable(grown));
        assert_eq!(ready.len(), 2);
        assert!(state.completed(Some(grown), true).is_empty());
        assert_eq!(state.advance().1.len(), 1);

        drop(next);
        drop(initial);
        assert_eq!(state.advance().0, Next::Idle);
        assert_eq!(state.applied, Some(grown));
        drop(numeric);
        assert_eq!(state.advance().0, Next::Disable);

        let replacement = hold(&mut state, first);
        assert_eq!(state.advance().0, Next::Idle);
        assert!(state.completed(None, true).is_empty());
        assert_eq!(state.advance().0, Next::Enable(first));
        drop(replacement);
        assert_eq!(state.advance().0, Next::Idle);
        assert!(state.completed(Some(first), true).is_empty());
        assert_eq!(state.advance().0, Next::Disable);
        assert!(state.completed(None, true).is_empty());
        assert_eq!(state.advance().0, Next::Retire);
    }

    #[test]
    fn zeus_developer_failed_network_growth_preserves_an_existing_lease() {
        let mut state = State::default();
        let original = hold(&mut state, Buffers::default());
        assert_eq!(state.advance().0, Next::Enable(Buffers::default()));
        state.completed(Some(Buffers::default()), true);
        assert_eq!(state.advance().1.len(), 1);

        let larger = Buffers {
            total: 64,
            resource: 16,
        };
        let upgrade = hold(&mut state, larger);
        assert_eq!(state.advance().0, Next::Enable(larger));
        assert_eq!(state.completed(Some(larger), false).len(), 1);
        drop(upgrade);
        assert_eq!(state.applied, Some(Buffers::default()));
        assert_eq!(state.advance().0, Next::Idle);
        drop(original);
        assert_eq!(state.advance().0, Next::Disable);
    }
}
