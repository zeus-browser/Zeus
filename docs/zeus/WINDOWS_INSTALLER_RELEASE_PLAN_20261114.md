# Zeus Browser — Windows `.exe` installer direction (2026-11-14)

**Owner decision:** The released Zeus Browser must install and launch like a
normal Windows browser. End users should double-click an `.exe` installer,
then launch Zeus using the Start menu, taskbar pin, desktop shortcut (where
chosen), or standard Windows app entry. Running a PowerShell command or
opening a Cargo `target/debug` executable is **development/QA only**.

**Status: design/engineering admission, NOT an approved release or a built
Zeus-branded installer.** Search-speed P0 was **reopened 2026-11-15** after
the owner-run Astra source audit completed, but the dominant root and actual
speed improvement are still unknown (see
`ASTRA_SEARCH_PERF_REVIEW_20261115.md`). Continue installer preparation and
authorized UI work **in parallel** with measured P0 work. No publication,
credential use or system-default-browser changes have been authorized.

## Existing machinery versus actual Zeus state

| Current source | Actual existing behavior / caveat |
| --- | --- |
| `desktop/tauri.conf.json` | Tauri v2 bundling is active, but product/identifier/publisher, icons, privacy identity and updater endpoint still refer to upstream **Zephium**. A plain `pnpm build` would not be an independently branded Zeus release. |
| `desktop/tauri.windows.conf.json` | NSIS is already configured, with **currentUser** install mode, branding images and browser-registration uninstall hooks. Its Zephium defaults must be separately reviewed for Zeus. |
| `desktop/windows/installer-hooks.nsh` | Per-user URL association/default-browser registration cleanup exists. Scope it to the future Zeus product identity; never delete another browser's registrations. |
| `desktop/tauri.zeus-qa.conf.json` | Isolated app `app.zeus.native-qa` with no updater endpoints. This is an **uninstalled debug QA** identity, not stable `app.zeus`. Do not promote it by merely renaming an executable. |
| `desktop/Cargo.toml` and engine features | Current native Liminal adapters are selected by `zeus-native-qa` through `zeus-native-site-adblock`. A distinct production Zeus build feature/identity is required before distribution, so ordinary Zephium builds and QA remain isolated. |
| `.github/RELEASE.md` and release workflow | The signed/notarized upstream pipeline currently targets Zephium; it does not constitute Zeus signing, updater provenance or publishing authority. |

## 2026-11-26 Stable source qualification

The Windows debug-only `zeus-native-product` feature requires the exact
`desktop/tauri.zeus-release.conf.json` override. It reserves `app.zeus`,
`Zeus`, and the prospective binary name `zeus`. Tauri resolves application
data beneath that identifier and raw browser data beneath its `web-content`
directory. Protected Work storage maps the same identifier to its own closed
native application entry. The intended per-user registration is `Zeus` /
`ZeusURL`; the separate uninstall hook only removes the corresponding owned
registration. Existing Zephium and Zeus Native QA roots remain distinct.

Tauri merge-patch removes the entire upstream updater object, including the
public key and endpoints. The Stable feature omits the runtime updater plugin.
Bundling and updater artifacts are disabled, and the entry point returns
before application setup. These are source-level restrictions for qualification.
The product's release gate remains disabled. Independent publisher, notices,
homepage, artwork and Windows installation qualification are still pending.
Tauri's Windows context generator can fall back to the repository's
default icon when compiling. The Stable bundle declares no icons and
remains disabled pending Zeus-owned assets.

To check the source configuration on Windows without compiling an installer:

```powershell
$env:TAURI_CONFIG = Get-Content -Raw -Encoding UTF8 desktop/tauri.zeus-release.conf.json
cargo check -p zephium-desktop --features zeus-native-product --locked
```

Use a dedicated shell for this override. The ordinary development and isolated
Native QA configurations keep their existing checks.

## Installer design

1. **NSIS `.exe` per-user installer as initial Windows target.** Use the
   existing Tauri v2 packaging path, rather than writing a new installer.
   Select an independent `Zeus` product name, `app.zeus` identifier, owned
   application icons/installer images and correct legal notices. The actual
   setup filename is determined by Tauri/version/configuration; do not promise
   a filename that has not been built.
2. **Normal Windows launch.** The setup should register Zeus in Installed
   Apps and Start; a desktop shortcut is offered when practical, and the app
   executable launches without a shell, elevated development environment or
   dependency on `D:\広告ブロッカー`. Keep the embedded browser assets, bundled
   blocker adapters and required licenses with the installed package.
3. **Brand and data independence.** Zeus Stable, Zeus QA and upstream Zephium
   need separate app IDs, per-user data, WebView2 profiles, browser protocols,
   file associations, running-app detection and updater channels. Do not
   import or delete Zephium/Chrome/QA credentials or browsing profiles as part
   of installation. Never automatically take over the OS default browser.
4. **Updates and trust.** Remove Zephium's updater public-key/endpoint
   inheritance from the Zeus bundle. Only enable an independent, reviewed
   Zeus update source after Zeus-owned signing keys, publisher identity,
   verified build provenance and rollback rules exist. Do not generate or
   install a dummy updater signing key into production. Windows code signing
   and its reputation/SmartScreen implications require a separate release
   decision; neither an unsigned NSIS success nor a local build implies public
   readiness.
5. **Preserve architecture/security.** Keep Microsoft Evergreen WebView2
   runtime detection and the existing privacy generation cleanup, profile
   boundaries, default-browser consent, app/IPC origin isolation, DRM and
   A/V requirements. Do not relax policies merely so the installer succeeds.

## Admission and local verification before any public installer

- Prepare a Zeus-only production configuration and native feature separate
  from both `app.zephium` and `app.zeus.native-qa`; review installer hooks,
  assets, legal notices, updater URL/key and filesystem destinations.
- Build an **isolated, non-published NSIS candidate** using Tauri's Windows
  bundling workflow; inspect the installer package and file inventory for
  inherited Zephium IDs, unsafe updater URLs, debug assets or missing notices.
- On a disposable Windows user/test VM, verify per-user install, Start-menu
  launch **without PowerShell**, first-run profile, open URL, WebView2
  Evergreen prerequisite, shortcut and protocol handling, optional default
  browser selection with consent, update and clean uninstall. Normal Chrome,
  Zephium and Zeus QA data must survive unchanged.
- Test cold/warm launch, RAM/CPU, navigation, tabs, `Ctrl+L`, `F11`, downloads,
  history, site pause, YouTube/Prime/Twitch/ABEMA/TVer/Zeta ad and playback
  behavior, A/V/DRM, and release-channel rollback. Mark missing tests
  **NOT_TESTED**, never PASS; inspect 1920x1080 and smaller v1.5 UI.
- Require source/version SHA, reproducible artifact hashes, security review,
  license review, signing/release approval and an explicit user authorization
  before publishing or changing real installed app state.

## Related source discrepancy resolved (do not silently claim release)

Earlier `ZEUS.md` said Windows native builds and the Liminal code migration
were not implemented; the committed Windows Native QA binary and embedded
site adapters now exist. Its progress statement must reflect code/tests, but
**does not** establish a Zeus-branded installer or release-ready browser.
The main Tauri config still brands the package **Zephium**; the future Zeus
release must not reuse it unmodified. These are tracked source/document
differences, not implied permission to change signing, user profiles or OS
registration.
