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

## Phase 1: native Windows routing (historical first batch)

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

## Next-site source triage (record before second batch)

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

## Second implementation batch — native Twitch / ABEMA VOD / TVer VOD

The owner requested these three to be included **before requesting another
owner QA cycle**, then to return to Chrome-relative startup/search, window
controls, keyboard shortcuts and Zeus's full UI migration. This changes the
previous order that deferred these sites after Prime and Zeta.

Each adapter is included from
`crates/zephium-engine/src/host/native_site_adapters/` through the same
`zeus-native-site-adblock` feature, protected by the same applied-policy,
profile, paused-site and top-document HTTPS gates. It does **not** require an
MV3 install, cross-origin proxy, privileged page IPC, Chrome storage, runtime
download, DRM interception or background daemon.

| Site | Actual Liminal method preserved in Zeus | Hard boundaries |
| --- | --- | --- |
| Twitch | Reviewed TwitchAdSolutions VAFT `Worker`/`fetch`/HLS interception, detecting stitched ads and trying full-quality backup playlists with alternate player identifiers, with ad-segment replacement fallback | Only top-level `https://www.twitch.tv`; no browser-wide PAC or remotely updated vendor script; worker evaluation/CSP, GQL authentication details and live source quality require independent owner QA |
| ABEMA VOD | Reviewed Liminal VOD state machine, SPA route watcher, visible CM/ad-slot detection across ordinary/shadow/same-origin DOM, owned short ad media handling and content restoration | Only ABEMA VOD episode/title routes, never ABEMA Live; verify no wrong main program video, audible ad, or capture of short legitimate content |
| TVer VOD | Reviewed Liminal MAIN Google IMA AdsManager lifecycle plus DOM/direct-short lane and corresponding restoration, with bounded failure release | Only top-level TVer VOD, **never TVer Live**; check screen masking, same-break transitions, IMA ownership, A/V and subtitles |

**2026-11-19 Twitch recorded-video correction:** The owner observed a VOD
freeze at a suspected ad transition (no visible ad). The bundled
`twitch.js` retained *live* VAFT Worker and GraphQL PlaybackAccessToken
changes even on `/videos/<id>` recording pages. Recorded-video routes now
skip injection of the live worker/fetch modifications; live→VOD SPA changes
also stop altering new workers, GQL requests and player pause/reload actions.
The targeted Node VM regressions pass. This is a **high-confidence scope
correction**, not evidence that archived video playback resumes correctly in
a real Twitch session: an already-intercepted worker from a prior live route
could persist across SPA transitions; the actual freeze cause is unproven.

The user remembered Twitch as using an additional window or playback. Source
analysis establishes a **backup playlist/player identity** within the HLS
interception, not an independent user-visible ad window. Historical Liminal
tests reported ABEMA/TVer VOD functionally successful with a brief ad/flicker
transition tolerated, while TVer Live was explicitly excluded because safe
continuation was not demonstrated.

Locally the embedded adapters have functional Node/VM tests for ad/media
selection, Twitch worker replacement, alternate-playlist substitution, IMA
events, ABEMA VOD CM handling, YouTube non-interference and strict site guards.
These tests exercise modeled page APIs: they **cannot establish a real
WebView2 ad-blocking success, native full-resolution playback or DRM pass**.

## Startup latency — controlled local baseline

The initial QA binary from commit `1985be7` was measured after a clean process
restart with `scripts/zeus/measure-native-startup.ps1` before the new
Twitch/ABEMA/TVer adapters were built:

| Measurement | Time |
| --- | ---: |
| Process start → early native HWND visible | 114 ms |
| Process start → app log confirms initialized browser chrome shown | 1,829 ms |
| App's own timer → initialized browser chrome shown | 1,651 ms |

This is **one Windows warm-profile launch**, not first OS boot, fresh-profile
boot or a guarantee that the first content pixels are usable. The earlier
two warm runs reported app timer 1,140 and 1,121 ms. The variation itself
requires phase-level tracing and same-profile repeats; comparing 114 ms HWND
creation to Chrome's real navigation paint would be invalid. The previous QA
shutdown did not finish within its grace period; the isolated QA process was
terminated after explicit identity/foreground verification. Log reported a
stale *private* WebView2 generation with no browsing data, cleaned on startup.
Do not apply forceful shutdown to regular browsing/profile identities.

The new debug-only `ZEUS_STARTUP_TRACE=1` instrumentation records stage times
for runtime floor, protected storage, blocker service, Shell, frontend-ready,
document-ready and chrome shown, into privacy-limited logs and stdout. Its
measurement script waits for the app's own **chrome-window-shown** log, not
early HWND creation. Measure the freshly rebuilt integrated QA separately;
improve the measured dominant stage instead of merely painting a spinner.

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

### 2026-11-14 implementation checkpoints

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
- **Second-batch native SOURCE_READY / BUILD_READY**: the new Twitch/ABEMA
  VOD/TVer VOD adapters are bundled with the original Prime/Zeta and selected
  only for the Zeus Native QA engine feature; no MV3 install or PAC proxy.
  Frontend Vite, onboarding Vite and Windows native `cargo build -p
  zephium-desktop --features zeus-native-qa --locked` all exited **0**. The
  resulting unoptimized debug QA executable was locally produced and actually
  launched in the benchmark below. The QA binary is not a distributable
  installer or evidence of release safety.
- Native Node/VM tests across Prime/Zeta/Twitch/ABEMA/TVer: **18/18 PASS**;
  focused Rust `scriptlet_source::tests`: **2/2 PASS**. Historical Liminal
  ABEMA/TVer source tests additionally **54/54 PASS**. These are synthetic and
  source-level qualifications, not a successful real-video stream witness.
- **Live site / DRM / A/V / ad avoidance qualification: PENDING.** Real Twitch
  preroll/midroll HLS fallback and bitrate, ABEMA VOD episode correctness,
  TVer VOD IMA/direct-short treatment and site PAUSE/reload have not been
  witnessed on the new isolated QA. TVer Live remains intentionally excluded.

#### Additional phase-sliced startup measurement (integrated QA)

Using the rebuilt `zeus-native-qa` binary with opt-in trace and an isolated
QA profile, the first sampled launch reported application elapsed **2,528ms**
and process-to-confirmed-chrome-ready **3,765ms**; the next launch reported
**1,265ms** and **1,388ms** respectively. Both were process restarts with a
reused QA profile—not a Windows reboot cold start. This variability is a
major part of the owner-perceived initial delay.

| Phase delta (app timer, no site navigation) | Slower sample | Faster sample |
| --- | ---: | ---: |
| App begin → runtime floor checked | 75ms | 76ms |
| Runtime floor → store available | 218ms | 183ms |
| Store available → privileged runtime directories ready | 352ms | 170ms |
| Privileged runtime dirs → main WebView2/window built | **1,459ms** | **430ms** |
| WebView2 built → privileged hardening complete | 26ms | 27ms |
| Hardening → engine installed | 14ms | 14ms |
| Blocker service admission → ready | **18ms** | **20ms** |
| Native navigation admission → browser chrome shown | 351ms | 328ms |

The largest measured *app-internal* critical-path cost is **the initial
privileged WebView2/window construction**, not native blocker service startup.
Reducing a timer, disabling privacy cleanup or relaxing WebView2 security
would be an unjustified regression. A cold OS boot comparison with Chrome and
real usable-site-pixel checks remain separate from these QA measurements.

Initially the benchmark counted the early Windows HWND as a ready window;
this was corrected to rely only on the native application's `chrome-window-
shown` event. The script now allows **35 seconds** of graceful native cleanup,
which exceeds the intended 30-second coordinator watchdog; it never kills a
normal Chrome/Zephium process. Both latest timed QA runs closed normally in
about 6–7 seconds. The earlier short 6/15-second wait had sometimes forced
the isolated QA to terminate before its designed cleanup budget.
