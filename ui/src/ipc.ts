import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type DownloadState = "in_progress" | "completed" | "cancelled" | "failed";
export type WorkMode = "closed" | "fullscreen" | "side_panel";
export type PermissionTier = "ask" | "always" | "full";

export interface ExtensionInfo {
  id: string;
  name: string;
  version: string;
  description: string;
  manifest_version: number;
  permissions: string[];
  enabled: boolean;
  path: string;
}

export interface AgentStatus {
  permission_tier: PermissionTier;
  mcp_url: string;
  mcp_token: string;
  stopped: boolean;
  active_run_id: string;
}

export interface TabInfo {
  id: string;
  title: string;
  url: string | null;
  loading: boolean;
  can_go_back: boolean;
  can_go_forward: boolean;
  favicon_url: string | null;
  audible?: boolean;
  muted?: boolean;
  kind?: string;
}

export interface ProviderStatus {
  id: string;
  label: string;
  configured: boolean;
  auth_kind: string;
  models: string[];
}

export interface AiProvidersResponse {
  providers: ProviderStatus[];
  active_provider: string;
  active_model: string;
}

export interface ChatMessage {
  role: "user" | "assistant";
  content: string;
}

export interface ChatReply {
  provider: string;
  model: string;
  content: string;
}

export interface DownloadItem {
  id: string;
  filename: string;
  url: string;
  save_path: string;
  received_bytes: number;
  total_bytes: number | null;
  state: DownloadState;
  started_at: number;
}

export interface HistoryEntry {
  id: number;
  url: string;
  title: string;
  visited_at: number;
  visit_count: number;
}

export interface BookmarkEntry {
  id: number;
  url: string;
  title: string;
  created_at: number;
}

export interface OmniboxSuggestion {
  kind: "url" | "search" | "history" | "bookmark" | "tab" | string;
  title: string;
  url: string;
  tab_id: string | null;
}

export interface BrowserSnapshot {
  tabs: TabInfo[];
  active_tab_id: string;
  page_view: string | null;
  work_mode: WorkMode;
  downloads: DownloadItem[];
  theme: string;
  fullscreen: boolean;
  blocker_enabled: boolean;
  blocked_count: number;
}

export interface UpdateInfo {
  version: string;
  notes: string | null;
  pub_date: string | null;
}

export interface OverlayState {
  visible: boolean;
  kind: string;
  query: string;
}

export const ipc = {
  getSnapshot: () => invoke<BrowserSnapshot>("get_snapshot"),
  tabCreate: (url: string | null, activate = true) =>
    invoke<TabInfo>("tab_create", { url, activate }),
  tabSelect: (tabId: string) => invoke<void>("tab_select", { tabId }),
  tabClose: (tabId: string) => invoke<void>("tab_close", { tabId }),
  tabReopenClosed: () => invoke<TabInfo | null>("tab_reopen_closed"),
  tabNavigate: (tabId: string, input: string) =>
    invoke<void>("tab_navigate", { tabId, input }),
  tabBack: (tabId: string) => invoke<void>("tab_back", { tabId }),
  tabForward: (tabId: string) => invoke<void>("tab_forward", { tabId }),
  tabReload: (tabId: string) => invoke<void>("tab_reload", { tabId }),
  tabOpenDevtools: (tabId: string) => invoke<void>("tab_open_devtools", { tabId }),
  tabToggleMute: (tabId: string) => invoke<boolean>("tab_toggle_mute", { tabId }),
  tabSetZoom: (tabId: string, factor: number) => invoke<void>("tab_set_zoom", { tabId, factor }),
  privateWindowOpen: () => invoke<void>("private_window_open"),
  defaultBrowserStatus: () => invoke<boolean>("default_browser_status"),
  defaultBrowserRequest: () => invoke<boolean>("default_browser_request"),
  aiProvidersStatus: () => invoke<AiProvidersResponse>("ai_providers_status"),
  aiSetKey: (provider: string, key: string) => invoke<void>("ai_set_key", { provider, key }),
  aiSetModel: (provider: string, model: string) =>
    invoke<void>("ai_set_model", { provider, model }),
  aiChat: (messages: ChatMessage[]) => invoke<ChatReply>("ai_chat", { messages }),
  blockerSetHostDisabled: (host: string, disabled: boolean) =>
    invoke<void>("blocker_set_host_disabled", { host, disabled }),
  blockerIsHostDisabled: (host: string) => invoke<boolean>("blocker_is_host_disabled", { host }),
  settingGet: (key: string) => invoke<string | null>("setting_get", { key }),
  setPageView: (view: string | null) => invoke<void>("set_page_view", { view }),
  setWorkPanel: (open: boolean) => invoke<void>("set_work_panel", { open }),
  overlayOpen: (
    kind: string,
    x: number,
    y: number,
    width: number,
    height: number,
    query: string | null = null,
  ) => invoke<void>("overlay_open", { kind, x, y, width, height, query }),
  overlayClose: () => invoke<void>("overlay_close"),
  overlayResizeHeight: (height: number) => invoke<void>("overlay_resize_height", { height }),
  omniboxSuggest: (query: string) =>
    invoke<OmniboxSuggestion[]>("omnibox_suggest", { query }),
  downloadsList: () => invoke<DownloadItem[]>("downloads_list"),
  downloadOpen: (id: string) => invoke<void>("download_open", { id }),
  downloadShowInFolder: (id: string) =>
    invoke<void>("download_show_in_folder", { id }),
  downloadCancel: (id: string) => invoke<void>("download_cancel", { id }),
  downloadClearFinished: () => invoke<void>("download_clear_finished"),
  historyList: (query: string | null = null, limit = 100) =>
    invoke<HistoryEntry[]>("history_list", { query, limit }),
  historyClear: () => invoke<void>("history_clear"),
  bookmarksList: () => invoke<BookmarkEntry[]>("bookmarks_list"),
  bookmarkToggle: (url: string, title: string) =>
    invoke<boolean>("bookmark_toggle", { url, title }),
  settingSet: (key: string, value: string) =>
    invoke<void>("setting_set", { key, value }),
  blockerSetEnabled: (enabled: boolean) =>
    invoke<void>("blocker_set_enabled", { enabled }),
  extensionsList: () => invoke<ExtensionInfo[]>("extensions_list"),
  extensionInstall: (path: string) =>
    invoke<ExtensionInfo>("extension_install", { path }),
  extensionSetEnabled: (id: string, enabled: boolean) =>
    invoke<ExtensionInfo>("extension_set_enabled", { id, enabled }),
  extensionRemove: (id: string) => invoke<void>("extension_remove", { id }),
  agentStatus: () => invoke<AgentStatus>("agent_status"),
  agentSetPermission: (tier: PermissionTier) =>
    invoke<void>("agent_set_permission", { tier }),
  agentStop: () => invoke<void>("agent_stop"),
  agentCallTool: (name: string, argumentsObj: Record<string, unknown> = {}) =>
    invoke<unknown>("agent_call_tool", { name, arguments: argumentsObj }),
  windowMinimize: () => invoke<void>("window_minimize"),
  windowToggleMaximize: () => invoke<void>("window_toggle_maximize"),
  windowClose: () => invoke<void>("window_close"),
  updaterCheck: () => invoke<UpdateInfo | null>("updater_check"),
  updaterInstall: () => invoke<void>("updater_install"),
};

export const events = {
  onStateChanged: (cb: (snap: BrowserSnapshot) => void): Promise<UnlistenFn> =>
    listen<BrowserSnapshot>("zeus://state-changed", (e) => cb(e.payload)),
  onDownloadsChanged: (cb: (items: DownloadItem[]) => void): Promise<UnlistenFn> =>
    listen<DownloadItem[]>("zeus://downloads-changed", (e) => cb(e.payload)),
  onOverlayChanged: (cb: (state: OverlayState) => void): Promise<UnlistenFn> =>
    listen<OverlayState>("zeus://overlay-changed", (e) => cb(e.payload)),
};

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB"];
  let value = bytes / 1024;
  let i = 0;
  while (value >= 1024 && i < units.length - 1) {
    value /= 1024;
    i++;
  }
  return `${value.toFixed(value >= 100 ? 0 : 1)} ${units[i]}`;
}
