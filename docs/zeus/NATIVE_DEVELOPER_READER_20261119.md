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
- The snapshot is returned as the existing bounded `SafeReport` facts:
  `DomCategory::NodeCount`, Console warning/error counts, and Network
  `Other/Unknown/Unavailable` request counts. `None` / `not_instrumented`
  means the category was not measured, **not** that its true count was zero.
  Measured zero means only no events during the 1800ms observation window.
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

Windows MSVC `cargo check -p zephium-desktop --features zeus-native-qa
--locked` **PASS** after the complete source-side reader and cancellation
refinement. Rust
`zeus_work_observe::tests` **32/32 PASS**, including a receipt-bound numeric
report with Stop and expiry refusals; that test was compiled before the
later extra native cancellation hook. Work UI Svelte check **0 errors and
warnings**, and the 18 focused native/Zeus contract checks **PASS**.
The direct Tauri UI import was moved into the shared IPC layer to satisfy
ESLint; ESLint then **PASS**. The isolated full QA build was started but
**interrupted at the Vite transform stage** before producing a verified new
executable. These checks are not a physical CDP observation PASS. The
native collector parser-only Rust tests were authored but not executed as
their own crate's test target in this run.

After a successful build of the isolated QA executable, open an ordinary
public test tab, enter Work, click **対象タブを確認**, approve the Windows native
dialog for **30秒の権限を開始**, then click **ネイティブ解析レポートを取得**.
The expected report contains numeric fields or explicit `未計測`, not a
blank UI or invented zeros. Test a synthetic console error and network
request initiated **during** the 1.8s window. Then exercise Stop midflight,
navigation and tab/window changes. Never require the user to supply private
credentials or personal browsing data. Do not force-close an owner's browser.
