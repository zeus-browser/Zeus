# Zeus Developer Agent — Work-owned native witness recheck

**2026-11-16. State: `QA_READ_ONLY_PREFLIGHT_INTERNAL`, not Observe Start.**

The earlier [independent Shell and WebView2 witness sources](WORK_DEVELOPER_NATIVE_DOCUMENT_WITNESS_20261116.md)
are now queried by the dormant native Work owner. This is **read-only**.
No content collection, external IPC, model access, CDP debugger, password
flow, additional WebView2 or browser restarts were introduced.

## Implemented

- `desktop/src/work_product.rs::WorkProductState::developer_observe_preflight`
  owns an internal Rust-only entrypoint. It reuses the **same engine Arc**
  as the Work provider, not another browser or profile.
  The Work operation registry must report both AI and Work enabled, no
  pending preference change, and no shutdown **both before and after** the
  asynchronous witness queries.
- `desktop/src/zeus_work_observe.rs::preflight_selected` gathers:
  1. Fresh Shell selected ordinary Browse scope (profile, space, tab, window)
  2. Exact matching native WebView2 committed-document witness
  3. Fresh Shell scope, required equal to the first
  4. Fresh native witness, required equal to the first
  5. One last Shell scope, required equal to both previous scopes
- Both event sources use their existing queues; every reply has a **350ms
  bounded individual timeout**, and an unavailable/poisoned/pending result
  returns `None`. No synchronous blocking occurs on the async Work thread.
- The Work-owned `stop` and `invalidate_if_changed` increment a monotonic
  revocation serial; a Stop or native invalidation while any of these
  asynchronous requests is in flight refuses the final candidate. On
  sequence overflow it fails permanently closed.
- The result is a typed `BrowseDocument` in *internal Rust* only. The engine
  currently has **one** process-global committed native epoch, so
  `navigation_epoch` and `document_generation` carry the *same* source fact.
  This is stated explicitly, not misrepresented as independent attestation.

## Still not implemented — security-critical

`preflight_selected` is **not invoked by any UI, agent, provider or model**.
It issues no `ObserveReceipt` and does **not** call `ObserveAuthority::start`.
The selected tab may still change after this asynchronous preflight returns.
Therefore **the result MUST NOT be cached or treated as a capability**.

**Continuation:** [native engine/Shell event-driven preflight
revocation](WORK_DEVELOPER_EVENT_REVOCATION_20261116.md) now cancels a
candidate on already-admitted lifecycle events. The final authorization
still lacks **atomic** native navigation-begin and a direct user gesture.

Before enabling Observe Start, Work needs: an authenticated visible direct
user gesture bound to one selected ordinary tab; native actor-owned issuance
and immediate terminal invalidation on navigation *begin*, tab/window/space/
profile change, renderer failure and close; the same exact native witness
rechecked atomically with event delivery; an explicit Stop indicator; and
separate user approval for any later provider disclosure. Windows Work
execution, Google/YouTube sign-in and password-manager gates remain
independently unqualified.

Current `zeus/product.json` status remains `planned-not-implemented`, not
a working Developer Agent. This code is built **only** under the QA feature.

## Tests

```powershell
$env:TAURI_CONFIG = Get-Content -LiteralPath 'desktop/tauri.zeus-qa.conf.json' -Raw -Encoding UTF8
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'zeus-cargo-ascii-target'
node --test scripts/zeus/work-observe-join-contract.test.mjs scripts/zeus/work-observe-owner-contract.test.mjs
cargo test -p zephium-desktop --features zeus-native-qa --lib zeus_work_observe::tests --locked
cargo test -p zephium-desktop --features zeus-native-qa --lib developer_preflight_refuses_pending_disabled_and_shutdown_work --locked
cargo check -p zephium-desktop --features zeus-native-qa --locked
```

No actual Chrome/Zeus browser session, credentials or pages were touched.

**Executed on 2026-11-16:** Zeus Native QA debug feature `cargo check`
**PASS**; Work Observe owner Rust unit tests **9/9 PASS**; the additional
AI/Work preference/shutdown admission unit test **1/1 PASS**; related native
witness/Work/QA JavaScript contracts **28/28 PASS**; Rust formatting and
Git whitespace checks **PASS**. These are **source and synthetic-native
state tests**, not a consented one-tab Windows runtime observation PASS.

### Source/document reconciliation

Earlier `WORK_DEVELOPER_NATIVE_DOCUMENT_WITNESS_20261116.md` and
`WORK_DEVELOPER_WORK_OWNER_20261116.md` described the internal join as
missing. Those records now point here. The actual **user-gesture issuance
and native event-atomic revocation are still missing**, so `zeus/product.json`
retains `planned-not-implemented` and `releaseEnabled=false`.
