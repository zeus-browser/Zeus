<script lang="ts">
  import { onMount, tick } from "svelte";
  import {
    ArrowDownToLine,
    ArrowLeft,
    ArrowRight,
    Bookmark,
    ChevronRight,
    CircleUserRound,
    CloudSun,
    EllipsisVertical,
    History,
    House,
    Layers,
    LayoutGrid,
    Menu,
    Moon,
    Plus,
    RotateCw,
    Rss,
    ScanSearch,
    Search,
    Settings2,
    Shield,
    Sparkles,
    Star,
    Sun,
    X,
  } from "@lucide/svelte";
  import ZeusKineticField from "./ZeusKineticField.svelte";
  import { createZeusInteractionCueBus } from "./interaction-cues";
  import "./zeus-chrome.css";

  type Tab = { id: number; title: string };
  type RailId = "home" | "bookmarks" | "history" | "downloads" | "spaces" | "settings";
  const railItems = [
    { id: "home", label: "新しいタブ", icon: LayoutGrid },
    { id: "bookmarks", label: "ブックマーク", icon: Bookmark },
    { id: "history", label: "履歴", icon: History },
    { id: "downloads", label: "ダウンロード", icon: ArrowDownToLine },
    { id: "spaces", label: "ワークスペース", icon: Layers },
    { id: "settings", label: "設定", icon: Settings2 },
  ] as const;
  const shortcuts = [
    { id: "youtube", label: "YouTube" },
    { id: "github", label: "GitHub" },
    { id: "x", label: "X" },
    { id: "wikipedia", label: "Wikipedia" },
    { id: "google", label: "Google" },
  ] as const;
  const sampleUpdates = [
    "新しいブラウザの体験をデザインする",
    "幾何学と透明感を両立するUIへ",
    "プライバシーと操作性をひとつに",
  ];

  let openTabs = $state<Tab[]>([{ id: 1, title: "新しいタブ" }]);
  let selectedTabId = $state(1);
  let selectedRail = $state<RailId>("home");
  let address = $state("");
  let searchText = $state("");
  let notice = $state("");
  let currentDate = $state(new Date());
  let theme = $state<"light" | "dark">("light");
  let motionEnabled = $state(false);
  let majesticDetails = $state(true);
  let controlScale = $state(1);
  let reducedMotion = $state(false);
  const interactionCues = createZeusInteractionCueBus();
  const effectiveMotion = $derived(motionEnabled && !reducedMotion);
  let nextTabId = 2;
  const clock = $derived(
    new Intl.DateTimeFormat("ja-JP", { hour: "2-digit", minute: "2-digit", hour12: false }).format(
      currentDate,
    ),
  );
  const today = $derived(
    new Intl.DateTimeFormat("ja-JP", {
      year: "numeric",
      month: "long",
      day: "numeric",
      weekday: "short",
    }).format(currentDate),
  );
  const railLabel = $derived(railItems.find((item) => item.id === selectedRail)?.label ?? "");

  onMount(() => {
    const interval = window.setInterval(() => (currentDate = new Date()), 60_000);
    const media = window.matchMedia("(prefers-reduced-motion: reduce)");
    const syncPreference = () => {
      reducedMotion = media.matches;
    };
    syncPreference();
    media.addEventListener("change", syncPreference);
    try {
      theme = window.localStorage.getItem("zeus.preview.theme") === "dark" ? "dark" : "light";
      motionEnabled = window.localStorage.getItem("zeus.preview.motion") === "on";
      majesticDetails = window.localStorage.getItem("zeus.preview.majesticDetails") !== "off";
      const storedScale = window.localStorage.getItem("zeus.preview.controlScale");
      if (storedScale !== null) {
        const parsed = Number(storedScale);
        if (Number.isFinite(parsed)) {
          controlScale = Math.round(Math.max(0.8, Math.min(1.25, parsed)) * 100) / 100;
        }
      }
    } catch {
      // Browser privacy settings may deny storage; controls still work in memory.
    }
    return () => {
      window.clearInterval(interval);
      media.removeEventListener("change", syncPreference);
    };
  });

  function setTheme(next: "light" | "dark") {
    theme = next;
    try {
      window.localStorage.setItem("zeus.preview.theme", next);
    } catch {
      /* optional */
    }
  }

  function setMotion(next: boolean) {
    motionEnabled = next;
    try {
      window.localStorage.setItem("zeus.preview.motion", next ? "on" : "off");
    } catch {
      /* optional */
    }
  }

  function setMajesticDetails(next: boolean) {
    majesticDetails = next;
    try {
      window.localStorage.setItem("zeus.preview.majesticDetails", next ? "on" : "off");
    } catch {
      // Preview still works when storage is unavailable.
    }
  }

  function setControlScale(next: number) {
    if (!Number.isFinite(next)) return;
    controlScale = Math.round(Math.max(0.8, Math.min(1.25, next)) * 100) / 100;
    try {
      window.localStorage.setItem("zeus.preview.controlScale", String(controlScale));
    } catch {
      // Private profiles can reject local storage; controls remain functional.
    }
  }

  function newTab() {
    const id = nextTabId++;
    openTabs = [...openTabs, { id, title: "新しいタブ" }];
    interactionCues.emit("tab.open");
    selectedTabId = id;
    selectedRail = "home";
    address = "";
    searchText = "";
    notice = "";
  }
  function closeTab(id: number) {
    if (openTabs.length === 1) return;
    interactionCues.emit("tab.close");
    const remaining = openTabs.filter((tab) => tab.id !== id);
    openTabs = remaining;
    if (selectedTabId === id) selectedTabId = remaining[remaining.length - 1]?.id ?? 1;
  }
  async function selectRail(id: RailId) {
    selectedRail = id;
    notice = "";
    // Compact-height workspace panels scroll independently; returning Home
    // must not inherit a Settings-panel scroll offset.
    await tick();
    const workspace = document.querySelector(".zeus-workspace");
    if (workspace instanceof HTMLElement) workspace.scrollTop = 0;
  }
  function submitSearch(value: string) {
    const term = value.trim();
    if (!term) return;
    // The preview is not a browsing engine. Navigation must be wired to Rust.
    notice = "デザインプレビューです。実際の検索・ページ移動はまだ接続していません。";
    address = term;
    searchText = term;
  }
  function selectShortcut(label: string) {
    notice = label + " のショートカットは、ブラウザ統合時に接続します。";
  }
</script>

<svelte:head>
  <title>Zeus Browser | UI Concept Preview</title>
  <meta name="description" content="Zeus Browser geometric soft futurism user interface preview." />
</svelte:head>

<div
  class="zeus-chrome"
  data-zeus-ui
  data-theme={theme}
  data-motion={effectiveMotion ? "on" : "off"}
  data-majesty={majesticDetails ? "on" : "off"}
  style:--zeus-ui-scale={controlScale}
>
  <div class="zeus-backdrop" aria-hidden="true"></div>
  <ZeusKineticField />
  <header class="zeus-windowbar" aria-label="ブラウザ上部">
    <div class="zeus-app-id">
      <svg viewBox="0 0 28 32" fill="none" aria-hidden="true"
        ><path
          d="M17 2 4 18h10l-4 12 15-18H15L17 2Z"
          stroke="currentColor"
          stroke-width="1.7"
          stroke-linejoin="round"
        /></svg
      >
      <span>Zeus Browser</span>
    </div>
    <div class="zeus-tabs" role="tablist" aria-label="タブ">
      {#each openTabs as tab (tab.id)}
        <div class:current={selectedTabId === tab.id} class="zeus-tab">
          <button
            type="button"
            class="zeus-tab-title"
            role="tab"
            aria-selected={selectedTabId === tab.id}
            onclick={() => {
              selectedTabId = tab.id;
              interactionCues.emit("tab.select");
              selectedRail = "home";
              notice = "";
            }}>{tab.title}</button
          >
          {#if openTabs.length > 1}
            <button
              type="button"
              class="zeus-tab-close"
              aria-label={tab.title + " を閉じる"}
              onclick={() => closeTab(tab.id)}><X size={15} strokeWidth={1.7} /></button
            >
          {:else}
            <X size={16} strokeWidth={1.5} class="zeus-tab-static-close" aria-hidden="true" />
          {/if}
        </div>
      {/each}
      <button
        class="zeus-tab-plus"
        type="button"
        aria-label="新しいタブ"
        title="新しいタブ"
        onclick={newTab}><Plus size={22} strokeWidth={1.45} /></button
      >
    </div>
    <div class="zeus-window-controls" aria-hidden="true">
      <span class="zeus-minimize"></span><span class="zeus-maximize"></span><X
        size={19}
        strokeWidth={1.1}
      />
    </div>
  </header>
  <div class="zeus-navbar">
    <div class="zeus-navigation">
      <button
        type="button"
        aria-label="戻る"
        title="戻る"
        onclick={() => (notice = "履歴ナビゲーションは統合前です。")}
        ><ArrowLeft size={25} strokeWidth={1.5} /></button
      >
      <button
        type="button"
        aria-label="進む"
        title="進む"
        onclick={() => (notice = "履歴ナビゲーションは統合前です。")}
        ><ArrowRight size={25} strokeWidth={1.5} /></button
      >
      <button
        type="button"
        aria-label="再読み込み"
        title="再読み込み"
        onclick={() => (notice = "ブラウザページは接続前です。")}
        ><RotateCw size={23} strokeWidth={1.5} /></button
      >
      <button type="button" aria-label="ホーム" title="ホーム" onclick={() => selectRail("home")}
        ><House size={23} strokeWidth={1.6} /></button
      >
    </div>
    <form
      class="zeus-omnibox"
      onsubmit={(event) => {
        event.preventDefault();
        submitSearch(address);
      }}
    >
      <Search size={21} strokeWidth={1.55} aria-hidden="true" />
      <input
        aria-label="アドレスまたは検索"
        type="text"
        autocomplete="off"
        spellcheck="false"
        placeholder="検索またはURLを入力"
        bind:value={address}
      />
      <button
        class="zeus-omnibox-star"
        type="button"
        aria-label="ブックマークを追加"
        title="ブックマーク"
        onclick={() => selectRail("bookmarks")}><Star size={21} strokeWidth={1.45} /></button
      >
    </form>
    <div class="zeus-navtools">
      <button
        type="button"
        class="zeus-theme-toggle"
        aria-label={theme === "light" ? "ダークモードに切り替え" : "ライトモードに切り替え"}
        title={theme === "light" ? "ダークモード" : "ライトモード"}
        aria-pressed={theme === "dark"}
        onclick={() => setTheme(theme === "light" ? "dark" : "light")}
      >
        {#if theme === "light"}<Moon size={22} strokeWidth={1.45} />{:else}<Sun
            size={22}
            strokeWidth={1.45}
          />{/if}
      </button>
      <button
        type="button"
        class="zeus-motion-toggle"
        aria-label="背景アニメーション"
        title={reducedMotion ? "OSの視差効果を減らす設定で停止中" : "背景アニメーション"}
        aria-pressed={motionEnabled}
        onclick={() => setMotion(!motionEnabled)}><Sparkles size={21} strokeWidth={1.4} /></button
      >
      <button
        type="button"
        aria-label="プライバシー保護"
        title="保護状態は未接続"
        onclick={() => (notice = "保護機能の表示はRust統合後に接続します。")}
        ><Shield size={25} strokeWidth={1.35} /></button
      >
      <button
        type="button"
        aria-label="プロフィール"
        title="プロフィールは未接続"
        onclick={() => (notice = "プロフィール画面は実装前です。")}
        ><CircleUserRound size={26} strokeWidth={1.35} /></button
      >
      <button
        type="button"
        aria-label="その他のメニュー"
        title="メニュー"
        onclick={() => selectRail("settings")}
        ><EllipsisVertical size={23} strokeWidth={1.5} /></button
      >
    </div>
  </div>
  <aside class="zeus-side-rail" aria-label="サイドバー">
    <nav class="zeus-rail-links" aria-label="主要機能">
      {#each railItems as item, i (item.id)}
        {#if i === 5}<span class="zeus-rail-separator" aria-hidden="true"></span>{/if}
        <button
          type="button"
          class:active={selectedRail === item.id}
          aria-label={item.label}
          title={item.label}
          aria-current={selectedRail === item.id ? "page" : undefined}
          onclick={() => selectRail(item.id)}
        >
          <item.icon size={24} strokeWidth={1.45} />
        </button>
      {/each}
    </nav>
    <div class="zeus-rail-ornament" aria-hidden="true">/////</div>
  </aside>
  <main class="zeus-workspace">
    {#if selectedRail === "home"}
      <div class="zeus-home-content">
        <section class="zeus-hero" aria-label="Zeus Browser 新しいタブ">
          <div class="zeus-brandmark" aria-hidden="true">
            <svg viewBox="0 0 230 193" fill="none" role="presentation">
              <defs
                ><linearGradient id="zeusBolt" x1="0" y1="0" x2="1" y2="1"
                  ><stop stop-color="#fff" stop-opacity=".96" /><stop
                    offset=".5"
                    stop-color="#eef7ff"
                    stop-opacity=".87"
                  /><stop offset="1" stop-color="#a5c9ff" stop-opacity=".95" /></linearGradient
                ></defs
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
                d="M116 4C64 8 29 44 27 97c-3 46 25 77 72 89"
                stroke="white"
                stroke-width="1"
                opacity=".58"
                stroke-dasharray="2 5"
              />
              <path
                d="M192 62c6 17 7 34 5 46m-7 18c-8 27-24 42-46 53"
                stroke="white"
                stroke-width="1"
                opacity=".54"
                stroke-dasharray="2 5"
              />
              <!-- Ceremonial, stationary etched orbit. Never animate the ring. -->
              <g class="zeus-majestic-crest">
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
              </g>
              <!-- The astronomical circles stay fixed; only the bolt floats. -->
              <g class="zeus-brand-bolt">
                <path
                  d="M135 11 71 105h45l-24 78 74-102h-48l17-70Z"
                  fill="url(#zeusBolt)"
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
          <p class="zeus-tagline">FAST <span>/</span> PRIVATE <span>/</span> FLEXIBLE</p>
          <form
            class="zeus-search-shell"
            role="search"
            onsubmit={(event) => {
              event.preventDefault();
              submitSearch(searchText);
            }}
          >
            <svg
              class="zeus-search-outline"
              viewBox="0 0 1000 70"
              preserveAspectRatio="none"
              aria-hidden="true"
              ><path
                d="M39 1H961Q975 1 982 11L999 35 982 59Q975 69 961 69H39Q25 69 18 59L1 35 18 11Q25 1 39 1Z"
                fill="none"
                stroke="white"
                stroke-opacity=".86"
                stroke-width="1.5"
              /></svg
            >
            <Search size={31} strokeWidth={1.5} aria-hidden="true" />
            <input
              aria-label="Webを検索"
              type="text"
              placeholder="Webを検索"
              bind:value={searchText}
              autocomplete="off"
            />
            <button type="submit" aria-label="検索する" title="検索する"
              ><ScanSearch size={29} strokeWidth={1.4} /></button
            >
          </form>
          <div class="zeus-shortcuts" aria-label="クイックアクセス">
            {#each shortcuts as shortcut (shortcut.id)}
              <button
                type="button"
                class="zeus-shortcut"
                aria-label={shortcut.label}
                onclick={() => selectShortcut(shortcut.label)}
              >
                <span class="zeus-shortcut-plate">
                  {#if shortcut.id === "youtube"}
                    <svg viewBox="0 0 40 30" width="37" height="30" fill="none" aria-hidden="true">
                      <rect
                        x="2"
                        y="3"
                        width="36"
                        height="24"
                        rx="7"
                        fill="currentColor"
                        opacity=".82"
                      />
                      <path d="m17 10 10 5-10 5z" fill="#e6eeff" />
                    </svg>
                  {:else if shortcut.id === "github"}
                    <svg
                      viewBox="0 0 24 24"
                      width="35"
                      height="35"
                      fill="none"
                      stroke="currentColor"
                      stroke-linecap="round"
                      stroke-linejoin="round"
                      stroke-width="1.9"
                      aria-hidden="true"
                    >
                      <path
                        d="M9 19c-4.3 1.4-4.3-2.5-6-3m12 6v-3.87a3.37 3.37 0 0 0-.94-2.61c3.14-.35 6.44-1.54 6.44-7A5.44 5.44 0 0 0 19 4.77 5.07 5.07 0 0 0 18.91 1S17.73.65 15 2.48a13.38 13.38 0 0 0-7 0C5.27.65 4.09 1 4.09 1A5.07 5.07 0 0 0 4 4.77a5.44 5.44 0 0 0-1.5 3.78c0 5.42 3.3 6.61 6.44 7A3.37 3.37 0 0 0 8 18.13V22"
                      />
                    </svg>
                  {:else if shortcut.id === "x"}<span class="zeus-shortcut-letter x-letter">𝕏</span>
                  {:else if shortcut.id === "wikipedia"}<span
                      class="zeus-shortcut-letter wiki-letter">W</span
                    >
                  {:else}<span class="zeus-shortcut-letter google-letter">G</span>{/if}
                </span><span class="zeus-shortcut-caption">{shortcut.label}</span>
              </button>
            {/each}
            <button
              type="button"
              class="zeus-shortcut"
              aria-label="ショートカットを追加"
              onclick={() => (notice = "ショートカット編集は実装前です。")}
            >
              <span class="zeus-shortcut-plate"><Plus size={35} strokeWidth={1.4} /></span><span
                class="zeus-shortcut-caption">ショートカット<br />を追加</span
              >
            </button>
          </div>
        </section>
        <section class="zeus-bottom-widgets" aria-label="ダッシュボード情報">
          <div class="zeus-news-widget">
            <div class="zeus-news-header">
              <Rss size={21} strokeWidth={1.5} /><span>最新ニュース</span><span
                class="zeus-demo-label">表示例</span
              ><ChevronRight size={18} strokeWidth={1.25} />
            </div>
            <ul>
              {#each sampleUpdates as update, i (update)}<li>
                  <span class="zeus-news-dot" data-tone={i}></span><span>{update}</span><small
                    >サンプル</small
                  >
                </li>{/each}
            </ul>
          </div>
          <div class="zeus-clock-widget">
            <time datetime={currentDate.toISOString()}>{clock}</time><span>{today}</span>
          </div>
          <div class="zeus-weather-widget">
            <CloudSun size={60} strokeWidth={1.1} aria-hidden="true" />
            <div><strong>—°C</strong><span>天気未接続</span></div>
          </div>
        </section>
      </div>
    {:else}
      <section class="zeus-secondary-panel" aria-label={railLabel}>
        <div class="zeus-secondary-title">
          <span class="zeus-ornamental-line" aria-hidden="true"></span>ZEUS WORKSPACE
        </div>
        <div class="zeus-secondary-icon">
          {#each railItems as item (item.id)}{#if item.id === selectedRail}<item.icon
                size={58}
                strokeWidth={1.1}
              />{/if}{/each}
        </div>
        <h2>{railLabel}</h2>
        {#if selectedRail === "settings"}
          <p>Zeusの外観を調整できます。変更はこのブラウザのプレビュー内に保存されます。</p>
          <div class="zeus-appearance-controls" aria-label="外観の設定">
            <div class="zeus-setting-row">
              <div>
                <strong>ダークモード</strong><small>深い藍と紫の夜空、柔らかな光の幾何学</small>
              </div>
              <button
                type="button"
                class="zeus-switch"
                role="switch"
                aria-label="ダークモード"
                aria-checked={theme === "dark"}
                onclick={() => setTheme(theme === "light" ? "dark" : "light")}><span></span></button
              >
            </div>
            <div class="zeus-setting-row">
              <div>
                <strong>浮遊アニメーション</strong><small>稲妻と星図をゆっくり浮遊させます</small>
              </div>
              <button
                type="button"
                class="zeus-switch"
                role="switch"
                aria-label="浮遊アニメーション"
                aria-checked={motionEnabled}
                onclick={() => setMotion(!motionEnabled)}><span></span></button
              >
            </div>
            <div class="zeus-setting-row">
              <div>
                <strong>荘厳な意匠</strong><small
                  >神殿を思わせる金属光沢と静かな儀式的ディテール</small
                >
              </div>
              <button
                type="button"
                class="zeus-switch"
                role="switch"
                aria-label="荘厳な意匠"
                aria-checked={majesticDetails}
                onclick={() => setMajesticDetails(!majesticDetails)}><span></span></button
              >
            </div>
            {#if reducedMotion && motionEnabled}
              <p class="zeus-motion-note" role="status">
                OSの動きを減らす設定を優先し、アニメーションは停止しています。
              </p>
            {/if}
            <div class="zeus-setting-row zeus-control-scale-row">
              <div class="zeus-control-scale-header">
                <label for="zeus-control-scale"
                  ><strong>操作UIの大きさ</strong><small
                    >タブ・ボタン・サイドバー・ショートカット</small
                  ></label
                >
                <output for="zeus-control-scale">{Math.round(controlScale * 100)}%</output>
              </div>
              <input
                id="zeus-control-scale"
                type="range"
                min="0.8"
                max="1.25"
                step="0.01"
                value={controlScale}
                oninput={(event) => setControlScale(Number(event.currentTarget.value))}
              />
              <div class="zeus-control-scale-footer">
                <span>小さく 80%</span>
                <button type="button" class="zeus-scale-reset" onclick={() => setControlScale(1)}
                  >標準に戻す</button
                >
                <span>大きく 125%</span>
              </div>
            </div>
          </div>
        {:else}
          <p>ガラス・細線・幾何学の共通デザインを適用する予定の画面です。</p>
          <p class="zeus-secondary-explainer">この画面の機能はZephiumへの統合後に接続します。</p>
        {/if}
        <button type="button" class="zeus-secondary-return" onclick={() => selectRail("home")}
          ><ArrowLeft size={17} strokeWidth={1.5} /> 新しいタブへ戻る</button
        >
      </section>
    {/if}
  </main>
  {#if notice}
    <div class="zeus-preview-notice" role="status">
      <Menu size={16} strokeWidth={1.5} />{notice}<button
        type="button"
        aria-label="通知を閉じる"
        onclick={() => (notice = "")}><X size={16} /></button
      >
    </div>
  {/if}
</div>
