<script lang="ts">
  import { onMount } from "svelte";
  import { zeusObserveQa as invoke } from "$shared/ipc/zeus-observe";

  // The regular production app does not register these QA commands. One
  // explicit read-only native metrics sample is available after the 30s OS
  // consent. The sample is local and NEVER forwarded to a model/provider.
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
  };
  type Result =
    | "idle"
    | "checking"
    | "arming"
    | "armed_no_collection"
    | "sampled"
    | "cancelled"
    | "expired"
    | "ready_no_observation"
    | "no_eligible_tab"
    | "work_disabled"
    | "unavailable"
    | "stopped";

  let supported = $state(false);
  let busy = $state(false);
  let leaseActive = $state(false);
  let snapshot = $state<NativeSnapshot | null>(null);
  let result = $state<Result>("idle");
  let mounted = false;
  let revision = 0;

  onMount(() => {
    mounted = true;
    const statusTimer = window.setInterval(() => void pollStatus(), 2500);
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
      snapshot = null;
      window.clearInterval(statusTimer);
      // Work disappearing must not leave an in-flight native check active.
      // QA command rejection in an ordinary Zephium build is expected.
      if (supported) void invoke("zeus_observe_qa_stop").catch(() => {});
    };
  });

  async function check() {
    if (busy || !supported || leaseActive) return;
    const request = ++revision;
    busy = true;
    result = "checking";
    try {
      const response = await invoke<string>("zeus_observe_qa_prepare");
      if (!mounted || request !== revision) return;
      result = (
        ["ready_no_observation", "no_eligible_tab", "work_disabled"].includes(response)
          ? response
          : "unavailable"
      ) as Result;
    } catch {
      if (mounted && request === revision) result = "unavailable";
    } finally {
      if (mounted && request === revision) busy = false;
    }
  }

  // A direct click asks the privileged native owner to arm one short-lived,
  // document-scoped lease. It never enables a collector or AI disclosure.
  async function arm() {
    if (busy || !supported || leaseActive) return;
    const request = ++revision;
    busy = true;
    snapshot = null;
    result = "arming";
    try {
      const response = await invoke<string>("zeus_observe_qa_arm");
      if (!mounted || request !== revision) {
        // Stop/unmount can overtake a delayed native Start RPC. A stale
        // success must trigger another Stop, never silently keep its lease.
        if (response === "armed_no_collection") {
          void invoke("zeus_observe_qa_stop").catch(() => {});
        }
        return;
      }
      if (response === "armed_no_collection") {
        leaseActive = true;
        result = "armed_no_collection";
      } else {
        leaseActive = false;
        result = ["work_disabled", "no_eligible_tab", "cancelled"].includes(response)
          ? (response as Result)
          : "unavailable";
      }
    } catch {
      if (mounted && request === revision) result = "unavailable";
    } finally {
      if (mounted && request === revision) busy = false;
    }
  }

  async function pollStatus() {
    if (!mounted || !supported || !leaseActive || busy) return;
    const request = revision;
    try {
      const active = await invoke<boolean>("zeus_observe_qa_status");
      if (!mounted || request !== revision) return;
      if (!active) {
        leaseActive = false;
        snapshot = null;
        result = "expired";
      }
    } catch {
      if (mounted && request === revision) {
        leaseActive = false;
        snapshot = null;
        result = "unavailable";
      }
    }
  }

  async function readSnapshot() {
    if (busy || !leaseActive || !supported) return;
    const request = ++revision;
    busy = true;
    snapshot = null;
    try {
      const response = await invoke<NativeSnapshot>("zeus_observe_qa_snapshot");
      if (!mounted || request !== revision) return;
      if (response.status === "partial") {
        // Display only the native whitelist of numeric metrics. Never render
        // arbitrary page text, response bodies or model/tool output here.
        snapshot = response;
        result = "sampled";
      } else {
        snapshot = null;
        result = "unavailable";
        if (response.status === "expired_or_unavailable") leaseActive = false;
      }
    } catch {
      if (mounted && request === revision) {
        snapshot = null;
        result = "unavailable";
      }
    } finally {
      if (mounted && request === revision) busy = false;
    }
  }

  async function stop() {
    if (!supported) return;
    const request = ++revision;
    busy = false;
    leaseActive = false;
    snapshot = null;
    result = "stopped";
    try {
      const stopped = await invoke<boolean>("zeus_observe_qa_stop");
      if (mounted && request === revision && !stopped) result = "unavailable";
    } catch {
      if (mounted && request === revision) result = "unavailable";
    }
  }

  const descriptions: Record<Result, string> = {
    idle: "観測は停止中です。準備確認でもページ内容は取得されません。",
    checking: "選択中の通常タブと確定済み文書を確認しています。",
    arming:
      "選択タブの文書を照合します。Windowsの確認画面で承認すると30秒限定の権限が開始します。ページ収集は無効です。",
    armed_no_collection: "30秒限定の権限が有効です。ページの観測・収集・AI送信は行っていません。",
    sampled:
      "選択中タブから読み取り専用のDOM・Log・Network統計を取得しました。AIへ送信していません。",
    cancelled: "ネイティブの確認がキャンセルされたため、権限は発行されていません。",
    expired: "権限の期限切れ、ページ遷移またはタブ変更により停止しました。",
    ready_no_observation: "条件は一致しました。観測はまだ開始されず、データ収集も無効です。",
    no_eligible_tab:
      "対象タブを確認できません。通常タブの読み込み完了・フォーカス・Workペインの状態を確認してください。",
    work_disabled: "AIまたはWorkが無効、設定変更中、あるいは終了処理中です。",
    unavailable: "現在このQA診断準備を実行できません。観測は開始されていません。",
    stopped: "準備を取り消し、ネイティブ側の候補と権限を破棄しました。",
  };
</script>

{#if supported}
  <div class="zeus-observe-preflight" role="group" aria-label="Developer Agent 観測準備（QA限定）">
    <div class="zeus-observe-heading">
      <strong>Developer Agent</strong>
      <span>{leaseActive ? "QA • 権限有効／読み取り専用" : "QA • 観測未開始"}</span>
    </div>
    <div class="zeus-observe-buttons">
      <button type="button" disabled={busy || leaseActive} onclick={() => void check()}>
        {busy ? "確認中…" : "対象タブを確認"}
      </button>
      <button type="button" disabled={busy || leaseActive} onclick={() => void arm()}>
        {result === "arming" ? "準備中…" : "30秒の権限を開始（収集なし）"}
      </button>
      <button type="button" disabled={busy || !leaseActive} onclick={() => void readSnapshot()}>
        ネイティブ解析レポートを取得
      </button>
      <button type="button" onclick={() => void stop()}>停止・破棄</button>
    </div>
    <p class="zeus-observe-status" role="status" aria-live="polite">{descriptions[result]}</p>
    {#if snapshot?.status === "partial"}
      <div class="zeus-observe-report" role="group" aria-label="ネイティブ診断レポート">
        <strong
          >DOMノード数: {snapshot.dom?.nodes == null
            ? "未計測"
            : snapshot.dom.nodes >= snapshot.dom.max_reported
              ? `${snapshot.dom.max_reported}以上`
              : snapshot.dom.nodes}</strong
        >
        <span
          >Console / browser log: {snapshot.console?.status === "sample_window"
            ? `警告 ${snapshot.console.warnings ?? 0} / エラー ${snapshot.console.errors ?? 0}`
            : "未計測"}</span
        >
        <span
          >Network: {snapshot.network?.status === "sample_window"
            ? `新規リクエスト ${snapshot.network.requests ?? "未計測"} / 中断・失敗イベント ${snapshot.network.failed_or_cancelled ?? "未計測"}`
            : "未計測"}</span
        >
        <span
          >出典: WebView2 CDP。直近 {snapshot.sample_window_ms ?? 1800}ms
          のイベントだけを集計（過去の全履歴ではありません）。</span
        >
        <span>ページ本文・URL・Cookie・認証情報はレポートに含まず、AIにも送信していません。</span>
      </div>
    {/if}
  </div>
{/if}

<style>
  .zeus-observe-preflight {
    display: flex;
    flex: none;
    align-items: center;
    gap: 12px;
    min-height: 46px;
    padding: 7px 16px;
    border-bottom: 1px solid var(--zeus-work-edge, var(--color-border));
    background: var(--zeus-work-surface, var(--color-surface));
    color: var(--color-text);
    font-size: 11px;
  }

  .zeus-observe-heading {
    display: grid;
    gap: 2px;
    flex: none;
  }

  .zeus-observe-heading strong {
    letter-spacing: 0.04em;
    font-weight: 550;
  }

  .zeus-observe-heading span {
    color: var(--color-muted);
    font-size: 10px;
  }

  .zeus-observe-buttons {
    display: flex;
    flex: none;
    gap: 6px;
    flex-wrap: wrap;
  }

  .zeus-observe-buttons button {
    padding: 5px 10px;
    border: 1px solid var(--zeus-work-edge, var(--color-border));
    border-radius: var(--radius-control);
    background: var(--color-raised);
    color: inherit;
    cursor: pointer;
    font-size: 11px;
  }

  .zeus-observe-buttons button:disabled {
    cursor: progress;
    opacity: 0.55;
  }

  .zeus-observe-buttons button:focus-visible {
    outline: 2px solid var(--color-text);
    outline-offset: 2px;
  }

  .zeus-observe-status {
    flex: 1;
    min-width: 0;
    color: var(--color-muted);
  }

  .zeus-observe-report {
    display: grid;
    flex: 1 1 100%;
    gap: 4px;
    min-width: 0;
    padding: 10px 12px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    color: var(--color-muted);
  }

  .zeus-observe-report strong {
    color: var(--color-text);
  }

  @media (width <= 980px) {
    .zeus-observe-preflight {
      flex-wrap: wrap;
    }

    .zeus-observe-status {
      flex-basis: 100%;
    }
  }

  @media (forced-colors: active) {
    .zeus-observe-preflight {
      border-color: CanvasText;
      background: Canvas;
      color: CanvasText;
    }

    .zeus-observe-buttons button {
      border-color: ButtonText;
      background: ButtonFace;
      color: ButtonText;
    }
  }
</style>
