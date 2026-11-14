# Zeus Native Adblock — Liminal site adapter migration (2026-11-14)

## Final product target (owner direction)

Zeus must ship advertising protection as a **standard browser feature**, with
**no MV3 extension installation** for ordinary use. Zephium's existing native
network blocker, filter lists, player/scriptlet chain and profile/site policy
remain the foundation. The curated Liminal MV3 source from
[`zeus/liminal-qa-extension/`](../../zeus/liminal-qa-extension/) is retained
only for source provenance, isolated compatibility tests and A/B diagnosis.
Do not install the QA extension at the same time as the native Prime or Zeta
adapters: duplicate document hooks invalidate the comparison and may harm media.

## Phase 1: native Windows routing

| Target | Native path | Scope and control | Qualification |
| --- | --- | --- | --- |
| YouTube | Existing full Zephium-native network/scriptlet/player chain | Preserve without Liminal v90, no double hooks | Native ads, initial Slow, warnings and selected A/V not independently proven |
| Prime Video | Browser-owned, bundled page adapter for Liminal metadata sanitization and optional Skip Ad | Exact Prime Video hosts, blocker profile ENABLED and site NOT PAUSED | Need actual DRM playback, ad, audio/video, bitrate and title switch |
| Zeta | Browser-owned, bundled scoped DOM interstitial adapter | Exact Zeta host, blocker profile ENABLED and site NOT PAUSED | Need current site DOM and rewarded-ad separation |
| Twitch | Later native site-specific adapter | No implicit proxy/third-party code | Need HLS/player lifecycle and quality proof |
| ABEMA, TVer, Spotify | Later native site-specific adapters | Site-scoped, no broad content interception | Need owner replay / DRM / SPA tests |

Page-world JavaScript remains necessary for parts of Prime/Zeta logic; *native*
means the browser **owns delivery, source, lifecycle and permissions**, not that
all JavaScript has disappeared. Scripts must be embedded in Zeus's binary, not
loaded from the adjacent Liminal repository or installed as a WebExtension.
Every adapter must fail closed outside a strict site allowlist; JavaScript
content cannot gain privileged browser IPC, alter other sites or install a
global proxy. The existing protection toggle and per-site pause must suppress
the native adapters at document start. A site's disable/rollback requires a
reload to remove modifications already made to that document.

## Windows native owner acceptance — never infer from static PASS

Before any test, confirm the binary is a rebuilt **Zeus Native QA** using its
own `app.zeus.native-qa` profile, and the old Liminal QA MV3 extension is
disabled or absent. A pre-change QA executable does **not** contain the new
code even if the repository has it. Keep regular personal profiles untouched.

After closing any old `Zeus Native QA` window, build it from the Zeusproject
root with the non-launching, fail-closed wrapper (Windows PowerShell):

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File '.\scripts\zeus\build-native-adblock-qa.ps1'
& "$env:TEMP\zeus-cargo-ascii-target\debug\zephium-desktop.exe"
```

The first command builds both frontends and then Rust in the dedicated ASCII
Cargo target. It **refuses to rebuild** if that exact QA binary is running;
the second command is an explicit, owner-controlled native launch, never an
installer or a profile import. It does not enable the MV3 comparison extension.

For each site compare: native blocker ON, then site pause/OFF with a reload,
with the same URL, player route and video where practical. Record the exact
build commit, WebView2 runtime version, whether the tab was cold or warm,
direct address-bar load vs homepage navigation, and the following observations:

- Was the intended page visible and usable? Were ads or interstitials present?
- First real frame / startup Slow duration; warning or anti-block prompt.
- Real audio and video refer to the newly selected content (A→B transitions).
- Video resolution/bitrate, DRM errors, captions, seeking and stable playback.
- Does pausing protection restore baseline behavior for that exact site after reload?

**STOP and roll back** if content playback breaks, DRM refuses, A/V differs,
warnings increase, picture quality drops, or an unrelated site changes.
Site absence of ads on one attempt is not proof of a universal cure.

## Next-site source triage (read-only review; nothing activated)

1. **Twitch**: `extension/content/twitch.js` mainly detects ads, stalls and
   video dimensions. The working Liminal treatment instead registers a
   third-party MAIN-world `TwitchAdSolutions` worker/fetch/HLS patch, or
   requests an explicitly configured browser-wide PAC proxy. Neither can be
   safely auto-enabled merely by copying the content script. Qualify vendor
   licensing, WebView2 Worker/fetch ownership, adaptive bitrate and A/V first.
2. **Spotify**: `extension/content/spotify.js` observes ad UI; real treatment
   lives in dynamically registered `spotify-main.js`, which alters Audio,
   muting, seeks and playback rate. A read-only marker is not an ad blocker.
   Do not activate the playback mutation without a separate real audio gate.
3. **ABEMA**: the VOD script includes a narrow explicit Skip button path, but
   also broad DOM/shadow scans, a route watcher and media-state changes.
   Separate a proven Skip-only candidate from those side effects before native
   adoption; preserve DRM and episode selection.
4. **TVer**: current Liminal script and dynamic IMA AdsManager hook can pause,
   seek, mute, accelerate and synthesize video completion. A superficial
   copy risks wrong content or lost playback; it is not part of Phase 1.

These are candidates for focused research, **not claims of working Zeus
blocking on these sites**. Do not spend time shipping observation-only code
as a fake ad-removal feature, or silently configure a system/global proxy.

## Native acceptance levels

- SOURCE_READY: source checked into the Zeus binary build graph, allowlist and
  policy-scoping tests executed.
- BUILD_READY: a Windows-native QA build including the adapter passes.
- OWNER_QA_PASS: owner confirms relevant live ads, A/V, DRM and site toggles on
  the **new** binary.
- RELEASE_READY: independent licensing, package and regression audit complete.

Current status must be updated from actual tool/build output rather than
claiming a later stage because source files were copied or the MV3 QA worked.
No Chrome-relative search-speed improvement follows from this integration.

### 2026-11-14 implementation checkpoint

- Source commit: `92bed9b` on `feat/zeus-ui-first-fullframe` (local only).
- **SOURCE_READY:** Zephium's original Windows document-start scriptlet
  registration is reused. The new native source is embedded in the engine
  behind feature `zeus-native-site-adblock`, and only `zeus-native-qa`
  forwards that feature; ordinary Zephium builds do not select it.
- `node --test crates/zephium-engine/src/host/native_site_adapters/native-adapters.test.mjs`:
  **3/3 PASS** (exact origin, Amazon SPA guard, Prime Skip, Zeta observer/gate).
- Windows MSVC + ASCII-target Rust targeted tests for
  `zephium-engine --features zeus-native-site-adblock --lib scriptlet_source::tests`:
  **2/2 PASS**. Native QA `cargo check -p zephium-desktop --features
  zeus-native-qa --locked`: **PASS**. Rustfmt and staged-diff whitespace PASS.
- **BUILD_READY / OWNER_QA_PASS: NOT YET.** A pre-change Zeus Native QA process
  was still using the target executable, so no attempt was made to overwrite,
  close, or relaunch it. After the owner closes that QA process, run the
  isolated build wrapper above. Real advertisements, DRM, playback quality,
  reload after pause and private-profile behavior remain untested.
