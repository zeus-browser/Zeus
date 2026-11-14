# Liminal Shield provenance (site QA subset)

The five `content/` and `lib/` JavaScript files were sourced on 2026-11-14
from the adjacent Liminal Shield repository's `extension/` directory,
manifest version `0.8.17.90`. Three files are byte-for-byte originals:
`content/prime.js`, `content/prime-main.js` and
`lib/prime-sanitize-core.js`. The two other files have narrow Zeus native
callback-compatibility adaptations: `content/shared.js` tolerates missing
`storage.onChanged` and a void-returning `runtime.sendMessage`, while
`content/zeta.js` tolerates a void-returning diagnostic send. No ad-detection
or playback logic was otherwise changed. The original project's MIT license
is retained in `LICENSE`.

The new `manifest.json` is Zeus-owned and deliberately scopes the extension
to Prime Video and Zeta. It excludes all YouTube, Twitch, ABEMA, TVer, Spotify,
generic all-sites, DNR, proxy, debugger, downloaded-filter, and diagnostic
service-worker facilities. In particular, no vendored Twitch script is copied.
The new public `manifest.key` gives the unsigned folder a stable native Windows
extension identity as required by the existing Zephium installer. The matching
private key was never written or retained. This key does not authenticate an
external publisher or imply Chrome Web Store signatures.

This subset is for owner-controlled native compatibility QA, not a claim that
Zephium's Chromium/WebView2 extension runtime has passed these behaviors.
The original Liminal source is not loaded at runtime. Local-file installations
do not auto-update: future changes require explicit review and reinstall.
