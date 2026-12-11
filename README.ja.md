<div align="center">
  <img src="desktop/icons/icon.png" width="112" height="112" alt="Zeus Browser" />
  <h1>Zeus Browser</h1>

  <p><strong>人間のためのブラウザ。AI による研究のための基盤。</strong></p>

  <p><sub>Built for humans. Engineered for AI-driven research.</sub></p>

  <p>
    <a href="https://github.com/zeus-browser/Zeus/releases/latest"><img src="https://img.shields.io/github/v/release/zeus-browser/Zeus?include_prereleases&label=release&color=1c212b" alt="Latest release" /></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-MPL--2.0-8c5b2b" alt="License: MPL-2.0" /></a>
    <img src="https://img.shields.io/badge/platform-Windows%20x64-4b5260" alt="Platform: Windows x64" />
    <a href="https://github.com/Soph1yzzz/zeus-youtube-sabr-study"><img src="https://img.shields.io/badge/YouTube%20SABR%20Study-16%20Exp%20%2F%20110%20Trials-0284C7" alt="YouTube SABR Study" /></a>
    <a href="https://github.com/Soph1yzzz/zeus-chatgpt-web-slowdown-study"><img src="https://img.shields.io/badge/ChatGPT%20Lag%20Study-31%20Live%20Trials-059669" alt="ChatGPT Input Lag Study" /></a>
  </p>

  <p>
    <a href="./README.md">English README</a> ·
    <a href="https://github.com/zeus-browser/Zeus/releases/latest">ダウンロード (Windows x64)</a> ·
    <a href="#4-実証研究の成果一次資料ベース">研究実績</a> ·
    <a href="#7-公開版と内部研究版の機能境界">公開版 vs 研究版</a> ·
    <a href="#ソースからのビルドwindows-x64">ビルド手順</a> ·
    <a href="https://github.com/zeus-browser/Zeus/issues">不具合報告</a>
  </p>
</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/zeus-dark.jpg" />
    <img src=".github/assets/zeus-light.jpg" alt="Zeus Browser — Editorial Oil & Quiet Glass UI（ライト／ダーク自動切替）" width="960" />
  </picture>
</p>

---

**Zeus** は、**Rust + Tauri v2 + Microsoft Edge WebView2（Evergreen Chromium）** を基盤に [Zephium](https://github.com/zephium-browser/Zephium) からフォーク・再設計したオープンソースの Windows 向けデスクトップブラウザです。

Zeus は 2 つの目的を一体で設計しています：

1. **日常のブラウザとして**: ネイティブ広告・トラッカーブロック、常設 76px トップバーの静謐な UI（*Editorial Oil & Quiet Glass*）、署名付きアプリ内自動アップデートを備えた高速な Windows ブラウザ。
2. **AI 駆動型 Web 研究基盤として**: AI エージェント自身が実ブラウザの内部状態を直接観測し、仮説生成・制御介入・対照実験・反証・証拠保存を反復できる実験環境。そこで得た実証知見をブラウザ本体の改善へ還元します。

---

## 1. 設計思想と開発目的

従来のブラウザは人間の閲覧と手動 DevTools 操作を前提に作られています。複雑な商用 Web プロトコルやレンダリング遅延の原因を究明しようとすると、都度スクリプト・外部プロキシ・手動 HAR 書き出し・別ノートを繋ぎ合わせる必要がありました。

Zeus は **「AI を主たる観測・実験アクターとみなす（AI-First Observability）」** 設計思想を採っています：

- **場当たり的なヒューリスティックより、忠実な内部観測**: ゼロ・不在・未観測／失敗を明確に区別した構造化テレメトリを AI へ直接公開し、推測ではなく実測で判断できるようにする。
- **最適化の前に因果検証と反証**: 再生遅延や入力ラグを検証可能な仮説として扱い、棄却された仮説もそのまま記録。因果が裏付けられた非破壊の対策だけを一般配布版へ反映する。
- **実証済みの事実だけを語る**: 「世界初」や他ブラウザに対する普遍的優位性といった未検証の主張は行いません。ネイティブ制御・CDP 計測・証拠台帳を 1 つのブラウザに統合した実装と、公開済みの再現可能な研究実績そのものが差別化要素です。

---

## 2. AI Native QA Bridge と MCP 連携の仕組み

```text
┌─────────────────────────────────────────────────────────────────────────┐
│  AI エージェント / 研究オーケストレーター (GPT, Neon / Claude, Codex 等)  │
└──────────────────┬───────────────────────────────────┬──────────────────┘
                   │ 外部 MCP 接続 (Work)               │ ローカル Owner QA MCP Bridge
                   │ (公開版・研究版で利用可)           │ (内部研究ビルド専用)
┌──────────────────▼───────────────────────────────────▼──────────────────┐
│  Zeus Rust コア (zephium-core / zephium-app / zephium-engine / desktop) │
│  - タブ・プロファイル・ナビゲーションの権威状態管理                       │
│  - 内蔵 adblock-rust エンジン＋サイト別アダプタ（試行単位で切替可能）      │
│  - スコープ限定 CDP 取得 (UMP バイナリ, JSON, SelectorStats, GC, LoAF)   │
│  - 交互 A/B 実験ランナー＋SQLite 研究台帳 (qa-research.db)               │
└──────────────────────────────────┬──────────────────────────────────────┘
                                   │ Native Win32 / COM
┌──────────────────────────────────▼──────────────────────────────────────┐
│  Microsoft Edge WebView2 (Evergreen Chromium / Blink / V8)              │
│  - プロファイル分離された実ブラウザ描画・DRM / 映像再生                   │
└─────────────────────────────────────────────────────────────────────────┘
```

内部研究ビルド（`zeus-native-qa`）に搭載された **Native QA Bridge** は、ローカル MCP 経由で以下の 7 つの研究機能を統合提供します（詳細：[`ZEUS_QA_METHODOLOGY.md`](https://github.com/Soph1yzzz/zeus-youtube-sabr-study/blob/main/ZEUS_QA_METHODOLOGY.md)）：

1. **生バイナリ＆レンダラ内部状態の直接観測**: `application/vnd.yt-ump` バイナリ応答、API JSON ペイロード、`Performance.getMetrics`、`Memory.getDOMCounters`、`HeapProfiler.collectGarbage`、LoAF、`SelectorStats` / `StyleRecalcInvalidationTracking` のネイティブ CDP 取得。
2. **試行単位のネイティブ広告ブロック層アブレーション**: プロファイル汚染や外部プロキシなしで、ブラウザ内部の Rust/C++ ネットワーク遮断・document-start スクリプトレット・コスメティックフィルタを 1 呼び出しで切替（`baseline_default` / `no_network_block` / `no_scriptlets` / `raw_mode`）。
3. **決定論的な交互 A/B・多群介入ランナー**: 一時フック・遮断ルールの確実なクリーンアップを伴う対照実験実行。
4. **交絡要因の自動監査**: `visibility_confounded`、`clock_skew_ms`、`timed_out` 状態、および `build_id` / `filter_set_version` の自動記録。
5. **永続 SQLite 研究台帳**: `v_runs` / `v_events` / `v_blobs` / `v_hypotheses` / `v_evidence` により、支持された仮説だけでなく棄却した仮説も追跡保存。
6. **異種モデル間の状態ハンドオフ**: SQLite 台帳とサニタイズ済み引き継ぎログを介したマルチモデル協業（例：`GPT → Neon → GPT 査読`）。
7. **第三者再現パッケージ出力**: 匿名化試行データ・サニタイズ済みバイナリ・独立検証スクリプト・SHA-256 マニフェストを出力し、Zeus なしで全統計を再計算可能。

---

## 3. AI による閉ループ型の研究ワークフロー

```text
  ┌──────────────┐     ┌──────────────┐     ┌──────────────────┐
  │ 1. 観測      │────▶│ 2. 仮説生成   │────▶│ 3. 制御介入       │
  │ CDP / DOM /  │     │ 反証可能な    │     │ 内蔵フィルタ層・  │
  │ 生バイナリ   │     │ 因果仮説を立案 │     │ フックを切替      │
  └──────▲───────┘     └──────────────┘     └────────┬─────────┘
         │                                           │
  ┌──────┴───────┐                          ┌────────▼─────────┐
  │ 5. 証拠保存   │◀─────────────────────────│ 4. 検証・反証     │
  │ SQLite 台帳  │                          │ 交互 A/B 対照実験 │
  │ + SHA-256    │                          │ 誤仮説を明示棄却  │
  └──────────────┘                          └──────────────────┘
```

人間による研究方針の指示と品質ゲートのもと、AI エージェントが実ブラウザ上で上記ループを自律反復します。手動の DevTools HAR 書き出しや 16 進デコード、手作業転記を排し、棄却記録を含めて再現可能な形で残します。

---

## 4. 実証研究の成果（一次資料ベース）

以下の数値はすべて公開済みの一次研究リポジトリから引用しています。**研究環境での制御介入結果は実験条件下での計測値であり、公開配布版の性能保証ではありません。**

### 実証 1: YouTube SABR/USDAI 再生開始遅延の因果分析
- **リポジトリ**: [`Soph1yzzz/zeus-youtube-sabr-study`](https://github.com/Soph1yzzz/zeus-youtube-sabr-study)（`v2.1.3`） · **手法記録**: [`ZEUS_QA_METHODOLOGY.md`](https://github.com/Soph1yzzz/zeus-youtube-sabr-study/blob/main/ZEUS_QA_METHODOLOGY.md)
- **実験条件・範囲**: **16 実験・110 試行**（ログイン 49 試行＋ログアウト 61 試行）、`www.youtube.com`（`gl=JP`, `hl=ja`, Windows 11 WebView2, `2026-12-08`）。
- **反証記録**: 先行フェーズ（`H1–H15`）で **10 件の仮説を明示棄却**（別途 SQLite 台帳上の 3 件の反証を二重計上せず独立管理）。手動 HAR 書き出し・手動バイナリ解析ゼロ。
- **主要結果**: 検証した介入条件下で、動画本編の再生開始時間の中央値が **5,098 ms → 1,272 ms（75.1% 短縮）**。

<details>
<summary>実験結果・統計検定の詳細</summary>

- **主な実証結果（3 層因果モデル）**:
  - **無改変 `raw_mode` との構造一致**: 広告ブロック無しの `raw_mode` でも同一の `105B UMP` 待機（`4,000 / 8,800 / 12,000 ms`）が返却され、総広告長ではなく実質必須視聴時間に応じて変化することを確認。`#movie_player` の `onSnackbarMessage` は `baseline`（`adShowing = 0`）で `100%` 発火、`raw_mode`（`adShowing = 1`）で `0%`。
  - **実行時フリークエンシーキャップの可逆検証（Exp 14–15）**: 静的 `adPlacements` の存在だけでは遅延は確定せず、広告視聴後のクールダウン中は `105B UMP` が抑制され、時間経過で再発することを同一動画上で可逆検証。
  - **事前リクエスト `eAFgAQ` 介入の定量評価**: `/youtubei/v1/get_watch` への `playerRequest.params = "eAFgAQ"` 付与により、非キャップ 4 象限 SPA 群で `0/30` 反例（Exp 4+7、Fisher $p = 6.99 \times 10^{-8}$）、収益化動画 SPA `content_start_ms` 中央値が **`5,098.0 ms → 1,272.0 ms`**（`-75.1%`, Mann-Whitney $p = 4.12 \times 10^{-4}$、クラスタ対応中央値 `-3,815.75 ms`, Wilcoxon $p = 0.03125$）。Exp 16 で同一ビルド・ログイン状態での再現も確認（`5,335.0 → 1,032.0 ms`, `-80.7%`, `105B UMP` `0/3`）。
  - **広告インプレッション偽装ゼロ**: 偽の広告視聴報告や広告テレメトリ改ざんは一切行いません。

</details>

### 実証 2: ChatGPT Web 入力遅延の因果分析
- **リポジトリ**: [`Soph1yzzz/zeus-chatgpt-web-slowdown-study`](https://github.com/Soph1yzzz/zeus-chatgpt-web-slowdown-study)（`v1.2.0`）
- **実験条件・範囲**: **31 試行**（事前登録 6 ラウンド×5 条件のベースライン基準・順序カウンターバランス 2×2 要因実験＋最終復元、`liveDom = 3,401–3,403`、`:has()` ルール `901` 件、同一 `a` + `Backspace` 往復サイクル）、`chatgpt.com`（Windows 11 WebView2 / Zeus QA ハーネス）。
- **主要結果**: 原因特定のための介入で、スタイル再計算時間の中央値が **736.5 ms → 7.5 ms（99.0% 削減）**、往復入力レイテンシが **1,065.0 ms → 248.5 ms（76.7% 短縮）**。

<details>
<summary>実験結果・統計検定の詳細</summary>

- **主な実証結果**:
  - **CSS `:has()` と ProseMirror `scrollToSelection` の因果分離**: 全 5 条件の Friedman 検定（$n = 6$ ラウンド）で `RecalcStyleDuration` $\chi^2 = 20.667, p = 0.000369$、`Cycle Latency` $\chi^2 = 20.267, p = 0.000442$。
  - `901` 件の `:has()` ルールを無効化した介入群（`Arm B`）では `RecalcStyleDuration` が **`-99.0%`**（`736.5 → 7.5 ms`）、往復入力レイテンシが **`-76.7%`**（`1,065.0 → 248.5 ms`）低下。一方、無関係な CSS `901` 件を無効化した対照群（`C_ctrl`）は `530.1 ms` に留まった。
  - **2×2 要因分解**: CSS `:has()` 主効果 **`662.2 ms`** に対し、ProseMirror `scrollToSelection`（同期レイアウト読取 API 5 種を抑制）の主効果は **`64.7 ms`**、超加法的交互作用が **`+130.9 ms`**（いずれも `RecalcStyleDuration`）。
  - **SPA Keep-Alive 蓄積の可逆検証**: 非表示ルートコンテナ 9 個の切り離しで live DOM `-40.7%`（`5,771 → 3,421`）、往復レイテンシ **`-20.3%`**（`888 → 708 ms`）、再接続で `769 ms` へ再悪化。
  - *適用範囲の注記*: `:has()` ルールの破壊的無効化は原因特定のための研究用介入であり、公開版ブラウザには搭載していません（公開版では非破壊の描画最適化のみを適用しています）。

</details>

---

## 5. 一般ユーザー向けの利便性

研究基盤としての裏付けを、日常使いの軽快なブラウザ体験へ落とし込んでいます：

- **Rust ネイティブコア**: タブ管理・プロファイル分離・アドレス権威投影・広告ブロックを Rust で直接処理。
- **広告・トラッカーブロック内蔵**: `adblock-rust` に加え、YouTube / Twitch / ABEMA（VOD・ライブ HLS / MPEG-DASH）/ TVer / Prime Video（Amazon 16 地域 TLD 対応）/ Spotify 向けサイト別アダプタを内蔵。サイト単位の一時停止もワンクリック。
- **Editorial Oil & Quiet Glass UI**: 常設 76px トップバー（タブ＋アドレス欄＋ナビゲーション）、ライト（*Dawn Parchment*）／ダーク（*Storm Slate*）テーマ、アドレス欄直結の予測ドロップダウン、滑らかなフルスクリーン遷移。
- **Work ワークスペース＆標準 MCP 接続**: 外部 MCP サーバーと連携できる Work 機能を内蔵。
- **署名付きアプリ内自動アップデート**: GitHub Releases（`latest.json`＋`minisign` 署名検証）を自動チェックし、トップバーの **「更新」** ボタンからワンクリックで再起動更新。

---

## 6. 権限管理・セキュリティ・プライバシー

- **厳格な ID・プロファイル分離**: 公開版（`app.zeus`）・内部 QA 研究版（`app.zeus.native-qa`）・上流 Zephium（`app.zephium`）はアプリ ID・データ保存先・WebView2 プロファイル・OS 登録が完全に分離されています。
- **ハードなセキュリティ境界**: Cookie・パスワード・認証トークン・決済操作は保護対象として遮断。診断／Work 機能では明示的なユーザー同意、タブ／ドキュメント単位のスコープ固定、即時失効可能なリース管理を強制します。
- **更新パッケージの暗号署名検証**: すべてのアップデートは Zeus 専用の `minisign` 公開鍵で検証されたもののみ適用されます。
- **セキュリティ機構の迂回なし**: Microsoft WebView2 Evergreen のセキュリティ更新および DRM / 映像再生パイプラインを維持し、OAuth 迂回のための UA 偽装などは行いません。

---

## 7. 公開版と内部研究版の機能境界

一般ユーザー環境の安全性と軽量性を守るため、研究用の低レベル計測・介入機能はコンパイル時フィーチャー（`zeus-native-qa`）で厳格に分離されており、**公開インストーラー（`zeus-native-product`）には含まれません**：

| 機能 | 公開インストーラー版 (`app.zeus`) | 内部研究ビルド (`app.zeus.native-qa`) |
| :--- | :---: | :---: |
| 日常ブラウジング・Editorial UI・トップバー＆アドレス欄候補 | 搭載 | 搭載 |
| 内蔵広告・トラッカーブロッカー＋サイト別アダプタ | 搭載 | 搭載 |
| GitHub Releases 署名付き自動アップデート＋トップバー更新ボタン | 搭載 | 無効（隔離 QA） |
| Work ワークスペース＆標準外部 MCP サーバー接続 | 搭載 | 搭載 |
| **Owner Native QA MCP Bridge**（ローカル CDP 計測サーバー） | **非搭載** | 搭載 |
| **生バイナリ CDP 取得・試行単位アブレーション・SQLite 研究台帳** | **非搭載** | 搭載 |
| **破壊的な因果診断プローブ**（`:has()` 剥離・`eval_js` 等） | **非搭載** | 明示許可の QA のみ |

---

## インストール方法（Windows 10 / 11 x64）

### 1. インストーラーのダウンロードと実行
1. [**Releases**](https://github.com/zeus-browser/Zeus/releases/latest) ページを開きます。
2. **`Zeus_1.0.0_x64-setup.exe`** をダウンロードします（ユーザー単位の NSIS インストーラーのため、管理者権限は不要です）。
3. `.exe` をダブルクリックしてインストールします。スタートメニューおよび「インストールされているアプリ」に登録され、Chrome や Edge など他ブラウザの設定を汚さず通常通りアンインストールできます。

> **動作要件**: Microsoft Edge WebView2 Runtime（Evergreen）。Windows 11 および多くの Windows 10 環境には標準搭載されています。

### 2. 初回起動時の Windows SmartScreen 警告について
Zeus v1.0 は個人開発のリリースであり、有償の商用コード署名証明書を付与していないため、初回実行時に **「Windows によって PC が保護されました」** という警告が表示されます。

1. **「詳細情報」** をクリック
2. **「実行」** をクリック

### 3. ダウンロードファイルの改ざん確認（SHA-256）
各リリースのリリースノートにインストーラーの SHA-256 ハッシュを記載しています。PowerShell で以下を実行して一致を確認できます：

```powershell
Get-FileHash -Path "$env:USERPROFILE\Downloads\Zeus_1.0.0_x64-setup.exe" -Algorithm SHA256
```

---

## ソースからのビルド（Windows x64）

必要環境: Rust ツールチェーン（`rust-toolchain.toml`）、Node.js（`.node-version`）、pnpm、Visual Studio 2022 Build Tools（x64 MSVC）。

```powershell
# フロントエンド依存関係のインストール
pnpm install --frozen-lockfile

# 内部 QA / 研究ビルド（app.zeus.native-qa）
powershell -ExecutionPolicy Bypass -File .\scripts\zeus\build-native-adblock-qa.ps1 -Optimized

# 署名付き Stable NSIS インストーラー（app.zeus、各自の minisign 鍵が必要）
powershell -ExecutionPolicy Bypass -File .\scripts\zeus\build-zeus-installer.ps1
```

---

## 現時点の制限事項（v1.0）
- **Windows x64 専用**です。
- **Google / YouTube の WebView2 ログイン**: Google 側の OAuth ポリシーにより、一部のログインフローが制限される場合があります（セキュリティ境界を迂回する UA 偽装等は行いません）。

## 不具合報告・フィードバック
不具合やサイト互換性の問題を見つけた場合は、[**Issues**](https://github.com/zeus-browser/Zeus/issues) から Zeus のバージョン（**設定 → このアプリについて**）、Windows バージョン、対象 URL、再現手順をお知らせください。

## クレジット・ライセンス
- 制作・発行: **Soph1yzzz**
- [Zephium](https://github.com/zephium-browser/Zephium) をベースに [MPL-2.0](LICENSE) の下で開発しています。サードパーティライセンスおよびフィルタリストの著作権表示はインストールパッケージに同梱されています。
