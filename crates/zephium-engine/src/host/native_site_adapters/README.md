# Windows Zeus native site adapters

These are compile-time bundled, document-start, MAIN-world adaptations of the
reviewed Liminal Shield QA extension. Zeus's existing WebView2 scriptlet owner
injects them only when the `zeus-native-site-adblock` Cargo feature is enabled
and the profile's blocker/cosmetic policy and site preferences are available.
They run in **top-level HTTPS documents only** and the Rust wrapper checks exact
Prime Video and Zeta hosts. Prime additionally rechecks the current Amazon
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

All four original source hashes and their provenance are recorded in
`docs/zeus/LIMINAL_BLOCKER_INTEGRATION_20261114.md`. The original MIT license
is copied verbatim to `LICENSE` here. This folder is independent of the MV3
comparison fixture, which is intentionally unchanged.

Site pause and blocker OFF take effect for new documents after the host's
scriptlet replacement; reload an already-open Prime/Zeta page to remove hooks
that the site's current JavaScript realm already received. Ad disappearance,
protected playback, DRM, A/V sync, and media quality require owner-run Zeus QA
real-site checks.
