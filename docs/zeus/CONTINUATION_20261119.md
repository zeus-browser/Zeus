# Zeus 2026-11-19 continuation — P0 bounded search/YouTube improvements

This is a factual continuation of `HANDOFF_20261118.md`. Read `AGENTS.md`,
`PRODUCT_NORTH_STAR_V1.md` and the actual current source before changing any
other lane. The Google WebView2 sign-in goal remains owner-DEFERRED.

## StackMarshal invocation and current Run

- A new scoped Run was started successfully by
  `scripts/zeus/start-stackmarshal-run.ps1`:
  **`20261119-045809-fa655f7d`**, build/standard.
- The original helper passed only the objective as `--invocation` and
  StackMarshal 1.2.4 rejected it with `explicit_invocation_required`. The
  CLI accepts an explicit `Use StackMarshal to manage ...` phrase, which is
  now prepended by the helper, using the user's already-approved automatic
  Run policy. The actual new Run reached `INVOCATION_CHECK`/`RUNNING`.
- `state transition INTENT_NORMALIZATION` subsequently took excessively
  long without a result and was interrupted, consistent with the owner's
  nonblocking fallback policy. `stackmarshal next` confirmed the Run remained
  at `INVOCATION_CHECK`, without the task graph or phase evidence required
  for truthful finalization. It was explicitly stopped as **CHECKPOINT_READY**
  with a factual `checkpoint.json`/`checkpoint.md` in its private Run folder.
  It is **not COMPLETE**, despite this session's independent code/test results.
  Do not create another duplicate Run for the same scope.

## Product work on this scope

1. YouTube midroll fallback now retires its temporary document-wide
   discovery observer when a player is found via any route, not just its
   observer callback. The existing player-only observer remains; skip logic,
   video/audio properties and interception permissions are unchanged.
2. Search surface now flushes the pending typing debounce as soon as the
   user presses Enter, without waiting another 60ms for the request to begin.
   The exact native search action, tab and request ownership remain mandatory;
   no speculative search URL is synthesized client-side.
3. Current source demonstrates that `record_search` is nonblocking and that
   partially received native search results are already executable. Neither
   should be reported as a verified four-second bottleneck.

## Acceptance and next action

Check the final test results and Git commit. **Source-only** tests cannot
qualify actual Chrome median Enter-to-usable, YouTube midroll blocking, A/V,
DRM, window fullscreen, extension integration or the Windows signed installer.
Keep P0 browser measurements in an isolated user-approved QA setting and do
not restart a user's running Zeus instance without explicit permission.

**Source verification:** YouTube Node VM **8/8 PASS**, related Prime/Zeta
adapters **3/3 PASS**, search-controller unit **13/13 PASS**, New Tab
Chromium component **18/18 PASS**, StackMarshal helper **4/4 PASS**. Focused
ESLint, Prettier and Git diff hygiene PASS. No measured Chrome control,
native UX qualification, actual midroll absence or installer proof.

## Next scoped continuation: no global YouTube observer on non-video pages

- `host/native_site_adapters/youtube-midroll.js` already disconnected its
  discovery `MutationObserver` when the watch player appeared, but the
  observer remained active forever on YouTube home/results/feed/playlist
  when no watch player ever appeared. The previous cleanup did not cover
  this case; this is a **code/doc scope gap**, not a newly measured slowdown.
- The discovery observer is now video-route-only, and SPA navigation
  disconnects old watchers before deciding whether the destination is a
  playback path. Native requests, YouTube network filtering, media playback,
  authentication and WebView2 settings are unchanged.
- New Node VM cases cover non-video routes, direct playback routes and both
  directions of SPA navigation. Actual YouTube homepage CPU/Slow and long
  midroll removal remain unqualified until a real test.
- Focused regression after this update: YouTube VM **12/12 PASS**, existing
  Prime/Zeta native adapters **3/3 PASS**; the source-only tests do not
  establish real-world YouTube ad-block success or a speed improvement.
- Windows MSVC `cargo check -p zephium-desktop --features zeus-native-qa
  --locked -q` **PASS** using the isolated ASCII target directory and Zeus
  native QA Tauri config. `git diff --check` **PASS**. Native browser playback,
  YouTube homepage CPU and Chrome-search latency remain **NOT_TESTED**.
