# Zeus Windows native baseline: first toolchain qualification

**2026-11-13 | Windows x64 | Native Zephium browser baseline QUALIFIED (limited); Zeus v1.5 native migration pending**

## Recovery update — after conversation delivery timeout

- The prior Phase A Git commit is `36d4e6e` on
  `feat/zeus-ui-first-fullframe`. No uncommitted code edits were found at
  recovery.
- `cargo check -p zephium-desktop --locked` **PASS** (exit 0) and
  `cargo build -p zephium-desktop --locked` **PASS** (exit 0) in the MSVC
  developer prompt with an **ASCII-only target directory**:
  `set "CARGO_TARGET_DIR=%TEMP%\zeus-cargo-ascii-target"`. The exe is
  `%TEMP%\zeus-cargo-ascii-target\debug\zephium-desktop.exe`.
  Upstream Control Flow Guard remained enabled.
- The interrupted `corepack pnpm -C frame run build` process could not be
  reattached after the conversation timeout. Its exit code is **UNKNOWN**,
  but `frame/dist/browser.html`, `panel.html`, `onboarding.html` and
  bundled assets were directly verified on disk.
- Windows Evergreen WebView2 Runtime **157.0.4341.46** was selected and
  initialized in a real executable process, with a native window handle
  and a `work: event=session_started` diagnostic. The process survived
  the nine-second smoke check, **not proof of a rendered or interactive UI**.
- The first isolated smoke had exit **78** because the tester set
  `WEBVIEW2_USER_DATA_FOLDER`. Zephium deliberately **rejects** this
  untrusted WebView2 override; this is correct security behavior, not a
  browser failure. Do not use that env var in future tests.
- Without that forbidden override, startup progressed further but later
  logged `trusted application document did not finish and initialize before
  the deadline`. The debug executable built directly with `cargo build`
  expects a dev frontend at `http://localhost:1420`. It was not running.
  A Vite dev-server attempt consumed CPU without opening the port, and was
  stopped; do not claim the GUI itself passed.
- `cargo build -p zephium-desktop --features
  tauri/custom-protocol --locked` with the ASCII target directory **PASS**
  (exit 0). This embeds the already-generated static frontend rather than
  requiring the slow Vite dev server.
- Actual Windows GUI observed with the Desktop companion: the onboarding
  page appeared; clicking **はじめる** and **セットアップをスキップ**
  loaded the normal Zephium Browse/new-tab UI. Native logs contain
  `startup: main document initialized and window shown after 2442 ms`
  on Evergreen `157.0.4341.46`.
- **Functional smoke PASS:** clicked the native New Tab command and
  observed two tab entries, entered `https://example.com` into the
  omnibox and observed the external Example Domain page and tab title.
  Switched Browse → Work, where the developer workflow choices,
  editable prompt and Work canvas were visible. **No agent execution
  or authenticated browsing was attempted.**
- Native application closed cleanly via **Alt+F4** and the own test
  process exited. No public installer/release was created and no
  user-requested data was imported.
- **Important isolation correction:** setting process `APPDATA` and
  `LOCALAPPDATA` to disposable paths **did not change** the app's native
  Tauri data directory. The usual
  `%APPDATA%\app.zephium` folder was absent before the tests but was
  newly created by our smoke. Do not claim these GUI tests used a fully
  isolated profile. A stale private-runtime cleanup warning appeared after
  the earlier forced shutdown; preserve diagnostic evidence.
  **Before future identity/password tests, require a verified separate
  QA app identifier/profile boundary**, not environment overrides.

**Acceptance matrix (build/runtime specific):**

| Gate | Verdict | Evidence and limits |
| --- | --- | --- |
| Native Rust check | PASS | `cargo check --locked` exit 0, ASCII target |
| Native Windows build | PASS | `cargo build --features tauri/custom-protocol --locked` exit 0 |
| Startup and embedded UI | PASS | Tauri window rendered, onboarding and new tab UI |
| New tab / public-site load | PASS | 2 tabs and actual `example.com` page in WebView2 |
| Work UI visibility | PASS | Work canvas + workflow choices, no model task run |
| Graceful close | PASS | Alt+F4 and native process exited |
| Fully isolated QA profile | FAIL | `APPDATA` override not honored; standard new app root used |
| Owner-approved Zeus UI on native | NOT_TESTED | This binary still renders upstream Zephium |
| Google/YouTube sign-in | NOT_TESTED | Google WebView2 restrictions remain a feasibility gate |
| Password save/autofill | NOT_TESTED | Needs separate secure native QA profile |
| Extensions / blocker / A/V / DRM | NOT_TESTED | No claim from public-site smoke |

**Next gate:** establish a genuinely separate QA app data identity and
integrate the approved **Olympian Poise v1.5** UI into the real browser
chrome while preserving the proven Zephium Browse/Work behavior.

**Follow-up 2026-11-13:** The first native v1.5 new-tab/chrome layer and
isolated `app.zeus.native-qa` are now smoke-qualified; see
[NATIVE_UI_MIGRATION_V1_5_20261113.md](NATIVE_UI_MIGRATION_V1_5_20261113.md).
The earlier nonisolated smoke and its failure remain historical evidence,
not the current QA identity.

## Historical initial failures (superseded by the recovered PASS above)

- Owner approved toolchain installation and parallel AI development.
- Official `Rustlang.Rustup` installed via verified `winget` package
  (rustup 1.29.3). `rust-toolchain.toml` selects **Rust 1.95.0**
  (`x86_64-pc-windows-msvc`); Cargo reports **1.95.0**.
- Installed Visual Studio 2022 **Build Tools 17.14.35**, native MSVC tools
  present. Developer environment:
  `C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\Common7\Tools\VsDevCmd.bat`.
- `cargo check -p zephium-desktop --locked --offline` failed due to missing
  cached `tokio 1.54.1` (only `1.52.1` was cached). This is not a source
  incompatibility.
- Online `cargo check -p zephium-desktop --locked` downloaded required
  dependencies and compiled multiple crates including `zephium-core`.
  It **did not complete** due to third-party native `aws-lc-sys 0.45.0`.
- Re-running from a VS Developer Command Prompt provided VCINSTALLDIR,
  Windows SDK and MSVC paths, but **also failed** building `aws-lc-sys`.
  The terminal log reports a failed NASM assembly of
  `generated-src/win-x86_64/crypto/chacha/chacha-x86_64.asm`.
- Existing Windows PATH resolves NASM 2.16.03 from WinLibs. An official
  NASM 3.02 installer was invoked through `winget` with a success message,
  **but no registered package/alternate installed executable was verified**.
- The build preserves upstream
  `-C control-flow-guard=yes` from `.cargo/config.toml`.
  **Do not remove CFG or silently relax security flags to make compilation
  pass.** C test warnings also appear under Japanese code page 932, but
  they are not proof of the fatal assembler cause.
- At that **initial** checkpoint no native executable had launched. The
  later custom-protocol build and basic Browse/Work UI were qualified above;
  deeper Work actions, credentials and MV3/DRM remain untested.

## Initial recovery procedure (completed; preserved for reproducibility)

1. Validate an authoritative NASM binary and build a minimal `win64`
   `.asm` sample, recording its version, exit code and actual output path.
2. Re-run the pinned `cargo check -p zephium-desktop --locked` inside
   `VsDevCmd.bat -arch=x64`, capturing bounded error diagnostics. Do
   not edit upstream crypto code or disable CFG.
3. If the failure depends on non-ASCII `D:\広告ブロッカー` path or short
   8.3 aliases, test a **separate disposable ASCII-path build target**
   with `CARGO_TARGET_DIR` before moving the repository or changing
   source files.
4. Once the native build succeeds, run the **unchanged Zephium Windows
   baseline** and qualify normal browsing/Work. For future QA, require
   a true app-data isolation boundary (ordinary environment overrides
   do not suffice) before touching identity/password paths.
5. Google/YouTube login, restart persistence and password autofill are
   separate native acceptance gates; WebView2 OAuth restrictions remain
   a product feasibility risk.

## Tool orchestration evidence

StackMarshal 1.2.4 initialized `.stackmarshal/config.toml` and started
run `20261113-104836-1f0a15bf`; it reached `CAPABILITY_MAPPING`.
Further phase transition encountered a workspace fingerprint
`PermissionError` while the native Cargo build was writing artifacts.
This is a **StackMarshal run-state issue**, not proof of a Zeus source
failure. The run is not marked COMPLETE. Retry/checkpoint only after
the file access issue is resolved; never fabricate successful tasks.

**2026-11-18 terminal follow-up:** The CLI is installed and `stackmarshal
doctor` reports READY, but `resume inspect` for historical Run
`20261113-104836-1f0a15bf` failed because its checkpoint was absent.
`stackmarshal next` confirmed missing task-graph/finalization and missing
run-internal implementation/verification activity (the repository has since
advanced well beyond the recorded HEAD). At the owner's explicit direction
to bypass recurring Run errors and continue product work, this Run was
**stopped as `INVALID_STATE`**, generating an honest checkpoint and recording
the unfulfilled gates. This is **not** a retroactive `COMPLETE` or proof of
original StackMarshal verification. Subsequent large scopes start a fresh
managed Run, not this stale identity; see `AGENTS.md`.

Two auxiliary ChatGPT worker invocations were attempted; both reported
failure to attach via the desktop companion, so no worker changes are
claimed. The prime performed the concrete toolchain and Phase A work.
