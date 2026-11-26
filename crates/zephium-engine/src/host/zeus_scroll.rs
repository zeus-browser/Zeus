//! Closed QA fixture scrolling on the Windows WebView2 STA. Rust owns the
//! capability; the fixture marker only fences a delayed renderer dispatch.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::json;
use zephium_core::ids::{ItemId, ProfileId};
use zephium_core::ports::engine::Partition;

use super::EngineHost;

const SCRIPT: &str = include_str!("zeus_scroll.js");
const MAX_DELTA_PX: u32 = 480;
const MAX_POSITION_PX: u32 = 10_000;
const MAX_RENDERER_LIFETIME: Duration = Duration::from_secs(5);
const FRESH: u8 = 0;
const APPLY_SUBMITTED: u8 = 1;
const RETIRED: u8 = 2;
static NEXT_SEQUENCE: AtomicU32 = AtomicU32::new(1);

#[derive(Clone, Copy)]
struct FixtureDocument {
    id: ItemId,
    profile: ProfileId,
    epoch: u64,
}

impl FixtureDocument {
    fn matches_committed_epoch(self, current: Option<u64>) -> bool {
        self.epoch != 0 && current == Some(self.epoch)
    }
}

/// Opaque local fixture identity. Clones share one native submission state.
/// This value contains no Work approval and never crosses IPC.
#[derive(Clone)]
pub struct ZeusScrollTarget {
    document: FixtureDocument,
    nonce: String,
    sequence: u32,
    state: Arc<AtomicU8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ZeusScrollResult {
    pub before_px: u32,
    pub after_px: u32,
}

fn fixture_url(url: &str) -> bool {
    matches!(
        url,
        "http://127.0.0.1:18718/control-scroll" | "http://localhost:18718/control-scroll"
    )
}

fn matches_fixture_partition(partition: Partition, profile: ProfileId) -> bool {
    matches!(partition, Partition::Default(owner) | Partition::Persistent(owner) if owner == profile)
}

fn fixture_nonce(response: &str) -> Option<String> {
    if response.len() != 34 {
        return None;
    }
    let token = serde_json::from_str::<String>(response).ok()?;
    (token.len() == 32
        && token
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)))
    .then_some(token)
}

fn scroll_result(response: &str, delta_px: i32) -> Option<ZeusScrollResult> {
    if response.len() > 20 {
        return None;
    }
    let [before_px, after_px] = serde_json::from_str::<[u32; 2]>(response).ok()?;
    if before_px > MAX_POSITION_PX
        || after_px > MAX_POSITION_PX
        || before_px.abs_diff(after_px) > delta_px.unsigned_abs() + 1
        || (after_px > before_px && delta_px < 0)
        || (after_px < before_px && delta_px > 0)
    {
        return None;
    }
    Some(ZeusScrollResult {
        before_px,
        after_px,
    })
}

fn valid_delta(delta_px: i32) -> bool {
    delta_px != 0 && delta_px.unsigned_abs() <= MAX_DELTA_PX
}

fn admit_apply(state: &AtomicU8, revoked: &AtomicBool, deadline: Instant) -> bool {
    !revoked.load(Ordering::Acquire)
        && Instant::now() < deadline
        && state
            .compare_exchange(FRESH, APPLY_SUBMITTED, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        && !revoked.load(Ordering::Acquire)
        && Instant::now() < deadline
}

fn renderer_expiry(now: Instant, wall_clock: SystemTime, deadline: Instant) -> Option<u64> {
    let remaining = deadline
        .checked_duration_since(now)?
        .min(MAX_RENDERER_LIFETIME);
    if remaining.is_zero() {
        return None;
    }
    let expiry = wall_clock
        .checked_add(remaining)?
        .duration_since(UNIX_EPOCH)
        .ok()?;
    let millis = u64::try_from(expiry.as_millis()).ok()?;
    (millis <= 9_007_199_254_740_991).then_some(millis)
}

enum FixtureOperation<'a> {
    Prepare,
    Apply {
        target: &'a ZeusScrollTarget,
        delta_px: i32,
        expires_at: u64,
    },
    Rollback(&'a ZeusScrollTarget),
}

impl FixtureOperation<'_> {
    fn script(self) -> String {
        let args = match self {
            Self::Prepare => json!(["prepare"]),
            Self::Apply {
                target,
                delta_px,
                expires_at,
            } => {
                json!(["apply", target.sequence, target.nonce, delta_px, expires_at])
            }
            Self::Rollback(target) => json!(["rollback", target.sequence, target.nonce]),
        };
        // The only substituted values are a closed operation, checked
        // numbers, and the fixture's validated 32-byte lowercase hex nonce.
        format!("(() => {{ const run = {SCRIPT}\nreturn run(...{args}); }})()")
    }
}

fn evaluate<R: Default + Send + 'static>(
    view: &wry::WebView,
    expected: FixtureDocument,
    require_presentation: bool,
    operation: FixtureOperation<'_>,
    admit: impl FnOnce() -> bool,
    decode: impl FnOnce(&str) -> R + Send + 'static,
    done: impl FnOnce(R) + Send + 'static,
) {
    let script = operation.script();
    let reply = Arc::new(Mutex::new(Some((decode, done))));
    let on_result = reply.clone();
    let dispatch = || {
        view.evaluate_script_with_callback(&script, move |response| {
            let on_host = on_result.clone();
            let accepted = super::try_with(move |host| {
                if let Some((decode, done)) = on_host.lock().ok().and_then(|mut slot| slot.take()) {
                    if host
                        .scroll_fixture(expected, require_presentation)
                        .is_some()
                    {
                        done(decode(&response));
                    } else {
                        done(R::default());
                    }
                }
            });
            if !accepted {
                if let Some((_, done)) = on_result.lock().ok().and_then(|mut slot| slot.take()) {
                    done(R::default());
                }
            }
        })
    };
    // Check revocation immediately on the STA before native script
    // submission. Renderer expiry and recovery cover an already-submitted
    // script, which this host can no longer synchronously retract.
    if !admit() || dispatch().is_err() {
        if let Some((_, done)) = reply.lock().ok().and_then(|mut slot| slot.take()) {
            done(R::default());
        }
    }
}

impl EngineHost {
    fn scroll_fixture(&self, expected: FixtureDocument, present: bool) -> Option<&wry::WebView> {
        if !matches_fixture_partition(*self.partitions.get(&expected.id)?, expected.profile) {
            return None;
        }
        let view = self.views.get(&expected.id)?;
        if present && (!view.presentable || !view.presentation_permit.load(Ordering::Acquire)) {
            return None;
        }
        if !expected.matches_committed_epoch(view.navigation.zeus_observe_committed_epoch()) {
            return None;
        }
        let (_, tracked) = view.navigation.committed_snapshot()?;
        if !fixture_url(&tracked)
            || crate::platform::windows::current_url(&view.view).as_deref()
                != Some(tracked.as_str())
            || !expected.matches_committed_epoch(view.navigation.zeus_observe_committed_epoch())
        {
            return None;
        }
        Some(&view.view)
    }

    pub(crate) fn zeus_scroll_prepare(
        &self,
        id: ItemId,
        profile: ProfileId,
        epoch: u64,
        done: impl FnOnce(Option<ZeusScrollTarget>) + Send + 'static,
    ) {
        let document = FixtureDocument { id, profile, epoch };
        let Some(view) = self.scroll_fixture(document, true) else {
            done(None);
            return;
        };
        evaluate(
            view,
            document,
            true,
            FixtureOperation::Prepare,
            || true,
            move |response| {
                let nonce = fixture_nonce(response)?;
                let sequence = NEXT_SEQUENCE
                    .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
                    .ok()?;
                Some(ZeusScrollTarget {
                    document,
                    nonce,
                    sequence,
                    state: Arc::new(AtomicU8::new(FRESH)),
                })
            },
            done,
        );
    }

    pub(crate) fn zeus_scroll_apply(
        &self,
        target: ZeusScrollTarget,
        delta_px: i32,
        revoked: Arc<AtomicBool>,
        deadline: Instant,
        done: impl FnOnce(Option<ZeusScrollResult>) + Send + 'static,
    ) {
        let Some(view) = self
            .scroll_fixture(target.document, true)
            .filter(|_| valid_delta(delta_px))
        else {
            done(None);
            return;
        };
        let Some(expires_at) = renderer_expiry(Instant::now(), SystemTime::now(), deadline) else {
            done(None);
            return;
        };
        let still_active = revoked.clone();
        evaluate(
            view,
            target.document,
            true,
            FixtureOperation::Apply {
                target: &target,
                delta_px,
                expires_at,
            },
            || admit_apply(&target.state, &revoked, deadline),
            move |response| {
                (!still_active.load(Ordering::Acquire) && Instant::now() < deadline)
                    .then(|| scroll_result(response, delta_px))
                    .flatten()
            },
            done,
        );
    }

    pub(crate) fn zeus_scroll_rollback(
        &self,
        target: ZeusScrollTarget,
        done: impl FnOnce(bool) + Send + 'static,
    ) {
        if target.state.swap(RETIRED, Ordering::AcqRel) != APPLY_SUBMITTED {
            done(false);
            return;
        }
        // A document may safely be restored when still resident but hidden
        // after a selection/focus change. No replacement view can qualify.
        let Some(view) = self.scroll_fixture(target.document, false) else {
            done(false);
            return;
        };
        evaluate(
            view,
            target.document,
            false,
            FixtureOperation::Rollback(&target),
            || true,
            |response| response == "true",
            done,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zeus_scroll_accepts_only_exact_inert_fixture_locations() {
        assert!(fixture_url("http://127.0.0.1:18718/control-scroll"));
        assert!(fixture_url("http://localhost:18718/control-scroll"));
        for refused in [
            "http://127.0.0.1:18718/",
            "http://localhost:18718/control-scroll?other",
            "http://localhost:18718/control-scroll#other",
            "http://username@localhost:18718/control-scroll",
            "https://127.0.0.1:18718/control-scroll",
            "http://127.0.0.1:8080/control-scroll",
            "http://[::1]:18718/control-scroll",
            "http://localhost.example.test:18718/control-scroll",
        ] {
            assert!(!fixture_url(refused));
        }
    }

    #[test]
    fn zeus_scroll_refuses_private_and_other_profile_partitions() {
        let owner = ProfileId::generate();
        let other = ProfileId::generate();
        assert!(matches_fixture_partition(Partition::Default(owner), owner));
        assert!(matches_fixture_partition(
            Partition::Persistent(owner),
            owner
        ));
        assert!(!matches_fixture_partition(
            Partition::Ephemeral(owner),
            owner
        ));
        assert!(!matches_fixture_partition(Partition::Default(other), owner));
    }

    #[test]
    fn zeus_scroll_refuses_invalid_or_replaced_document_epochs() {
        let mut document = FixtureDocument {
            id: ItemId::generate(),
            profile: ProfileId::generate(),
            epoch: 7,
        };
        assert!(document.matches_committed_epoch(Some(7)));
        assert!(!document.matches_committed_epoch(Some(8)));
        assert!(!document.matches_committed_epoch(None));
        document.epoch = 0;
        assert!(!document.matches_committed_epoch(Some(0)));
    }

    #[test]
    fn zeus_scroll_accepts_only_bounded_protocol_values() {
        assert!(valid_delta(480) && valid_delta(-480));
        assert!(!valid_delta(i32::MIN) && !valid_delta(0) && !valid_delta(481));
        assert!(fixture_nonce(r#""0123456789abcdef0123456789abcdef""#).is_some());
        assert!(fixture_nonce(r#""/123456789abcdef0123456789abcdef""#).is_none());
        assert_eq!(
            scroll_result("[400,0]", -480),
            Some(ZeusScrollResult {
                before_px: 400,
                after_px: 0
            })
        );
        assert!(scroll_result("[1,0]", 480).is_none());
        assert!(scroll_result("[0,481]", 10).is_none());
        assert!(scroll_result("[0,0,\"content\"]", 1).is_none());
    }

    #[test]
    fn zeus_scroll_renderer_deadline_is_short_and_refuses_expired_authority() {
        let now = Instant::now();
        let wall = UNIX_EPOCH + Duration::from_secs(100);
        assert_eq!(renderer_expiry(now, wall, now), None);
        assert_eq!(
            renderer_expiry(now, wall, now + Duration::from_millis(750)),
            Some(100_750)
        );
        assert_eq!(
            renderer_expiry(now, wall, now + Duration::from_secs(60)),
            Some(105_000)
        );
    }

    #[test]
    fn zeus_scroll_host_admission_is_one_use_and_refuses_revoked_or_retired_work() {
        let state = AtomicU8::new(FRESH);
        let revoked = AtomicBool::new(true);
        let deadline = Instant::now() + Duration::from_secs(60);
        assert!(!admit_apply(&state, &revoked, deadline));
        assert_eq!(state.load(Ordering::Acquire), FRESH);
        revoked.store(false, Ordering::Release);
        assert!(!admit_apply(&state, &revoked, Instant::now()));
        assert!(admit_apply(&state, &revoked, deadline));
        assert!(!admit_apply(&state, &revoked, deadline));
        assert_eq!(state.swap(RETIRED, Ordering::AcqRel), APPLY_SUBMITTED);
        assert!(!admit_apply(&state, &revoked, deadline));
    }
}
