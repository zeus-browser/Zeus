# Zeus V2.0 Architecture Blueprint

> Isolated clean-slate Rust + WebView2 browser engineered for humans and AI-driven web research.
> Built in `C:\Zeusproject\ZeusV2` without modifying V1; promoted to repository root once Phases 1–4 pass all verification gates.

## 1. Design Principles
- **Top-Only Chrome UX (Zero Left Sidebar)**: Permanent 76px top bar (tabstrip + authoritative omnibox + top-right utilities). No hidden left sidebar to swallow prompts or notices.
- **Editorial Oil & Quiet Glass Identity**: Preserves Zeus Frost Light / Mystic Night surfaces, New Tab home (logo, centered search, clock, light/dark toggle), and crisp typography.
- **Chrome-Grade Everyday Ergonomics**:
  - Click-initiated downloads save immediately to the default Downloads folder (no per-site permission wall).
  - Top-right Downloads button opens a floating Chrome-style popover above WebView2 (live progress, open file, open folder, cancel, link to full Downloads page).
  - Work opens **full-screen** when launched from New Tab Home, and as a **right-side contextual panel** while browsing a web page.
- **Unified AI & Research Core (`zeus-agent-core`)**: Built-in Work AI and external Owner MCP Bridge call the exact same native core and direct WebView2 CDP session—eliminating shell-projection drift and timeouts.
- **V2.2 Kernel/ETW Extensibility**: OS metrics use a composable `TelemetrySource` trait so V2.2 can plug in Windows ETW / thread-level CPU / page-fault / GPU-engine probes into the same `qa-research.db` timeline.

## 2. Crate Graph (6 Crates + Svelte 5 UI)
```
ZeusV2/
├── Cargo.toml                  # Independent Cargo workspace
├── ARCHITECTURE.md
├── crates/
│   ├── zeus-core/              # Domain types, SQLite store (history/bookmarks/downloads/settings), TelemetrySource trait
│   ├── zeus-engine/            # Windows WebView2 multi-tab host, immediate downloads, fullscreen, direct CDP transport
│   ├── zeus-blocker/           # Adblocker engine (ported adblock-rust + YouTube eAFgAQ / Twitch / ABEMA / Spotify / Prime)
│   ├── zeus-webext/            # Ported Manifest V3 CRX parser/validator + WebView2 AddBrowserExtension bridge
│   └── zeus-agent-core/        # Unified Work/MCP engine: OOPIF/Worker CDP, Tracing, Job Object OS metrics, Fetch A/B, qa-research.db, MCP bridge
├── app/                        # Tauri v2 desktop binary (IPC, floating overlays, NSIS + minisign updater)
└── ui/                         # Svelte 5 + Vite + Lucide (Top bar, New Tab Home, Downloads bubble, Extensions, Settings, Work full/side)
```

## 3. V2.0 Mandatory Deep Observability (Phase 4)
1. **OOPIF & Worker Penetration**: `Target.setAutoAttach({ autoAttach: true, waitForDebuggerOnStart: false, flatten: true })` to observe cross-origin iframes, Web Workers, and Service Workers.
2. **Chromium `Tracing` Microsecond Capture**: `Tracing.start` / `Tracing.end` for `devtools.timeline`, `blink`, `v8`, `cc` persisted into `qa-research.db`.
3. **Windows Job Object Process-Tree Metrics**: Real-time CPU, Private Bytes, Working Set, and handle counts across `msedgewebview2.exe` Renderer/GPU/Utility/Network children via `TelemetrySource`.
4. **Deterministic `Fetch` Network Intervention**: URL blocking, response body/header rewrite, and synthetic latency injection for A/B experiments with guaranteed teardown cleanup.

## 4. Security & Privacy Invariants
- Hard-blocked on all surfaces: cookies, passwords, auth tokens, payment/checkout interactions.
- Explicit revocable permission tiers: `ask` (default) / `always` / `full` (Windows Native QA only), with instant native Stop.
- Public Stable (`zeus-product`) and Local QA (`zeus-qa`) are cleanly separated by Cargo feature flags.

## 5. Phased Delivery Plan
- **Phase 1**: Workspace scaffold, `zeus-core` (SQLite), `zeus-engine` (WebView2 multi-tab + immediate downloads + overlay geometry), `app/` (Tauri v2 IPC + floating top-right Downloads popover), `ui/` (Zeus top bar, New Tab Home, Downloads bubble, History, Settings).
- **Phase 2**: `zeus-blocker` port (adblock-rust + YouTube `eAFgAQ` / Twitch / ABEMA / Spotify / Prime Video) wired into `zeus-engine` `WebResourceRequested` & `AddScriptToExecuteOnDocumentCreated`.
- **Phase 3**: `zeus-webext` port (CRX parser/validator) wired into WebView2 `ICoreWebView2Profile7::AddBrowserExtension` + Extensions management UI.
- **Phase 4**: `zeus-agent-core` (1MB+ observability/MCP/SQLite core + 4 mandatory deep observability pillars) + Work UI (full-screen from Home, right-side panel on web pages) + Owner MCP Bridge.
