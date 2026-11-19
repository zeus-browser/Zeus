# Zeus P0 search latency — Astra audit reviewed and measurement resumed

**Updated:** 2026-11-15 JST. **Status:** Astra read-only source review completed;
P0 engineering resumed in parallel with Chrome-equivalent UI and packaging.
This is **not** a measured search speed improvement or a Chrome-parity result.

## Evidence and source-of-truth

- Owner-run original report: `D:\広告ブロッカー\ASTRA_ZEUS_SEARCH_PERF_RERUN_20261114-190601-9156.md`
  (completed 2026-11-14 19:13 JST; separate from the earlier quota-exhausted
  `ASTRA_ZEUS_SEARCH_PERF_20261114.log`). Source audit only: Astra did not
  build, operate a browser, instrument, or profile the native runtime.
- Audit checkout: `feat/zeus-ui-first-fullframe`, `db573b7`, with Git status
  unverified **by Astra**. Our implementation checkout must be independently
  checked against HEAD and current source before every modification.
- Owner-observed Google search: approximately four seconds of blank content
  relative to expected Chrome behavior. The earlier UIA observations bracket
  rather than timestamp usable pixels, so the dominant delay is **UNKNOWN**.
- Do not compare unoptimized native QA debug directly against optimized
  installed Chrome and attribute the difference to WebView2. Keep measured
  first visible pixels distinct from query admission, navigation finished,
  cover retirement and **usable** results.

## Source findings that change the implementation order

1. **Existing display gate does not block on NavigationCompleted.** Native
   presentation begins from the committed navigation and verified trusted
   chrome. Do not remove a completed-navigation wait that is not there.
2. **Existing view reuse and one spare already exist.** Distinguish reuse,
   same-partition spare adoption and a fresh WebView2 controller on the
   slower search attempts. Startup's privileged-chrome window creation time
   is **not** the content tab creation time.
3. **First-view profile zoom cache miss can block the Shell actor.**
   `crates/zephium-app/src/shell/zoom.rs` can synchronously call the store;
   its two-second bound is a **timeout**, not proof of a two-second delay.
   Keep profile generation / explicit zoom updates correct before moving
   work async. Establish a measured costly cache-miss first.
4. **New Tab central Enter can queue a scoped action** until the first valid
   result arrives; direct submission from the top address field uses a
   separate Rust command and does not await suggestions. Remote providers
   do not necessarily gate the first valid answer. Measure each entrance
   independently before optimizing frontend coalescing.
5. **PaintCover's 1,200ms limit is a nominal deadline, not a mandatory sleep.**
   A successful FCP probe still passes two nominal 32ms timer stages before
   removing the cover. FCP is neither proof of visible Google content nor a
   security presentation permit. Do not bypass presentation identity checks
   or unconditionally shorten cover deadlines to fake speed.

## P0 implementation lane (parallel with UI)

Phase A adds **opt-in, privacy-bounded diagnostic timing** without changing
browsing behavior: central search queued → actor admission; top address and
launcher operations; zoom cache miss; view kind and creation; navigation;
trusted display admission; paint/probe/cover retirement. Keep search text,
URLs, titles, cookies, profile/tab IDs and query hashes out of persistent
logs. Classify all events as either app-local monotonic clock, per-span
elapsed time or coarse Unix wall time; do not subtract unlike clocks.

**2026-11-18 instrumentation continuation:** `launcher_run` now writes a
matching accepted/rejected native event on every post-validation return path.
`scripts/zeus/analyze-native-perf.mjs` can report a
`singleCommandAdmission` elapsed duration only when exactly one recognized
submission request and its matching terminal event exist in the local log,
in monotonic process time. This covers top omnibox, New Tab Run, launcher
Run and browser-open-url. Concurrent, unmatched, mismatched or reversed
events yield `null`, not an invented result. This measures synchronous
native **command admission**, not button Enter time, actual view creation,
first content pixels, page usability or browser-wide Chrome parity. The
source check alone does not resolve the owner's approximately four seconds.

**2026-11-19 P0 submission improvement:** The shared
`frame/src/features/search/lib/search-controller.ts` keeps a 60ms debounce
while typing. The precise Enter/queued-intent path in
`search-surface.svelte.ts` now flushes **only the pending coalescing timer**,
so a committed query is sent to the native search service without another
intentional 60ms wait. It still requires the current native search result and
the exact scoped `SearchContext` before execution; stale rows, IME
composition, background selection, pause and disposal cannot use the flush
to bypass admission. Unit regression checks that flush is exactly once and
does not resend after the timer; Chrome-like New Tab component tests are
also required. This removes at most a small known wait, **not** the observed
four-second delay or the requirement for a real Enter-to-usable measurement.

Source-review elimination: `createSearchController.receive` marks any
nonempty current-query native result `settled: true` even when supplementary
providers still say `pending`, and `shell/search.rs` projects local results
before asynchronous history retrieval. Do not claim the UI waits for all
remote suggestions. `zephium-store/src/actor.rs::record_search` uses
`try_send`, not a blocking response wait; do not speculate it causes a 2s
RPC timeout. Keep the remaining cold native controller/presentation/paint
cost as UNKNOWN pending actual trace.

**Current implementation checkpoint:** `desktop/src/lib.rs` logs native
admissions for New Tab, top-omnibox, launcher and browser-open (including
validation refusals) with Unix and process-local `app_elapsed_ms` markers.
`shell/zoom.rs` logs actual first-cache-load store-read elapsed duration.
`host/construction.rs` logs the `fresh` versus `spare` branch and total
successful/failed construction duration. `host/navigation.rs` logs admitted
presentation application duration. `platform/windows/paint.rs` now logs a
distinct **post-uncover** timestamp as well as its original completion-before-
uncover marker. Every addition is conditional on `ZEUS_SEARCH_PERF_TRACE=1`.
All identifiers and page content remain omitted. Neither an exact cross-tab
correlation graph nor a screen-pixel time is proven by these markers; first
instrument a single controlled search, then decide whether more tracing is
worth its cost. Currently running QA processes do not inherit environment
variables added after they started, and must never be silently restarted.

Only after a single delayed search can be attributed to a slow segment,
choose one of these experiments, in order of measured impact:

- Zoom read dominates: bound asynchronous preload with profile/setting
  generation checks, or reuse an existing correctly scoped cache.
- Fresh WebView creation dominates: examine why the existing spare missed;
  don't allocate a global pool or change private/profile boundaries blindly.
- Committed navigation waits for trusted UI/present: isolate a measured
  scheduler/queue/cover probe bottleneck without relaxing the native trust
  barrier.
- Central search *only* delayed before Run: consider safe pending-query
  coalescing flush, preserving IME, scoped action validation and stale-search
  rejection. Discard if the difference is only a conditional 60ms.

**Pre-registered performance gate:** paired same-machine controls; at least
five attempts per mode for initial triage, then approximately 20 for a
candidate confirmation; compare new/existing views and central/top/launcher
separately. Need **≥300ms AND ≥15% median improvement in Enter→usable**,
no increase in visible blank area, no material tail regression, and no
playback/DRM/tab/focus/profile/privacy regression. If it does not pass,
revert the candidate and move on; source-only PASS never proves latency.

The owner may operate real Zeus/Chrome sites and report actual ad-blocker
behavior separately; P0 measurement must not alter production profiles or
forcefully close an already-running QA process without explicit approval.

## Document/code discrepancies corrected during this review

1. `AGENTS.md` and `ZEUS.md` had said Astra was still quota-blocked/P0
   paused; the completed 2026-11-14 report exists. Both now say the source
   audit is done but the measured root and performance improvement are not.
2. `docs/zeus/ASTRA_SEARCH_PERF_RERUN_20261114.md` is a **historical owner
   launch prompt**, not an up-to-date investigation-status page. Its heading
   is amended without rewriting the original prompt or inventing success.
3. `docs/zeus/SEARCH_PERFORMANCE_RECOVERY_20261114.md` described one
   post-FCP poll and a 1,200ms absolute maximum; current
   `crates/zephium-engine/src/platform/windows/paint.rs` uses two nominal
   polls and a 1,200ms scheduled timeout whose dispatch may be delayed by
   the UI thread. We corrected those statements.
4. `docs/zeus/ASTRA_SEARCH_PERF_RERUN_20261114.md` mentions the earlier
   reverted `Ctrl+L` prototype. **Subsequent native code** implements
   `url.focus.native`; `WINDOW_CHROME_UX_20261114.md` documents the
   continuation. This historical description must not be used as the
   current shortcut implementation, whose real Windows QA is still open.
5. `scripts/zeus/native-qa-contract.test.mjs` assumed the old exact Cargo
   feature array `zeus-native-qa = ["tauri/custom-protocol"]`, while
   `desktop/Cargo.toml` now also selects the reviewed native site adapter.
   Updated the contract test to assert the **exact current feature set**
   rather than remove functionality or weaken the safety identity gate.

**STOP:** no forced Chrome parity assertion, no full-page security-gate
shortcut, no silent release. Record any further discrepancy with code and
test paths, and reconcile product-owner instructions before edits.
