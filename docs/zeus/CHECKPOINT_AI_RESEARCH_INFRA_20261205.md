# Zeus AI Native Browser Research Infrastructure — Resume Checkpoint (2026-12-05)

## Git State at the Batch 2 Checkpoint
- **Repo:** `D:\広告ブロッカー\Zeusproject`
- **Branch:** `feat/zeus-ui-first-fullframe` (local commits only; **NO push**)
- **Last Committed HEAD:** `974e381`
- **Protected files untouched:** `Cargo.toml`, `Cargo.lock`, `zeus/product.json` (`releaseEnabled=false`)

## Completed & Committed Batches (from Final Comprehensive Upgrade Request)
- **Prior Baseline:** `030d686` (Waves 1–7 + Tasks 065–073: SQLite research DB, CDP multi-context sessions, event graph, scriptlet tracing, composable probes, universal experiment engine, native telemetry, observer non-interference, multi-frame `caller_stack`, pristine built-ins, WebView2 unregister diagnostics).
- **Batch 1 (`89c9cac` — COMMITTED & PASS):**
  - §1.1 `host/scriptlets_windows.rs`: registration/removal state machine retaining failed `RemoveScriptToExecuteOnDocumentCreated` IDs (including late callbacks), retry on subsequent sync/cleanup, blocking ready while stale IDs remain, structured HRESULT error diagnostics.
  - §15 `BuildProvenance`: compile-time `ZEUS_GIT_COMMIT`, `ZEUS_GIT_DIRTY`, `ZEUS_BUILD_TIMESTAMP`, `ZEUS_BUILD_ID`, `ZEUS_FEATURE_FINGERPRINT` in `desktop/build.rs`, `catalog_hash`, `webview2_runtime_version`, `build_id` stamped onto runs & `v_runs`, automatic `build_mismatch` warnings in `diff_runs` and `first_divergence`.
  - Verified: `zeus_research_db` 12/12, `scriptlet` 23/23, `zeus_developer` 78/78, `zeus_model` 113/113, `zeus_owner_mcp_bridge` 7/7 PASS.
- **Batch 2 (`974e381` — COMMITTED & PASS):**
  - §2 & §3: Durable SQLite persistence for captured bodies (`body_id` fallback across restarts, distinguishing `persisted_in_db` / `evicted_not_persisted` / `not_captured`) and `observe_jobs` (partial segments retained, gaps/reconnects/completeness persisted), run/blob pinning (`op: "pin"`), FNV-1a integrity checksums (`op: "verify_integrity"`), cursor event paging (`op: "cursor_events"`), JSONL export/import (`op: "export_jsonl"` / `"import_jsonl"`), and 64-entry pending write retry queue.
  - Verified: `zeus_research_db` 16/16, `zeus_model` 116/116, `zeus_owner_mcp_bridge` 7/7 PASS.

## In-Progress Batch -> COMPLETED!
- **Batch 3 (COMMITTED & PASS — §4 & §13 AI Research Management Layer + Semantic LCS Alignment):**
  - `crates/zephium-store/src/zeus_research_db/research.rs` (SQLite `hypotheses` + `evidence` tables, `v_hypotheses` + `v_evidence` views, refuted-hypothesis `force_reopen` guard, 6 typed `evidence_kind`s, bundle export/import).
  - `crates/zephium-store/src/zeus_research_db/graph.rs` (`first_divergence(align_by: "semantic")` LCS alignment + `condition_warnings`).
  - `desktop/src/zeus_model_developer_tools/data.rs` & `zeus_model_developer_tools.rs` (flat top-level ops `save_hypothesis`, `list_hypotheses`, `get_hypothesis`, `record_evidence`, `list_evidence` + capabilities).
  - Verified: `zeus_research_db` 18/18, `zeus_model` 117/117, `zeus_owner_mcp_bridge` 7/7, `cargo fmt --all -- --check`, `git diff --check` PASS.
  - **First step on resume:** Jump straight into **Batch 4**!

## Remaining Batches After Committing Batch 3
- **Batch 4 (Codex Task 077 — §7, §11, §17):**
  1. §7 Generic Binary & Streaming Analysis Registry (`crates/zephium-engine/src/platform/windows/zeus_developer_actions/body_store.rs` or submodule): format auto-detection (`ump`, `mp4_bmff`, `webm_ebml`, `hls_m3u8`, `dash_mpd`, `json`, `protobuf_wire`, `opaque_binary`), parser versioning, parsed vs unparsed byte ranges, unknown field counts, media vs control vs metadata byte split, neutral synthetic fuzz/regression tests.
  2. §11 WebView2 Child-Process Telemetry (`crates/zephium-engine/src/platform/windows/zeus_process_metrics.rs`): enumerate WebView2 child processes (browser/renderer/GPU/network service) via Win32 Toolhelp snapshot by parent PID alongside Zeus main process CPU/memory/handles/threads, reporting unavailable counters honestly as `null`.
  3. §17 Explicit Acquisition-Boundary Catalog in `zeus_capabilities`: structured `limits_and_boundaries` listing observable scope, unobservable/WebView2-limited scope, and alternative observation methods.
- **Batch 5 (Codex Task 078 + Final Audit — §16, §18):**
  - Run full cross-crate verification (`zeus_research_db`, `zeus_developer`, `scriptlet`, `zeus_model`, `zeus_owner_mcp_bridge`, Node telemetry + all 7 site adapters, `cargo fmt --all -- --check`, `git diff --check`, `node --check "D:\MCPサーバー\server.mjs"`).
  - Produce the final §18 deliverable checklist (updated Capability Matrix, 18-section requirement traceability table, changed files, machine-readable schema check, test results, unverified live WebView2 / macOS items, ON/OFF parity summary, BuildProvenance proof, AI handoff spec).

## Rebuild & Launch Command (Anytime After Commit)
```powershell
Set-Location "D:\広告ブロッカー\Zeusproject"
powershell -ExecutionPolicy Bypass -File .\scripts\zeus\build-native-adblock-qa.ps1 -Optimized
Start-Process "C:\Users\user\AppData\Local\Temp\zeus-cargo-ascii-target\debug\zephium-desktop.exe"
```

## Task 078 / Batch 5A offline follow-up

- Implemented against local HEAD `0b803b2`, which already contains Batch 4. Task 078 covers the five scoped browsing fixes. The broader final audit remains a separate checkpoint.
- In Windows Native QA, Shell can resolve the ordinary tab for mutation before a document exists. Navigation, input settlement and page reads use separate tab-scope and document checks. Stop and permission downgrades retain their own revocation reasons. Only a witnessed committed address leaves the browser as a final URL.
- The browsing URL projection uses a bounded public-query allowlist. Existing network and console redaction policies still apply. The hypothesis upsert compatibility alias and the scoped refute operation share the flat MCP schema and parser.
- Windows unit verification passed with the temporary ASCII Cargo target and QA Tauri configuration. Engine `zeus_developer` passed 87 tests, desktop `zeus_model` passed 121, owner MCP bridge passed 7, and Shell tab regressions passed 8. Rust formatting and Git diff checks passed.
- Live WebView2 and macOS behavior remain unverified. No GUI launch, Git commit or push was performed. The managed workspace blocked creating a topic branch and writing to the Obsidian vault, so this checkpoint records the handoff.

## Task 079 / Batch 5B

- Working-tree implementation based on `44e6f65`. The Windows QA action now supports beyond-viewport selector/ref/rect clips, typed screenshot errors, guarded predicate waits, and action and batch-step timings.
- Single screenshots retain the existing 384 KiB inline base64 budget. Batch screenshots and larger single images store their raw bytes in the scoped SQLite blob store with tab and document metadata and the Work execution ID when applicable. Use `get_blob` with the returned ID and follow `next_offset` for large images.
- Batch navigation preserves document fencing and returns fixed step receipts. Discover any screenshots already committed to storage through scoped `list_blobs` with `kind: "screenshot"`.
- Windows verification used the temporary ASCII Cargo target and QA Tauri configuration. `zeus_research_db` passed 18 tests, `zeus_developer` passed 89, `zeus_model` passed 123 including the flat top-level MCP schema check, and `zeus_owner_mcp_bridge` passed 7. Rust formatting and Git diff checks passed. An offline Node fixture checked off-screen clip geometry, sensitive control overlap, and JavaScript predicate outcomes.
- Native WebView2 capture, offscreen geometry, and background predicate polling still require an authorized live QA run. The managed workspace does not grant writes to the Obsidian vault, so the implementation and handoff are recorded here.

## Task 080 / Batch A

- Top chrome sets a title-independent tab width of 182 CSS pixels at 100% scale. Tabs share available space down to 84 px, with the new-tab button after the strip.
- The Native QA research DB measures the database and WAL together. At 15 GiB it rotates the oldest unpinned runs, jobs and blobs toward 90% of the cap. Captured bodies are blob rows and use the same pinning policy. Rotation checkpoints and compacts to reclaim file space. Pinned rows and the remaining research tables can keep usage above the target.
- Work settings offers a confirmed clear of the shared QA SQLite database across all profile scopes, including pinned rows, optional research tables and queued writes. The run cache clears under the same lock used by run insertion. Probe definitions in the separate `qa-probes.json` are outside the SQLite clear.
- Only the Windows Native QA invoke handler registers the two new commands. The settings row uses the existing capability check. Live WebView2 and macOS UI remain separate from headless Chromium and Rust verification.
- Windows verification used the temporary ASCII Cargo target and QA Tauri configuration. `zeus_research_db` passed 21 tests and `zeus_model` passed 124. Rust formatting, Git diff checks, the frame build and 11 component tests passed. Component tests used cached Chromium revision 1223 because the network blocked the pinned revision 1243 download. The frame checks used available Node 24.15.0 against a repository pin of 24.18.0.
- The frame `check` command reached Knip after type checking, lint and formatting passed. Knip reported existing unused QA files, the `motion` dependency and Work exports. The emitted CSS check reported existing shadow declarations in the theme, native internal surfaces and Work. The dependency audit could not obtain a complete registry report.
- The separate frame unit run passed 1,361 of 1,367 tests. Three default-timeout failures passed with one worker. The Notes midnight test passed with the process `TZ` set to `Asia/Tokyo`. The two About localization cases timed out with one worker at both five and 30 seconds.

## Task 081 / Batch B (COMPLETED & COMMITTED) — Resume Point for Batch C (2026-12-06)

- **Branch:** `feat/zeus-ui-first-fullframe` (local commits only; NO push)
- **Completed & Committed:**
  - `9c37338` (Batch A / Task 080): Fixed-width Chrome-like tab strip (`182px` @ 100%, 0px jitter on X title updates), 15 GiB auto-rotation (`pinned = 1` preserved) + `clear_all_research_data` (`VACUUM`) in `ZeusResearchDb`, and Settings -> ワーク `ワークの調査データ` manual clear UI (`WorkResearchData.svelte` + QA-only Tauri IPC).
  - Batch B / Task 081 (this commit): Scoped `close_tab` action in `zeus_page_action` (same regular profile, browser control + explicit `tab_id`, refuses closing last ordinary tab cleanly, flat MCP schema + capabilities) and updated `zeus_page_action` description to reuse the current/existing task tab via `navigate` for sequential searches/pages and clean up temporary tabs via `close_tab`.
  - Verified locally: `zephium-app` `zeus_` 8/8, `zephium-desktop` `zeus_model` 126/126, `zeus_owner_mcp_bridge` 7/7, `cargo fmt --all -- --check`, `git diff --check` PASS.
- **NEXT STEP ON RESUME (Batch C / Codex Task 082 — Generalized Async Causality Tracking):**
  - Implement GPT's "Zeus Native QA — 非同期因果追跡の完全性向上" spec:
    1. **Sub-250ms timers & async boundaries** (`crates/zephium-engine/src/platform/windows/zeus_developer_telemetry.js` + Rust collector):
       - Configurable `min_timer_ms` (allowing `0` / sub-250ms timers, default preserved for backwards compatibility unless requested, with bounded ring & explicit overflow/drop reporting).
       - Observe `setTimeout`/`setInterval`/`clearTimeout`/`clearInterval`, `requestAnimationFrame`/`cancelAnimationFrame`, `queueMicrotask`, `MessageChannel`/`MessagePort.postMessage`, and bounded `EventTarget.addEventListener` callbacks — **WITHOUT globally patching `Promise.prototype.then`** (strictly preserve Task 069 non-interference invariant!).
       - Link registration -> execution -> completion -> cancellation via unique `event_id` and `parent_event_id` (propagated across active sync/async callback execution context).
    2. **CDP Native Async Stack Priority**:
       - Enable/use CDP `Debugger.setAsyncCallStackDepth` (bounded depth, e.g. 16–32) where available in WebView2 to link sync + native async call stacks (including native Promise chains without JS `Promise.prototype.then` mutation), recording explicit `async_stack_source: "cdp_native" | "page_observer" | "unavailable"`.
    3. **Strict Certainty & Completeness**:
       - Never fabricate or guess missing causality! Strictly separate `causal_certainty: "direct" | "confirmed"` vs `"inferred"` vs `"unknown"`, and always report `unobserved_reasons`, `dropped_count`, `truncated`, `dropped_range`.
    4. **SQLite & Causal Graph Integration (`crates/zephium-store/src/zeus_research_db.rs` & `graph.rs`)**:
       - Persist async causality events into `events` (`layer = 'async_causality'`) with `event_id` / `parent_event_id` / `causal_certainty` and support reverse ancestor traversal (`direction: "reverse"`) in `event_graph` from any target event back to its originating triggers.
    5. **Neutral ON/OFF Equivalence Verification**:
       - Add neutral Node VM tests (`zeus_developer_telemetry.test.cjs`) proving identical execution order, return values, thrown exceptions, `unhandledrejection`, and built-in non-interference with observer ON vs OFF across timers (<250ms & >=250ms), rAF, microtasks, MessageChannel, and event listeners, plus Rust SQLite/graph reverse-lookup tests.
  - **CRITICAL REMINDER FOR CODEX:** Always set `$env:CARGO_TARGET_DIR = "$env:TEMP\zeus-cargo-ascii-target"` and `$env:TAURI_CONFIG = (Get-Content -Raw "desktop\tauri.zeus-qa.conf.json")` before running `cargo test`, and never touch `Cargo.toml`, `Cargo.lock`, or `zeus/product.json`.

## Task 082 / Batch C working-tree checkpoint

- The identity requirement makes JavaScript API replacement unsuitable.
  Batch C uses bounded CDP native network ancestry. The current preload
  still resides in `zeus_developer_telemetry.rs`; the `.js` file named
  in the Batch C plan does not exist in this checkout.
- The flat capture options, SQLite async layer and reverse event-graph
  traversal are wired in the Windows Native QA source. The legacy
  timer-to-network join uses method, URL and time-window evidence and is
  classified as inferred.
- The remaining acquisition work is a targeted native source for lifecycle
  phases, propagation outside sampled network initiators, and timers below
  250 ms. Qualification still needs an isolated WebView2 host to verify
  CDP availability, actual inline parents and depth teardown.
- Windows verification with the ASCII target and QA Tauri configuration:
  Node telemetry 31/31, `zeus_research_db` 22/22, `zeus_developer` 91/91,
  `zeus_model` 128/128 including the flat schema test, and
  `zeus_owner_mcp_bridge` 7/7. Formatting and scoped diff checks passed.
  This repository checkpoint is the handoff because the Obsidian vault is
  outside the writable workspace.

## Task 083 / Batch C Part 2

- Baseline `c4698d6`. The embedded preload in `zeus_developer_telemetry.rs`
  consumes the requested `min_timer_ms` from observe and experiment.
  Configured timeouts and intervals retain schedule, execution and cancellation
  evidence in `runtime_diagnostics.long_timers`. The `timers` report carries
  the capture's total and ring overflow counts.
- Explicit opt-in starts a bounded page lifecycle capture. Reloads use a
  separate document-start registration so caller preload directives are
  preserved. Current-document capture reports the listener coverage gap
  if document-start listener tracking was unavailable. Stopping collection
  leaves existing wrapped listeners removable through their original callback.
- MessagePort correlation uses a tracked local pair, a page handler and one
  outstanding send. The observer adds no port listeners or payload markers.
  Native Promise chains use CDP. Page lifecycle and native stack events
  share the SQLite async layer and use their explicit parent IDs.
- Windows verification passed with pinned Node 24.18.0 and Rust 1.95.0.
  Node telemetry passed 34 tests. With the ASCII Cargo target and QA
  Tauri configuration, `zeus_research_db` passed 22, `zeus_developer`
  passed 92, `zeus_model` passed 129, and `zeus_owner_mcp_bridge`
  passed 7. Format and diff checks passed.
- Live WebView2 and macOS qualification remain open. The managed workspace
  denied topic branch creation and allows writes only inside the workspace.
  This entry is the handoff for the external Obsidian vault.

## Task 084 / Async causality live-QA hardening

- Baseline `bc66320`. The reported live observation produced 7,964 page
  async events in about nine seconds. The 256-row buffer lost 7,708.
  The observer now keeps 8,192 pending rows and drains acknowledged batches
  periodically and at capture completion. SQLite stores the retained stream
  with the settled run or job segment. The MCP reply carries counts and a
  cursor hint. Job start accepts the same flat async options.
- Native setup reports the CDP phase, protocol code and message, transport
  result and recovery outcome. The recovery path enables Debugger and retries
  depth once. The teardown lease resets depth and disables a debugger it enabled.
- Direct page operation rows link to the running callback. Listener rows
  carry registration and dispatch origins separately. The Promise chain
  and its rejection semantics stay with the runtime. Direct graph traversal
  looks up scoped parents and children by index, including across a capped
  chronological neighborhood.
- Synthetic coverage includes timer, microtask, dispatch, listener and
  media calls, a 1,000-callback burst with incremental drains, memoized
  retry across overflow, a 7,964-row cursor export and 4,500 unrelated graph
  events. An authorized WebView2 rerun and macOS verification remain open.
  The managed workspace denied topic branch creation. This checkpoint is the
  repository handoff for the external Obsidian vault.
- Windows verification passed with Node 24.18.0 and Rust 1.95.0. The Node
  telemetry suite passed 36 tests. With the ASCII Cargo target and QA Tauri
  configuration, `zeus_research_db` passed 23, `zeus_developer` passed 94,
  `zeus_model` passed 130 including the flat MCP schema gate, and
  `zeus_owner_mcp_bridge` passed 7. Formatting and scoped diff checks passed.

## Task 085 / Async causality after the e3fda48 live QA

- The page drain scales with backlog and keeps each event payload within
  1 MiB. The 32,768-row transient ring and independent 2,048-row registration
  and parent registry retain evidence across ring rotation. The previous RPC
  batch remains replayable until acknowledged.
- Native CDP async ancestry retains up to 2,048 structurally unique segments.
  The scoped SQLite writer commits retained page and CDP rows together at
  run or segment settlement. A reverse graph lookup follows explicit
  registration IDs through the existing event index.
- The inline response carries queue and drain metrics, CDP retention metrics,
  separate `capture_completed` and `lossless` flags, and SQLite cursor hints.
  Collection remains opt-in in Windows Native QA. The page observer leaves
  `Promise.prototype.then` intact.
- The neutral Node VM compares callback order, return values, exception
  identity and unhandled rejection with the observer enabled and disabled.
  The SQLite fixture tests 21,004 rows across two flushes, reopens the database
  and resolves a late listener execution back to its initial registration
  and parent.
- Windows verification on the working tree at `d19f317` passed the Node
  telemetry suite (36), `zeus_research_db` (24), `zeus_developer` (95),
  `zeus_model` (130, including the flat MCP schema test), and
  `zeus_owner_mcp_bridge` (7). Rust 1.95.0 used the ASCII Cargo target and
  QA Tauri config. The pinned Node 24.18.0 and installed Node 24.15.0 both passed.
- The managed workspace permits this repository checkpoint. Its Git metadata
  and the external Obsidian vault are outside the writable scope. Live
  WebView2 load and macOS remain unverified.
