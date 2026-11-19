<script lang="ts">
  import { setContext } from "svelte";
  import { ZEUS_UI_CONTEXT } from "$shared/lib/zeus-ui-context";
  import AiPage from "../components/sections/AiPage.svelte";

  // Mirror the real Zeus Shell while preserving the upstream test's context.
  setContext(ZEUS_UI_CONTEXT, true);
</script>

<AiPage />
