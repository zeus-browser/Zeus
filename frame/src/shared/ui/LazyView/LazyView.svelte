<script module lang="ts">
  const resolved = new WeakMap<() => Promise<{ default: unknown }>, unknown>();
</script>

<script lang="ts" generics="P extends Record<string, unknown>">
  import { untrack } from "svelte";
  import type { Component, Snippet } from "svelte";
  import RenderBoundary from "../RenderBoundary";
  let {
    loader,
    children,
    loadingLabel,
    failureLabel,
    retryLabel,
  }: {
    loader: () => Promise<{ default: Component<P> }>;
    children: Snippet<[Component<P>]>;
    loadingLabel: string;
    failureLabel: string;
    retryLabel: string;
  } = $props();
  // Keep resolved modules across remounts while leaving first load lazy.
  let component = $state.raw<Component<P> | null>(
    untrack(() => (resolved.get(loader) as Component<P> | undefined) ?? null),
  );
  let failed = $state(false);
  let attempt = $state(0);
  let showLoading = $state(false);
  $effect(() => {
    const load = loader;
    void attempt;
    let current = true;
    const cached = resolved.get(load) as Component<P> | undefined;
    component = cached ?? null;
    failed = false;
    showLoading = false;
    if (cached) return;
    const loadingTimer = setTimeout(() => {
      if (current && !component && !failed) showLoading = true;
    }, 180);
    void Promise.resolve()
      .then(() => (current ? load() : null))
      .then(
        (module) => {
          if (!module) return;
          resolved.set(load, module.default);
          if (current) component = module.default;
        },
        () => {
          if (current) failed = true;
        },
      );
    return () => {
      current = false;
      clearTimeout(loadingTimer);
    };
  });
</script>

{#if failed}
  <div class="load-state" role="alert">
    <p>{failureLabel}</p>
    <button type="button" onclick={() => attempt++}>{retryLabel}</button>
  </div>
{:else if component}
  <RenderBoundary title={failureLabel} {retryLabel}>
    {@render children(component)}
  </RenderBoundary>
{:else if showLoading}
  <div class="load-state" role="status">{loadingLabel}</div>
{/if}

<style>
  .load-state {
    display: grid;
    justify-items: start;
    gap: 12px;
    padding: 16px;
    color: var(--color-text);
  }

  p {
    margin: 0;
  }

  button {
    border: 1px solid var(--color-border);
    border-radius: var(--radius-row);
    padding: 6px 12px;
    background: var(--color-fill);
    color: var(--color-text);
    font: inherit;
  }

  button:focus-visible {
    outline: 2px solid var(--color-accent);
    outline-offset: 2px;
  }
</style>
