<script lang="ts">
  import { onMount, type Snippet } from "svelte";
  import { ArrowRight, History, Moon, Settings2, Sun } from "@lucide/svelte";
  import { commands } from "$shared/ipc/bindings";
  import { surface as browserPage } from "$domain/surface";
  import { preferences } from "$domain/preferences";
  import "./native-home.css";

  let { search, oncustomize }: { search: Snippet; oncustomize?: () => void } = $props();
  let now = $state(new Date());
  let mode = $state<"search" | "work">("search");
  let workHint = $state("");
  onMount(() => {
    const timer = window.setInterval(() => (now = new Date()), 60_000);
    return () => window.clearInterval(timer);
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
  const links = [
    { title: "YouTube", url: "https://www.youtube.com/", mark: "Y" },
    { title: "GitHub", url: "https://github.com/", mark: "G" },
    { title: "Wikipedia", url: "https://ja.wikipedia.org/", mark: "W" },
  ] as const;
  let isDark = $derived(
    preferences.value("appearance") === "dark" ||
      (preferences.value("appearance") === "system" &&
        window.matchMedia("(prefers-color-scheme: dark)").matches),
  );
  function toggleTheme() {
    void preferences.set("appearance", isDark ? "light" : "dark");
  }
  function openWorkFromBar(event: SubmitEvent) {
    event.preventDefault();
    workHint = "";
    void browserPage.open("work");
  }
</script>

<section class="zeus-native-home" aria-label="Zeus 新しいタブ">
  <div class="zeus-native-oil-canvas" aria-hidden="true"></div>
  <div class="zeus-native-home-toolbar" aria-label="Zeusの外観">
    <button
      type="button"
      title="ライト／ダーク切替"
      aria-label="ライト／ダーク切替"
      onclick={toggleTheme}
    >
      {#if isDark}<Sun size={16} strokeWidth={1.5} />{:else}<Moon
          size={16}
          strokeWidth={1.5}
        />{/if}
    </button>
    <button type="button" title="Zeusの外観設定" aria-label="Zeusの外観設定" onclick={oncustomize}>
      <Settings2 size={16} strokeWidth={1.5} />
    </button>
  </div>
  <div class="zeus-native-hero">
    <h1>Zeus</h1>
    {#if preferences.enabled("work")}
      <div class="zeus-native-mode-switch" role="tablist" aria-label="入力モード">
        <button
          type="button"
          role="tab"
          aria-selected={mode === "search"}
          onclick={() => (mode = "search")}>検索</button
        >
        <button
          type="button"
          role="tab"
          aria-selected={mode === "work"}
          onclick={() => (mode = "work")}>作業に頼む</button
        >
      </div>
    {/if}
    {#if mode === "work" && preferences.enabled("work")}
      <form class="zeus-native-search zeus-native-work-bar" onsubmit={openWorkFromBar}>
        <input
          type="text"
          bind:value={workHint}
          placeholder="作業パネルを開いて依頼する…"
          aria-label="作業に頼む"
        />
        <button type="submit" class="zeus-native-work-go" aria-label="作業を開く">
          <ArrowRight size={15} strokeWidth={1.6} />
        </button>
      </form>
    {:else}
      <!-- Reuse the real native search/command surface; never fake navigation. -->
      <div class="zeus-native-search" role="search">{@render search()}</div>
    {/if}
    <nav class="zeus-native-shortcuts" aria-label="クイックアクセス">
      <div class="zeus-native-shortcut-group" aria-label="よく使うサイト">
        {#each links as link (link.url)}
          <button
            type="button"
            onclick={(event) =>
              void commands.browserOpenUrl(link.url, event.ctrlKey || event.metaKey)}
            aria-label={link.title}
          >
            <span class="zeus-native-shortcut-mark" aria-hidden="true">{link.mark}</span>
            <span>{link.title}</span>
          </button>
        {/each}
      </div>
      <span class="zeus-native-shortcut-divider" aria-hidden="true"></span>
      <div class="zeus-native-shortcut-group zeus-native-shortcut-tools" aria-label="ブラウザ機能">
        <button type="button" aria-label="履歴" onclick={() => void browserPage.open("history")}>
          <History size={14} strokeWidth={1.5} />
          <span>履歴</span>
        </button>
        {#if preferences.enabled("work")}
          <button type="button" aria-label="作業" onclick={() => void browserPage.open("work")}>
            <span>作業</span>
          </button>
        {/if}
      </div>
    </nav>
  </div>
  <div class="zeus-native-bottom">
    <time datetime={now.toISOString()}>{clock}</time>
    <span class="zeus-native-date">{dateLabel}</span>
  </div>
</section>
