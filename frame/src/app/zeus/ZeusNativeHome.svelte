<script lang="ts">
  import { onMount, type Snippet } from "svelte";
  import { BriefcaseBusiness, History, Moon, Settings, Sun } from "@lucide/svelte";
  import { commands } from "$shared/ipc/bindings";
  import { surface as browserPage } from "$domain/surface";
  import { preferences } from "$domain/preferences";
  import youtubeMark from "$shared/ui/EngineMark/marks/youtube.png";
  import githubMark from "$shared/ui/EngineMark/marks/github.png";
  import wikipediaMark from "$shared/ui/EngineMark/marks/wikipedia.png";
  import ZeusWordmark from "./ZeusWordmark.svelte";
  import "./native-home.css";

  let { search, oncustomize }: { search: Snippet; oncustomize?: () => void } = $props();
  let now = $state(new Date());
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
    { title: "YouTube", url: "https://www.youtube.com/", icon: youtubeMark },
    { title: "GitHub", url: "https://github.com/", icon: githubMark },
    { title: "Wikipedia", url: "https://ja.wikipedia.org/", icon: wikipediaMark },
  ] as const;
  let isDark = $derived(
    preferences.value("appearance") === "dark" ||
      (preferences.value("appearance") === "system" &&
        window.matchMedia("(prefers-color-scheme: dark)").matches),
  );
  function toggleTheme() {
    void preferences.set("appearance", isDark ? "light" : "dark");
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
    <button type="button" title="外観設定" aria-label="外観設定" onclick={oncustomize}>
      <Settings size={16} strokeWidth={1.5} />
    </button>
  </div>
  <div class="zeus-native-hero">
    <h1 class="zeus-native-wordmark"><ZeusWordmark height={52} /></h1>
    <div class="zeus-native-command-row">
      <!-- Reuse the real native search/command surface; never fake navigation. -->
      <div class="zeus-native-search" role="search">{@render search()}</div>
      {#if preferences.enabled("work")}
        <button
          type="button"
          class="zeus-native-work-cta"
          aria-label="作業を開く"
          onclick={() => void browserPage.open("work")}
        >
          <BriefcaseBusiness size={15} strokeWidth={1.6} />
          <span>作業</span>
        </button>
      {/if}
    </div>
    <nav class="zeus-native-shortcuts" aria-label="クイックアクセス">
      <div class="zeus-native-shortcut-group" aria-label="よく使うサイト">
        {#each links as link (link.url)}
          <button
            type="button"
            onclick={(event) =>
              void commands.browserOpenUrl(link.url, event.ctrlKey || event.metaKey)}
            aria-label={link.title}
          >
            <img class="zeus-native-shortcut-img" src={link.icon} alt="" width="16" height="16" />
            <span>{link.title}</span>
          </button>
        {/each}
      </div>
      <span class="zeus-native-shortcut-divider" aria-hidden="true"></span>
      <div class="zeus-native-shortcut-group zeus-native-shortcut-tools" aria-label="ブラウザ機能">
        <button type="button" aria-label="履歴" onclick={() => void browserPage.open("history")}>
          <History size={14} strokeWidth={1.6} />
          <span>履歴</span>
        </button>
      </div>
    </nav>
  </div>
  <div class="zeus-native-bottom">
    <time datetime={now.toISOString()}>{clock}</time>
    <span class="zeus-native-date">{dateLabel}</span>
  </div>
</section>
