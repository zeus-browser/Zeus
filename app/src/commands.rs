use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;
use tauri::{PhysicalPosition, PhysicalSize};
use zeus_core::navigation::{classify_with_engine, search_url, suggest_with_engine};
use zeus_webext::ExtensionInfo;

use super::*;
use crate::agent::AgentState;
use serde_json::Value;
use tauri::State;
use zeus_agent_core::PermissionTier;

#[tauri::command]
pub fn agent_status(state: State<'_, Arc<AgentState>>) -> Value {
    state.status()
}

#[tauri::command]
pub fn agent_set_permission(
    app: AppHandle,
    state: State<'_, Arc<AgentState>>,
    tier: PermissionTier,
) -> R {
    state.set_permission(app, tier)
}

#[tauri::command]
pub fn agent_stop(app: AppHandle, state: State<'_, Arc<AgentState>>) -> R {
    state.stop_all(app)?;
    Ok(())
}

#[tauri::command]
pub async fn agent_call_tool(
    app: AppHandle,
    state: State<'_, Arc<AgentState>>,
    name: String,
    arguments: Value,
) -> R<Value> {
    agent::execute_tool(app, state.inner().clone(), name, arguments).await
}
#[tauri::command]
pub async fn extensions_list(app: AppHandle) -> R<Vec<ExtensionInfo>> {
    dispatch(app, |b| Ok(b.webext.list())).await
}

#[tauri::command]
pub async fn extension_install(app: AppHandle, path: String) -> R<ExtensionInfo> {
    dispatch(app, move |b| {
        let path = Path::new(&path);
        let info = if path.is_dir() {
            b.webext.install_unpacked(path)
        } else {
            b.webext.install_crx_or_zip(path)
        }
        .map_err(err)?;
        b.sync_extensions()?;
        Ok(info)
    })
    .await
}

#[tauri::command]
pub async fn extension_set_enabled(app: AppHandle, id: String, enabled: bool) -> R<ExtensionInfo> {
    dispatch(app, move |b| {
        let info = b.webext.set_enabled(&id, enabled).map_err(err)?;
        b.sync_extensions()?;
        Ok(info)
    })
    .await
}

#[tauri::command]
pub async fn extension_remove(app: AppHandle, id: String) -> R {
    dispatch(app, move |b| {
        b.webext.remove(&id).map_err(err)?;
        b.sync_extensions()
    })
    .await
}

#[tauri::command]
pub async fn get_snapshot(app: AppHandle) -> R<BrowserSnapshot> {
    dispatch(app, |b| {
        b.refresh_blocker();
        Ok(b.state.clone())
    })
    .await
}
#[tauri::command]
pub async fn blocker_set_enabled(app: AppHandle, enabled: bool) -> R {
    dispatch(app, move |b| {
        b.blocker.set_enabled(enabled);
        b.changed()
    })
    .await
}
#[tauri::command]
pub async fn tab_create(app: AppHandle, url: Option<String>, activate: bool) -> R<TabInfo> {
    dispatch(app, move |b| {
        let engine = b.search_engine.clone();
        b.create(
            url.filter(|s| !s.trim().is_empty())
                .map(|s| classify_with_engine(&s, &engine).url),
            activate,
        )
    })
    .await
}
#[tauri::command]
pub async fn tab_select(app: AppHandle, tab_id: String) -> R {
    dispatch(app, move |b| b.select(tab_id)).await
}
#[tauri::command]
pub async fn tab_close(app: AppHandle, tab_id: String) -> R {
    dispatch(app, move |b| {
        let i = b.index(&tab_id)?;
        if let Some(url) = b.state.tabs[i].url.clone() {
            b.closed_tabs.push(url);
            if b.closed_tabs.len() > 30 {
                b.closed_tabs.remove(0);
            }
            b.engine.close(&tab_id)?;
        }
        b.state.tabs.remove(i);
        if b.state.tabs.is_empty() {
            b.state.tabs.push(tab(None));
        }
        if b.state.active_tab_id == tab_id {
            let next = i.min(b.state.tabs.len() - 1);
            b.select(b.state.tabs[next].id.clone())
        } else {
            b.changed()
        }
    })
    .await
}
#[tauri::command]
pub async fn tab_reopen_closed(app: AppHandle) -> R<Option<TabInfo>> {
    dispatch(app, |b| {
        let Some(url) = b.closed_tabs.pop() else {
            return Ok(None);
        };
        Ok(Some(b.create(Some(url), true)?))
    })
    .await
}
#[tauri::command]
pub async fn tab_navigate(app: AppHandle, tab_id: String, input: String) -> R {
    dispatch(app, move |b| {
        b.close_popup();
        let index = b.index(&tab_id)?;
        let url = classify_with_engine(&input, &b.search_engine).url;
        if b.state.tabs[index].url.is_none() {
            b.engine.create(tab_id.clone(), url.clone())?;
        } else {
            b.engine.navigate(&tab_id, &url)?;
        }
        let t = &mut b.state.tabs[index];
        t.url = Some(url);
        t.loading = true;
        if b.state.active_tab_id == tab_id {
            b.state.page_view = None;
        }
        b.sync()
    })
    .await
}
macro_rules! navigation {
    ($name:ident,$method:ident) => {
        #[tauri::command]
        pub async fn $name(app: AppHandle, tab_id: String) -> R {
            dispatch(app, move |b| b.engine.$method(&tab_id)).await
        }
    };
}
navigation!(tab_back, back);
navigation!(tab_forward, forward);
navigation!(tab_reload, reload);
navigation!(tab_open_devtools, open_devtools);
#[tauri::command]
pub async fn tab_toggle_mute(app: AppHandle, tab_id: String) -> R<bool> {
    dispatch(app, move |b| {
        let idx = b.index(&tab_id)?;
        let next = !b.state.tabs[idx].muted;
        b.engine.set_muted(&tab_id, next)?;
        b.state.tabs[idx].muted = next;
        b.changed()?;
        Ok(next)
    })
    .await
}
#[tauri::command]
pub async fn tab_set_zoom(app: AppHandle, tab_id: String, factor: f64) -> R {
    dispatch(app, move |b| b.engine.set_zoom(&tab_id, factor)).await
}
#[tauri::command]
pub async fn blocker_set_host_disabled(app: AppHandle, host: String, disabled: bool) -> R {
    dispatch(app, move |b| {
        b.blocker.set_host_disabled(&host, disabled);
        b.changed()
    })
    .await
}
#[tauri::command]
pub async fn blocker_is_host_disabled(app: AppHandle, host: String) -> R<bool> {
    dispatch(app, move |b| Ok(b.blocker.is_host_disabled(&host))).await
}
#[tauri::command]
pub async fn private_window_open() -> R {
    let exe = std::env::current_exe().map_err(err)?;
    std::process::Command::new(exe)
        .arg("--private")
        .spawn()
        .map_err(err)?;
    Ok(())
}
#[tauri::command]
pub async fn default_browser_status() -> bool {
    crate::default_browser::is_default()
}
#[tauri::command]
pub async fn default_browser_request() -> bool {
    crate::default_browser::register_and_open_settings()
}
#[tauri::command]
pub async fn ai_providers_status(app: AppHandle) -> R<Value> {
    dispatch(app, |b| {
        let providers = crate::llm::provider_catalog(|id| {
            b.db.setting(&format!("ai.key.{id}"))
                .ok()
                .flatten()
                .is_some_and(|v| !v.trim().is_empty())
        });
        let active_provider = b
            .db
            .setting("ai.provider")
            .ok()
            .flatten()
            .unwrap_or_else(|| {
                if crate::llm::chatgpt_oauth_token().is_some() {
                    "chatgpt_oauth".into()
                } else {
                    "openai".into()
                }
            });
        let active_model = b
            .db
            .setting("ai.model")
            .ok()
            .flatten()
            .unwrap_or_else(|| {
                if active_provider == "chatgpt_oauth" {
                    "gpt-6.3-astra".into()
                } else {
                    "gpt-6.1-sol".into()
                }
            });
        Ok(serde_json::json!({
            "providers": providers,
            "active_provider": active_provider,
            "active_model": active_model
        }))
    })
    .await
}
#[tauri::command]
pub async fn ai_set_key(app: AppHandle, provider: String, key: String) -> R {
    dispatch(app, move |b| {
        b.db.set_setting(&format!("ai.key.{provider}"), key.trim())
            .map_err(err)
    })
    .await
}
#[tauri::command]
pub async fn ai_set_model(app: AppHandle, provider: String, model: String) -> R {
    dispatch(app, move |b| {
        b.db.set_setting("ai.provider", &provider).map_err(err)?;
        b.db.set_setting("ai.model", &model).map_err(err)
    })
    .await
}
#[tauri::command]
pub async fn ai_chat(
    app: AppHandle,
    messages: Vec<crate::llm::ChatMessage>,
) -> R<crate::llm::ChatReply> {
    let (provider, model, api_key, active_context) = dispatch(app, |b| {
        let provider = b
            .db
            .setting("ai.provider")
            .ok()
            .flatten()
            .unwrap_or_else(|| {
                if crate::llm::chatgpt_oauth_token().is_some() {
                    "chatgpt_oauth".into()
                } else {
                    "openai".into()
                }
            });
        let model = b
            .db
            .setting("ai.model")
            .ok()
            .flatten()
            .unwrap_or_else(|| {
                if provider == "chatgpt_oauth" {
                    "gpt-6.3-astra".into()
                } else {
                    "gpt-6.1-sol".into()
                }
            });
        let api_key = b.db.setting(&format!("ai.key.{provider}")).ok().flatten();
        let tab = b
            .state
            .tabs
            .iter()
            .find(|t| t.id == b.state.active_tab_id);
        let ctx = tab
            .map(|t| {
                format!(
                    "Active tab title: {}\nActive tab URL: {}",
                    t.title,
                    t.url.as_deref().unwrap_or("New Tab")
                )
            })
            .unwrap_or_default();
        Ok((provider, model, api_key, ctx))
    })
    .await?;
    let system_prompt = format!(
        "You are Zeus Work, an assistant embedded inside Zeus Browser. Answer concisely in the user's language.\n{active_context}"
    );
    crate::llm::complete(&provider, &model, api_key, &system_prompt, messages).await
}
#[tauri::command]
pub async fn set_page_view(app: AppHandle, view: Option<String>) -> R {
    dispatch(app, move |b| {
        if let Some(kind) = view {
            let title = match kind.as_str() {
                "settings" => "設定",
                "history" => "履歴",
                "downloads" => "ダウンロード",
                "extensions" => "拡張機能",
                "work" => "作業",
                _ => kind.as_str(),
            };
            b.open_internal_tab(&kind, title)
        } else {
            b.close_internal_if_active(None)
        }
    })
    .await
}
#[tauri::command]
pub async fn set_work_panel(app: AppHandle, open: bool) -> R {
    dispatch(app, move |b| {
        let idx = b.index(&b.state.active_tab_id)?;
        let active_is_web_page =
            b.state.tabs[idx].kind == "web" && b.state.tabs[idx].url.is_some();
        if open {
            b.leave_fullscreen()?;
            if active_is_web_page {
                b.state.work_mode = WorkMode::SidePanel;
                b.sync()
            } else {
                b.open_internal_tab("work", "作業")
            }
        } else if b.state.tabs[idx].kind == "work" {
            b.close_internal_if_active(Some("work"))
        } else {
            b.state.work_mode = WorkMode::Closed;
            b.sync()
        }
    })
    .await
}

pub struct Popup {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}
impl Browser {
    pub fn position_popup(&self) -> R {
        let Some(p) = &self.popup else { return Ok(()) };
        let origin = self.main.inner_position().map_err(err)?;
        let scale = self.main.scale_factor().map_err(err)?;
        let size = self.main.inner_size().map_err(err)?;
        if size.width == 0 || size.height == 0 {
            return Ok(());
        }
        let width = ((p.width * scale).round() as u32).clamp(1, size.width);
        let height = ((p.height * scale).round() as u32).clamp(1, size.height);
        let x = (p.x * scale).round().clamp(0., (size.width - width) as f64) as i32;
        let y = (p.y * scale)
            .round()
            .clamp(0., (size.height - height) as f64) as i32;
        self.overlay
            .set_size(PhysicalSize::new(width, height))
            .map_err(err)?;
        self.overlay
            .set_position(PhysicalPosition::new(
                origin.x.saturating_add(x),
                origin.y.saturating_add(y),
            ))
            .map_err(err)
    }
}
#[tauri::command]
pub async fn overlay_open(
    app: AppHandle,
    kind: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    query: Option<String>,
) -> R {
    if ![x, y, width, height].into_iter().all(f64::is_finite) || width <= 0. || height <= 0. {
        return Err("invalid popup bounds".into());
    }
    dispatch(app, move |b| {
        b.popup = Some(Popup {
            x,
            y,
            width,
            height,
        });
        b.position_popup()?;
        b.overlay.show().map_err(err)?;
        b.main
            .app_handle()
            .emit(
                "zeus://overlay-changed",
                serde_json::json!({"visible":true,"kind":kind,"query":query.unwrap_or_default()}),
            )
            .map_err(err)
    })
    .await
}
#[tauri::command]
pub async fn overlay_close(app: AppHandle) -> R {
    dispatch(app, |b| {
        b.overlay.hide().map_err(err)?;
        b.popup = None;
        b.main
            .app_handle()
            .emit(
                "zeus://overlay-changed",
                serde_json::json!({"visible":false,"kind":"","query":""}),
            )
            .map_err(err)
    })
    .await
}
#[tauri::command]
pub async fn overlay_resize_height(app: AppHandle, height: f64) -> R {
    if !height.is_finite() || height <= 0. {
        return Err("invalid popup height".into());
    }
    dispatch(app, move |b| {
        if let Some(p) = &mut b.popup {
            p.height = height.clamp(48.0, 420.0);
            b.position_popup()?;
        }
        Ok(())
    })
    .await
}

fn suggest_http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_millis(1200))
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/134.0.0.0 Safari/537.36")
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

async fn fetch_remote_suggestions(query: &str, engine: &str) -> Vec<String> {
    let q = query.trim();
    if q.is_empty() || q.len() > 120 {
        return Vec::new();
    }
    let endpoint = match engine {
        "duckduckgo" => ("https://duckduckgo.com/ac/", vec![("type", "list"), ("q", q)]),
        "bing" => ("https://api.bing.com/osjson.aspx", vec![("query", q)]),
        _ => (
            "https://suggestqueries.google.com/complete/search",
            vec![("client", "firefox"), ("hl", "ja"), ("q", q)],
        ),
    };
    let Ok(mut url) = url::Url::parse(endpoint.0) else {
        return Vec::new();
    };
    {
        let mut pairs = url.query_pairs_mut();
        for (k, v) in endpoint.1 {
            pairs.append_pair(k, v);
        }
    }
    let Ok(resp) = suggest_http_client().get(url).send().await else {
        return Vec::new();
    };
    let Ok(parsed) = resp.json::<serde_json::Value>().await else {
        return Vec::new();
    };
    parsed
        .as_array()
        .and_then(|arr| arr.get(1))
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(serde_json::Value::as_str)
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .take(8)
                .collect()
        })
        .unwrap_or_default()
}

#[tauri::command]
pub async fn omnibox_suggest(app: AppHandle, query: String) -> R<Vec<OmniboxSuggestion>> {
    let q = query.clone();
    let (mut local, engine) = dispatch(app, move |b| {
        let engine = b.search_engine.clone();
        let items = suggest_with_engine(
            &q,
            &engine,
            &b.state.tabs,
            &b.db.history(Some(&q), 20).map_err(err)?,
            &b.db.bookmarks().map_err(err)?,
        );
        Ok((items, engine))
    })
    .await?;
    let is_direct_url = local.first().is_some_and(|item| item.kind == "url");
    if !is_direct_url && !query.trim().is_empty() {
        let remote = fetch_remote_suggestions(&query, &engine).await;
        let mut seen: std::collections::HashSet<String> = local
            .iter()
            .map(|item| item.title.to_lowercase())
            .collect();
        for phrase in remote {
            if local.len() >= 9 {
                break;
            }
            if seen.insert(phrase.to_lowercase()) {
                local.push(OmniboxSuggestion {
                    kind: "search".into(),
                    url: search_url(&engine, &phrase).into(),
                    title: phrase,
                    tab_id: None,
                });
            }
        }
    }
    Ok(local)
}
#[tauri::command]
pub async fn downloads_list(app: AppHandle) -> R<Vec<DownloadItem>> {
    dispatch(app, |b| Ok(b.state.downloads.clone())).await
}

fn launch_download(b: &Browser, id: &str, reveal: bool) -> R {
    use windows::{
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
        core::{HSTRING, PCWSTR, w},
    };
    let item = b
        .state
        .downloads
        .iter()
        .find(|item| item.id == id)
        .ok_or("unknown download")?;
    if !reveal && item.state != DownloadState::Completed {
        return Err("download incomplete".into());
    }
    let dir = std::path::PathBuf::from(std::env::var_os("USERPROFILE").ok_or("missing profile")?)
        .join("Downloads")
        .canonicalize()
        .map_err(err)?;
    let path = std::path::Path::new(&item.save_path);
    if !path.is_file() || path.canonicalize().map_err(err)?.parent() != Some(dir.as_path()) {
        return Err("download unavailable".into());
    }
    if reveal {
        std::process::Command::new("explorer.exe")
            .arg("/select,")
            .arg(path)
            .spawn()
            .map_err(err)?;
    } else {
        // Use the Windows shell association and its normal security prompts, never cmd.exe.
        let file = HSTRING::from(path.as_os_str());
        let status = unsafe {
            ShellExecuteW(
                Some(b.main.hwnd().map_err(err)?),
                w!("open"),
                &file,
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if status.0 as isize <= 32 {
            return Err("Windows could not open the download".into());
        }
    }
    Ok(())
}
#[tauri::command]
pub async fn download_open(app: AppHandle, id: String) -> R {
    dispatch(app, move |b| launch_download(b, &id, false)).await
}
#[tauri::command]
pub async fn download_show_in_folder(app: AppHandle, id: String) -> R {
    dispatch(app, move |b| launch_download(b, &id, true)).await
}
#[tauri::command]
pub async fn download_cancel(app: AppHandle, id: String) -> R {
    dispatch(app, move |b| b.engine.cancel(&id)).await
}
#[tauri::command]
pub async fn download_clear_finished(app: AppHandle) -> R {
    dispatch(app, |b| {
        b.db.clear_finished().map_err(err)?;
        b.downloads_changed()
    })
    .await
}
#[tauri::command]
pub async fn history_list(
    app: AppHandle,
    query: Option<String>,
    limit: u32,
) -> R<Vec<HistoryEntry>> {
    dispatch(app, move |b| {
        b.db.history(query.as_deref(), limit).map_err(err)
    })
    .await
}
#[tauri::command]
pub async fn history_clear(app: AppHandle) -> R {
    dispatch(app, |b| b.db.clear_history().map_err(err)).await
}
#[tauri::command]
pub async fn bookmarks_list(app: AppHandle) -> R<Vec<BookmarkEntry>> {
    dispatch(app, |b| b.db.bookmarks().map_err(err)).await
}
#[tauri::command]
pub async fn bookmark_toggle(app: AppHandle, url: String, title: String) -> R<bool> {
    dispatch(app, move |b| {
        b.db.toggle_bookmark(&web_url(&url)?, &title, now())
            .map_err(err)
    })
    .await
}
#[tauri::command]
pub async fn setting_get(app: AppHandle, key: String) -> R<Option<String>> {
    dispatch(app, move |b| b.db.setting(&key).map_err(err)).await
}
#[tauri::command]
pub async fn setting_set(app: AppHandle, key: String, value: String) -> R {
    dispatch(app, move |b| {
        b.db.set_setting(&key, &value).map_err(err)?;
        if key == "theme" {
            b.state.theme = value;
            b.changed()?;
        } else if key == "search.engine" {
            b.search_engine = value;
        }
        Ok(())
    })
    .await
}
#[tauri::command]
pub async fn window_minimize(app: AppHandle) -> R {
    dispatch(app, |b| b.main.minimize().map_err(err)).await
}
#[tauri::command]
pub async fn window_toggle_maximize(app: AppHandle) -> R {
    dispatch(app, |b| {
        if b.main.is_maximized().map_err(err)? {
            b.main.unmaximize().map_err(err)
        } else {
            b.main.maximize().map_err(err)
        }
    })
    .await
}
#[tauri::command]
pub async fn window_close(app: AppHandle) -> R {
    dispatch(app, |b| b.main.close().map_err(err)).await
}

#[derive(serde::Serialize)]
pub struct UpdateInfo {
    pub version: String,
    pub notes: Option<String>,
    pub pub_date: Option<String>,
}

#[tauri::command]
pub async fn updater_check(app: AppHandle) -> R<Option<UpdateInfo>> {
    use tauri_plugin_updater::UpdaterExt;
    let Ok(updater) = app.updater() else {
        return Ok(None);
    };
    let Some(update) = updater.check().await.map_err(err)? else {
        return Ok(None);
    };
    Ok(Some(UpdateInfo {
        version: update.version,
        notes: update.body,
        pub_date: update.date.map(|d| d.to_string()),
    }))
}

#[tauri::command]
pub async fn updater_install(app: AppHandle) -> R {
    use tauri_plugin_updater::UpdaterExt;
    let updater = app.updater().map_err(err)?;
    let Some(update) = updater.check().await.map_err(err)? else {
        return Err("no update available".into());
    };
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(err)?;
    app.restart();
}
