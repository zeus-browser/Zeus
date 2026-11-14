# Zeus 開発契約

**製品仕様の正本：**
[UI](../docs/zeus/DESIGN_CANONICAL_V1.md) と
[製品・互換性](../docs/zeus/PRODUCT_NORTH_STAR_V1.md)。
Chromeの実用互換を目指すが、RustでBlink/V8から再開発するのではない。
見た目はユーザー提示の幾何学・淡色・細線のZeus独自UIから逸脱禁止。

Zephiumのブラウザ資産とLiminalのサイト固有対策を組み合わせ、**最小の追加実装で最大限の実測性能と互換性**を目指す。

| 資産 | 正本 | Zeusの方針 |
|---|---|---|
| Rust/Tauri/WebView2、タブ、履歴、拡張実行 | Zephium | forkで継承 |
| Prime/Twitch/Zeta/Abema/TVer | Liminal | ネイティブ標準機能へ移植済み（実サイトの機能・品質合格は別途検収）。MV3は比較QA用 |
| YouTube・失敗履歴 | Liminal | v90 NO-GOから継続 |
| blocker・サイト別例外 | Zephium + Zeus | Rust保護境界を守る |
| UI・ブランド・更新/配布 | Zeus | 独立実装 |

Liminalは独立研究repoとして継続。Zeusは開発時にコードをread-only参照できるが、配布物は親のローカルパスへ依存しない。

**将来の独自機能:** Zephium Workを捨てずに継承し、汎用の
[Native Developer Agent](../docs/zeus/NATIVE_DEVELOPER_AGENT_TARGET.md)
をWork内の専門診断ツールとして追加する。Liminal専用化・raw CDPの無制限開放は禁止。
Zeus実機のブラウザ基礎機能・認証を先に検証する。

**AI主体の長期保守（承認済み）:**
[MAINTENANCE_STRATEGY_V1.md](../docs/zeus/MAINTENANCE_STRATEGY_V1.md)。
エンジン更新はMicrosoft WebView2 Evergreenへ委任し、Zeusは
Zephium上流追従・独自機能・Windows実機互換を維持する。
ZMAはユーザー向けWork/Developer Agentとは独立し、重要権限・配布の
無審査マージは禁止する。ブラウザ実機の検証を優先する。

**P0 ベースライン**：先に未変更ZephiumをビルドしWindows QAを行う。
**P1 内蔵Nativeサイト別保護（オーナー更新2026-11-14）**：Liminal資産をZeus標準のRust/WebView2 blockerへ最小移植。Chrome拡張機能の追加導入を製品利用の前提にしない。サイトとプロファイルを限定し、現行の保護ON/OFF・サイト停止・ネットワーク/動画整合性を守る。
**P2 拡張互換QAは補助**：既存Liminal MV3は構造検証・差分評価・比較用に保管。MAIN/ISOLATED、DNR、proxy、debugger、offscreen、storage、scriptingの未確認APIを本体動作の前提にしない。WebView2で未検証の挙動を成功宣言しない。
**P3 独自UI・配布**：テーマ、アイコン、Zeus固有bundle ID、Windows NSIS `.exe` インストーラー、署名、更新をZeusへ移行（[配布計画](../docs/zeus/WINDOWS_INSTALLER_RELEASE_PLAN_20261114.md)）。
**P4 比較試験**：本物の映像/音声、DRM、広告、Slow、画質、CPU/RAMをcold/warm/SPA別に検証。

**停止条件**：誤映像・音声、DRM再生不能、画質劣化、警告、認証漏洩、他サイト退行、ライセンス違反。
Chromium自作、Chrome全APIの無根拠な完全互換宣言、無断実機試験、Zephiumの商標資産の流用はスコープ外。
