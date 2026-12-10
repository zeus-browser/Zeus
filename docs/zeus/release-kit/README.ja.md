<div align="center">

# Zeus Browser

**Rust × WebView2 で構築した、高速・静謐な Windows 向けネイティブブラウザ（広告ブロック内蔵）**

[English README](./README.md) · [最新版をダウンロード (Windows x64)](https://github.com/Soph1yzzz/Zeus/releases/latest) · [不具合報告 (Issues)](https://github.com/Soph1yzzz/Zeus/issues)

</div>

---

<!--
  スクリーンショットを撮影したら assets/zeus-hero.png を配置してコメント解除してください:
  ![Zeus Browser スクリーンショット](./assets/zeus-hero.png)
-->

## 概要

**Zeus** は、**Rust + Tauri v2 + Microsoft Edge WebView2（Chromium Evergreen）** をベースに構築した Windows 向けデスクトップブラウザです。[Zephium](https://github.com/zephium-browser/Zephium) を土台とし、独自のミニマル UI・内蔵広告ブロッカー・体感速度を重視した最適化を組み込んでいます。

- **Rust ネイティブコア**: タブ管理・プロファイル分離・ナビゲーション制御・コンテンツブロッカーを Electron ではなく Rust で直接制御。
- **広告・トラッカーブロック内蔵**: フィルタリストに加え、主要動画・配信サイト（YouTube / Twitch / ABEMA / TVer / Prime Video / Spotify）向けのサイト別アダプタを内蔵。サイト単位の一時停止もワンクリック。
- **Editorial Oil & Quiet Glass UI**: 常に視認できる 76px のトップバー（タブ＋アドレス欄＋ナビゲーション）、ライト（*Dawn Parchment*）／ダーク（*Storm Slate*）テーマ、アドレス欄直結の予測ドロップダウン、滑らかなフルスクリーン遷移。
- **パフォーマンス最適化**: YouTube タブ内先読みスワップ、ChatGPT Web の長会話入力遅延を抑える非破壊最適化、待機時サスペンドによる低負荷動作。
- **アプリ内自動アップデート**: GitHub Releases（`latest.json`＋`minisign` 署名検証）経由で新バージョンを自動検知し、ツールバーの「更新」ボタンからワンクリックで再起動アップデート。

---

## インストール方法（Windows 10 / 11 x64）

### 1. インストーラーのダウンロードと実行
1. [**Releases**](https://github.com/Soph1yzzz/Zeus/releases/latest) ページを開きます。
2. **`Zeus_1.0.0_x64-setup.exe`** をダウンロードします（ユーザー単位の NSIS インストーラーのため、管理者権限は不要です）。
3. `.exe` をダブルクリックしてインストールします。スタートメニューおよび「インストールされているアプリ」に登録され、通常の Windows アプリと同様にアンインストールできます。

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

## アーキテクチャ

```text
┌───────────────────────────────────────────────────────────┐
│  Zeus ネイティブ UI (Svelte 5 / TypeScript / Quiet Glass)  │
│  - 76px 常設トップバー・アドレス欄直結候補・更新ボタン      │
└───────────────────────────┬───────────────────────────────┘
                            │ 型安全 Tauri v2 IPC (Specta)
┌───────────────────────────▼───────────────────────────────┐
│  Rust コア (zephium-core / zephium-app / zephium-engine)  │
│  - タブ・プロファイル状態管理                              │
│  - 内蔵ブロッカー＆サイト別アダプタ                        │
│  - minisign 署名検証アップデーター・NSIS パッケージング     │
└───────────────────────────┬───────────────────────────────┘
                            │ Native Win32 / COM
┌───────────────────────────▼───────────────────────────────┐
│  Microsoft Edge WebView2 (Evergreen Chromium / Blink / V8)│
│  - プロファイル分離された描画・DRM / 映像再生              │
└───────────────────────────────────────────────────────────┘
```

### 技術スタック
- **コア／ホスト**: Rust, Tauri v2, Win32 / COM (`windows-rs`, `webview2-com`)
- **フロントエンド UI**: Svelte 5 (Runes), TypeScript, Tailwind CSS, Lucide Icons
- **レンダリングエンジン**: Microsoft Edge WebView2 (Evergreen Chromium)
- **配布・自動更新**: NSIS (`currentUser`), `tauri-plugin-updater` (`minisign` 署名)

---

## 現時点の制限事項（v1.0）
- **Windows x64 専用**です（macOS 版は v1.0 の配布対象外です）。
- **Google / YouTube の WebView2 ログイン**: Google 側の OAuth ポリシーにより、一部のログインフローが制限される場合があります（セキュリティ境界を迂回する UA 偽装等は行いません）。
- **配布専用リポジトリ**: このリポジトリは Zeus の公式リリース配布・ドキュメント・Issue 管理用です。

---

## 不具合報告・フィードバック

不具合やサイト互換性の問題を見つけた場合は、[**Issues**](https://github.com/Soph1yzzz/Zeus/issues) から以下の情報と合わせてお知らせください：
- Zeus のバージョン（**設定 → このアプリについて** で確認可能）
- Windows のバージョン
- 対象 URL と再現手順

---

## クレジット・ライセンス
- 制作・発行: **Soph1yzzz**
- [Zephium](https://github.com/zephium-browser/Zephium) をベースに開発しています。サードパーティライセンスおよびフィルタリストの著作権表示はインストールパッケージに同梱されています。
