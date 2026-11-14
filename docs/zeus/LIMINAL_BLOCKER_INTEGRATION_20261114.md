# Zeus + Liminal native extension integration — 2026-11-14

> **Historical QA branch, not the production delivery mechanism.** The owner
> explicitly selected Zeus-native built-in protection on 2026-11-14. No end
> user should need to install this unpacked extension for ordinary ad blocking.
> This remains a controlled comparison artifact. See
> [NATIVE_SITE_ADBLOCK_MIGRATION_20261114.md](NATIVE_SITE_ADBLOCK_MIGRATION_20261114.md).

**Status: source-integrated, owner Windows site QA pending.** This is a
reversible, self-contained, local **MV3 unpacked extension** under
[`zeus/liminal-qa-extension/`](../../zeus/liminal-qa-extension/). It uses the
existing Zephium/Zeus Windows WebExtensions installer, permission review and
profile-local enable/disable controls; it does not require the adjacent
`D:\広告ブロッカー\extension` folder at runtime. It has not been preinstalled in a
user's browser or silently granted access.

## Current functional surface and isolation

| Site | Shipped for manual trial | Mechanism | Remaining limitation |
| --- | --- | --- | --- |
| Prime Video (`primevideo.com`, selected `amazon.co.jp/.com/gp/video` paths) | YES | Liminal `prime-sanitize-core.js` + `prime-main.js` at `document_start` in MAIN world prune recognized ad JSON/MPD fields; separate isolated `prime.js` activates explicit Skip Ad buttons | The Liminal request-level DNR and dynamic `scripting` registration are not included; DRM and actual ads must be retested in Zeus |
| Zeta (`zeta-ai.io`) | YES | Original `shared.js` + `zeta.js` detect/suppress bounded Google ad iframe and Zeta Pass interstitial containers, avoiding rewarded-ad contexts | Current-site DOM structure and actual playback / access must be retested |
| YouTube | Zeus native baseline only | Preserve Zephium's **complete native blocker, original filters/scriptlets and player marker** | No Liminal YouTube v90 script, forced reload or debugger pipeline; current ads/Slow/warnings still require separate real playback test |
| Twitch | Native baseline only | No Twitch Liminal extension loaded | The original working approach uses a user-specified PAC proxy and/or player/HLS intervention; testing proxy API support, quality and third-party vendor licenses requires a separate per-site integration |
| ABEMA, TVer, Spotify | Not loaded | No adapter in this initial QA subset | DRM, SPA/media ownership and separate audio/video regression checks are necessary before enabling each site |

The manifest grants only `storage` plus explicit Prime Video and Zeta host
scope. There is **no** extension background worker, network-wide host access,
DNR rule resource, proxy, debugger, offscreen, download, or Twitch vendor code.
The unsigned QA folder carries a Zeus-generated *public* `manifest.key` because
Zephium's Windows installer rejects keyless unpacked folders; no matching
private key is stored and this is not a signed store extension.
No code is injected into YouTube or Twitch, so Zeus's existing YouTube
native interception remains the sole pipeline. Liminal's original `shared.js`
still supports per-site settings in extension-local storage. When no stored
settings exist, this opt-in QA extension enables its two included adapters.
Disabling the extension in the manager, then reloading the site, reverses
all new-document injection.

## Exact installation in **Zeus Native QA**

1. Launch the isolated Windows **Zeus Native QA** build with Tauri identifier
   `app.zeus.native-qa`, prepared as in
   [`NATIVE_UI_MIGRATION_V1_5_20261113.md`](NATIVE_UI_MIGRATION_V1_5_20261113.md#pinned-local-developer-commands).
   Use the existing feature `zeus-native-qa`, its `desktop/tauri.zeus-qa.conf.json`
   configuration and its private QA profile. Do **not** install this into the
   ordinary `app.zephium` profile or substitute the visual HTML preview.
2. Open Zeus's real **Extensions** management screen, choose **Install from
   file → Unpacked folder** and select the *folder*:
   `D:\広告ブロッカー\Zeusproject\zeus\liminal-qa-extension`.
   The browser must show **Zeus Liminal Site Adapters (QA)** `0.1.0` in its
   native permissions review. Examine the displayed Prime/Zeta hosts before
   confirming. An install failure or **Couldn't start** is a blocked test,
   not an indication that blocking is working.
3. Verify the entry is enabled, site access covers Prime Video and Zeta, and
   visit each site in a normal, non-private tab. Reload once after changing
   access or enabled status. Keep one fixed site/video as an extension-OFF
   baseline and repeat with the extension-ON in the same test identity.
4. For Prime, play an ordinary title and check ad appearance, explicit Skip
   buttons, start delay, seeking/next title, A/V sync, quality, subtitles,
   DRM errors and page warnings. An available page console can inspect
   `Boolean(window.__LiminalPrimeMainV040)` to distinguish successful
   MAIN-world injection from a loader failure; the boolean alone is not proof
   that ad removal works. For Zeta, check the actual timed interstitial and
   rewarded-ad choice separately; a suppressed container should carry
   `data-liminal-zeta-suppressed="1"`. Avoid treating a hidden rewarded choice
   as a pass.
5. For YouTube, retain the native Zephium blocker and test cold/direct load,
   homepage-click/SPA and A→B selection with fresh audio/video, ads, Slow,
   warnings, player stall and picture quality independently. For Twitch,
   check the unchanged native baseline for ad appearance and video resolution;
   this QA package does not attempt Liminal's proxy-based Twitch bypass.
6. To revert the trial, disable **Zeus Liminal Site Adapters (QA)** in the
   Extensions manager and reload the affected pages, or uninstall it from
   the isolated QA profile. No installed app, user profile or operating-system
   proxy settings are changed by repository preparation.

Collect site name, page navigation path, browser build hash, WebView2 version,
QA extension `0.1.0` ON/OFF state, site permission, whether an ad appeared,
player startup/Slow, A/V, resolution and warnings. A real DRM stream must be
checked by the owner; a static Node test or manifest parse cannot establish it.

## Source provenance and reproducibility

The only sourced Liminal files (from `extension/` at manifest version
`0.8.17.90`) are `content/shared.js`, `content/prime.js`,
`content/prime-main.js`, `content/zeta.js`, and `lib/prime-sanitize-core.js`.
They retain the original project's MIT `LICENSE`; see the embedded
[`NOTICE.md`](../../zeus/liminal-qa-extension/NOTICE.md). No private diagnostics,
gzip, credentials, third-party Twitch script or generated rule list was copied.
`shared.js` and `zeta.js` have narrowly reviewed, fail-safe native compatibility
edits for optional `storage.onChanged` and callback-only `sendMessage` APIs;
the other three JavaScript files are byte-for-byte copies. The source-check
script reproduces these two adaptations deterministically.

| Source file | Original Liminal SHA-256 |
| --- | --- |
| `content/shared.js` | `161b0f0e6c4e54692ffdc013ba0c347e1a04e35101179c6d5ec9520897d95ffa` |
| `content/prime.js` | `1fc4fcd0d9bc56e11ba5fff585f7509932d6f260c1654bd3d0749367d46051f2` |
| `content/prime-main.js` | `7d90a2c69c6717ec5e99fb40717dfa7fe8dfbde3b26ff81e5fd2fbc0acc37037` |
| `content/zeta.js` | `0b24a00d3a03091a98eac5141971cf095d604072104e5f4fa4f303e235d20a41` |
| `lib/prime-sanitize-core.js` | `986844982fa9f48475fb44eb23f9b19becb9832288e689d686a8632894b99257` |

The adapted Zeus-local `content/shared.js` is
`12ed6396ed845bd753ae585fb426e90f77fac88d6f1294c25a913e255fcb4ada`;
adapted `content/zeta.js` is
`47db6902283a6802e49b8ccfd296e0fff8a446db28d8583e39fbb6aa14922f23`.

From the Zeus project root, when the adjacent Liminal repo is present:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File zeus/scripts/check-liminal-qa-source.ps1
# Intentionally refresh *only after* reviewing source changes and version:
# powershell -NoProfile -ExecutionPolicy Bypass -File zeus/scripts/check-liminal-qa-source.ps1 -Refresh
```

Source-static verification (no live site or native playback) includes a
callback-only runtime simulation with missing `storage.onChanged`:

```powershell
node --test zeus/tests/liminal-qa-extension.test.mjs
Get-ChildItem zeus/liminal-qa-extension/content/*.js,zeus/liminal-qa-extension/lib/*.js | ForEach-Object { node --check $_.FullName }
```

The extension is installed from its committed Zeus folder, so it remains
testable when the Liminal parent checkout is unavailable. Re-installing or
updating from a changed folder must go through the browser's normal review.
No native success, advertisement elimination, DRM safety, or YouTube Slow
elimination is claimed by this source integration.
