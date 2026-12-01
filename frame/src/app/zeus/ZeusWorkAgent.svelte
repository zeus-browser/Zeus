<script lang="ts">
  import "$app/zeus/work-native.css";
  import { onMount, untrack } from "svelte";
  import { tabs } from "$domain/tabs";
  import { surface } from "$domain/surface";
  import { layout } from "$domain/layout";
  import { workPane, type WorkPaneRect } from "$domain/work-pane";
  import { workSession, type WorkSession } from "$domain/work";
  import { ModelsSession, keyedProviders, usable } from "$domain/ai";
  import { commands } from "$shared/ipc/bindings";
  import type {
    TabView,
    WorkArtifactV1_Deserialize,
    WorkExecutionFact_Deserialize,
    WorkModelReasoning,
    WorkStepFact_Deserialize,
  } from "$shared/ipc/bindings";
  import ZeusObserveReadiness from "$app/zeus/ZeusObserveReadiness.svelte";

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

  // Live native WebView2 stage beside the chat panel (so YouTube/sites stay visible).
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
    if (shownTabId === targetTabId && paneHole?.tab === targetTabId) {
      workPane.setRect(rect, paneHole.generation);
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

  onMount(() => {
    return () => {
      cancelAnimationFrame(resizeFrame);
      void workPane.hide();
    };
  });

  // Work & Models sessions (real Rust Work engine + Codex/BYOK models + Reasoning Effort).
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
  let localError = $state<string | null>(null);
  let threadEl = $state<HTMLElement | null>(null);

  const projection = $derived(session?.projection ?? null);
  const recentWorks = $derived((session?.works ?? []).slice(0, 12));
  const executions = $derived<WorkExecutionFact_Deserialize[]>(projection?.executions ?? []);
  const activeExecution = $derived(
    executions.find(
      (entry) =>
        (entry.status === "running" || entry.status === "approved") &&
        !(projection?.interrupted ?? []).includes(entry.id),
    ) ?? null,
  );
  const running = $derived(!!activeExecution || sending);
  const followups = $derived(session?.followups ?? []);

  function extractArtifactText(artifact: WorkArtifactV1_Deserialize): string | null {
    const data = artifact.data;
    if (data.kind === "answer" && "markdown" in data && typeof data.markdown === "string") {
      return data.markdown.trim() || null;
    }
    if (data.kind === "document" && "paragraphs" in data && Array.isArray(data.paragraphs)) {
      return data.paragraphs.join("\n\n").trim() || null;
    }
    if (data.kind === "findings" && "items" in data && Array.isArray(data.items)) {
      const lines = data.items
        .map((item) => (typeof item.claim === "string" ? `・${item.claim}` : ""))
        .filter(Boolean);
      return lines.length ? lines.join("\n") : null;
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
      const promptWithContext = liveTab?.url
        ? `[開いているページ: ${liveTab.title || liveHost} (${liveTab.url})]\n${text}`
        : text;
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

  function resetChat() {
    localError = null;
    session?.back();
  }

  function openWork(id: string) {
    localError = null;
    void session?.open(id);
  }

  function activateWebTab(id: string) {
    void commands.tabsActivate(id);
  }

  function closeAgent() {
    void workPane.hide();
    void surface.open(null);
  }

  function openModelSettings() {
    void workPane.hide();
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
      ? [
          "このページの要点を簡潔にまとめて",
          "このページで読み込み遅延やエラーの原因になりそうな点を整理して",
          "このページの内容について質問したい",
        ]
      : [
          "今日の調べものを整理して",
          "開いているタブの情報をまとめて",
          "YouTube の動作や設定を確認したい",
        ],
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
        <span class="rail-kicker">ZEUS / STUDIO</span>
        <button type="button" class="rail-new-btn" onclick={resetChat}>+ 新しいチャット</button>
      </div>

      {#if openWebTabs.length > 0}
        <div class="rail-section">
          <span class="rail-label">開いているタブを横に並べる</span>
          <div class="rail-list">
            {#each openWebTabs as tab (tab.id)}
              <button
                type="button"
                class="rail-item"
                title={tab.url ?? ""}
                onclick={() => activateWebTab(tab.id)}
              >
                <span class="rail-dot" aria-hidden="true"></span>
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
              <button
                type="button"
                class="rail-item"
                data-active={session?.selected === item.id ? "true" : "false"}
                onclick={() => openWork(item.id)}
              >
                <span class="rail-item-text">{item.objective}</span>
              </button>
            {/each}
          </div>
        </div>
      {/if}
    </nav>
  {/if}

  <aside class="zeus-agent-panel" aria-label="AI チャットエージェント">
    <header class="agent-header">
      <div class="agent-title-group">
        <h2>Zeus Agent</h2>
        {#if liveHost}
          <span class="agent-page-pill" title={liveTab?.url ?? ""}>{liveHost}</span>
        {/if}
      </div>
      <div class="agent-header-actions">
        <button
          type="button"
          class="agent-icon-btn"
          title="モデル・Codex サインイン設定"
          onclick={openModelSettings}
        >
          {effectiveLead ?? "モデル設定"}
        </button>
        {#if projection}
          <button type="button" class="agent-icon-btn" title="新しいチャット" onclick={resetChat}>
            新規
          </button>
        {/if}
        <button
          type="button"
          class="agent-close-btn"
          aria-label="エージェントを閉じる"
          onclick={closeAgent}
        >
          ×
        </button>
      </div>
    </header>

    <div class="agent-diagnostics-slot">
      <ZeusObserveReadiness />
    </div>

    {#if !workProfile}
      <div class="agent-empty">
        <p>
          プライベートウィンドウでは AI
          エージェントを利用できません。通常ウィンドウで開いてください。
        </p>
      </div>
    {:else}
      <div class="agent-thread scrolls" bind:this={threadEl}>
        {#if !anyModelReady}
          <div class="agent-setup-card" role="status">
            <strong>AI モデルが未接続です</strong>
            <p>
              ChatGPT (Codex) でサインインするか API
              キーを設定すると、このページを見ながらチャットできます。
            </p>
            <button type="button" class="agent-setup-btn" onclick={openModelSettings}>
              設定 → モデルを開く
            </button>
          </div>
        {/if}

        {#if executions.length === 0}
          <div class="agent-welcome">
            <span class="welcome-kicker">{liveTab ? "PAGE CONTEXT ACTIVE" : "QUIET STUDIO"}</span>
            <h3>{liveTab ? "このページを見ながら進めましょう" : "何を進めましょうか？"}</h3>
            <p>
              {liveTab
                ? "左側のページを開いたまま、質問・要約・ページ診断をまとめて行えます。"
                : "左のタブ一覧からページを選んで並べるか、そのままチャットで依頼できます。"}
            </p>
            <div class="agent-quick-list">
              {#each quickPrompts as prompt (prompt)}
                <button
                  type="button"
                  class="agent-quick-chip"
                  disabled={running}
                  onclick={() => void sendMessage(prompt)}
                >
                  {prompt}
                </button>
              {/each}
            </div>
          </div>
        {:else}
          {#each executions as exec (exec.id)}
            {@const reply = executionReply(exec)}
            {@const steps = executionSteps(exec)}
            <div class="turn">
              {#if projection?.work.objective}
                <div class="bubble user">
                  <p>{projection.work.objective}</p>
                </div>
              {/if}
              <div class="bubble assistant" data-status={exec.status}>
                {#if exec.status === "running" || exec.status === "approved"}
                  <div class="status-line">
                    <span class="pulse-dot" aria-hidden="true"></span>
                    <span>処理しています…</span>
                  </div>
                {/if}
                {#if reply}
                  <div class="reply-text">{reply}</div>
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
                      : "応答を完了できませんでした。モデル設定を確認してください。"}
                  </p>
                {/if}
              </div>
            </div>
          {/each}

          {#if followups.length > 0 && !running}
            <div class="agent-quick-list">
              {#each followups as item (item)}
                <button
                  type="button"
                  class="agent-quick-chip"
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

      <form
        class="agent-composer"
        onsubmit={(event) => {
          event.preventDefault();
          void sendMessage();
        }}
      >
        <div class="composer-shell">
          <textarea
            bind:value={draft}
            rows="2"
            placeholder={liveTab
              ? `${liveHost || "このページ"} について聞く・依頼する…`
              : "メッセージを入力…"}
            onkeydown={onComposerKeydown}
            disabled={sending}></textarea>
          <div class="composer-bar">
            <div class="composer-controls">
              {#if effortLevels.length > 0}
                <div class="effort-group" role="group" aria-label="推論エフォート">
                  <span class="effort-label">推論</span>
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
              {:else}
                <span class="composer-hint">Enter で送信 · Shift+Enter で改行</span>
              {/if}
            </div>
            <button type="submit" class="composer-send" disabled={!draft.trim() || sending}>
              {running ? "追記" : "送信"}
            </button>
          </div>
        </div>
      </form>
    {/if}
  </aside>
</section>
