# Zeus Developer Agent — first Work-owned QA readiness / Stop UI

**2026-11-19 owner UX revision:** This document records the historical
multi-button QA control, **not** the current user interface. The owner
requested a non-developer usability standard. The current Work UI presents
one `このページを診断` action, asks for explicit OS permission, automatically
captures a bounded sample and immediately revokes the grant; results have
a concise summary and expandable details. The older source and test state
below is retained for provenance. See `NATIVE_DEVELOPER_READER_20261119.md`.

**2026-11-17. Status: `QA_WORK_UI_PREFLIGHT_ONLY`, NOT a live Observe session.**

Following [native policy witness fencing](WORK_DEVELOPER_NAVIGATION_POLICY_FENCE_20261117.md),
Zeus now exposes the first **user-facing, explicit** Work-side diagnostic
readiness/Stop controls, without expanding page-data access or implying
that the user has started a live observation.

## Implemented behavior

- A small Zeus v1.5-style, keyboard-focusable
  `frame/src/app/zeus/ZeusObserveReadiness.svelte` surface is embedded in the
  **lazy Work workspace**. It includes a *対象タブを確認* (check eligible tab)
  button and a *停止・破棄* (stop/discard) button. It explicitly says no
  observation or collection has started. Status updates use `role=status`.
- On mounting, the UI checks the native QA capability. Normal Zephium and
  other non-QA builds return `false` and show no control. The UI also
  cancels any outstanding result on unmount and requests native Stop.
- The existing Rust Specta command table cannot contain cfg attributes.
  The three strongly typed command names are registered across builds,
  but **ordinary builds are inert**: support and Stop return `false`,
  readiness returns `unavailable`; there is no Work/engine access in those
  branches. Only Windows Zeus Native QA enables native functionality.
- Native `zeus_observe_qa_prepare` is admitted **only from the main chrome**
  (Tauri-provided window label, not an untrusted parameter), verifies Work
  enablement and shutdown, and calls the already existing Shell/engine/
  Shell/engine/Shell witness join. Results are fixed strings only:
  `ready_no_observation`, `no_eligible_tab`, `work_disabled`, `unavailable`.
  It emits **no profile, tab ID, URL, document, credentials or metadata**.
- Native `zeus_observe_qa_stop` calls the existing Work-owned `stop()`
  synchronously, invalidating any in-flight candidate and erasing any
  buffered metadata. It is idempotent and never issues a grant.
- The native Shell's selected-scope witness now permits Work's **trusted
  browser-owned canvas** to refer to the underlying selected regular Web
  tab, if focus/visibility, ordinary profile/tab, loading and other scope
  conditions still hold. Settings, Extensions, Work-owned browser panes,
  private or non-web tabs are still refused. No Work page becomes a web tab.

## Critical limits and acceptance

**This is NOT Observe Start.** The QA UI only checks readiness. A positive
result is not a capability and is not retained as one. `ObserveAuthority`
has no runtime grant issuance path, and the existing redaction-first
DOM/Console/Network schema has no live collectors or provider transport.

The key next step is a **real, clearly distinguished, consented Start/Stop
state** with a safe lifetime joined to native navigation and per-read
revalidation, followed by an actual bounded one-tab collector and real
Windows WebView2 regression evidence. Only then can the control be titled
"観測開始" or the Developer Agent be marked operational.

User-facing Work must still avoid disrupting normal Chrome-like tabs,
address bar, window controls, video fullscreen or performance. The Work
row's compact/dark/forced-colors appearance is source-checked but requires
live Windows visual QA. Google/YouTube login and password storage remain
separately blocked/unverified. The owner's currently running foreground
Zeus was **not** opened, navigated, restarted or closed by this task.

## Targeted verification

```powershell
Set-Location -LiteralPath 'D:\広告ブロッカー\Zeusproject'
$env:TAURI_CONFIG = Get-Content desktop/tauri.zeus-qa.conf.json -Raw -Encoding UTF8
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'zeus-cargo-ascii-target'
node --test scripts/zeus/work-observe-qa-ui-contract.test.mjs scripts/zeus/native-document-witness-contract.test.mjs
cargo test -p zephium-app --features zeus-observe-shell-witness --lib zeus_work_canvas --locked
cargo check -p zephium-desktop --features zeus-native-qa --locked
corepack pnpm -C frame exec svelte-check --tsconfig ./tsconfig.json --fail-on-warnings
corepack pnpm -C frame exec stylelint src/app/zeus/ZeusObserveReadiness.svelte src/app/browser/WorkWorkspace.svelte
```

The product manifest remains `developerAgentGoal.status = planned-not-implemented`.
Do not represent the static/UI tests as live browsing acceptance.

**Executed 2026-11-17:** Windows Zeus Native QA `cargo check` **PASS**;
Shell Work-canvas scope unit test **1/1 PASS**; native witness/Work/QA/UI
Node contracts **36/36 PASS**; `svelte-check` **0 errors/0 warnings**;
targeted Prettier, stylelint, Rustfmt and Git whitespace **PASS**.
**Not tested:** live Windows UI/Work use, end-to-end Observe permissions,
regular production cargo check, any page-data collector or AI diagnostic.

The existing Tauri Specta generated TypeScript bindings were **not
regenerated**: the optional Rust `export_typescript_bindings` test binary
required a costly desktop test build, which was intentionally interrupted
after the already-passing QA `cargo check` and focused checks. The QA-only
Svelte surface uses the locally typed `@tauri-apps/api/core` invoke API.
Do not report the generated bindings as synchronized until that exporter
is run successfully; this does not imply any model/page-data permission.

**Later 2026-11-17 continuation:** [30-second Work-owned local lease](WORK_DEVELOPER_LOCAL_LEASE_20261117.md)
adds explicit QA Start and boolean status to this earlier readiness-only
UI. The above "no Start" text describes this previous checkpoint; **no
page reader, model/provider access or trusted-gesture proof was added**.
