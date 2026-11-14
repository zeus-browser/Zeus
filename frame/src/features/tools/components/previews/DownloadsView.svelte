<script lang="ts">
  import type { ToolHostProps } from "$session/tool-drafts.svelte";
  import { surface as browser } from "$domain/surface";
  import { loadDownloadsList } from "$features/downloads";
  import ToolFrame from "../ToolFrame.svelte";
  import LazyView from "$shared/ui/LazyView";
  import * as m from "$shared/i18n/messages";
  let viewProps: ToolHostProps = $props();
  // Match History: the compact Downloads tool has an obvious way to become
  // the full Zeus Library page, while the panel closes behind it.
  function expand() {
    void browser.open("downloads");
    viewProps.onclose();
  }
</script>

<ToolFrame {...viewProps} caption={false} onexpand={expand}
  ><LazyView
    loader={loadDownloadsList}
    loadingLabel={m.download_loading()}
    failureLabel={m.surface_render_failed()}
    retryLabel={m.surface_retry()}
    >{#snippet children(DownloadsList)}<DownloadsList
        profile={viewProps.profile}
      />{/snippet}</LazyView
  ></ToolFrame
>
