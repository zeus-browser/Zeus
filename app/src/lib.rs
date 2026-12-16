mod agent;
mod commands;
mod default_browser;
mod llm;
use commands::*;
use std::{
    cell::RefCell,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow, WindowEvent};
use tokio::sync::{mpsc, oneshot};
use zeus_blocker::BlockerEngine;
use zeus_core::{store::Store, *};
use zeus_engine::{EngineEvent, EngineHost, TabBounds};

type R<T = ()> = Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}
fn tab_with_kind(url: Option<String>, kind: &str, title: &str) -> TabInfo {
    TabInfo {
        id: ulid::Ulid::new().to_string(),
        title: title.to_owned(),
        loading: url.is_some(),
        url,
        can_go_back: false,
        can_go_forward: false,
        favicon_url: None,
        audible: false,
        muted: false,
        kind: kind.to_owned(),
    }
}

fn tab(url: Option<String>) -> TabInfo {
    tab_with_kind(url, "web", "")
}

struct Browser {
    main: WebviewWindow,
    overlay: WebviewWindow,
    engine: EngineHost,
    webext: zeus_webext::ExtensionManager,
    blocker: Arc<BlockerEngine>,
    db: Store,
    state: BrowserSnapshot,
    popup: Option<Popup>,
    closed_tabs: Vec<String>,
    search_engine: String,
}
thread_local! {static HOST:RefCell<Option<Browser>>=const{RefCell::new(None)};}

// Keep all controller references in the creating STA, even for asynchronous IPC.
async fn dispatch<T: Send + 'static>(
    app: AppHandle,
    f: impl FnOnce(&mut Browser) -> R<T> + Send + 'static,
) -> R<T> {
    let (tx, rx) = oneshot::channel();
    app.run_on_main_thread(move || {
        let result = HOST.with(|cell| {
            let mut slot = cell.try_borrow_mut().map_err(err)?;
            f(slot.as_mut().ok_or("browser unavailable")?)
        });
        let _ = tx.send(result);
    })
    .map_err(err)?;
    rx.await.map_err(err)?
}

impl Browser {
    fn sync_extensions(&mut self) -> R {
        let paths = self
            .webext
            .list()
            .into_iter()
            .filter(|entry| entry.enabled)
            .map(|entry| entry.path)
            .collect();
        self.engine.sync_extensions(paths)
    }

    fn index(&self, id: &str) -> R<usize> {
        self.state
            .tabs
            .iter()
            .position(|t| t.id == id)
            .ok_or_else(|| "unknown tab".into())
    }
    fn sync(&mut self) -> R {
        let active = &self.state.tabs[self.index(&self.state.active_tab_id)?];
        let active_kind = active.kind.clone();
        let active_is_web = active_kind == "web" && active.url.is_some();
        if active_kind == "work" {
            self.state.page_view = None;
            self.state.work_mode = WorkMode::Fullscreen;
        } else if active_kind != "web" {
            self.state.page_view = Some(active_kind);
            self.state.work_mode = WorkMode::Closed;
        } else {
            self.state.page_view = None;
            if self.state.work_mode == WorkMode::Fullscreen {
                self.state.work_mode = WorkMode::Closed;
            } else {
                self.state.work_mode =
                    WorkMode::for_tab(self.state.work_mode != WorkMode::Closed, active);
            }
        }
        let size = self.main.inner_size().map_err(err)?;
        let bounds = TabBounds::calculate(
            size.width,
            size.height,
            self.main.scale_factor().map_err(err)?,
            self.state.work_mode,
            self.state.fullscreen,
        );
        let visible = active_is_web
            && self.state.page_view.is_none()
            && self.state.work_mode != WorkMode::Fullscreen;
        self.engine
            .layout(visible.then_some(active.id.as_str()), bounds)?;
        self.changed()
    }
    fn refresh_blocker(&mut self) {
        self.state.blocker_enabled = self.blocker.is_enabled();
        self.state.blocked_count = self.blocker.blocked_count();
    }
    fn changed(&mut self) -> R {
        self.refresh_blocker();
        self.main
            .app_handle()
            .emit("zeus://state-changed", &self.state)
            .map_err(err)
    }
    fn downloads_changed(&mut self) -> R {
        self.state.downloads = self.db.downloads().map_err(err)?;
        self.main
            .app_handle()
            .emit("zeus://downloads-changed", &self.state.downloads)
            .map_err(err)?;
        self.changed()
    }
    fn leave_fullscreen(&mut self) -> R {
        if self.state.fullscreen {
            self.main.set_fullscreen(false).map_err(err)?;
            self.state.fullscreen = false;
        }
        Ok(())
    }
    fn open_internal_tab(&mut self, kind: &str, title: &str) -> R {
        self.leave_fullscreen()?;
        if let Some(existing) = self
            .state
            .tabs
            .iter()
            .find(|t| t.kind == kind)
            .map(|t| t.id.clone())
        {
            return self.select(existing);
        }
        let t = tab_with_kind(None, kind, title);
        let id = t.id.clone();
        self.state.tabs.push(t);
        self.select(id)
    }
    fn close_internal_if_active(&mut self, kind: Option<&str>) -> R {
        let idx = self.index(&self.state.active_tab_id)?;
        let cur_kind = self.state.tabs[idx].kind.clone();
        if cur_kind != "web" && kind.is_none_or(|k| k == cur_kind) {
            self.state.tabs.remove(idx);
            if self.state.tabs.is_empty() {
                self.state.tabs.push(tab(None));
            }
            let next = idx.min(self.state.tabs.len() - 1);
            return self.select(self.state.tabs[next].id.clone());
        }
        self.state.page_view = None;
        self.sync()
    }
    fn close_popup(&mut self) {
        if self.popup.take().is_some() {
            let _ = self.overlay.hide();
            let _ = self.main.app_handle().emit(
                "zeus://overlay-changed",
                serde_json::json!({"visible":false,"kind":"","query":""}),
            );
        }
    }
    fn select(&mut self, id: String) -> R {
        self.index(&id)?;
        self.close_popup();
        self.leave_fullscreen()?;
        self.state.active_tab_id = id;
        self.state.page_view = None;
        self.sync()
    }
    fn create(&mut self, url: Option<String>, activate: bool) -> R<TabInfo> {
        let t = tab(url);
        if let Some(url) = &t.url {
            self.engine.create(t.id.clone(), url.clone())?;
        }
        self.state.tabs.push(t.clone());
        if activate {
            self.select(t.id.clone())?;
        } else {
            self.changed()?;
        }
        Ok(t)
    }
    fn event(&mut self, event: EngineEvent) -> R {
        match event {
            EngineEvent::Tab(t, visit) => {
                let Ok(i) = self.index(&t.id) else {
                    return Ok(());
                };
                if visit && let Some(url) = &t.url {
                    self.db.visit(url, &t.title, now()).map_err(err)?;
                }
                self.state.tabs[i] = t;
                self.changed()
            }
            EngineEvent::Download(d) => {
                self.db.save_download(&d).map_err(err)?;
                self.downloads_changed()
            }
            EngineEvent::Fullscreen(id, on) => {
                if id != self.state.active_tab_id || self.state.page_view.is_some() {
                    return Ok(());
                }
                self.main.set_fullscreen(on).map_err(err)?;
                self.state.fullscreen = on;
                self.sync()
            }
            EngineEvent::NewTab(url) => {
                self.create(Some(web_url(&url)?), true)?;
                Ok(())
            }
        }
    }
}
fn cli_startup_url(arg: &str) -> Option<String> {
    if let Ok(u) = web_url(arg) {
        return Some(u);
    }
    let path = std::path::Path::new(arg);
    if path.is_file() {
        let abs = path.canonicalize().ok()?;
        let url = url::Url::from_file_path(abs).ok()?;
        return Some(url.into());
    }
    if arg.starts_with("file:///")
        && let Ok(u) = url::Url::parse(arg)
        && u.scheme() == "file"
    {
        return Some(u.into());
    }
    None
}

fn single_instance_pipe_name() -> &'static str {
    #[cfg(feature = "qa-bridge")]
    {
        r"\\.\pipe\ZeusBrowser-qa-single-instance"
    }
    #[cfg(not(feature = "qa-bridge"))]
    {
        r"\\.\pipe\ZeusBrowser-public-single-instance"
    }
}

fn try_forward_to_running_instance(url: Option<&str>) -> bool {
    use std::io::Write;
    let Ok(mut pipe) = std::fs::OpenOptions::new()
        .write(true)
        .open(single_instance_pipe_name())
    else {
        return false;
    };
    let payload = url.unwrap_or("__FOCUS__");
    pipe.write_all(payload.as_bytes()).is_ok()
        && pipe.write_all(b"\n").is_ok()
        && pipe.flush().is_ok()
}

fn start_single_instance_server(app: AppHandle) {
    use tokio::io::AsyncBufReadExt;
    use tokio::net::windows::named_pipe::ServerOptions;
    let pipe_name = single_instance_pipe_name();
    tauri::async_runtime::spawn(async move {
        let mut first = true;
        loop {
            let server = match ServerOptions::new()
                .first_pipe_instance(first)
                .create(pipe_name)
            {
                Ok(s) => {
                    first = false;
                    s
                }
                Err(_) => break,
            };
            if server.connect().await.is_err() {
                continue;
            }
            let mut reader = tokio::io::BufReader::new(server);
            let mut line = String::new();
            if reader.read_line(&mut line).await.is_ok() {
                let msg = line.trim().to_owned();
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = dispatch(handle, move |b| {
                        if msg != "__FOCUS__"
                            && let Some(url) = cli_startup_url(&msg)
                        {
                            let _ = b.create(Some(url), true);
                        }
                        let _ = b.main.unminimize();
                        let _ = b.main.show();
                        let _ = b.main.set_focus();
                        Ok(())
                    })
                    .await;
                });
            }
        }
    });
}

fn web_url(input: &str) -> R<String> {
    let u = url::Url::parse(input).map_err(err)?;
    if !matches!(u.scheme(), "http" | "https") || !u.username().is_empty() || u.password().is_some()
    {
        return Err("unsupported URL".into());
    }
    Ok(u.into())
}

enum Update {
    Engine(EngineEvent),
    Resize,
    Move,
}
fn apply_native_window_icons(window: &WebviewWindow) {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
    use windows::Win32::UI::WindowsAndMessaging::{
        ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_DEFAULTCOLOR, LR_SHARED, LoadImageW, SM_CXICON,
        SM_CXSMICON, SM_CYICON, SM_CYSMICON, SendMessageW, WM_SETICON,
    };
    use windows::core::PCWSTR;

    let Ok(hwnd) = window.hwnd() else {
        return;
    };
    let hwnd = HWND(hwnd.0);
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    let dpi = if dpi == 0 { 96 } else { dpi };
    let metric = |index, fallback| {
        let size = unsafe { GetSystemMetricsForDpi(index, dpi) };
        if size > 0 { size } else { fallback }
    };
    let (big_w, big_h) = (metric(SM_CXICON, 32), metric(SM_CYICON, 32));
    let (small_w, small_h) = (metric(SM_CXSMICON, 16), metric(SM_CYSMICON, 16));
    let Ok(module) = (unsafe { GetModuleHandleW(None) }) else {
        return;
    };
    let load_resource_icon = |w, h| {
        [32512usize, 1usize].into_iter().find_map(|id| {
            unsafe {
                LoadImageW(
                    Some(module.into()),
                    PCWSTR(id as *const u16),
                    IMAGE_ICON,
                    w,
                    h,
                    LR_DEFAULTCOLOR | LR_SHARED,
                )
            }
            .ok()
            .filter(|icon| !icon.is_invalid())
        })
    };
    for (kind, w, h) in [(ICON_BIG, big_w, big_h), (ICON_SMALL, small_w, small_h)] {
        if let Some(icon) = load_resource_icon(w, h) {
            unsafe {
                SendMessageW(
                    hwnd,
                    WM_SETICON,
                    Some(WPARAM(kind as usize)),
                    Some(LPARAM(icon.0 as isize)),
                )
            };
        }
    }
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let main = app
        .get_webview_window("main")
        .ok_or("missing main window")?;
    apply_native_window_icons(&main);
    let overlay = app.get_webview_window("overlay").ok_or("missing overlay")?;
    let is_private = std::env::args().any(|a| a == "--private");
    let dir = if is_private {
        std::env::temp_dir().join(format!("zeus-private-{}", ulid::Ulid::new()))
    } else {
        app.path().app_local_data_dir()?
    };
    if is_private {
        let _ = main.set_title("Zeus (Private)");
    }
    std::fs::create_dir_all(&dir)?;
    let db = Store::open(&dir.join("browser.sqlite3"))?;
    let home = tab(None);
    let blocker = Arc::new(BlockerEngine::new());
    BlockerEngine::load_full_seed_async(blocker.clone());
    let state = BrowserSnapshot {
        blocker_enabled: blocker.is_enabled(),
        blocked_count: blocker.blocked_count(),
        active_tab_id: home.id.clone(),
        tabs: vec![home],
        page_view: None,
        work_mode: WorkMode::Closed,
        downloads: db.downloads()?,
        theme: db.setting("theme")?.unwrap_or_else(|| "light".into()),
        fullscreen: false,
    };
    let (tx, mut rx) = mpsc::unbounded_channel();
    let events = tx.clone();
    let engine = EngineHost::new(
        main.hwnd()?.0 as isize,
        dir.join("pages"),
        blocker.clone(),
        move |e| {
            let _ = events.send(Update::Engine(e));
        },
    )?;
    main.on_window_event(move |event| {
        let update = match event {
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => Update::Resize,
            WindowEvent::Moved(_) => Update::Move,
            _ => return,
        };
        let _ = tx.send(update);
    });
    let initial_permission = match db.setting("work.permission")?.as_deref() {
        Some("always") => zeus_agent_core::PermissionTier::Always,
        Some("full") => zeus_agent_core::PermissionTier::Full,
        _ => zeus_agent_core::PermissionTier::Ask,
    };
    let search_engine = db
        .setting("search.engine")?
        .unwrap_or_else(|| "google".into());
    let startup_url = std::env::args().skip(1).find_map(|arg| cli_startup_url(&arg));
    let mut browser = Browser {
        webext: zeus_webext::ExtensionManager::open(dir.join("extensions"))?,
        main,
        overlay,
        engine,
        blocker,
        db,
        state,
        popup: None,
        closed_tabs: Vec::new(),
        search_engine,
    };
    browser.sync_extensions()?;
    if let Some(url) = startup_url {
        let id = browser.state.active_tab_id.clone();
        browser.engine.create(id.clone(), url.clone())?;
        browser.state.tabs[0].url = Some(url);
        browser.state.tabs[0].loading = true;
        browser.sync()?;
    }
    HOST.with(|cell| cell.replace(Some(browser)));
    if !is_private {
        start_single_instance_server(app.handle().clone());
    }
    let agent = tauri::async_runtime::block_on(agent::AgentState::new(&dir, initial_permission))?;
    app.manage(agent.clone());
    agent::start_mcp_server(app.handle().clone(), agent);
    let handle = app.handle().clone();
    tauri::async_runtime::spawn(async move {
        while let Some(update) = rx.recv().await {
            if let Err(e) = dispatch(handle.clone(), move |b| match update {
                Update::Engine(event) => b.event(event),
                Update::Resize => {
                    apply_native_window_icons(&b.main);
                    b.sync()?;
                    b.position_popup()
                }
                Update::Move => b.position_popup(),
            })
            .await
            {
                eprintln!("Browser update failed: {e}");
            }
        }
    });
    Ok(())
}
pub fn run() {
    let is_private = std::env::args().any(|a| a == "--private");
    if !is_private {
        let startup_url = std::env::args().skip(1).find_map(|arg| cli_startup_url(&arg));
        if try_forward_to_running_instance(startup_url.as_deref()) {
            return;
        }
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(setup)
        .invoke_handler(tauri::generate_handler![
            agent_status,
            agent_set_permission,
            agent_stop,
            agent_call_tool,
            get_snapshot,
            blocker_set_enabled,
            blocker_set_host_disabled,
            blocker_is_host_disabled,
            extensions_list,
            extension_install,
            extension_set_enabled,
            extension_remove,
            tab_create,
            tab_select,
            tab_close,
            tab_reopen_closed,
            tab_navigate,
            tab_back,
            tab_forward,
            tab_reload,
            tab_open_devtools,
            tab_toggle_mute,
            tab_set_zoom,
            private_window_open,
            default_browser_status,
            default_browser_request,
            ai_providers_status,
            ai_set_key,
            ai_set_model,
            ai_chat,
            set_page_view,
            set_work_panel,
            overlay_open,
            overlay_close,
            overlay_resize_height,
            omnibox_suggest,
            downloads_list,
            download_open,
            download_show_in_folder,
            download_cancel,
            download_clear_finished,
            history_list,
            history_clear,
            bookmarks_list,
            bookmark_toggle,
            setting_get,
            setting_set,
            window_minimize,
            window_toggle_maximize,
            window_close,
            updater_check,
            updater_install
        ])
        .run(tauri::generate_context!())
        .expect("Zeus V2 startup failed");
}
