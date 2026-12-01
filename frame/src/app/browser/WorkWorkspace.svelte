<script lang="ts">
  // Work is lazy: its Zeus-native visual layer never enters the New Tab or
  // ordinary browsing critical path, nor styles third-party page WebViews.
  import "$app/zeus/work-native.css";
  import LazyView from "$shared/ui/LazyView";
  import * as m from "$shared/i18n/messages";

  let { onopenmodelsettings }: { onopenmodelsettings?: () => void } = $props();

  const loadAgent = () => import("$app/zeus/ZeusWorkAgent.svelte");
</script>

<LazyView
  loader={loadAgent}
  loadingLabel={m.surface_loading()}
  failureLabel={m.surface_render_failed()}
  retryLabel={m.surface_retry()}
>
  {#snippet children(Agent)}
    <Agent {onopenmodelsettings} />
  {/snippet}
</LazyView>
