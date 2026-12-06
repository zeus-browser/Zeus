<script lang="ts">
  import { onMount } from "svelte";
  import * as m from "$shared/i18n/messages";
  import { zeusObserveQa as invoke } from "$shared/ipc/zeus-observe";
  import { tabs } from "$domain/tabs";
  import { preferences } from "$domain/preferences";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import SettingsRow from "$shared/ui/SettingsRow";
  import Switch from "$shared/ui/Switch";
  import Select from "$shared/ui/Select";
  import FeatureSwitch from "../FeatureSwitch.svelte";
  import WorkWebsiteData from "../WorkWebsiteData.svelte";
  import WorkResearchData from "../WorkResearchData.svelte";
  import WorkScreenshotSites from "../WorkScreenshotSites.svelte";
  import * as settings from "../../lib/settings-state.svelte";
  let profile = $derived(tabs.profile());
  let regular = $derived(!!profile && profile.kind !== "incognito");
  let nativeDiagnosticsSupported = $state(false);
  onMount(() => {
    let live = true;
    void invoke<boolean>("zeus_observe_qa_supported")
      .then((value) => {
        if (live) nativeDiagnosticsSupported = value;
      })
      .catch(() => {
        if (live) nativeDiagnosticsSupported = false;
      });
    return () => {
      live = false;
    };
  });
</script>

<FeatureSwitch feature="work" card />
{#if preferences.enabled("work") && preferences.aiEnabled()}
  <SettingsGroup title={m.settings_work_privacy()}>
    {#if regular && nativeDiagnosticsSupported}
      <SettingsRow
        settingId="work.native-diagnostics"
        title="AIページ診断の許可"
        description="ページ診断で AI へ渡す情報の範囲を選びます（パスワード・Cookie は除外）。"
      >
        <Select
          label="AIページ診断の許可"
          labelHidden
          bind:value={
            () => preferences.value("work.native-diagnostics"),
            (next) => void preferences.set("work.native-diagnostics", next)
          }
          disabled={preferences.saving()}
          options={[
            { value: "ask", label: "毎回確認（数値サマリー）" },
            { value: "always", label: "常に許可（数値サマリー）" },
            { value: "full", label: "開発者フル権限" },
          ]}
        />
      </SettingsRow>
      <SettingsRow
        settingId="work.native-control"
        title="AI によるページ操作"
        description="開発者フル権限時に AI のページ操作・計測を許可します（パスワード・Cookie は除外）。"
      >
        <Switch
          label="AI によるページ操作"
          labelHidden
          checked={preferences.value("work.native-control") === "confirm"}
          disabled={preferences.saving()}
          onchange={(on) => void preferences.set("work.native-control", on ? "confirm" : "off")}
        />
      </SettingsRow>
    {/if}
    <SettingsRow
      settingId="work.screenshots"
      title={m.settings_work_screenshots()}
      description={m.settings_work_screenshots_desc()}
      ><Switch
        label={m.settings_work_screenshots()}
        labelHidden
        checked={preferences.value("work.screenshots") !== "false"}
        disabled={preferences.saving()}
        onchange={(on) => void preferences.set("work.screenshots", String(on))}
      /></SettingsRow
    >
    {#if profile && regular}
      <WorkScreenshotSites profile={profile.id} />
      <WorkWebsiteData profile={profile.id} />
      {#if nativeDiagnosticsSupported}<WorkResearchData />{/if}
    {/if}
  </SettingsGroup>
  {#if !regular}<p class="work-note">{m.work_regular_profile()}</p>{/if}
{/if}
{#if preferences.enabled("work") && !preferences.aiEnabled()}<p class="work-note">
    {m.work_ai_off_note()}
    <button type="button" class="link" onclick={() => settings.select("features")}
      >{m.work_ai_off_action()}</button
    >
  </p>{/if}

<style>
  .link {
    padding: 0;
    border: 0;
    background: none;
    color: var(--color-text);
    font: inherit;
    font-weight: 500;
    text-decoration: underline;
    text-decoration-color: var(--color-faint);
    text-underline-offset: 2px;
    cursor: default;
  }

  .work-note {
    margin: 0 16px;
    font-size: var(--text-label);
    line-height: 1.5;
    color: var(--color-muted);
  }
</style>
