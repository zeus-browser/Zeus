<script lang="ts">
  import { ArrowLeft, ArrowRight, RotateCw, Plus, X, Globe, Zap } from "@lucide/svelte";
  import { tabs } from "$domain/tabs";
  import { AddressField, SiteDetails, SiteHead } from "$features/address";
  import { BlockerShield } from "$features/blocker";
  import { ExtensionsSection } from "$features/extensions";
  import { UtilityTray } from "$features/sidebar";
  import type { Snippet } from "svelte";

  let { onSelect }: { onSelect: (id: string) => void } = $props();
  let active = $derived(tabs.activeTab());
  let all = $derived(tabs.tabs());
</script>

<!-- Stable browser-owned top chrome. Native content starts below this strip.
     The authoritative AddressField must remain mounted for Rust presentation. -->
<header class="zeus-top-chrome" aria-label="Zeusタブとナビゲーション">
  <div class="zeus-top-tabs" role="group" aria-label="タブ一覧">
    <span class="zeus-top-brand" title="Zeus Browser" aria-hidden="true"
      ><Zap size={17} strokeWidth={1.55} /></span
    >
    <div class="zeus-top-tabstrip">
      {#each all as tab (tab.id)}
        <div
          class="zeus-top-tab"
          data-active={tab.id === tabs.activeId()}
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
            aria-label={tab.title || tab.url || "新しいタブ"}
            aria-current={tab.id === tabs.activeId() ? "page" : undefined}
            title={tab.title || tab.url || "新しいタブ"}
            onclick={() => onSelect(tab.id)}
          >
            <Globe size={13} strokeWidth={1.4} />
            <span
              >{tab.title || (tab.url ? tab.url.replace(/^https?:\/\//, "") : "新しいタブ")}</span
            >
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
  </div>
</header>
