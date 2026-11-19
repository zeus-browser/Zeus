<script lang="ts">
  import { setContext } from "svelte";
  import { ZEUS_UI_CONTEXT } from "$shared/lib/zeus-ui-context";
  import { PROFILE } from "$shared/testing/work-models";
  import ModelPicker from "../components/bar/ModelPicker.svelte";

  setContext(ZEUS_UI_CONTEXT, true);
</script>

<ModelPicker profile={PROFILE} />
