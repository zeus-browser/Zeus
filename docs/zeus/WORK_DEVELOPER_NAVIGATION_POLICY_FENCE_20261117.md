# Zeus Developer Agent — synchronous native navigation policy fence

**2026-11-17. Status: `QA_NATIVE_POLICY_FENCE_SOURCE_ONLY` — NOT a working Observe reader.**

This checkpoint extends
[`WORK_DEVELOPER_SCOPED_PREFLIGHT_20261117.md`](WORK_DEVELOPER_SCOPED_PREFLIGHT_20261117.md),
where a Work-owned temporary candidate is bound to the real selected
Shell tab/profile but browser lifecycle cancellation still arrives through
the asynchronous engine-to-Shell event path.

## New early invalidation boundary

`crates/zephium-engine/src/host/construction.rs` already configures the
**main-frame** WebView2/Wry `.with_navigation_handler` policy callback.
For isolated Zeus Native QA only (`target_os=windows` and feature
`zeus-native-document-witness`), its first action is now
`policy_navigation.zeus_note_main_frame_policy_entry()` — **before** URL
admission, focus restrictions, site policy, and deferred engine event
delivery. A navigation attempt invalidates the prior content-free
document witness even if the new load will later be blocked or fail.

`crates/zephium-engine/src/navigation_epoch.rs` keeps two additional
QA-only values **inside the existing locked per-view native tracker**:

- `policy_generation`: a checked, non-wrapping count of synchronous policy
  entries (including rejected loads)
- `committed_policy_generation`: `None` at policy entry or new native
  activity and `Some(policy_generation)` **only after a correlated native
  main-frame committed event**

The existing `zeus_observe_committed_epoch()` witness now returns an epoch
only when those values match *and* the previous conditions hold: committed
HTTP(S) main-frame, not replaced by an error document, and current native
activity matching the committed epoch. The check uses the **same mutex**
as the synchronous policy fence and the native navigation epoch update.

Overflow retires the tracker rather than wrapping to an old identity.
Rejected policy attempts conservatively leave the previous witness
invalid until another genuine native commit. Normal Zephium builds do not
compile this policy fence and retain their prior behavior.

## Limitations / remaining security gates

- The Wry policy callback is an **early invalidation signal**, **not**
  authoritative proof of committed page identity or user consent. Commit
  attribution continues to use the existing Wry native navigation events.
- The Work-owned `ProbeGuard` still uses asynchronous Shell/engine witness
  queries and does not issue grants. A live reader needs a trusted
  user-gesture, an explicit UI Start/Stop control and the **same native
  policy+document witness checked immediately before each data read and
  delivery**. This is not yet implemented or tested.
- Navigation paths that bypass the policy callback, renderer replacement,
  cross-process frames and debugger coexistence require separate live
  Windows verification before treating this as complete coverage.
- DOM, Console, Network and provider delivery remain **DISABLED**. There
  are no new CDP clients, page JS injection, URLs, body/cookie reads or
  additional browser/background processes.
- This work does not qualify Windows Work execution, secure Google/YouTube
  login or local password manager functionality. The user's foreground
  Zeus was not navigated, restarted or closed.

## Verification

```powershell
Set-Location -LiteralPath 'D:\広告ブロッカー\Zeusproject'
$env:TAURI_CONFIG = Get-Content desktop/tauri.zeus-qa.conf.json -Raw -Encoding UTF8
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'zeus-cargo-ascii-target'
node --test scripts/zeus/native-document-witness-contract.test.mjs
cargo test -p zephium-engine --features zeus-native-document-witness --lib zeus_policy_ --locked
cargo check -p zephium-desktop --features zeus-native-qa --locked
```

The Rust tests prove that immediate policy entry fences an otherwise
committed document **before** any later Wry observer event, that a failed
navigation cannot revive the old witness, and that generation overflow
permanently fails closed. All tests are **source/synthetic native tests**;
they do not constitute live QA or an operational Developer Agent.

**Executed on 2026-11-17:** focused Rust policy fence tests **3/3 PASS**,
Windows Zeus Native QA `cargo check` **PASS**, Work/document-witness/QA/UI
Node contracts **33/33 PASS**, Rust formatting and Git whitespace checks
**PASS**. No live tab was inspected, restarted or navigated by this task.

### Documentation reconciliation

The previous `WORK_DEVELOPER_SCOPED_PREFLIGHT_20261117.md` described only
post-start lifecycle event cancellation and listed synchronous policy
fencing as missing. This checkpoint adds that **earlier witness fence**,
but **does not** close the separate gap in runtime Observe grant issuance,
atomic in-flight reads, consent, UI controls or page data collection.
`zeus/product.json` therefore remains `planned-not-implemented`.
