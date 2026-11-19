# Zeus YouTube midroll and video fullscreen transition QA — 2026-11-15

**Owner observations (not yet regression-qualified as fixed):** The native
Zephium baseline blocked a YouTube preroll, but an ad played later during a
long video. The owner also uploaded a 1920×1080, ~60fps, 9.14-second
recording of entering and exiting HTML5 video fullscreen.

**New 2026-11-19 owner observation supersedes the earlier success as a
current acceptance result:** Actual preroll ads **also play** in the latest
QA. Treat both preroll and midroll ad absence as **FAIL/NOT_QUALIFIED**, not
as the older initial-ad success. The small `youtube-midroll.js` fallback
requires at least ten seconds of real content progression and cannot handle
preroll; do not keep modifying it as a substitute for investigating the
original Zephium/uBO native blocker. Current source traces through:

- `crates/zephium-blocker/src/scriptlets.rs`: trusted uBO quick-fix
  player-response/request rules and native player-marker support
- `crates/zephium-blocker/src/compiler.rs`: official source permission gate
- `crates/zephium-engine/src/host/scriptlet_source.rs`: the active profile's
  applied cosmetic policy/site settings must exist to produce a scriptlet
- `crates/zephium-engine/src/host/scriptlets_windows.rs`: registration via
  WebView2 `AddScriptToExecuteOnDocumentCreated`, bounded by `READY_WITHIN`
  (two seconds). A failure or timeout logs and **does not install** that
  scriptlet for that first navigation; no site credentials are logged.

These are **possible** paths to a missing first-page rule, not proof that
the user's ad was caused by an installation timeout. The next evidence gate
is a consented QA reproduction with policy/source phase, existing redacted
startup error marker, and real first-video behavior; keep full URLs,
cookies, ad requests and authentication out of the trace. Never claim
YouTube/Zephium native blocker success from source tests alone.

### 2026-11-19 — upstream acknowledged the ad leak; exact blocker update selected

The upstream issue tracker has **open** Windows YouTube ad leakage issue
[`#148`](https://github.com/zephium-browser/Zephium/issues/148): the maintainer
explicitly says YouTube changes how it serves ads, the issue remains open and
v1.0.4 did not solve it. A closely matching preroll/midroll report
[`#243`](https://github.com/zephium-browser/Zephium/issues/243) was closed as
not planned **with a comment directing follow-up to #148**; its closure is
not proof the bug was fixed. The general complaint #187 was closed after the
full uBO list/scriptlet direction was addressed.

Fetched and examined official `upstream/main` at
`ab7e8e928f364d5e213b71c75d8d9e707edf66d9`, with common ancestor
`1c4846cec9a9a0ab40ed45113d69a3f3c244d279` and no broad merge.
Zeus previously carried `lactmilli channel yahi inline` and the **2026-11-07
16:31 bundled blocker seed**. Upstream fix
[`04e0ebe`](https://github.com/zephium-browser/Zephium/commit/04e0ebe)
(PR #514) adds `oaeb` while keeping `lactmilli` for compatibility; upstream
seed update [`c00d71b`](https://github.com/zephium-browser/Zephium/commit/c00d71b)
bundles the **2026-11-17 23:16** official lists. The exact upstream files
were selectively copied: `zephium_rules.txt`, its old/new-marker compiler
test, the complete nine-source compressed seed and its catalog/NOTICE/
integrity manifests, the desktop seed integrity/coverage expectations,
the macOS seed digest checks, and the matching `docs/adblock.md` account.
**No native media/player interception, WebView2 security admission or
third-party extension behavior was changed.**

**Important separation:** the `oaeb` marker reduces a *hold after ads are
already blocked*; it does **not itself** remove preroll/midroll media ads.
The newer uBO source rules may improve actual ad suppression. The normal
desktop blocker **does support official network updates** through
`start_with_updates`; `start_seed_only` is a test fixture, not the runtime.
Without an actual live profile policy/source snapshot we do not know whether
the earlier QA app had refreshed its lists, applied its cosmetic policy in
time, or entered a WebView2 page without a scriptlet. An upstream startup
budget can allow an initially unprotected load, so it too remains a candidate.

Source compilation / manifest checks establish candidate compatibility,
**not** a live Windows YouTube preroll or midroll PASS. The owner must first
normally exit and rebuild the isolated QA binary. Recheck direct-watch and
home→watch transitions, long-video ad breaks, playback stall, blocker
status/source phase, warnings and A/V without saving private network bodies.

**Local QA evidence:** focused old/new player-marker compiler unit **PASS**;
`scripts/zeus/youtube-upstream-seed.test.mjs` verifies the nine release-seed
hash/length identities and `oaeb` presence **PASS**. The complete blocker
test run did **not** pass (162 of 185 PASS); 23 tests failed at one unchanged
Windows `SetFileSecurityW` cache ACL setup, so cache security qualification
is separately blocked. The owner-run native browser remains NOT_TESTED for
this new seed and marker; no claim that the visible ads were eliminated.

## Ground truth from the uploaded recording

Frame analysis of `Desktop 2026.11.15 - 21.59.14.02.mp4` shows two sustained
near-black content intervals: **1.65–2.25s (37 frames, ~0.60s)** when entering
fullscreen and **3.40–4.13s (45 frames, ~0.73s)** when leaving it. Desktop
overlay and pointer remain visible; the video file is recording screen state,
not proof of a driver or streaming stall.

Current source confirmed the old native fullscreen path **intentionally
creates an opaque, black, owned top-level popup**:
`crates/zephium-engine/src/platform/windows/fullscreen_transition.rs`
`FullscreenTransition::new` creates a `WS_POPUP` with `BLACK_BRUSH`, alpha
255, and `tick` keeps it until geometry/page sampled stable, including
`PAGE_SETTLE=200ms` and `FADE=180ms` (or a fallback deadline). Therefore,
some or all of the captured black screen was an intentional cosmetic cover,
not evidence that YouTube or the GPU stopped decoding.

### Zeus-only visual remedy

The optional Cargo feature **`zeus-native-fullscreen-seamless`** is forwarded
by isolated `zeus-native-qa`. In that configuration only,
`platform/windows/stage.rs::set_fullscreen` no longer creates the opaque
transition popup. It still updates the exact fullscreen owner, native
placements, controller visibility and presentation permits; no URL/page
identity check or WebView2 security layer was bypassed. Ordinary Zephium
builds keep their original cover. For a regression on a specific driver,
launch a separate QA process with `ZEUS_FULLSCREEN_COMPAT_COVER=1` set
**before startup** to restore the old black cover. The process environment
cannot be changed retroactively for a running QA instance.

**NOT_YET_QUALIFIED:** This source-level change removes the intentionally
black transition layer, but the native WebView2 compositor may still show a
temporary empty/white frame on resize. Only repeat screen recording and
the owner's actual fullscreen experience can prove the goal. Test both entry
and exit on YouTube, HTML5 sample video, mixed-DPI windows, F11 browser
fullscreen, maximized/snap windows, Escape, tab switching, DRM and A/V.

## YouTube midroll — source-backed limitation and focused fallback

The existing bundled uBlock quick-fixes do contain request/response
sanitizers for `adPlacements`, `adSlots` and related player response paths,
and the native baseline also has YouTube player markers. Preroll success does
**not** prove these catch later midrolls. In-band ads, a different endpoint,
renderer updates or current-source acceptance must be identified separately.
Do **not** claim the native blocker has no YouTube ad hooks, or replace the
baseline with Liminal v90: its owner test previously had ads and Slow.

Zeus adds `host/native_site_adapters/youtube-midroll.js` as a limited,
site-scoped **fallback** inside the existing policy-aware document-start
scriptlet program:

- Top-level exact `https://www.youtube.com` only; paused or disabled site
  protections bypass the entire injected scriptlet program.
- Detect main-content time progress **≥10 seconds** outside an active ad;
  then, only if the player visibly enters `ad-showing`/`ad-interrupting`,
  activate an actual **visible, enabled native Skip button**. Limit attempts
  to two per button **within one continuous ad break**. Reset on SPA route
  change, replacement media, and the observed return from ad to content.
- No `fetch`, XHR, JSON, DRM, media source, audio, volume, seek, rate,
  player identity, network proxy or reload modification; no permanent scan
  of all document nodes once the player is found. Focus on minimizing
  additional YouTube Slow/warnings/player regressions.
- This can shorten **skippable** midrolls only. It cannot block unskippable
  commercials, solve SSAI or prove first-frame ad absence. The root cause
  and a safe prevention-level response require actual midroll attribution.

QA should distinguish a skippable midroll, an unskippable ad and a
server-inserted ad; compare pause ON/OFF, A/V, seek/replay, 1080p+, warning
dialogs and back-to-back videos. A passing Node VM simulation is **not** a
live YouTube success. Report exact seconds and content continuity; no need
to capture usernames, full URLs, account state or private session data.

**2026-11-18 follow-up:** Source review found that the same DOM Skip button
could exhaust its two WeakMap attempts during the first midroll and therefore
never act on later midrolls in that same content video. The Zeus-only fallback
now resets attempts only on the observed active-ad -> non-ad class boundary;
mutation bursts during an ongoing ad cannot rearm it. A new Node VM test
covers repeated breaks using the same button. This increases *opportunity to
skip* skippable later breaks, not prevention of unskippable/network midrolls;
live YouTube video QA remains **NOT_TESTED**.

**2026-11-19 follow-up:** `attach()` could find the native YouTube player
via `DOMContentLoaded` or an SPA callback while the earlier document-wide
`MutationObserver` remained active. The global observer could then inspect
every unrelated DOM change indefinitely on busy YouTube pages. The observer
is now disconnected from every successful player-attachment path, including
attachment by its own callback, while the narrow player observer continues.
The Node VM harness models observer connection state and covers both races.
This is a real avoided observer leak, **not** proof of fewer YouTube ads or a
measured reduction in memory/CPU on a live page.

**2026-11-19 follow-up (non-video routes):** The previous cleanup only
stopped the document-wide discovery observer *after a player was found*.
On `www.youtube.com/`, `/results`, `/feed/*`, channel and playlist pages, no
`movie_player` may ever appear, so the discovery observer could still run for
the entire page lifetime. `youtube-midroll.js` now arms discovery only on
real playback paths (`/watch`, `/live/*`, `/shorts/*`, `/clip/*`, `/embed/*`).
SPA `yt-navigate-start` detaches old observers without arming one against the
old URL; `yt-navigate-finish` rechecks the destination path and restores the
needed watcher on video pages. Switching back to non-video pages retires both
player and discovery observers, even if a mini-player element remains.
Dedicated Node VM tests verify inactive home/results/feed/channel/playlist,
direct video paths, home→watch→home and watch discovery/skip. This prevents
unnecessary global DOM observation on non-video routes; **live CPU/latency,
YouTube ad blocking and no-Slow remain NOT_TESTED**.

## Parallel P0–P3 constraints

- **P0:** Astra's investigation is complete but root ~4s search delay remains
  unproven; use existing opt-in `ZEUS_SEARCH_PERF_TRACE` phase markers and
  controlled real searches. No arbitrary sleeps or presentation bypasses.
- **P1:** Source removes the opaque fullscreen layer; actual video fullscreen,
  F11 and Ctrl+L still require live validation.
- **P2:** `WorkWorkspace.svelte` now imports a small, separate v1.5 style only
  when Work opens; bookmark styling remains separately lazy. Real visual QA
  and the rest of Work's canvas/cards are unfinished.
- **P3:** `scripts/zeus/measure-native-resources.ps1` reads only the exact
  isolated QA process and its descendant WebView2 processes. One active
  snapshot read **118.2 MiB** main + **173.9 MiB** across 15 WebView2 children
  = **292.2 MiB working set**, without an equivalent Chrome control or known
  tab workload. This is not an optimized idle/peak result or release proof.
  The separate Zeus `.exe` installer/identity/signing remains outstanding.

## Document/code discrepancies and verification

- The prior `docs/zeus/UI_ROLLOUT_MATRIX.md` still listed Bookmarks as
  `NOT_MIGRATED` despite commit `246b6ff` adding the approved, scoped,
  lazy stylesheet. Corrected to CODE_AND_TEST_PASS; native screenshots
  remain required.
- A previous plan left Work entirely VISUAL_NOT_MIGRATED; code now has a
  partial, Work-only v1.5 treatment. Do not claim all Work cards are migrated.
- Existing fullscreen docs said native fullscreen samples passed but did
  not account for the actual black transition cover. This file records the
  exact code owner and measured video evidence without claiming a fix PASS.
