<script lang="ts">
  import "$app/zeus/work-native.css";
  import { onMount, untrack } from "svelte";
  import { tabs } from "$domain/tabs";
  import { surface } from "$domain/surface";
  import { layout } from "$domain/layout";
  import { preferences } from "$domain/preferences";
  import { workPane, type WorkPaneRect } from "$domain/work-pane";
  import { workSession, type WorkSession } from "$domain/work";
  import { ModelsSession, keyedProviders, pickerGroups, usable } from "$domain/ai";
  import ZeusWorkMotion from "$app/zeus/ZeusWorkMotion.svelte";
  import { zeusObserveQa as invokeObserve } from "$shared/ipc/zeus-observe";
  import type {
    TabView,
    WorkArtifactV1_Deserialize,
    WorkExecutionFact_Deserialize,
    WorkModelReasoning,
    WorkStepFact_Deserialize,
  } from "$shared/ipc/bindings";

  let { onopenmodelsettings }: { onopenmodelsettings?: () => void } = $props();

  let profile = $derived(tabs.profile());
  let workProfile = $derived(profile && profile.kind !== "incognito" ? profile.id : null);
  let activeTab = $derived<TabView | null>(tabs.activeTab() ?? null);

  function isWebTab(tab: TabView | null): tab is TabView {
    if (!tab?.url) return false;
    return /^https?:\/\//i.test(tab.url);
  }

  let liveTab = $derived(isWebTab(activeTab) ? activeTab : null);
  let openWebTabs = $derived(tabs.tabs().filter((tab) => isWebTab(tab)));
  let attachedTabIds = $state<string[]>([]);
  let attachedTabs = $derived(openWebTabs.filter((tab) => attachedTabIds.includes(tab.id)));
  let liveHost = $derived.by(() => {
    if (!liveTab?.url) return "";
    try {
      return new URL(liveTab.url).host;
    } catch {
      return liveTab.title || "";
    }
  });

  function hostOf(url: string | null | undefined, fallback: string): string {
    if (!url) return fallback;
    try {
      return new URL(url).host;
    } catch {
      return fallback;
    }
  }

  // Native live WebView2 stage beside the chat panel (keeps YouTube/sites visible).
  let stageEl = $state<HTMLElement | null>(null);
  let paneHole = $derived(layout.workPane());
  let shownTabId = $state<string | null>(null);
  let paneError = $state(false);
  let resizeFrame = 0;

  function measureRect(): WorkPaneRect | null {
    if (!stageEl) return null;
    const box = stageEl.getBoundingClientRect();
    if (box.width < 120 || box.height < 120) return null;
    return { x: box.left, y: box.top, width: box.width, height: box.height };
  }

  async function syncPane(targetTabId: string | null) {
    if (!targetTabId) {
      if (shownTabId !== null || paneHole) {
        shownTabId = null;
        void workPane.hide();
      }
      return;
    }
    const rect = measureRect();
    if (!rect) return;
    if (paneHole?.tab === targetTabId) {
      shownTabId = targetTabId;
      paneError = false;
      const unchanged =
        rect.x != null &&
        rect.y != null &&
        rect.width != null &&
        rect.height != null &&
        Math.abs(rect.x - paneHole.x) <= 2 &&
        Math.abs(rect.y - paneHole.y) <= 2 &&
        Math.abs(rect.width - paneHole.width) <= 2 &&
        Math.abs(rect.height - paneHole.height) <= 2;
      if (!unchanged) {
        workPane.setRect(rect, paneHole.generation);
      }
      return;
    }
    shownTabId = targetTabId;
    paneError = false;
    const result = await workPane.show({ kind: "tab", id: targetTabId }, rect).catch(() => null);
    if (
      !result ||
      (result.outcome !== "applied" && result.outcome !== "deferred" && result.outcome !== "no_op")
    ) {
      paneError = true;
    }
  }

  $effect(() => {
    const targetId = liveTab?.id ?? null;
    const el = stageEl;
    if (!el) {
      if (!targetId && (shownTabId || paneHole)) {
        shownTabId = null;
        void workPane.hide();
      }
      return;
    }
    const schedule = () => {
      cancelAnimationFrame(resizeFrame);
      resizeFrame = requestAnimationFrame(() => {
        void syncPane(targetId);
      });
    };
    schedule();
    const observer = new ResizeObserver(schedule);
    observer.observe(el);
    window.addEventListener("resize", schedule);
    return () => {
      cancelAnimationFrame(resizeFrame);
      observer.disconnect();
      window.removeEventListener("resize", schedule);
    };
  });

  // Inline permission prompt & page diagnosis state (replaces top banner).
  let observeSupported = $state(false);
  let permissionPromptOpen = $state(false);
  let diagnosing = $state(false);

  onMount(() => {
    let alive = true;
    void invokeObserve<boolean>("zeus_observe_qa_supported")
      .then((ok) => {
        if (alive) observeSupported = ok;
      })
      .catch(() => {});
    return () => {
      alive = false;
      cancelAnimationFrame(resizeFrame);
      void workPane.hide();
    };
  });

  type NativeSnapshot = {
    status: string;
    dom?: { nodes: number | null; max_reported: number };
    console?: { warnings: number | null; errors: number | null };
    network?: { requests: number | null; failed_or_cancelled: number | null };
    developer_telemetry?: Record<string, unknown> | null;
  };

  function requestPageDiagnose() {
    if (!observeSupported || diagnosing) return;
    const mode = preferences.value("work.native-diagnostics");
    if (mode === "always" || mode === "full") {
      void runPageDiagnose();
    } else {
      permissionPromptOpen = true;
    }
  }

  async function answerPermission(choice: "once" | "always" | "deny") {
    permissionPromptOpen = false;
    if (choice === "deny") return;
    if (choice === "always") {
      await preferences.set("work.native-diagnostics", "always").catch(() => {});
    }
    await runPageDiagnose();
  }

  async function runPageDiagnose() {
    if (!observeSupported || diagnosing) return;
    diagnosing = true;
    localError = null;
    try {
      const armed = await invokeObserve<string>("zeus_observe_qa_arm");
      if (armed !== "armed_no_collection") {
        localError =
          armed === "cancelled"
            ? "ページ診断をキャンセルしました。"
            : "診断できるWebページを開いてからもう一度お試しください。";
        return;
      }
      const report = await invokeObserve<NativeSnapshot>("zeus_observe_qa_snapshot");
      void invokeObserve("zeus_observe_qa_stop").catch(() => {});
      if (report.status !== "partial") {
        localError = "ページ診断を取得できませんでした。";
        return;
      }
      const lines = [
        `ページ診断結果 (${liveHost || "現在のタブ"}):`,
        `DOMノード: ${report.dom?.nodes ?? "未計測"} / Console 警告: ${report.console?.warnings ?? 0} / エラー: ${report.console?.errors ?? 0} / 通信開始: ${report.network?.requests ?? 0} / 失敗・中断: ${report.network?.failed_or_cancelled ?? 0}`,
      ];
      if (report.developer_telemetry) {
        lines.push("```json", JSON.stringify(report.developer_telemetry, null, 2), "```");
      }
      lines.push("この結果をもとに遅延や異常の原因と対策を簡潔に整理してください。");
      await sendMessage(lines.join("\n"));
    } catch {
      localError = "ページ診断の実行に失敗しました。";
    } finally {
      diagnosing = false;
    }
  }

  // Work & Models sessions
  let session = $state.raw<WorkSession | null>(null);
  let modelsSession = $state.raw<ModelsSession | null>(null);

  $effect(() => {
    const id = workProfile;
    if (!id) {
      session = null;
      modelsSession = null;
      return;
    }
    const work = untrack(() => workSession(id));
    const models = new ModelsSession(id);
    session = work;
    modelsSession = models;
    void work.start();
    void models.start();
    return () => {
      work.stopObserving();
      models.dispose();
    };
  });

  const models = $derived(modelsSession?.models ?? null);
  const anyModelReady = $derived(
    !!models &&
      (usable(models, "codex") || keyedProviders.some((provider) => usable(models, provider))),
  );
  const effectiveLead = $derived.by(() => {
    const leadId = models?.effective.lead;
    if (!leadId || !models) return null;
    return models.entries.find((entry) => entry.id === leadId)?.display_name ?? null;
  });
  const readyModels = $derived(
    models ? pickerGroups(models, "lead").ready.flatMap((group) => group.entries) : [],
  );
  let modelMenuOpen = $state(false);
  let reducedMotion = $state(false);

  onMount(() => {
    const mq = window.matchMedia("(prefers-reduced-motion: reduce)");
    reducedMotion = mq.matches;
    const onChange = (event: MediaQueryListEvent) => {
      reducedMotion = event.matches;
    };
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  });

  async function selectLeadModel(id: string) {
    modelMenuOpen = false;
    if (!modelsSession) return;
    await modelsSession.choose("lead", id);
  }

  function cleanWorkTitle(raw: string): string {
    let text = raw.trim();
    text = text.replace(/^\[(?:開いているページ|参照タブ)[^\]]*\]\s*/g, "").trim();
    const lines = text
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter((line) => line.length > 0 && !line.startsWith("[開いているページ:"));
    return lines[0] ?? raw.trim();
  }

  const effortShort: Record<WorkModelReasoning, string> = {
    low: "低",
    medium: "中",
    high: "高",
    xhigh: "超高",
    max: "最大",
  };
  const effortLevels = $derived.by(() => {
    const leadId = models?.effective.lead;
    if (!leadId || !models) return [] as WorkModelReasoning[];
    return models.efforts.find((entry) => entry.id === leadId)?.levels ?? [];
  });
  const currentEffort = $derived<WorkModelReasoning | null>(models?.effort ?? null);
  const effortBusy = $derived(modelsSession?.busy === "effort");

  function chooseEffort(level: WorkModelReasoning) {
    if (!modelsSession || effortBusy) return;
    void modelsSession.setEffort(currentEffort === level ? null : level);
  }

  let draft = $state("");
  let sending = $state(false);
  let deletingId = $state<string | null>(null);
  let localError = $state<string | null>(null);
  let threadEl = $state<HTMLElement | null>(null);

  const projection = $derived(session?.projection ?? null);
  const recentWorks = $derived((session?.works ?? []).slice(0, 24));
  const executions = $derived<WorkExecutionFact_Deserialize[]>(projection?.executions ?? []);
  const activeExecution = $derived(
    executions.find(
      (entry) =>
        (entry.status === "running" || entry.status === "approved") &&
        !(projection?.interrupted ?? []).includes(entry.id),
    ) ?? null,
  );
  const running = $derived(!!activeExecution || sending);
  const pulseSeq = $derived(
    executions.reduce((sum, exec) => sum + (exec.steps?.length ?? 0), 0),
  );
  const followups = $derived(session?.followups ?? []);

  function extractArtifactText(artifact: WorkArtifactV1_Deserialize): string | null {
    const raw = artifact.data as Record<string, unknown>;
    const header = artifact.title?.trim() ? `【${artifact.title.trim()}】\n` : "";
    if (typeof raw.markdown === "string" && raw.markdown.trim()) {
      return `${header}${raw.markdown.trim()}`;
    }
    if (typeof raw.body === "string" && raw.body.trim()) {
      return `${header}${raw.body.trim()}`;
    }
    if (typeof raw.text === "string" && raw.text.trim()) {
      return `${header}${raw.text.trim()}`;
    }
    if (Array.isArray(raw.paragraphs) && raw.paragraphs.length > 0) {
      const text = raw.paragraphs
        .filter((p): p is string => typeof p === "string" && p.trim().length > 0)
        .join("\n\n");
      if (text) return `${header}${text}`;
    }
    if (Array.isArray(raw.items) && raw.items.length > 0) {
      const lines = raw.items
        .map((item) => {
          if (typeof item === "string") return `・${item}`;
          if (item && typeof item === "object") {
            const obj = item as Record<string, unknown>;
            const main =
              (typeof obj.claim === "string" && obj.claim) ||
              (typeof obj.title === "string" && obj.title) ||
              (typeof obj.label === "string" && obj.label) ||
              (typeof obj.text === "string" && obj.text) ||
              "";
            const detail =
              (typeof obj.detail === "string" && obj.detail) ||
              (typeof obj.summary === "string" && obj.summary) ||
              "";
            if (main && detail) return `・${main} — ${detail}`;
            if (main) return `・${main}`;
            if (detail) return `・${detail}`;
          }
          return "";
        })
        .filter(Boolean);
      if (lines.length > 0) return `${header}${lines.join("\n")}`;
    }
    if (Array.isArray(raw.rows) && raw.rows.length > 0) {
      const cols = Array.isArray(raw.columns)
        ? raw.columns.filter((c): c is string => typeof c === "string").join(" | ")
        : "";
      const rowLines = raw.rows
        .map((row) =>
          Array.isArray(row)
            ? row.map((cell) => (typeof cell === "string" ? cell : String(cell ?? ""))).join(" | ")
            : "",
        )
        .filter(Boolean);
      if (rowLines.length > 0) {
        return `${header}${cols ? `${cols}\n` : ""}${rowLines.join("\n")}`;
      }
    }
    if (typeof raw.summary === "string" && raw.summary.trim()) {
      return `${header}${raw.summary.trim()}`;
    }
    return null;
  }

  function executionReply(exec: WorkExecutionFact_Deserialize): string | null {
    const parts: string[] = [];
    for (const artifact of exec.artifacts) {
      const text = extractArtifactText(artifact);
      if (text) parts.push(text);
    }
    if (parts.length > 0) return parts.join("\n\n");
    const steps: WorkStepFact_Deserialize[] = exec.steps ?? [];
    for (let i = steps.length - 1; i >= 0; i--) {
      const step = steps[i];
      if (!step) continue;
      if (step.kind.kind === "finish" && step.note) return step.note;
      if (step.note) return step.note;
    }
    return null;
  }

  function executionSteps(exec: WorkExecutionFact_Deserialize): string[] {
    return (exec.steps ?? [])
      .map((step) => step.note?.trim() ?? "")
      .filter(Boolean)
      .slice(-4);
  }

  async function sendMessage(overrideText?: string) {
    const text = (overrideText ?? draft).trim();
    const current = session;
    if (!text || !current || sending) return;
    localError = null;
    sending = true;
    if (!overrideText) draft = "";
    try {
      const contextLines: string[] = [];
      if (liveTab?.url) {
        contextLines.push(`[開いているページ: ${liveTab.title || liveHost} (${liveTab.url})]`);
      } else if (attachedTabs.length > 0) {
        for (const tab of attachedTabs) {
          contextLines.push(`[参照タブ: ${tab.title || hostOf(tab.url, "タブ")} (${tab.url})]`);
        }
      }
      const promptWithContext =
        contextLines.length > 0 ? `${contextLines.join("\n")}\n${text}` : text;
      if (activeExecution) {
        const steered = await current.steer(promptWithContext);
        if (!steered) current.enqueue(promptWithContext);
      } else if (current.selected && current.projection) {
        const ok = await current.continueWith(promptWithContext, null);
        if (!ok) localError = "実行を開始できませんでした。モデル設定を確認してください。";
      } else {
        const created = await current.create(promptWithContext);
        if (!created) {
          localError = "チャットを作成できませんでした。";
          return;
        }
        const ok = await current.run(null);
        if (!ok) localError = "実行を開始できませんでした。モデル設定を確認してください。";
      }
    } catch {
      localError = "送信中にエラーが発生しました。";
    } finally {
      sending = false;
      requestAnimationFrame(() => {
        if (threadEl) threadEl.scrollTop = threadEl.scrollHeight;
      });
    }
  }

  async function removeWork(event: MouseEvent, id: string, revision: string) {
    event.stopPropagation();
    if (!session || deletingId) return;
    deletingId = id;
    try {
      await session.deleteWork(id, revision);
    } finally {
      deletingId = null;
    }
  }

  function resetChat() {
    localError = null;
    session?.back();
  }

  function stopRun() {
    if (!session || !activeExecution) return;
    void session.execute({ kind: "cancel", execution: activeExecution.id });
  }

  function openWork(id: string) {
    localError = null;
    void session?.open(id);
  }

  function toggleAttachTab(id: string) {
    if (attachedTabIds.includes(id)) {
      attachedTabIds = attachedTabIds.filter((item) => item !== id);
    } else {
      attachedTabIds = [...attachedTabIds, id];
    }
  }

  function closeAgent() {
    void surface.open(null);
  }

  function openModelSettings() {
    if (onopenmodelsettings) onopenmodelsettings();
    else void surface.open("settings");
  }

  function onComposerKeydown(event: KeyboardEvent) {
    if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      void sendMessage();
    }
  }

  const quickPrompts = $derived(
    liveTab
      ? ["このページの要点を整理して", "読み込みや挙動の気になる点を確認して"]
      : ["開いているタブの情報を整理して", "YouTube の動作や設定を相談したい"],
  );
</script>

<section
  class="workspace zeus-work zeus-agent-layout"
  data-has-page={liveTab ? "true" : "false"}
  aria-label="Zeus AI エージェント"
>
  {#if liveTab}
    <div class="zeus-live-stage" bind:this={stageEl} aria-label="表示中のページ">
      {#if paneError}
        <p class="zeus-stage-fallback">ページ表示を再接続しています…</p>
      {/if}
    </div>
  {:else}
    <nav class="zeus-agent-rail" aria-label="チャット履歴と開いているタブ">
      <div class="rail-top">
        <button type="button" class="rail-new-btn" onclick={resetChat}>+ 新しいチャット</button>
      </div>

      {#if openWebTabs.length > 0}
        <div class="rail-section">
          <span class="rail-label">参照するタブを選択</span>
          <div class="rail-list">
            {#each openWebTabs as tab (tab.id)}
              {@const selected = attachedTabIds.includes(tab.id)}
              <button
                type="button"
                class="rail-item"
                data-selected={selected ? "true" : "false"}
                title={tab.url ?? ""}
                onclick={() => toggleAttachTab(tab.id)}
              >
                <span
                  class="rail-dot"
                  data-selected={selected ? "true" : "false"}
                  aria-hidden="true"
                ></span>
                <span class="rail-item-text">{tab.title || hostOf(tab.url, "タブ")}</span>
              </button>
            {/each}
          </div>
        </div>
      {/if}

      {#if recentWorks.length > 0}
        <div class="rail-section rail-history">
          <span class="rail-label">最近のチャット</span>
          <div class="rail-list scrolls">
            {#each recentWorks as item (item.id)}
              <div class="rail-row" data-active={session?.selected === item.id ? "true" : "false"}>
                <button
                  type="button"
                  class="rail-item"
                  title={cleanWorkTitle(item.objective)}
                  onclick={() => openWork(item.id)}
                >
                  <span class="rail-item-text">{cleanWorkTitle(item.objective)}</span>
                </button>
                <button
                  type="button"
                  class="rail-delete"
                  aria-label="チャットを削除"
                  title="削除"
                  disabled={deletingId === item.id}
                  onclick={(event) => void removeWork(event, item.id, item.revision)}
                >
                  ×
                </button>
              </div>
            {/each}
          </div>
        </div>
      {/if}
    </nav>
  {/if}

  <main class="zeus-agent-panel" aria-label="AI チャットエージェント">
    <header class="agent-header">
      <div class="agent-title-group">
        <button type="button" class="agent-back-btn" onclick={closeAgent}>
          <span aria-hidden="true">←</span>
          <span>ブラウズに戻る</span>
        </button>
        {#if liveHost}
          <span class="agent-page-pill" title={liveTab?.url ?? ""}>{liveHost}</span>
        {/if}
      </div>
      <div class="agent-header-actions">
        <div class="agent-model-wrap">
          <button
            type="button"
            class="agent-model-btn"
            aria-expanded={modelMenuOpen}
            aria-haspopup="menu"
            title="使用モデルを切り替え"
            onclick={() => {
              if (readyModels.length > 0) {
                modelMenuOpen = !modelMenuOpen;
              } else {
                openModelSettings();
              }
            }}
          >
            <span>{effectiveLead ?? "モデル設定"}</span>
            <span class="agent-model-caret" aria-hidden="true">▾</span>
          </button>
          {#if modelMenuOpen}
            <div class="agent-model-menu" role="menu">
              {#each readyModels as entry (entry.id)}
                <button
                  type="button"
                  role="menuitemradio"
                  aria-checked={models?.effective.lead === entry.id}
                  class="agent-model-option"
                  data-selected={models?.effective.lead === entry.id ? "true" : "false"}
                  onclick={() => void selectLeadModel(entry.id)}
                >
                  <span>{entry.display_name}</span>
                  {#if models?.effective.lead === entry.id}
                    <span class="agent-model-check" aria-hidden="true">✓</span>
                  {/if}
                </button>
              {/each}
              <div class="agent-model-sep"></div>
              <button
                type="button"
                role="menuitem"
                class="agent-model-option muted"
                onclick={() => {
                  modelMenuOpen = false;
                  openModelSettings();
                }}
              >
                <span>API キー・詳細設定…</span>
              </button>
            </div>
          {/if}
        </div>
        {#if projection}
          <button type="button" class="agent-ghost-btn" onclick={resetChat}>新規</button>
        {/if}
      </div>
    </header>

    {#if !workProfile}
      <div class="agent-thread">
        <p class="reply-muted">プライベートウィンドウでは AI エージェントを利用できません。</p>
      </div>
    {:else}
      <div class="agent-thread scrolls" bind:this={threadEl}>
        <div class="agent-column">
          {#if models !== null && !anyModelReady}
            <div class="agent-inline-notice" role="status">
              <span>AI モデルが未接続です（ChatGPT サインインまたは API キー設定）</span>
              <button type="button" class="inline-action" onclick={openModelSettings}>
                設定を開く
              </button>
            </div>
          {/if}

          {#if executions.length === 0}
            <div class="agent-welcome">
              {#if liveTab}
                <span class="welcome-kicker">{liveHost}</span>
              {/if}
              <h3>{liveTab ? "このページについて" : "何を進めましょうか"}</h3>
              <div class="agent-quick-list">
                {#each quickPrompts as prompt (prompt)}
                  <button
                    type="button"
                    class="agent-quick-row-btn"
                    disabled={running}
                    onclick={() => void sendMessage(prompt)}
                  >
                    <span>{prompt}</span>
                    <span class="quick-arrow" aria-hidden="true">→</span>
                  </button>
                {/each}
              </div>
            </div>
          {:else}
            {#each executions as exec (exec.id)}
              {@const reply = executionReply(exec)}
              {@const steps = executionSteps(exec)}
              <article class="turn">
                {#if projection?.work.objective}
                  <div class="msg-user">
                    <p>{cleanWorkTitle(projection.work.objective)}</p>
                  </div>
                {/if}
                <div class="msg-assistant" data-status={exec.status}>
                  {#if exec.status === "running" || exec.status === "approved"}
                    <div class="status-line">
                      <span class="pulse-dot" aria-hidden="true"></span>
                      <span>考えています…</span>
                    </div>
                  {/if}
                  {#if reply}
                    <div class="prose">{reply}</div>
                  {:else if steps.length > 0}
                    <ul class="step-list">
                      {#each steps as step, idx (idx)}
                        <li>{step}</li>
                      {/each}
                    </ul>
                  {:else if exec.status === "failed" || exec.status === "cancelled"}
                    <p class="reply-muted">
                      {exec.status === "cancelled"
                        ? "実行を中断しました。"
                        : "応答を完了できませんでした。"}
                    </p>
                  {/if}
                </div>
              </article>
            {/each}

            {#if followups.length > 0 && !running}
              <div class="agent-quick-row">
                {#each followups as item (item)}
                  <button
                    type="button"
                    class="agent-quick-pill"
                    onclick={() => void sendMessage(item)}
                  >
                    {item}
                  </button>
                {/each}
              </div>
            {/if}
          {/if}

          {#if localError || session?.failure}
            <p class="agent-error" role="alert">
              {localError ?? "エージェントとの通信に問題が発生しました。"}
            </p>
          {/if}
        </div>
      </div>

      <div class="agent-dock">
        {#if permissionPromptOpen}
          <div class="permission-pop" role="dialog" aria-label="ページアクセス許可">
            <div class="permission-copy">
              <strong>{liveHost || "現在のページ"} の診断情報へのアクセス</strong>
              <p>ページの状態・エラー・通信状況を読み取り、このチャットへ渡しますか？</p>
            </div>
            <div class="permission-actions">
              <button
                type="button"
                class="perm-btn primary"
                onclick={() => void answerPermission("once")}
              >
                今回だけ許可
              </button>
              <button
                type="button"
                class="perm-btn"
                onclick={() => void answerPermission("always")}
              >
                常に許可
              </button>
              <button
                type="button"
                class="perm-btn ghost"
                onclick={() => void answerPermission("deny")}
              >
                拒否
              </button>
            </div>
          </div>
        {/if}

        <ZeusWorkMotion
          variant="meridian"
          {running}
          {pulseSeq}
          reduced={reducedMotion}
        />

        <div class="composer-row">
          <form
            class="composer-capsule"
            onsubmit={(event) => {
              event.preventDefault();
              void sendMessage();
            }}
          >
          {#if !liveTab && attachedTabs.length > 0}
            <div class="attached-strip">
              {#each attachedTabs as tab (tab.id)}
                <button
                  type="button"
                  class="attached-chip"
                  title="クリックで参照を解除"
                  onclick={() => toggleAttachTab(tab.id)}
                >
                  <span>@{hostOf(tab.url, tab.title || "タブ")}</span>
                  <span aria-hidden="true">×</span>
                </button>
              {/each}
            </div>
          {/if}
          <textarea
            bind:value={draft}
            rows="1"
            placeholder={liveTab
              ? `${liveHost || "このページ"} について聞く…`
              : "メッセージを入力…"}
            onkeydown={onComposerKeydown}
            disabled={sending}></textarea>
          <div class="composer-bar">
            <div class="composer-left">
              {#if observeSupported}
                <button
                  type="button"
                  class="composer-tool-btn"
                  disabled={diagnosing}
                  onclick={requestPageDiagnose}
                >
                  {diagnosing ? "診断中…" : "ページ診断"}
                </button>
              {/if}
              {#if effortLevels.length > 0}
                <div class="effort-group" role="group" aria-label="推論エフォート">
                  {#each effortLevels as level (level)}
                    <button
                      type="button"
                      class="effort-pill"
                      aria-pressed={currentEffort === level}
                      disabled={effortBusy}
                      onclick={() => chooseEffort(level)}
                    >
                      {effortShort[level]}
                    </button>
                  {/each}
                </div>
              {/if}
            </div>
            <div class="composer-right">
              {#if activeExecution}
                <button type="button" class="composer-stop" onclick={stopRun}>停止</button>
              {/if}
              <button type="submit" class="composer-send" disabled={!draft.trim() || sending}>
                {running ? "追記" : "送信"}
              </button>
            </div>
          </div>
          </form>
          <div class="composer-astrolabe" title="Zeus 稼働計器">
            <ZeusWorkMotion
              variant="astrolabe"
              size={60}
              {running}
              {pulseSeq}
              reduced={reducedMotion}
            />
          </div>
        </div>
      </div>
    {/if}
  </main>
</section>
