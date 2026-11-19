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
