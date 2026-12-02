# Zeus AI Native Browser Infrastructure — Capability Audit Matrix (§25)

**Date:** 2026-12-03  
**Scope:** Windows Native QA (`zeus-native-qa` + `work-product` + `zeus-qa-trace`) shared by internal Work AI (`gpt-6.2-sol`) and the owner-only localhost MCP bridge (`GET /tools` API v2 -> `D:\MCPサーバー\server.mjs` v2.0.0).  
**Release Isolation:** The owner MCP bridge and QA-only overrides remain compiled strictly behind `zeus-native-qa` and are excluded from public Release builds.

## 1. Exposed Tool Surface (Dynamic Catalog via `GET /tools`)

| Tool | Required Permissions | Core Capabilities |
|---|---|---|
| `zeus_page_action` | `full` (mutations/tabs/eval/screenshot/batch require `confirm`) | `ax_snapshot` (up to 150 visible interactive refs `e1`..`e150`), `query_dom` (up to 100), `click`/`type` (selector, coordinates, or `ref`), `navigate`, `reload`, `wait`, `wait_for_selector` (0ms MutationObserver), `batch` (up to 12 steps sharing one isolated world + `after` state), `eval_js` (redacted), `screenshot` (JPEG 65 default / PNG, viewport or selector clip), `adblock_log`, `runtime_config`, `list_tabs`, `open_tab` |
| `zeus_page_cdp_observe` | `full` (`tab_id` requires `confirm`) | 500–20,000 ms live CDP sampling: resource timings, DNS/TCP/TLS/send/TTFB phases, `initiator`, `failure_source` (`zeus_adblock` vs `server_http_error` vs `js_canceled` vs `webview2_internal` vs `timeout`), `response_origin`, safe structural `query_class` & `media_role`, long tasks, classified console, `youtube_timeline`, `scriptlet_trace`, `adblock_decisions` (with real `filter_rule` / `exception_rule` / `filter_source` / `filter_set_version`), response body capture (up to 2 MiB per body, indexed by `body_id`), `completeness` metadata, unified `epoch_ms` clock |
| `zeus_page_experiment` | `full` (`reload_benchmark` & `script` require `confirm`) | `measure_now` and `reload_benchmark` (1.5–20s) with pre-reload Network listener, `ignore_cache`, temporary `block_url_patterns` (`Network.setBlockedURLs`) & `preload_script` (`Page.addScriptToEvaluateOnNewDocument`) with guaranteed cleanup, arbitrary diagnostic `script`, `scriptlet_trace`, `adblock_decisions`, `completeness` |
| `zeus_observe_job` | `full` (`tab_id` requires `confirm`) | Async long-running observation (5–120s) resilient across reloads & navigations, local in-memory ring store (8 jobs), filtering by `kind`/`query` and pagination (`offset`/`limit`) |
| `zeus_cdp` | `full` + `confirm` | Generic low-level CDP primitive: `op: "call"` (any diagnostic/DOM/CSS/JS/Media/Debugger/Profiler/HeapProfiler/Emulation/Performance/Target method) and `op: "subscribe"` (up to 16 arbitrary CDP events for 500–20,000 ms with auto domain enable & receiver cleanup). Blocks only 9 direct cookie/browser-kill methods and redacts sensitive keys. |
| `zeus_native_control` | `full` + `confirm` | Profile-scoped temporary QA overrides with TTL auto-expiry & WebView2 scriptlet refresh ACK: `raw_mode` (disables network blocking + scriptlets + cosmetics for pure WebView2 comparison), `disable_network_blocking`, `disable_scriptlets`, `disabled_scriptlets` (named scriptlets), `disable_cosmetics`, `bypass_hosts`, immediate `reset`, and internal `diagnostics` |
| `zeus_ab_experiment` | `full` + `confirm` | Async multi-arm (2–6 arms) statistical A/B/n experiment runner: `interleave` or sequential trials (1–10 per arm), per-arm native overrides + CDP overrides, RAII guaranteed restoration (`restored: true`), `min/median/mean/p95/max/stddev/missing` statistics and baseline-vs-treatment deltas |
| `zeus_data` | `full` + `confirm` | `list` returns captured-body metadata, `get` projects, searches or pages up to 64 KiB at a time, and `diff` compares JSON fields. `query_timeline` sorts recent adblock decisions, captured-body metadata and retained observation job events by `epoch_ms`. |
| `zeus_capabilities` | `full` | Machine-readable self-description of active tools, permissions, CDP capabilities, native controls, observability health counters, and explicit known boundaries |

## 2. §25 Exhaustive Capability Classification

| Domain | Capability | Status | Notes / Boundaries |
|---|---|---|---|
| **Network (§3)** | HTTP/HTTPS lifecycle, headers/bodies, timing phases, initiator, redirects, failure source, WS/SSE/SW/CORS/CSP | **Implemented & Exposed** | High-level via `zeus_page_cdp_observe` + `zeus_data` (2 MiB per body, 16 MiB store budget); low-level full CDP (`Network.*`, `Fetch.*`) via `zeus_cdp` |
| **Network (§3)** | Raw unredacted cookies / `Authorization` / `Set-Cookie` headers | **Intentionally Blocked / Redacted** | Preserves credential boundary on logged-in regular profiles |
| **Response Diff (§4)** | Raw vs modified JSON body comparison, JSON path projection, pagination | **Implemented & Exposed** | `zeus_data` (`get`, `diff`) + `eval_js` / `preload_script` |
| **JS Execution (§5)** | Execution contexts, globals, objects, breakpoints, Debugger, CPU Profiler, HeapProfiler, Wasm, SourceMaps, Workers | **Implemented & Exposed (via `zeus_cdp` + `eval_js`)** | `Debugger.*`, `Profiler.*`, `HeapProfiler.*`, `Runtime.*`, `Target.*` accessible without rebuild |
| **Data/Control Flow (§6)** | Dynamic value provenance / call graphs / selective tracing | **Partial (Composable via Primitives)** | AI can instrument properties/functions via `preload_script` + `eval_js` + `Debugger.*`; no dedicated whole-program taint engine |
| **DOM / Render / UI (§7)** | DOM, Shadow DOM, iframe, AX Tree, Computed Style, CSS rules, layout, screenshots, animations | **Implemented & Exposed** | High-level (`ax_snapshot`, `query_dom`, `screenshot`) + full `DOM.*`/`CSS.*`/`Accessibility.*`/`Animation.*`/`LayerTree.*` via `zeus_cdp` |
| **DOM / Render / UI (§7)** | Privileged Tauri/Svelte chrome DOM & IPC inspection | **Out of Boundary (Intentional)** | Content/page tools never cross into privileged browser chrome or arbitrary IPC |
| **Media (§8)** | `HTMLMediaElement`, MSE/SourceBuffer, `Media.*` CDP events, YouTube timeline, `media_role` classification | **Implemented & Exposed** | `zeus_page_experiment`, `zeus_page_cdp_observe`, `eval_js`, and `zeus_cdp` (`Media.enable` + `Media.playerEventsAdded`) |
| **Media (§8)** | Decrypted DRM/EME video frames or Widevine/PlayReady key internals | **Unavailable (Technical & Security Boundary)** | Protected by OS/CDM hardware pipeline; non-secret EME diagnostics remain observable |
| **Zeus Interventions (§11–12)** | Blocker rule provenance, `raw_mode`, independent network/scriptlet/cosmetic overrides, A/B/n runner | **Implemented & Exposed** | `adblock_trace`, `scriptlet_trace`, `zeus_native_control`, `zeus_ab_experiment` |
| **Browser / OS Internals (§9)** | PID, blocker diagnostics, active overrides, job health, tab/document lifecycle | **Implemented & Exposed** | `runtime_config`, `zeus_native_control(diagnostics)`, `zeus_capabilities` |
| **Browser / OS Internals (§9)** | System-wide ETW kernel traces, arbitrary Windows process/GPU VRAM counters, crash dumps | **Not Implemented (Architecture Extension)** | Requires privileged Windows ETW/DXGI collectors outside WebView2; kept out of scope for now |
| **State & Time (§13)** | State snapshots, diffing, reload/navigation-resilient jobs, `Emulation.setVirtualTimePolicy` | **Implemented & Exposed** | `zeus_observe_job`, `zeus_data`, and CDP `Emulation.*` via `zeus_cdp` |
| **External Server State (§25.9)** | YouTube / remote server-side internal scoring, A/B flags, CDN origin logic | **Out of Observation Boundary** | Only observable indirectly through client-visible requests/responses |
| **OS Shell / Filesystem via MCP** | Arbitrary local file read/write or shell execution from external MCP | **Intentionally Excluded** | Owner MCP bridge strictly exposes browser diagnostic/control tools only |

## 3. Pre-Release & Future Roadmap
- **Local Action-Sequence Caching + AI Self-Healing** (Stagehand-inspired, paired with `zeus_ab_experiment`).
- **Pre-Release Final Audit** (deduplicating shared Work vs Owner MCP dispatch, replacing hand-rolled hotspots, verifying zero QA code compiles into public Release builds, and Release binary profiling).
