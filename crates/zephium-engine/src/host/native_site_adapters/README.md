# Windows Zeus native site adapters

These are compile-time bundled, document-start, MAIN-world adaptations of the
reviewed Liminal Shield QA extension. Zeus's existing WebView2 scriptlet owner
injects them only when the `zeus` Cargo feature is enabled
and the profile's blocker/cosmetic policy and site preferences are available.
They run in **top-level HTTPS documents only** and the Rust wrapper checks
each adapter's site scope. Prime additionally rechecks the current Amazon
`/gp/video` path on every JSON/Response/DOM/XML transformation and Skip Ad tick
to handle SPA route changes. The compiled source contains no extension API,
storage, network rule, or IPC use.

Reviewed sources: `zeus/liminal-qa-extension/lib/prime-sanitize-core.js`,
`content/prime-main.js`, `content/prime.js`, and `content/zeta.js`. The
Prime sanitizer is passed lexically to the original core interception logic;
legacy Liminal global markers are not created by Zeus. Prime's explicit Skip Ad
button fallback and Zeta's DOM gate detection retain their reviewed semantics.
Zeta's extension reporting/settings glue is removed; the host's blocker policy
provides enable/disable and per-site pause. Private profiles use the same
existing in-memory blocker-policy and pause owner.

The four original Prime and Zeta source hashes and their provenance are recorded in
`docs/zeus/LIMINAL_BLOCKER_INTEGRATION_20261114.md`. The original MIT license
is copied verbatim to `LICENSE` here. This folder is independent of the MV3
comparison fixture, which is intentionally unchanged.

ABEMA VOD installs `zeus-abema-antiflicker` at document start and activates
it with `data-zeus-abema-ad="1"` when the adapter detects an ad. The CSS clips
known ad chrome without changing layout, and the existing stage mask covers
the ad video. Capture-phase video events and a microtask-coalesced observer
run the existing detection and recovery before the next polling tick. The
50 ms interval remains available for recovery when no relevant event arrives.
The gate clears on content recovery, VOD route exit or the bounded pod deadline.

TVer installs `zeus-tver-antiflicker` on playback routes. Its MAIN IMA gate
hides IMA slots and SDK iframes before native IMA start or skip. Existing
completion timers and the 1700 ms deadline release the gate. The CSS uses
the MAIN gate only, and the adapter leaves `/live` playback alone.
Both adapters report gate transitions through the feature-gated Zeus QA trace.

`spotify.js` is a hand-maintained adaptation of Liminal `content/spotify-main.js`
and `content/spotify.js`. Its header records the SHA256 of both source files from
the sibling `extension` tree. The MAIN script supplies the ad handoff and the
companion script supplies the same widget detection and extension diagnostics.
Zeus uses its native QA trace and adds CSSOM-only hiding for `#desktop-ad` and
`[data-testid="upgrade-button"]`. Spotify's ad requests and completion flow
remain available to its player. The adapter restores its media overrides when
the widget clears or the media source changes.

Site pause and blocker OFF take effect for new documents after the host's
scriptlet replacement; reload an already-open adapter page to remove hooks
that the site's current JavaScript realm already received. Ad disappearance,
protected playback, DRM, A/V sync, and media quality require owner-run Zeus QA
real-site checks.
