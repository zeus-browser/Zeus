# Zeus acceptance gates

**互換性の正本：** [PRODUCT_NORTH_STAR_V1](../docs/zeus/PRODUCT_NORTH_STAR_V1.md)。
Web描画（Edge Chromium系WebView2）、Chrome拡張API、一般ブラウザ操作、
Google独自サービスを混同しない。WebView2採用はChrome完全互換を意味しない。

**G0 upstream baseline**：Windows x64、Rust、Node >=24.18、pnpm 11.17、C++ Build Tools、WebView2。未変更Zephiumでinstall/build/QAを通す。

**G1 日常ブラウザ操作／G1a 認証・パスワード**：タブ・検索・履歴・ブックマーク・ダウンロード・キーボード操作・DevTools・プライベートプロファイル、OS保護されたローカル認証情報とGoogle/YouTubeサイトログインを別々に実機検収する。埋め込みWebView2のOAuth制約を回避目的のUA偽装でごまかさない。

**G2 Chrome拡張互換**：ZephiumのWindows拡張実装を使うが完全互換とは宣言しない。Liminal MV3で以下のAPIを個別テスト：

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

**G3 サイト**：PrimeのDRM本編とA/V・画質、Twitchの遅延と画質、Zeta/Abema/TVerの現行仕様、YouTubeのSlow/広告（初回と途中）を別々に比較。v90のZephium scriptlet-onlyはNO-GO。

**G4 デザイン**：承認済みZeus v1.5に沿って新規タブ・タブ欄・各管理画面・Workを実機スクリーンショットで比較。サイトやDRM映像には装飾を重ねない。

**G5 配布**：独自Zeusアイコン/UI、Tauri identity、プロファイル、アップデート、署名、ライセンスと商標確認。Zephiumの名前/ロゴの権利はMPL-2.0に含まれない。

**G6 Work + Native Developer Agent**：既存Zephium WorkのWindows実機動作を監査し、認証とUIの前提条件をクリアした後、独立した許可付き1タブのread-only診断から開発する。仕様は [NATIVE_DEVELOPER_AGENT_TARGET.md](../docs/zeus/NATIVE_DEVELOPER_AGENT_TARGET.md)。現時点でZeus独自Agentは **NOT_IMPLEMENTED / NOT_TESTED**。

**G7 ZMA**：read-onlyローカルGit・ロックファイル・CI監査を第一段階とする。自動マージ・署名・Stable公開は明示的な別承認まで無効。[MAINTENANCE_STRATEGY_V1.md](../docs/zeus/MAINTENANCE_STRATEGY_V1.md)。

**全ゲートに共通する安定性**：cold/warm、URL直行/ホーム/SPA、正しいA/V、DRM、広告、警告、停止、CPU/RAMを検証する。旧表の「G4 安定性」はG4デザインと番号が競合していたため、ここに統合する。コードベースの存在、オフラインテストPASSと実機合格は分ける。
