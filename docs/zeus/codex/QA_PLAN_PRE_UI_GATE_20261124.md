# UI・UX の詰めに進む前の Zeus 実機 QA

2026-11-24。オーナーがこのセッションを明示的に承認した後に、隔離された **Zeus Native QA** で行う。ビルドと起動は各1回。Codex による実機操作は行っていない。

## 1回の起動でログをまとめる

Zeusproject のルートで、対象のコミットを控えてから次を実行する。隔離 QA が起動済みなら、オーナーが通常終了してからビルドする。個人 Chrome、個人プロファイル、API キーには触れない。Google と YouTube はログアウト状態のまま使う。

```powershell
git rev-parse --short HEAD
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/zeus/build-native-adblock-qa.ps1
```

ビルドが成功したら、同じ PowerShell から起動する。検索と資格情報の計測は起動前に有効にする。標準 QA の stderr で足りるため、`work-development-traces` は追加しない。

```powershell
$qaExe = Join-Path $env:TEMP 'zeus-cargo-ascii-target\debug\zephium-desktop.exe'
$qaLog = Join-Path $env:TEMP ("zeus-pre-ui-{0}.stderr.log" -f (Get-Date -Format 'yyyyMMdd-HHmmss-fff'))
$qaLog
$env:ZEUS_SEARCH_PERF_TRACE = '1'
$env:ZEUS_CREDENTIAL_QA_TRACE = '1'
try {
    & $qaExe 2> $qaLog
} finally {
    Remove-Item Env:ZEUS_SEARCH_PERF_TRACE,Env:ZEUS_CREDENTIAL_QA_TRACE
}
```

タイトルが **Zeus Native QA** であることを確認する。確認項目は下に短時間順で並べた。**起動直後の cold watch（C の1回目）だけは先に取る。** その後は A → B → C の SPA → D の順に進める。各操作の時刻と、画面に見えた結果を控える。

## A. 日常操作（約2分）

- 通常ページの本文にフォーカスした状態で `Ctrl+L` を押す。上部アドレス欄へ移動し、既存の文字列が選択されることを確認する。
- `F11` の入・切を1往復する。タブを1つ追加して切り替え、上部バーとページが重ならず、解除後に元の配置へ戻ることを確認する。
- ローカルパスワードは、承認済みの管理下 HTTPS テストページがあるときだけ、新規の合成資格情報で保存・再訪時の自動入力を試す。画面収録やログに値を残さない。`human-profile-autofill-verified=true` は設定の読戻しを表す。保存・入力の成否は画面で確認する。Zeus の表示・編集・削除・無効化画面は未実装なので、別の未達項目として記録する。専用テストページがなければ保存・自動入力も `NOT_TESTED` とする。

## B. 検索遅延（約2分、1〜2回）

トップのアドレス欄から Google に短い一般語を1回送る。2回目を行う場合は、同条件で再現するか、新規タブ中央の検索欄を比べるかを先に決める。各回の Enter、最初の結果表示、操作可能になった時刻を区別して控える。1〜2回で分かるのは遅い区間の候補まで。

| ログ | 読み方 |
|---|---|
| `omnibox-submit-requested/accepted`、または `newtab-run-requested/accepted` | `app_elapsed_ms` の差がコマンド受付時間。Enter や描画の時刻は画面記録から読む |
| `native-navigation-start` → `native-navigation-commit` | commit 行の `elapsed_ms` が、同じネイティブナビゲーションの開始からコミットまで |
| `native-presentation-begin`、`native-presentation-apply` | 前者はコミットから表示処理開始まで。後者は表示適用処理の所要時間 |
| `native-view-create`、`zoom-cache-miss-store-read`、`paint-cover-uncovered` | 作成、zoom 読み込み、カバー開始から解除までの別々の計測。重なる場合があるので単純加算しない |

`unix_ms` は単独の検索と画面をおおまかに照合する目印に使う。別の時計や候補の多い区間から差を作らない。カバー解除と利用可能な検索結果は別の観測として記録する。対象を一意に絞れないログは「区間不明」とする。

## C. YouTube（各1回、約5分を初回観察の目安にする）

| 試行 | 操作と記録 |
|---|---|
| cold watch | 起動直後、他サイトへ移動する前にアドレス欄へ通常の動画ページを直接入力する |
| SPA | 同じ隔離セッションで別の通常タブから YouTube Home を開き、ホーム上で動画を1回クリックする |

各試行で preroll、途中広告、再生開始までの体感と画面時刻、音声と映像を記録する。動画の全画面を1往復し、表示欠け、解除後の 76px 上部バー復帰、意図しないウィンドウ全画面解除を確認する。途中広告を評価できる地点に達しなければ midroll は `NOT_TESTED` とする。

stderr の `policy_settled`、`scriptlet_source`、`before_load` と、あれば `refresh` を試行ごとに控える。世代番号と出現順で照合する。SPA では新しい登録行が出ない場合がある。詳細は [scriptlet 監査](../YOUTUBE_NATIVE_SCRIPTLET_AUDIT_20261124.md) を参照。

## D. Work と AI 診断（最大5回）

[既存の Groq QA 手順](QA_PLAN_GROQ_DIAG_20261124.md) のローカル fixture を使う。Zeus はこのセッションの起動済みプロセスを使い、同じ stderr に記録する。最低限、ask で許可する試行と、拒否する試行を各1回。期限切れと遅い押下、タブ切り替え前後を今回受け入れる場合は、既存手順の試行3と5を各1回行う。always の動作を判定する場合は試行4を追加する。TPM 制限で失敗した送信も上限に含め、再送しない。

## 合否と提出する記録

- A はショートカット、タブ切り替え、上部バーの復帰が安定すること。パスワード管理の未実装項目は別途判断を要する。
- B は検索の支配的な遅延区間が読めるか、追加調査が必要かを判定する。4 秒問題の改善や Chrome との同等性は、同条件の追加測定まで保留する。
- C は両経路で表示広告、警告、再生・全画面の異常がないこと。midroll の判断機会がなかった試行は保留する。
- D は承認時に数値、拒否・期限切れ・範囲変更時に件数の共有がなく、処理後に Send が復帰すること。always は確認を省くが、選択範囲の検証を維持する。

各項目を `PASS`、`FAIL`、`NOT_TESTED` で残す。**UI・UX の詰めに進むのは、重大な FAIL がなく、残る未検証・未実装の扱いをレビュー担当が明示した時点**とする。パスワード管理全体や広告抑止の製品受入は、それぞれ必要な証拠が揃ってから判定する。

提出するのはコミット、試行名、画面の時刻・結果、対応する固定コードと経過時間。検索語、動画 URL、個人情報、資格情報、stderr 全文は共有対象から外す。終了時は AI 診断設定を毎回確認に戻し、隔離 QA とローカル fixture を通常終了する。
