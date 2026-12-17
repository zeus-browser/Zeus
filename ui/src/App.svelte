<script lang="ts">
  import { onMount } from "svelte";
  import { flip } from "svelte/animate";
  import { cubicOut } from "svelte/easing";
  import {
    ArrowLeft,
    ArrowRight,
    BriefcaseBusiness,
    Download,
    ExternalLink,
    FolderOpen,
    History,
    Minus,
    Moon,
    Plus,
    Puzzle,
    RotateCw,
    Search,
    Settings,
    Shield,
    ShieldOff,
    Square,
    Star,
    Sun,
    Trash2,
    Volume2,
    VolumeX,
    X,
  } from "@lucide/svelte";
  import SettingsPage from "./SettingsPage.svelte";
  import WorkPanel from "./WorkPanel.svelte";
  import ZeusWordmark from "./ZeusWordmark.svelte";
  import {
    events,
    formatBytes,
    ipc,
    type BrowserSnapshot,
    type ExtensionInfo,
    type HistoryEntry,
    type UpdateInfo,
  } from "./ipc";

  let snap = $state<BrowserSnapshot>({
    tabs: [],
    active_tab_id: "",
    page_view: null,
    work_mode: "closed",
    downloads: [],
    theme: "light",
    fullscreen: false,
    blocker_enabled: true,
    blocked_count: 0,
  });

  let addressDraft = $state("");
  let addressFocused = $state(false);
  let addressInputEl = $state<HTMLInputElement | null>(null);
  let homeQuery = $state("");
  let historyItems = $state<HistoryEntry[]>([]);
  let bookmarkedUrls = $state<Set<string>>(new Set());
  let zoomLevel = $state(1.0);
  let extensions = $state<ExtensionInfo[]>([]);
  let extInstallPath = $state("");
  let extError = $state("");
  let downloadsOverlayOpen = $state(false);
  let omniboxOverlayOpen = $state(false);
  let closeOverlayTimer: ReturnType<typeof setTimeout> | null = null;
  let dlJustStarted = $state(false);
  let dlJustFinished = $state(false);
  let seenDownloadIds = new Set<string>();
  let dlPulseTimer: ReturnType<typeof setTimeout> | null = null;
  interface QuickLink {
    id: string;
    title: string;
    url: string;
    icon?: string;
  }

  const DEFAULT_QUICK_LINKS: QuickLink[] = [
    { id: "yt", title: "YouTube", url: "https://www.youtube.com/", icon: "/marks/youtube.png" },
    { id: "gh", title: "GitHub", url: "https://github.com/", icon: "/marks/github.png" },
    { id: "wp", title: "Wikipedia", url: "https://ja.wikipedia.org/", icon: "/marks/wikipedia.png" },
  ];

  let quickLinks = $state<QuickLink[]>(DEFAULT_QUICK_LINKS);
  let addingQuickLink = $state(false);
  let newQuickTitle = $state("");
  let newQuickUrl = $state("");

  function persistQuickLinks(next: QuickLink[]) {
    quickLinks = next;
    void ipc.settingSet("home.quick_links", JSON.stringify(next));
  }

  function addQuickLink(e: Event) {
    e.preventDefault();
    let raw = newQuickUrl.trim();
    if (!raw) return;
    if (!/^https?:\/\//i.test(raw)) raw = `https://${raw}`;
    let parsed: URL;
    try {
      parsed = new URL(raw);
    } catch {
      return;
    }
    const title = newQuickTitle.trim() || parsed.hostname.replace(/^www\./, "");
    const favicon = `${parsed.origin}/favicon.ico`;
    const next: QuickLink[] = [
      ...quickLinks,
      { id: `ql-${Date.now()}`, title, url: parsed.toString(), icon: favicon },
    ];
    persistQuickLinks(next);
    newQuickTitle = "";
    newQuickUrl = "";
    addingQuickLink = false;
  }

  function removeQuickLink(id: string) {
    persistQuickLinks(quickLinks.filter((q) => q.id !== id));
  }

  let availableUpdate = $state<UpdateInfo | null>(null);
  let updating = $state(false);
  let now = $state(new Date());

  let activeTab = $derived(
    snap.tabs.find((t) => t.id === snap.active_tab_id) ?? snap.tabs[0] ?? null,
  );
  let isDark = $derived(snap.theme === "dark");
  let activeDownloads = $derived(
    snap.downloads.filter((d) => d.state === "in_progress"),
  );
  let downloading = $derived(activeDownloads.length > 0);
  let downloadProgress = $derived.by(() => {
    if (activeDownloads.length === 0) return null;
    let received = 0;
    let total = 0;
    let known = true;
    for (const d of activeDownloads) {
      received += d.received_bytes;
      if (d.total_bytes && d.total_bytes > 0) total += d.total_bytes;
      else known = false;
    }
    if (!known || total === 0) return null;
    return Math.min(1, received / total);
  });
  let clock = $derived(
    new Intl.DateTimeFormat("ja-JP", { hour: "2-digit", minute: "2-digit" }).format(now),
  );
  let dateLabel = $derived(
    new Intl.DateTimeFormat("ja-JP", {
      month: "long",
      day: "numeric",
      weekday: "short",
    }).format(now),
  );

  $effect(() => {
    document.documentElement.dataset.theme = isDark ? "dark" : "light";
  });

  $effect(() => {
    if (!addressFocused) {
      addressDraft = activeTab?.url ?? "";
    }
  });

  $effect(() => {
    if (snap.page_view === "history") {
      void ipc.historyList(null, 150).then((items) => (historyItems = items));
    } else if (snap.page_view === "extensions") {
      void ipc.extensionsList().then((items) => (extensions = items));
    }
  });

  onMount(() => {
    void ipc.getSnapshot().then((s) => (snap = s));
    void ipc.bookmarksList().then((items) => {
      bookmarkedUrls = new Set(items.map((b) => b.url));
    });
    void ipc.settingGet("home.quick_links").then((raw) => {
      if (!raw) return;
      try {
        const parsed = JSON.parse(raw);
        if (Array.isArray(parsed)) {
          quickLinks = parsed.filter(
            (x): x is QuickLink =>
              x && typeof x.id === "string" && typeof x.title === "string" && typeof x.url === "string",
          );
        }
      } catch {}
    });
    const timer = window.setInterval(() => (now = new Date()), 30_000);
    const checkUpdate = () => {
      void ipc
        .updaterCheck()
        .then((u) => {
          if (u) availableUpdate = u;
        })
        .catch(() => {});
    };
    const initialUpdateTimer = window.setTimeout(checkUpdate, 4000);
    const updatePollTimer = window.setInterval(checkUpdate, 4 * 60 * 60 * 1000);
    const unsubs: Array<() => void> = [];
    void events.onStateChanged((s) => (snap = s)).then((u) => unsubs.push(u));
    void events.onDownloadsChanged((items) => {
      const wasDownloading = snap.downloads.some((d) => d.state === "in_progress");
      const hasNewActive = items.some(
        (d) => d.state === "in_progress" && !seenDownloadIds.has(d.id),
      );
      for (const d of items) seenDownloadIds.add(d.id);
      snap = { ...snap, downloads: items };
      const nowDownloading = items.some((d) => d.state === "in_progress");
      if (hasNewActive) {
        dlJustFinished = false;
        dlJustStarted = true;
        if (dlPulseTimer) clearTimeout(dlPulseTimer);
        dlPulseTimer = setTimeout(() => {
          dlJustStarted = false;
        }, 1000);
      } else if (wasDownloading && !nowDownloading && items.some((d) => d.state === "completed")) {
        dlJustStarted = false;
        dlJustFinished = true;
        if (dlPulseTimer) clearTimeout(dlPulseTimer);
        dlPulseTimer = setTimeout(() => {
          dlJustFinished = false;
        }, 1800);
      }
    }).then((u) => unsubs.push(u));
    void events.onOverlayChanged((ov) => {
      downloadsOverlayOpen = ov.visible && ov.kind === "downloads";
      omniboxOverlayOpen = ov.visible && ov.kind === "omnibox";
    }).then((u) => unsubs.push(u));

    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as HTMLElement | null;
      if (omniboxOverlayOpen && !target?.closest(".omnibox") && !target?.closest(".home-search")) {
        cancelCloseOverlay();
        void ipc.overlayClose();
      }
      if (downloadsOverlayOpen && !target?.closest(".dl-btn")) {
        void ipc.overlayClose();
      }
    };
    window.addEventListener("pointerdown", onPointerDown, true);

    const onKeyDown = (e: KeyboardEvent) => {
      const ctrl = e.ctrlKey && !e.altKey;
      if (ctrl && e.key.toLowerCase() === "t" && !e.shiftKey) {
        e.preventDefault();
        void ipc.tabCreate(null, true);
      } else if (ctrl && e.shiftKey && e.key.toLowerCase() === "t") {
        e.preventDefault();
        void ipc.tabReopenClosed();
      } else if (ctrl && e.shiftKey && e.key.toLowerCase() === "n") {
        e.preventDefault();
        void ipc.privateWindowOpen();
      } else if (ctrl && e.key.toLowerCase() === "w" && activeTab) {
        e.preventDefault();
        void ipc.tabClose(activeTab.id);
      } else if (ctrl && e.key.toLowerCase() === "l") {
        e.preventDefault();
        addressInputEl?.focus();
        addressInputEl?.select();
      } else if ((ctrl && e.key.toLowerCase() === "r") || e.key === "F5") {
        if (activeTab?.url) {
          e.preventDefault();
          void ipc.tabReload(activeTab.id);
        }
      } else if (e.key === "F12" || (ctrl && e.shiftKey && e.key.toLowerCase() === "i")) {
        if (activeTab?.url) {
          e.preventDefault();
          void ipc.tabOpenDevtools(activeTab.id);
        }
      } else if (e.altKey && e.key === "ArrowLeft" && activeTab?.can_go_back) {
        e.preventDefault();
        void ipc.tabBack(activeTab.id);
      } else if (e.altKey && e.key === "ArrowRight" && activeTab?.can_go_forward) {
        e.preventDefault();
        void ipc.tabForward(activeTab.id);
      } else if (ctrl && (e.key === "=" || e.key === "+") && activeTab?.url) {
        e.preventDefault();
        zoomLevel = Math.min(3.0, Math.round((zoomLevel + 0.1) * 10) / 10);
        void ipc.tabSetZoom(activeTab.id, zoomLevel);
      } else if (ctrl && e.key === "-" && activeTab?.url) {
        e.preventDefault();
        zoomLevel = Math.max(0.5, Math.round((zoomLevel - 0.1) * 10) / 10);
        void ipc.tabSetZoom(activeTab.id, zoomLevel);
      } else if (ctrl && e.key === "0" && activeTab?.url) {
        e.preventDefault();
        zoomLevel = 1.0;
        void ipc.tabSetZoom(activeTab.id, 1.0);
      } else if (ctrl && e.key.toLowerCase() === "d" && activeTab?.url) {
        e.preventDefault();
        void toggleBookmark();
      }
    };
    window.addEventListener("keydown", onKeyDown);

    return () => {
      window.clearInterval(timer);
      window.clearTimeout(initialUpdateTimer);
      window.clearInterval(updatePollTimer);
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("pointerdown", onPointerDown, true);
      cancelCloseOverlay();
      unsubs.forEach((u) => u());
    };
  });

  async function toggleBookmark() {
    if (!activeTab?.url) return;
    const saved = await ipc.bookmarkToggle(activeTab.url, activeTab.title || activeTab.url);
    const next = new Set(bookmarkedUrls);
    if (saved) next.add(activeTab.url);
    else next.delete(activeTab.url);
    bookmarkedUrls = next;
  }

  function tabLabel(tab: { title: string; url: string | null; kind?: string }): string {
    if (tab.kind === "settings") return "設定";
    if (tab.kind === "work") return "作業";
    if (tab.kind === "history") return "履歴";
    if (tab.kind === "downloads") return "ダウンロード";
    if (tab.kind === "extensions") return "拡張機能";
    if (tab.title.trim()) return tab.title;
    if (tab.url) return tab.url.replace(/^https?:\/\//, "");
    return "新しいタブ";
  }

  function cancelCloseOverlay() {
    if (closeOverlayTimer) {
      clearTimeout(closeOverlayTimer);
      closeOverlayTimer = null;
    }
  }

  function scheduleCloseOmnibox() {
    cancelCloseOverlay();
    closeOverlayTimer = setTimeout(() => {
      closeOverlayTimer = null;
      if (omniboxOverlayOpen) void ipc.overlayClose();
    }, 180);
  }

  function openOmniboxForElement(el: HTMLElement, query: string) {
    cancelCloseOverlay();
    if (query.trim().length > 0) {
      const rect = el.getBoundingClientRect();
      void ipc.overlayOpen("omnibox", rect.left, rect.bottom + 6, Math.max(rect.width, 360), 260, query);
    } else if (omniboxOverlayOpen) {
      void ipc.overlayClose();
    }
  }

  function submitAddress(input: string) {
    const q = input.trim();
    if (!q || !activeTab) return;
    cancelCloseOverlay();
    addressFocused = false;
    void ipc.overlayClose();
    void ipc.tabNavigate(activeTab.id, q);
  }

  function onAddressInput(e: Event) {
    const el = e.currentTarget as HTMLInputElement;
    addressDraft = el.value;
    openOmniboxForElement(el, addressDraft);
  }

  function onHomeInput(e: Event) {
    const el = e.currentTarget as HTMLInputElement;
    homeQuery = el.value;
    const form = el.closest(".home-search") as HTMLElement | null;
    openOmniboxForElement(form ?? el, homeQuery);
  }

  function onSearchKeyDown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      cancelCloseOverlay();
      void ipc.overlayClose();
      (e.currentTarget as HTMLInputElement).blur();
    }
  }

  function toggleDownloadsPopover(e: MouseEvent) {
    if (downloadsOverlayOpen) {
      void ipc.overlayClose();
      return;
    }
    const rect = (e.currentTarget as HTMLButtonElement).getBoundingClientRect();
    const width = 360;
    const x = Math.max(8, rect.right - width);
    void ipc.overlayOpen("downloads", x, rect.bottom + 6, width, 420, null);
  }

  function toggleTheme() {
    void ipc.settingSet("theme", isDark ? "light" : "dark");
  }
</script>

<div class="shell" data-fullscreen={snap.fullscreen ? "true" : "false"}>
  {#if !snap.fullscreen}
    <header class="top-chrome">
      <div class="tab-row" data-tauri-drag-region>
        <div class="tabstrip" data-tauri-drag-region>
          {#each snap.tabs as tab (tab.id)}
            <div
              class="tab"
              animate:flip={{ duration: 160, easing: cubicOut }}
              data-active={tab.id === snap.active_tab_id}
            >
              <button
                class="tab-btn"
                title={tabLabel(tab)}
                onclick={() => void ipc.tabSelect(tab.id)}
              >
                {#if tab.kind === "settings"}
                  <Settings size={13} class="tab-ico" />
                {:else if tab.kind === "work"}
                  <BriefcaseBusiness size={13} class="tab-ico" />
                {:else if tab.kind === "history"}
                  <History size={13} class="tab-ico" />
                {:else if tab.kind === "downloads"}
                  <Download size={13} class="tab-ico" />
                {:else if tab.kind === "extensions"}
                  <Puzzle size={13} class="tab-ico" />
                {:else if tab.favicon_url}
                  <img class="tab-fav" src={tab.favicon_url} alt="" width="14" height="14" />
                {/if}
                <span class="tab-title">{tabLabel(tab)}</span>
              </button>
              {#if tab.audible || tab.muted}
                <button
                  class="tab-close"
                  title={tab.muted ? "ミュート解除" : "タブをミュート"}
                  onclick={() => void ipc.tabToggleMute(tab.id)}
                >
                  {#if tab.muted}<VolumeX size={12} />{:else}<Volume2 size={12} />{/if}
                </button>
              {/if}
              {#if snap.tabs.length > 1 || tab.url !== null || (tab.kind && tab.kind !== "web")}
                <button
                  class="tab-close"
                  aria-label="タブを閉じる"
                  onclick={() => void ipc.tabClose(tab.id)}
                >
                  <X size={12} />
                </button>
              {/if}
            </div>
          {/each}
          <button
            class="icon-btn"
            title="新しいタブ"
            aria-label="新しいタブ"
            onclick={() => void ipc.tabCreate(null, true)}
          >
            <Plus size={16} />
          </button>
        </div>

        <div class="win-controls">
          <button class="win-btn" aria-label="最小化" onclick={() => void ipc.windowMinimize()}>
            <Minus size={14} />
          </button>
          <button class="win-btn" aria-label="最大化" onclick={() => void ipc.windowToggleMaximize()}>
            <Square size={12} />
          </button>
          <button class="win-btn close" aria-label="閉じる" onclick={() => void ipc.windowClose()}>
            <X size={14} />
          </button>
        </div>
      </div>

      <div class="nav-row">
        <button
          class="icon-btn"
          title="戻る"
          disabled={!activeTab?.can_go_back}
          onclick={() => activeTab && void ipc.tabBack(activeTab.id)}
        >
          <ArrowLeft size={16} />
        </button>
        <button
          class="icon-btn"
          title="進む"
          disabled={!activeTab?.can_go_forward}
          onclick={() => activeTab && void ipc.tabForward(activeTab.id)}
        >
          <ArrowRight size={16} />
        </button>
        <button
          class="icon-btn"
          title="再読み込み"
          disabled={!activeTab?.url}
          onclick={() => activeTab && void ipc.tabReload(activeTab.id)}
        >
          <RotateCw size={15} />
        </button>

        <form
          class="omnibox"
          onsubmit={(e) => {
            e.preventDefault();
            submitAddress(addressDraft);
          }}
        >
          <input
            bind:this={addressInputEl}
            type="text"
            placeholder="検索またはアドレスを入力"
            value={addressDraft}
            onfocus={(e) => {
              addressFocused = true;
              cancelCloseOverlay();
              (e.currentTarget as HTMLInputElement).select();
            }}
            onblur={() => {
              addressFocused = false;
              scheduleCloseOmnibox();
            }}
            onkeydown={onSearchKeyDown}
            oninput={onAddressInput}
          />
          {#if activeTab?.url}
            <button
              type="button"
              class="omni-star"
              data-saved={bookmarkedUrls.has(activeTab.url)}
              title={bookmarkedUrls.has(activeTab.url) ? "ブックマーク解除" : "ブックマークに追加 (Ctrl+D)"}
              onclick={() => void toggleBookmark()}
            >
              <Star size={14} />
            </button>
          {/if}
        </form>

        <nav class="utilities" aria-label="ツール">
          {#if availableUpdate}
            <button
              class="update-pill"
              disabled={updating}
              title={`Zeus v${availableUpdate.version} に更新して再起動`}
              onclick={async () => {
                updating = true;
                try {
                  await ipc.updaterInstall();
                } catch {
                  updating = false;
                }
              }}
            >
              <Download size={13} />
              <span>{updating ? "更新中..." : "更新"}</span>
            </button>
          {/if}
          <button
            class="icon-btn"
            title={`広告ブロッカー (${snap.blocker_enabled ? "ON" : "OFF"} / 累計 ${snap.blocked_count} 件遮断)`}
            aria-pressed={snap.blocker_enabled}
            onclick={() => void ipc.blockerSetEnabled(!snap.blocker_enabled)}
          >
            {#if snap.blocker_enabled}<Shield size={16} />{:else}<ShieldOff size={16} />{/if}
          </button>
          <button
            class="icon-btn"
            title="Work"
            aria-pressed={snap.work_mode !== "closed"}
            onclick={() => void ipc.setWorkPanel(snap.work_mode === "closed")}
          >
            <BriefcaseBusiness size={16} />
          </button>
          <button
            class="icon-btn"
            title="履歴"
            aria-pressed={snap.page_view === "history"}
            onclick={() => void ipc.setPageView(snap.page_view === "history" ? null : "history")}
          >
            <History size={16} />
          </button>
          <button
            class="icon-btn dl-btn"
            data-downloading={downloading ? "true" : "false"}
            data-just-started={dlJustStarted ? "true" : "false"}
            data-just-finished={dlJustFinished ? "true" : "false"}
            title="ダウンロード"
            aria-pressed={downloadsOverlayOpen || snap.page_view === "downloads"}
            onclick={toggleDownloadsPopover}
          >
            {#if downloading}
              <svg
                class="dl-ring"
                class:indeterminate={downloadProgress === null}
                viewBox="0 0 24 24"
                aria-hidden="true"
              >
                <circle class="dl-ring-track" cx="12" cy="12" r="10" />
                <circle
                  class="dl-ring-fill"
                  cx="12"
                  cy="12"
                  r="10"
                  stroke-dasharray="62.83"
                  stroke-dashoffset={downloadProgress === null ? 44 : 62.83 * (1 - downloadProgress)}
                />
              </svg>
            {/if}
            <span class="dl-icon-wrap">
              <Download size={downloading ? 13 : 16} />
            </span>
          </button>
          <button
            class="icon-btn"
            title="拡張機能"
            aria-pressed={snap.page_view === "extensions"}
            onclick={() => void ipc.setPageView(snap.page_view === "extensions" ? null : "extensions")}
          >
            <Puzzle size={16} />
          </button>
          <button
            class="icon-btn"
            title="設定"
            aria-pressed={snap.page_view === "settings"}
            onclick={() => void ipc.setPageView(snap.page_view === "settings" ? null : "settings")}
          >
            <Settings size={16} />
          </button>
        </nav>
      </div>
    </header>
  {/if}

  <main class="stage">
    {#if snap.page_view === "downloads"}
      <section class="internal-page">
        <div class="page-head">
          <h1>ダウンロード</h1>
          <div class="head-actions">
            <button class="pill-btn" onclick={() => void ipc.downloadClearFinished()}>完了済みをクリア</button>
            <button class="icon-btn" onclick={() => void ipc.setPageView(null)}><X size={16} /></button>
          </div>
        </div>
        <div class="card-list">
          {#if snap.downloads.length === 0}
            <p class="muted">ダウンロード履歴はありません。</p>
          {:else}
            {#each snap.downloads as item (item.id)}
              <div class="card-row">
                <div class="row-main">
                  <strong>{item.filename}</strong>
                  <span class="muted">{item.state} ・ {formatBytes(item.received_bytes)} ・ {item.url}</span>
                </div>
                <div class="row-actions">
                  {#if item.state === "completed"}
                    <button class="icon-btn" title="開く" onclick={() => void ipc.downloadOpen(item.id)}><ExternalLink size={15} /></button>
                    <button class="icon-btn" title="フォルダ" onclick={() => void ipc.downloadShowInFolder(item.id)}><FolderOpen size={15} /></button>
                  {:else if item.state === "in_progress"}
                    <button class="icon-btn" title="キャンセル" onclick={() => void ipc.downloadCancel(item.id)}><X size={15} /></button>
                  {/if}
                </div>
              </div>
            {/each}
          {/if}
        </div>
      </section>
    {:else if snap.page_view === "history"}
      <section class="internal-page">
        <div class="page-head">
          <h1>履歴</h1>
          <div class="head-actions">
            <button
              class="pill-btn"
              onclick={async () => {
                await ipc.historyClear();
                historyItems = [];
              }}
            >
              <Trash2 size={14} /> 履歴を消去
            </button>
            <button class="icon-btn" onclick={() => void ipc.setPageView(null)}><X size={16} /></button>
          </div>
        </div>
        <div class="card-list">
          {#if historyItems.length === 0}
            <p class="muted">閲覧履歴はありません。</p>
          {:else}
            {#each historyItems as h (h.id)}
              <button
                class="card-row clickable"
                onclick={() => {
                  if (activeTab) void ipc.tabNavigate(activeTab.id, h.url);
                }}
              >
                <div class="row-main">
                  <strong>{h.title || h.url}</strong>
                  <span class="muted">{h.url}</span>
                </div>
              </button>
            {/each}
          {/if}
        </div>
      </section>
    {:else if snap.page_view === "extensions"}
      <section class="internal-page">
        <div class="page-head">
          <h1>拡張機能</h1>
          <button class="icon-btn" onclick={() => void ipc.setPageView(null)}><X size={16} /></button>
        </div>
        <form
          class="ext-install-bar"
          onsubmit={async (e) => {
            e.preventDefault();
            extError = "";
            if (!extInstallPath.trim()) return;
            try {
              await ipc.extensionInstall(extInstallPath.trim());
              extInstallPath = "";
              extensions = await ipc.extensionsList();
            } catch (err) {
              extError = String(err);
            }
          }}
        >
          <input
            type="text"
            placeholder="展開済みフォルダ / .crx / .zip のフルパスを入力"
            bind:value={extInstallPath}
          />
          <button class="pill-btn" type="submit">追加</button>
        </form>
        {#if extError}<p class="muted" style:color="var(--danger)">{extError}</p>{/if}
        <div class="card-list">
          {#if extensions.length === 0}
            <p class="muted">インストール済みの拡張機能はありません。</p>
          {:else}
            {#each extensions as ext (ext.id)}
              <div class="card-row">
                <div class="row-main">
                  <strong>{ext.name} <span class="muted">v{ext.version} (MV{ext.manifest_version})</span></strong>
                  <span class="muted">{ext.description || ext.id}</span>
                </div>
                <div class="row-actions">
                  <button
                    class="pill-btn"
                    onclick={async () => {
                      await ipc.extensionSetEnabled(ext.id, !ext.enabled);
                      extensions = await ipc.extensionsList();
                    }}
                  >
                    {ext.enabled ? "有効" : "無効"}
                  </button>
                  <button
                    class="icon-btn"
                    title="削除"
                    onclick={async () => {
                      await ipc.extensionRemove(ext.id);
                      extensions = await ipc.extensionsList();
                    }}
                  >
                    <Trash2 size={15} />
                  </button>
                </div>
              </div>
            {/each}
          {/if}
        </div>
      </section>
    {:else if snap.page_view === "settings"}
      <SettingsPage {snap} onclose={() => void ipc.setPageView(null)} />
    {:else if snap.work_mode === "fullscreen"}
      <div class="work-full-wrap">
        <WorkPanel mode="fullscreen" onclose={() => void ipc.setWorkPanel(false)} />
      </div>
    {:else if !activeTab?.url}
      <section class="home">
        <div class="oil-canvas" aria-hidden="true"></div>
        <div class="home-top-right">
          <button class="glass-btn" title="テーマ切替" onclick={toggleTheme}>
            {#if isDark}<Sun size={16} />{:else}<Moon size={16} />{/if}
          </button>
          <button class="glass-btn" title="設定" onclick={() => void ipc.setPageView("settings")}>
            <Settings size={16} />
          </button>
        </div>

        <div class="home-center">
          <ZeusWordmark height={62} />
          <div class="home-search-row">
            <form
              class="home-search"
              onsubmit={(e) => {
                e.preventDefault();
                submitAddress(homeQuery);
                homeQuery = "";
              }}
            >
              <Search size={16} />
              <input
                type="text"
                placeholder="検索またはアドレスを入力"
                value={homeQuery}
                onfocus={(e) => {
                  const el = e.currentTarget as HTMLInputElement;
                  const form = el.closest(".home-search") as HTMLElement | null;
                  if (homeQuery.trim().length > 0) openOmniboxForElement(form ?? el, homeQuery);
                }}
                onblur={() => scheduleCloseOmnibox()}
                onkeydown={onSearchKeyDown}
                oninput={onHomeInput}
              />
            </form>
            <button class="work-launch" onclick={() => void ipc.setWorkPanel(true)}>
              <BriefcaseBusiness size={15} />
              <span>作業</span>
            </button>
          </div>
          <div class="quick-links">
            {#each quickLinks as item (item.id)}
              <div class="ql-item">
                <button class="ql-open" onclick={() => submitAddress(item.url)} title={item.url}>
                  {#if item.icon}
                    <img
                      src={item.icon}
                      alt=""
                      width="15"
                      height="15"
                      onerror={(e) => {
                        (e.currentTarget as HTMLImageElement).style.display = "none";
                      }}
                    />
                  {/if}
                  <span>{item.title}</span>
                </button>
                <button
                  class="ql-del"
                  title="削除"
                  aria-label={`${item.title}を削除`}
                  onclick={() => removeQuickLink(item.id)}
                >
                  <X size={11} />
                </button>
              </div>
            {/each}
            <button onclick={() => (addingQuickLink = !addingQuickLink)} title="クイックリンクを追加">
              <Plus size={14} /> 追加
            </button>
            <button onclick={() => void ipc.setPageView("history")}>
              <History size={14} /> 履歴
            </button>
          </div>
          {#if addingQuickLink}
            <form class="ql-form" onsubmit={addQuickLink}>
              <input
                type="text"
                placeholder="名前（省略可）"
                bind:value={newQuickTitle}
              />
              <input
                type="text"
                placeholder="URL（例: https://x.com）"
                bind:value={newQuickUrl}
                required
              />
              <button type="submit" class="ql-save">追加</button>
              <button
                type="button"
                class="ql-cancel"
                onclick={() => {
                  addingQuickLink = false;
                  newQuickTitle = "";
                  newQuickUrl = "";
                }}
              >
                キャンセル
              </button>
            </form>
          {/if}
        </div>

        <div class="home-clock">
          <div class="time">{clock}</div>
          <div class="date">{dateLabel}</div>
        </div>
      </section>
    {/if}

    {#if snap.work_mode === "side_panel"}
      <aside class="work-side">
        <WorkPanel mode="side_panel" onclose={() => void ipc.setWorkPanel(false)} />
      </aside>
    {/if}
  </main>
</div>

<style>
  .shell {
    display: flex;
    flex-direction: column;
    width: 100%;
    height: 100%;
  }

  .top-chrome {
    height: 76px;
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    background: var(--bg-chrome);
    border-bottom: 1px solid var(--border);
  }

  .tab-row {
    height: 36px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-left: 8px;
  }

  .tabstrip {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    flex: 1;
    overflow-x: auto;
  }

  .tab {
    position: relative;
    display: flex;
    align-items: center;
    flex: 0 1 190px;
    width: 190px;
    max-width: 190px;
    min-width: 72px;
    height: 28px;
    padding: 0 6px 0 10px;
    border-radius: 8px;
    border: 1px solid var(--border);
    background: rgba(128, 128, 128, 0.08);
    color: var(--text-muted);
    transition: background 120ms ease, border-color 120ms ease, color 120ms ease;
  }

  .tab:hover {
    background: var(--bg-hover);
    border-color: var(--border-strong);
    color: var(--text);
  }

  .tab[data-active="true"] {
    background: var(--bg-active);
    border-color: var(--border-strong);
    color: var(--text);
    font-weight: 500;
    box-shadow: 0 1px 4px rgba(0, 0, 0, 0.12);
  }

  .tab[data-active="true"]::before {
    content: "";
    position: absolute;
    left: 10px;
    right: 10px;
    top: -1px;
    height: 2px;
    border-radius: 99px;
    background: var(--accent);
  }

  .tab-btn {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    border: 0;
    background: transparent;
    text-align: left;
    cursor: pointer;
    font-size: 12px;
    padding: 0;
  }

  .tab-fav {
    flex-shrink: 0;
    border-radius: 3px;
  }

  .tab-title {
    display: block;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .tab-close {
    width: 18px;
    height: 18px;
    border: 0;
    border-radius: 5px;
    background: transparent;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    color: var(--text-muted);
  }

  .tab-close:hover {
    background: var(--bg-hover);
    color: var(--text);
  }

  .win-controls {
    display: flex;
    height: 100%;
    flex-shrink: 0;
  }

  .win-btn {
    width: 44px;
    height: 100%;
    border: 0;
    background: transparent;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    color: var(--text-muted);
  }

  .win-btn:hover {
    background: var(--bg-hover);
    color: var(--text);
  }

  .win-btn.close:hover {
    background: #dc2626;
    color: #fff;
  }

  .nav-row {
    height: 40px;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 10px;
  }

  .omnibox {
    position: relative;
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
  }

  .omnibox input {
    width: 100%;
    height: 30px;
    padding: 0 34px 0 14px;
    border-radius: 999px;
    border: 1px solid var(--border);
    background: var(--bg-surface);
    font-size: 13px;
    outline: none;
  }

  .omni-star {
    position: absolute;
    right: 6px;
    width: 24px;
    height: 24px;
    border: 0;
    border-radius: 99px;
    background: transparent;
    color: var(--text-muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
  }

  .omni-star[data-saved="true"] {
    color: var(--accent);
  }

  .omnibox input:focus {
    border-color: var(--accent);
    background: var(--bg-active);
  }

  .utilities {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .update-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 26px;
    padding: 0 10px;
    margin-right: 4px;
    border-radius: 999px;
    border: 1px solid var(--accent);
    background: var(--accent-soft);
    color: var(--accent);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    white-space: nowrap;
  }

  .update-pill:hover:not(:disabled) {
    background: var(--accent);
    color: #fff;
  }

  .update-pill:disabled {
    opacity: 0.65;
    cursor: wait;
  }

  .dl-btn {
    position: relative;
  }

  .dl-icon-wrap {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    position: relative;
    z-index: 1;
  }

  .dl-ring {
    position: absolute;
    inset: 2px;
    width: calc(100% - 4px);
    height: calc(100% - 4px);
    transform: rotate(-90deg);
    pointer-events: none;
  }

  .dl-ring-track {
    fill: none;
    stroke: var(--border-strong);
    stroke-width: 2;
  }

  .dl-ring-fill {
    fill: none;
    stroke: var(--accent);
    stroke-width: 2.2;
    stroke-linecap: round;
    transition: stroke-dashoffset 160ms linear;
  }

  .dl-ring.indeterminate {
    animation: dl-spin 1.05s linear infinite;
  }

  .dl-btn[data-just-started="true"] .dl-icon-wrap {
    animation: dl-drop-bounce 620ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .dl-btn[data-just-started="true"]::before,
  .dl-btn[data-just-finished="true"]::before {
    content: "";
    position: absolute;
    inset: 1px;
    border-radius: 50%;
    border: 2px solid var(--accent);
    pointer-events: none;
    animation: dl-ripple 780ms ease-out forwards;
  }

  .dl-btn[data-just-finished="true"] {
    color: var(--accent);
  }

  @keyframes dl-spin {
    to {
      transform: rotate(270deg);
    }
  }

  @keyframes dl-drop-bounce {
    0% {
      transform: translateY(-4px);
      opacity: 0.4;
    }
    55% {
      transform: translateY(3px);
      opacity: 1;
    }
    100% {
      transform: translateY(0);
    }
  }

  @keyframes dl-ripple {
    0% {
      transform: scale(0.75);
      opacity: 0.85;
    }
    100% {
      transform: scale(1.45);
      opacity: 0;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .dl-ring.indeterminate,
    .dl-btn[data-just-started="true"] .dl-icon-wrap,
    .dl-btn[data-just-started="true"]::before,
    .dl-btn[data-just-finished="true"]::before {
      animation: none;
    }
  }

  .stage {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
  }

  .home {
    position: relative;
    flex: 1;
    width: 100%;
    height: 100%;
    overflow: hidden;
    display: grid;
    place-items: center;
    background-color: #161b24;
    --zeus-native-glow: var(--accent);
  }

  .oil-canvas {
    position: absolute;
    inset: 0;
    z-index: 0;
    pointer-events: none;
    background-image:
      linear-gradient(
        180deg,
        rgb(13 17 25 / 38%) 0%,
        rgb(16 20 29 / 18%) 48%,
        rgb(16 19 26 / 34%) 100%
      ),
      url("/zeus-v2-editorial-oil.jpg");
    background-size: cover;
    background-position: center;
  }

  :global(:root:not([data-theme="dark"])) .oil-canvas {
    background-image:
      linear-gradient(
        180deg,
        rgb(244 236 226 / 68%) 0%,
        rgb(244 235 223 / 54%) 52%,
        rgb(232 216 196 / 28%) 100%
      ),
      url("/zeus-v2-editorial-oil.jpg");
    background-position: center 82%;
    filter: brightness(1.18) saturate(0.95);
  }

  .home-top-right {
    position: absolute;
    top: 16px;
    right: 18px;
    z-index: 3;
    display: flex;
    gap: 8px;
  }

  .glass-btn {
    width: 34px;
    height: 34px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--bg-surface);
    backdrop-filter: blur(12px);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
  }

  .home-center {
    position: relative;
    z-index: 2;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 20px;
    width: min(620px, 90vw);
    transform: translateY(-4vh);
  }

  .home-search-row {
    width: 100%;
    display: flex;
    gap: 10px;
  }

  .home-search {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 46px;
    padding: 0 16px;
    border-radius: 14px;
    border: 1px solid var(--border-strong);
    background: var(--bg-surface);
    box-shadow: var(--shadow);
  }

  .home-search input {
    flex: 1;
    border: 0;
    background: transparent;
    outline: none;
    font-size: 14px;
  }

  .work-launch {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0 16px;
    height: 46px;
    border-radius: 14px;
    border: 1px solid var(--border-strong);
    background: var(--bg-surface);
    cursor: pointer;
    font-size: 13px;
    font-weight: 600;
  }

  .quick-links {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 8px;
    max-width: 680px;
  }

  .ql-item {
    position: relative;
    display: inline-flex;
    align-items: center;
  }

  .ql-item .ql-del {
    position: absolute;
    top: -4px;
    right: -4px;
    width: 16px;
    height: 16px;
    padding: 0;
    border-radius: 50%;
    background: var(--bg-surface-solid);
    border: 1px solid var(--border-strong);
    color: var(--text-muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    opacity: 0;
    pointer-events: none;
    transition: opacity 120ms ease;
  }

  .ql-item:hover .ql-del,
  .ql-item:focus-within .ql-del {
    opacity: 1;
    pointer-events: auto;
  }

  .ql-item .ql-del:hover {
    color: var(--danger);
    background: var(--bg-surface-solid);
  }

  .quick-links button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border: 0;
    background: transparent;
    color: var(--text);
    font-size: 13px;
    cursor: pointer;
    padding: 6px 10px;
    border-radius: 8px;
  }

  .quick-links button:hover {
    background: var(--bg-hover);
  }

  .ql-form {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 8px 10px;
    border-radius: 12px;
    border: 1px solid var(--border-strong);
    background: var(--bg-surface);
    backdrop-filter: blur(16px);
  }

  .ql-form input {
    height: 30px;
    padding: 0 10px;
    border-radius: 8px;
    border: 1px solid var(--border);
    background: var(--bg-active);
    color: var(--text);
    font-size: 12px;
    outline: none;
  }

  .ql-form input:focus {
    border-color: var(--accent);
  }

  .ql-save,
  .ql-cancel {
    height: 30px;
    padding: 0 12px;
    border-radius: 8px;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }

  .ql-save {
    border: 0;
    background: var(--accent);
    color: #fff;
  }

  .ql-cancel {
    border: 1px solid var(--border);
    background: transparent;
    color: var(--text-muted);
  }

  .home-clock {
    position: absolute;
    z-index: 2;
    left: 24px;
    bottom: 20px;
  }

  .home-clock .time {
    font-size: 36px;
    font-weight: 300;
    line-height: 1.1;
  }

  .home-clock .date {
    font-size: 12px;
    color: var(--text-muted);
  }

  .internal-page {
    flex: 1;
    padding: 28px 36px;
    overflow-y: auto;
    background: var(--bg-surface-solid);
  }

  .page-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 18px;
  }

  .page-head h1 {
    margin: 0;
    font-size: 20px;
  }

  .head-actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .pill-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 12px;
    border-radius: 8px;
    border: 1px solid var(--border-strong);
    background: var(--bg-surface);
    cursor: pointer;
    font-size: 12px;
  }

  .card-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .card-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 12px 14px;
    border-radius: 12px;
    border: 1px solid var(--border);
    background: var(--bg-surface);
    text-align: left;
    width: 100%;
  }

  .card-row.clickable {
    cursor: pointer;
  }

  .card-row.clickable:hover {
    background: var(--bg-hover);
  }

  .row-main {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }

  .row-main strong,
  .row-main .muted {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .row-actions {
    display: flex;
    gap: 4px;
  }

  .muted {
    font-size: 12px;
    color: var(--text-muted);
  }

  .work-full-wrap {
    flex: 1;
    min-height: 0;
  }

  .ext-install-bar {
    display: flex;
    gap: 8px;
    margin-bottom: 14px;
  }

  .ext-install-bar input {
    flex: 1;
    height: 34px;
    padding: 0 12px;
    border-radius: 8px;
    border: 1px solid var(--border-strong);
    background: var(--bg-surface);
    font-size: 13px;
  }

  .work-side {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    width: 400px;
    background: var(--bg-surface-solid);
    border-left: 1px solid var(--border-strong);
    overflow: hidden;
    animation: side-slide-in 180ms cubic-bezier(0.2, 0, 0, 1);
  }

  @keyframes side-slide-in {
    from {
      opacity: 0;
      transform: translateX(24px);
    }
    to {
      opacity: 1;
      transform: translateX(0);
    }
  }
</style>
