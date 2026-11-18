# Zeus Developer Agent — bounded QA native local lease, no page collection

**2026-11-17. State: `QA_LOCAL_LEASE_NO_READER`, NOT an operational Observe MVP.**

The preceding [Work readiness/Stop UI checkpoint](WORK_DEVELOPER_QA_UI_PREFLIGHT_20261117.md)
verified a real selected ordinary tab's Shell identity and WebView2
committed native document but **never issued** a Rust authorization lease.
This checkpoint connects an **explicit main-chrome UI action** to the
existing pure-Rust `ObserveAuthority` on the native Work owner. It advances
native lease lifecycle testing, **not** DOM/Console/Network capability.

## Implemented

- A separate `zeus_observe_qa_arm` command runs only in a Windows Zeus QA
  build and only from the Tauri-provided **main chrome** caller. No tab ID,
  URL, profile, epoch, receipt or model instruction is accepted from the UI.
  The result is a fixed code (`armed_no_collection`, `no_eligible_tab`,
  `work_disabled`, `unavailable`). Normal product builds implement inert
  `unavailable`/`false` branches.
- The Work-owned `ProbeGuard` persists across five native asynchronous
  reads: **Shell → WebView2 → Shell → WebView2 → Shell**. The same native
  owner mutex checks the guard's revocation serial, exact profile/space/
  tab/window, and absence of an existing lease at the instant it calls
  `ObserveAuthority::start`. The only allowed source is `BrowseSource::Regular`.
- The resulting opaque Rust `ObserveReceipt` remains **only** inside the
  Work owner's `Session`, together with the selected scope/document. It is
  never serialized, logged, returned to JavaScript or sent to a model.
- The lease expires at **30 seconds**, with no silent extension. Repeated
  Start does not replace an active lease. Work/AI disable, Work pane hide,
  actual window focus loss, app shutdown, selected navigation/crash/tab/
  profile/space change all revoke it using the existing native owner.
- `zeus_observe_qa_status` returns a **boolean for UI display only**. It
  independently requeries the selected Shell/WebView2 document, checks the
  previously issued receipt, document identity and expiry, and fails closed
  on mismatch or timeout. The UI polls while locally armed and displays
  that **data collection and AI delivery remain OFF**.
- The UI Start button makes one user-initiated request. Stop/unmount cancels
  it and calls native Stop, including a compensating Stop if a late response
  reports successful arming after Stop/unmount.

## Explicit security boundary

**This lease is NOT permission to collect page data.** A JavaScript-to-Tauri
command invoked by the browser's main chrome does **not** constitute
tamper-proof proof of a physical user gesture. It can be invoked by other
privileged main-chrome code; therefore a future DOM/Console/Network reader
MUST NOT consume this lease as its authorization.

Furthermore, asynchronous native snapshots and event callbacks are not
atomic with every possible navigation/renderer transition. The existing
WebView2 synchronous navigation-policy fence makes stale committed
witnesses fail sooner, but does not provide a transaction for future
reader/delivery. A future collector needs **separate native trusted-gesture
admission**, an atomic or equivalent per-read/per-delivery document gate,
redaction, and consent to model disclosure. Never expose raw CDP, cookies,
Authorization headers, page text or arbitrary JS to AI.

This implementation creates **no WebView, CDP session, tab control,
JavaScript evaluation, page-data read, provider call, report or telemetry**.
The original `EvidenceBuffer` remains unused by runtime paths. The
`developerAgentGoal.status` stays `planned-not-implemented`, and
`releaseEnabled` stays false. Windows Work E2E, Google/YouTube identity,
password manager and media regression acceptance remain separate gates.

## Verification

```powershell
Set-Location -LiteralPath 'D:\広告ブロッカー\Zeusproject'
$env:TAURI_CONFIG = Get-Content desktop/tauri.zeus-qa.conf.json -Raw -Encoding UTF8
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'zeus-cargo-ascii-target'
node --test scripts/zeus/work-observe-qa-ui-contract.test.mjs scripts/zeus/work-observe-join-contract.test.mjs
cargo test -p zephium-desktop --features zeus-native-qa --lib local_qa_lease --locked
cargo check -p zephium-desktop --features zeus-native-qa --locked
corepack pnpm -C frame exec svelte-check --tsconfig ./tsconfig.json --fail-on-warnings
```

The first proof here is **source/synthetic state validation**. No real
running Zeus browser or private profile was manipulated. The real UI,
OS focus, native navigation and user-click acceptance are **NOT_TESTED**.

**Executed 2026-11-17:** Windows Zeus Native QA cargo check **PASS**;
focused Rust local lease/expiry/revocation tests **5/5 PASS**;
Work/QA/native witness/UI JavaScript contracts **36/36 PASS**;
Svelte typecheck **0 errors / 0 warnings**, targeted Prettier/stylelint,
Rustfmt and Git whitespace **PASS**. No screenshot or live browser acceptance.
The prior Tauri Specta TypeScript code generator remains **not rerun**;
QA UI uses a locally typed `@tauri-apps/api/core` call to fixed-status
native commands, which are inert on ordinary builds.

**Later 2026-11-17 continuation:** [Native OS consent and stale-status race
fix](WORK_DEVELOPER_NATIVE_CONSENT_RACE_20261117.md) add explicit native
confirmation between two matching Shell/WebView2 document joins, and
prevent old status callbacks from invalidating a newly armed lease. The
main-chrome-IPC-only consent limitation above describes this earlier
checkpoint; **live page data collection is still forbidden**.

**2026-11-18 continuation:** [Independent native expiry task](WORK_DEVELOPER_NATIVE_LEASE_EXPIRY_20261118.md)
now retires the exact local receipt at its 30-second deadline without
depending on frontend status polling. The earlier statement describing
status-based expiry is historical; actual DOM/Console/Network collection
and model delivery are **still absent**.
