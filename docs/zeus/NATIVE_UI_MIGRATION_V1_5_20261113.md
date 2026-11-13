# Zeus v1.5 native UI — first Windows qualification

**2026-11-13, branch `feat/zeus-ui-first-fullframe`** — the owner-approved
Olympian Poise visual identity has its **first functioning native surface**.
This is not completion of the ten-surface migration or a signed release.

## What has actually been integrated

- The existing trusted Zephium/Tauri Shell keeps its real tab, omnibox, site
  renderer, profile, permissions, extension and Work controllers. The
  `data-zeus-native="v1.5"` scope applies initial frost/light and
  ceremonial/dark palette, rails, border and spacing treatments to the
  trusted UI; **not to any page renderer or DRM surface**.
- Normal (non-private) blank tabs lazy-load
  `frame/src/app/zeus/ZeusNativeHome.svelte`. The new tab uses a real
  `NewTabSearch` native search snippet, not mock inputs. Links use
  `browserOpenUrl`; history and Work use existing native UI routing.
- The lightning crest alone gently drifts, with fixed ceremonial circles.
  Mathematical orbit glyphs use CSS keyframes over source SVG from
  `frame/public/zeus`, not per-frame JS or a flattened screenshot.
  OS reduced-motion preference still disables the animation.
- Native appearance state is independent of site zoom: 80–125% UI control
  slider with reset and saved setting, decorative motion toggle, and
  light/dark selection through **the existing Zephium appearance preference**.
- The costly new-tab art and component are lazily loaded. This is required
  by the upstream startup JS/CSS budgets. Do not relax those budgets merely
  to import visuals eagerly; the final browser and onboarding builds pass
  without such a relaxation.

## Windows QA identity, strict profile separation

**Only for debug Windows builds**, enable
`desktop/Cargo.toml`'s `zeus-native-qa` feature and set
`TAURI_CONFIG` from `desktop/tauri.zeus-qa.conf.json`.
The build script **fails closed** unless all match:

- Tauri `identifier=app.zeus.native-qa`,
  `productName/title=Zeus Native QA`, `devUrl=null`;
- updater endpoints `[]` and debug Windows target;
- no competing special QA feature or real product ID.

Zephium's protected Work storage has a closed identity mapping. Its
`NativeApplication::ZeusNativeQa` and
`WindowsWorkStorage::for_application` entries admit exactly this ID;
unrecognized IDs still fail, and QA session labels remain limited to
the existing `ExtensionQa` path. **Do not bypass this protection**.

The first QA launch stopped with `private filesystem path or node is
unsafe`; inspecting the code identified the missing closed-set ID.
After this narrow correction, the same profile launched and created
`C:\Users\user\AppData\Roaming\app.zeus.native-qa`, while
`C:\Users\user\AppData\Roaming\app.zephium` remained absent.
This is a separate Tauri data identity and is confirmed in the real
Windows process. No Google account, password or personal browser data
was touched.

### Pinned local developer commands

From `D:\広告ブロッカー\Zeusproject`:

```powershell
# This repo's package scripts sometimes call pnpm directly; use corepack here.
corepack pnpm -C frame exec vite build
corepack pnpm -C frame exec vite build --config vite.onboarding.config.ts

# The original Japanese-path target caused native crypto NASM failures.
# Use an ASCII-only target dir and the existing MSVC Build Tools environment.
$env:TAURI_CONFIG = Get-Content desktop/tauri.zeus-qa.conf.json -Raw -Encoding UTF8
cmd /c 'call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\Common7\Tools\VsDevCmd.bat" -arch=x64 >nul && set "CARGO_TARGET_DIR=%TEMP%\zeus-cargo-ascii-target" && "C:\Users\user\.cargo\bin\cargo.exe" build -p zephium-desktop --features zeus-native-qa --locked'
& "$env:TEMP\zeus-cargo-ascii-target\debug\zephium-desktop.exe"
```

This command produces a **developer test executable**, not a Zeus installer.
The temporary target can be overwritten by a different Cargo feature build.
Never copy the QA executable to public release channels, or treat it as a
Stable bundle. Do not set `WEBVIEW2_USER_DATA_FOLDER` or override a real
person's `APPDATA` during verification.

## Real-machine evidence

After `vite build` and `vite build --config vite.onboarding.config.ts`
passed without changing budgets, the QA native binary built with exit 0.
It selected Evergreen WebView2 `157.0.4341.46`; diagnostic log:
`startup: main document initialized and window shown after 1749 ms`.
Observed using the Windows Desktop companion (not a fake HTML screenshot):

| Acceptance | Verdict | Evidence |
| --- | --- | --- |
| Distinct QA profile | **PASS** | app.zeus.native-qa created; standard app.zephium absent |
| Tauri/WebView2 startup | **PASS** | Native window, explicit build exit 0 and startup log |
| Zeus non-private New Tab | **PASS** | Crested v1.5 UI/geometry/shortcuts visible |
| Native newtab search | **PASS** | Entered `https://example.com`; WebView2 rendered Example Domain |
| Native new tab tabs | **PASS** | Second blank tab added alongside Example Domain |
| Light/dark | **PASS** | Screenshot observed both modes in the actual QA app |
| Motion ON/OFF | **PARTIAL** | Both UI toggle paths acted on; animation timing not captured quantitatively |
| UI control size | **PASS** | UIA slider accepted 0.9, displayed 90%; reset to 100% |
| Work entry and canvas | **PASS** | Work canvas/developer workflows visible, no agent run |
| 1920×1080 layout | **PARTIAL** | Maximized on 1920×1080 desktop, visual inspection done; no pixel-perfect diff or latency measurement |
| Private New Tab style | **NOT_TESTED** | Deliberately keeps Zephium private tab until distinct qualification |
| Full settings/history/downloads/Work visual identity | **INCOMPLETE** | Existing screens retain much upstream layout |
| Google/YouTube sign-in, local passwords | **NOT_TESTED** | Authentication/credential gate remains a priority |
| MV3 extension/site-ad blocker/DRM | **NOT_TESTED** | No behavioral claim from the UI smoke |
| Stable installer, release, updater | **NOT_ENABLED** | QA updater endpoints empty; no signing/publication |

## Next highest-value work

1. Extend v1.5 visual language to native browser tabs/omnibox, Settings,
   history/downloads, Work and dialogs **without touching the independent
   renderer or changing native command semantics**.
2. Verify the motion ON/OFF state across restart, screenshot comparison at
   primary 1920×1080 and regressions at 1672×941 and 1366×768, and quantify
   cold/warm startup and idle resource usage.
3. Isolate a dedicated native login-qualification profile before any
   Google/YouTube login attempt. Investigate real WebView2 OAuth behavior
   without agent spoofing or copying browser cookies. Keep the planned
   OS-protected local password manager separate from Google Sync.

**Review gate:** The owner approved the *design vocabulary*. They have not
yet approved this exact native implementation's visual fidelity; a
demonstrated native screenshot is evidence for review, not self-approval.
