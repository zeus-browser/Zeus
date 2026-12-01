<script lang="ts">
  import { onMount, type Snippet } from "svelte";
  import {
    ArrowUpRight,
    Bookmark,
    Clock,
    Code,
    History,
    Moon,
    Play,
    Settings2,
    Sparkles,
    Sun,
  } from "@lucide/svelte";
  import { commands } from "$shared/ipc/bindings";
  import { surface as browserPage } from "$domain/surface";
  import { preferences } from "$domain/preferences";
  import { zeusNativeAppearance as appearance } from "$domain/native-appearance";
  import ZeusKineticField from "./ZeusKineticField.svelte";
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
  let date = $derived(
    new Intl.DateTimeFormat("ja-JP", { month: "long", day: "numeric", weekday: "long" }).format(
      now,
    ),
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

<section class="zeus-native-home" aria-label="Zeus Browser 新しいタブ">
  <div class="zeus-native-static-geometry" aria-hidden="true"></div>
  <ZeusKineticField />
  <div class="zeus-native-home-toolbar" aria-label="Zeusの外観">
    <button
      type="button"
      title="ライト／ダーク切替"
      aria-label="ライト／ダーク切替"
      onclick={toggleTheme}
    >
      {#if isDark}<Sun size={18} strokeWidth={1.45} />{:else}<Moon
          size={18}
          strokeWidth={1.45}
        />{/if}
    </button>
    <button
      type="button"
      title="浮遊アニメーション"
      aria-label="浮遊アニメーション"
      aria-pressed={appearance.motion}
      onclick={() => appearance.setMotion(!appearance.motion)}
    >
      <Sparkles size={18} strokeWidth={1.45} />
    </button>
    <button type="button" title="Zeusの外観設定" aria-label="Zeusの外観設定" onclick={oncustomize}>
      <Settings2 size={18} strokeWidth={1.45} />
    </button>
  </div>
  <div class="zeus-native-hero">
    <div class="zeus-native-crest" aria-hidden="true">
      <svg viewBox="0 0 230 193" fill="none" focusable="false">
        <defs
          ><linearGradient id="zeusNativeBolt" x1="0" y1="0" x2="1" y2="1">
            <stop stop-color="#fff" stop-opacity=".96" />
            <stop offset=".5" stop-color="#eef7ff" stop-opacity=".87" />
            <stop offset="1" stop-color="#a5c9ff" stop-opacity=".95" />
          </linearGradient></defs
        >
        <circle cx="115" cy="94" r="78" stroke="white" stroke-width="1.1" opacity=".67" />
        <circle
          cx="115"
          cy="94"
          r="89"
          stroke="white"
          stroke-width=".6"
          opacity=".32"
          stroke-dasharray="12 9 1 13"
        />
        <path
          d="M115 4v10m0 161v12M25 94h12m154 0h12M52 31l9 9m105 105 9 9M179 31l-9 9M62 145l-9 9"
          stroke="white"
          stroke-opacity=".52"
          stroke-width=".7"
        />
        <path
          d="M34 79 A84 84 0 0 1 82 17 M148 17 A84 84 0 0 1 196 79 M196 109 A84 84 0 0 1 148 171 M82 171 A84 84 0 0 1 34 109"
          stroke="#f8dfb8"
          stroke-width="1.15"
          stroke-linecap="round"
          stroke-opacity=".77"
        />
        <path
          d="M115 0 V10 M115 178 V190 M20 94 H33 M197 94 H210"
          stroke="#f8dfb8"
          stroke-width="1.1"
          stroke-opacity=".75"
        />
        <path
          d="M108 11 L115 5 L122 11 M108 177 L115 184 L122 177"
          stroke="#f8dfb8"
          stroke-width=".9"
          stroke-opacity=".68"
        />
        <circle cx="115" cy="5" r="2.5" fill="#f8dfb8" fill-opacity=".8" />
        <circle cx="115" cy="184" r="2" fill="#f8dfb8" fill-opacity=".65" />
        <!-- Only the lightning bolt animates; the ceremonial circles are fixed. -->
        <g class="zeus-brand-bolt">
          <path
            d="M135 11 71 105h45l-24 78 74-102h-48l17-70Z"
            fill="url(#zeusNativeBolt)"
            fill-opacity=".54"
            stroke="white"
            stroke-width="2.25"
          />
          <path
            d="m134 12-63 93h45l-24 77"
            stroke="#f9ffff"
            stroke-opacity=".75"
            stroke-width=".85"
          />
        </g>
        <circle cx="116" cy="4" r="1.8" fill="white" /><circle
          cx="191"
          cy="62"
          r="1.8"
          fill="white"
        />
      </svg>
    </div>
    <h1>Zeus Browser</h1>
    <p class="zeus-native-tagline">FAST <span>/</span> PRIVATE <span>/</span> FLEXIBLE</p>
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
          <span class="zeus-native-shortcut-icon"><link.icon size={24} strokeWidth={1.35} /></span>
          <span>{link.title}</span>
        </button>
      {/each}
      <button type="button" aria-label="履歴" onclick={() => void browserPage.open("history")}>
        <span class="zeus-native-shortcut-icon"><History size={24} strokeWidth={1.35} /></span><span
          >履歴</span
        >
      </button>
      <button type="button" aria-label="Work" onclick={() => void browserPage.open("work")}>
        <span class="zeus-native-shortcut-icon"><ArrowUpRight size={24} strokeWidth={1.35} /></span
        ><span>Work</span>
      </button>
    </nav>
  </div>
  <div class="zeus-native-bottom">
    <div class="zeus-native-title">
      <Clock size={17} strokeWidth={1.2} /> <span>ZEUS / NEW TAB</span>
    </div>
    <time datetime={now.toISOString()}>{clock}<small>{date}</small></time>
  </div>
</section>
