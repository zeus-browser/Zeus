# Zeus P0–P3 parallel work checkpoint — 2026-11-15

**Scope:** the owner asked for a copyable Zeus Native QA build command first,
then continuing search/startup performance (P0), Chrome-style UX (P1), Zeus
visual migration (P2) and memory/distribution readiness (P3) in parallel.
This checkpoint is source, targeted tests and existing logged evidence; it is
**not** a release, long-video advertising PASS or observed fullscreen fix.

## QA rebuild: existing official development script

The exact isolated PowerShell wrapper is
`scripts/zeus/build-native-adblock-qa.ps1`. It verifies `app.zeus.native-qa`,
the Tauri updater endpoint override and that the isolated debug executable
is not already running, then builds the browser and onboarding UIs and the
Windows MSVC native QA feature. It never modifies the upstream Zephium or
Chrome profile. **Close a running Zeus QA normally before rebuilding; never
terminate a foreground session from an automated script.**

```powershell
Set-Location -LiteralPath 'D:\広告ブロッカー\Zeusproject'
powershell.exe -NoProfile -ExecutionPolicy Bypass -File '.\scripts\zeus\build-native-adblock-qa.ps1'
if ($LASTEXITCODE -eq 0) { & "$env:TEMP\zeus-cargo-ascii-target\debug\zephium-desktop.exe" }
```

## P0: actual startup evidence and next measurement

Existing isolated QA startup stdout captures from November 14, analyzed by
the privacy-bounded new `scripts/zeus/analyze-native-perf.mjs` reducer:

| Prior run | App start → chrome shown | Runtime directories ready → native main window built |
| --- | ---: | ---: |
| A | 2,099 ms | 1,057 ms |
| B | 1,265 ms | 430 ms |
| C | 2,528 ms | 1,459 ms |

For those same logs, `blocker-service-admission-start` →
`blocker-service-started` took 23, 20 and 18 ms. **Inference:** the combined
privileged-window construction path materially contributes to startup time
and the observed variation. It does **not** prove WebView2 initialization
alone, nor explain search's approximately four seconds. The data are older
pre-fix debug builds, not a new version benchmark and not Chrome-paired.

In `desktop/src/lib.rs`, new opt-in QA stages
`privileged-main-config-ready` and `privileged-main-window-build-start`
separate configuration/builder preparation from the actual Tauri/WebView2
window `.build()` call. No platform security/renderer settings changed.

`analyze-native-perf.mjs` accepts only known, content-free event names and
numeric durations from up to a 16 MiB **local** log. Output omits raw log
lines, URLs, search terms, tab IDs, paths, profile data and paint tokens.
It summarizes source-level native spans and phase counts without joining
unrelated tabs. A completed long-path search remains necessary before
selecting a latency fix; see `ASTRA_SEARCH_PERF_REVIEW_20261115.md`.

Usage after the owner has opted into launch diagnostics:

```powershell
node '.\scripts\zeus\analyze-native-perf.mjs' --file '<path to isolated QA stdout log>'
```

The existing `scripts/zeus/measure-native-startup.ps1` manages its own
minimized QA runs; do not run it while the owner has an open foreground QA.

## P1: actual fullscreen failure recovery

`desktop/src/content_fullscreen.rs`: an OS denial of
`window.set_fullscreen(true)` previously left the logical page fullscreen
owner claimed and Windows caption suppressed. This could disable F11 while
the titlebar disappeared without a successful fullscreen transition. A
failed entry now restores the caption and returns **without** setting
`TAKEN`; successful entry and originally fullscreen window handling are
unchanged. Independent validation is still required for real fullscreen
video entry/exit, F11, Ctrl+L, tab count, focus and changing DPI.

The black transition cover removal from the previous checkpoint remains
Zeus-QA-only, with `ZEUS_FULLSCREEN_COMPAT_COVER=1` as a rollback.

## P2: visual migration, lazy trusted failures

`frame/src/features/tabs/components/NavigationError.svelte` now imports
`frame/src/app/zeus/navigation-error.css` **only when the error view loads**.
It applies the established v1.5 glass/celestial palette to the browser's
navigation failure, filter-list denial and certificate warning screens,
with high-contrast forced-colors fallback. It leaves the security prose,
certificate bypass controls, reload and blocked-page permissions untouched;
no third-party page or video view receives these styles. Its actual
Windows screenshots and real certificate/focus verification are pending.

`UI_ROLLOUT_MATRIX.md` is updated from the old blanket
`Private/Error/Empty states NOT_MIGRATED` status to **PARTIAL**; private
New Tab, other empty states and dialogs have not been redesigned.

## P3: safe QA identity and `.exe` release preflight

`desktop/src/default_browser.rs` and `default_browser/windows.rs` now
refuse OS default-browser registration in an unpacked `zeus-native-qa`
build, returning `can_request=false` to the trusted UI. The upstream and
future separate release behavior remains product-name-derived and requires
the user's explicit Windows Settings choice.

`scripts/zeus/audit-windows-release.mjs` is a read-only preflight tool.
It **currently returns BLOCKED**, because the Tauri base still inherits
Zephium's identity/copyright/homepage, icons/NSIS art and updater trust;
Zeus-owned `app.zeus` release configuration and production Cargo feature
have not been created. The generic NSIS uninstall hook already interpolates
`${PRODUCTNAME}` and is **not itself hard-coded to delete Zephium keys**;
nevertheless the installer must have an independent verified stable product
name, legal attribution and reviewer-approved signing/update provenance.

```powershell
node '.\scripts\zeus\audit-windows-release.mjs'
```

The nonzero exit is intentional until these blockers are resolved; no
installer has been created, signed, installed, published, registered or
allowed to change the default browser.

## Validation recorded in this turn

- **PASS:** `cargo check -p zephium-desktop --features zeus-native-qa --locked -q`
  using the isolated QA Tauri config, pinned MSVC BuildTools and ASCII temp
  target; includes all P0/P1/P3 Rust edits. `rustfmt --check` PASS.
- **PASS:** the eight focused Node suites covering privacy-bounded P0 log
  reduction, P1 fullscreen-failure recovery, P2 lazy/error security surface,
  P3 default-browser QA identity/release preflight, and existing Chrome-like
  navigation/QA constraints: **23/23 tests**. Release preflight is
  intentionally **BLOCKED**, not a passing release gate.
- **PASS:** v1.5 error CSS stylelint and source Prettier; Vite production
  frontend build completed successfully (4m 51s, most time in Paraglide and
  Svelte/worker transforms). This is compile validation, not launch-latency
  evidence.
- **NOT_TESTED:** the standalone desktop Rust unit-test binary did not
  complete during this turn's heavier full-crate test build. The targeted
  source contract ran instead, but does not substitute for a runtime Windows
  registry regression. No new owner-foreground QA browser was launched.
- **NOT_TESTED:** real long-video YouTube midrolls, fullscreen entry/exit,
  actual download rows, keyboard focus under Chrome-like shortcuts, P0
  paired search speed versus Chrome, optimized native release performance,
  installer install/uninstall, and any stable build or signature.

## Source versus documentation reconciliation

- `docs/zeus/UI_ROLLOUT_MATRIX.md` previously said all Private/Error/Empty
  states were `NOT_MIGRATED`. Actual code now implements navigation error
  styling only; the matrix was corrected to **PARTIAL**, not fully done.
- `docs/zeus/WINDOWS_INSTALLER_RELEASE_PLAN_20261114.md` correctly warns
  that the base package remains upstream Zephium. New preflight confirms
  additional important details: upstream updater **public key** can survive
  a shallow-looking endpoints override, and a separate release feature is
  missing. The generic NSIS hook uses `${PRODUCTNAME}`; changing its
  comments is not a substitute for confirming actual runtime identity.
- The intent of protecting the uninstalled QA identity was not fully met:
  `desktop/src/default_browser.rs` offered the OS registration dialog even
  for QA when clicked. Source was corrected rather than weakening the
  intended isolation rule.

**STOP/qualifications:** no Chrome-parity speed assertion, no forced
foreground QA restart, no silent release, no downgrade of site safety or
trusted navigation presentation. Record exact executed test results in
the handoff, and mark unrun user-visible tests **NOT_TESTED**.
