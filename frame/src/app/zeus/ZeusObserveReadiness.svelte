<script lang="ts">
  import { onMount } from "svelte";
  import { zeusObserveQa as invoke } from "$shared/ipc/zeus-observe";

  // Zeus Native QA only. The native authority, not this component, chooses
  // and re-attests the selected document and its short-lived consent lease.
  type NativeSnapshot = {
    status: "partial" | "unavailable" | "expired_or_unavailable";
    dom?: { nodes: number | null; max_reported: number };
    console?: {
      status: "not_instrumented" | "sample_window";
      warnings: number | null;
      errors: number | null;
    };
    network?: {
      status: "not_instrumented" | "sample_window";
      requests: number | null;
      failed_or_cancelled: number | null;
    };
    sample_window_ms?: number;
    disclosed_to_model?: boolean;
    developer_telemetry?: Record<string, unknown> | null;
  };
  type Phase = "idle" | "permission" | "sampling" | "complete" | "error" | "cancelled";
  type Issue = "no_tab" | "disabled" | "declined" | "unavailable";

  let { onSendToAgent }: { onSendToAgent?: (report: string) => void } = $props();

  let supported = $state(false);
  let busy = $state(false);
  let leaseActive = false;
  let phase = $state<Phase>("idle");
  let issue = $state<Issue>("unavailable");
  let snapshot = $state<NativeSnapshot | null>(null);
  let detailsOpen = $state(false);
  let mounted = false;
  let revision = 0;

  const problems: Record<Issue, string> = {
    no_tab: "診断できるページがありません。調べたいWebページを開いてから、もう一度お試しください。",
    disabled: "ページ診断を利用できません。ZeusのAI・Work設定を確認してください。",
    declined: "ページ診断をキャンセルしました。ページの情報は取得していません。",
    unavailable: "ページを診断できませんでした。読み込み完了後に、もう一度お試しください。",
  };

  let hasIssues = $derived(
    (snapshot?.console?.errors ?? 0) > 0 ||
      (snapshot?.console?.warnings ?? 0) > 0 ||
      (snapshot?.network?.failed_or_cancelled ?? 0) > 0,
  );

  function sendReportToAgent() {
    if (!snapshot || !onSendToAgent) return;
    const summaryLines = [
      "以下はこのページのネイティブ診断結果です。遅延や異常の原因を分析して具体的な対策を提案してください。",
      `DOMノード数: ${snapshot.dom?.nodes ?? "未計測"}`,
      `Console 警告: ${snapshot.console?.warnings ?? "未計測"} / エラー: ${snapshot.console?.errors ?? "未計測"}`,
      `通信開始: ${snapshot.network?.requests ?? "未計測"} / 中断・失敗: ${snapshot.network?.failed_or_cancelled ?? "未計測"}`,
    ];
    if (snapshot.developer_telemetry) {
      summaryLines.push(
        "詳細テレメトリ (JSON):",
        "```json",
        JSON.stringify(snapshot.developer_telemetry, null, 2),
        "```",
      );
    }
    onSendToAgent(summaryLines.join("\n"));
  }

  onMount(() => {
    mounted = true;
    void invoke<boolean>("zeus_observe_qa_supported")
      .then((available) => {
        if (mounted) supported = available;
      })
      .catch(() => {
        if (mounted) supported = false;
      });
    return () => {
      mounted = false;
      revision += 1;
      const shouldRevoke = busy || leaseActive;
      snapshot = null;
      if (supported && shouldRevoke) void invoke("zeus_observe_qa_stop").catch(() => {});
    };
  });

  // A single user action performs preflight, *native* OS consent, and one
  // bounded read-only sample. The explicit OS dialog remains mandatory;
  // there is no automatic permission or page access behind this button.
  async function diagnose() {
    if (!supported || busy) return;
    const request = ++revision;
    busy = true;
    snapshot = null;
    detailsOpen = false;
    phase = "permission";
    let granted = false;

    try {
      // Arm already does its own native preflight with selected-tab and
      // committed-document checks. A separate Prepare button is redundant.
      const response = await invoke<string>("zeus_observe_qa_arm");
      if (!mounted || request !== revision) {
        // Cancel/unmount already issued native Stop, which invalidates the
        // consent generation. An old callback must NEVER issue an unscoped
        // Stop against a newer diagnostic's lease.
        return;
      }
      if (response !== "armed_no_collection") {
        issue =
          response === "no_eligible_tab"
            ? "no_tab"
            : response === "work_disabled"
              ? "disabled"
              : response === "cancelled"
                ? "declined"
                : "unavailable";
        phase = response === "cancelled" ? "cancelled" : "error";
        return;
      }

      granted = true;
      leaseActive = true;
      phase = "sampling";
      const report = await invoke<NativeSnapshot>("zeus_observe_qa_snapshot");
      if (!mounted || request !== revision) return;
      if (report.status === "partial" && report.disclosed_to_model === false) {
        snapshot = report;
        phase = "complete";
      } else {
        issue = "unavailable";
        phase = "error";
      }
    } catch {
      if (mounted && request === revision) {
        issue = "unavailable";
        phase = "error";
      }
    } finally {
      // Never leave the native 30-second authority running after the single
      // sample. The local report remains visible but no longer grants access.
      // Cancellation and unmount revoke independently. A stale completion
      // must not revoke a subsequent diagnostic that has already started.
      if (granted && mounted && request === revision)
        await invoke("zeus_observe_qa_stop").catch(() => {});
      if (mounted && request === revision) {
        leaseActive = false;
        busy = false;
      }
    }
  }

  async function cancel() {
    if (!busy || !supported) return;
    const request = ++revision;
    phase = "cancelled";
    snapshot = null;
    busy = true; // Prevent a new run until the native Stop command settles.
    try {
      await invoke<boolean>("zeus_observe_qa_stop");
    } catch {
      if (mounted && request === revision) {
        issue = "unavailable";
        phase = "error";
      }
    } finally {
      if (mounted && request === revision) {
        leaseActive = false;
        busy = false;
      }
    }
  }

  const measured = (value: number | null | undefined) => (value == null ? "未計測" : `${value}件`);
</script>

{#if supported}
  <section class="page-diagnostics" aria-label="ページ診断">
    <div class="diagnostics-heading">
      <span class="diagnostics-mark" aria-hidden="true"></span>
      <div class="diagnostics-intro">
        <strong>ページ診断</strong>
        <span>開いているページの読み込みやエラーを確認</span>
      </div>
    </div>
    <div class="diagnostics-actions">
      {#if busy}
        <span class="diagnostics-progress" role="status" aria-live="polite">
          {phase === "permission" ? "許可を確認しています…" : "ページを調べています…"}
        </span>
        <button class="diagnostics-cancel" type="button" onclick={() => void cancel()}
          >キャンセル</button
        >
      {:else}
        <button class="diagnostics-start" type="button" onclick={() => void diagnose()}>
          {phase === "complete" || phase === "error" ? "もう一度診断" : "このページを診断"}
        </button>
      {/if}
    </div>

    {#if !busy && (phase === "error" || phase === "cancelled")}
      <p class="diagnostics-notice" role="status" aria-live="polite">
        {phase === "cancelled" ? problems.declined : problems[issue]}
      </p>
    {/if}

    {#if phase === "complete" && snapshot}
      <div class="diagnostics-result" role="region" aria-label="診断結果">
        <div class="diagnostics-result-summary">
          <div>
            <strong
              >{hasIssues ? "確認したい動作が見つかりました" : "ページの確認が終わりました"}</strong
            >
            <p>
              {hasIssues
                ? "短時間の計測中に、警告・エラーまたは読み込み中断を検出しました。"
                : "短時間の計測結果です。ページ全体の正常性を保証するものではありません。"}
            </p>
          </div>
          <div class="diagnostics-result-actions">
            {#if onSendToAgent}
              <button class="diagnostics-start" type="button" onclick={sendReportToAgent}
                >AI に渡して分析</button
              >
            {/if}
            <button
              class="diagnostics-details-button"
              type="button"
              aria-expanded={detailsOpen}
              aria-controls="zeus-diagnostics-detail"
              onclick={() => (detailsOpen = !detailsOpen)}
              >{detailsOpen ? "詳細を閉じる" : "詳細を見る"}</button
            >
          </div>
        </div>
        {#if detailsOpen}
          <dl class="diagnostics-detail" id="zeus-diagnostics-detail">
            <div>
              <dt>ページの構造</dt>
              <dd>
                {snapshot.dom?.nodes == null
                  ? "未計測"
                  : snapshot.dom.nodes >= snapshot.dom.max_reported
                    ? `${snapshot.dom.max_reported}ノード以上`
                    : `${snapshot.dom.nodes}ノード`}
              </dd>
            </div>
            <div>
              <dt>警告</dt>
              <dd>{measured(snapshot.console?.warnings)}</dd>
            </div>
            <div>
              <dt>エラー</dt>
              <dd>{measured(snapshot.console?.errors)}</dd>
            </div>
            <div>
              <dt>通信開始</dt>
              <dd>{measured(snapshot.network?.requests)}</dd>
            </div>
            <div>
              <dt>通信の中断・失敗</dt>
              <dd>{measured(snapshot.network?.failed_or_cancelled)}</dd>
            </div>
            <p class="diagnostics-privacy">
              約{((snapshot.sample_window_ms ?? 1800) / 1000).toFixed(
                1,
              )}秒間の読み取り専用診断です。
              ページ本文・URL・パスワード・Cookieはレポートに含めず、AIにも送信していません。
              警告やエラーは件数であり、原因を自動特定・修正したものではありません。
            </p>
          </dl>
        {/if}
      </div>
    {/if}
  </section>
{/if}

<style>
  .page-diagnostics {
    display: flex;
    flex: none;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px 20px;
    min-height: 58px;
    padding: 10px 20px;
    border-bottom: 1px solid var(--zeus-work-edge, var(--color-border));
    background: var(--zeus-work-surface, var(--color-surface));
    backdrop-filter: blur(14px);
    color: var(--color-text);
    font-size: 13px;
  }

  .diagnostics-heading,
  .diagnostics-actions,
  .diagnostics-result-summary {
    display: flex;
    align-items: center;
  }

  .diagnostics-heading {
    flex: 1;
    min-width: 220px;
    gap: 12px;
  }

  .diagnostics-mark {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--zeus-work-gold, var(--color-text));
    opacity: 0.9;
    box-shadow: 0 0 0 4px
      color-mix(in srgb, var(--zeus-work-gold, var(--color-text)) 18%, transparent);
  }

  .diagnostics-intro {
    display: grid;
    gap: 3px;
  }

  .diagnostics-intro strong {
    font-size: 13px;
    font-weight: 650;
  }

  .diagnostics-intro span {
    font-size: 12px;
    color: var(--color-muted);
  }

  .diagnostics-actions,
  .diagnostics-result-actions {
    display: flex;
    align-items: center;
    flex: none;
    gap: 8px;
  }

  button {
    min-height: 36px;
    padding: 8px 15px;
    border: 1px solid var(--color-border);
    border-radius: var(--zeus-radius-compact-control);
    font: inherit;
    cursor: pointer;
    transition: background 100ms ease;
  }

  button:focus-visible {
    outline: 2px solid var(--color-text);
    outline-offset: 3px;
  }

  .diagnostics-start {
    border-color: color-mix(
      in srgb,
      var(--zeus-work-gold, var(--color-text)) 42%,
      var(--color-border)
    );
    background: color-mix(
      in srgb,
      var(--zeus-work-gold, var(--color-text)) 16%,
      var(--color-raised)
    );
    color: var(--color-text);
    font-weight: 560;
    box-shadow: var(--row-rim);
  }

  .diagnostics-start:hover {
    border-color: color-mix(
      in srgb,
      var(--zeus-work-gold, var(--color-text)) 64%,
      var(--color-border)
    );
    background: color-mix(
      in srgb,
      var(--zeus-work-gold, var(--color-text)) 24%,
      var(--color-raised)
    );
  }

  .diagnostics-cancel,
  .diagnostics-details-button {
    background: var(--color-raised);
    color: var(--color-text);
  }

  .diagnostics-details-button {
    font-size: 12px;
    white-space: nowrap;
  }

  .diagnostics-cancel:hover,
  .diagnostics-details-button:hover {
    background: var(--row-hover);
  }

  .diagnostics-progress {
    color: var(--color-muted);
    font-size: 12px;
  }

  .diagnostics-notice {
    flex-basis: 100%;
    margin: 0;
    color: var(--color-muted);
    line-height: 1.6;
  }

  .diagnostics-result {
    flex: 1 1 100%;
    min-width: 0;
    padding: 14px 16px;
    border: 1px solid var(--color-border);
    border-radius: var(--zeus-radius-diagnostic-panel);
    background: var(--color-raised);
  }

  .diagnostics-result-summary {
    justify-content: space-between;
    gap: 18px;
  }

  .diagnostics-result-summary strong {
    font-size: 13px;
    font-weight: 650;
  }

  .diagnostics-result-summary p {
    color: var(--color-muted);
    margin: 4px 0 0;
    font-size: 12px;
  }

  .diagnostics-detail {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(140px, 1fr));
    gap: 12px 18px;
    margin: 16px 0 0;
  }

  .diagnostics-detail > div {
    display: grid;
    gap: 5px;
  }

  .diagnostics-detail dt {
    color: var(--color-muted);
    font-size: 11px;
  }

  .diagnostics-detail dd {
    margin: 0;
    font-weight: 650;
    font-size: 14px;
  }

  .diagnostics-privacy {
    grid-column: 1 / -1;
    margin: 0;
    color: var(--color-muted);
    line-height: 1.7;
    font-size: 11px;
  }

  @media (width <= 720px) {
    .page-diagnostics {
      padding: 12px;
    }

    .diagnostics-intro span {
      display: none;
    }

    .diagnostics-heading {
      min-width: 140px;
    }

    .diagnostics-result-summary {
      align-items: flex-start;
    }
  }

  @media (forced-colors: active) {
    .page-diagnostics,
    .diagnostics-result {
      border-color: CanvasText;
    }

    button {
      border-color: ButtonText;
    }

    .diagnostics-start {
      background: Highlight;
      color: HighlightText;
    }

    .diagnostics-mark {
      background: CanvasText;
    }
  }
</style>
