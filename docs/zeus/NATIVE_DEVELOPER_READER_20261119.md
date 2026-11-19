# Zeus Native Developer Agent — first real WebView2 CDP reader

**2026-11-19 | Status: isolated Windows QA localhost collection PASS,
broader native acceptance NOT_TESTED.**
The owner explicitly chose **native Developer Agent first; external Codex and
ChatGPT plugins later**. Earlier readless permission and lifecycle milestones
were historically correct but no longer describe the current source.

## Implemented

- `ZeusObserveReadiness.svelte`: one ordinary-user action
  **`このページを診断`**, which checks the native scope, requests explicit
  Windows OS permission, samples once, then immediately revokes the
  existing short-lived (at most 30-second) selected-tab Observe lease.
  The original four-button QA sequence was replaced after a real Windows
  computer-use UX review. Work shows a concise plain-language summary;
  numeric values and caveats are available through `詳細を見る`. No AI
  provider or external MCP endpoint receives the report.
- Privileged QA-only Tauri `zeus_observe_qa_snapshot`: a typed local report,
  no URLs, titles, tab IDs, credentials, bodies, cookies, form values, or
  private page text. Ordinary builds return inert `unavailable`.
- `WorkObserveOwner::selected_diagnostic_snapshot`: rechecks the trusted
  Shell-selected regular tab and current native committed WebView2 document
  **before and after** sampling. At delivery, the same opaque receipt,
  document, 30s expiry and revocation are checked under the native mutex;
  a four-second deadline bounds a stalled native reply.
- Windows `zeus_diagnostics.rs`: fixed CDP `Performance.getMetrics` read of
  numeric `Nodes`, capped at 1024 (a saturated node count, NOT a DOM outline
  or exact count above 1024). Temporary **1800ms** listeners collect the
  number of `Log.entryAdded` warnings/errors and the number of
  `Network.requestWillBeSent` events. Network event arguments are never
  decoded; Log is decoded transiently only to the severity enum. No headers,
  URLs, bodies, or script/DOM content enter `SafeReport`.
- **Later 2026-11-19 collector extension:** `Runtime.consoleAPICalled`
  warning/error/assert events and `Runtime.exceptionThrown` now join the
  browser `Log.entryAdded` counts. This closes a functional blind spot:
  browser Log alone is not JavaScript `console.error`. Runtime console
  classification discards arbitrary arguments/stack content immediately;
  exception event payloads are not requested. A single occurrence can
  appear on multiple CDP streams, so values are **severity event counts,
  not deduplicated unique errors**. `Network.loadingFailed` is counted by
  event arrival, with no event JSON read; it includes cancellation and is
  honestly labelled **中断・失敗イベント**, not definite connection failure.
- The snapshot is returned as the existing bounded `SafeReport` facts:
  `DomCategory::NodeCount`, Console warning/error counts, and Network
  `Other/Unknown/Unavailable` request counts. `None` / `not_instrumented`
  means the category was not measured, **not** that its true count was zero.
  Measured zero means only no events during the 1800ms observation window.
  `NetworkOutcome::FailedOrCancelled` carries this additional bounded count.
- Native `cancel_active` removes listeners and cancels the sample on explicit
  Stop, focus loss, observed Shell/engine invalidation and disabling Work;
  the cancellation dispatch to the WebView2 STA is asynchronous, but the
  Work-owner receipt revocation occurs immediately, denying late disclosure.

## Remaining blockers to call the Developer Agent **complete**

1. **Broader physical Windows QA:** the localhost fixture now supplies a
   **real one-tab CDP report** on a native QA binary (see evidence below).
   Still validate Stop *during* collection, navigation, tab/profile changes,
   focus loss, crashes, expiry, performance and debugger coexistence.
   One localhost success does not qualify every site or the full agent.
2. **Useful page diagnosis:** capture bounded, redacted DOM *structure* and
   diffs; Console error classification beyond counts; Network request type,
   status, failures, timings and correlatable events. Must not expose raw
   CDP, page JS, cross-tab data, credentials or DRM media.
3. **Work AI tool integration:** create a real approved diagnostic tool on the
   existing Work task/approval path so the model can inspect sanitized
   evidence only when independently authorized. Local Work UI displaying
   numeric facts is **not** model invocation or autonomous debugging.
4. **Separate Control authority:** consented navigation/reload/selection,
   with post-action verification, never inferred from read-only Observe.
5. **Production gates:** native security, failure/restart tests, privacy/
   performance verification and UX review, then packaging/release. The
   entire Developer Agent is still **incomplete** and plugins are deferred.

## Tests and manual trial

**Final source/binary verification (later 2026-11-19):** Windows MSVC
`cargo check -p zephium-desktop --features zeus-native-qa --locked`
**PASS**. Main-frame and onboarding Vite builds **PASS** while retaining
the strict 24-request startup graph cap; the native Windows QA `cargo
build` **PASS**, producing the isolated
`%TEMP%\zeus-cargo-ascii-target\debug\zephium-desktop.exe` after the
Runtime/Network collector extension. Rust `zeus_work_observe::tests`
**32/32 PASS** (including Stop/expiry/five typed numeric reports).
Engine collector parser/listener tests **4/4 PASS**. The focused native/
Zeus source contract tests **18/18 PASS**, fixture server **1/1 PASS**,
Svelte diagnostics **0 errors/warnings**, and frontend ESLint **PASS**.
The initial full build had failed on the native asset cap; this was fixed
by combining already-eager small UI controls, **not** raising the cap.
The above paragraph describes the earlier source/binary verification.
**Subsequent real Windows computer-use testing** confirmed that the native
UI was initially too technical (four tiny controls) and that an OS consent
approved from the simplified UI initially ended in `unavailable`.
The WebView2 source had invoked `Performance.getMetrics` **without enabling
the Performance CDP domain**. The reader now calls `Performance.enable`,
reads metrics from the successful enable callback, and disables the domain
at sample settlement. This is a genuine native failure found and repaired,
not a simulated test pass.

After another complete QA Vite + Windows MSVC build **PASS**, Desktop
computer-use reopened the locally installed QA binary, selected the
`http://127.0.0.1:18718/` synthetic fixture, and clicked the new single
`このページを診断` button. The OS dialog **`Zeus — ページ診断`** displayed the actual
read-only scope and required affirmative **`診断を許可`**. Following approval,
the actual Work UI displayed a concise summary and `詳細を見る` revealed
**296 DOM nodes, 88 warning events, 119 error events, 3 new network
request events and 1 failed/cancelled event** in the short sampling period.
These figures are evidence of live WebView2 instrumentation, **not** a claim
of that many distinct defects: the synthetic page intentionally emits
warnings, errors, fetches and aborted requests, and CDP Log/Runtime event
streams may overlap or replay messages. The UI implements immediate
`zeus_observe_qa_stop` in `finally`; explicit mid-flight Stop and separate
native receipt revocation were not physically stress-tested in this run.

The redesigned surface also has dedicated Chromium component tests
**3/3 PASS** for one-action sequence/automatic Stop, declined permission
and missing-tab explanation; the real desktop screenshot confirmed the
new native dialog, one-button UI, summary and expandable metrics. This is a
**narrow localhost-native PASS**, not a completed Developer Agent, full
DOM/Network inspector or model-side Work tool. No Codex/ChatGPT MCP plugin.

**Repeatability caveat:** a subsequent `もう一度診断` attempt on the same
fixture displayed the native permission dialog but returned the friendly
`ページを診断できませんでした` state after approval. The cause is not yet established;
lease/document re-attestation, CDP lifecycle and sampling timeouts remain
possibilities, **not conclusions**. Consecutive-run reliability and the
full Stop/lifecycle matrix are therefore **NOT_QUALIFIED**. A single
live report and source-only automatic Stop tests cannot establish that
repeated native diagnostic sessions are stable. Resolve this before wider
Developer Agent rollout or MCP work.

After a successful build of the isolated QA executable, open an ordinary
public test tab, enter Work and click **このページを診断** once. The native
permission confirmation still requires explicit approval. The bounded
sample then runs automatically and the native grant is immediately
revoked. Open **詳細を見る** to see the numeric measurements and caveats.
The expected report contains numeric fields or explicit `未計測`, not a
blank UI or invented zeros. Test a synthetic console error and network
request initiated **during** the 1.8s window. Then exercise Stop midflight,
navigation and tab/window changes. Never require the user to supply private
credentials or personal browsing data. Do not force-close an owner's browser.

**Reproducible localhost fixture (added later 2026-11-19):** start a separate
terminal with `node scripts/zeus/serve-developer-agent-fixture.mjs` from the
repo root, then manually open `http://127.0.0.1:18718/` in an ordinary Zeus
tab. Click `検証イベントを開始（90秒）` and enter Work to grant the native 30s
consent and acquire the 1.8s snapshot. The page repeatedly issues synthetic
`console.warn`, `console.error`, successful `/ok` requests and intentionally
aborted `/aborted` loopback fetches. No external host or authentication
is involved. The fixture also appends one harmless DOM node per tick so
native Node counts can be compared before/after the burst. Work should
report nonzero severity/request/failure event
counts **inside the sample window**, and all counts should stop appearing
after Stop/expiration/navigation. The fixture's HTTP transport and controlled
abort were covered by `serve-developer-agent-fixture.test.mjs` (1/1 PASS).
It does **not** replace real WebView2 end-to-end observation evidence.

## 2026-11-19 follow-up after conversation delivery timeout

The initial live sample above reported an implausibly large number of
Console/Log events for a 1.8-second window (88/119, or 91/123 on another
run). CDP `Log.enable` and `Runtime.enable` can replay prior page entries;
the event receivers were counting messages before the domain-enable
callbacks completed. That was a **measurement defect**, not evidence of
hundreds of current page errors. The source now requires each relevant
CDP domain to be successfully enabled before its event receiver increments
its count. Network event receivers use the same condition; no Network
request payload is read. The fixed native metrics prerequisite
(`Performance.enable` before `Performance.getMetrics`) remains in place.

After a **fresh full Windows Native QA build PASS**, Windows Desktop
computer-use reopened the isolated QA executable and exercised the
localhost-only synthetic page. With its 750-ms event generator active,
the real Work UI displayed **276 DOM nodes, 2 warnings, 2 errors,
2 new requests, 0 loading-failed events** in a 1.8-second report.
After the fixture generator was stopped, the Work report displayed
**286 DOM nodes, 0 warnings, 0 errors, 0 requests and 0 loading-failed
events**. This before/after comparison supports that historical Console
replay is no longer being counted as new activity. The counts are event
occurrences, not distinct problems, full-history totals or a guarantee
that every WebView2 stream delivers every expected event.

**Separate new UX defect:** trying to leave Work for normal Browse using
the browser's mode control produced a visible `browser.return-failed`
notification; clicking an ordinary top tab opened a Work-contained
preview instead of consistently restoring the Browse view. Neither
UI action was fixed by this diagnostic collector patch. Record it as a
separate high-priority Work/Browse navigation acceptance failure, not a
reason to mislabel the numeric page diagnostic itself as failed.

Native repeated-run, Stop-while-in-flight, tab/navigation/focus races,
renderer crashes, overall Work provider integration and Control rights
remain open. The Developer Agent is still **not complete** and external
Codex/ChatGPT MCP work remains deferred.

## Newer verified Desktop result: 2026-11-20

See `NATIVE_QA_DESKTOP_20261120.md` for the complete owner-approved
Windows session. After the canonical top-tab fix (`7545f25`), both the
Work/Browse mode toggle and Work's permanent top tab **returned to the
real localhost WebView page** without the historical `browser.return-failed`.
The read-only localhost fixture emitted two warnings, two errors and two
requests inside one measured 1.8s sample, while stopped/other measured
windows gave zero new events. A repeated sample and a regrant following
native permission refusal also succeeded. This supersedes the *narrow*
previous repeatability failure; the full Stop/race and control/AI integration
matrix remain open. No new Desktop authorization is implied.
