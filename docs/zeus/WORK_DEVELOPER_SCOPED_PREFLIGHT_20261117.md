# Zeus Developer Agent — scoped Work Observe preflight events

**2026-11-17. `QA_SCOPED_PREFLIGHT_ONLY` — no live Observe Start, page reader or model tool.**

This is the continuation of
[`WORK_DEVELOPER_EVENT_REVOCATION_20261116.md`](WORK_DEVELOPER_EVENT_REVOCATION_20261116.md).
The old event gate conservatively retired its read-only candidate whenever
*any* tab reported an important lifecycle event. The actual Work-side
preflight now maintains one **temporary native candidate** and resolves its
identity from the trusted Shell actor.

## What changed

In `desktop/src/zeus_work_observe.rs`:

- A `ProbeGuard` is created **before** the first asynchronous Shell query.
  Until a trusted Shell response arrives, the state is `ProbeScope::Unknown`:
  any relevant browser lifecycle event cancels the in-flight preflight.
- Only the first real `ZeusSelectedBrowseScope` (profile, space, tab, window)
  can switch to `ProbeScope::Selected`. Model text, page code and frontend
  tab IDs do **not** provide this identity. Simultaneous preflights refuse.
- `EngineEvent` cancellation is **targeted** after selection: navigation,
  loading, presentation, crash and discard events must match the selected
  `ItemId`; profile exit/restart must match selected `ProfileId`; split
  changes must match selected window; runtime restart always invalidates.
- `Projection::Tab` cancels only for the selected tab. An `Items` snapshot
  cancels if the active tab/profile/space differs, split state appears, or
  the selected tab is missing. `Layout` cancels if Work takes over a pane;
  profile and runtime transitions still cancel globally. Ordinary layout
  geometry changes and a different tab's title update do not revoke.
- `Projection::Focus` was **incorrectly interpreted** as window focus by
  the previous source filter. It is the productivity Focus Mode state, so
  it no longer cancels the preflight. Actual `WindowEvent::Focused(false)`
  now synchronously calls the Work owner's `stop()` before the Shell
  receives the focus change. This is Windows QA only.
- Every probe's temporary scope is removed on Rust future drop, including
  error, cancellation and timeout. Stop/invalidation advances an overflow-
  checked revocation serial, and a previously cancelled probe cannot
  erase or revive a later one.

The desktop engine callback continues to classify its native risk events
**before** sending them to the Shell; the Shell projection callback checks
its native ownership changes **before** privileged UI delivery. The same
underlying WebView2 and Shell actors are reused. No new profile, thread,
browser controller, CDP/debugger, persistence, page content or provider
transport is created by this work.

## Limits — do not promote this to Observe MVP

The temporary selected candidate exists **only while** the internal
`developer_observe_preflight` is running. No normal UI path calls that
preflight; it has no authorization to create grants. This refines event
handling and negative-test coverage, not user functionality.

**Events are still not atomic with native navigation start**: callbacks may
arrive after the WebView2 state has changed. The future real Observe Start
must bind a privileged direct-user gesture and exact native document to
an atomic source-of-truth mutation/lease, and revalidate before each read
and delivery. The current callbacks must never be used as proof that an
already-authorized collection remains safe. The pending Google/YouTube
authentication, password manager and Windows Work runtime tests remain
independent product gates.

**2026-11-17 continuation:**
[Synchronous WebView2 main-frame policy witness fence](WORK_DEVELOPER_NAVIGATION_POLICY_FENCE_20261117.md)
now marks an existing committed witness stale at native navigation-policy
entry, before asynchronous lifecycle delivery. The paragraph above still
applies to **runtime Observe grants and event-to-read atomicity**, which
remain unimplemented; the new policy fence is not a complete reader.

## Validation

```powershell
Set-Location -LiteralPath 'D:\広告ブロッカー\Zeusproject'
$env:TAURI_CONFIG = Get-Content desktop/tauri.zeus-qa.conf.json -Raw -Encoding UTF8
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'zeus-cargo-ascii-target'
node --test scripts/zeus/work-observe-event-gate-contract.test.mjs scripts/zeus/work-observe-join-contract.test.mjs scripts/zeus/work-observe-owner-contract.test.mjs
cargo test -p zephium-desktop --features zeus-native-qa --lib zeus_work_observe::tests --locked
cargo check -p zephium-desktop --features zeus-native-qa --locked
```

**Code/document reconciliation:** The 2026-11-16 event report's
`Conservative/global` limitation described the *old source behavior*.
It now points here; the new preflight is tab-/profile-scoped after native
selection but still globally fail-closed before selection and on runtime
restart. The old report's `Projection::Focus` is corrected: it was Focus
Mode, not actual OS window focus. No changed files in this task claim the
Developer Agent is operational, and `zeus/product.json` remains
`planned-not-implemented`.

**2026-11-17 source validation:** Windows Zeus Native QA `cargo check`
**PASS**; focused desktop `zeus_work_observe::tests` **17/17 PASS**;
Node Work/Observe/witness/QA/UI contracts **32/32 PASS**; Rust formatting
and Git whitespace checks **PASS**. The owner's foreground browser was
not touched. This is **not** real one-tab observation or authentication
acceptance evidence.
