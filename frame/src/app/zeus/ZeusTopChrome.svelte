<script lang="ts">
  import {
    ArrowLeft,
    ArrowRight,
    ArrowUpCircle,
    RotateCw,
    Plus,
    X,
    BriefcaseBusiness,
    History,
    Download,
    Puzzle,
    Settings,
    Ellipsis,
    UserRound,
  } from "@lucide/svelte";
  import { tabs } from "$domain/tabs";
  import { favicons } from "$domain/favicons";
  import { surface } from "$domain/surface";
  import * as toolHost from "$session/tools.svelte";
  import { preferences } from "$domain/preferences";
  import { DownloadSession } from "$domain/downloads";
  import { updates } from "$domain/updates";
  import { webext } from "$domain/webext";
  import { commands } from "$shared/ipc/bindings";
  import FavIcon from "$shared/ui/FavIcon";
  import { AddressField, SiteDetails, SiteHead } from "$features/address";
  import { BlockerShield } from "$features/blocker";
  import { ExtensionsSection } from "$features/extensions";
  import { UtilityTray } from "$features/sidebar";
  import type { Snippet } from "svelte";
  import { flip } from "svelte/animate";
  import { cubicOut } from "svelte/easing";
  import { zeusNativeAppearance } from "$domain/native-appearance";
  import { reducedMotion } from "$shared/lib/motion";

  let { onSelect }: { onSelect: (id: string) => void } = $props();
  let active = $derived(tabs.activeTab());
  let all = $derived(tabs.tabs());
  let inWork = $derived(surface.currentPage() === "work");
  let inSettings = $derived(surface.currentPage() === "settings");
  let inExtensions = $derived(surface.currentPage() === "extensions");
  let inDownloadsPage = $derived(surface.currentPage() === "downloads");
  let downloadsPanelOpen = $derived(toolHost.activeTool() === "downloads");
  let updateState = $derived(updates.status());
  let updateInstalling = $derived(
    updateState.state === "installing" || updates.pendingRelaunch(),
  );
  let updateReadyVersion = $derived(updateState.state === "ready" ? updateState.version : null);
  let showUpdatePill = $derived(
    updateState.state === "ready" ||
      updateState.state === "downloading" ||
      updateState.state === "installing" ||
      updates.pendingRelaunch(),
  );
  let reduced = $derived(
    !zeusNativeAppearance.effectiveMotion || preferences.value("ui.reduce-motion") === "true",
  );

  function tabLabel(tab: { title: string; url: string | null; content?: string }): string {
    if (tab.content === "settings") return "設定";
    if (tab.content === "history") return "履歴";
    if (tab.content === "downloads") return "ダウンロード";
    if (tab.content === "work") return "作業";
    if (tab.content === "extensions") return "拡張機能";
    if (tab.title && tab.title !== "New Tab") return tab.title;
    if (tab.url) return tab.url.replace(/^https?:\/\//, "");
    return "新しいタブ";
  }

  function tabMonogram(tab: { title: string; url: string | null }): string | null {
    if (tab.url) {
      try {
        const host = new URL(tab.url).hostname.replace(/^www\./, "");
        const first = host.charAt(0);
        if (first) return first.toUpperCase();
      } catch {
        // Fall through to title monogram.
      }
    }
    const label = tab.title && tab.title !== "New Tab" ? tab.title.trim() : "";
    const first = label.charAt(0);
    return first ? first.toUpperCase() : null;
  }

  // Chrome-style top-bar download indicator (replaces intrusive left-sidebar auto-peek).
  let downloadSession = $state.raw<DownloadSession | null>(null);
  let downloadPulse = $state(false);
  let downloadPulseTimer: ReturnType<typeof setTimeout> | null = null;
  const seenDownloads: Record<string, true> = {};
  $effect(() => {
    const profileId = tabs.profile()?.id;
    if (!profileId) {
      downloadSession = null;
      return;
    }
    const next = new DownloadSession(profileId);
    downloadSession = next;
    void next.start();
    return () => {
      next.stop();
      if (downloadPulseTimer !== null) clearTimeout(downloadPulseTimer);
    };
  });
  let downloading = $derived(
    (downloadSession?.entries ?? []).some(
      (entry) =>
        entry.state === "pending" || entry.state === "receiving" || entry.state === "finalizing",
    ),
  );
  $effect(() => {
    const entries = downloadSession?.entries ?? [];
    for (const entry of entries) {
      if (seenDownloads[entry.id]) continue;
      seenDownloads[entry.id] = true;
      if (entry.state === "pending" || entry.state === "receiving") {
        downloadPulse = true;
        if (downloadPulseTimer !== null) clearTimeout(downloadPulseTimer);
        downloadPulseTimer = setTimeout(() => {
          downloadPulse = false;
        }, 1200);
      }
    }
  });

  // Svelte takes a function. Solve the x component of cubic-bezier(0.2, 0, 0, 1)
  // for its parameter, then evaluate the y component at the same parameter.
  function tabEasing(progress: number): number {
    if (progress === 0 || progress === 1) return progress;
    let low = 0;
    let high = 1;
    for (let step = 0; step < 12; step++) {
      const t = (low + high) / 2;
      const x = 0.6 * (1 - t) ** 2 * t + t ** 3;
      if (x < progress) low = t;
      else high = t;
    }
    const t = (low + high) / 2;
    return t * t * (3 - 2 * t);
  }

  function tabWidth(node: HTMLElement, { duration }: { duration: number }) {
    if (reduced || reducedMotion()) return { duration: 0 };
    const width = node.offsetWidth;
    return {
      duration,
      easing: tabEasing,
      css: (progress: number) =>
        `overflow: hidden; min-width: 0; max-width: ${width * progress}px; opacity: ${progress}`,
    };
  }

  function popup(event: MouseEvent, menu: "tools" | "profile") {
    const rect = (event.currentTarget as HTMLButtonElement).getBoundingClientRect();
    // Native popup rather than an HTML menu below the 76px strip: the site
    // is a separate WebView2 HWND and would occlude a web-only dropdown.
    const action = menu === "tools" ? commands.toolsMenuPopup : commands.profileMenuPopup;
    void action(rect.left, rect.bottom).catch(() => {});
  }
</script>

<!-- Stable browser-owned top chrome. Native content starts below this strip.
     The authoritative AddressField must remain mounted for Rust presentation. -->
<header class="zeus-top-chrome" aria-label="Zeusタブとナビゲーション">
  <div class="zeus-top-tabs" role="group" aria-label="タブ一覧" data-tauri-drag-region>
    <div class="zeus-top-tabstrip" data-tauri-drag-region>
      {#each all as tab (tab.id)}
        <div
          class="zeus-top-tab"
          style:animation-name="none"
          animate:flip={{ duration: reduced ? 0 : 160, easing: cubicOut }}
          in:tabWidth={{ duration: 160 }}
          out:tabWidth={{ duration: 140 }}
          data-active={tab.id === tabs.activeId() && (!inSettings || tab.content === "settings")}
          data-zephium-tab-id={tab.id}
          data-zephium-tab-url={tab.url ?? ""}
          data-zephium-projection-revision={tab.projection_revision}
        >
          <!-- Native's privileged presentation barrier requires the exact
               projected title, even when UI uses a friendly empty label. -->
          <span class="sr-only" data-zephium-tab-label>{tab.title}</span>
          <button
            type="button"
            class="zeus-top-tab-target"
            aria-label={tabLabel(tab)}
            aria-current={tab.id === tabs.activeId() ? "page" : undefined}
            title={tabLabel(tab)}
            onclick={() => onSelect(tab.id)}
          >
            {#if tab.content === "settings"}
              <Settings size={13} aria-hidden="true" />
            {:else if tab.content === "history"}
              <History size={13} aria-hidden="true" />
            {:else if tab.content === "downloads"}
              <Download size={13} aria-hidden="true" />
            {:else if tab.content === "work"}
              <BriefcaseBusiness size={13} aria-hidden="true" />
            {:else if favicons.image(tab.icon) || tab.loading}
              <FavIcon
                image={favicons.image(tab.icon)}
                tone={favicons.tone(tab.icon)}
                loading={tab.loading}
                size={14}
                lit={tab.id === tabs.activeId()}
              />
            {:else if tabMonogram(tab)}
              <span class="zeus-top-tab-monogram" aria-hidden="true">{tabMonogram(tab)}</span>
            {/if}
            <span class="zeus-top-tab-title">{tabLabel(tab)}</span>
          </button>
          {#if !tabs.loneNewTab(tab.id)}
            <button
              class="zeus-top-tab-close"
              type="button"
              title="タブを閉じる"
              aria-label={tab.title ? tab.title + "を閉じる" : "タブを閉じる"}
              onclick={() => tabs.close(tab.id)}
            >
              <X size={13} />
            </button>
          {/if}
        </div>
      {/each}
    </div>
    <button
      class="zeus-top-action"
      type="button"
      title="新しいタブ"
      aria-label="新しいタブ"
      onclick={tabs.open}><Plus size={17} /></button
    >
  </div>
  <div class="zeus-top-navigation" role="group" aria-label="ブラウザ操作">
    <button
      class="zeus-top-action"
      type="button"
      title="戻る"
      aria-label="戻る"
      disabled={!active?.can_go_back}
      onclick={tabs.backActive}><ArrowLeft size={17} /></button
    >
    <button
      class="zeus-top-action"
      type="button"
      title="進む"
      aria-label="進む"
      disabled={!active?.can_go_forward}
      onclick={tabs.forwardActive}><ArrowRight size={17} /></button
    >
    <button
      class="zeus-top-action"
      type="button"
      title="再読み込み"
      aria-label="再読み込み"
      disabled={!active}
      onclick={tabs.reloadActive}><RotateCw size={16} /></button
    >
    <div class="zeus-top-address">
      <AddressField>
        {#snippet trailing(page)}
          <UtilityTray label={page?.warning || "サイト情報"} warning={page?.warning}>
            {#snippet children(open)}
              {#snippet siteHead(name: string | null, control?: Snippet)}
                <SiteHead {page} label={name}>{@render control?.()}</SiteHead>
              {/snippet}
              <BlockerShield {open} head={page ? siteHead : undefined} />
              <ExtensionsSection />
              <SiteDetails {page} {open} />
            {/snippet}
          </UtilityTray>
        {/snippet}
      </AddressField>
    </div>
    <nav class="zeus-top-utilities" aria-label="Zeusのツールと設定">
      {#if showUpdatePill}
        <button
          class="zeus-top-update"
          type="button"
          disabled={updateInstalling || updateState.state === "downloading"}
          data-ready={updateReadyVersion ? "true" : "false"}
          aria-label={updateReadyVersion
            ? `Zeus ${updateReadyVersion} へ再起動して更新`
            : "Zeus のアップデートを準備中"}
          title={updateReadyVersion
            ? `Zeus ${updateReadyVersion} へ再起動して更新`
            : "Zeus のアップデートを準備中"}
          onclick={() => {
            if (updateState.state === "ready") void updates.relaunch();
          }}
        >
          <ArrowUpCircle size={14} />
          <span>{updateInstalling ? "更新中…" : updateReadyVersion ? "更新" : "準備中"}</span>
        </button>
      {/if}
      {#if preferences.enabled("work")}
        <button
          class="zeus-top-action"
          type="button"
          aria-label={inWork ? "ブラウズに戻る" : "作業を開く"}
          title={inWork ? "ブラウズに戻る" : "作業を開く"}
          aria-pressed={inWork}
          onclick={() => void surface.open(inWork ? null : "work")}
        >
          <BriefcaseBusiness size={17} />
        </button>
      {/if}
      <button
        class="zeus-top-action zeus-top-utility-secondary"
        type="button"
        aria-label="履歴"
        title="履歴"
        onclick={() => void surface.open("history")}><History size={17} /></button
      >
      <button
        class="zeus-top-action zeus-top-utility-secondary zeus-top-download"
        type="button"
        data-downloading={downloading ? "true" : "false"}
        data-pulse={downloadPulse ? "true" : "false"}
        aria-label="ダウンロード"
        title={downloadsPanelOpen ? "ダウンロードを閉じる" : "ダウンロード"}
        aria-pressed={downloadsPanelOpen || inDownloadsPage}
        onclick={() => {
          if (downloadsPanelOpen) toolHost.close();
          else if (inDownloadsPage) void surface.open(null);
          else toolHost.open("downloads");
        }}><Download size={17} /></button
      >
      {#if webext.isAvailable()}
        <button
          class="zeus-top-action"
          type="button"
          aria-label={inExtensions ? "拡張機能を閉じる" : "拡張機能"}
          title={inExtensions ? "拡張機能を閉じる" : "拡張機能"}
          aria-pressed={inExtensions}
          onclick={() => void surface.open(inExtensions ? null : "extensions")}
        >
          <Puzzle size={16} />
        </button>
      {/if}
      <button
        class="zeus-top-action"
        type="button"
        aria-label={inSettings ? "設定を閉じる" : "設定"}
        title={inSettings ? "設定を閉じる" : "設定"}
        aria-pressed={inSettings}
        onclick={() => void surface.open(inSettings ? null : "settings")}
      >
        <Settings size={16} />
      </button>
      <button
        class="zeus-top-action"
        type="button"
        aria-label="メニュー"
        title="メニュー"
        aria-haspopup="menu"
        onclick={(event) => popup(event, "tools")}><Ellipsis size={18} /></button
      >
      <button
        class="zeus-top-action"
        type="button"
        aria-label="プロフィール"
        title="プロフィール"
        aria-haspopup="menu"
        onclick={(event) => popup(event, "profile")}><UserRound size={17} /></button
      >
    </nav>
  </div>
</header>
