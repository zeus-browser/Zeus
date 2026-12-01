<script lang="ts">
  import { onMount } from "svelte";
  import { commands } from "$shared/ipc/bindings";
  import type { WorkCodexLoginStatusV1 } from "$shared/ipc/bindings";
  import ProviderMark from "$shared/ui/ProviderMark";
  import Button from "$shared/ui/Button";
  import SettingsGroup from "$shared/ui/SettingsGroup";

  let status = $state.raw<WorkCodexLoginStatusV1 | null>(null);
  let busy = $state<"status" | "start" | "cancel" | null>(null);
  let note = $state<string | null>(null);
  let alive = true;
  let pollTimer: ReturnType<typeof setInterval> | null = null;

  function stopPolling() {
    if (pollTimer !== null) {
      clearInterval(pollTimer);
      pollTimer = null;
    }
  }

  function startPolling() {
    stopPolling();
    pollTimer = setInterval(() => {
      void refresh(true);
    }, 2000);
  }

  async function refresh(silent = false) {
    if (!silent) busy = "status";
    try {
      const next = await commands.workCodexLogin("status");
      if (!alive) return;
      status = next;
      if (next.signed_in) {
        stopPolling();
        note = null;
      } else if (next.pending) {
        startPolling();
      } else {
        stopPolling();
      }
    } catch {
      if (!alive) return;
      if (!silent) note = "Codex のサインイン状態を確認できませんでした。";
    } finally {
      if (!silent && alive) busy = null;
    }
  }

  async function startLogin() {
    busy = "start";
    note = null;
    try {
      const next = await commands.workCodexLogin("start");
      if (!alive) return;
      status = next;
      if (next.signed_in) {
        stopPolling();
        return;
      }
      if (next.auth_url) {
        void commands.browserOpenUrl(next.auth_url, true).catch(() => {});
        startPolling();
        note = "ブラウザで ChatGPT の認証を完了すると自動的に接続されます。";
      } else if (!next.available) {
        note = "ローカルの Codex CLI が見つかりません。先にインストールしてください。";
      } else if (next.fault) {
        note = "サインインを開始できませんでした。時間をおいて再度お試しください。";
      }
    } catch {
      if (!alive) return;
      note = "サインインを開始できませんでした。";
    } finally {
      if (alive) busy = null;
    }
  }

  async function cancelLogin() {
    busy = "cancel";
    stopPolling();
    try {
      const next = await commands.workCodexLogin("cancel");
      if (!alive) return;
      status = next;
      note = null;
    } catch {
      if (!alive) return;
      note = "キャンセルに失敗しました。";
    } finally {
      if (alive) busy = null;
    }
  }

  function reopenAuth() {
    if (status?.auth_url) {
      void commands.browserOpenUrl(status.auth_url, true).catch(() => {});
    }
  }

  onMount(() => {
    alive = true;
    void refresh();
    return () => {
      alive = false;
      stopPolling();
    };
  });

  const detail = $derived.by(() => {
    if (!status) return "サインイン状態を確認しています…";
    if (!status.available)
      return "Codex CLI が検出されませんでした（ChatGPT サインインにはローカル Codex CLI が必要です）。";
    if (status.signed_in)
      return "サインイン済み · API キーなしで Work やページ診断のモデルとして利用できます。";
    if (status.pending) return "ChatGPT 認証ページでサインインを完了してください…";
    return "ChatGPT アカウントでサインインすると、API キーなしで Work の AI モデルを使えます。";
  });
</script>

<SettingsGroup
  title="アカウントでサインイン"
  description="API キーを用意せずに ChatGPT アカウント経由で Work モデルを接続します。"
>
  <div class="codex-row">
    <ProviderMark provider="codex" size={32} />
    <div class="copy">
      <div class="title-line">
        <h3>Codex (ChatGPT)</h3>
        {#if status?.signed_in}
          <span class="badge valid">接続済み</span>
        {:else if status?.pending}
          <span class="badge pending">認証待ち</span>
        {/if}
      </div>
      <p>{detail}</p>
      {#if note}
        <p class="note" role="status">{note}</p>
      {/if}
    </div>
    <div class="actions">
      {#if status?.pending}
        {#if status.auth_url}
          <Button size="compact" variant="secondary" onclick={reopenAuth}>認証ページを開く</Button>
        {/if}
        <Button
          size="compact"
          variant="ghost"
          pending={busy === "cancel"}
          onclick={() => void cancelLogin()}
        >
          キャンセル
        </Button>
      {:else if status?.signed_in}
        <Button
          size="compact"
          variant="secondary"
          pending={busy === "status"}
          onclick={() => void refresh()}
        >
          再確認
        </Button>
      {:else if status && !status.available}
        <Button
          size="compact"
          variant="secondary"
          onclick={() =>
            void commands
              .browserOpenUrl("https://developers.openai.com/codex/cli/", true)
              .catch(() => {})}
        >
          インストール案内
        </Button>
        <Button
          size="compact"
          variant="ghost"
          pending={busy === "status"}
          onclick={() => void refresh()}
        >
          再確認
        </Button>
      {:else}
        <Button
          size="compact"
          variant="primary"
          pending={busy === "start"}
          onclick={() => void startLogin()}
        >
          ChatGPT でサインイン
        </Button>
      {/if}
    </div>
  </div>
</SettingsGroup>

<style>
  .codex-row {
    display: flex;
    align-items: center;
    gap: 12px;
    box-sizing: border-box;
    min-height: var(--row-page);
    padding: 14px 18px 14px 14px;
  }

  .copy {
    flex: 1;
    min-width: 0;
  }

  .title-line {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  h3 {
    margin: 0;
    color: var(--color-text);
    font-size: var(--text-page-title);
    font-weight: 520;
    line-height: 19px;
    letter-spacing: -0.008em;
  }

  .badge {
    display: inline-flex;
    align-items: center;
    padding: 1px 8px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 560;
    letter-spacing: 0.01em;
  }

  .badge.valid {
    background: var(--color-fill);
    color: var(--color-text);
  }

  .badge.pending {
    background: var(--color-fill-active);
    color: var(--color-text);
  }

  p {
    margin: 3px 0 0;
    color: var(--color-muted);
    font-size: var(--text-label);
    line-height: 1.5;
  }

  .note {
    margin-top: 4px;
    color: var(--color-text);
  }

  .actions {
    display: flex;
    flex: none;
    align-items: center;
    gap: 6px;
  }
</style>
