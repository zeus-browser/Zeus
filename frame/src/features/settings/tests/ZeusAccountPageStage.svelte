<script lang="ts">
  import { setContext } from "svelte";
  import { ZEUS_UI_CONTEXT } from "$shared/lib/zeus-ui-context";
  import AccountPage from "../components/sections/AccountPage.svelte";

  setContext(ZEUS_UI_CONTEXT, true);
</script>

<AccountPage />
