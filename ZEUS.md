# Zeus Browser

**正本（必読）:** [UIデザイン・画像](docs/zeus/DESIGN_CANONICAL_V1.md)
／[製品目標・Chrome互換の定義](docs/zeus/PRODUCT_NORTH_STAR_V1.md)

**初期のUI変更:** [v1.2 浮遊モーション／Full HD検収](docs/zeus/DESIGN_AMENDMENT_V1_2.md)
（1920×1080を主画面、元の1672×941を参照画像として維持）。

**承認済み動きの仕様:** [v1.3 小型UIと数式的な個別モーション](docs/zeus/DESIGN_AMENDMENT_V1_3.md)。

**UI調整:** [v1.4 操作UIサイズスライダー・将来の効果音](docs/zeus/DESIGN_AMENDMENT_V1_4.md)。
**承認済み標準UI:** [v1.5 荘厳な意匠（Olympian Poise）](docs/zeus/DESIGN_AMENDMENT_V1_5.md)
（デフォルトON。今後の全Zeus所有画面へ適用。現在はネイティブの第一段階まで）。
**ネイティブ実機の第一段階:** [v1.5 Windows QA統合・画面検証](docs/zeus/NATIVE_UI_MIGRATION_V1_5_20261113.md)
（新規タブ・ライト／ダーク・検索・Work入口を実機検証。全画面の意匠統一は未完了）。
**タブ操作のUX方針:** [上部タブ/アドレス欄の常時表示とZeusブランド統一](docs/zeus/UX_ALWAYS_VISIBLE_TABS_V1.md)。
左端ホバーをタブ操作の必須条件にしない。GitHub等のショートカット遷移後も上部UIを残す。
**Windowsタイトルバー・検索体感・内部画面:** [11/14の実装／実機検証](docs/zeus/WINDOW_CHROME_UX_20261114.md)。
**検索速度Astra再調査:** [前回上限中断からの再実行手順](docs/zeus/ASTRA_SEARCH_PERF_RERUN_20261114.md)
／[ネイティブ計測準備と未確定仮説](docs/zeus/SEARCH_PERFORMANCE_RECOVERY_20261114.md)。
**Liminal統合第1段階:** [Prime Video・Zeta専用MV3をZeusの隔離QAに導入する手順](docs/zeus/LIMINAL_BLOCKER_INTEGRATION_20261114.md)
（YouTubeはZephium純正native blockerのまま。広告除去・Slow・動画品質の実機合格は未確認）。
**製品目標:** [Google/YouTubeログインとZeus内パスワード保存](docs/zeus/IDENTITY_AND_PASSWORD_TARGET.md)。

**将来の差別化:** [Work継承 + 汎用Native Developer Agent](docs/zeus/NATIVE_DEVELOPER_AGENT_TARGET.md)
（Liminal非依存、1タブread-only観測から段階導入、未実装）。

**長期保守の正本:** [AI主体のZephium上流追従・長期保守](docs/zeus/MAINTENANCE_STRATEGY_V1.md)。
StackMarshalを導入しPhase Aローカル監査から開始。自動マージ・公開は無効。

**Windows初回ビルド記録:** [Rust/Cargo導入とnative検証の現状](docs/zeus/WINDOWS_NATIVE_BOOTSTRAP_20261113.md)
（MSVC/CFG維持。ASCIIのCargoビルド出力先でWindowsネイティブ起動・閲覧PASS）。

**UIライブラリとデザイントークン：**
[UI OSS運用](docs/zeus/UI_STACK_AND_REFERENCES.md) ／
[Figmaデザインシステム](docs/zeus/FIGMA_DESIGN_SYSTEM.md)。

![Zeus UI正本](docs/zeus/assets/zeus-ui-reference-original.png)

**Zeus** は [Zephium](https://github.com/zephium-browser/Zephium) をforkし、既存の **Liminal Shield** のサイト別対策を組み込む独立ブラウザプロジェクトです。新たなWebエンジンは作りません。

ZephiumのRust/Tauri、Windows WebView2、ネイティブblocker、タブ、プロファイル、拡張機能ランタイムを再利用します。

## 独立Git

- 開発ブランチ：zeus/main。本家remote：upstream（fetch専用）。
- 親Liminal repoでは Zeusproject/ をGit対象外にする。
- upstreamのMPL-2.0履歴・第三者NOTICEは保存。
- **Zephiumの名前・ロゴをZeusに再利用しない。**

## 方針

1. **native product first（2026-11-14更新）**：Liminalの検証済みサイト別対策はZeus内蔵のRust/WebView2 blocker adapterとして提供し、通常利用者に拡張機能の追加インストールを要求しない。既存MV3は互換QA・比較用のみに残す。実行境界・サイト別停止・画質/DRMはネイティブ側で管理する。
2. **サイト別資産**：Prime Video・Twitch・Zeta・Abema・TVerを優先。YouTubeのv90単独移植は2広告＋SlowでNO-GO。
3. **Zeus独自UI**：アイコン・Tauri identifier・プロファイル・アップデータを段階的に新ブランドへ分離。
4. **DRMと安全**：Prime本編の正常再生、A/V一致、画質、YouTube広告・Slow・警告を別々に検収。

## 開発文書

- [開発契約](zeus/PROJECT_CHARTER.md)
- [Liminal移植資産](zeus/liminal-assets.json)
- [拡張/DRM検収](zeus/COMPATIBILITY_GATES.md)
- [内蔵広告対策への移行・実機検収](docs/zeus/NATIVE_SITE_ADBLOCK_MIGRATION_20261114.md)
- [Zeus UI・商標](zeus/BRANDING.md)
- [上流追跡とライセンス](zeus/UPSTREAM_LICENSE.md)

ローカル資産監査（ファイルをコピーせず、コードハッシュのみ計算）：

    node zeus/scripts/audit-foundation.mjs --check
    node zeus/scripts/audit-foundation.mjs --snapshot
    node --test zeus/tests/audit-foundation.test.mjs

snapshotはGit追跡外のzeus/reportsに保存します。ログ、gzip、ユーザー情報は対象外。

**現段階ではGit fork、移植設計、独立Svelte UIプレビューまで。**
プレビューは `corepack pnpm -C frame run zeus:preview` で起動できます。
Zeus名の実行バイナリ、全UIブランド変更、Liminalコード移植、Windows
ネイティブビルドと実機試験は未完了です。上流UIにはZephiumブランドが
残るため、配布不可です。
