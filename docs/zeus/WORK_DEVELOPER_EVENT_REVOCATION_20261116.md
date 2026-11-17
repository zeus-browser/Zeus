# Zeus Native Developer Agent — event-driven Observe candidate invalidation

**2026-11-16. `QA_EVENT_REVOKES_PREFLIGHT_ONLY`, no live Observe Start or model collection.**

Source of truth: `PRODUCT_NORTH_STAR_V1.md`, `NATIVE_DEVELOPER_AGENT_TARGET.md`,
and the earlier `WORK_DEVELOPER_NATIVE_JOIN_20261116.md`. The new source
change only closes additional *candidate freshness* gaps while the owner
uses the existing QA browser independently. It does not launch or navigate
the owner's native browser, create a new window/profile or read any page.

## Native event routing added

The Zeus QA-only engine callback in `desktop/src/lib.rs` now consults
`zeus_work_observe::invalidates_engine_preflight()` **before forwarding**
native events to the Shell. The filter recognizes navigation loading
started, committed URL/presentation changes, failed/blocked navigation,
renderer crashes, view creation/discard, browser-process/restart and split
layout changes. The actual event payload is not logged, copied to Work or
sent to a model. If a native Work owner is installed, the callback calls
its existing `stop()` to retire pending preflight revisions and synthetic
test-only grants, wiping buffered evidence.

The native Shell's **already existing** `Projection` callback is wrapped
for Zeus QA only, so `Items`, `Tab`, `Layout`, `Focus`, `Profiles` and
`RuntimeStatus` updates cancel a candidate before the privileged UI
receives those projections. The original projection delivery path is
preserved as `forward_emit` for all platforms; ordinary Zephium does not
activate these hooks.

The in-flight read-only preflight itself still requests Shell/engine/
Shell/engine/Shell and joins equal tab, profile, space, window and native
committed epoch. Work disable, Work pane hide, shutdown and navigation
notifications all increment the same Work-owned revocation serial. The
preflight may return `Some(BrowseDocument)` **only if** it survives those
checks. No `ObserveAuthority::start` is called outside synthetic Rust tests.

## Important limitations and stop conditions

- **Not atomic:** engine events are delivered *after* some native lifecycle
  changes. Repeated snapshots and an event callback do not establish an
  atomic authorization transaction. A navigation can start between the last
  witness and a later observation. Therefore no runtime Observe grant or
  data collection may use this preflight as authorization yet.
- **Conservative/global:** any risk event (including an unrelated tab) may
  cancel a candidate rather than only the selected tab. This is safe for a
  dormant preflight, but NOT acceptable final UX for one-tab observation.
  The next implementation must track exact selected tab/partition and
  deliver revocation from the native owner at navigation *begin* and tab/
  window/space/profile mutation, with stale in-flight reads rejected.

**2026-11-17 continuation:** The above global behaviour describes this
historical checkpoint. [QA-only scoped preflight](WORK_DEVELOPER_SCOPED_PREFLIGHT_20261117.md)
now tracks the actual Shell-selected tab and filters unrelated events after
selection. The `Projection::Focus` case above also denoted Focus Mode, not
window focus: the later implementation uses the actual native window
`Focused(false)` event for revocation. Native navigation-begin atomicity
and a usable Observe Start remain **unimplemented**.
- **No consent:** Work does not yet expose a privileged direct-gesture
  Observe Start/Stop UI with a visible indicator. Page and model actions
  never obtain a grant. The user-facing Native Developer Agent remains
  **NOT_IMPLEMENTED**.
- **No provider evidence:** no DOM/Console/Network/Performance capture,
  transport, export or AI tool was added. The redaction-first evidence schema
  remains dormant.
- **Product prerequisites:** actual Windows Work task success, compliant
  Google/YouTube site login and OS-protected local password management
  remain **NOT_TESTED / BLOCKED**. See `IDENTITY_AND_PASSWORD_TARGET.md`.

## Source validation

```powershell
Set-Location -LiteralPath 'D:\広告ブロッカー\Zeusproject'
$env:TAURI_CONFIG = Get-Content -LiteralPath 'desktop/tauri.zeus-qa.conf.json' -Raw -Encoding UTF8
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'zeus-cargo-ascii-target'
node --test scripts/zeus/work-observe-event-gate-contract.test.mjs scripts/zeus/work-observe-join-contract.test.mjs
cargo test -p zephium-desktop --features zeus-native-qa --lib zeus_work_observe::tests --locked
cargo check -p zephium-desktop --features zeus-native-qa --locked
```

**Reconciliation:** `WORK_DEVELOPER_NATIVE_JOIN_20261116.md` previously
documented only in-flight Stop invalidation and noted missing native event
wiring. This implementation adds event-callback cancellation but explicitly
does **not** satisfy the earlier *atomic native navigation-begin authority*
condition. The product manifest continues to say Developer Agent
`planned-not-implemented`; it must not be promoted because of these tests.

**Executed validation (2026-11-16):** isolated Windows Zeus Native QA
`cargo check` **PASS**, `zeus_work_observe::tests` **12/12 PASS**, source/
Work/QA/UI contracts **31/31 PASS**, `rustfmt --check` and Git whitespace
checks **PASS**. This is not a live browser observation or regression PASS;
the currently running foreground QA was not restarted or manipulated.
