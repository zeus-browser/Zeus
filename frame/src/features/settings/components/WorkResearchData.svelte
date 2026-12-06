<script lang="ts">
  import { onMount } from "svelte";
  import { zeusObserveQa } from "$shared/ipc/zeus-observe";
  import Button from "$shared/ui/Button";
  import SettingsRow from "$shared/ui/SettingsRow";

  interface StorageStats {
    supported: boolean;
    total_bytes: number;
    max_db_bytes: number;
  }

  let stats = $state<StorageStats>();
  let confirming = $state(false);
  let pending = $state(false);
  let result = $state<"cleared" | "clear-failed">();
  let statsFailed = $state(false);

  function formatBytes(bytes: number) {
    for (const [unit, size] of [
      ["GB", 1024 ** 3],
      ["MB", 1024 ** 2],
      ["KB", 1024],
    ] as const) {
      if (bytes >= size) return `${Number((bytes / size).toFixed(1))} ${unit}`;
    }
    return `${bytes} B`;
  }

  async function refreshStats() {
    try {
      stats = await zeusObserveQa<StorageStats>("zeus_research_db_stats");
      statsFailed = !stats.supported;
    } catch {
      stats = undefined;
      statsFailed = true;
    }
  }

  onMount(() => void refreshStats());

  async function clear() {
    if (pending) return;
    pending = true;
    result = undefined;
    try {
      const reply = await zeusObserveQa<{ ok: boolean }>("zeus_research_db_clear");
      if (!reply.ok) throw new Error("Research database clear failed");
      confirming = false;
      result = "cleared";
    } catch {
      result = "clear-failed";
    } finally {
      await refreshStats();
      pending = false;
    }
  }
</script>

<div data-setting="work.research-data">
  <SettingsRow
    title="ワークの調査データ"
    description={confirming
      ? "すべてのプロフィールの調査データを消去します。ピン留めしたデータも消去されます。"
      : stats?.supported
        ? `観測ログ・スクリーンショット・解析データを保存します（使用量: ${formatBytes(stats.total_bytes)} / 上限 ${formatBytes(stats.max_db_bytes)}・自動ローテーション）。`
        : "観測ログ・スクリーンショット・解析データを保存します。"}
  >
    <div class="actions">
      {#if confirming}
        <Button
          size="compact"
          variant="ghost"
          disabled={pending}
          onclick={() => (confirming = false)}>キャンセル</Button
        >
        <Button size="compact" variant="danger" {pending} onclick={() => void clear()}
          >すべて消去</Button
        >
      {:else}
        <Button
          disabled={!stats?.supported || pending}
          onclick={() => {
            result = undefined;
            confirming = true;
          }}>消去...</Button
        >
      {/if}
    </div>
  </SettingsRow>
  {#if result === "clear-failed"}
    <p class="result error" role="alert">調査データを消去できませんでした。</p>
  {:else if result === "cleared"}
    <p class="result" role="status">調査データを消去しました。</p>
  {/if}
  {#if statsFailed}
    <p class="result error" role="alert">調査データの使用量を取得できませんでした。</p>
  {/if}
</div>

<style>
  .actions {
    display: flex;
    gap: 8px;
  }

  .result {
    margin: 12px 18px;
    color: var(--color-muted);
    font-size: var(--text-body);
  }

  .error {
    color: var(--color-danger);
  }
</style>
