<script lang="ts">
  import { getContext } from "svelte";
  import { ZEUS_UI_CONTEXT } from "$shared/lib/zeus-ui-context";
  import * as m from "$shared/i18n/messages";
  import type { WorkModelEntry, WorkModelReasoning, WorkModelRole } from "$shared/ipc/bindings";
  import { tabs } from "$domain/tabs";
  import {
    ModelsSession,
    entryOf,
    keyedProviders,
    locked,
    pickerGroups,
    providerName,
    usable,
  } from "$domain/ai";
  import Button from "$shared/ui/Button";
  import Select from "$shared/ui/Select";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import SettingsRow from "$shared/ui/SettingsRow";
  import AiCodexRow from "../AiCodexRow.svelte";
  import AiProviderRow from "../AiProviderRow.svelte";
  import AiVoiceRow from "../AiVoiceRow.svelte";
  import AiZephiumRow from "../AiZephiumRow.svelte";
  import WorkDecisions from "../WorkDecisions.svelte";
  import LazyView from "$shared/ui/LazyView";

  const loadConnections = () => import("./ConnectionsPage.svelte");

  // Zeus does not operate Zephium's separate hosted AI account service.
  // Never relabel that service as "Zeus AI"; show the real BYOK path instead.
  const zeusUI = getContext<boolean>(ZEUS_UI_CONTEXT) === true;

  let profile = $derived(tabs.profile());
  let session = $state.raw<ModelsSession | null>(null);
  $effect(() => {
    const id = profile && profile.kind !== "incognito" ? profile.id : null;
    if (!id) return;
    const owner = new ModelsSession(id);
    session = owner;
    void owner.start();
    return () => {
      owner.dispose();
      if (session === owner) session = null;
    };
  });

  const models = $derived(session?.models ?? null);
  // The person's own server says which models it serves.
  $effect(() => {
    if (usable(models, "compatible")) void session?.listEndpoint();
  });
  const AUTO = "auto";
  let expanded = $state(false);
  const roles: {
    role: Exclude<WorkModelRole, "decision">;
    title: () => string;
    description: () => string;
  }[] = [
    { role: "lead", title: m.ai_role_lead, description: m.ai_role_lead_desc },
    { role: "page", title: m.ai_role_page, description: m.ai_role_page_byok_desc },
    { role: "light", title: m.ai_role_light, description: m.ai_role_light_desc },
  ];
  const anyUsable = $derived(
    !!models &&
      ((!zeusUI && usable(models, "cloud")) ||
        usable(models, "codex") ||
        keyedProviders.some((provider) => usable(models, provider))),
  );

  function label(entry: WorkModelEntry) {
    const provider = entry.model.provider;
    const note = [
      entry.supports.vision ? m.ai_capability_vision() : null,
      entry.supports.native_search ? m.ai_capability_search() : null,
      entry.recommended && entry.roles.includes("light") ? m.ai_capability_fast() : null,
    ]
      .filter(Boolean)
      .join(" · ");
    const name =
      provider === "anthropic" || provider === "deep_seek" || provider === "cloud"
        ? entry.display_name
        : `${entry.display_name} · ${providerName(provider)}`;
    return note ? `${name} · ${note}` : name;
  }

  const effortLabels: Record<WorkModelReasoning, string> = {
    low: "低 (Low)",
    medium: "中 (Medium)",
    high: "高 (High)",
    xhigh: "超高 (XHigh)",
    max: "最大 (Max)",
  };
  const leadEffortLevels = $derived.by(() => {
    const leadId = models?.effective.lead;
    if (!leadId || !models) return [] as WorkModelReasoning[];
    return models.efforts.find((entry) => entry.id === leadId)?.levels ?? [];
  });
  const effortOptions = $derived([
    { value: AUTO, label: "自動（モデル既定）" },
    ...leadEffortLevels.map((level) => ({ value: level, label: effortLabels[level] })),
  ]);

  function options(role: Exclude<WorkModelRole, "decision">) {
    const effective = entryOf(models, models?.effective[role]);
    const automatic = {
      value: AUTO,
      label: effective ? m.ai_role_auto({ model: effective.display_name }) : m.ai_role_auto_none(),
    };
    const offered = pickerGroups(models, role, [
      ...(session?.endpoint ?? []),
      ...(expanded ? (session?.more ?? []) : []),
    ])
      .ready.filter((group) => !zeusUI || group.provider !== "cloud")
      .flatMap((group) => group.entries);
    return [
      automatic,
      ...offered.map((entry) =>
        locked(models, entry.id)
          ? { value: entry.id, label: m.ai_model_locked({ model: label(entry) }), disabled: true }
          : { value: entry.id, label: label(entry) },
      ),
    ];
  }
</script>

{#if !profile || profile.kind === "incognito"}<p class="ai-note">{m.work_regular_profile()}</p>
{:else if session?.unavailable && !models}<p class="ai-note" role="alert">{m.ai_unavailable()}</p>
{:else}
  {#if !anyUsable}<p class="ai-note">{zeusUI ? m.ai_keys_note() : m.ai_byok_start()}</p>{/if}

  {#if zeusUI}<AiCodexRow />{:else}<AiZephiumRow />{/if}

  <SettingsGroup title={m.ai_keys_group()} description={m.ai_keys_note()}>
    {#if session}{#each keyedProviders as provider (provider)}<AiProviderRow
          {session}
          {provider}
        />{/each}{/if}
  </SettingsGroup>

  <SettingsGroup
    title={m.ai_roles_group()}
    description={anyUsable ? m.ai_roles_note() : zeusUI ? m.ai_keys_note() : m.ai_roles_none()}
  >
    {#each roles as row (row.role)}
      <SettingsRow title={row.title()} description={row.description()}
        >{#key session?.fault?.action === `choose:${row.role}` ? session.fault : null}<Select
            label={row.title()}
            labelHidden
            options={options(row.role)}
            value={models?.chosen[row.role] ?? AUTO}
            disabled={!anyUsable || !!session?.busy}
            onchange={(value) => void session?.choose(row.role, value === AUTO ? null : value)}
          />{/key}</SettingsRow
      >
      {#if session?.fault?.action === `choose:${row.role}`}<p class="ai-note" role="alert">
          {m.work_model_failed()}
        </p>{/if}
    {/each}
    {#if leadEffortLevels.length > 0}
      <SettingsRow
        title="推論エフォート"
        description="リードモデル（例: gpt-6.2-sol）の思考の深さと応答速度のバランスを選びます。"
      >
        <Select
          label="推論エフォート"
          labelHidden
          options={effortOptions}
          value={models?.effort ?? AUTO}
          disabled={!anyUsable || !!session?.busy}
          onchange={(value) =>
            void session?.setEffort(value === AUTO ? null : (value as WorkModelReasoning))}
        />
      </SettingsRow>
    {/if}
    <div class="more">
      <Button
        size="compact"
        pending={session?.listingMore}
        onclick={() => {
          expanded = true;
          void session?.listMore(keyedProviders.filter((provider) => usable(models, provider)));
        }}>{m.ai_more_models()}</Button
      >
    </div>
    {#if session?.fault?.action === "more"}<p class="ai-note" role="alert">
        {m.ai_more_failed()}
      </p>{/if}
  </SettingsGroup>
  <AiVoiceRow />
  <WorkDecisions profile={profile.id} />
  {#if zeusUI}
    <LazyView
      loader={loadConnections}
      loadingLabel={m.surface_loading()}
      failureLabel={m.surface_render_failed()}
      retryLabel={m.surface_retry()}
    >
      {#snippet children(Connections)}
        <Connections />
      {/snippet}
    </LazyView>
  {/if}
{/if}

<style>
  .ai-note {
    margin: 0 16px;
    font-size: var(--text-label);
    line-height: 1.5;
    color: var(--color-muted);
  }

  .more {
    padding: 12px 14px;
  }
</style>
