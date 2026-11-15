# Zeus 検索遅延: Astra 調査中断からの引継ぎ（2026-11-14）

## 状態・証拠の強さ

- **本書は2026-11-14時点の中断記録。** 初回Astra起動ログ `D:\広告ブロッカー\ASTRA_ZEUS_SEARCH_PERF_20261114.log` は利用上限エラーで終了したが、**再実行後のAstra監査は2026-11-14 19:13 JSTに完了した**。最新の判断は [2026-11-15の監査統合](ASTRA_SEARCH_PERF_REVIEW_20261115.md) を参照。本書の「未実施」は作成当時の状態である。
- オーナー観測: Google 検索で Chrome より遅く、映像では約4秒のブランクが見えた。入力から描画までの段階別計時は**未実施**。合成テスト PASS やローディング表示を速度改善の証拠にしない。
- 本ファイルは `docs/zeus/PRODUCT_NORTH_STAR_V1.md` および `WINDOW_CHROME_UX_20261114.md` に従う。URL/presentation trust、認証、セッション分離、権限、コンテンツ描画安全境界は維持する。

## クリティカルパスの確定部分

1. **新規タブの検索欄** `frame/src/features/search/components/NewTabSearch.svelte`: Enter は `surface.submit()` に進む。
2. **候補待ち** `frame/src/features/search/lib/search-surface.svelte.ts`: 完了済みの候補アクションがあれば実行するが、当該検索の最初の結果がまだない場合は `queued` として保留し、`settled` まで待つ。ここには新規タブ→ネイティブ検索初回結果の待ちがある。
3. **検索検索要求** `frame/src/features/search/lib/search-controller.ts`: 入力の coalescing は通常60ms、初回0ms。`desktop/src/lib.rs` の `newtab_search` は actor に `Command::SearchScoped` を dispatch し、補助候補の取得を別途 schedule する。
4. **補助候補** `desktop/src/search_providers.rs`: notes 130ms、remote 60ms から開始、ネットワーク timeout 2s。補助候補は別系統で、これらの値をそのまま検索確定の直列待ち時間と見なしてはいけない。最初の actor 結果がいつ届くか実測が必要。
5. **結果の実行** `search-surface.svelte.ts` の `run()` → `commands.newtabRun` → `desktop/src/lib.rs` の `newtab_run` → actor `RunSearchAction`。新規タブと違い、上部アドレスバーは別の送信経路を持つ。同じ検索条件でも経路ごとに測る。
6. **WebView2 の初画面** `crates/zephium-engine/src/host/navigation.rs`: 認証されたコミットの後、初回プレゼンテーションのネイティブ画面をカバーする。
7. **視覚的ハンドオフ** `crates/zephium-engine/src/platform/windows/paint.rs`: FCP の有無を約32ms間隔で確認し、true 応答後に**二回のタイマー経由**でカバー解除する。1,200msはタイマーの**名目deadline**であり、UIスレッドが混雑する場合まで含めた厳密なwall-clock上限ではない。**固定の1.2秒待機ではない**。ページの実際の読み込みが遅い場合はその間に重なる。FCP未検出による過大なカバー待ちがあるかは未測定。

## 検証する仮説と停止条件

| 優先 | 仮説 | 反証可能な観測 | 次の一手 |
| --- | --- | --- | --- |
| A | 最初のネイティブ検索回答がEnterを待たせる | 新規タブだけ Enter→`newtab_run` が遅い。上部アドレス欄では再現しない | actor側の初回回答を計測し、候補の完成待ちを混同しない |
| B | WebView2初回表示カバーが遅延を主導する | `ZEUS_SEARCH_PERF_TRACE=1` で `paint-cover reason=deadline` が頻発し、実画面が FCP 前に既に描画済み | 画面録画との照合後にだけ解除条件を検証。未計測でタイムアウトを短縮しない |
| C | WebView2作成/ネットワーク/Google側が主因 | Ctrl+L上部バーの直接入力でも同等に遅い。カバー解除直後も未描画 | Chromeとキャッシュ・プロファイル・通信条件を揃えて測る |

判定: 同条件5試行以上を基準に、最初の可視ピクセルと操作可能時刻を比較する。合成テストの件数は効果判定に使わない。候補修正の改善が再現しなければ撤回し、次仮説へ移る。

## 安全な計時の開始

Windows QA を**起動する前**に PowerShell で以下を設定する（QAを再起動して適用）。

```powershell
$env:ZEUS_SEARCH_PERF_TRACE = '1'
```

この環境変数が `1` のときだけ、`newtab-search-accepted/rejected` / `newtab-run-requested/accepted/rejected` の壁時計時刻、`paint-cover-start` と `paint-cover` 終了理由・経過msがログに残る。PaintCoverの `token` は同時描画の区別用の一時的な連番であり、tab IDではない。検索語、URL、ページタイトル、tab IDはログに書かない。表示イベントの実際のピクセル計測は別途録画と照合する。異なるプロセスに属するログや古いビルドを混ぜない。

最後に `Remove-Item Env:ZEUS_SEARCH_PERF_TRACE` で解除可能。

## 本チャットでの並行作業

検索遅延の改善を未実証のまま変更せず、拡張機能管理画面に Olympian Poise v1.5 の信頼済み内部デザインを適用。既存のインストール、権限、更新、削除フローを保持。`scripts/zeus/internal-visual-contract.test.mjs` に回帰テストを追加。F11、Ctrl+L、動画フルスクリーン、大量タブ、実ダウンロード中の行は従来どおり実機判定が必要。
