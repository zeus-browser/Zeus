# Zeus acceptance gates

**互換性の正本：** [PRODUCT_NORTH_STAR_V1](../docs/zeus/PRODUCT_NORTH_STAR_V1.md)。
Web描画（Edge Chromium系WebView2）、Chrome拡張API、一般ブラウザ操作、
Google独自サービスを混同しない。WebView2採用はChrome完全互換を意味しない。

**G0 upstream baseline**：Windows x64、Rust、Node >=24.18、pnpm 11.17、C++ Build Tools、WebView2。未変更Zephiumでinstall/build/QAを通す。

**G1 Chrome拡張互換**：ZephiumのWindows拡張実装を使うが完全互換とは宣言しない。Liminal MV3で以下のAPIを個別テスト：

| 対象 | 判定 |
|---|---|
| MAIN / ISOLATED | document_start、SPA、サイト権限 |
| DNR | ルール優先順位とnative blockerとの干渉 |
| scripting | 登録/解除と重複注入 |
| proxy | Twitch PACと画質への影響 |
| debugger | 観測権限と対象tab |
| offscreen/downloads/storage | 保存・権限・再起動 |
| サードパーティ拡張 | 機能別にDark Reader / Bitwarden等を検証 |

入口：docs/windows-extension-qa.md、docs/extension-release-scope.md、crates/zephium-webext-windows/README.md。

**G2 サイト**：PrimeのDRM本編とA/V・画質、Twitchの遅延と画質、Zeta/Abema/TVerの現行仕様、YouTubeのSlow/広告を別々に比較。v90のZephium scriptlet-onlyはNO-GO。

**G3 配布**：独自Zeusアイコン/UI、Tauri identity、プロファイル、アップデート、署名、ライセンスと商標確認。Zephiumの名前/ロゴの権利はMPL-2.0に含まれない。

**G4 安定性**：cold/warm、URL直行/ホーム/SPA、正しいA/V、DRM、広告、警告、停止、CPU/RAMを検証。
