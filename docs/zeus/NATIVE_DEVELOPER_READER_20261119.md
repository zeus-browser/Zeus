# Zeus Native Developer Agent — first real WebView2 CDP reader

**2026-11-19 | Status: QA source implemented, Windows live acceptance NOT_TESTED.**
The owner explicitly chose **native Developer Agent first; external Codex and
ChatGPT plugins later**. Earlier readless permission and lifecycle milestones
were historically correct but no longer describe the current source.

## Implemented

- `ZeusObserveReadiness.svelte`: a separate **explicit** diagnostic sample
  button after the existing native Windows OS confirmation and 30-second
  selected-tab Observe lease. Results are displayed only in the local Work
  interface; no AI provider or MCP endpoint receives them.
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

1. **Physical Windows QA:** prove all three CDP categories on a harmless,
   controlled non-YouTube site. Validate native OS consent, Stop while
   collecting, navigation, tab/profile change, focus loss, crashes, expiry,
   1.8s event window, performance and debugger coexistence. Rust typecheck
   and component/unit tests are **not** substitute for native observed output.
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
The source is now buildable but an actual Work UI/CDP report in a running
Windows WebView2 tab has **NOT been verified**. A binary build cannot
establish that CDP events are received or Stop behaves correctly at runtime.

After a successful build of the isolated QA executable, open an ordinary
public test tab, enter Work, click **対象タブを確認**, approve the Windows native
dialog for **30秒の権限を開始**, then click **ネイティブ解析レポートを取得**.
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
