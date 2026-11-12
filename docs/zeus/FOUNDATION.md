# Zeus architecture and delivery gates

## Design decision

Build **on** Zephium rather than competing with its browser shell.
Do not rewrite tabs, profiles, Chromium/WebView2, network interception,
extension installers, or the frame UI merely to differentiate Zeus.
Introduce new policies at the owning Rust/native boundary and use Svelte
UI only to project state and present controls.

Upstream subsystem ownership:

| Need | Existing code to inspect |
| --- | --- |
| Windows engine / native request controls | `crates/zephium-engine/src/platform/windows/content_filter.rs` |
| Native blocker and scriptlets | `crates/zephium-blocker/`, `docs/adblock.md` |
| Filters, updates and policy | `crates/zephium-blocker-service/`, `crates/zephium-blocker-update/` |
| Extension distribution and review | `crates/zephium-webext/`, `desktop/src/webext/` |
| Windows extension engine/qualification | `crates/zephium-webext-windows/` |
| Browser chrome UI | `frame/src/`, `docs/frontend.md` |
| App identity, startup, profiles, IPC | `desktop/`, `crates/zephium-app/`, `docs/security-model.md` |

## Stage 0 — source and reproducibility (now)

- Independent nested Git with upstream remote, no implicit git submodule.
- Upstream license and attribution preserved, no proprietary trademarks
  copied into a Zeus release.
- Reproducible version-pinned toolchain and isolated test profile.
- Never copy raw owner browsing evidence into Zeus or commit private traces.
- **No modification of the working Liminal Shield extension.**

## Stage 1 — fork builds before new features

Run upstream's Windows build/qualification gates after prerequisites are
installed. Record actual executable, version, profile directory and
environment. Establish baseline browsing, media/DRM and extension
compatibility. An upstream README capability is not a Zeus test result.

## Stage 2 — integrate Liminal assets without losing native advantages

- Native blocker remains primary. Each Liminal site strategy gets its
  own adapter and independent enable/disable/status; no shared unsafe
  overrides or blanket request interception.
- Port only the *mechanism* of successful rules, after checking
  WebView2 native equivalents. Chrome-only DNR, service worker,
  debugger and proxy assumptions cannot be dropped into Rust unchanged.
- Prefer existing adblock-rust rules, cosmetic actions and approved
  scriptlet library before writing new JS hooks.
- Enforce per-site permissions, fail-open on ambiguity and selected-video
  A/V identity; audit script injection timing, playlist transitions,
  navigation generation, and warning regressions.
- Maintain exact attribution for each upstream asset and its license.

## Stage 3 — Zeus identity, UI, extensions, DRM

- Rebrand separately: binary/app ID, icon, profile directory, installer,
  updater endpoints, menus, strings and Svelte theme. Never reuse the
  protected Zephium name/logo as Zeus release branding.
- Preserve compatibility with a tested extension cohort and surface
  unsupported API permissions honestly. See EXTENSION_COMPATIBILITY.md.
- Treat Prime/other DRM content as a release gate: playback start,
  resolution, selected A/V identity, quality, and protected media paths.
- Preserve privacy and upstream security model; do not weaken isolated
  extension principals or permit arbitrary page-to-native IPC.

## Release gate

No "Zeus beats Zephium" claim until native measurements are matched:
same OS/WebView2, player/content, profile freshness, network and cache
conditions. Compare upstream Zephium, Zeus with adapters disabled and
Zeus with adapters enabled. Observe ad occurrence, first real selected
A/V, warning/popup, quality, crashes, extension compatibility, CPU/RAM,
and DRM separately. Use reversible feature flags and stop on regression.

**Highest immediate priority:** Windows toolchain and baseline build,
then extension + DRM viability, *before* a major UI redesign.
