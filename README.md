<div align="center">
  <img src="desktop/icons/icon.png" width="112" height="112" alt="Zeus Browser" />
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
    <a href="https://github.com/zeus-browser/Zeus/releases/latest">Download for Windows (x64)</a> ·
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

**Zeus** is an open-source Windows desktop browser built on **Rust + Tauri v2 + Microsoft Edge WebView2 (Evergreen Chromium)**, forked from [Zephium](https://github.com/zephium-browser/Zephium).

It is engineered around two tightly coupled goals:

1. **For everyday browsing**: a quiet, fast native Windows browser with built-in ad and tracker blocking, a compact 76px top-bar UI (*Editorial Oil & Quiet Glass*), and signed in-app auto-updates.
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
                   │ External MCP (Work)               │ Local Owner QA MCP Bridge
                   │ (Public & Research)               │ (Internal Research Build ONLY)
┌──────────────────▼───────────────────────────────────▼──────────────────┐
│  Zeus Rust Core (zephium-core / zephium-app / zephium-engine / desktop) │
│  - Authoritative tab, profile & navigation state                        │
│  - Native adblock-rust engine + site adapters (per-trial toggleable)    │
│  - Scoped CDP capture (binary UMP, JSON, SelectorStats, Heap/GC, LoAF)  │
│  - Interleaved A/B runner + SQLite research ledger (qa-research.db)     │
└──────────────────────────────────┬──────────────────────────────────────┘
                                   │ Native Win32 / COM
┌──────────────────────────────────▼──────────────────────────────────────┐
│  Microsoft Edge WebView2 (Evergreen Chromium / Blink / V8)              │
│  - Isolated per-profile browsing, standard DRM & A/V playback           │
└─────────────────────────────────────────────────────────────────────────┘
```

In Zeus's internal research build (`zeus-native-qa`), the **Native QA Bridge** exposes seven integrated capabilities over a local MCP boundary (detailed in [`ZEUS_QA_METHODOLOGY.md`](https://github.com/Soph1yzzz/zeus-youtube-sabr-study/blob/main/ZEUS_QA_METHODOLOGY.md)):

1. **Raw Binary & Renderer State Capture**: Native CDP capture of binary media responses (`application/vnd.yt-ump`), JSON API payloads, `Performance.getMetrics`, `Memory.getDOMCounters`, `HeapProfiler.collectGarbage`, Long Animation Frames (LoAF), and `SelectorStats` / `StyleRecalcInvalidationTracking`.
2. **Per-Trial Native Blocker Layer Ablation**: Single-call toggling of internal Rust/C++ network filtering, document-start scriptlets, and cosmetic rules (`baseline_default`, `no_network_block`, `no_scriptlets`, `raw_mode`) without profile contamination or external proxy wiring.
3. **Deterministic Interleaved Intervention Runners**: Controlled A/B and counterbalanced multi-arm execution with automatic cleanup of temporary hooks and rules.
4. **Built-In Confound Auditing**: Automatic recording of `visibility_confounded`, `clock_skew_ms`, explicit `timed_out` states, and build/filter provenance (`build_id`, `filter_set_version`).
5. **Persistent SQLite Research Ledger**: Relational tables (`v_runs`, `v_events`, `v_blobs`, `v_hypotheses`, `v_evidence`) storing both supported findings and explicitly rejected hypotheses.
6. **Cross-Model State Handoff**: Structured handoff across distinct AI models (e.g., `GPT → Neon → GPT peer review`) via persistent SQLite records and sanitized summaries.
7. **Third-Party Reproducible Exports**: Anonymized per-trial datasets, sanitized binary captures, standalone verification scripts, and SHA-256 manifests verifiable without running Zeus.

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

- **Rust Native Core**: Tab lifecycle, profile isolation, authoritative address projection, and content blocking run natively in Rust.
- **Built-In Ad & Tracker Blocking**: Native `adblock-rust` filtering plus site-specific adapters for YouTube, Twitch, ABEMA (VOD & live HLS/MPEG-DASH), TVer, Prime Video (16 regional Amazon TLDs), and Spotify, with one-click per-site pause.
- **Editorial Oil & Quiet Glass UI**: Permanently visible 76px top bar (tabs + omnibox + navigation), Light (*Dawn Parchment*) and Dark (*Storm Slate*) themes, anchored Chrome-style omnibox predictions, and smooth native fullscreen transitions.
- **Work & Standard MCP Connections**: Built-in Work workspace supporting standard external MCP server connections.
- **Signed In-App Auto-Updates**: Automatic background checks against GitHub Releases (`latest.json` + `minisign` verification) with a one-click **Update** button in the top bar.

---

## 6. Permissions, Security & Privacy

- **Strict Identity & Profile Isolation**: Zeus Stable (`app.zeus`), Zeus Native QA (`app.zeus.native-qa`), and upstream Zephium (`app.zephium`) use completely separate app IDs, data directories, WebView2 profiles, and OS registrations.
- **Hard Security & Privacy Invariants**: Cookies, passwords, authentication tokens, and payment/purchase flows remain strictly protected. Diagnostic and Work modes enforce explicit user consent, document/tab scoping, and immediately revocable leases.
- **Signed Update Provenance**: Every release artifact is cryptographically verified with Zeus's dedicated `minisign` public key before installation.
- **No Anti-Security Bypasses**: Zeus preserves upstream WebView2 Evergreen security updates, DRM/A-V pipelines, and does not spoof user-agents to bypass OAuth or site security boundaries.

---

## 7. Public Release vs. Internal Research Build

To keep everyday users safe and lean, internal QA/research instrumentation is compile-time gated (`zeus-native-qa`) and **excluded** from the public Windows installer (`zeus-native-product`):

| Capability | Public Installer (`app.zeus`) | Internal Research Build (`app.zeus.native-qa`) |
| :--- | :---: | :---: |
| Everyday browsing, Editorial UI, top-bar tabs & omnibox | Included | Included |
| Native ad & tracker blocker + site adapters | Included | Included |
| Signed GitHub Releases auto-updater + top-bar Update button | Included | Disabled (isolated QA) |
| Work workspace & standard external MCP server connections | Included | Included |
| **Owner Native QA MCP Bridge** (local CDP/telemetry server) | **Excluded** | Included |
| **Raw CDP binary capture, per-trial blocker ablation, SQLite ledger** | **Excluded** | Included |
| **Destructive causal probes** (e.g., CSS `:has()` stripping, `eval_js`) | **Excluded** | Explicit opt-in QA only |

---

## Installation (Windows 10 / 11 x64)

### 1. Download & Run the Installer
1. Open the [**Releases**](https://github.com/zeus-browser/Zeus/releases/latest) page.
2. Download **`Zeus_1.0.0_x64-setup.exe`** (per-user NSIS installer — no administrator privileges required).
3. Double-click the `.exe` to install. Zeus registers cleanly in the Start menu and Installed Apps list, and uninstalls cleanly without touching Chrome, Edge, or other browsers.

> **Prerequisite**: Microsoft Edge WebView2 Runtime (Evergreen), pre-installed on Windows 11 and most Windows 10 systems.

### 2. About the Windows SmartScreen Prompt
Because Zeus v1.0 is an independent developer release without a paid commercial Authenticode certificate, Windows Defender SmartScreen will display *"Windows protected your PC"* on first run:

1. Click **More info** (`詳細情報`).
2. Click **Run anyway** (`実行`).

### 3. Verify Installer Integrity (SHA-256)
Every release publishes the installer's SHA-256 checksum in the release notes. Verify your download in PowerShell:

```powershell
Get-FileHash -Path "$env:USERPROFILE\Downloads\Zeus_1.0.0_x64-setup.exe" -Algorithm SHA256
```

---

## Building from Source (Windows x64)

Prerequisites: Rust toolchain (`rust-toolchain.toml`), Node.js (`.node-version`), pnpm, and Visual Studio 2022 Build Tools (x64 MSVC).

```powershell
# Install frontend dependencies
pnpm install --frozen-lockfile

# Build isolated QA / Research binary (app.zeus.native-qa)
powershell -ExecutionPolicy Bypass -File .\scripts\zeus\build-native-adblock-qa.ps1 -Optimized

# Build signed Stable NSIS installer (app.zeus, requires your own minisign key)
powershell -ExecutionPolicy Bypass -File .\scripts\zeus\build-zeus-installer.ps1
```

---

## Known Limitations (v1.0)
- **Windows x64 only** for the v1.0 distribution.
- **Google / YouTube WebView2 OAuth**: Some Google sign-in flows inside embedded WebView2 runtimes are restricted by Google's OAuth policy; Zeus does not spoof user-agents or bypass security boundaries.

## Feedback & Bug Reports
Please open an issue in [**Issues**](https://github.com/zeus-browser/Zeus/issues) with your Zeus version (**Settings → About**), Windows version, target URL, and reproduction steps.

## Credits & License
- Author / Publisher: **Soph1yzzz**
- Forked from [Zephium](https://github.com/zephium-browser/Zephium) under [MPL-2.0](LICENSE). Third-party licenses and filter list notices are bundled with every installation.
