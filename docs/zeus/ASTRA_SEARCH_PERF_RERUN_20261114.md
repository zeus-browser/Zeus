# GPT-6 Astra / High — Zeus 検索遅延の再調査・安全な再開（2026-11-14）

**状態更新（2026-11-15）:** この文書は**履歴上の手動再開指示書**。Astraは2026-11-14 19:13 JSTにソース監査レポートを出力済み。現在の結論と次段階は [Astra監査統合](ASTRA_SEARCH_PERF_REVIEW_20261115.md) を参照。調査完了は高速化やChrome比較合格を意味せず、支配的遅延原因はまだ不明。下記の旧セッション再開コマンドを通常作業として再実行しないこと。

Windows 上で `codex-cli 0.157.1` の `codex exec --help` と `codex exec resume --help` を確認済み。モデル名 `gpt-6-astra` / 推論 `high` は旧実行ログでも確認した。旧ログ `D:\広告ブロッカー\ASTRA_ZEUS_SEARCH_PERF_20261114.log` は **152,635 tokens で利用上限終了**。旧セッション ID は `01a1d859-d006-7411-8470-4db6a89819d6`。ログは一部文字化けしているため、旧回答をそのまま結論として採用しない。

## オーナーが枠回復後に貼る PowerShell

**まず前回のセッションを再開**する場合（旧セッションが Codex に残っているとき）：

```powershell
Set-Location -LiteralPath 'D:\広告ブロッカー\Zeusproject'
powershell.exe -NoProfile -ExecutionPolicy Bypass -File '.\scripts\zeus\astra-search-performance.ps1' -ResumeSession '01a1d859-d006-7411-8470-4db6a89819d6'
```

旧セッションが見つからない、あるいは調査を最初から独立してやり直す場合：

```powershell
Set-Location -LiteralPath 'D:\広告ブロッカー\Zeusproject'
powershell.exe -NoProfile -ExecutionPolicy Bypass -File '.\scripts\zeus\astra-search-performance.ps1'
```

**また利用上限に達した場合:** その回の PowerShell 出力末尾の `Resume command:` に表示された **正確なセッションID指定コマンド**を、枠回復後に貼る。`--last` は他の Codex 作業を拾う恐れがあるため使用しない。各実行は新しいタイムスタンプ付き `.jsonl` と `.md` を **親ディレクトリ** `D:\広告ブロッカー\` に保存する。利用上限で `.md` が未生成でも `.jsonl` の途中経過と Codex セッション履歴を保持する。旧ログを上書きしない。

`-ExecutionPolicy Bypass` はこの **子 PowerShell プロセスだけ**に適用する起動オプションであり、マシン／ユーザーの実行ポリシーを永続変更しない。必ず上記の `Set-Location` によってリポジトリのルートから実行する。

新規実行・再開とも、親コマンド `codex exec` に `-s read-only -m gpt-6-astra -c 'model_reasoning_effort=high' --json -o <出力先>` を指定する。`resume` より前に親コマンドのオプションを置く（`codex exec resume --help` は `-s` / `--json` / `-o` を列挙しない）。`--ephemeral` は使わず、CLI が扱う `-o` の最終メッセージ出力だけをレポートとして許容する。レポートのためにリポジトリ全体の書込み権限を付与しない。実ブラウザ、インストール済みアプリ、ユーザープロファイルは触らない。

CLI のエラーが出たらログを保持して止める。`-o` の最終回答は、途中の `ERROR` やツール失敗を無視してレポート完成と扱わない。旧ログの文字化け対策としてスクリプトは UTF-8 の入出力を指定し、CLI に渡す出力パスには ASCII 相対パスを使う。

出力の大量流出を避けるため、コンソールにはセッションID・冒頭のAstra進捗最大3件・主要エラー最大3件・終了状態と保存先のみを表示する。完全な途中経過は `.jsonl` に **無加工・全行保存**する。`turn.completed` だけでは速度改善も調査内容の妥当性も保証しない。

## Astra に渡す指示（実行スクリプトがこの区間だけを読み込む）

<!-- ASTRA_PROMPT_BEGIN -->
You are GPT-6 Astra / High, acting as an independent principal performance investigator for **Zeus Browser**. This is a READ-ONLY source investigation. The owner launched this command manually. Do not invoke Goal/Goals or any other agents, do not start a browser, and do not mutate repository files, installed apps, browser profiles, security settings, runtime versions, or user data. Do not launch another Codex/Astra run yourself. If a shell tool is blocked by approval policy, continue via available read/search tools instead of requesting broader permissions or retrying the blocked tool in a loop.

Working directory is the current Zeusproject Git checkout. Read `AGENTS.md`, `ZEUS.md`, `docs/zeus/PRODUCT_NORTH_STAR_V1.md`, `docs/zeus/WINDOW_CHROME_UX_20261114.md`, and **first and foremost** `docs/zeus/SEARCH_PERFORMANCE_RECOVERY_20261114.md`. Recheck `git status --short --branch`, `git rev-parse HEAD`, actual source, and any competing in-flight changes. The initial commit was `4eb2a73`, but it is NOT a claim about the checkout at execution time. Treat earlier logs, documents, and synthetic tests as leads, never measurement authority.

The owner observed Zeus reaching usable Google search results noticeably slower than Chrome, including an approximately four-second blank interval in a recording. No phase-by-phase native measurement has yet demonstrated a dominant delay or improvement. A visual loading indicator does not count as a performance fix.

MISSION — derive the **critical path from search submission to first truly visible and usable result**, distinguishing the two paths below. Trace concrete callers, dispatch, state and control-flow edges; identify what is serial, parallel or merely correlated.

1. **New Tab central search**: input/Enter → `frame/src/features/search/components/NewTabSearch.svelte` → `search-surface.svelte.ts` queued/settled logic → `search-controller.ts` initial zero / 60 ms coalescing, response/deadline/retry → `commands.newtabSearch`, `desktop/src/lib.rs::newtab_search`, `Command::SearchScoped`, actor initial answer, auxiliary providers, `commands.newtabRun`, `Command::RunSearchAction`, search URL construction/tab navigation. Identify whether Enter is delayed awaiting an answer and whether the actor can safely create the exact query action earlier. Do not mistake auxiliary suggestion timeouts for mandatory navigation wait.
2. **Top omnibox / launcher**: actual main address/search field behavior, including `launcher_search`, action selection and direct navigation. Contrast against New Tab. The prior `Ctrl+L` native focus prototype was reverted because transfer of focus from active WebView2 to trusted chrome was not established; do not assume Ctrl+L currently represents a proven direct omnibox test or bypass the trusted launcher just to benchmark.
3. Shared navigation: Rust actor admission/action selection, navigation URL sanitization, same-tab vs new-tab lifecycle, native Windows WebView2 creation vs reuse, URL request, DNS/TLS/Google/server/response, commit, page FCP, actual viewport pixels, DOM usability and trusted chrome presentation. Inspect `crates/zephium-engine/src/host/navigation.rs` and `crates/zephium-engine/src/platform/windows/paint.rs` in particular. The cover polls FCP every ~32 ms, settles one further poll and has a 1200 ms maximum: **not** a mandatory one-second sleep. Separate paint-cover elapsed time from the response/network delay; diagnose cases of `reason=deadline` without shortening security or presentation gates speculatively.
4. Identify any confirmed idle waits, actor bottlenecks, main-thread blocking, redundant work, WebView2 cold-start/instantiation, needless view recreation, queueing, CSP/IPC hurdles and whether a prewarm/reuse change has actual proof of value. Account for existing native telemetry and incomplete observations; do not infer causality from code inspection alone.

Use the opt-in `ZEUS_SEARCH_PERF_TRACE=1` markers already in `desktop/src/lib.rs` and `paint.rs`: `newtab-search-accepted/rejected`, `newtab-run-requested/accepted/rejected`, `paint-cover-start`, `paint-cover` reason and elapsed time. Note that paint token is **not** a tab ID, timestamps span different clock forms and FCP probe is not a screen-pixel measurement. If instrumentation is missing, propose the minimal additional **privacy-safe, URL-free** native markers in precise locations. Describe correlation without leaking search text, URL, credentials, tab IDs or user profiles. Do not introduce probes or run a native app in this audit.

Design a falsifiable paired benchmark against current Chrome with controlled query, network, locale, cache warm/cold, new/existing tab, similar extensions/content blocking and stable WebView2 runtime. Compare New Tab vs top omnibox as independent tracks; when Ctrl+L focus is unqualified, instruct the owner to click the actual address field manually. For each route distinguish Enter→native request admission, admission→navigation, navigation→commit, commit→cover retirement, first screen pixel and first usable interaction; stage times must come from the same native process/build and a synchronized video/observer. Initial >=5 repeated trials per condition to discriminate hypotheses, then preferably >=20 for tail characterization. Do not claim p95 reliability from a five-run sample.

Pre-register candidate success gates: (a) measured, repeated Enter→usable improvement of >=300 ms AND >=15% in median under the targeted comparison or justify a better explicit threshold before implementation, (b) no increase in first-visible blank time and no material tail-latency regression in a larger confirmatory sample, (c) no regression in actual Google results usability, other sites, tabs, media A/V, DRM or user permissions. Chrome parity requires its own matched comparison; test counts and loading animation never substitute for it. If a proposed fix fails the improvement gate, recommend reverting it and moving to the next hypothesis promptly. Differentiate measured deltas, plausible estimates, and unknowns.

For every important finding, cite **current file path and line range**, and label it `CONFIRMED_SOURCE`, `OBSERVED_NATIVE`, `HYPOTHESIS` or `UNKNOWN`. Cite exact prior Windows QA limitations and avoid importing unreliable numbers from the abandoned audit. Provide top 3 prioritized, falsifiable hypotheses with discriminating observations, expected effect, costs and regression risks; design one-variable interventions and stop/revert conditions. Rank how to reduce genuine critical-path latency, not how to improve visual feedback. Point to specific functions and necessary minimum code edit boundaries for the implementing agent, but **do not edit code**.

Security and correctness gates are unconditional: preserve URL validation, main-frame committed-navigation identity, trust and chrome presentation barriers, authenticated/tab-scoped command checks, origin permissions, profile isolation, WebView2 privileged/page separation, extensions, DRM and real A/V. Never propose an unconditional cover timeout reduction, security bypass, unrelated startup optimization or invasive refactor as the default fix.

Output the investigation report **in Japanese**, with short executive conclusion, baseline/unknowns, independent path diagrams as plain text, ranked evidence/citations, instrumentation + experiments, explicit performance gain gates, proposed minimal patch sequence, risks and owner-only Windows follow-up checklist. If not enough native evidence exists, say so and recommend the narrowest discriminating measurement; do not invent results.

CHECKPOINT AND QUOTA RESILIENCE: At the first substantive evidence milestone, emit a concise user-visible source-cited progress message (fact vs hypothesis) so that it appears in the Codex JSONL event stream before continuing the full audit. Keep the final report independently understandable and source-cited. If near a quota limit, produce the strongest complete interim verdict with exact next files/experiments in the normal final answer, allowing CLI `--output-last-message` to save it. On `codex exec resume`, read this same prompt and `SEARCH_PERFORMANCE_RECOVERY_20261114.md` again, reassess repository HEAD, reuse already supported reasoning and complete remaining items. Never silently mark a partial quota-truncated report as complete.
<!-- ASTRA_PROMPT_END -->
