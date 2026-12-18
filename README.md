<div align="center">
  <img src="app/icons/icon.png" width="112" height="112" alt="Zeus Browser" />
  <h1>Zeus Browser</h1>

  <p><strong>Built for humans. Engineered for AI-driven research.</strong></p>

  <p><sub>Research-driven performance. Native content blocking. AI-powered web diagnostics.</sub></p>

  <p>
    <a href="https://github.com/zeus-browser/Zeus/releases/latest"><img src="https://img.shields.io/github/v/release/zeus-browser/Zeus?include_prereleases&label=release&color=1c212b" alt="Latest release" /></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-MPL--2.0-8c5b2b" alt="License: MPL-2.0" /></a>
    <img src="https://img.shields.io/badge/platform-Windows%20x64-4b5260" alt="Platform: Windows x64" />
    <a href="https://github.com/Soph1yzzz/zeus-youtube-sabr-study"><img src="https://img.shields.io/badge/YouTube%20SABR%20Study-16%20Exp%20%2F%20110%20Trials-0284C7" alt="YouTube SABR Study" /></a>
    <a href="https://github.com/Soph1yzzz/zeus-chatgpt-web-slowdown-study"><img src="https://img.shields.io/badge/ChatGPT%20Lag%20Study-31%20Live%20Trials-059669" alt="ChatGPT Input Lag Study" /></a>
  </p>

  <p>
    <a href="./README.ja.md">日本語 README</a> ·
    <a href="https://github.com/zeus-browser/Zeus/releases/latest">Download (Windows x64)</a> ·
    <a href="#4-empirical-research-results">Research Studies</a> ·
    <a href="#7-public-release-vs-internal-research-build">Public vs. Research</a> ·
    <a href="#building-from-source">Build</a> ·
    <a href="https://github.com/zeus-browser/Zeus/issues">Issues</a>
  </p>
</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/zeus-dark.jpg" />
    <img src=".github/assets/zeus-light.jpg" alt="Zeus Browser — Editorial Oil & Quiet Glass UI (Dawn Parchment / Storm Slate)" width="960" />
  </picture>
</p>

---

**Zeus (v2.0)** is an open-source, independent Windows desktop browser built from the ground up on **Rust + Tauri v2 + Microsoft Edge WebView2 (Evergreen Chromium)** and Svelte 5.

It is engineered around two tightly coupled goals:

1. **For everyday browsing**: a quiet, fast native Windows browser with built-in ad and tracker blocking, MV2/MV3 browser extension support, a compact 76px top-bar UI (*Editorial Oil & Quiet Glass*), and real-time search suggestions.
2. **For AI-driven web systems research**: an instrumented browser research platform where AI agents directly observe live browser internals, run controlled A/B interventions, falsify hypotheses, and persist reproducible evidence — feeding verified findings back into browser engineering.

---

## 1. Design Philosophy & Purpose

Conventional browsers are built solely for human consumption and manual DevTools inspection. Investigating complex production web protocols or renderer bottlenecks usually requires stitching together ad-hoc scripts, MITM proxies, manual HAR exports, and external notebooks.

Zeus is engineered around an **AI-first observability & anti-over-harnessing philosophy**:

- **Direct, structured observability over brittle heuristics**: Expose raw, faithful browser telemetry (distinguishing zero, absent, and unobserved/failed states) rather than opinionated wrapper summaries.
- **Evidence before optimization**: Treat performance regressions and ad-blocker breakage as falsifiable empirical questions. Measure first, refute weak hypotheses explicitly, and ship only non-destructive fixes backed by causal evidence.
- **Scoped, honest claims**: Zeus does not claim to be "world-first" or universally superior to other browsers or human researchers. Its differentiation rests on integrating native browser control, CDP instrumentation, and persistent research ledgers into one working system — demonstrated through public, reproducible studies.

---

## 2. AI Native QA Bridge & MCP Architecture

```text
┌─────────────────────────────────────────────────────────────────────────┐
│  AI Agents / Research Orchestrators (e.g., GPT, Neon / Claude, Codex)   │
└──────────────────┬───────────────────────────────────┬──────────────────┘
                   │ Built-in Work AI / Multi-Provider │ Local Owner QA MCP Bridge
                   │ (Public & Research)               │ (qa-bridge Feature ONLY)
┌──────────────────▼───────────────────────────────────▼──────────────────┐
│  Zeus V2 Independent Rust Core (6-Crate Workspace)                      │
│  - zeus-core:       tabs, SQLite history/bookmarks/downloads/settings   │
│  - zeus-engine:     Win32/COM WebView2 host & async CDP event receivers │
│  - zeus-blocker:    native adblock-rust + EasyList/uBlock + YT eAFgAQ   │
│  - zeus-webext:     MV2/MV3 unpacked, ZIP & CRX3 extension loader       │
│  - zeus-agent-core: security guards, Tracing/Fetch/GC, OS tree, SQLite  │
│  - app (zeus-v2):   Tauri v2 shell, IPC, Work LLM & Owner MCP Bridge    │
└──────────────────────────────────┬──────────────────────────────────────┘
                                   │ Native Win32 / COM
┌──────────────────────────────────▼──────────────────────────────────────┐
│  Microsoft Edge WebView2 (Evergreen Chromium / Blink / V8)              │
│  - Isolated per-profile browsing, standard DRM & A/V playback           │
└─────────────────────────────────────────────────────────────────────────┘
```

In Zeus's internal research build (`--features qa-bridge`), the **Native QA Bridge** exposes **34 MCP tools** (including V1-compatible aliases with all 22 `zeus_page_action` operations) over a localhost Bearer-authenticated HTTP/JSON-RPC boundary (methodology detailed in [`ZEUS_QA_METHODOLOGY.md`](https://github.com/Soph1yzzz/zeus-youtube-sabr-study/blob/main/ZEUS_QA_METHODOLOGY.md)):

1. **On-Demand, Zero-Idle-Overhead CDP Capture**: `Runtime` / `Network` / response-body capture attaches strictly on demand (`enable_page_capture` / `disable_page_capture`) so idle browsing and Public builds incur zero CDP observer overhead. Captures `Performance.getMetrics`, `Memory.getDOMCounters`, `HeapProfiler.collectGarbage`, `Tracing.dataCollected`, `Fetch.requestPaused`, and OS subprocess trees (`browser` / `webview2-browser` / `renderer` / `gpu-process` / `utility`).
2. **Observer-Effect & Loss-Taxonomy Rigor**: Verifies observer ON/OFF behavioral equivalence via a 38-test Node suite (`zeus_developer_telemetry.test.cjs`), builds async causal graphs separating `confirmed` vs. `unknown` edges (`analyze_async_causality`), and classifies missing evidence explicitly (`cdp_boundary_limit`, `impl_loss`, `depth_cap_hit`, `dropped_segments`).
3. **Per-Trial Native Blocker Layer Ablation**: Single-call toggling (`set_blocker_ablation`) across `baseline_default`, `no_network_block`, `no_scriptlets`, and `raw_mode` without profile contamination or external proxy wiring.
4. **Seeded A/B & Cartesian Experiment Planner (`zeus_ab_experiment`)**: Interleaved, sequential, or SplitMix64-seeded randomized trials, Cartesian `sweep_params` (up to 4 dimensions / 16 arms), adaptive early stopping (`consecutive_failures`), pause/resume/stop, and automatic cleanup.
5. **Built-In Confound & Provenance Auditing**: Automatic recording of `visibility_confounded`, `clock_skew_ms`, `blocker_mode`, `cdp_attached`, `visibility_state`, and `build_version` on observation snapshots.
6. **Persistent SQLite Research Ledger (`qa-research.db`)**: Stores `runs`, `telemetry_snapshots`, `trace_events`, `process_samples`, and `intervention_trials` for reproducible cross-model handoff and third-party verification.

---

## 3. Closed-Loop AI Research Workflow

```text
  ┌──────────────┐     ┌──────────────┐     ┌──────────────────┐
  │ 1. Observe   │────▶│ 2. Hypothesize│───▶│ 3. Intervene     │
  │ Live CDP,    │     │ Form testable│     │ Toggle native    │
  │ DOM, binary  │     │ causal claims│     │ layers / hooks   │
  └──────▲───────┘     └──────────────┘     └────────┬─────────┘
         │                                           │
  ┌──────┴───────┐                          ┌────────▼─────────┐
  │ 5. Persist   │◀─────────────────────────│ 4. Verify/Falsify│
  │ SQLite ledger│                          │ Interleaved A/B, │
  │ + SHA-256    │                          │ reject failed H  │
  └──────────────┘                          └──────────────────┘
```

Under lightweight human research direction, AI agents execute the full loop inside a live browser — eliminating manual HAR exports, manual hex decoding, and manual spreadsheet transcription while keeping every rejected hypothesis auditable.

---

## 4. Empirical Research Results

All figures below come directly from published, third-party-reproducible primary repositories. **Experimental intervention results reflect controlled test conditions and are NOT performance guarantees for the public browser distribution.**

### Case Study 1: YouTube SABR/USDAI Startup Delay — Causal Dissection
- **Repository**: [`Soph1yzzz/zeus-youtube-sabr-study`](https://github.com/Soph1yzzz/zeus-youtube-sabr-study) (`v2.1.3`) · **Methodology**: [`ZEUS_QA_METHODOLOGY.md`](https://github.com/Soph1yzzz/zeus-youtube-sabr-study/blob/main/ZEUS_QA_METHODOLOGY.md)
- **Experimental Scope**: **16 controlled experiments ($N = 110$ trials: 49 logged-in, 61 logged-out)** on `www.youtube.com` (`gl=JP`, `hl=ja`, Windows 11 WebView2, `2026-12-08`).
- **Falsification Record**: **10 candidate hypotheses explicitly rejected** in the prior phase (`H1–H15`; plus 3 additional SQLite refutations tracked separately without double-counting), with zero manual DevTools HAR exports or hex decoding.
- **Key result**: Median video content startup time fell from **5,098 ms to 1,272 ms (−75.1%)** under the tested intervention.

<details>
<summary>Experimental findings and statistical details</summary>

- **Verified Findings (Three-Layer Causal Model)**:
  - **Server-Directed Backoff Parity**: Unmodified `raw_mode` clients receive structurally identical `105B UMP` holds (`4,000`, `8,800`, and `12,000 ms`), scaling with effective required watch time rather than purely total ad duration; `#movie_player` fired `onSnackbarMessage` in `100%` of `baseline` (`adShowing = 0`) vs. `0%` of `raw_mode` (`adShowing = 1`) trials.
  - **Runtime Frequency-Cap Cooldown**: Reversibly demonstrated (Exp 14–15) that static `adPlacements` alone is insufficient when session post-ad cooldown suppresses runtime ad allocation.
  - **Pre-Request `eAFgAQ` Intervention**: Injecting `playerRequest.params = "eAFgAQ"` on `/youtubei/v1/get_watch` yielded `0/30` counterexamples in the non-capped 4-quadrant SPA subset (Exp 4+7, Fisher $p = 6.99 \times 10^{-8}$), reducing monetized SPA `content_start_ms` from **`5,098.0 ms` to `1,272.0 ms`** (`-75.1%`, Mann-Whitney $p = 4.12 \times 10^{-4}$; cluster-paired median `-3,815.75 ms`, Wilcoxon $p = 0.03125$). Exp 16 confirmed same-build logged-in parity (`5,335.0 → 1,032.0 ms`, `-80.7%`, `0/3` `105B UMP`).
  - **Zero Ad-Impression Forgery**: Strictly no fake ad impressions or ad-playback telemetry spoofing.

</details>

### Case Study 2: ChatGPT Web Input Lag — Root-Cause Isolation
- **Repository**: [`Soph1yzzz/zeus-chatgpt-web-slowdown-study`](https://github.com/Soph1yzzz/zeus-chatgpt-web-slowdown-study) (`v1.2.0`)
- **Experimental Scope**: **31 live trials** (pre-registered 6-round baseline-anchored counterbalanced 2×2 factorial + final restore, `liveDom = 3,401–3,403`, `901` `:has()` rules, identical `a` + `Backspace` round-trip cycle) on `chatgpt.com` inside Windows 11 WebView2 (Zeus QA harness).
- **Key result**: In the diagnostic intervention, median style recalculation time fell from **736.5 ms to 7.5 ms (−99.0%)**, and round-trip input latency from **1,065.0 ms to 248.5 ms (−76.7%)**.

<details>
<summary>Experimental findings and statistical details</summary>

- **Verified Findings**:
  - **CSS `:has()` vs. ProseMirror `scrollToSelection` Separation**: Omnibus Friedman across all 5 arms ($n = 6$ rounds): `RecalcStyleDuration` $\chi^2 = 20.667, p = 0.000369$; `Cycle Latency` $\chi^2 = 20.267, p = 0.000442$.
  - Disabling the 901 `:has()` rules (`Arm B`) reduced `RecalcStyleDuration` by **`-99.0%`** (`736.5 → 7.5 ms`) and round-trip cycle latency by **`-76.7%`** (`1,065.0 → 248.5 ms`), whereas disabling 901 unrelated CSS rules (`C_ctrl`) left `RecalcStyleDuration` at `530.1 ms`.
  - **2×2 Factorial Decomposition**: CSS `:has()` main effect **`662.2 ms`** Recalc vs. ProseMirror `scrollToSelection` (5 synchronous layout-read APIs suppressed) **`64.7 ms`** Recalc, with a **`+130.9 ms`** super-additive interaction.
  - **Unified SPA Keep-Alive Reversal**: Detaching 9 hidden keep-alive route containers reduced live DOM by `-40.7%` (`5,771 → 3,421`) and round-trip cycle latency by **`-20.3%`** (`888 → 708 ms`), rebounding to `769 ms` on reattachment.
  - *Scope note*: Destructive `:has()` rule removal was a causal diagnostic probe in the QA study and is **not** shipped in the public browser; public Zeus applies only non-destructive rendering optimizations.

</details>

---

## 5. Everyday Browser Experience

For daily Windows browsing, Zeus pairs its research-backed engineering with a calm, native interface:

- **Rust Native Core**: Tab lifecycle, profile isolation, single-instance tab forwarding for external links and local HTML files, and content blocking run natively in Rust.
- **Built-In Ad & Tracker Blocking**: Native `adblock-rust` engine with bundled EasyList / EasyPrivacy / uBlock lists and YouTube `eAFgAQ` mitigation, plus one-click per-site pause.
- **Editorial Oil & Quiet Glass UI**: Permanently visible 76px top bar with uniform fixed-width tabs, Light (*Dawn Parchment*) and Dark (*Storm Slate*) themes, real-time search suggestions in both omnibox and New Tab, customizable Home quick links, Chrome-style download progress ring, and smooth native fullscreen transitions.
- **Built-In Work AI Panel**: Multi-provider LLM support (OpenAI / ChatGPT OAuth, Anthropic, Google Gemini, DeepSeek, xAI, Groq, OpenRouter, etc.) with model and effort pickers.
- **Signed In-App Auto-Updates**: Automatic background checks against GitHub Releases (`latest.json` + `minisign` verification) with a one-click **Update** button in the top bar (Public Release).

---

## 6. Permissions, Security & Privacy

- **Strict Identity & Profile Isolation**: Zeus Public (`app.zeus`) and Zeus Native QA (`app.zeus.native-qa`) use completely separate app IDs, data directories, WebView2 profiles, and OS registrations.
- **Hard Security & Privacy Invariants**: Cookies, passwords, authentication tokens, and payment/purchase flows remain strictly protected. Network logs redact `Authorization`, `Cookie`, `Set-Cookie`, and token/session/auth headers automatically. Diagnostic and Work modes enforce explicit user consent, document/tab scoping, and an immediate `Stop` kill switch.
- **No Anti-Security Bypasses**: Zeus preserves upstream WebView2 Evergreen security updates, DRM/A-V pipelines, and does not spoof user-agents to bypass OAuth or site security boundaries.

---

## 7. Public Release vs. Internal Research Build

To keep everyday users safe and lean, the localhost Owner QA MCP Bridge is compile-time gated (`qa-bridge`) and **excluded** from the public Windows installer (`--no-default-features`):

| Capability | Public Installer (`app.zeus`) | Internal Research Build (`app.zeus.native-qa`) |
| :--- | :---: | :---: |
| Everyday browsing, Editorial UI, fixed-width tabs, search suggestions & custom quick links | Included | Included |
| Native ad & tracker blocker (`adblock-rust` + EasyList/uBlock + YT) | Included | Included |
| MV2/MV3 browser extensions (unpacked / ZIP / CRX3) | Included | Included |
| Signed GitHub Releases auto-updater + top-bar Update button | Included | Disabled (isolated QA) |
| Built-in Work AI panel (multi-provider LLM + ChatGPT OAuth) | Included | Included |
| **Owner Native QA MCP Bridge** (34 tools, localhost HTTP / JSON-RPC server) | **Excluded** | Included |
| **On-demand CDP capture, Tracing, Fetch intervention, A/B planner, async causal graph** | **Excluded** | Included |
| **Synthetic INP probe & `eval_js` diagnostics** | **Excluded** | Explicit `full` permission only |

---

## Installation (Windows 10 / 11 x64)

### 1. Download & Run the Installer
1. Open the [**Releases**](https://github.com/zeus-browser/Zeus/releases/latest) page.
2. Download **`Zeus_2.0.0_x64-setup.exe`** (per-user NSIS installer — no administrator privileges required).
3. Double-click the `.exe` to install. Zeus registers cleanly in the Start menu and Installed Apps list, and uninstalls cleanly without touching Chrome, Edge, or other browsers.

> **Prerequisite**: Microsoft Edge WebView2 Runtime (Evergreen), pre-installed on Windows 11 and most Windows 10 systems.

### 2. About the Windows SmartScreen Prompt
Because Zeus v2.0 is an independent developer release without a paid commercial Authenticode certificate, Windows Defender SmartScreen will display *"Windows protected your PC"* on first run:

1. Click **More info** (`詳細情報`).
2. Click **Run anyway** (`実行`).

### 3. Verify Installer Integrity (SHA-256)
Every release publishes the installer's SHA-256 checksum in the release notes. Verify your download in PowerShell:

```powershell
Get-FileHash -Path "$env:USERPROFILE\Downloads\Zeus_2.0.0_x64-setup.exe" -Algorithm SHA256
```

---

## Building from Source (Windows x64)

Prerequisites: Rust toolchain (`rust-toolchain.toml`), Node.js (`.node-version`), and Visual Studio 2022 Build Tools (x64 MSVC).

```powershell
# Install frontend dependencies
npm --prefix ui install

# Run Rust workspace tests, Clippy & observer ON/OFF equivalence tests
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
node --test crates/zeus-engine/src/telemetry/zeus_developer_telemetry.test.cjs

# Build Public NSIS installer (app.zeus, excludes qa-bridge)
powershell -ExecutionPolicy Bypass -File .\scripts\build-installer.ps1

# Build local-only QA / Research NSIS installer (app.zeus.native-qa, includes qa-bridge)
powershell -ExecutionPolicy Bypass -File .\scripts\build-qa-installer.ps1
```

---

## Known Limitations (v2.0)
- **Windows x64 only** for the v2.0 distribution.
- **Google / YouTube WebView2 OAuth**: Some Google sign-in flows inside embedded WebView2 runtimes are restricted by Google's OAuth policy; Zeus does not spoof user-agents or bypass security boundaries.

## Feedback & Bug Reports
Please open an issue in [**Issues**](https://github.com/zeus-browser/Zeus/issues) with your Zeus version (**Settings → About**), Windows version, target URL, and reproduction steps.

## Credits & License
- Author / Publisher: **Soph1yzzz**
- Licensed under [MPL-2.0](LICENSE). Zeus v2.0 is a clean, independent 6-crate Rust + Tauri v2 + WebView2 codebase (v1.0 was originally inspired by and forked from [Zephium](https://github.com/zephium-browser/Zephium), archived at tag `v1.0.2`). Third-party licenses and EasyList / EasyPrivacy / uBlock filter list notices are bundled in `crates/zeus-blocker/assets/seed/`.
