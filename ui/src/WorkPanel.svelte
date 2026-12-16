<script lang="ts">
  import { onMount } from "svelte";
  import {
    Activity,
    Check,
    ChevronDown,
    ChevronRight,
    Copy,
    Cpu,
    OctagonX,
    Send,
    Sparkles,
    X,
  } from "@lucide/svelte";
  import {
    ipc,
    type AgentStatus,
    type AiProvidersResponse,
    type ChatMessage,
    type PermissionTier,
  } from "./ipc";

  let { mode, onclose }: { mode: "fullscreen" | "side_panel"; onclose: () => void } = $props();

  interface LogEntry {
    id: number;
    role: "user" | "zeus";
    title: string;
    body: string;
    detail?: string;
  }

  let status = $state<AgentStatus>({
    permission_tier: "ask",
    mcp_url: "",
    mcp_token: "",
    stopped: false,
    active_run_id: "",
  });
  let running = $state(false);
  let showDev = $state(false);
  let modelMenuOpen = $state(false);
  let effortMenuOpen = $state(false);
  let promptInput = $state("");
  let copied = $state(false);
  let entries = $state<LogEntry[]>([]);
  let chatHistory = $state<ChatMessage[]>([]);
  let aiStatus = $state<AiProvidersResponse | null>(null);
  let reasoningEffort = $state("auto");
  let nextId = 1;

  const shortProvider: Record<string, string> = {
    chatgpt_oauth: "ChatGPT",
    openai: "OpenAI",
    anthropic: "Anthropic",
    gemini: "Google",
    deepseek: "DeepSeek",
    xai: "xAI",
    mistral: "Mistral",
    groq: "Groq",
    cerebras: "Cerebras",
    openrouter: "OpenRouter",
  };

  const efforts = [
    { id: "auto", label: "Auto" },
    { id: "low", label: "Low" },
    { id: "medium", label: "Medium" },
    { id: "high", label: "High" },
    { id: "xhigh", label: "XHigh" },
    { id: "max", label: "Max" },
  ] as const;

  let visibleProviders = $derived.by(() => {
    if (!aiStatus) return [];
    const configured = aiStatus.providers.filter((p) => p.configured);
    return configured.length > 0 ? configured : aiStatus.providers.slice(0, 3);
  });

  let effortLabel = $derived(
    efforts.find((e) => e.id === reasoningEffort)?.label ?? "Auto",
  );

  async function refresh() {
    const [ag, ai, re] = await Promise.all([
      ipc.agentStatus().catch(() => null),
      ipc.aiProvidersStatus().catch(() => null),
      ipc.settingGet("ai.reasoning").catch(() => null),
    ]);
    if (ag) status = ag;
    if (ai) aiStatus = ai;
    if (re) reasoningEffort = re;
  }

  function pushLog(role: "user" | "zeus", title: string, body: string, detail?: string) {
    entries = [...entries, { id: nextId++, role, title, body, detail }];
  }

  async function runDiagnostic(tool: string, label: string, args: Record<string, unknown> = {}) {
    running = true;
    pushLog("user", label, tool);
    try {
      const res = await ipc.agentCallTool(tool, args);
      const text = JSON.stringify(res, null, 2);
      pushLog("zeus", `${label} — 完了`, summarize(tool, res), text);
    } catch (e) {
      pushLog("zeus", `${label} — 失敗`, String(e));
    } finally {
      running = false;
      await refresh();
    }
  }

  function summarize(tool: string, res: unknown): string {
    if (!res || typeof res !== "object") return String(res);
    const r = res as Record<string, unknown>;
    if (tool === "sample_os_processes" && typeof r.process_count === "number") {
      const mb = Math.round(Number(r.total_working_set_bytes ?? 0) / (1024 * 1024));
      return `プロセス数: ${r.process_count} / Working Set: ${mb} MB`;
    }
    if (tool === "list_tabs" && Array.isArray(r.tabs)) {
      return `タブ数: ${r.tabs.length}`;
    }
    return "完了しました";
  }

  async function submitPrompt() {
    const q = promptInput.trim();
    if (!q || running) return;
    promptInput = "";
    if (q === "このページを診断" || q === "/diagnose") {
      await runDiagnostic("collect_metrics", "このページを診断");
      return;
    }
    running = true;
    pushLog("user", "あなた", q);
    const nextMessages: ChatMessage[] = [...chatHistory, { role: "user", content: q }];
    try {
      const reply = await ipc.aiChat(nextMessages);
      chatHistory = [...nextMessages, { role: "assistant", content: reply.content }];
      pushLog("zeus", reply.model, reply.content);
    } catch (e) {
      pushLog("zeus", "エラー", String(e));
    } finally {
      running = false;
      await refresh();
    }
  }

  async function pickModel(provider: string, model: string) {
    modelMenuOpen = false;
    await ipc.aiSetModel(provider, model);
    aiStatus = await ipc.aiProvidersStatus();
  }

  async function pickEffort(id: string) {
    effortMenuOpen = false;
    reasoningEffort = id;
    await ipc.settingSet("ai.reasoning", id);
  }

  async function setTier(tier: PermissionTier) {
    await ipc.agentSetPermission(tier);
    await refresh();
  }

  async function copyMcpConfig() {
    const snippet = JSON.stringify(
      { url: status.mcp_url, headers: { Authorization: `Bearer ${status.mcp_token}` } },
      null,
      2,
    );
    await navigator.clipboard.writeText(snippet);
    copied = true;
    window.setTimeout(() => (copied = false), 1500);
  }

  onMount(() => {
    void refresh();
    const closeMenus = () => {
      modelMenuOpen = false;
      effortMenuOpen = false;
    };
    window.addEventListener("click", closeMenus);
    return () => window.removeEventListener("click", closeMenus);
  });
</script>

<section class="work-shell" data-mode={mode}>
  <header class="work-header">
    <div class="work-title">
      <Sparkles size={15} />
      <h2>Zeus Work</h2>
      {#if running}<span class="running-dot" aria-label="実行中"></span>{/if}
      {#if status.stopped}<span class="stopped-pill">停止中</span>{/if}
    </div>
    <div class="work-head-btns">
      <button
        class="stop-btn"
        title="即時停止"
        onclick={async () => {
          await ipc.agentStop();
          await refresh();
        }}
      >
        <OctagonX size={13} /> Stop
      </button>
      <button class="icon-btn" title="閉じる" onclick={onclose}><X size={16} /></button>
    </div>
  </header>

  <div class="work-stream">
    {#if entries.length === 0}
      <div class="work-welcome">
        <div class="quick-actions">
          <button
            class="primary-btn"
            disabled={running}
            onclick={() => void runDiagnostic("collect_metrics", "このページを診断")}
          >
            <Activity size={14} /> このページを診断
          </button>
          <button
            class="ghost-btn"
            disabled={running}
            onclick={() => void runDiagnostic("sample_os_processes", "OS プロセス計測")}
          >
            <Cpu size={14} /> OS プロセス計測
          </button>
        </div>
      </div>
    {:else}
      {#each entries as item (item.id)}
        <article class="msg" data-role={item.role}>
          <div class="msg-head">{item.title}</div>
          <div class="msg-body">{item.body}</div>
          {#if item.detail}
            <details class="msg-detail">
              <summary>生データ（JSON）</summary>
              <pre>{item.detail}</pre>
            </details>
          {/if}
        </article>
      {/each}
    {/if}
  </div>

  <div class="dev-drawer">
    <button class="dev-toggle" onclick={() => (showDev = !showDev)}>
      {#if showDev}<ChevronDown size={14} />{:else}<ChevronRight size={14} />{/if}
      <span>詳細・MCP（{status.permission_tier.toUpperCase()}）</span>
    </button>
    {#if showDev}
      <div class="dev-body">
        <div class="tier-row">
          {#each ["ask", "always", "full"] as const as tier}
            <button
              class="tier-btn"
              data-active={status.permission_tier === tier}
              onclick={() => void setTier(tier)}
            >
              {tier}
            </button>
          {/each}
          <button class="tier-btn" onclick={copyMcpConfig}>
            <Copy size={12} /> {copied ? "済" : "MCP"}
          </button>
        </div>
        <div class="dev-tools">
          <button disabled={running} onclick={() => void runDiagnostic("collect_gc_heap", "GC/Heap 差分")}>GC/Heap</button>
          <button disabled={running} onclick={() => void runDiagnostic("enable_ooipf_attach", "OOPIF 貫通")}>OOPIF</button>
          <button
            disabled={running}
            onclick={() =>
              void runDiagnostic("query_research_db", "Research DB", {
                table: "telemetry_snapshots",
                limit: 8,
              })}
          >
            DB参照
          </button>
        </div>
      </div>
    {/if}
  </div>

  <div class="composer-wrap">
    <form
      class="composer"
      onsubmit={(e) => {
        e.preventDefault();
        void submitPrompt();
      }}
    >
      <input
        type="text"
        placeholder="質問や指示を入力..."
        bind:value={promptInput}
        disabled={running}
      />
      <button class="send-btn" type="submit" disabled={running || !promptInput.trim()}>
        <Send size={14} />
      </button>
    </form>

    {#if aiStatus}
      <div class="composer-bar">
        <div class="menu-anchor">
          <button
            type="button"
            class="picker-pill"
            onclick={(e) => {
              e.stopPropagation();
              effortMenuOpen = false;
              modelMenuOpen = !modelMenuOpen;
            }}
          >
            <span>{aiStatus.active_model}</span>
            <ChevronDown size={12} />
          </button>
          {#if modelMenuOpen}
            <div class="glass-menu" role="menu" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.key === "Escape" && (modelMenuOpen = false)}>
              {#each visibleProviders as p (p.id)}
                <div class="menu-group">{shortProvider[p.id] ?? p.label}</div>
                {#each p.models as m (m)}
                  {@const active = aiStatus.active_provider === p.id && aiStatus.active_model === m}
                  <button
                    type="button"
                    class="menu-opt"
                    data-active={active}
                    onclick={() => void pickModel(p.id, m)}
                  >
                    <span>{m}</span>
                    {#if active}<Check size={12} />{/if}
                  </button>
                {/each}
              {/each}
              <div class="menu-foot">
                <button
                  type="button"
                  class="menu-foot-btn"
                  onclick={() => {
                    modelMenuOpen = false;
                    void ipc.setPageView("settings");
                  }}
                >
                  他のプロバイダを設定...
                </button>
              </div>
            </div>
          {/if}
        </div>

        <div class="menu-anchor">
          <button
            type="button"
            class="picker-pill"
            onclick={(e) => {
              e.stopPropagation();
              modelMenuOpen = false;
              effortMenuOpen = !effortMenuOpen;
            }}
          >
            <span>{effortLabel}</span>
            <ChevronDown size={12} />
          </button>
          {#if effortMenuOpen}
            <div class="glass-menu narrow" role="menu" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.key === "Escape" && (effortMenuOpen = false)}>
              {#each efforts as ef (ef.id)}
                <button
                  type="button"
                  class="menu-opt"
                  data-active={reasoningEffort === ef.id}
                  onclick={() => void pickEffort(ef.id)}
                >
                  <span>{ef.label}</span>
                  {#if reasoningEffort === ef.id}<Check size={12} />{/if}
                </button>
              {/each}
            </div>
          {/if}
        </div>
      </div>
    {/if}
  </div>
</section>

<style>
  .work-shell {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--bg-surface-solid);
    animation: work-fade-in 180ms cubic-bezier(0.2, 0, 0, 1);
  }

  .work-shell[data-mode="fullscreen"] {
    max-width: 820px;
    margin: 0 auto;
    width: 100%;
    padding: 12px 24px;
  }

  .work-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 12px 14px;
    border-bottom: 1px solid var(--border);
  }

  .work-title {
    display: flex;
    align-items: center;
    gap: 8px;
    white-space: nowrap;
  }

  .work-title h2 {
    margin: 0;
    font-size: 15px;
    white-space: nowrap;
  }

  .stopped-pill {
    font-size: 11px;
    padding: 2px 7px;
    border-radius: 99px;
    color: var(--danger);
    border: 1px solid var(--danger);
  }

  .work-head-btns {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .stop-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 4px 9px;
    border-radius: 7px;
    border: 1px solid var(--border-strong);
    background: transparent;
    color: var(--danger);
    font-size: 12px;
    cursor: pointer;
  }

  .work-stream {
    flex: 1;
    overflow-y: auto;
    padding: 16px 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .work-welcome {
    margin: auto 0;
    text-align: center;
    padding: 16px;
  }

  .quick-actions {
    display: flex;
    justify-content: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .primary-btn,
  .ghost-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 8px 14px;
    border-radius: 10px;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }

  .primary-btn {
    border: 1px solid var(--accent);
    background: var(--accent-soft);
    color: var(--accent);
  }

  .ghost-btn {
    border: 1px solid var(--border-strong);
    background: var(--bg-surface);
  }

  .msg {
    padding: 10px 12px;
    border-radius: 12px;
    border: 1px solid var(--border);
    background: var(--bg-surface);
    animation: line-in 200ms cubic-bezier(0.2, 0, 0, 1);
  }

  .msg[data-role="user"] {
    align-self: flex-end;
    background: var(--accent-soft);
    border-color: var(--accent);
  }

  .msg-head {
    font-size: 12px;
    font-weight: 600;
  }

  .msg-body {
    font-size: 12px;
    color: var(--text-muted);
    margin-top: 3px;
    white-space: pre-wrap;
  }

  .msg-detail {
    margin-top: 6px;
    font-size: 11px;
  }

  .msg-detail pre {
    max-height: 200px;
    overflow: auto;
    padding: 8px;
    border-radius: 8px;
    background: var(--bg-chrome);
    font-family: Consolas, monospace;
    user-select: text;
  }

  .dev-drawer {
    border-top: 1px solid var(--border);
    padding: 6px 12px;
  }

  .dev-toggle {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 6px;
    border: 0;
    background: transparent;
    color: var(--text-muted);
    font-size: 11px;
    cursor: pointer;
    padding: 4px 0;
  }

  .dev-body {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 6px 0 4px;
  }

  .tier-row,
  .dev-tools {
    display: flex;
    gap: 6px;
  }

  .tier-btn,
  .dev-tools button {
    flex: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 4px;
    padding: 5px 8px;
    border-radius: 7px;
    border: 1px solid var(--border);
    background: var(--bg-surface);
    font-size: 11px;
    cursor: pointer;
  }

  .tier-btn[data-active="true"] {
    border-color: var(--accent);
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }

  .composer-wrap {
    border-top: 1px solid var(--border);
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .composer {
    display: flex;
    gap: 8px;
  }

  .composer input {
    flex: 1;
    height: 36px;
    padding: 0 12px;
    border-radius: 10px;
    border: 1px solid var(--border-strong);
    background: var(--bg-surface);
    font-size: 13px;
    outline: none;
  }

  .send-btn {
    width: 36px;
    height: 36px;
    border-radius: 10px;
    border: 1px solid var(--accent);
    background: var(--accent-soft);
    color: var(--accent);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
  }

  .composer-bar {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .menu-anchor {
    position: relative;
  }

  .picker-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 26px;
    padding: 0 10px;
    border-radius: 8px;
    border: 1px solid var(--border);
    background: var(--bg-surface);
    color: var(--text-muted);
    font-size: 11px;
    cursor: pointer;
    transition: background 120ms ease, color 120ms ease, border-color 120ms ease;
  }

  .picker-pill:hover {
    background: var(--bg-hover);
    border-color: var(--border-strong);
    color: var(--text);
  }

  .glass-menu {
    position: absolute;
    left: 0;
    bottom: calc(100% + 6px);
    min-width: 210px;
    max-height: 280px;
    overflow-y: auto;
    padding: 6px;
    border-radius: 12px;
    border: 1px solid var(--border-strong);
    background: var(--bg-surface-solid);
    box-shadow: var(--shadow);
    z-index: 30;
    animation: work-fade-in 120ms cubic-bezier(0.2, 0, 0, 1);
  }

  .glass-menu.narrow {
    min-width: 120px;
  }

  .menu-group {
    font-size: 10px;
    font-weight: 600;
    color: var(--text-muted);
    padding: 6px 8px 3px;
  }

  .menu-opt {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 6px 8px;
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: var(--text);
    font-size: 12px;
    cursor: pointer;
    text-align: left;
  }

  .menu-opt:hover {
    background: var(--bg-hover);
  }

  .menu-opt[data-active="true"] {
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }

  .menu-foot {
    margin-top: 4px;
    padding-top: 4px;
    border-top: 1px solid var(--border);
  }

  .menu-foot-btn {
    width: 100%;
    padding: 6px 8px;
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: var(--text-muted);
    font-size: 11px;
    cursor: pointer;
    text-align: left;
  }

  .menu-foot-btn:hover {
    background: var(--bg-hover);
    color: var(--text);
  }

  .running-dot {
    width: 8px;
    height: 8px;
    border-radius: 99px;
    background: var(--accent);
    animation: zeus-pulse 1.1s ease-in-out infinite;
  }

  @keyframes work-fade-in {
    from {
      opacity: 0;
      transform: translateY(6px);
    }
    to {
      opacity: 1;
      transform: translateY(0);
    }
  }

  @keyframes line-in {
    from {
      opacity: 0;
      transform: translateY(8px) scale(0.99);
    }
    to {
      opacity: 1;
      transform: translateY(0) scale(1);
    }
  }

  @keyframes zeus-pulse {
    0%,
    100% {
      opacity: 0.35;
      transform: scale(0.85);
    }
    50% {
      opacity: 1;
      transform: scale(1.15);
    }
  }
</style>
