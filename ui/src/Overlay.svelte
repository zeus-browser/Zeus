<script lang="ts">
  import { onMount } from "svelte";
  import {
    Download,
    ExternalLink,
    FolderOpen,
    Globe,
    History,
    Search,
    Star,
    Trash2,
    X,
  } from "@lucide/svelte";
  import {
    events,
    formatBytes,
    ipc,
    type DownloadItem,
    type OmniboxSuggestion,
    type OverlayState,
  } from "./ipc";

  let overlay = $state<OverlayState>({ visible: false, kind: "", query: "" });
  let downloads = $state<DownloadItem[]>([]);
  let suggestions = $state<OmniboxSuggestion[]>([]);
  let activeTabId = $state("");
  let reqSeq = 0;

  function badgeLabel(kind: string): string {
    switch (kind) {
      case "search":
        return "検索";
      case "history":
        return "履歴";
      case "bookmark":
        return "ブックマーク";
      case "tab":
        return "タブへ移動";
      case "url":
        return "移動";
      default:
        return kind;
    }
  }

  async function loadSuggestions(query: string) {
    const seq = ++reqSeq;
    if (!query.trim()) {
      suggestions = [];
      return;
    }
    try {
      const items = await ipc.omniboxSuggest(query);
      if (seq !== reqSeq) return;
      suggestions = items;
      const desiredHeight = Math.min(380, Math.max(52, items.length * 38 + 14));
      void ipc.overlayResizeHeight(desiredHeight);
    } catch {
      if (seq !== reqSeq) return;
      suggestions = [];
    }
  }

  onMount(() => {
    void ipc.getSnapshot().then((snap) => {
      document.documentElement.dataset.theme = snap.theme === "dark" ? "dark" : "light";
      downloads = snap.downloads;
      activeTabId = snap.active_tab_id;
    });

    const unsubs: Array<() => void> = [];
    void events.onStateChanged((snap) => {
      document.documentElement.dataset.theme = snap.theme === "dark" ? "dark" : "light";
      downloads = snap.downloads;
      activeTabId = snap.active_tab_id;
    }).then((u) => unsubs.push(u));

    void events.onDownloadsChanged((items) => {
      downloads = items;
    }).then((u) => unsubs.push(u));

    void events.onOverlayChanged((state) => {
      overlay = state;
      if (state.visible && state.kind === "omnibox") {
        void loadSuggestions(state.query);
      } else if (state.visible && state.kind === "downloads") {
        void ipc.downloadsList().then((items) => (downloads = items));
      }
    }).then((u) => unsubs.push(u));

    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") void ipc.overlayClose();
    };
    const onBlur = () => {
      if (overlay.visible) void ipc.overlayClose();
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("blur", onBlur);

    return () => {
      unsubs.forEach((u) => u());
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("blur", onBlur);
    };
  });

  function pickSuggestion(item: OmniboxSuggestion) {
    if (item.kind === "tab" && item.tab_id) {
      void ipc.tabSelect(item.tab_id);
    } else if (activeTabId) {
      void ipc.tabNavigate(activeTabId, item.url);
    }
    void ipc.overlayClose();
  }

  function progressPct(item: DownloadItem): number | null {
    if (!item.total_bytes || item.total_bytes === 0) return null;
    return Math.min(100, Math.round((item.received_bytes / item.total_bytes) * 100));
  }
</script>

<div class="popover-shell">
  {#if overlay.kind === "downloads"}
    <header class="pop-header">
      <div class="pop-title">
        <Download size={15} />
        <span>最近のダウンロード</span>
      </div>
      <div class="pop-actions">
        {#if downloads.some((d) => d.state !== "in_progress")}
          <button
            class="icon-btn"
            title="完了済みをクリア"
            onclick={() => void ipc.downloadClearFinished()}
          >
            <Trash2 size={14} />
          </button>
        {/if}
        <button class="icon-btn" title="閉じる" onclick={() => void ipc.overlayClose()}>
          <X size={15} />
        </button>
      </div>
    </header>

    <div class="pop-list">
      {#if downloads.length === 0}
        <p class="empty">ダウンロード履歴はまだありません</p>
      {:else}
        {#each downloads.slice(0, 8) as item (item.id)}
          {@const pct = progressPct(item)}
          <div class="dl-row">
            <div class="dl-info">
              <div class="dl-name" title={item.filename}>{item.filename}</div>
              <div class="dl-meta">
                {#if item.state === "in_progress"}
                  <span>
                    {formatBytes(item.received_bytes)}{item.total_bytes
                      ? ` / ${formatBytes(item.total_bytes)}`
                      : ""}
                  </span>
                {:else if item.state === "completed"}
                  <span>完了 ・ {formatBytes(item.received_bytes)}</span>
                {:else if item.state === "cancelled"}
                  <span>キャンセル済み</span>
                {:else}
                  <span class="err">失敗</span>
                {/if}
              </div>
              {#if item.state === "in_progress"}
                <div class="dl-bar">
                  <div class="dl-bar-fill" style:width={`${pct ?? 35}%`}></div>
                </div>
              {/if}
            </div>
            <div class="dl-btns">
              {#if item.state === "in_progress"}
                <button
                  class="icon-btn"
                  title="キャンセル"
                  onclick={() => void ipc.downloadCancel(item.id)}
                >
                  <X size={14} />
                </button>
              {:else if item.state === "completed"}
                <button
                  class="icon-btn"
                  title="ファイルを開く"
                  onclick={() => void ipc.downloadOpen(item.id)}
                >
                  <ExternalLink size={14} />
                </button>
                <button
                  class="icon-btn"
                  title="フォルダで表示"
                  onclick={() => void ipc.downloadShowInFolder(item.id)}
                >
                  <FolderOpen size={14} />
                </button>
              {/if}
            </div>
          </div>
        {/each}
      {/if}
    </div>

    <footer class="pop-footer">
      <button
        class="footer-link"
        onclick={() => {
          void ipc.setPageView("downloads");
          void ipc.overlayClose();
        }}
      >
        すべてのダウンロードを表示
      </button>
    </footer>
  {:else if overlay.kind === "omnibox"}
    <div class="pop-list omnibox-list">
      {#each suggestions as item}
        <button class="suggest-row" onclick={() => pickSuggestion(item)}>
          <span class="suggest-ico">
            {#if item.kind === "search"}
              <Search size={14} />
            {:else if item.kind === "bookmark"}
              <Star size={14} />
            {:else if item.kind === "history"}
              <History size={14} />
            {:else}
              <Globe size={14} />
            {/if}
          </span>
          <span class="suggest-title">{item.title}</span>
          <span class="suggest-url">{item.kind === "search" ? "" : item.url}</span>
          <span class="suggest-badge">{badgeLabel(item.kind)}</span>
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .popover-shell {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    background: var(--bg-surface-solid);
    border: 1px solid var(--border-strong);
    border-radius: 14px;
    box-shadow: var(--shadow);
    overflow: hidden;
  }

  .pop-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 10px 12px;
    border-bottom: 1px solid var(--border);
  }

  .pop-title {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    font-weight: 600;
  }

  .pop-actions {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .pop-list {
    flex: 1;
    overflow-y: auto;
    padding: 6px;
  }

  .empty {
    margin: 28px 12px;
    text-align: center;
    font-size: 13px;
    color: var(--text-muted);
  }

  .dl-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 8px 10px;
    border-radius: 10px;
  }

  .dl-row:hover {
    background: var(--bg-hover);
  }

  .dl-info {
    min-width: 0;
    flex: 1;
  }

  .dl-name {
    font-size: 13px;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .dl-meta {
    font-size: 11px;
    color: var(--text-muted);
    margin-top: 2px;
  }

  .dl-meta .err {
    color: var(--danger);
  }

  .dl-bar {
    height: 3px;
    margin-top: 6px;
    border-radius: 99px;
    background: var(--border);
    overflow: hidden;
  }

  .dl-bar-fill {
    height: 100%;
    background: var(--accent);
    transition: width 120ms linear;
  }

  .dl-btns {
    display: flex;
    gap: 2px;
    flex-shrink: 0;
  }

  .pop-footer {
    border-top: 1px solid var(--border);
    padding: 8px 10px;
  }

  .footer-link {
    width: 100%;
    padding: 7px 10px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--accent);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    text-align: center;
  }

  .footer-link:hover {
    background: var(--accent-soft);
  }

  .suggest-row {
    width: 100%;
    display: grid;
    grid-template-columns: 20px minmax(0, 1fr) minmax(0, 1fr) auto;
    align-items: center;
    gap: 8px;
    padding: 8px 10px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    text-align: left;
    cursor: pointer;
    font-size: 13px;
  }

  .suggest-row:hover {
    background: var(--bg-hover);
  }

  .suggest-ico {
    color: var(--text-muted);
    display: inline-flex;
  }

  .suggest-title {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .suggest-url {
    font-size: 11px;
    color: var(--text-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .suggest-badge {
    font-size: 10px;
    color: var(--text-muted);
    padding: 2px 6px;
    border-radius: 99px;
    background: var(--bg-hover);
  }
</style>
