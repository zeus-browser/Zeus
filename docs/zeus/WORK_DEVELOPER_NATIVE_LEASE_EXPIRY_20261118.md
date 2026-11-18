# Zeus Developer Agent — independent native 30-second lease expiration

**2026-11-18. Scope: Windows Zeus Native QA only. `QA_NATIVE_TIMER_NO_READER`.**

The [previous local lease](WORK_DEVELOPER_LOCAL_LEASE_20261117.md) enforced
the 30-second deadline **when an authority check ran**, but a Work UI that
stopped polling could leave a stale lease and its in-memory identity in the
native Work owner until a subsequent status/event/Stop. That was a genuine
state-lifecycle gap, **not** proof of any page-data exposure: no collector
or provider has access to the QA lease.

## What changed

- The existing Work owner stores an `Instant` expiry alongside the opaque
  `ObserveReceipt` when a 30-second local lease is granted.
- The Work-only `arm_selected` now returns a **native-only**
  `LocalLeaseExpiry` ticket, comprising its deadline and original receipt.
  Neither part is serialized, exposed to the main Svelte UI, logged or
  delivered to an AI provider.
- The existing `zeus_observe_qa_arm` Windows-QA command starts a **single
  native Tokio task** for a successful lease, sleeping until that exact
  monotonic deadline. It calls the Work owner's `expire_if_matching()` even
  if the Work UI is hidden, its polling stalls or the window is inactive.
- `expire_if_matching` checks under the same Work-owner mutex that the
  active receipt *and* deadline are the ticket's original values and that
  the monotonic deadline has passed. Stop, navigation/crash, owner disposal
  and a later authorized Start cannot be affected by an older timer.
- Expiration clears the owned receipt, candidate, and buffered evidence
  and advances the revocation serial using the existing native `stop()`
  semantics. It does not navigate a tab, gather page data, invoke CDP or
  call a model. The existing Svelte status poll remains **display only**.

## Security and product limitations

- No DOM, Console, Network, Performance, screenshot, URL, page body,
  credentials, cookies or other page content is read or delivered.
- A native timer **does not create an atomic WebView2 read/delivery
  authorization path**. Before any real observation, revalidate native
  document state at read and delivery boundaries; prove isolated-world
  safety and provider-disclosure consent. Do not treat the QA lease's
  existence as permission to attach an arbitrary CDP reader.
- Actual Windows Work task success, direct OS dialog UX/focus return,
  Google/YouTube login, password vault, extension cohort, A/V/DRM,
  advertising and Chrome-parity performance are still unqualified.
- The user-facing Developer Agent remains
  `developerAgentGoal.status = planned-not-implemented`, and the product is
  still **not for distribution** (`releaseEnabled=false`).

## Negative regression tests

`desktop/src/zeus_work_observe.rs` includes synthetic tests for:

- deadline -1 second does **not** expire, deadline at 30 seconds **does**;
- no UI status RPC is needed to retire the in-memory state;
- a previously issued timer cannot revoke a distinct receipt after Stop
  and Start **even when both tests use exactly the same deadline**;
- an already stopped session cannot be resurrected by a late timer.

Source contracts also ensure that the native task is scheduled from the
QA-only arm command, and does not add any page-reader/model API.

```powershell
Set-Location -LiteralPath 'D:\広告ブロッカー\Zeusproject'
$env:TAURI_CONFIG = Get-Content desktop/tauri.zeus-qa.conf.json -Raw -Encoding UTF8
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'zeus-cargo-ascii-target'
node --test scripts/zeus/work-observe-native-consent-contract.test.mjs
cargo test -p zephium-desktop --features zeus-native-qa --lib zeus_work_observe::tests --locked
cargo check -p zephium-desktop --features zeus-native-qa --locked
```

This is source and native-unit evidence, **not** a live browser/QA user
acceptance test. The next chat must not infer usable AI diagnostic output
from these lifecycle tests.

**Executed 2026-11-18:** Windows Zeus Native QA `cargo check` **PASS**;
focused `zeus_work_observe::tests` **31/31 PASS**; Work/QA/UI/source Node
contracts **40/40 PASS**; Rustfmt and Git diff whitespace checks **PASS**.
No running browser or existing profile was modified; this commit did not
produce, sign, or run a new `.exe`. Normal non-QA production build and real
Windows GUI acceptance remain **NOT_TESTED** in this task.
