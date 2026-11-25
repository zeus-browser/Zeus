<script lang="ts">
  // Shadcn-style owned component, using Zeus tokens rather than imported
  // registry theme. Kept separate from upstream Zephium's existing Button.
  import { ArrowRight } from "@lucide/svelte";
  import type { Snippet } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";

  let {
    children,
    variant = "glass",
    trailingIcon = false,
    disabled = false,
    class: className = "",
    ...rest
  }: HTMLButtonAttributes & {
    children: Snippet;
    variant?: "glass" | "quiet" | "active";
    trailingIcon?: boolean;
  } = $props();
</script>

<button
  type="button"
  {...rest}
  {disabled}
  class={["zeus-glass-button", className]}
  data-variant={variant}
>
  {@render children()}
  {#if trailingIcon}
    <ArrowRight size={16} strokeWidth={1.5} aria-hidden="true" />
  {/if}
</button>

<style>
  .zeus-glass-button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: var(--zeus-space-2);
    min-height: 42px;
    padding: 0 var(--zeus-space-4);
    border: 1px solid var(--zeus-preview-button-edge);
    border-radius: var(--zeus-radius-lg);
    color: var(--zeus-text-primary);
    background: color-mix(in srgb, var(--zeus-surface-glass) 78%, transparent);
    box-shadow: 0 4px 16px var(--zeus-preview-button-shadow);
    font: 400 14px/1.25 var(--zeus-font-ui);
    cursor: pointer;
    transition:
      background-color var(--zeus-motion-fast) ease,
      box-shadow var(--zeus-motion-fast) ease;
  }

  .zeus-glass-button[data-variant="quiet"] {
    border-color: transparent;
    background: transparent;
    box-shadow: none;
  }

  .zeus-glass-button[data-variant="active"] {
    border-color: var(--zeus-active-glow);
    background: var(--zeus-surface-raised);
  }

  .zeus-glass-button:focus-visible {
    outline: 2px solid var(--zeus-text-primary);
    outline-offset: 3px;
  }

  .zeus-glass-button:disabled {
    opacity: 0.55;
    cursor: not-allowed;
  }

  .zeus-glass-button:hover:not(:disabled) {
    background: var(--zeus-surface-raised);
  }

  @media (prefers-reduced-motion: reduce) {
    .zeus-glass-button {
      transition: none;
    }
  }
</style>
