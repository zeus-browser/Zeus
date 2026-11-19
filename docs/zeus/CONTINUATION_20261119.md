# Zeus 2026-11-19 continuation — P0 bounded search/YouTube improvements

This is a factual continuation of `HANDOFF_20261118.md`. Read `AGENTS.md`,
`PRODUCT_NORTH_STAR_V1.md` and the actual current source before changing any
other lane. The Google WebView2 sign-in goal remains owner-DEFERRED.

## StackMarshal invocation and current Run

- A new scoped Run was started successfully by
  `scripts/zeus/start-stackmarshal-run.ps1`:
  **`20261119-045809-fa655f7d`**, build/standard.
- The original helper passed only the objective as `--invocation` and
  StackMarshal 1.2.4 rejected it with `explicit_invocation_required`. The
  CLI accepts an explicit `Use StackMarshal to manage ...` phrase, which is
  now prepended by the helper, using the user's already-approved automatic
  Run policy. The actual new Run reached `INVOCATION_CHECK`/`RUNNING`.
- `state transition INTENT_NORMALIZATION` subsequently took excessively
  long without a result and was interrupted, consistent with the owner's
  nonblocking fallback policy. `stackmarshal next` confirmed the Run remained
  at `INVOCATION_CHECK`, without the task graph or phase evidence required
  for truthful finalization. It was explicitly stopped as **CHECKPOINT_READY**
  with a factual `checkpoint.json`/`checkpoint.md` in its private Run folder.
  It is **not COMPLETE**, despite this session's independent code/test results.
  Do not create another duplicate Run for the same scope.

## Product work on this scope

1. YouTube midroll fallback now retires its temporary document-wide
   discovery observer when a player is found via any route, not just its
   observer callback. The existing player-only observer remains; skip logic,
   video/audio properties and interception permissions are unchanged.
2. Search surface now flushes the pending typing debounce as soon as the
   user presses Enter, without waiting another 60ms for the request to begin.
   The exact native search action, tab and request ownership remain mandatory;
   no speculative search URL is synthesized client-side.
3. Current source demonstrates that `record_search` is nonblocking and that
   partially received native search results are already executable. Neither
   should be reported as a verified four-second bottleneck.

## Acceptance and next action

Check the final test results and Git commit. **Source-only** tests cannot
qualify actual Chrome median Enter-to-usable, YouTube midroll blocking, A/V,
DRM, window fullscreen, extension integration or the Windows signed installer.
Keep P0 browser measurements in an isolated user-approved QA setting and do
not restart a user's running Zeus instance without explicit permission.

**Source verification:** YouTube Node VM **8/8 PASS**, related Prime/Zeta
adapters **3/3 PASS**, search-controller unit **13/13 PASS**, New Tab
Chromium component **18/18 PASS**, StackMarshal helper **4/4 PASS**. Focused
ESLint, Prettier and Git diff hygiene PASS. No measured Chrome control,
native UX qualification, actual midroll absence or installer proof.

## Next scoped continuation: no global YouTube observer on non-video pages

- `host/native_site_adapters/youtube-midroll.js` already disconnected its
  discovery `MutationObserver` when the watch player appeared, but the
  observer remained active forever on YouTube home/results/feed/playlist
  when no watch player ever appeared. The previous cleanup did not cover
  this case; this is a **code/doc scope gap**, not a newly measured slowdown.
- The discovery observer is now video-route-only, and SPA navigation
  disconnects old watchers before deciding whether the destination is a
  playback path. Native requests, YouTube network filtering, media playback,
  authentication and WebView2 settings are unchanged.
- New Node VM cases cover non-video routes, direct playback routes and both
  directions of SPA navigation. Actual YouTube homepage CPU/Slow and long
  midroll removal remain unqualified until a real test.
- Focused regression after this update: YouTube VM **12/12 PASS**, existing
  Prime/Zeta native adapters **3/3 PASS**; the source-only tests do not
  establish real-world YouTube ad-block success or a speed improvement.
- Windows MSVC `cargo check -p zephium-desktop --features zeus-native-qa
  --locked -q` **PASS** using the isolated ASCII target directory and Zeus
  native QA Tauri config. `git diff --check` **PASS**. Native browser playback,
  YouTube homepage CPU and Chrome-search latency remain **NOT_TESTED**.

## Owner requested native field-trial readiness audit (2026-11-19)

`PRODUCT_NORTH_STAR_V1.md` and `UI_ROLLOUT_MATRIX.md` were reconciled against
`zeus/product.json` and actual `scripts/zeus/build-native-adblock-qa.ps1`.
**The owner can already begin a native bug-report/fix loop**, without waiting
for G1a account parity, full visual migration, native Developer Agent or the
Windows signed installer. A QA build is **not** a finished Chrome replacement.

The existing QA binary found at `%TEMP%\zeus-cargo-ascii-target\debug\
zephium-desktop.exe` was from **2026-11-16 UTC**, predating current search and
YouTube changes; testing that old binary would not validate recent commits.
The build-only script checks that the QA process is not running, embeds both
frontends with the separate QA identity and creates a fresh MSVC binary. The
complete owner-run manual launch and compact public-page test order are in
`docs/zeus/NATIVE_FIELD_TRIAL_20261119.md`. No real profile operations,
automatic launch, install or release are authorized by that runbook.

The essential gaps for **shipping**, not for **starting field trials**, remain:
real browser QA on current binaries; Google sign-in owner-DEFERRED; site/DRM,
MV3 and password interoperability; Ctrl+L/F11/video and 10+ tabs; unfinished
v1.5 Settings/history/downloads/dialog/work styling; general native Developer
Agent real DOM/Console/Network reader and approved control; future automated
maintenance and signed distribution. Continue prioritizing failures observed
in a physical QA process over further contract-only tests.

**Verified latest build, 2026-11-19:** Ran the exact build-only script
`scripts/zeus/build-native-adblock-qa.ps1` from a clean source checkout with
no running `zephium-desktop` process. Both production-style Vite frontends
**PASS**, MSVC `cargo build -p zephium-desktop --features zeus-native-qa
--locked` **PASS**, and the helper reported `Build complete` (exit 0).
The QA binary at `%TEMP%\zeus-cargo-ascii-target\debug\zephium-desktop.exe`
was updated to **2026-11-19 05:36:02 UTC**, size **165,883,904 bytes**,
SHA-256 `7CE81547CFCF10790AF937F2A64F207CD427D18862D92E01D357CC096A30C073`.
`desktop/tauri.zeus-qa.conf.json` independently confirmed
`app.zeus.native-qa`, `Zeus Native QA`, no updater endpoints, and no running
QA process after the build. Existing branded QA/native-toolbar/navigation
contract tests **14/14 PASS**; Git whitespace check **PASS**.

**Acceptance boundary:** This is a freshly built **executable ready for
owner-run native field trial**, not an actual live launch/interaction PASS.
No browser process was launched in this turn, and no user browser profile was
opened or modified. The user's next high-value action is to run the exact
binary manually and report the first reproducible symptom from the runbook;
engineering then fixes that specific failure rather than accumulating only
synthetic test passes.

## Owner field feedback and scope updates, later 2026-11-19

See `NATIVE_FIELD_TRIAL_20261119.md` for the precise owner feedback: current
YouTube **preroll ad visible**, Twitch recorded video **freeze without a
visible ad**, and a strong UX rejection of redundant left-only controls.

- The original Zephium/uBO YouTube chain was traced via the native scriptlet
  compiler/trust list and Windows document-start installation. It requires a
  profile cosmetic policy and has a two-second WebView2 registration bound.
  Registration timeout is an unverified possible failure, not an established
  cause; keep native redacted timing/admission evidence separate from guesses.
- Built-in live Twitch VAFT now excludes direct VOD and declines to rewrite
  new Worker/GQL/playback-control work when SPA navigation enters VOD. An
  existing intercepted worker can survive an SPA transition; VOD liveness
  still needs the owner's real recording retest.
- Top-only Browse is now the owner requirement. Tool, Work and Settings
  content retains a contextual panel only when explicitly needed. Historical
  documents and product metadata were reconciled; do not restore a permanent
  compact rail to satisfy earlier tests.
- Managed StackMarshal Run for this major scope:
  `20261119-071519-c32276f0`. Implementation and source tests use direct MCP;
  it was stopped explicitly as **CHECKPOINT_READY** and generated its actual
  `checkpoint.json` / `checkpoint.md`. The in-Run task graph, verification
  activity and phase snapshots were missing; **NOT COMPLETE**, despite
  separate code/test evidence.
- **Active owner QA process:** `zephium-desktop.exe` PID 44316 was detected
  running from the isolated `%TEMP%\zeus-cargo-ascii-target\debug` path.
  It was **not terminated, relaunched or overwritten**. New frontend and
  Twitch modifications are therefore source changes only until the owner
  normally exits the QA application and rebuilds through the existing
  build-only script. The prior executable is stale for this patch.
- **Source tests after updated UX contract:** Twitch Node VM **7/7 PASS**,
  YouTube VM **12/12 PASS**, Prime/Zeta **3/3 PASS**; Zeus top UI/native
  menu/Windows controls source contracts **12/12 PASS**; sidebar-mode unit
  **16/16 PASS**, new top-only panel-state unit **1/1 PASS**, Shell Chromium
  component **5/5 PASS** (legacy permanent-rail assumptions replaced by
  explicit top-only and contextual Work/Settings behavior). These are
  **not** actual native site/DRM/fullscreen/advertising acceptance tests.

## Upstream YouTube blocker reconciliation — later 2026-11-19

Fetched Zephium `upstream/main` `ab7e8e9` for **read-only provenance**.
Its Windows YouTube preroll/in-video leak issue **#148 is still OPEN**;
#243 was closed and redirected there. Source audit found that Zeus missed
upstream PR #514 (`04e0ebe`, 2026-11-17 `oaeb` player-request marker)
and official seed refresh `c00d71b` (`202611172316`, versus Zeus's
`202611071631`). Selected only the reviewed blocker rules/tests, seed
assets/integrity expectations/macOS cross-platform digest guards and
matching `docs/adblock.md`; **no global upstream merge** or user profile
access. `oaeb` is primarily a player-start-hold mitigation, not a guarantee
of removing in-video ads. The fresh seed contains uBO quick-fix
`oaeb` request edits and normal Windows builds have an official list updater;
native update/installation state and ad behavior remain **NOT_TESTED**.

Owner QA executable was already running when source work began; do not
terminate or overwrite it. Only a later owner-approved rebuild and
site playback observation can qualify preroll, midroll, slow, or regressions.
Source investigation and test evidence live in
`YOUTUBE_MIDROLL_FULLSCREEN_20261115.md`.

**Verification scope:** The focused Windows Rust test
`the_built_in_marker_runs_beside_the_quick_fixes_edits` **PASS** for both
`lactmilli` and `oaeb`; the independent Node seed integrity test **PASS**
for all nine gzip assets, metadata/hashes and `oaeb` rule. A broader
`zephium-blocker --lib` run gave **162 PASS / 23 FAIL**: all 23 failures
hit Windows `SetFileSecurityW` at the same cache-test ACL setup line
(`cache.rs:1940`), an unchanged code path. Do **not** claim full suite PASS
or that these are conclusively historical failures without a baseline.
No native Zeus executable was rebuilt or launched during this investigation.

## Zeus external AI diagnostics proposal and branding (2026-11-19)

Owner requested a common browser diagnostic interface usable from Zeus Work,
Codex, and ChatGPT, plus visible Zeus-first UI naming. See
`EXTERNAL_AI_PLUGIN_AND_BRANDING_20261119.md` for transport separation,
typed tool plan, per-tab native approval, no-secrets policy and test gates.
Current Work/native observer source remains a **readless QA contract** with
no live DOM/Console/Network collector or installed MCP plugin.

An owner screenshot of Settings → AI showed a Zephium hosted-account sign-in
offer alongside BYOK keys. This is an upstream hosted service, not Zeus's
own model hosting: **do not mislabel it "Zeus AI"**. Zeus-native Shell now
sets a scoped brand context. Inside it, AI Settings shows only real BYOK
providers/roles, the Work model selector omits the upstream cloud provider,
and Account shows a clear not-yet-available notice + AI settings link rather
than Zephium's login/billing sheet. Standalone inherited components preserve
original upstream provider semantics, and About still credits Zephium.
Other inherited labels are not all migrated yet; native UI remains untested
on the current source until the owner normally exits/rebuilds QA.
Scoped Zeus AI Settings, Account, and Work-picker Chromium tests each **PASS**
and Svelte diagnostics **0 errors / 0 warnings**. The full inherited Account
component test suite had 3 unrelated-looking date/platform expectation
failures, not baseline-confirmed; see the proposal document. No native
browser binary was replaced and no external diagnostic MCP plugin installed.

## 2026-11-19 Native Developer Agent source implementation

Owner reprioritized explicitly: **finish Native Developer Agent first;
Codex/ChatGPT MCP plugins only after native acceptance**. Implemented a
QA-only fixed CDP diagnostic sample (DOM node count, 1.8s Console Log
warning/error counts, Network request event counts) and a local Work UI
report. Existing one-tab OS consent, 30s lease, exact trusted Shell/native
document matching, native receipt/expiry and Stop revocation are reused.
The native sample is cancelled on Stop and tracked lifecycle invalidation;
only numeric enums enter the Rust `SafeReport`. No page text/URLs,
headers, credentials or response bodies are disclosed to any AI model.
See `NATIVE_DEVELOPER_READER_20261119.md` for source paths and the open
gates. **Not yet a completed Developer Agent:** physical native WebView2
acceptance, detailed DOM/Console/Network, approved AI Work model tool,
independent Control permission, privacy/debugger QA and release gating
are outstanding. No external MCP/plugin and no native executable was
created or launched as part of this implementation. An isolated native
build attempt was interrupted while Vite was transforming because the
frontend had a direct Tauri invoke import prohibited by ESLint; the import
was moved to `frame/src/shared/ipc/zeus-observe.ts`, and frontend lint/type
checks **PASS** afterward. There is **no new verified QA executable** from
this work. Rust final-source `cargo check` PASS; owner 32-test Rust Observe
suite and 18 source/Zeus contract tests PASS. Manual native observation and
the remaining Agent/MCP milestones remain outstanding.

## Later 2026-11-19 native QA build and functional Console work

The main Vite and onboarding builds now PASS while maintaining the strict
24-request native startup asset budget (eager `IconButton` and
`SegmentedControl` grouped with existing `ui-core`, no limit increase).
The full isolated Windows MSVC QA build then **PASS**, generating
`%TEMP%\zeus-cargo-ascii-target\debug\zephium-desktop.exe`; the app
was not launched, and in-app CDP observation is still **NOT_TESTED**.

Subsequent source changes additionally collect real
`Runtime.consoleAPICalled` warnings/errors, `Runtime.exceptionThrown`
counts and `Network.loadingFailed` event counts without accessing
Network event payloads, request URLs or headers. Failure events may be
cancellation; Console/Log counts may overlap and are not deduplicated.
The first QA executable predates the extension, but a **second full**
main Vite + onboarding Vite + Windows Native QA build subsequently
**PASS** with the extended Runtime/Network collector and the improved
`not_instrumented` handling. The current isolated binary is
`%TEMP%\zeus-cargo-ascii-target\debug\zephium-desktop.exe`.
The new direct parser/missing-listener unit tests **4/4 PASS** and the
Work-owner consent/revocation suite **32/32 PASS**. A loopback-only native
diagnostic fixture is included in `scripts/zeus/`, with its own **1/1
PASS** server test. **No real browser UI was launched or controlled**;
native WebView2 event collection/Stop remains NOT_TESTED on actual pages.
See `NATIVE_DEVELOPER_READER_20261119.md` for acceptance criteria.

## 2026-11-19 real Windows computer-use: non-developer UX + CDP verification

The owner rejected the previous developer-facing four-button Work diagnostic
strip and authorized direct Windows computer-use testing. The QA app was
opened and controlled through the Desktop bridge. Direct observation showed
four cramped technical buttons and tiny explanatory text. The current source
has **one primary `このページを診断` action**; existing trusted native preflight,
mandatory OS confirmation (`Zeus — ページ診断`), 1.8s local sample, immediate
native `Stop` and stale-response protection happen in sequence. Result UI
starts with a nontechnical summary; numeric evidence/privacy details are
behind `詳細を見る`. The native confirmation accurately describes the
read-only collection, scope, automatic revocation and no AI egress.

The first real post-redesign desktop test failed after the OS consent,
despite frontend component PASS: the reader had called
`Performance.getMetrics` before `Performance.enable`. Repaired in
`crates/zephium-engine/src/platform/windows/zeus_diagnostics.rs`, then
rebuilt the entire Windows QA executable **PASS** and reran the physical
test. On the localhost-only synthetic `developer-agent-fixture.html`, the
actual Work UI obtained: **296 DOM nodes, 88 warning events, 119 error
events, 3 network request events, 1 failed/cancelled event** and showed
them under `詳細を見る`. The numbers are only a synthetic short-window sample;
Log and Runtime events are not unique/deduplicated defect counts.

Dedicated Chromium UI regression tests **3/3 PASS** for click→consent→
snapshot→Stop, denied permission and no eligible tab. Previous historical
`WORK_DEVELOPER_QA_UI_PREFLIGHT_20261117.md` and the current native reader
document were reconciled with the implemented design. **Actual native QA
PASS is limited to the localhost fixture and basic display.** Stop during
an in-flight sample, navigation/focus/profile race matrix, detailed DOM,
Work AI model tooling and Control scope are still **NOT_QUALIFIED / NOT
IMPLEMENTED**; external MCP remains deferred. QA browser remains available
in its isolated test identity, rather than altering a real Chrome profile.

**Important repeat-run regression:** Another `もう一度診断` attempt on the
same localhost fixture displayed the native consent dialog but resulted
in `ページを診断できませんでした` after approval, rather than another completed
report. The root cause is **UNKNOWN**. Investigate re-arming, selected
document pre/post attestation, CDP Performance/Log/Runtime/Network
disable/re-enable and Stop races. Do not collect raw site URLs,
authentication or private page content while diagnosing. The first
successful localhost-native report remains proven; **repeatability is not
accepted**. Do not claim Developer Agent complete or start external MCP.

### Follow-up after message delivery timeout — native event replay and UX

The 1.8s Console counts from the first successful live fixture were
inflated by CDP historical replay during `Log.enable`/`Runtime.enable`.
`crates/zephium-engine/src/platform/windows/zeus_diagnostics.rs` now
counts events **only after the relevant CDP domain-enable completion**,
and the source contract regression test requires these filters.
After a fresh full Windows QA build **PASS**, actual Desktop-controlled
Zeus Work displayed **276 nodes / warnings 2 / errors 2 / requests 2 /
failed-or-cancelled 0** with the localhost fixture generating events.
After stopping synthetic generation, a subsequent Work report displayed
**286 nodes / warnings 0 / errors 0 / requests 0 / failures 0**.
These are the observed *bounded event counts*; sample receipt and
Stop/lifecycle race verification still need independent physical tests.

New independent **P1 Work/Browse navigation UX failure** observed via
Computer Use: leaving Work with the browser-mode toggle emitted a
`browser.return-failed` / cannot-verify-operation notification and left
the user in Work; selecting a regular tab opened a Work web preview.
Do not claim standard Chrome-style Work-to-Browse navigation fully usable.
Root cause is not established. Trace the native `browser.return` command,
`frame/src/domain/surface/surface.svelte.ts`, the WorkWorkspace `flushView`
gate and tab-presentation admission using a controlled QA profile. Preserve
pending Work drafts rather than forcibly changing the active surface.

The owner requires **non-developer UX**. Retain the one-action page
diagnostic with explicit native OS consent, automatically released
authority, plain-language feedback and expandable technical details.
Do not reintroduce the former four-button QA procedure in the main UI.

## 2026-11-19 owner direction — root-cause fixes, no added UX burden, Desktop consent

Owner instructed: **remove genuine warnings/errors at their source; keep the
G0–G7 product North Star unchanged; obtain explicit permission before any
new Desktop/Computer Use session; do not burden ordinary users with extra
steps in the name of safety.** The previously authorized Desktop session
does not authorize further Desktop operations. This continuation used only
non-GUI repo/code bridge, static/regression checks and build tooling.

**Definite source mismatch behind Work → Browse return failure:**
`desktop/src/lib.rs::restore_browser_chrome` demanded that the active tab
ID have exactly **one matching `[data-zephium-tab-id]` in the entire DOM**.
But `ZeusTopChrome.svelte` draws the persistent tabstrip and
`TabRail.svelte` / `TabRow.svelte` / `EssentialsRail.svelte` / Work's
`BrowserPane.svelte` can draw another entry for the same tab. A correct
multi-view Zeus UI therefore failed its own native identity check. The
repair scopes both `restore_browser_chrome` and
`apply_chrome_presentation` to the **single canonical**
`.zeus-top-tabstrip [data-zephium-tab-id]` and preserves strict ID, URL,
projection revision, title and active address checks. Duplicate tab views
outside the canonical strip are allowed; duplicate canonical rows still
fail closed. This is an internal security-contract correction, not an
exception, disabled integrity check or new confirmation prompt.

`frame/src/app/browser/Shell.svelte` now makes top-tab clicks ordinary
native `tabs.activate(id)` in Work as well as Browse: the persistent top
strip acts like Chrome's tab bar, instead of silently opening a Work-only
preview. The embedded Work preview remains a separate Work-specific feature.
Frontend `motion.svelte.ts` no longer captures a mutable Svelte `$state`
in its one-shot launch fallback; the initial configuration is immutable,
removing `state_referenced_locally` at its cause. The test configuration
`vitest.bench-commands.ts` now imports its TypeScript module with `.ts`,
removing the reported Vite native-config-loader extension warning.

**Verification boundary:** the new canonical-selector source contract and
the existing Browser UI component tests PASS (including simulated Work top
tab clicks), and the original launch unit tests PASS. A Windows Rust type
check and Vite warning audit are part of the non-GUI verification. None
of these tests by themselves prove the native Work → Browse window transition
on a physical display; the user must authorize a new Desktop session before
that particular acceptance test. Do not mark the full native transition
PASS without it. The localhost fixture's intentionally generated warnings,
errors and failed fetches remain available to test the collector; suppressing
them would destroy the test rather than solve a product defect.

**Non-GUI verification for the source corrections:** Windows Native QA MSVC
`cargo check -p zephium-desktop --features zeus-native-qa --locked -q`
**PASS**. New canonical-selector/QA contract tests **6/6 PASS**;
Svelte Chromium Shell component suite **5/5 PASS** including Work's top
tab click; launch-motion unit tests **3/3 PASS**; frontend
`svelte-check` **0 errors / 0 warnings**; ESLint, Node TypeScript compiler
and CSS stylelint **PASS**. Production Vite browser build **PASS** without
the `state_referenced_locally` warning. None of these are physical native
Work → Browse acceptance evidence. Desktop Use was not invoked.

Two further build advisories had independently verifiable sources:
the NotesView/TimeView lazy chunks were materially **below stale recorded
bundle budgets**, so the repository's official `pnpm run budgets` was used
to recalibrate `frame/bundle-budgets.json` to current emitted graphs. This
tightens the budget instead of suppressing warnings or raising limits.
An **orphaned legacy CSS rule** in `frame/src/styles/browser.css` referred
to a non-existent `/zephium-wordmark.svg`. No Svelte markup uses the rule;
it and its media/forced-colors variants were removed. The upstream
onboarding's real **inline** vector remains intact and attributed; Zeus's
native home branding is unchanged. The final production Vite build was
**PASS**, with none of these three targeted warning sources appearing.

## 2026-11-20 — owner-approved Desktop / full QA rebuild supersedes earlier NOT_TESTED

**Newer source-of-truth:** `docs/zeus/NATIVE_QA_DESKTOP_20261120.md`.
The owner expressly approved **this** Desktop session. Rebuilt the exact
`7545f25` commit with the full native QA build script (main Vite,
onboarding Vite and Windows MSVC Cargo: all **PASS**), launched the
independent `app.zeus.native-qa` browser, and opened the loopback-only
`http://127.0.0.1:18718/` fixture in a new regular tab.

**P1 native Work → Browse acceptance is now PASS for the controlled
localhost tab:** mode toggle returned to actual page without
`browser.return-failed`; the persistent top tab selected *while in Work*
also returned to normal Browse rather than opening a Work preview. Repeated
mode return remained successful. This supersedes the 2026-11-19 source-only
and Desktop FAIL observations, not full tab/window/split regression gates.

**Native diagnostic evidence:** stopped fixture gave
`46 nodes / 0 warn / 0 error / 0 request / 0 failure`; active fixture gave
`209 / 2 / 2 / 2 / 0`, exactly identifying a small number of intentionally
emitted synthetic events. `もう一度診断` acquired another report without the
previous failure; a later stopped-fixture reading gave `301 / 0 / 0 / 0 / 0`.
Explicit Windows permission refusal left the user-visible cancelled state,
and another consented diagnostic worked afterward. One retry sampled zero
new events while the fixture generator was still active; 1.8s event counts
cannot establish absence of past/future errors or guarantee hidden-page
timer progress. A **positive** Network.loadingFailed and physical Stop
mid-sample/race remain unverified. Product G6 completion is still NOT_MET.

The synthetic generator was stopped and the QA window left in Browse on
localhost; unrelated private browser windows/tabs were not controlled.
**Future Desktop Use needs new express owner permission.**
