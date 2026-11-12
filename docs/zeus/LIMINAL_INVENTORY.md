# Liminal Shield → Zeus migration inventory

Source of truth is the **separate** parent Git repository:
`D:\広告ブロッカー`. Do not copy its raw gzip, `.internal-research`,
private exports, `.git`, secrets or Chrome profiles into Zeus.
This is a roadmap, not a claim that an adapter is already ported.

| Site | Liminal source/asset candidates | Evidence and Zeus action |
| --- | --- | --- |
| YouTube | `extension/content/youtube-*`, `extension/lib/youtube-*`, `docs/YOUTUBE_V90_OWNER_ADS_SLOW_AND_BROWSER_DECISION_20261112.md` | **No-go v90:** Zephium JS alone showed two ads and Slow; v89 counted source-labelled repeated loads. Retain upstream native Zephium filter instead of copying v90 blindly. Verify actual A/V identity and popup/quality. |
| Prime Video | `extension/content/prime.js`, `extension/lib/prime*.js`, Prime-owned DNR IDs 120000–120003 | Liminal success previously reported; **WebView2 DRM playback and quality unverified**. Preserve original protected streams; native adaptation needed. |
| Twitch | `extension/content/twitch.js`, `extension/lib/twitch*.js`, `extension/vendor/twitchadsolutions-vaft-37-v051.user.js` | Reported ad removal without quality degradation. Native routing and player lifecycle need a clean port and original vendor license. |
| Zeta | `extension/content/zeta.js`, corresponding site tests | Owner reports success. Verify current live status and implementation before port. |
| ABEMA | `extension/content/abema-vod.js`, site adapter/rules | Owner currently reports success; older records were inconclusive. Treat as **reproducibility pending**, not audited parity. |
| TVer | `extension/content/tver.js`, site adapter/rules | Owner currently reports success; prior research status needs reconciliation. Verify real playback and regional conditions. |
| Spotify | `extension/content/spotify.js`, shared helpers | Existing adapter candidate; no unverified "fully solved" claim. |

## Migration method

1. Index file dependencies, permissions, DNR IDs, content scripts,
   persistence keys and existing offline/live evidence for one site.
2. Check Zephium native blocker/extension adapter first: prefer a
   filter rule/embedded scriptlet over a new page hook.
3. Propose isolated Zeus service/adapter plus explicit controls,
   ownership and rollback. No cross-site import of a site's internals.
4. Reproduce a good current Liminal baseline before writing native code.
   Compare on matching conditions with extension/Zephium/Zeus variants.
5. Do not count owner claims, successful unit tests or source parity
   as proof of real selected playback or DRM compatibility.

Early test cases: normal homepage→video route, address-bar direct
route, playlist/ad sequence, A→B navigation, ad warning, audio/video
sync, first real frame, bitrate/quality, and rollback on failure.
