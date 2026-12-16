<script lang="ts">
  import { onMount } from "svelte";
  import {
    BriefcaseBusiness,
    Check,
    ChevronDown,
    ChevronRight,
    Copy,
    Cpu,
    Download,
    Info,
    Keyboard,
    Layers,
    Moon,
    Paintbrush,
    Plug,
    Plus,
    Puzzle,
    Search,
    Shield,
    SlidersHorizontal,
    Sun,
    Trash2,
    X,
    Zap,
  } from "@lucide/svelte";
  import {
    ipc,
    type AgentStatus,
    type AiProvidersResponse,
    type BrowserSnapshot,
    type ExtensionInfo,
    type PermissionTier,
  } from "./ipc";

  let {
    snap,
    onclose,
  }: {
    snap: BrowserSnapshot;
    onclose: () => void;
  } = $props();

  type Section =
    | "general"
    | "appearance"
    | "tabs"
    | "newtab"
    | "search"
    | "privacy"
    | "downloads"
    | "extensions"
    | "keyboard"
    | "work"
    | "ai"
    | "mcp"
    | "about";

  let section = $state<Section>("general");
  let navQuery = $state("");
  let extensions = $state<ExtensionInfo[]>([]);
  let extPath = $state("");
  let extMsg = $state("");
  let agent = $state<AgentStatus | null>(null);
  let aiStatus = $state<AiProvidersResponse | null>(null);
  let expandedProvider = $state<string | null>(null);
  let keyDrafts = $state<Record<string, string>>({});
  let keySaved = $state<string | null>(null);
  let copied = $state(false);
  let historyCleared = $state(false);
  let isDefaultBrowser = $state(false);

  let searchEngine = $state("google");
  let language = $state("ja");
  let uiScale = $state(100);
  let reduceMotion = $state(false);
  let showClock = $state(true);
  let showQuickLinks = $state(true);
  let nativeControl = $state(true);
  let multiTabConcurrency = $state("4");
  let parallelWorkers = $state("4");
  let reasoningEffort = $state("auto");

  let isDark = $derived(snap.theme === "dark");

  const navGroups: Array<{
    group: string;
    items: Array<{ id: Section; label: string; keywords: string }>;
  }> = [
    {
      group: "ブラウザ",
      items: [
        { id: "general", label: "一般", keywords: "起動 既定 デフォルト プライベート テーマ" },
        { id: "appearance", label: "外観", keywords: "ダーク ライト サイズ スケール 視差" },
        { id: "tabs", label: "タブ", keywords: "タブバー 復元" },
        { id: "newtab", label: "新しいタブ", keywords: "ホーム 時計 クイックリンク" },
        { id: "search", label: "検索", keywords: "Google DuckDuckGo Bing Kagi Perplexity" },
        { id: "privacy", label: "プライバシー", keywords: "広告ブロック パスワード 自動保存 履歴" },
        { id: "downloads", label: "ダウンロード", keywords: "保存先 履歴" },
        { id: "extensions", label: "拡張機能", keywords: "CRX ZIP Chrome 拡張" },
        { id: "keyboard", label: "キーボード", keywords: "ショートカット Ctrl F12" },
      ],
    },
    {
      group: "Work",
      items: [
        { id: "work", label: "Work", keywords: "診断 権限 並列 タブ操作" },
        { id: "ai", label: "AI", keywords: "モデル ChatGPT OAuth OpenAI Claude Gemini APIキー" },
        { id: "mcp", label: "接続 (MCP)", keywords: "MCP ブリッジ トークン localhost" },
      ],
    },
    {
      group: "その他",
      items: [{ id: "about", label: "Zeus について", keywords: "バージョン 更新" }],
    },
  ];

  let filteredGroups = $derived.by(() => {
    const q = navQuery.trim().toLowerCase();
    if (!q) return navGroups;
    return navGroups
      .map((g) => ({
        group: g.group,
        items: g.items.filter(
          (i) =>
            i.label.toLowerCase().includes(q) || i.keywords.toLowerCase().includes(q),
        ),
      }))
      .filter((g) => g.items.length > 0);
  });

  let activeProviderObj = $derived(
    aiStatus?.providers.find((p) => p.id === aiStatus?.active_provider) ?? null,
  );

  async function loadExtras() {
    const [exts, ag, def, ai, se, sc, rm, nc, mt, pw, re, lang] = await Promise.all([
      ipc.extensionsList().catch(() => []),
      ipc.agentStatus().catch(() => null),
      ipc.defaultBrowserStatus().catch(() => false),
      ipc.aiProvidersStatus().catch(() => null),
      ipc.settingGet("search.engine").catch(() => null),
      ipc.settingGet("ui.scale").catch(() => null),
      ipc.settingGet("ui.reduce-motion").catch(() => null),
      ipc.settingGet("work.native-control").catch(() => null),
      ipc.settingGet("work.multi-tab-concurrency").catch(() => null),
      ipc.settingGet("work.parallel-workers").catch(() => null),
      ipc.settingGet("ai.reasoning").catch(() => null),
      ipc.settingGet("ui.language").catch(() => null),
    ]);
    extensions = exts;
    agent = ag;
    isDefaultBrowser = def;
    aiStatus = ai;
    if (se) searchEngine = se;
    if (sc) uiScale = Number(sc) || 100;
    if (rm) reduceMotion = rm === "true";
    if (nc) nativeControl = nc !== "off";
    if (mt) multiTabConcurrency = mt;
    if (pw) parallelWorkers = pw;
    if (re) reasoningEffort = re;
    if (lang) language = lang;
  }

  onMount(() => {
    void loadExtras();
    const onFocus = () => {
      void ipc.defaultBrowserStatus().then((v) => (isDefaultBrowser = v)).catch(() => {});
    };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  });

  async function setTier(tier: PermissionTier) {
    await ipc.agentSetPermission(tier);
    agent = await ipc.agentStatus();
  }

  async function copyMcp() {
    if (!agent) return;
    await navigator.clipboard.writeText(
      JSON.stringify(
        { url: agent.mcp_url, headers: { Authorization: `Bearer ${agent.mcp_token}` } },
        null,
        2,
      ),
    );
    copied = true;
    window.setTimeout(() => (copied = false), 1500);
  }
</script>

<section class="settings-shell">
  <aside class="settings-nav">
    <div class="settings-nav-head">
      <h2>設定</h2>
      <button class="icon-btn" title="閉じる" onclick={onclose}><X size={15} /></button>
    </div>

    <div class="nav-search">
      <Search size={13} />
      <input type="search" placeholder="設定を検索" bind:value={navQuery} />
    </div>

    <div class="nav-list">
      {#each filteredGroups as g (g.group)}
        <div class="nav-group">{g.group}</div>
        {#each g.items as item (item.id)}
          <button
            class="nav-item"
            data-active={section === item.id}
            onclick={() => (section = item.id)}
          >
            {#if item.id === "general"}<SlidersHorizontal size={15} />
            {:else if item.id === "appearance"}<Paintbrush size={15} />
            {:else if item.id === "tabs"}<Layers size={15} />
            {:else if item.id === "newtab"}<Plus size={15} />
            {:else if item.id === "search"}<Search size={15} />
            {:else if item.id === "privacy"}<Shield size={15} />
            {:else if item.id === "downloads"}<Download size={15} />
            {:else if item.id === "extensions"}<Puzzle size={15} />
            {:else if item.id === "keyboard"}<Keyboard size={15} />
            {:else if item.id === "work"}<BriefcaseBusiness size={15} />
            {:else if item.id === "ai"}<Cpu size={15} />
            {:else if item.id === "mcp"}<Plug size={15} />
            {:else}<Info size={15} />{/if}
            <span>{item.label}</span>
          </button>
        {/each}
      {/each}
    </div>
  </aside>

  <div class="settings-body">
    <div class="settings-page">
      <header class="page-heading">
        <h1>
          {#if section === "general"}一般
          {:else if section === "appearance"}外観
          {:else if section === "tabs"}タブ
          {:else if section === "newtab"}新しいタブ
          {:else if section === "search"}検索
          {:else if section === "privacy"}プライバシー
          {:else if section === "downloads"}ダウンロード
          {:else if section === "extensions"}拡張機能
          {:else if section === "keyboard"}キーボード
          {:else if section === "work"}Work
          {:else if section === "ai"}AI
          {:else if section === "mcp"}接続 (MCP)
          {:else}Zeus について{/if}
        </h1>
      </header>

      {#if section === "general"}
        <div class="s-group">
          <div class="s-group-title">起動とウィンドウ</div>
          <div class="s-card">
            <div class="s-row">
              <div class="s-label"><strong>テーマ</strong></div>
              <button
                class="pill-btn"
                onclick={() => void ipc.settingSet("theme", isDark ? "light" : "dark")}
              >
                {#if isDark}<Sun size={14} /> ライト{:else}<Moon size={14} /> ダーク{/if}
              </button>
            </div>
            <div class="s-row">
              <div class="s-label"><strong>プライベートウィンドウ</strong></div>
              <button class="pill-btn" onclick={() => void ipc.privateWindowOpen()}>
                新しいプライベートウィンドウ
              </button>
            </div>
          </div>
        </div>

        <div class="s-group">
          <div class="s-group-title">言語</div>
          <div class="s-card">
            <div class="s-row">
              <div class="s-label"><strong>表示言語</strong></div>
              <select
                class="select-box"
                bind:value={language}
                onchange={() => void ipc.settingSet("ui.language", language)}
              >
                <option value="ja">日本語</option>
                <option value="en">English</option>
                <option value="zh-CN">简体中文</option>
                <option value="ko">한국어</option>
              </select>
            </div>
          </div>
        </div>

        <div class="s-group">
          <div class="s-group-title">ダウンロード</div>
          <div class="s-card">
            <div class="s-row">
              <div class="s-label">
                <strong>保存先フォルダ</strong>
                <span>%USERPROFILE%\Downloads</span>
              </div>
              <button class="pill-btn" onclick={() => void ipc.setPageView("downloads")}>履歴を開く</button>
            </div>
          </div>
        </div>

        <div class="default-callout">
          <span class="callout-icon"><Zap size={24} strokeWidth={1.6} /></span>
          <div class="callout-text">
            {#if isDefaultBrowser}
              <strong>Zeus は既定のブラウザです</strong>
              <span>Web リンクは Zeus で開かれます。</span>
            {:else}
              <strong>Zeus を既定のブラウザにする</strong>
              <span>Windows の「既定のアプリ」画面を開いて設定します。</span>
            {/if}
          </div>
          {#if !isDefaultBrowser}
            <button
              class="primary-btn"
              onclick={async () => {
                await ipc.defaultBrowserRequest();
                isDefaultBrowser = await ipc.defaultBrowserStatus();
              }}
            >
              既定にする
            </button>
          {/if}
        </div>

      {:else if section === "appearance"}
        <div class="s-group">
          <div class="s-group-title">テーマと表示</div>
          <div class="s-card">
            <div class="s-row">
              <div class="s-label"><strong>外観モード</strong></div>
              <button
                class="pill-btn"
                onclick={() => void ipc.settingSet("theme", isDark ? "light" : "dark")}
              >
                {isDark ? "ダーク" : "ライト"}
              </button>
            </div>
            <div class="s-row">
              <div class="s-label"><strong>UI サイズ ({uiScale}%)</strong></div>
              <input
                type="range"
                min="80"
                max="125"
                step="5"
                bind:value={uiScale}
                onchange={() => void ipc.settingSet("ui.scale", String(uiScale))}
              />
            </div>
            <div class="s-row">
              <div class="s-label"><strong>視差効果を減らす</strong></div>
              <button
                class="switch-btn"
                data-on={reduceMotion}
                onclick={() => {
                  reduceMotion = !reduceMotion;
                  void ipc.settingSet("ui.reduce-motion", String(reduceMotion));
                }}
              >
                {reduceMotion ? "ON" : "OFF"}
              </button>
            </div>
          </div>
        </div>

      {:else if section === "tabs"}
        <div class="s-group">
          <div class="s-group-title">タブ</div>
          <div class="s-card">
            <div class="s-row">
              <div class="s-label"><strong>タブバー位置</strong></div>
              <span class="tag">上部固定</span>
            </div>
            <div class="s-row">
              <div class="s-label"><strong>閉じたタブを復元</strong><span>Ctrl + Shift + T</span></div>
              <button class="pill-btn" onclick={() => void ipc.tabReopenClosed()}>復元</button>
            </div>
          </div>
        </div>

      {:else if section === "newtab"}
        <div class="s-group">
          <div class="s-group-title">新しいタブの表示</div>
          <div class="s-card">
            <div class="s-row">
              <div class="s-label"><strong>時計を表示</strong></div>
              <button
                class="switch-btn"
                data-on={showClock}
                onclick={() => {
                  showClock = !showClock;
                  void ipc.settingSet("newtab.clock", String(showClock));
                }}
              >
                {showClock ? "ON" : "OFF"}
              </button>
            </div>
            <div class="s-row">
              <div class="s-label"><strong>クイックリンクを表示</strong></div>
              <button
                class="switch-btn"
                data-on={showQuickLinks}
                onclick={() => {
                  showQuickLinks = !showQuickLinks;
                  void ipc.settingSet("newtab.links", String(showQuickLinks));
                }}
              >
                {showQuickLinks ? "ON" : "OFF"}
              </button>
            </div>
          </div>
        </div>

      {:else if section === "search"}
        <div class="s-group">
          <div class="s-group-title">検索エンジン</div>
          <div class="s-card">
            <div class="s-row">
              <div class="s-label"><strong>アドレスバーで使用する検索エンジン</strong></div>
              <select
                class="select-box"
                bind:value={searchEngine}
                onchange={() => void ipc.settingSet("search.engine", searchEngine)}
              >
                <option value="google">Google</option>
                <option value="duckduckgo">DuckDuckGo</option>
                <option value="bing">Bing</option>
                <option value="kagi">Kagi</option>
                <option value="perplexity">Perplexity</option>
              </select>
            </div>
          </div>
        </div>

      {:else if section === "privacy"}
        <div class="s-group">
          <div class="s-group-title">保護</div>
          <div class="s-card">
            <div class="s-row">
              <div class="s-label">
                <strong>広告ブロッカー</strong>
                <span>累計 {snap.blocked_count} 件遮断</span>
              </div>
              <button
                class="switch-btn"
                data-on={snap.blocker_enabled}
                onclick={() => void ipc.blockerSetEnabled(!snap.blocker_enabled)}
              >
                {snap.blocker_enabled ? "ON" : "OFF"}
              </button>
            </div>
            <div class="s-row">
              <div class="s-label">
                <strong>パスワードの自動保存・自動入力</strong>
                <span>WebView2 ネイティブ自動保存が有効</span>
              </div>
              <span class="tag">有効</span>
            </div>
          </div>
        </div>

        <div class="s-group">
          <div class="s-group-title">閲覧データ</div>
          <div class="s-card">
            <div class="s-row">
              <div class="s-label"><strong>閲覧履歴を消去</strong></div>
              <button
                class="pill-btn"
                onclick={async () => {
                  await ipc.historyClear();
                  historyCleared = true;
                  window.setTimeout(() => (historyCleared = false), 2000);
                }}
              >
                <Trash2 size={13} /> {historyCleared ? "消去済み" : "履歴を消去"}
              </button>
            </div>
          </div>
        </div>

      {:else if section === "downloads"}
        <div class="s-group">
          <div class="s-group-title">言語</div>
          <div class="s-card">
            <div class="s-row">
              <div class="s-label"><strong>表示言語</strong></div>
              <select
                class="select-box"
                bind:value={language}
                onchange={() => void ipc.settingSet("ui.language", language)}
              >
                <option value="ja">日本語</option>
                <option value="en">English</option>
                <option value="zh-CN">简体中文</option>
                <option value="ko">한국어</option>
              </select>
            </div>
          </div>
        </div>

        <div class="s-group">
          <div class="s-group-title">ダウンロード</div>
          <div class="s-card">
            <div class="s-row">
              <div class="s-label"><strong>保存先</strong></div>
              <span class="tag">%USERPROFILE%\Downloads</span>
            </div>
            <div class="s-row">
              <div class="s-label"><strong>履歴 ({snap.downloads.length} 件)</strong></div>
              <div class="btn-row">
                <button class="pill-btn" onclick={() => void ipc.downloadClearFinished()}>完了済みをクリア</button>
                <button class="pill-btn" onclick={() => void ipc.setPageView("downloads")}>履歴を開く</button>
              </div>
            </div>
          </div>
        </div>

      {:else if section === "extensions"}
        <div class="s-group">
          <div class="s-group-title">拡張機能の追加</div>
          <form
            class="ext-form"
            onsubmit={async (e) => {
              e.preventDefault();
              extMsg = "";
              if (!extPath.trim()) return;
              try {
                await ipc.extensionInstall(extPath.trim());
                extPath = "";
                extensions = await ipc.extensionsList();
                extMsg = "追加しました";
              } catch (err) {
                extMsg = String(err);
              }
            }}
          >
            <input
              type="text"
              placeholder="展開済みフォルダ / .crx / .zip のフルパス"
              bind:value={extPath}
            />
            <button class="primary-btn" type="submit">追加</button>
          </form>
          {#if extMsg}<p class="hint">{extMsg}</p>{/if}
        </div>

        <div class="s-group">
          <div class="s-group-title">インストール済み ({extensions.length})</div>
          <div class="s-card">
            {#if extensions.length === 0}
              <div class="s-row"><span class="hint">拡張機能はありません</span></div>
            {:else}
              {#each extensions as ext (ext.id)}
                <div class="s-row">
                  <div class="s-label">
                    <strong>{ext.name} <span class="hint">v{ext.version}</span></strong>
                    <span>{ext.description || ext.id}</span>
                  </div>
                  <div class="btn-row">
                    <button
                      class="switch-btn"
                      data-on={ext.enabled}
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
                      <Trash2 size={14} />
                    </button>
                  </div>
                </div>
              {/each}
            {/if}
          </div>
        </div>

      {:else if section === "keyboard"}
        <div class="s-group">
          <div class="s-group-title">ショートカット</div>
          <div class="s-card">
            <div class="s-row"><strong>新しいタブ</strong><span class="tag">Ctrl + T</span></div>
            <div class="s-row"><strong>タブを閉じる</strong><span class="tag">Ctrl + W</span></div>
            <div class="s-row"><strong>閉じたタブを復元</strong><span class="tag">Ctrl + Shift + T</span></div>
            <div class="s-row"><strong>プライベートウィンドウ</strong><span class="tag">Ctrl + Shift + N</span></div>
            <div class="s-row"><strong>アドレス欄にフォーカス</strong><span class="tag">Ctrl + L</span></div>
            <div class="s-row"><strong>再読み込み</strong><span class="tag">Ctrl + R / F5</span></div>
            <div class="s-row"><strong>ブックマーク追加・解除</strong><span class="tag">Ctrl + D</span></div>
            <div class="s-row"><strong>拡大 / 縮小 / リセット</strong><span class="tag">Ctrl + + / - / 0</span></div>
            <div class="s-row"><strong>開発者ツール</strong><span class="tag">F12</span></div>
          </div>
        </div>

      {:else if section === "work"}
        <div class="s-group">
          <div class="s-group-title">Work のプライバシーと実行制限</div>
          <div class="s-card">
            <div class="s-row">
              <div class="s-label">
                <strong>AI ページ診断の許可</strong>
                <span>パスワード・Cookie は除外</span>
              </div>
              <select
                class="select-box"
                value={agent?.permission_tier ?? "ask"}
                onchange={(e) => void setTier((e.currentTarget as HTMLSelectElement).value as PermissionTier)}
              >
                <option value="ask">毎回確認（数値サマリー）</option>
                <option value="always">常に許可（数値サマリー）</option>
                <option value="full">開発者フル権限</option>
              </select>
            </div>
            <div class="s-row">
              <div class="s-label">
                <strong>AI によるページ操作</strong>
                <span>開発者フル権限時のみ有効（パスワード・Cookie は除外）</span>
              </div>
              <button
                class="switch-btn"
                data-on={nativeControl}
                onclick={() => {
                  nativeControl = !nativeControl;
                  void ipc.settingSet("work.native-control", nativeControl ? "confirm" : "off");
                }}
              >
                {nativeControl ? "ON" : "OFF"}
              </button>
            </div>
            <div class="s-row">
              <div class="s-label">
                <strong>複数タブの同時実行数</strong>
                <span>裏タブの一括観測・操作の最大並列数（1〜8、既定 4）</span>
              </div>
              <select
                class="select-box"
                bind:value={multiTabConcurrency}
                onchange={() => void ipc.settingSet("work.multi-tab-concurrency", multiTabConcurrency)}
              >
                {#each ["1", "2", "3", "4", "5", "6", "7", "8"] as n}
                  <option value={n}>{n} タブ{n === "4" ? "（既定）" : ""}</option>
                {/each}
              </select>
            </div>
            <div class="s-row">
              <div class="s-label">
                <strong>作業の並列ワーカー上限</strong>
                <span>サブタスクを同時に実行するワーカー数（1〜6、既定 4）</span>
              </div>
              <select
                class="select-box"
                bind:value={parallelWorkers}
                onchange={() => void ipc.settingSet("work.parallel-workers", parallelWorkers)}
              >
                {#each ["1", "2", "3", "4", "5", "6"] as n}
                  <option value={n}>{n} ワーカー{n === "4" ? "（既定）" : ""}</option>
                {/each}
              </select>
            </div>
          </div>
        </div>

      {:else if section === "ai"}
        {#if aiStatus}
          <div class="s-group">
            <div class="s-group-title">使用するモデル</div>
            <div class="s-card">
              <div class="s-row">
                <div class="s-label">
                  <strong>プロバイダ</strong>
                  <span>Work で使用する接続先</span>
                </div>
                <select
                  class="select-box"
                  value={aiStatus.active_provider}
                  onchange={async (e) => {
                    const pid = (e.currentTarget as HTMLSelectElement).value;
                    const p = aiStatus?.providers.find((x) => x.id === pid);
                    await ipc.aiSetModel(pid, p?.models[0] ?? "gpt-6.1-sol");
                    aiStatus = await ipc.aiProvidersStatus();
                  }}
                >
                  {#each aiStatus.providers as p (p.id)}
                    <option value={p.id}>{p.label}{p.configured ? "" : "（未設定）"}</option>
                  {/each}
                </select>
              </div>
              <div class="s-row">
                <div class="s-label">
                  <strong>メインモデル (Lead)</strong>
                </div>
                <select
                  class="select-box"
                  value={aiStatus.active_model}
                  onchange={async (e) => {
                    if (!aiStatus) return;
                    await ipc.aiSetModel(
                      aiStatus.active_provider,
                      (e.currentTarget as HTMLSelectElement).value,
                    );
                    aiStatus = await ipc.aiProvidersStatus();
                  }}
                >
                  {#each activeProviderObj?.models ?? [] as m}
                    <option value={m}>{m}</option>
                  {/each}
                </select>
              </div>
              <div class="s-row">
                <div class="s-label"><strong>推論の深さ</strong></div>
                <select
                  class="select-box"
                  bind:value={reasoningEffort}
                  onchange={() => void ipc.settingSet("ai.reasoning", reasoningEffort)}
                >
                  <option value="auto">自動（モデル既定）</option>
                  <option value="low">低 (Low)</option>
                  <option value="medium">中 (Medium)</option>
                  <option value="high">高 (High)</option>
                  <option value="xhigh">超高 (XHigh)</option>
                  <option value="max">最大 (Max)</option>
                </select>
              </div>
            </div>
          </div>

          <div class="s-group">
            <div class="s-group-title">ChatGPT ログイン</div>
            <div class="s-card">
              {#each aiStatus.providers.filter((p) => p.auth_kind === "oauth") as p (p.id)}
                <div class="s-row">
                  <div class="s-label">
                    <strong>{p.label}</strong>
                    <span>{p.configured ? "接続済み（ローカル Codex セッション）" : "未ログイン"}</span>
                  </div>
                  <button
                    class="pill-btn"
                    data-on={aiStatus.active_provider === p.id}
                    onclick={async () => {
                      await ipc.aiSetModel(p.id, p.models[0]);
                      aiStatus = await ipc.aiProvidersStatus();
                    }}
                  >
                    {#if aiStatus.active_provider === p.id}<Check size={13} /> 使用中{:else}使用する{/if}
                  </button>
                </div>
              {/each}
            </div>
          </div>

          <div class="s-group">
            <div class="s-group-title">API キー</div>
            <div class="s-card">
              {#each aiStatus.providers.filter((p) => p.auth_kind === "api_key") as p (p.id)}
                {@const open = expandedProvider === p.id}
                <div class="s-row-col">
                  <button
                    class="provider-toggle"
                    onclick={() => (expandedProvider = open ? null : p.id)}
                  >
                    <div class="provider-left">
                      {#if open}<ChevronDown size={14} />{:else}<ChevronRight size={14} />{/if}
                      <strong>{p.label}</strong>
                    </div>
                    <span class="tag" data-ok={p.configured}>
                      {p.configured ? "設定済み" : "未設定"}
                    </span>
                  </button>
                  {#if open}
                    <div class="provider-body">
                      <input
                        class="key-input"
                        type="password"
                        placeholder={`${p.label} API キー`}
                        value={keyDrafts[p.id] ?? ""}
                        oninput={(e) => (keyDrafts[p.id] = (e.currentTarget as HTMLInputElement).value)}
                      />
                      <button
                        class="primary-btn"
                        onclick={async () => {
                          await ipc.aiSetKey(p.id, keyDrafts[p.id] ?? "");
                          keyDrafts[p.id] = "";
                          keySaved = p.id;
                          aiStatus = await ipc.aiProvidersStatus();
                          window.setTimeout(() => (keySaved = null), 1500);
                        }}
                      >
                        {keySaved === p.id ? "保存済み" : "保存"}
                      </button>
                    </div>
                  {/if}
                </div>
              {/each}
            </div>
          </div>
        {/if}

      {:else if section === "mcp"}
        <div class="s-group">
          <div class="s-group-title">ローカル MCP ブリッジ</div>
          <div class="s-card">
            <div class="s-row">
              <div class="s-label">
                <strong>エンドポイント</strong>
                <span>{agent?.mcp_url ?? "起動中"}</span>
              </div>
              <button class="pill-btn" onclick={copyMcp}>
                <Copy size={13} /> {copied ? "コピー済み" : "接続設定コピー"}
              </button>
            </div>
          </div>
        </div>

      {:else}
        <div class="s-group">
          <div class="s-card">
            <div class="s-row">
              <div class="s-label">
                <strong>Zeus</strong>
                <span>Windows x64</span>
              </div>
              <span class="tag">v2.0.0</span>
            </div>
          </div>
        </div>
      {/if}
    </div>
  </div>
</section>

<style>
  .settings-shell {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 236px minmax(0, 1fr);
    background: var(--bg-surface-solid);
  }

  .settings-nav {
    padding: 14px 10px;
    border-right: 1px solid var(--border);
    background: var(--bg-chrome);
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-height: 0;
  }

  .settings-nav-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 6px;
  }

  .settings-nav-head h2 {
    margin: 0;
    font-size: 15px;
    font-weight: 700;
  }

  .nav-search {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 32px;
    padding: 0 10px;
    border-radius: 8px;
    border: 1px solid var(--border);
    background: var(--bg-surface);
    color: var(--text-muted);
  }

  .nav-search input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: transparent;
    outline: none;
    font-size: 12px;
    color: var(--text);
  }

  .nav-list {
    flex: 1;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .nav-group {
    font-size: 11px;
    font-weight: 600;
    color: var(--text-muted);
    padding: 10px 10px 4px;
  }

  .nav-item {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 7px 10px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--text-muted);
    font-size: 13px;
    cursor: pointer;
    text-align: left;
  }

  .nav-item:hover {
    background: var(--bg-hover);
    color: var(--text);
  }

  .nav-item[data-active="true"] {
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }

  .settings-body {
    overflow-y: auto;
    padding: 28px 40px 48px;
  }

  .settings-page {
    max-width: 720px;
    display: flex;
    flex-direction: column;
    gap: 22px;
  }

  .page-heading h1 {
    margin: 0;
    font-size: 22px;
    font-weight: 700;
  }

  .s-group {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .s-group-title {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-muted);
    padding-left: 4px;
  }

  .s-card {
    border-radius: 12px;
    border: 1px solid var(--border);
    background: var(--bg-surface);
    overflow: hidden;
  }

  .s-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 12px 16px;
    font-size: 13px;
  }

  .s-row + .s-row,
  .s-row-col + .s-row-col {
    border-top: 1px solid var(--border);
  }

  .s-label {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .s-label span {
    font-size: 12px;
    color: var(--text-muted);
  }

  .default-callout {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 16px 18px;
    border-radius: 14px;
    border: 1px solid var(--border);
    background: var(--bg-surface);
  }

  .callout-icon {
    width: 44px;
    height: 44px;
    border-radius: 12px;
    background: var(--accent-soft);
    color: var(--accent);
    display: grid;
    place-items: center;
    flex-shrink: 0;
  }

  .callout-text {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 13px;
  }

  .callout-text span {
    font-size: 12px;
    color: var(--text-muted);
  }

  .provider-toggle {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 11px 16px;
    border: 0;
    background: transparent;
    font-size: 13px;
    cursor: pointer;
    text-align: left;
  }

  .provider-toggle:hover {
    background: var(--bg-hover);
  }

  .provider-left {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .provider-body {
    display: flex;
    gap: 8px;
    padding: 0 16px 12px 38px;
  }

  .key-input {
    flex: 1;
    height: 32px;
    padding: 0 10px;
    border-radius: 8px;
    border: 1px solid var(--border-strong);
    background: var(--bg-surface-solid);
    font-size: 12px;
  }

  .btn-row {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .pill-btn,
  .primary-btn,
  .switch-btn,
  .select-box {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 12px;
    border-radius: 8px;
    border: 1px solid var(--border-strong);
    background: var(--bg-surface-solid);
    color: var(--text);
    cursor: pointer;
    font-size: 12px;
  }

  .primary-btn,
  .pill-btn[data-on="true"],
  .switch-btn[data-on="true"] {
    border-color: var(--accent);
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }

  .tag {
    font-size: 11px;
    padding: 3px 9px;
    border-radius: 99px;
    background: var(--bg-hover);
    color: var(--text-muted);
  }

  .tag[data-ok="true"] {
    background: var(--accent-soft);
    color: var(--accent);
  }

  .ext-form {
    display: flex;
    gap: 8px;
  }

  .ext-form input {
    flex: 1;
    height: 34px;
    padding: 0 12px;
    border-radius: 8px;
    border: 1px solid var(--border-strong);
    background: var(--bg-surface);
    font-size: 13px;
  }

  .hint {
    font-size: 12px;
    color: var(--text-muted);
  }
</style>
