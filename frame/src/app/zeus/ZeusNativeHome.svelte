<script lang="ts">
  import { onMount, type Snippet } from "svelte";
  import {
    ArrowUpRight,
    Bookmark,
    Code,
    History,
    Moon,
    Play,
    Settings2,
    Sun,
  } from "@lucide/svelte";
  import { commands } from "$shared/ipc/bindings";
  import { surface as browserPage } from "$domain/surface";
  import { preferences } from "$domain/preferences";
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
  const links = [
    { title: "YouTube", url: "https://www.youtube.com/", icon: Play },
    { title: "GitHub", url: "https://github.com/", icon: Code },
    { title: "Wikipedia", url: "https://ja.wikipedia.org/", icon: Bookmark },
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
    <button type="button" title="Zeusの外観設定" aria-label="Zeusの外観設定" onclick={oncustomize}>
      <Settings2 size={16} strokeWidth={1.5} />
    </button>
  </div>
  <div class="zeus-native-hero">
    <h1>Zeus</h1>
    <!-- Reuse the real native search/command surface; never fake navigation. -->
    <div class="zeus-native-search" role="search">{@render search()}</div>
    <nav class="zeus-native-shortcuts" aria-label="クイックアクセス">
      {#each links as link (link.url)}
        <button
          type="button"
          onclick={(event) =>
            void commands.browserOpenUrl(link.url, event.ctrlKey || event.metaKey)}
          aria-label={link.title}
        >
          <span class="zeus-native-shortcut-icon"><link.icon size={20} strokeWidth={1.5} /></span>
          <span>{link.title}</span>
        </button>
      {/each}
      <button type="button" aria-label="履歴" onclick={() => void browserPage.open("history")}>
        <span class="zeus-native-shortcut-icon"><History size={20} strokeWidth={1.5} /></span>
        <span>履歴</span>
      </button>
      <button type="button" aria-label="Work" onclick={() => void browserPage.open("work")}>
        <span class="zeus-native-shortcut-icon"><ArrowUpRight size={20} strokeWidth={1.5} /></span>
        <span>Work</span>
      </button>
    </nav>
  </div>
  <div class="zeus-native-bottom">
    <time datetime={now.toISOString()}>{clock}</time>
  </div>
</section>
