# Zeus Native QA — actual Windows Desktop acceptance, 2026-11-20 JST

## Scope and evidence boundary

- **Owner explicitly authorized this Desktop/Computer Use session** to rebuild
  isolated Zeus, verify Work → Browse return, and test
  `http://127.0.0.1:18718/`. Authorization does **not** carry to a future
  Desktop session. No Chrome/user application was controlled.
- Branch `feat/zeus-ui-first-fullframe`; code HEAD **`7545f25`** before QA.
- `scripts/zeus/build-native-adblock-qa.ps1`: main Vite **PASS**, onboarding
  Vite **PASS**, locked Windows MSVC Cargo **PASS**. Generated isolated
  `%TEMP%\zeus-cargo-ascii-target\debug\zephium-desktop.exe`, QA product
  `Zeus Native QA`, app identity `app.zeus.native-qa` (not a release build).
- A loopback-only fixture already listening on `127.0.0.1:18718` answered
  HTTP **200** with the expected QA page. Reused that server; did not inspect
  unrelated private tabs restored in the isolated QA profile.

## Native browser-return acceptance

1. Opened a **new ordinary tab**, navigated it to the localhost fixture and
   verified its actual HTML rendered inside the native content view.
2. Entered Work using the top briefcase. Clicked the sidebar mode's **Browse**
   button. **PASS:** actual localhost content became visible; no
   `browser.return-failed` overlay appeared.
3. Entered Work again, clicked the **selected ordinary top tab** in Zeus's
   persistent tabstrip. **PASS:** native content returned; the tab was **not**
   hijacked into a Work-only preview. This validates the visible effect of
   `7545f25`'s canonical-top-chrome selector and top-tab activation fix.
4. Repeated Work → Browse mode return while inspecting fixture events and
   after stopping them. **PASS** on the observed transitions; Work state did
   not leave the UI stuck behind a modal or navigation failure notification.

**Narrow native return PASS**, not a blanket confirmation of every
tab/profile/split/window/focus race or site outside the controlled fixture.

## Real native read-only diagnostic acceptance

The Work UI displayed one `このページを診断` action. Each permitted run opened
the native Windows dialog **`Zeus — ページ診断`**, whose scope was limited to
short-lived read-only selected-tab counts without page content, URL, cookie,
password or AI-provider disclosure. After the OS approval the UI acquired
a report automatically and exposed counts only after `詳細を見る`.

| Fixture condition | DOM nodes | Warnings | Errors | Requests | Failed/cancelled | Observed outcome |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| Stopped, first read | 46 | 0 | 0 | 0 | 0 | PASS |
| `検証イベントを開始（90秒）`, generator running | 209 | 2 | 2 | 2 | 0 | PASS: actual event detection |
| Immediate **`もう一度診断`** with same tab | 201 | 0 | 0 | 0 | 0 | PASS: report acquired; activity not detected inside this exact window |
| Manually stopped generator, then read after OS refusal/regrant | 301 | 0 | 0 | 0 | 0 | PASS: no stale event accumulation |

- A selected tab can be sampled more than once without the historical
  `ページを診断できませんでした` failure. The previously observed repeatability
  failure is **not reproduced in this fixture sequence**, not proven
  impossible under lifecycle/focus/revocation races.
- The generator was **still active** when its second 1.8s window displayed
  zero new events; on returning to Browse it was at tick 79/120. This is a
  **sample-window limit**, not evidence that the active page had no errors.
  Background WebView timer throttling is a plausible but **not verified**
  explanation. Do not claim unconditional detection of activity on hidden
  pages without native timing evidence.
- The 1.8s live sample had no synthetic `/aborted` completion inside its
  observed window (`failed_or_cancelled=0`). This run **does not** establish
  positive `Network.loadingFailed` detection; source/unit verification from
  previous work remains separate.
- Explicitly clicked **`やめる`** in the Windows consent dialog. **PASS:**
  Work displayed `ページ診断をキャンセルしました。ページの情報は取得していません。`
  without collecting or displaying a report. A subsequent authorized
  fresh run successfully acquired the stopped-fixture report.
- Native Stop is called in the component's `finally` and separately guarded
  by Rust lease/expiry source contracts, but **Stop during an active 1.8s
  sample**, document navigation mid-sample, profile changes and browser
  crashes were **not physically tested** in this session.

## Product status and remaining gates

**PASS for this scope:** clean native QA rebuild; actual UI Work→Browse via
two entry points; localhost page display; native OS permission dialog;
read-only zero versus synthetic nonzero event counts; retry after a
successful sample; refusal followed by safe regrant. The generator was
stopped at the end and the isolated Zeus app was left in **Browse** on the
localhost fixture. Personal browser apps were not interacted with.

**NOT COMPLETE:** Full Developer Agent permissions and correlated DOM/Network
detail, model-side Work tool, control permissions, exhaustive native Stop
and race testing, Twitch VOD/YouTube blocker acceptance, startup/search
latency, daily Chrome replacement and independently branded installer. The
owner's deferred Google/YouTube sign-in parity remains deferred, not passed.

`zeus/product.json` now records the sample as a **localhost-native partial
PASS with full lifecycle NOT_QUALIFIED**, instead of the superseded blanket
"not-native-qualified" label. Full Developer Agent status remains planned;
this is an evidence-status update, not a feature promotion.

**UX invariant:** Internal native document authentication, receipt matching,
lease expiry and Stop remain automatic; no multi-step engineering QA
process belongs in the normal user UI. Any future Desktop Use requires the
owner's new explicit permission.

## Later 2026-11-20 Desktop follow-up — repeat-use observation

- Revisited the already-running isolated `Zeus Native QA` window and its
  loopback-only Developer Agent fixture; no personal site or browser tab was
  deliberately opened or diagnosed. The native permission dialog and a
  completed diagnostic result were observed again in Work.
- In additional automated Desktop interaction, clicking `もう一度診断` after a
  completed report sometimes yielded `診断できるページがありません` with **no new native
  consent dialog**. Returning to a known localhost fixture tab through the
  persistent top tabstrip, then opening Work, permitted a fresh native consent
  and completed report. The displayed message maps to the native
  `no_eligible_tab` admission result. This is an **observed repeat-use edge
  case**, not proof of its cause; focus transitions, selected-tab attestation
  and automation timing need to be distinguished from a normal-user defect.
- An attempted in-flight cancellation experiment encountered stale Desktop
  accessibility references before the required input sequence completed;
  therefore **mid-sample Stop is still NOT_TESTED**, not PASS or FAIL.
  Navigation/profile/focus/crash races remain NOT_QUALIFIED. No product code,
  credential state or release binary was changed in this follow-up.
- The isolated QA application was returned to Browse. Neither this follow-up
  nor the earlier narrow localhost PASS qualifies the full Developer Agent or
  authorizes starting external MCP plugins.

## Further 2026-11-20 rebuild and authorized Computer Use

**Exact source baseline:** branch `feat/zeus-ui-first-fullframe` at
`4bc757c` before these changes. User authorized independent Computer Use
within isolated Zeus QA. No owner Chrome tabs, browsing data, accounts or
credentials were intentionally accessed.

### Concrete source correction and checks

- `frame/src/app/zeus/ZeusObserveReadiness.svelte` no longer issues an
  unscoped native Stop from a stale arm/snapshot completion *after* Cancel,
  unmount or a replacement diagnostic. Those transitions already revoke
  the old native permission, and the old callback must not revoke the
  newer permission. This is a UI/native lifecycle race fix, **not** a
  bypass of the existing native OS consent or receipt checks.
- Added two Chromium component regressions for delayed snapshot and delayed
  consent completion following cancellation and immediate replacement.
  Focused Chromium suite **5/5 PASS**; focused ESLint and Prettier **PASS**.
- Existing `vitest.bench-commands.ts` uses an explicit `.ts` import, but
  the shared TypeScript configuration did not permit it. Added
  `allowImportingTsExtensions: true` to `frame/tsconfig.json` under
  its existing `noEmit: true` and bundler module resolution. Subsequent
  Svelte check **0 errors / 0 warnings** and Node TypeScript check **PASS**.
- Closed the previously running isolated QA normally, then
  `scripts/zeus/build-native-adblock-qa.ps1` completed **main Vite PASS**,
  **onboarding Vite PASS**, and **Windows MSVC Cargo PASS**. Isolated
  executable was updated at approximately 08:27 JST. The localhost fixture
  answered HTTP 200.

### New executable: direct observation, not simulation

- Re-launched only the isolated `app.zeus.native-qa` app and selected a
  new ordinary tab navigated to `http://127.0.0.1:18718/`. The native
  Windows `Zeus — ページ診断` consent appeared; a clean approved diagnosis
  produced an actual Work `診断結果` group: **PASS** for the one-tab local
  read-only result path.
- On the old executable, approved diagnosis followed by a **physical
  mid-sample `キャンセル`** displayed the cancellation state with no
  result, and subsequent permission/regrant and Work-hide/reenter
  diagnostics succeeded. This proves visible cancellation UX on that run,
  **not** independent native receipt-revocation coverage.
- On the rebuilt executable, repeat diagnosis after a success
  **sometimes** produced `ページを診断できませんでした`, including a
  cancel-during-sampling attempt. Later repeated approved diagnoses on
  the same new fixture tab **did** produce `診断結果` again. Thus a
  repeat-use reliability defect remains **intermittent / root cause
  UNKNOWN**, despite the new stale-frontend-callback regression pass.
  A restored historical localhost tab also showed a post-consent failure
  until a new normal fixture tab was used.
- A deliberate native approval followed immediately by the top-chrome
  Reload control during sampling yielded the safe no-report error state,
  rather than an accepted diagnostic report: **observed fail-closed UI**
  for this one reload race; navigation timing/receipt and callback
  ordering were not independently instrumented, so broader navigation
  revocation remains **NOT_QUALIFIED**.
- The rebuilt QA window was left in Browse; the synthetic fixture generator
  was stopped. No personal profile, Google login or external MCP testing.

### Remaining prioritized acceptance

1. Investigate the *intermittent* repeat-use native failure with
   **privacy-safe** per-stage outcome codes/timing (preflight, consent,
   engine witness, CDP response, post-attestation, Stop). Check asynchronous
   `Log/Runtime/Network/Performance.disable` versus next enable and
   cancellation queue ordering; **these are hypotheses, not established
   causes**. Do not collect raw URLs or content or relax native identity.
2. Physical same-tab Cancel -> immediate regrant, profile/focus/crash
   invalidation, native receipt-denied late disclosure, positive
   `Network.loadingFailed` and debugger coexistence remain
   **NOT_QUALIFIED** as full release gates.
3. Complete bounded, redacted DOM/Console/Network details and authorized
   Work model tool integration before starting the already-planned local
   Codex / remote ChatGPT MCP plugins. Google/YouTube sign-in remains
   **owner-DEFERRED**, and user-facing multistep QA controls remain forbidden.

**StackMarshal lifecycle:** historical Native Agent Run
`20261119-083745-0289bb44` was found stuck at
`INVOCATION_CHECK` without task graph/activity; the actual
`stackmarshal stop CHECKPOINT_READY` command produced its checkpoint
files. Do not label it `COMPLETE`, or start a duplicate Run just to
count this direct-MCP work retroactively.

## 2026-11-20 follow-on source-only repeat-diagnosis repair

- **Scope:** No new owner permission was given for Desktop Use in this
  continuation; do not label the following a rebuilt Windows physical PASS.
- **Identified causal hazard:** A Windows `Focused(false)` event from the
  native OS consent dialog called
  `stop_on_window_focus_loss()` (which deliberately preserved an unarmed
  pending consent) and **also unconditionally queued a WebView2
  `cancel_active()`**. This meant a focus event associated with a dialog
  having no running CDP sampler could cancel a subsequently started
  diagnostic on the same STA. The actual intermittent failure has not been
  uniquely attributed to this race; other causes remain open.
- **Source correction:** `WorkObserveOwner::stop_on_window_focus_loss()`
  now returns whether a live lease needs native collector cancellation.
  A pending OS dialog or read-only preflight has no collector to cancel;
  preflight is still revoked on real focus loss. A live lease still revokes
  synchronously and requests native cancellation. Poisoned state fails
  closed. No change to the native per-document consent/receipt checks and
  no new user-facing controls.
- Added/extended Rust tests covering pending native consent, idle focus,
  read-only preflight and authorized lease invalidation; no real page
  content is accessed. The first Windows `cargo test` invocation lacked
  its mandatory isolated `TAURI_CONFIG` and was rejected by the build
  guard. A corrected non-`--lib` invocation was blocked from replacing
  the still-running isolated QA executable (Windows access denied). The
  running app was not terminated. Tests were then retried with
  `cargo test -p zephium-desktop --lib --features zeus-native-qa`,
  targeting a library test executable without overwriting the live app:
  **33/33 `zeus_work_observe::tests::` PASS**, 0 failures, 386 unrelated
  tests filtered out. This is a Rust unit pass, **not** a desktop
  repeat-diagnosis acceptance result.
- **Remaining QA gates:** repeat-diagnosis reliability must be measured in
  a new authorized Computer Use turn; observe native preflight, post-dialog
  and CDP-completion failure stages without logging URLs/content. The
  asynchronous CDP domain enable/disable ordering is still an unverified
  race hypothesis, not a proven root cause. Do not start the external
  Codex/ChatGPT MCP plugins until the Native Developer Agent's live
  admission and sampler lifecycle are qualified.
- **StackMarshal:** A new bounded Run `20261120-002605-6c3ddffe` was
  launched as required for Native Agent permission-related work. Its own
  phases did not advance beyond `INVOCATION_CHECK`, so it was honestly
  stopped with `CHECKPOINT_READY`, yielding actual checkpoint files.
  Source edits and Rust tests above happened via direct MCP; do not
  attribute them to a completed StackMarshal task graph.

## 2026-11-20 09:54–10:13 JST — owner-authorized rebuilt Windows Desktop QA

**Permission and scope:** The owner expressly approved a new Computer Use
session in this chat. Only the isolated QA executable
`%TEMP%\zeus-cargo-ascii-target\debug\zephium-desktop.exe` and a newly
created ordinary tab at `http://127.0.0.1:18718/` were operated. No Chrome
window, personal-site tab, account, credential, or user browsing record was
deliberately inspected or changed. This is distinct from previous sessions.

**Build identity:** clean branch `feat/zeus-ui-first-fullframe`, source
`a782cd5` (`fix(zeus): skip native cancel when OS consent has no sample`).
The previous QA app was closed normally via Desktop Alt+F4; no force-kill
was used. `powershell -NoProfile -ExecutionPolicy Bypass -File
scripts/zeus/build-native-adblock-qa.ps1` reported **main Vite PASS**,
**onboarding Vite PASS**, and **MSVC Cargo PASS**, updating the isolated QA
binary on 2026-11-20 at 10:00 JST. The fixture served HTTP 200.

### Physical Computer Use results

- **Clean selected-tab reads:** Four back-to-back consented diagnostics on
  the **same new localhost fixture tab** each showed a separate native
  Windows `Zeus — ページ診断` permission dialog and then a real Work
  `診断結果` group. **4/4 consecutive clean reads PASS**. A fifth clean
  success followed the negative tests below, not consecutively without
  interruptions. Previously intermittent `ページを診断できませんでした`
  was **NOT reproduced** in these clean repeat attempts.
- **In-flight Cancel:** Accepted native permission and clicked visible
  `キャンセル` while the bounded sample was busy. Work showed
  `ページ診断をキャンセルしました。ページの情報は取得していません。`
  and **no diagnostic report**. **PASS for physical visible Cancel**,
  not independent proof that every late CDP callback was rejected.
- **Native refusal:** On a fresh attempt selected `やめる` in the OS
  permission dialog. No page report was displayed. A subsequent, separately
  approved attempt on the same tab produced `診断結果` again: **PASS** for
  refusal and recovery.
- **Synthetic Console and Network signal:** Started the fixture's
  `検証イベントを開始（90秒）` in Browse, returned to Work, granted native
  consent, and obtained an actual `診断結果` with **164 DOM nodes,
  2 warnings, 2 errors, 2 network requests, 0 failed/cancelled**
  within its displayed 1.8-second sample window. **PASS** for positive
  DOM/Console/Network-request observation. A repeated approved sample
  yielded another report but **0 new events**; this does not prove a
  90-second event generator was still active during that later sample.
  **Positive `Network.loadingFailed` remains NOT_QUALIFIED.**
- **Work → Browse → Work:** Used the fixed visible top-chrome toggle and
  verified the *actual* Browse fixture controls were interactable.
  The synthetic generator was explicitly stopped. **PASS**.
- **Reload race:** In Work, approved a new native diagnostic and
  immediately clicked the normal browser Reload control before the
  sampling window settled. Work showed
  `ページを診断できませんでした。読み込み完了後に、もう一度お試しください。`
  **without exposing a result**; after the reload settled, a new native
  consent and fresh diagnostic returned `診断結果`: **PASS for observed
  fail-closed UI and successful recovery**. This is one race observation,
  not full native receipt/revocation interleaving coverage.

**End state:** Isolated QA was returned to Browse and the fixture displayed
`停止中`. The rebuilt QA remained open, with no synthetic event generation
running. No production release or external MCP adapter was changed.

**Interpretation:** The recent focus-loss cancellation correction is
consistent with these successful same-tab repeats, but causality is not
proven from a small sample. Native Developer Agent is still **NOT FULLY
QUALIFIED**: account/profile/focus/crash races, actual late-data egress
denial, positive network-failure measurement, Work model-side tools,
redacted advanced diagnostics, and standalone daily-browser acceptance
remain open. Google/YouTube login remains **owner-DEFERRED**; Codex and
ChatGPT external MCP plugins remain future stages after the native agent.

## 2026-11-20 ~10:37 JST — source-only CDP cleanup and positive-failure fixture

**Permission:** This is a new continuation without fresh Desktop/Computer
Use approval. No GUI interaction or physical WebView2 diagnosis was
performed. Earlier Desktop QA results above remain historical evidence,
not new acceptance of these source changes.

### Narrow product changes

- The old `Network.loadingFailed` fixture generated a connection reset
  once every **three 750ms ticks**, i.e. every **2250ms**, while the native
  diagnostic lasts only **1800ms**. A zero count was therefore possible
  even with an otherwise working listener. The **localhost-only** fixture
  now emits a deliberately aborted request **every 500ms tick** for 180
  ticks (90s), alongside a successful request, Console warning/error and
  bounded DOM mutation. This changes only the isolated QA fixture, not
  users' websites or Zeus browsing behavior.
- Native `zeus_diagnostics.rs` previously issued a domain
  `*.disable` only when the asynchronous `*.enable` callback had
  already acknowledged success. If a sample stopped during an outstanding
  enable, cleanup could run first, and the late enable could leave the
  CDP domain active. `DomainLifecycle` now distinguishes an accepted
  enable **dispatch** from an acknowledged enable; a matching disable
  is submitted for every accepted dispatch when the sample settles,
  including a not-yet-acknowledged request. Late callbacks are ignored
  for stopped samples and cannot start `Performance.getMetrics`.
  Reporting still treats unacknowledged domains as **unmeasured**, never
  a fabricated measured zero.
- **Remaining caution:** CDP async disable completion ordering, late
  callbacks at the native browser boundary, and interference with an
  unrelated debugger still require physical Windows regression.
  Source tests prove the new dispatch-vs-acknowledgement policy, not
  externally visible WebView2 protocol correctness.

### Verification and fixture identity

- `node --test scripts/zeus/serve-developer-agent-fixture.test.mjs`:
  **1/1 PASS**, including loopback aborted connection behavior and
  source assertions for the intended 500ms / 180-tick schedule.
- `cargo test -p zephium-engine --lib --features
  zeus-native-document-witness --locked zeus_diagnostics::tests::`:
  **5/5 PASS**, including new in-flight enable cleanup policy.
- `cargo check -p zephium-desktop --features zeus-native-qa --locked`
  with the isolated `desktop/tauri.zeus-qa.conf.json` override:
  **PASS**. The existing live isolated QA app was **not** rebuilt,
  overwritten, closed or used for this continuation.
- The localhost HTTP process was found serving the *old in-memory*
  fixture even after the file changed. Its executable and command line
  were verified as this exact `serve-developer-agent-fixture.mjs` process;
  **only that fixture process** was restarted. A new HTTP 200 response
  confirmed the **500ms** fixture and absence of the old one-in-three
  schedule. No personal-site or remote address was contacted.
- StackMarshal bounded Run `20261120-013859-b0b66a26` started but
  remained at `INVOCATION_CHECK`; actual `CHECKPOINT_READY` files
  were emitted by `stackmarshal stop`. No claim of Run COMPLETE or
  in-Run implementation activity. Direct MCP completed the changes.

### Next gate

With **new owner permission for a future Desktop session**, rebuild the
isolated QA executable and explicitly verify nonzero
`Network.loadingFailed`/FailedOrCancelled events from the new live fixture,
followed by repeated diagnostic Stop and regrant. Do not accept a source
test alone as native positive-event proof.

For the next **Work-model integration** stage, reuse
`crates/zephium-app/src/work_lead/tools.rs`'s `LeadToolSet` contract
and `work_lead/registry.rs`, not a second model runtime. The existing
Windows native UI dialog expressly promises **no AI disclosure**;
therefore the existing local report cannot silently be fed to a model.
Design a separately and clearly consented, ephemeral sanitized-report
handoff through the native authority/Work approval path before enabling
any model-facing diagnostic tool. Keep raw CDP handles, tab IDs, page
text, URLs and credentials out of the model interface, and do not yet
enable the external Codex/ChatGPT MCP adapters.

## 2026-11-20 11:09–11:25 JST — newly authorized Windows physical QA of 6ae3771

**Scope / authorization:** The owner expressly permitted a new Computer Use
session in this conversation. The isolated
`%TEMP%\zeus-cargo-ascii-target\debug\zephium-desktop.exe` was the
only graphical application controlled. The existing instance was closed
gracefully with Alt+F4; its process was confirmed exited. A fresh regular
QA tab was created and navigated only to `http://127.0.0.1:18718/`.
Other restored tabs, Chrome, personal accounts and credentials were **not
selected or operated**. The localhost fixture was confirmed to be the
new 500ms implementation (HTTP 200).

**Rebuild:** `powershell -NoProfile -ExecutionPolicy Bypass -File
scripts/zeus/build-native-adblock-qa.ps1` **PASS**, including main and
onboarding Vite builds and Windows MSVC Cargo build. The isolated
`zephium-desktop.exe` was rebuilt on 2026-11-20 at **11:15:56 JST**
from source commit `6ae3771` (the source-only CDP late-enable cleanup
and updated failure fixture).

### Real WebView2 acceptance observations

1. **Positive network failure collection — PASS:** Clicked
   `検証イベントを開始（90秒）` on the localhost page, opened Work,
   selected `このページを診断`, saw the real Windows native
   `Zeus — ページ診断` consent and clicked `診断を許可`. Work
   showed a real `診断結果`. The 1.8-second details reported
   **warning events 2, error events 4, network request events 4,
   failed-or-cancelled events 2**. This is the first observed positive
   `Network.loadingFailed`-compatible failure-event count on this
   isolated native QA path; the synthetic server deliberately resets its
   own loopback connections. Console totals are severity event counts
   and can duplicate Log/Runtime streams, not unique JS errors.
2. **Repeatability — PARTIAL PASS:** A repeated independently approved
   diagnostic on the same Work tab completed successfully with a real
   report but **0 events** in the 1.8-second measurement window. A
   subsequent Browse check found the fixture still showing an
   `イベント生成中` counter; this does **not** prove the page was
   generating ticks *during* that zero-count Work sample. Whether
   background WebView2 throttling, visibility, or CDP timing caused
   this is **unresolved**; do not label the measured zero a collector
   failure or a full pass for continuous event observation. Restarted
   the fixture from Browse and obtained **two additional separate
   native-consented reports** with the same positive counts
   (2 warning / 4 error / 4 requests / 2 failed-or-cancelled).
   Thus three positively measured samples are evidenced; a zero-count
   sample still needs attribution.
3. **In-flight Cancel — PASS (visible):** A separate native-consented
   retry was cancelled from Work while `キャンセル` was visible
   during collection. Work showed
   `ページ診断をキャンセルしました。ページの情報は取得していません。`
   with no `診断結果`. A newly requested native consent after Cancel
   produced `診断結果` again. This validates the physical UI behavior
   and recoverability, not every hypothetical late CDP callback race.
4. **Navigation/reload race — PASS (visible fail-closed):** Immediately
   reloaded the fixture after approving a new diagnostic. Work showed
   `ページを診断できませんでした。読み込み完了後に、もう一度お試しください。`
   and **no result**. After the reload, another explicit native
   permission yielded a new `診断結果`: recovery PASS. This does not
   prove full atomicity under all renderer/profile transitions.
5. **Native OS refusal — PASS (visible):** Opened the real
   `Zeus — ページ診断` confirmation for the isolated localhost tab,
   selected `やめる` rather than Allow, and Work returned
   `ページ診断をキャンセルしました。ページの情報は取得していません。`
   with no report. This refusal is independent of any earlier
   accepted diagnostic.
6. **Clean end state:** The isolated QA was returned to Browse;
   the fixture was visibly `停止中`. The QA app was left open in
   Browse; no synthetic requests were left running.

**Additional zero-count probe:** To check whether Work completely freezes
the synthetic timer, the fixture was restarted in Browse (visible
`イベント生成中: 2/180`), Work was opened, a bounded observation interval
passed, and Browse was reopened. The visible counter had advanced to
`51/180`; thus it was **not permanently stalled for that interval**.
After switching back to Work, another native-consented diagnostic again
showed **2 warnings, 4 errors, 4 requests and 2 failed/cancelled events**.
This does not isolate tick timing precisely within the earlier 1.8-second
zero-count sample, and does not identify its cause. The generator was then
explicitly stopped and its `停止中` status was observed in Browse.

**StackMarshal truthfulness:** Scoped Run
`20261120-020952-9ca894f6` launched for physical QA but remained in
`INVOCATION_CHECK`, with no live implementation/verification task graph.
It was stopped to actual `CHECKPOINT_READY` checkpoint files. The
rebuild, Computer Use and recorded results above were performed directly;
this is **not** a completed StackMarshal workflow.

**Product decision:** The previous `Network.loadingFailed`
NOT_QUALIFIED gate now has **narrow physical positive-event evidence**,
not a broad production qualification. No additional product-code changes
were indicated by this bounded test; do not add UI controls to hide the
remaining gaps. Next engineering gates are the unexplained zero-count
window, CDP debugger coexistence/late async teardown, complete
tab/profile/crash/focus isolation, and a distinctly consented **model
disclosure** path to the existing Work tool runtime. Existing local
report consent continues to prohibit AI disclosure; no Codex/ChatGPT MCP,
remote release, or Google/YouTube login work is approved by this test.
