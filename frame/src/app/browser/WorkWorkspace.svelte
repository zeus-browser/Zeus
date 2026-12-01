<script lang="ts">
  // WorkWorkspace itself is already lazy-loaded by Shell.svelte; mounting
  // ZeusWorkAgent directly avoids a second async hop when toggling Work on a live page.
  import ZeusWorkAgent from "$app/zeus/ZeusWorkAgent.svelte";

  let { onopenmodelsettings }: { onopenmodelsettings?: () => void } = $props();
</script>

<ZeusWorkAgent {onopenmodelsettings} />
