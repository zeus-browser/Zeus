# Zeus Windows native baseline: first toolchain qualification

**2026-11-13 | Windows x64 | Rust desktop binary BUILT; GUI navigation NOT YET QUALIFIED**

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
- New native test: `cargo build -p zephium-desktop --features
  tauri/custom-protocol --locked` using the same ASCII target path. This
  embeds the already-generated static frontend rather than requiring the
  Vite server. **Build result pending** at this checkpoint.
- The isolated experiment used temporary `APPDATA` and `LOCALAPPDATA`
  folders under `%TEMP%\ZeusNativeSmoke20261113`; the ordinary production
  Zephium application data directory was checked absent. No account login,
  passwords or personal website content were accessed. A forced shutdown
  left an earlier empty privileged WebView2 generation; the next launch
  reported and cleared that generation without browsing data.

**Next gate:** finish the `custom-protocol` build, run a new isolated
native smoke and examine actual visible main-window rendering. Until then,
tabs, navigation, Google/YouTube authentication, saved credentials, Work
actions and A/V/DRM remain **NOT_TESTED**.

## Reproducible facts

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
- No native executable was launched; Google/YouTube sign-in, passwords,
  MV3/Work/DRM and native UI behavior remain **NOT_TESTED**.

## Next shortest validation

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
   baseline** in a throwaway profile and qualify normal browsing/Work.
   Only then integrate the owner-approved Zeus v1.5 preview.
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

Two auxiliary ChatGPT worker invocations were attempted; both reported
failure to attach via the desktop companion, so no worker changes are
claimed. The prime performed the concrete toolchain and Phase A work.
