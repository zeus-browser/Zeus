# Zeus Developer Agent — native OS consent and stale-status race fence

**2026-11-17. State: `QA_OS_CONSENT_LOCAL_LEASE_NO_READER`.**

This continues [the 30-second native QA local lease](WORK_DEVELOPER_LOCAL_LEASE_20261117.md).
The previous QA Start trusted a main-chrome IPC call but could not
independently prove that the user agreed. A second race allowed an older
asynchronous status response to invalidate a newly started lease. Both
have been addressed at the local QA lease boundary. **There is still no
DOM/Console/Network data reader, report transport, or AI tool.**

## Native confirmation and fixed-document scope

1. The main-chrome-only `zeus_observe_qa_arm` obtains one Work-owned
   `NativeConsentGuard`. A second concurrent confirmation is refused.
2. It first obtains the *real* Shell → native WebView2 → Shell → native
   WebView2 → Shell document join, retaining no URL or page content.
3. It opens the existing Tauri **native Windows OS dialog** with explicit
   explanation: one normal tab, a 30-second local lease, no page contents,
   cookies, request bodies or AI submission. Denial, closed callback,
   timeout or Work revocation all return `cancelled`/`unavailable` and
   **issue no lease**. Neither web content nor an AI can supply a positive
   consent boolean to this native command.
4. The dialog can temporarily remove OS focus. Its own pending state is
   not treated as an active observation: the focus-loss callback preserves
   only this pending decision. **An actual armed lease still revokes on
   focus loss.** After confirmation the trusted main chrome is refocused,
   then the native Shell and exact WebView2 committed document are rejoined.
   The pre- and post-dialog `BrowseDocument` must match exactly. A page
   transition while the dialog is open fails closed.
5. The same Work-owner revocation serial is checked before and after the
   dialog and by the guarded issuance path. A Stop, shutdown or changed
   native document during a pending dialog cannot be undone by a late Yes.
   No receipt is returned to JS or the provider.

## Older status must not kill a new lease

`selected_lease_status()` now remembers the exact **opaque receipt** at
the start of its asynchronous Shell/native rechecks. Its final check only
revokes a lease if the current receipt still equals the one sampled by
that *same* request. A Stop followed by a separate new Start can never
have that newer receipt destroyed by a late status timeout/old-page result.
For the current matching receipt, a missing/stale native document or
30-second expiration still revokes immediately and terminally.

No new live navigation, CDP, page script, network interception, storage or
provider access was added. The QA Start button is still explicitly labeled
"収集なし". These changes apply only to the isolated Windows Zeus QA feature;
ordinary builds' Tauri commands remain inert.

## Limits and acceptance

- A native OS dialog is stronger than a JS boolean but **is not proof against
  a fully compromised/local automation environment**. A real, visible
  Windows dialog acceptance/decline and focus-return test remains pending.
- This is **not an atomic read/delivery gate**. The WebView2 synchronous
  navigation-policy fence, Work receipt and event cancellation are not yet
  sufficient to export any page-derived data to Work or a model. Future
  readers need verified native-source isolation and revalidation at read
  and delivery boundaries, then a separate provider-disclosure consent.
- The existing typed evidence schema is still unused at runtime. No new
  DOM/Console/Network facts can be read or submitted by this patch.
- Windows Work task acceptance, Google/YouTube identity, secure password
  storage, video/DRM regression and the owner's running browser remain
  untouched/unverified. `developerAgentGoal.status` remains
  `planned-not-implemented`; `releaseEnabled=false`.

## Validation

```powershell
Set-Location -LiteralPath 'D:\広告ブロッカー\Zeusproject'
$env:TAURI_CONFIG = Get-Content desktop/tauri.zeus-qa.conf.json -Raw -Encoding UTF8
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'zeus-cargo-ascii-target'
node --test scripts/zeus/work-observe-native-consent-contract.test.mjs scripts/zeus/work-observe-qa-ui-contract.test.mjs
cargo test -p zephium-desktop --features zeus-native-qa --lib zeus_work_observe::tests --locked
cargo check -p zephium-desktop --features zeus-native-qa --locked
corepack pnpm -C frame exec svelte-check --tsconfig ./tsconfig.json --fail-on-warnings
```

**Source/document reconciliation:** The original local-lease checkpoint
correctly said that main-chrome IPC alone did not prove independent consent.
This newer QA path adds a native OS dialog; the earlier statement remains
historically accurate. There is no claim that the Developer Agent can now
collect actual page data or that live Windows QA passed.

**Executed on 2026-11-17:** Zeus Native QA `cargo check` **PASS**;
`zeus_work_observe::tests` **28/28 PASS**; selected source/QA/UI Node
contracts **36/36 PASS**; Svelte typecheck **0 errors/0 warnings**;
targeted Prettier/stylelint, Rustfmt and Git whitespace checks **PASS**.
These are only offline native unit and source checks. No real page, private
profile, native OS dialog, video session or existing foreground Zeus
instance was opened, navigated or restarted.
