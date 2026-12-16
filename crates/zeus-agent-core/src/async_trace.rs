//! V1-ported native async causal graph and observation-loss taxonomy.
//!
//! Separates confirmed causal stack chains from speculative/unknown links and
//! explicitly classifies why unobserved data is missing (`cdp_boundary_limit`
//! vs `impl_loss` vs `depth_cap_hit` vs `dropped_segments`).

use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};

pub const MAX_INLINE_SEGMENTS: usize = 256;
pub const MAX_SEGMENTS: usize = 8192;
pub const DEFAULT_ASYNC_DEPTH: usize = 64;

static NEXT_EVENT_ID: AtomicU64 = AtomicU64::new(1);

fn next_event_id() -> String {
    format!("zeus-async-{}", NEXT_EVENT_ID.fetch_add(1, Ordering::Relaxed))
}

#[derive(Clone, Debug, Default, Eq, Hash, PartialEq)]
pub struct StackContext {
    pub target_id: Option<String>,
    pub session_id: Option<String>,
    pub execution_context_id: Option<String>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct ContinuationKey {
    pub stack_trace_id: String,
    pub debugger_id: Option<String>,
}

#[derive(Clone, Debug)]
pub struct PendingContinuation {
    pub stack_trace_id: String,
    pub debugger_id: Option<String>,
    pub child_event_id: Option<String>,
    pub nav_id: String,
    pub target_id: Option<String>,
    pub session_id: Option<String>,
    pub execution_context_id: Option<String>,
    pub collected_epoch_ms: u64,
    pub attempts: u8,
}

impl PendingContinuation {
    pub fn key(&self) -> ContinuationKey {
        ContinuationKey {
            stack_trace_id: self.stack_trace_id.clone(),
            debugger_id: self.debugger_id.clone(),
        }
    }
}

#[derive(Clone, Debug)]
pub enum ContinuationFailure {
    CdpEvictedOrUnavailable(String),
    UnsupportedMethod(String),
    CrossTargetUnavailable(String),
    Timeout(String),
    TransportOrRetryExhausted(String),
}

type ContinuationResult = Result<String, ContinuationFailure>;

enum ContinuationState {
    Pending(Vec<PendingContinuation>),
    Finished(ContinuationResult, u8),
}

#[derive(Eq, Hash, PartialEq)]
struct SegmentKey {
    nav_id: String,
    context: StackContext,
    description: Option<String>,
    frames: Vec<String>,
    parent_id: Option<String>,
    continuation: Option<ContinuationKey>,
}

fn safe_frame_url(raw: &Value) -> Option<String> {
    let url = url::Url::parse(raw.as_str()?).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    Some(format!("{}{}", url.origin().ascii_serialization(), url.path()))
}

#[derive(Default)]
pub struct AsyncEvidence {
    pub depth_enabled: bool,
    pub setup_status: Option<&'static str>,
    events: Vec<Value>,
    event_positions: HashMap<String, usize>,
    segments: HashMap<SegmentKey, String>,
    pending: Vec<PendingContinuation>,
    continuations: HashMap<ContinuationKey, ContinuationState>,
    unresolved_references: Vec<Value>,
    unresolved_cdp_count: usize,
    deduplicated: usize,
    dropped: usize,
    depth_cap_hit: usize,
    requests_without_async_stack: usize,
}

impl AsyncEvidence {
    pub fn new(depth_enabled: bool) -> Self {
        Self {
            depth_enabled,
            setup_status: Some(if depth_enabled { "available" } else { "unavailable" }),
            ..Self::default()
        }
    }

    pub fn record_stack(
        &mut self,
        stack: &Value,
        nav_id: &str,
        collected_epoch_ms: u64,
        context: Option<&StackContext>,
    ) -> Option<String> {
        let context = context.cloned().unwrap_or_default();
        if !stack["parent"].is_object() {
            self.requests_without_async_stack += 1;
        }
        self.record_chain(stack, nav_id, collected_epoch_ms, &context, true)
    }

    fn record_chain(
        &mut self,
        stack: &Value,
        nav_id: &str,
        collected_epoch_ms: u64,
        context: &StackContext,
        include_root: bool,
    ) -> Option<String> {
        fn inline_parent(segment: &Value) -> Option<&Value> {
            segment.get("parent").filter(|p| p.is_object())
        }

        let first = if include_root {
            Some(stack)
        } else {
            inline_parent(stack)
        };
        let mut chain = Vec::new();
        let mut cursor = first;
        while let Some(segment) = cursor {
            if chain.len() == MAX_INLINE_SEGMENTS {
                self.depth_cap_hit += 1;
                break;
            }
            chain.push(segment);
            cursor = inline_parent(segment);
        }

        let continuation = |segment: &Value| {
            segment.get("parentId").map(|id| PendingContinuation {
                stack_trace_id: id["id"].as_str().unwrap_or_default().to_owned(),
                debugger_id: id["debuggerId"].as_str().map(str::to_owned),
                child_event_id: None,
                nav_id: nav_id.to_owned(),
                target_id: context.target_id.clone(),
                session_id: context.session_id.clone(),
                execution_context_id: context.execution_context_id.clone(),
                collected_epoch_ms,
                attempts: 0,
            })
        };

        let mut staged = Vec::new();
        let mut references = Vec::new();
        let mut parent_id: Option<String> = None;

        for segment in chain.into_iter().rev() {
            let reference = continuation(segment);
            let frames: Vec<Value> = segment["callFrames"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|frame| {
                    json!({
                        "line": frame["lineNumber"].as_u64(),
                        "col": frame["columnNumber"].as_u64(),
                        "script_id": frame["scriptId"].as_str(),
                        "function_name": frame["functionName"].as_str(),
                        "url": safe_frame_url(&frame["url"]),
                    })
                })
                .collect();
            let frame_keys: Vec<String> = frames.iter().map(Value::to_string).collect();
            let key = SegmentKey {
                nav_id: nav_id.to_owned(),
                context: context.clone(),
                description: segment["description"].as_str().map(str::to_owned),
                frames: frame_keys,
                parent_id: parent_id.clone(),
                continuation: reference.as_ref().map(PendingContinuation::key),
            };
            let event_id = if let Some(existing) = self.segments.get(&key) {
                self.deduplicated += 1;
                existing.clone()
            } else {
                let id = next_event_id();
                let script_id = frames
                    .first()
                    .and_then(|f| f["script_id"].as_str());
                let row = json!({
                    "event_id": id,
                    "parent_event_id": parent_id,
                    "nav_id": nav_id,
                    "target_id": context.target_id,
                    "session_id": context.session_id,
                    "execution_context_id": context.execution_context_id,
                    "script_id": script_id,
                    "collected_epoch_ms": collected_epoch_ms,
                    "description": segment["description"].as_str(),
                    "sub_kind": "native_async_stack_segment",
                    "caller_stack": frames,
                    "causal_certainty": if parent_id.is_some() { "confirmed" } else { "unknown" },
                    "async_stack_source": "cdp_native",
                });
                staged.push((key, id.clone(), row));
                id
            };
            if let Some(mut r) = reference {
                r.child_event_id = Some(event_id.clone());
                references.push(r);
            }
            parent_id = Some(event_id);
        }

        if self.events.len() + staged.len() > MAX_SEGMENTS {
            self.dropped += staged.len();
            for mut r in references {
                if r.child_event_id
                    .as_ref()
                    .is_some_and(|id| !self.event_positions.contains_key(id))
                {
                    r.child_event_id = None;
                }
                self.enqueue_continuation(r);
            }
            return None;
        }
        for (key, id, row) in staged {
            self.event_positions.insert(id.clone(), self.events.len());
            self.segments.insert(key, id);
            self.events.push(row);
        }
        for r in references {
            self.enqueue_continuation(r);
        }
        parent_id
    }

    fn enqueue_continuation(&mut self, pending: PendingContinuation) {
        let key = pending.key();
        match self.continuations.get_mut(&key) {
            Some(ContinuationState::Pending(waiting)) => {
                if !waiting.iter().any(|o| {
                    o.child_event_id == pending.child_event_id && o.nav_id == pending.nav_id
                }) {
                    waiting.push(pending);
                }
            }
            Some(ContinuationState::Finished(result, attempts)) => {
                let (result, attempts) = (result.clone(), *attempts);
                self.finish_reference(pending, &result, attempts);
            }
            None => {
                self.pending.push(pending.clone());
                self.continuations
                    .insert(key, ContinuationState::Pending(vec![pending]));
            }
        }
    }

    pub fn take_pending_continuations(&mut self) -> Vec<PendingContinuation> {
        std::mem::take(&mut self.pending)
    }

    pub fn apply_resolved_continuation(
        &mut self,
        pending: PendingContinuation,
        result: Result<Value, ContinuationFailure>,
    ) {
        let key = pending.key();
        if !matches!(
            self.continuations.get(&key),
            Some(ContinuationState::Pending(_))
        ) {
            return;
        }
        let resolved = result.and_then(|stack| {
            let context = StackContext {
                target_id: pending.target_id.clone(),
                session_id: pending.session_id.clone(),
                execution_context_id: pending.execution_context_id.clone(),
            };
            self.record_chain(
                &stack,
                &pending.nav_id,
                pending.collected_epoch_ms,
                &context,
                true,
            )
            .ok_or_else(|| {
                ContinuationFailure::TransportOrRetryExhausted("segment_budget_exhausted".into())
            })
        });
        let Some(ContinuationState::Pending(waiting)) = self.continuations.insert(
            key,
            ContinuationState::Finished(resolved.clone(), pending.attempts),
        ) else {
            return;
        };
        for reference in waiting {
            self.finish_reference(reference, &resolved, pending.attempts);
        }
    }

    fn finish_reference(
        &mut self,
        pending: PendingContinuation,
        result: &ContinuationResult,
        attempts: u8,
    ) {
        match result {
            Ok(parent) => {
                let Some(child) = pending.child_event_id.as_deref() else {
                    return;
                };
                let mut ancestor = Some(parent.as_str());
                while let Some(id) = ancestor {
                    if id == child {
                        self.record_unresolved(pending, attempts, "cyclic_stack_trace_id", true);
                        return;
                    }
                    ancestor = self
                        .event_positions
                        .get(id)
                        .and_then(|&idx| self.events[idx]["parent_event_id"].as_str());
                }
                if let Some(&idx) = self.event_positions.get(child) {
                    let row = &mut self.events[idx];
                    row["parent_event_id"] = json!(parent);
                    row["causal_certainty"] = json!("confirmed");
                }
            }
            Err(error) => {
                let (reason, cdp) = match error {
                    ContinuationFailure::CdpEvictedOrUnavailable(r)
                    | ContinuationFailure::UnsupportedMethod(r)
                    | ContinuationFailure::CrossTargetUnavailable(r) => (r.as_str(), true),
                    ContinuationFailure::Timeout(r)
                    | ContinuationFailure::TransportOrRetryExhausted(r) => (r.as_str(), false),
                };
                self.record_unresolved(pending, attempts, reason, cdp);
            }
        }
    }

    fn record_unresolved(
        &mut self,
        pending: PendingContinuation,
        attempts: u8,
        reason: &str,
        cdp: bool,
    ) {
        self.unresolved_cdp_count += usize::from(cdp);
        self.unresolved_references.push(json!({
            "kind": "cdp_async_stack_continuation",
            "reference_id": pending.stack_trace_id,
            "debugger_id": pending.debugger_id,
            "child_event_id": pending.child_event_id,
            "nav_id": pending.nav_id,
            "attempts": attempts,
            "reason": reason,
            "category": if cdp { "cdp_boundary_limit" } else { "impl_loss" },
        }));
    }

    /// Walk strictly `confirmed` causal edges backward from `event_id`.
    /// Stops immediately if a node is `unknown` or a cycle is encountered.
    pub fn trace_confirmed_ancestors(&self, event_id: &str) -> Vec<Value> {
        let mut chain = Vec::new();
        let mut visited = HashSet::new();
        let mut cursor = Some(event_id);
        while let Some(id) = cursor {
            if !visited.insert(id.to_owned()) {
                break;
            }
            let Some(&idx) = self.event_positions.get(id) else {
                break;
            };
            let node = &self.events[idx];
            chain.push(node.clone());
            if node["causal_certainty"].as_str() != Some("confirmed") {
                break;
            }
            cursor = node["parent_event_id"].as_str();
        }
        chain
    }

    pub fn finalize(mut self) -> Value {
        for state in std::mem::take(&mut self.continuations).into_values() {
            if let ContinuationState::Pending(waiting) = state {
                for reference in waiting {
                    let attempts = reference.attempts;
                    self.record_unresolved(reference, attempts, "drain_not_completed", false);
                }
            }
        }
        let unresolved_stacks = self.unresolved_references.len();
        let mut reasons = vec![
            "promise_then_uses_native_stacks_only",
            "native_stacks_do_not_expose_callback_lifecycle_or_timer_delay",
            "callbacks_without_a_sampled_native_stack_are_unobserved",
        ];
        if let Some(status) = self.setup_status
            && status != "available"
        {
            reasons.push(status);
        }
        if unresolved_stacks > 0 {
            reasons.push("native_stack_continuation_unresolved");
        }
        let truncated = self.dropped > 0 || unresolved_stacks > 0 || self.depth_cap_hit > 0;
        let confirmed_count = self
            .events
            .iter()
            .filter(|e| e["causal_certainty"] == "confirmed")
            .count();
        let unknown_count = self.events.len().saturating_sub(confirmed_count);
        json!({
            "async_stack_source": if self.depth_enabled { "cdp_native" } else { "unavailable" },
            "cdp_async_depth": self.depth_enabled.then_some(DEFAULT_ASYNC_DEPTH),
            "truncated": truncated,
            "cdp_segments_retained": self.events.len(),
            "confirmed_count": confirmed_count,
            "unknown_count": unknown_count,
            "cdp_segments_deduplicated": self.deduplicated,
            "cdp_segments_dropped": self.dropped,
            "unresolved_stack_continuations": unresolved_stacks,
            "impl_loss": {
                "dropped_segments": self.dropped,
                "depth_cap_hit": self.depth_cap_hit,
                "unresolved_impl_count": unresolved_stacks.saturating_sub(self.unresolved_cdp_count),
            },
            "cdp_boundary_limits": {
                "requests_without_async_stack": self.requests_without_async_stack,
                "unresolved_cdp_count": self.unresolved_cdp_count,
            },
            "unresolved_references": self.unresolved_references,
            "unobserved_reasons": reasons,
            "segments": self.events,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separates_impl_loss_and_cdp_boundary_limits() {
        let mut ev = AsyncEvidence::new(true);
        let stack = json!({
            "callFrames": [{"functionName": "onStop", "url": "https://www.youtube.com/player.js", "lineNumber": 10, "columnNumber": 2, "scriptId": "1"}],
            "parent": {
                "description": "Promise.then",
                "callFrames": [{"functionName": "fetchWatch", "url": "https://www.youtube.com/app.js", "lineNumber": 42, "columnNumber": 8, "scriptId": "2"}],
                "parentId": {"id": "expired", "debuggerId": "dbg-1"}
            },
            "parentId": {"id": "slow", "debuggerId": "dbg-1"}
        });
        let leaf = ev.record_stack(&stack, "nav-1", 1000, None).unwrap();
        let chain = ev.trace_confirmed_ancestors(&leaf);
        assert_eq!(chain.len(), 2);
        assert_eq!(chain[0]["causal_certainty"], "confirmed");
        assert_eq!(chain[1]["causal_certainty"], "unknown");

        for p in ev.take_pending_continuations() {
            if p.stack_trace_id == "expired" {
                ev.apply_resolved_continuation(
                    p,
                    Err(ContinuationFailure::CdpEvictedOrUnavailable("evicted".into())),
                );
            } else {
                ev.apply_resolved_continuation(
                    p,
                    Err(ContinuationFailure::Timeout("timeout".into())),
                );
            }
        }
        let report = ev.finalize();
        assert_eq!(report["cdp_boundary_limits"]["unresolved_cdp_count"], 1);
        assert_eq!(report["impl_loss"]["unresolved_impl_count"], 1);
        let refs = report["unresolved_references"].as_array().unwrap();
        assert!(refs.iter().any(|r| r["reference_id"] == "expired" && r["category"] == "cdp_boundary_limit"));
        assert!(refs.iter().any(|r| r["reference_id"] == "slow" && r["category"] == "impl_loss"));
    }

    #[test]
    fn records_depth_cap_hit_on_deep_chains() {
        let mut ev = AsyncEvidence::new(true);
        let mut node = json!({"callFrames": [{"functionName": "root", "url": "https://example.com/a.js"}]});
        for i in 0..=MAX_INLINE_SEGMENTS {
            node = json!({
                "callFrames": [{"functionName": format!("f{i}"), "url": "https://example.com/a.js"}],
                "parent": node
            });
        }
        ev.record_stack(&node, "nav-deep", 2000, None);
        let report = ev.finalize();
        assert_eq!(report["impl_loss"]["depth_cap_hit"], 1);
        assert_eq!(report["truncated"], true);
    }
}
