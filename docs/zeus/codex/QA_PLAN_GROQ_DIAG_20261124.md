# Zeus Work の Groq 診断を確認する

2026-11-24。対象は、実機操作を承認したオーナーと、結果を確認する Opus。準備を済ませたら、下の5試行を各1回だけ行う。**実機 QA は未実施。** Codex は手順書の作成までを担当する。

## 隔離 QA と時刻の記録を用意する

1. Zeusproject のルートで `git rev-parse --short HEAD` を実行し、試すコミットを控える。起動中の **Zeus Native QA** があれば、オーナーが通常の手順で閉じる。
2. リポジトリの指定バージョンの Node と pnpm を使い、PowerShell で隔離 QA をビルドする。

   ```powershell
   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/zeus/build-native-adblock-qa.ps1
   ```

   標準の `zeus-native-qa` ビルドを使う。`work-development-traces` は追加しない。今回必要な診断行は標準エラー出力（stderr）にあり、別機能を付ける必要はない。

3. 別の PowerShell で診断用のローカルページを起動する。ページのテスト用通信はループバック内で完結する。

   ```powershell
   node scripts/zeus/serve-developer-agent-fixture.mjs
   ```

4. オーナーが PowerShell から隔離 QA を起動し、stderr を時刻付きの名前で保存する。表示したログのパスを控える。

   ```powershell
   $qaExe = Join-Path $env:TEMP 'zeus-cargo-ascii-target\debug\zephium-desktop.exe'
   $qaLog = Join-Path $env:TEMP ("zeus-groq-qa-{0}.stderr.log" -f (Get-Date -Format 'yyyyMMdd-HHmmss-fff'))
   $qaLog
   & $qaExe 2> $qaLog
   ```

   タイトルが **Zeus Native QA** であることを確認する。QA に既に設定済みの Groq モデルを使う。API キーの表示・変更・コピーや、個人のタブ、プロファイルには触れない。設定済みモデルがなければ試行を止める。

5. 隔離 QA の通常タブで `http://127.0.0.1:18718/` を開く。タブ切り替え用に同じローカルページをもう1枚開く。実験ページの「検証イベントを開始」は必要な試行でオーナーが操作する。件数はタイミングによって変わるため、特定の数値を合格条件にしない。

## 各試行は新しい Work で1回だけ送る

設定の **Work → AIページ診断の許可** でモードを選ぶ。各試行の直前に対象タブを選択し、新規 Work で次のように明示する。

> zeus_diagnose_selected_page を1回使い、このタブの数値診断を日本語で報告してください。観測した件数と不明な点を教えてください。

| 回 | 操作 | 合格の目安 |
|---|---|---|
| 1 | **毎回確認（ask）**。許可ダイアログで「診断と共有を許可」を押す。 | 許可後に `result=sanitized_counts elapsed_ms=…`。画面には観測された数値と短い採取時間の限界が出る。0件からページの健全性を断定しない。 |
| 2 | **ask**。ダイアログで「やめる」を押す。 | `denied=dialog_refused elapsed_ms=…`。画面の回答は許可されず状態不明と伝える（`not_approved` 相当）。件数の返却がない。 |
| 3 | **ask**。ダイアログ表示から120秒は操作せず、別のコンソールで `denied=dialog_timed_out elapsed_ms=…` を確認する。表示が残っていれば、その後に「診断と共有を許可」を1回押す。 | 期限切れは `not_approved` 相当。ダイアログが残ることは記録する。遅い押下の後、同じ試行で `result=sanitized_counts`、新しい診断、数値回答が出ない。先に run が停止した場合は `cancelled` の所見とし、120秒経路は未確認とする。 |
| 4 | **診断を常に許可（always）**。対象タブで送信する。 | 確認ダイアログなしで `result=sanitized_counts elapsed_ms=…`。回答は数値診断の限界を示す。 |
| 5 | **ask** に戻す。「診断と共有を許可」を押し、ダイアログが消えたら直ちに上部タブ列から別のローカルタブへ切り替える。 | 文書再照合または採取中に検出されれば `scope_changed` 相当。件数の返却がない。採取完了後に切り替えた場合や、切り替えによって run 自体が先に停止した場合は、当該経路は未確認と記録する。 |

画面は自然文で回答するため、コードが一字一句表示される必要はない。操作後に Work へ戻り、入力がある状態で **Send が使える**ことを確認する。送信は追加しない。復旧に再起動が必要ならその試行は不合格。

## 画面とログを同じ時刻で照合する

各試行について、開始・ダイアログ表示・押下またはタブ切り替え・回答表示・Send 復帰の時刻を秒単位で記録する。画面の文言と、それが途中の活動メモか回答カードかも控える。試行3では遅い押下の前後を別々に記録する。

別のコンソールで、起動時に控えたファイルに対して次を実行できる。`$qaLog` には表示された絶対パスを入れる。

```powershell
Select-String -LiteralPath $qaLog -Pattern 'native_model_diagnostic denied=|native_model_diagnostic result=|work: phase=lead lost=|Stopped \{ cause:'
```

記録には該当する `ts_ms`（ログの時刻）、`denied=` または `result=`、`elapsed_ms=`（ツール呼び出し開始からの経過）、`lost=` を転記する。診断行がない場合は「記録なし」とする。Opus に渡すのは各試行の結果と該当行だけにする。キー、個人情報、個人タブの情報、stderr 全体は含めない。

Groq の無料枠で TPM（1分あたりのトークン数）制限が出た試行は **未確認**とする。表示時刻と文言を記録し、同じ試行を再送しない。次の予定試行に進む場合は、表示された待ち時間が明けるまで待つ。最大5回には制限で失敗した送信も含める。

終了時は設定を **毎回確認** に戻し、ローカルページのイベントを停止する。隔離 QA を通常終了し、ローカルサーバーを `Ctrl+C` で停止する。手順が進まなかった場合は、最後に確認できた操作と該当ログを Opus に渡す。
