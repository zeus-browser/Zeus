<script lang="ts">
  import { tabs } from "$domain/tabs";
  import { preferences } from "$domain/preferences";
  import { commands, type SavedLoginView } from "$shared/ipc/bindings";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import SettingsRow from "$shared/ui/SettingsRow";
  import Switch from "$shared/ui/Switch";

  let profile = $derived(tabs.profile());
  let regularProfileId = $derived(profile && profile.kind !== "incognito" ? profile.id : null);

  let email = $state("");
  let phone = $state("");
  let contactSaving = $state(false);
  let contactNotice = $state<string | null>(null);

  let logins = $state<SavedLoginView[]>([]);
  let loginSearch = $state("");
  let newOrigin = $state("");
  let newUsername = $state("");
  let newPassword = $state("");
  let loginBusy = $state(false);
  let loginNotice = $state<string | null>(null);

  let filteredLogins = $derived.by(() => {
    const q = loginSearch.trim().toLowerCase();
    if (!q) return logins;
    return logins.filter(
      (item) => item.origin.toLowerCase().includes(q) || item.username.toLowerCase().includes(q),
    );
  });

  async function refreshAll(profileId: string) {
    const [contactRes, loginsRes] = await Promise.all([
      commands.zeusAutofillGetContact(profileId),
      commands.zeusAutofillListLogins(profileId),
    ]);
    if (contactRes.status === "ok" && contactRes.data) {
      email = contactRes.data.email;
      phone = contactRes.data.phone;
    } else if (contactRes.status === "ok") {
      email = "";
      phone = "";
    }
    if (loginsRes.status === "ok") {
      logins = loginsRes.data;
    }
  }

  $effect(() => {
    const id = regularProfileId;
    if (!id) {
      email = "";
      phone = "";
      logins = [];
      return;
    }
    void refreshAll(id);
  });

  async function saveContact(event: SubmitEvent) {
    event.preventDefault();
    if (!regularProfileId || contactSaving) return;
    contactSaving = true;
    contactNotice = null;
    try {
      const res = await commands.zeusAutofillSaveContact(
        regularProfileId,
        email.trim(),
        phone.trim(),
      );
      if (res.status === "ok") {
        email = res.data.email;
        phone = res.data.phone;
        contactNotice = "OS 保護領域に保存しました。";
      } else {
        contactNotice = `保存できませんでした（${res.error}）`;
      }
    } finally {
      contactSaving = false;
    }
  }

  async function clearContact() {
    if (!regularProfileId || contactSaving) return;
    contactSaving = true;
    contactNotice = null;
    try {
      const res = await commands.zeusAutofillClearContact(regularProfileId);
      if (res.status === "ok") {
        email = "";
        phone = "";
        contactNotice = "固定メールアドレス・電話番号を削除しました。";
      } else {
        contactNotice = `削除できませんでした（${res.error}）`;
      }
    } finally {
      contactSaving = false;
    }
  }

  async function addLogin(event: SubmitEvent) {
    event.preventDefault();
    if (!regularProfileId || loginBusy) return;
    const origin = newOrigin.trim();
    const username = newUsername.trim();
    const password = newPassword;
    if (!origin || !username || !password) {
      loginNotice = "サイト URL・ユーザー名・パスワードをすべて入力してください。";
      return;
    }
    loginBusy = true;
    loginNotice = null;
    try {
      const res = await commands.zeusAutofillSaveLogin(
        regularProfileId,
        origin,
        username,
        password,
      );
      if (res.status === "ok") {
        newOrigin = "";
        newUsername = "";
        newPassword = "";
        loginNotice = `${res.data.origin} のログイン情報を保存しました。`;
        await refreshAll(regularProfileId);
      } else {
        loginNotice = `保存できませんでした（https:// から始まるサイト URL を入力してください）`;
      }
    } finally {
      loginBusy = false;
    }
  }

  async function deleteLogin(entryId: string) {
    if (!regularProfileId || loginBusy) return;
    loginBusy = true;
    loginNotice = null;
    try {
      const res = await commands.zeusAutofillDeleteLogin(regularProfileId, entryId);
      if (res.status === "ok") {
        logins = logins.filter((entry) => entry.id !== entryId);
      }
    } finally {
      loginBusy = false;
    }
  }

  async function clearAllLogins() {
    if (!regularProfileId || loginBusy || logins.length === 0) return;
    loginBusy = true;
    loginNotice = null;
    try {
      const res = await commands.zeusAutofillClearLogins(regularProfileId);
      if (res.status === "ok") {
        logins = [];
        loginNotice = `${res.data} 件のログイン情報を削除しました。`;
      }
    } finally {
      loginBusy = false;
    }
  }
</script>

{#if regularProfileId}
  <SettingsGroup title="固定メールアドレス・電話番号（クイック入力）">
    <SettingsRow
      settingId="autofill.contact-enabled"
      title="固定メール・電話番号の入力候補を使う"
      description="OS 保護ストレージに暗号化保存し、ログイン画面の可視入力欄で 1 クリック入力できます（AI・ログには非公開）"
    >
      <Switch
        label="固定メール・電話番号の入力候補を使う"
        labelHidden
        checked={preferences.value("autofill.contact-enabled") !== "false"}
        disabled={preferences.saving()}
        onchange={(on) => void preferences.set("autofill.contact-enabled", String(on))}
      />
    </SettingsRow>
    <SettingsRow
      settingId="autofill.contact-auto-on-focus"
      title="フォーカス時に自動入力する"
      description="可視のメール／電話番号欄にフォーカスした瞬間に自動入力します（隠し入力欄・非表示欄は除外）"
    >
      <Switch
        label="フォーカス時に自動入力する"
        labelHidden
        checked={preferences.value("autofill.contact-auto-on-focus") === "true"}
        disabled={preferences.saving()}
        onchange={(on) => void preferences.set("autofill.contact-auto-on-focus", String(on))}
      />
    </SettingsRow>
    <form class="autofill-form" onsubmit={(event) => void saveContact(event)}>
      <div class="autofill-fields">
        <label class="autofill-field">
          <span>固定メールアドレス</span>
          <input
            type="email"
            bind:value={email}
            placeholder="name@example.com"
            maxlength="254"
            autocomplete="off"
          />
        </label>
        <label class="autofill-field">
          <span>固定電話番号</span>
          <input
            type="tel"
            bind:value={phone}
            placeholder="090-0000-0000"
            maxlength="32"
            autocomplete="off"
          />
        </label>
      </div>
      <div class="autofill-actions">
        <button type="submit" class="autofill-btn primary" disabled={contactSaving}>
          {contactSaving ? "保存中…" : "保存"}
        </button>
        {#if email || phone}
          <button
            type="button"
            class="autofill-btn"
            disabled={contactSaving}
            onclick={() => void clearContact()}
          >
            削除
          </button>
        {/if}
        {#if contactNotice}
          <span class="autofill-notice">{contactNotice}</span>
        {/if}
      </div>
    </form>
  </SettingsGroup>

  <SettingsGroup title="保存済みログイン情報（パスワード管理）">
    <SettingsRow
      settingId="autofill.passwords-enabled"
      title="サイトごとのログイン情報を保存・自動入力"
      description="完全一致するサイト（オリジン）のみ入力候補を表示します。パスワードは Windows 資格情報マネージャーで保護されます"
    >
      <Switch
        label="サイトごとのログイン情報を保存・自動入力"
        labelHidden
        checked={preferences.value("autofill.passwords-enabled") !== "false"}
        disabled={preferences.saving()}
        onchange={(on) => void preferences.set("autofill.passwords-enabled", String(on))}
      />
    </SettingsRow>

    <form class="autofill-form" onsubmit={(event) => void addLogin(event)}>
      <div class="autofill-fields three">
        <label class="autofill-field">
          <span>サイト URL</span>
          <input
            type="url"
            bind:value={newOrigin}
            placeholder="https://example.com"
            autocomplete="off"
          />
        </label>
        <label class="autofill-field">
          <span>メールアドレス / ユーザー名</span>
          <input
            type="text"
            bind:value={newUsername}
            placeholder="user@example.com"
            autocomplete="off"
          />
        </label>
        <label class="autofill-field">
          <span>パスワード</span>
          <input
            type="password"
            bind:value={newPassword}
            placeholder="••••••••"
            autocomplete="new-password"
          />
        </label>
      </div>
      <div class="autofill-actions">
        <button type="submit" class="autofill-btn primary" disabled={loginBusy}>
          ログインを追加
        </button>
        {#if logins.length > 0}
          <button
            type="button"
            class="autofill-btn danger"
            disabled={loginBusy}
            onclick={() => void clearAllLogins()}
          >
            すべて削除（{logins.length} 件）
          </button>
        {/if}
        {#if loginNotice}
          <span class="autofill-notice">{loginNotice}</span>
        {/if}
      </div>
    </form>

    {#if logins.length > 0}
      <div class="autofill-list-wrap">
        <input
          type="search"
          class="autofill-search"
          bind:value={loginSearch}
          placeholder="保存済みサイト・ユーザー名で絞り込み…"
        />
        <div class="autofill-list">
          {#each filteredLogins as item (item.id)}
            <div class="autofill-item">
              <div class="autofill-item-meta">
                <strong>{item.origin}</strong>
                <span>{item.username}</span>
              </div>
              <button
                type="button"
                class="autofill-btn"
                disabled={loginBusy}
                onclick={() => void deleteLogin(item.id)}
              >
                削除
              </button>
            </div>
          {/each}
        </div>
      </div>
    {/if}
  </SettingsGroup>
{/if}

<style>
  .autofill-form {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px 16px 14px;
    border-top: 1px solid var(--color-border);
  }

  .autofill-fields {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }

  .autofill-fields.three {
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }

  .autofill-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .autofill-field span {
    font-size: 11.5px;
    color: var(--color-muted);
  }

  .autofill-field input,
  .autofill-search {
    width: 100%;
    box-sizing: border-box;
    padding: 7px 10px;
    border: 1px solid var(--color-border);
    border-radius: 8px;
    background: var(--color-surface);
    color: var(--color-text);
    font: inherit;
    font-size: 12.5px;
  }

  .autofill-actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }

  .autofill-btn {
    padding: 6px 12px;
    border: 1px solid var(--color-border);
    border-radius: 8px;
    background: transparent;
    color: var(--color-text);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }

  .autofill-btn.primary {
    border-color: color-mix(in srgb, var(--zeus-native-glow, #8fa9bd) 55%, var(--color-border));
    background: color-mix(in srgb, var(--zeus-native-glow, #8fa9bd) 18%, transparent);
    font-weight: 560;
  }

  .autofill-btn.danger {
    color: var(--color-danger);
  }

  .autofill-btn:disabled {
    opacity: 0.45;
    cursor: default;
  }

  .autofill-notice {
    font-size: 12px;
    color: var(--color-muted);
  }

  .autofill-list-wrap {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 0 16px 14px;
  }

  .autofill-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .autofill-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 8px 10px;
    border: 1px solid var(--color-border);
    border-radius: 8px;
  }

  .autofill-item-meta {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .autofill-item-meta strong {
    font-size: 12.5px;
    font-weight: 560;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .autofill-item-meta span {
    font-size: 11.5px;
    color: var(--color-muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  @media (width <= 720px) {
    .autofill-fields,
    .autofill-fields.three {
      grid-template-columns: 1fr;
    }
  }
</style>
