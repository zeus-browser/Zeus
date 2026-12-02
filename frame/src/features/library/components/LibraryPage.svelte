<script lang="ts">
  import { getContext } from "svelte";
  import { ZEUS_UI_CONTEXT } from "$shared/lib/zeus-ui-context";
  import * as m from "$shared/i18n/messages";
  import { surface as browser } from "$domain/surface";
  import { tabs } from "$domain/tabs";
  import { loadDownloadsList } from "$features/downloads";
  import LazyView from "$shared/ui/LazyView";
  import IconButton from "$shared/ui/IconButton";
  import { ArrowLeft02Icon } from "@hugeicons/core-free-icons";
  import { Zap } from "@lucide/svelte";
  import "$styles/zeus/native-internal.css";
  let { kind }: { kind: "downloads" } = $props();
  const zeusUI = getContext<boolean>(ZEUS_UI_CONTEXT) === true;
</script>

<section class="library-shell" data-library={kind}>
  <header class="internal-toolbar">
    <IconButton
      icon={ArrowLeft02Icon}
      label={m.settings_back()}
      onclick={() => void browser.close()}
    /><span class="zeus-internal-heading"
      ><Zap size={16} strokeWidth={1.5} />{m.browser_downloads_title()}</span
    >
  </header>
  <div class="library-content">
    <header class="settings-page-heading">
      <span class="zeus-internal-kicker">ZEUS / LIBRARY</span>
      <h1>{m.browser_downloads_title()}</h1>
      {#if !zeusUI}<p>{m.browser_downloads_description()}</p>{/if}
    </header>
    {#if tabs.profile()?.id}{#key tabs.profile()?.id}<LazyView
          loader={loadDownloadsList}
          loadingLabel={m.download_loading()}
          failureLabel={m.surface_render_failed()}
          retryLabel={m.surface_retry()}
          >{#snippet children(DownloadsList)}<DownloadsList
              profile={tabs.profile()!.id}
            />{/snippet}</LazyView
        >{/key}{/if}
  </div>
</section>
