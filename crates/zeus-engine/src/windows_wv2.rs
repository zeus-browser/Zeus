//! All COM objects and event registrations live on the owning window's STA.
//! Controller.Close releases per-view handlers. Download operations can outlive a tab.
use super::{
    CdpReply, CdpTabBuffers, CdpTransport, ConsoleEntry, EngineEvent, FetchRule, NetworkEntry,
    TabBounds, TraceDrain,
};
use serde_json::{Value, json};
use std::{
    cell::{Cell, OnceCell, RefCell},
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, mpsc},
    time::{SystemTime, UNIX_EPOCH},
};
use webview2_com::{self as wv, Microsoft::Web::WebView2::Win32::*};
use windows::{
    Win32::{
        Foundation::{E_FAIL, E_POINTER, HWND, RECT},
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, HWND_TOP, SW_HIDE, SWP_NOACTIVATE, SWP_SHOWWINDOW,
            SetWindowPos, ShowWindow, WINDOW_EX_STYLE, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS,
        },
    },
    core::{BOOL, Error, HSTRING, Interface, PCWSTR, PWSTR, Result as WinResult, w},
};
use zeus_blocker::BlockerEngine;
use zeus_core::{DownloadItem, DownloadState, TabInfo};

type Emit = Rc<dyn Fn(EngineEvent)>;
type Downloads = Rc<RefCell<HashMap<String, (ICoreWebView2DownloadOperation, PathBuf)>>>;

pub struct EngineHost {
    parent: HWND,
    blocker: Arc<BlockerEngine>,
    environment: ICoreWebView2Environment,
    extensions: Rc<RefCell<Extensions>>,
    tabs: HashMap<String, Rc<Tab>>,
    downloads: Downloads,
    directory: PathBuf,
    emit: Emit,
}

// CreateCoreWebView2Controller uses one default profile per host. The first
// asynchronous controller completion consumes the latest requested paths.
#[derive(Default)]
struct Extensions {
    profile: Option<ICoreWebView2Profile7>,
    enabled: Vec<String>,
    submitted: HashSet<String>,
}

impl Extensions {
    fn sync_extensions(&mut self) -> WinResult<()> {
        let Some(profile) = &self.profile else {
            return Ok(());
        };
        self.submitted.retain(|path| self.enabled.contains(path));
        let mut result = Ok(());
        for path in &self.enabled {
            if self.submitted.contains(path) {
                continue;
            }
            match unsafe { profile.AddBrowserExtension(&HSTRING::from(path), None) } {
                Ok(()) => {
                    self.submitted.insert(path.clone());
                }
                Err(error) => result = Err(error),
            }
        }
        result
    }
}

struct Tab {
    host: HWND,
    controller: OnceCell<ICoreWebView2Controller>,
    target: RefCell<String>,
    bounds: Cell<Option<TabBounds>>,
    failed: Cell<bool>,
    cdp: Rc<RefCell<CdpTabBuffers>>,
    cdp_receivers_wired: Cell<bool>,
    cdp_capture_active: Cell<bool>,
    auto_capture_bodies: Rc<Cell<bool>>,
}

impl Drop for Tab {
    fn drop(&mut self) {
        if let Some(controller) = self.controller.get().filter(|_| !self.failed.get()) {
            unsafe {
                let _ = controller.Close();
            }
        }
        if !self.host.0.is_null() {
            unsafe {
                let _ = DestroyWindow(self.host);
            }
        }
    }
}

impl Tab {
    fn new(parent: HWND) -> WinResult<Self> {
        let host = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                PCWSTR::null(),
                WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
                0,
                0,
                0,
                0,
                Some(parent),
                None,
                None,
                None,
            )?
        };
        Ok(Self {
            host,
            controller: OnceCell::new(),
            target: RefCell::new(String::new()),
            bounds: Cell::new(None),
            failed: Cell::new(false),
            cdp: Rc::new(RefCell::new(CdpTabBuffers::default())),
            cdp_receivers_wired: Cell::new(false),
            cdp_capture_active: Cell::new(false),
            auto_capture_bodies: Rc::new(Cell::new(false)),
        })
    }

    fn view(&self) -> Result<ICoreWebView2, String> {
        let controller = self.controller.get().ok_or("tab is not ready")?;
        unsafe { controller.CoreWebView2().map_err(message) }
    }

    fn apply_bounds(&self) -> WinResult<()> {
        unsafe {
            if let Some(b) = self.bounds.get().filter(|b| b.width > 0 && b.height > 0) {
                SetWindowPos(
                    self.host,
                    Some(HWND_TOP),
                    b.x as i32,
                    b.y as i32,
                    b.width as i32,
                    b.height as i32,
                    SWP_SHOWWINDOW | SWP_NOACTIVATE,
                )?;
                if let Some(controller) = self.controller.get() {
                    controller.SetBounds(RECT {
                        left: 0,
                        top: 0,
                        right: b.width as i32,
                        bottom: b.height as i32,
                    })?;
                    controller.NotifyParentWindowPositionChanged()?;
                    controller.SetIsVisible(true)?;
                }
                Ok(())
            } else {
                if let Some(controller) = self.controller.get() {
                    let _ = controller.SetIsVisible(false);
                }
                let _ = ShowWindow(self.host, SW_HIDE);
                Ok(())
            }
        }
    }
}

fn message(err: impl std::fmt::Display) -> String {
    err.to_string()
}

fn web_url(url: &str) -> bool {
    !url.contains('\0')
        && (url.starts_with("https://")
            || url.starts_with("http://")
            || url.starts_with("file:///"))
}

impl EngineHost {
    /// Call once from Tauri setup before admitting IPC. Only initial environment
    /// creation pumps messages; per-tab controller creation is fully asynchronous.
    pub fn new(
        parent: isize,
        profile: PathBuf,
        blocker: Arc<BlockerEngine>,
        emit: impl Fn(EngineEvent) + 'static,
    ) -> Result<Self, String> {
        if parent == 0 || !profile.is_absolute() {
            return Err("invalid browser host".into());
        }
        let directory =
            PathBuf::from(std::env::var_os("USERPROFILE").ok_or("missing USERPROFILE")?)
                .join("Downloads");
        if !directory.is_absolute() {
            return Err("invalid Downloads folder".into());
        }
        std::fs::create_dir_all(&directory).map_err(message)?;
        std::fs::create_dir_all(&profile).map_err(message)?;
        let (tx, rx) = mpsc::channel();
        let ready = wv::CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
            move |status, env| {
                let _ = tx.send(status.and_then(|()| env.ok_or_else(|| Error::from(E_POINTER))));
                Ok(())
            },
        ));
        let options: ICoreWebView2EnvironmentOptions =
            wv::CoreWebView2EnvironmentOptions::default().into();
        unsafe {
            let _ = options.SetAdditionalBrowserArguments(w!(
                "--disable-features=msWebOOUI,msPdfOOUI --autoplay-policy=no-user-gesture-required"
            ));
            if let Ok(options6) = options.cast::<ICoreWebView2EnvironmentOptions6>()
                && let Err(error) = options6.SetAreBrowserExtensionsEnabled(true)
            {
                eprintln!("WebView2 extensions unavailable: {error}");
            }
            CreateCoreWebView2EnvironmentWithOptions(
                PCWSTR::null(),
                &HSTRING::from(profile.as_path()),
                &options,
                &ready,
            )
            .map_err(message)?;
        }
        let environment = wv::wait_with_pump(rx).map_err(message)?.map_err(message)?;
        Ok(Self {
            parent: HWND(parent as _),
            blocker,
            environment,
            extensions: Default::default(),
            tabs: HashMap::new(),
            emit: Rc::new(emit),
            downloads: Default::default(),
            directory,
        })
    }

    pub fn sync_extensions(&mut self, enabled_paths: Vec<String>) -> Result<(), String> {
        let mut extensions = self.extensions.borrow_mut();
        extensions.enabled = enabled_paths;
        extensions.sync_extensions().map_err(message)
    }

    pub fn create(&mut self, id: String, url: String) -> Result<(), String> {
        if self.tabs.contains_key(&id) || !web_url(&url) {
            return Err("duplicate tab or invalid URL".into());
        }
        let tab = Rc::new(Tab::new(self.parent).map_err(message)?);
        tab.target.replace(url);
        let pending = Rc::downgrade(&tab);
        let emit = self.emit.clone();
        let directory = self.directory.clone();
        let downloads = self.downloads.clone();
        let key = id.clone();
        let blocker = self.blocker.clone();
        let env = self.environment.clone();
        let extensions = self.extensions.clone();
        let ready = wv::CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
            move |status, controller| {
                let Some(tab) = pending.upgrade() else {
                    if let Some(controller) = controller {
                        unsafe {
                            controller.Close()?;
                        }
                    }
                    return Ok(());
                };
                let result = (|| -> WinResult<()> {
                    status?;
                    let c = controller.as_ref().ok_or_else(|| Error::from(E_POINTER))?;
                    unsafe {
                        c.SetIsVisible(false)?;
                        let view = c.CoreWebView2()?;
                        {
                            let mut extensions = extensions.borrow_mut();
                            if extensions.profile.is_none()
                                && let Ok(v13) = view.cast::<ICoreWebView2_13>()
                                && let Ok(profile) = v13
                                    .Profile()
                                    .and_then(|p| p.cast::<ICoreWebView2Profile7>())
                            {
                                extensions.profile = Some(profile);
                                if let Err(error) = extensions.sync_extensions() {
                                    eprintln!("WebView2 extension submission failed: {error}");
                                }
                            }
                        }
                        let settings = view.Settings()?;
                        settings.SetIsWebMessageEnabled(false)?;
                        settings.SetAreHostObjectsAllowed(false)?;
                        if let Ok(s4) = settings.cast::<ICoreWebView2Settings4>() {
                            let _ = s4.SetIsPasswordAutosaveEnabled(true);
                            let _ = s4.SetIsGeneralAutofillEnabled(true);
                        }
                        filter_requests(&view, env, blocker.clone())?;
                        observe(&view, &key, &emit, blocker)?;
                        listen_downloads(&view, downloads, directory, emit.clone())?;
                        view.Navigate(&HSTRING::from(tab.target.borrow().as_str()))?;
                        tab.controller
                            .set(c.clone())
                            .map_err(|_| Error::from(E_FAIL))?;
                        tab.apply_bounds()
                    }
                })();
                if let Err(err) = result {
                    if let Some(c) = controller {
                        unsafe {
                            let _ = c.Close();
                        }
                    }
                    tab.failed.set(true);
                    emit(EngineEvent::Tab(
                        TabInfo {
                            id: key,
                            title: format!("WebView2 error ({})", err.code().0),
                            url: Some(tab.target.borrow().clone()),
                            loading: false,
                            can_go_back: false,
                            can_go_forward: false,
                            favicon_url: None,
                            audible: false,
                            muted: false,
                            kind: "web".into(),
                        },
                        false,
                    ));
                }
                Ok(())
            },
        ));
        unsafe {
            self.environment
                .CreateCoreWebView2Controller(tab.host, &ready)
                .map_err(message)?;
        }
        self.tabs.insert(id, tab);
        Ok(())
    }

    fn tab(&self, id: &str) -> Result<&Tab, String> {
        let tab = self.tabs.get(id).ok_or("unknown tab")?;
        if tab.failed.get() {
            return Err("WebView2 initialization failed".into());
        }
        Ok(tab)
    }

    pub fn navigate(&self, id: &str, url: &str) -> Result<(), String> {
        if !web_url(url) {
            return Err("invalid web URL".into());
        }
        let tab = self.tab(id)?;
        if tab.controller.get().is_none() {
            *tab.target.borrow_mut() = url.to_owned();
            return Ok(());
        }
        unsafe { tab.view()?.Navigate(&HSTRING::from(url)).map_err(message) }
    }

    pub fn back(&self, id: &str) -> Result<(), String> {
        unsafe { self.tab(id)?.view()?.GoBack().map_err(message) }
    }
    pub fn forward(&self, id: &str) -> Result<(), String> {
        unsafe { self.tab(id)?.view()?.GoForward().map_err(message) }
    }
    pub fn reload(&self, id: &str) -> Result<(), String> {
        unsafe { self.tab(id)?.view()?.Reload().map_err(message) }
    }
    pub fn open_devtools(&self, id: &str) -> Result<(), String> {
        unsafe { self.tab(id)?.view()?.OpenDevToolsWindow().map_err(message) }
    }
    pub fn set_muted(&self, id: &str, muted: bool) -> Result<(), String> {
        let view = self.tab(id)?.view()?;
        let v8 = view.cast::<ICoreWebView2_8>().map_err(message)?;
        unsafe { v8.SetIsMuted(muted).map_err(message) }
    }
    pub fn set_zoom(&self, id: &str, factor: f64) -> Result<(), String> {
        let clamped = factor.clamp(0.5, 3.0);
        let controller = self
            .tab(id)?
            .controller
            .get()
            .ok_or("tab is not ready")?;
        unsafe { controller.SetZoomFactor(clamped).map_err(message) }
    }
    pub fn close(&mut self, id: &str) -> Result<(), String> {
        self.tabs.remove(id).ok_or("unknown tab")?;
        Ok(())
    }
    pub fn cancel(&self, id: &str) -> Result<(), String> {
        let op = self
            .downloads
            .borrow()
            .get(id)
            .ok_or("no running download")?
            .0
            .clone();
        unsafe { op.Cancel().map_err(message) }
    }
    pub fn layout(&self, visible: Option<&str>, bounds: TabBounds) -> Result<(), String> {
        // Hide the old view before showing another, even if the new controller
        // is still pending. Its completion callback reads the latest bounds.
        for (id, tab) in &self.tabs {
            if Some(id.as_str()) != visible && tab.bounds.take().is_some() && !tab.failed.get() {
                tab.apply_bounds().map_err(message)?;
            }
        }
        if let Some(tab) = visible
            .and_then(|id| self.tabs.get(id))
            .filter(|tab| !tab.failed.get())
        {
            tab.bounds.set(Some(bounds));
            tab.apply_bounds().map_err(message)?;
        }
        Ok(())
    }

    pub fn ensure_cdp_receivers(&self, id: &str) -> Result<(), String> {
        let tab = self.tab(id)?;
        if tab.cdp_receivers_wired.get() {
            return Ok(());
        }
        let view = tab.view()?;
        attach_cdp_events(&view, tab.cdp.clone(), tab.auto_capture_bodies.clone())
            .map_err(message)?;
        tab.cdp_receivers_wired.set(true);
        Ok(())
    }
    pub fn enable_cdp_capture(&self, id: &str, capture_bodies: bool) -> Result<(), String> {
        self.ensure_cdp_receivers(id)?;
        let tab = self.tab(id)?;
        tab.auto_capture_bodies.set(capture_bodies);
        if !tab.cdp_capture_active.get() {
            let view = tab.view()?;
            fire_cdp(&view, "Runtime.enable", &json!({}));
            fire_cdp(
                &view,
                "Network.enable",
                &json!({
                    "maxTotalBufferSize": 10_485_760,
                    "maxResourceBufferSize": 5_242_880
                }),
            );
            tab.cdp_capture_active.set(true);
        }
        Ok(())
    }
    pub fn disable_cdp_capture(&self, id: &str) -> Result<(), String> {
        let tab = self.tab(id)?;
        tab.auto_capture_bodies.set(false);
        if tab.cdp_capture_active.replace(false)
            && let Ok(view) = tab.view()
        {
            fire_cdp(&view, "Runtime.disable", &json!({}));
            fire_cdp(&view, "Network.disable", &json!({}));
        }
        Ok(())
    }
    pub fn cdp_capture_state(&self, id: &str) -> Result<(bool, bool), String> {
        let tab = self.tab(id)?;
        Ok((tab.cdp_capture_active.get(), tab.auto_capture_bodies.get()))
    }
    pub fn reset_trace(&self, id: &str) -> Result<(), String> {
        self.ensure_cdp_receivers(id)?;
        self.tab(id)?.cdp.borrow_mut().reset_trace();
        Ok(())
    }
    pub fn drain_trace(&self, id: &str) -> Result<TraceDrain, String> {
        Ok(self.tab(id)?.cdp.borrow_mut().drain_trace())
    }
    pub fn is_trace_complete(&self, id: &str) -> Result<bool, String> {
        Ok(self.tab(id)?.cdp.borrow().is_trace_complete())
    }
    pub fn set_fetch_rule(&self, id: &str, rule: FetchRule) -> Result<(), String> {
        self.ensure_cdp_receivers(id)?;
        self.tab(id)?.cdp.borrow_mut().set_fetch_rule(rule);
        Ok(())
    }
    pub fn clear_fetch_rule(&self, id: &str) -> Result<u64, String> {
        Ok(self.tab(id)?.cdp.borrow_mut().clear_fetch_rule())
    }
    pub fn console_logs(&self, id: &str, clear: bool) -> Result<Vec<ConsoleEntry>, String> {
        Ok(self.tab(id)?.cdp.borrow_mut().console_snapshot(clear))
    }
    pub fn network_logs(&self, id: &str, clear: bool) -> Result<Vec<NetworkEntry>, String> {
        Ok(self.tab(id)?.cdp.borrow_mut().network_snapshot(clear))
    }
}

impl CdpTransport for EngineHost {
    fn call(
        &self,
        tab_id: &str,
        method: &str,
        params: &serde_json::Value,
        reply: CdpReply,
    ) -> Result<(), String> {
        if method.is_empty() || method.contains('\0') || !params.is_object() {
            return Err("invalid CDP request".into());
        }
        let view = self.tab(tab_id)?.view()?;
        let callback = wv::CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
            move |status, json| {
                reply(
                    status
                        .map_err(message)
                        .and_then(|()| serde_json::from_str(&json).map_err(message)),
                );
                Ok(())
            },
        ));
        unsafe {
            view.CallDevToolsProtocolMethod(
                &HSTRING::from(method),
                &HSTRING::from(params.to_string()),
                &callback,
            )
            .map_err(message)
        }
    }
}

fn read_text(get: impl FnOnce(*mut PWSTR) -> WinResult<()>) -> WinResult<String> {
    let mut text = PWSTR::null();
    get(&mut text)?;
    Ok(wv::take_pwstr(text))
}

struct Observer {
    id: String,
    emit: Emit,
    navigation: Cell<Option<u64>>,
    requested: RefCell<String>,
}

impl Observer {
    fn update(&self, view: &ICoreWebView2, visit: bool) -> WinResult<()> {
        unsafe {
            let mut url = read_text(|p| view.Source(p))?;
            // A newly created child can report about:blank before its first commit.
            // A direct download can also finish without committing any document.
            if !web_url(&url) {
                if visit || self.navigation.get().is_some() {
                    return Ok(());
                }
                url = self.requested.borrow().clone();
                if url.is_empty() {
                    return Ok(());
                }
            }
            let mut back = BOOL::default();
            let mut forward = BOOL::default();
            view.CanGoBack(&mut back)?;
            view.CanGoForward(&mut forward)?;
            let favicon_url = view
                .cast::<ICoreWebView2_15>()
                .ok()
                .and_then(|v| read_text(|p| v.FaviconUri(p)).ok())
                .filter(|url| web_url(url));
            let (audible, muted) = view
                .cast::<ICoreWebView2_8>()
                .ok()
                .map(|v8| {
                    let mut playing = BOOL::default();
                    let mut is_muted = BOOL::default();
                    let _ = v8.IsDocumentPlayingAudio(&mut playing);
                    let _ = v8.IsMuted(&mut is_muted);
                    (playing.as_bool(), is_muted.as_bool())
                })
                .unwrap_or((false, false));
            (self.emit)(EngineEvent::Tab(
                TabInfo {
                    id: self.id.clone(),
                    title: read_text(|p| view.DocumentTitle(p))?,
                    url: Some(url),
                    loading: self.navigation.get().is_some(),
                    can_go_back: back.as_bool(),
                    can_go_forward: forward.as_bool(),
                    favicon_url,
                    audible,
                    muted,
                    kind: "web".into(),
                },
                visit,
            ));
        }
        Ok(())
    }
}

fn resource_type(context: COREWEBVIEW2_WEB_RESOURCE_CONTEXT, dest: &str) -> &'static str {
    match context {
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT if matches!(dest, "iframe" | "frame") => {
            "sub_frame"
        }
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => "document",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => "script",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => "image",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => "stylesheet",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST
        | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH => "xmlhttprequest",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => "media",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => "font",
        _ => "other",
    }
}

fn filter_requests(
    view: &ICoreWebView2,
    env: ICoreWebView2Environment,
    blocker: Arc<BlockerEngine>,
) -> WinResult<()> {
    unsafe {
        view.AddWebResourceRequestedFilter(w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
        view.add_WebResourceRequested(
            &wv::WebResourceRequestedEventHandler::create(Box::new(move |view, args| {
                let (Some(view), Some(args)) = (view, args) else {
                    return Ok(());
                };
                if !blocker.is_enabled() {
                    return Ok(());
                }
                let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL;
                args.ResourceContext(&mut context)?;
                let request = args.Request()?;
                // WebView2 groups frame and top-level loads. Preserve ambiguous documents.
                let dest = if context == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT {
                    read_text(|p| request.Headers()?.GetHeader(w!("Sec-Fetch-Dest"), p))
                        .unwrap_or_default()
                } else {
                    String::new()
                };
                let kind = resource_type(context, &dest);
                if kind == "document" {
                    return Ok(());
                }
                let uri = read_text(|p| request.Uri(p))?;
                let source = read_text(|p| view.Source(p))?;
                if blocker.should_block(&uri, &source, kind) {
                    let resp = env.CreateWebResourceResponse(None, 403, w!("Blocked"), w!(""))?;
                    args.SetResponse(&resp)?;
                }
                Ok(())
            })),
            &mut 0,
        )
    }
}

fn observe(
    view: &ICoreWebView2,
    id: &str,
    emit: &Emit,
    blocker: Arc<BlockerEngine>,
) -> WinResult<()> {
    let obs = Rc::new(Observer {
        id: id.to_owned(),
        emit: emit.clone(),
        navigation: Cell::new(None),
        requested: RefCell::new(String::new()),
    });
    // Handlers use their sender instead of retaining the view (no COM cycles).
    unsafe {
        // Registration is asynchronous and can miss the current document.
        let pending = Rc::new(RefCell::new(None::<(u64, HSTRING)>));
        let fallback = pending.clone();
        let enabled = blocker.clone();
        view.cast::<ICoreWebView2_2>()?.add_DOMContentLoaded(
            &wv::DOMContentLoadedEventHandler::create(Box::new(move |view, args| {
                if let (Some(view), Some(args)) = (view, args) {
                    let mut id = 0;
                    args.NavigationId(&mut id)?;
                    let script = fallback.borrow_mut().take_if(|(nav, _)| *nav == id);
                    if let Some((_, script)) = script
                        && enabled.is_enabled()
                    {
                        view.ExecuteScript(&script, None)?;
                    }
                }
                Ok(())
            })),
            &mut 0,
        )?;
        let starting = obs.clone();
        let script_id = Rc::new(RefCell::new(None::<String>));
        let generation = Rc::new(Cell::new(0u64));
        view.add_NavigationStarting(
            &wv::NavigationStartingEventHandler::create(Box::new(move |view, args| {
                if let (Some(view), Some(args)) = (view, args) {
                    let url = read_text(|p| args.Uri(p))?;
                    if !web_url(&url) {
                        return args.SetCancel(true);
                    }
                    let mut id = 0;
                    args.NavigationId(&mut id)?;
                    pending.take();
                    let epoch = generation.get().wrapping_add(1);
                    generation.set(epoch);
                    if let Some(previous) = script_id.take() {
                        view.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(previous))?;
                    }
                    if let Some(script) = blocker.document_start_script(&url) {
                        let current = generation.clone();
                        let registered = script_id.clone();
                        let owner = view.clone();
                        let done = wv::AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(
                            Box::new(move |status, key| {
                                status?;
                                if current.get() == epoch {
                                    registered.replace(Some(key));
                                } else {
                                    owner.RemoveScriptToExecuteOnDocumentCreated(
                                        &HSTRING::from(key),
                                    )?;
                                }
                                Ok(())
                            }),
                        );
                        // Registrations also run in child frames and may finish during a redirect.
                        let target =
                            serde_json::to_string(&url).map_err(|_| Error::from(E_FAIL))?;
                        let guarded = format!(
                            "if (window === top && location.href === {target} && !window.__zeusBlockerInstalled) {{ window.__zeusBlockerInstalled = true;\n{script}\n}}"
                        );
                        let script = HSTRING::from(guarded);
                        pending.replace(Some((id, script.clone())));
                        view.AddScriptToExecuteOnDocumentCreated(&script, &done)?;
                    }
                    starting.requested.replace(url);
                    starting.navigation.set(Some(id));
                    starting.update(&view, false)?;
                }
                Ok(())
            })),
            &mut 0,
        )?;
        let completed = obs.clone();
        view.add_NavigationCompleted(
            &wv::NavigationCompletedEventHandler::create(Box::new(move |view, args| {
                if let (Some(view), Some(args)) = (view, args) {
                    let mut id = 0;
                    args.NavigationId(&mut id)?;
                    if completed.navigation.get() == Some(id) {
                        completed.navigation.set(None);
                        let mut success = BOOL::default();
                        args.IsSuccess(&mut success)?;
                        completed.update(&view, success.as_bool())?;
                    }
                }
                Ok(())
            })),
            &mut 0,
        )?;
        macro_rules! refresh {
            ($view:expr, $event:ident, $handler:ident) => {{
                let observer = obs.clone();
                $view.$event(
                    &wv::$handler::create(Box::new(move |view, _| {
                        if let Some(view) = view {
                            observer.update(&view, false)?;
                        }
                        Ok(())
                    })),
                    &mut 0,
                )?;
            }};
        }
        refresh!(view, add_SourceChanged, SourceChangedEventHandler);
        refresh!(view, add_HistoryChanged, HistoryChangedEventHandler);
        refresh!(
            view,
            add_DocumentTitleChanged,
            DocumentTitleChangedEventHandler
        );
        if let Ok(v) = view.cast::<ICoreWebView2_15>() {
            refresh!(v, add_FaviconChanged, FaviconChangedEventHandler);
        }
        let fullscreen = obs.clone();
        view.add_ContainsFullScreenElementChanged(
            &wv::ContainsFullScreenElementChangedEventHandler::create(Box::new(move |view, _| {
                if let Some(view) = view {
                    let mut full = BOOL::default();
                    view.ContainsFullScreenElement(&mut full)?;
                    (fullscreen.emit)(EngineEvent::Fullscreen(
                        fullscreen.id.clone(),
                        full.as_bool(),
                    ));
                }
                Ok(())
            })),
            &mut 0,
        )?;
        view.add_NewWindowRequested(
            &wv::NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    args.SetHandled(true)?;
                    let mut initiated = BOOL::default();
                    args.IsUserInitiated(&mut initiated)?;
                    let url = read_text(|p| args.Uri(p))?;
                    if initiated.as_bool() && web_url(&url) {
                        (obs.emit)(EngineEvent::NewTab(url));
                    }
                }
                Ok(())
            })),
            &mut 0,
        )?;
    }
    Ok(())
}

fn safe_leaf(proposed: &str) -> &str {
    let leaf = proposed
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or_default()
        .trim_end_matches([' ', '.']);
    let device = leaf
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let reserved = matches!(
        device.as_str(),
        "NUL" | "CON" | "PRN" | "AUX" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|prefix| {
        device.strip_prefix(prefix).is_some_and(|digit| {
            digit.chars().count() == 1
                && digit.contains(|c: char| c.is_ascii_digit() || "¹²³".contains(c))
        })
    });
    if leaf.is_empty()
        || reserved
        || leaf.encode_utf16().count() > 220
        || leaf.contains([':', '<', '>', '"', '|', '?', '*'])
        || leaf.contains(char::is_control)
        || leaf.contains(|c| matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
    {
        "download"
    } else {
        leaf
    }
}

fn destination(
    directory: &Path,
    suggested: &str,
    taken: impl Fn(&Path) -> bool,
) -> WinResult<PathBuf> {
    let name = safe_leaf(suggested);
    let (stem, extension) = match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name, ""),
    };
    // Bound synchronous filesystem checks in DownloadStarting even with many duplicates.
    for n in 0..=10 {
        let path = match n {
            0 => directory.join(name),
            10 => directory.join(format!("{stem}-{}{extension}", ulid::Ulid::new())),
            _ => directory.join(format!("{stem} ({n}){extension}")),
        };
        if !taken(&path) {
            return Ok(path);
        }
    }
    Err(Error::from(E_FAIL))
}

fn listen_downloads(
    view: &ICoreWebView2,
    downloads: Downloads,
    directory: PathBuf,
    emit: Emit,
) -> WinResult<()> {
    unsafe {
        view.cast::<ICoreWebView2_4>()?.add_DownloadStarting(
            &wv::DownloadStartingEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                // No deferral, prompt, or database work. Fail closed on setup errors.
                args.SetCancel(true)?;
                args.SetHandled(true)?;
                let op = args.DownloadOperation()?;
                let proposed = read_text(|p| args.ResultFilePath(p))?;
                let path = destination(&directory, &proposed, |path| {
                    !matches!(path.symlink_metadata(), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
                    || downloads.borrow().values().any(|(_, active)| {
                        active.to_string_lossy().to_lowercase() == path.to_string_lossy().to_lowercase()
                    })
                })?;
                args.SetResultFilePath(&HSTRING::from(path.as_path()))?;
                let item = DownloadItem {
                    id: ulid::Ulid::new().to_string(),
                    filename: path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
                    url: read_text(|p| op.Uri(p))?,
                    save_path: path.to_string_lossy().into_owned(),
                    received_bytes: 0,
                    total_bytes: None,
                    state: DownloadState::InProgress,
                    started_at: SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64,
                };
                let weak = Rc::downgrade(&downloads);
                let signal = emit.clone();
                let initial = item.clone();
                let update = Rc::new(move |sender: Option<ICoreWebView2DownloadOperation>| -> WinResult<()> {
                    let (Some(sender), Some(active)) = (sender, weak.upgrade()) else { return Ok(()) };
                    if !active.borrow().contains_key(&initial.id) { return Ok(()); }
                    let mut current = initial.clone();
                    let mut state = COREWEBVIEW2_DOWNLOAD_STATE::default();
                    sender.State(&mut state)?;
                    current.state = match state {
                        COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS => DownloadState::InProgress,
                        COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED => DownloadState::Completed,
                        _ => {
                            let mut reason = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
                            if sender.InterruptReason(&mut reason).is_ok()
                                && reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED {
                                DownloadState::Cancelled
                            } else { DownloadState::Failed }
                        }
                    };
                    let (mut received, mut total) = (0, -1);
                    if sender.BytesReceived(&mut received).is_ok() { current.received_bytes = received.max(0) as u64; }
                    if sender.TotalBytesToReceive(&mut total).is_ok() { current.total_bytes = u64::try_from(total).ok(); }
                    if current.state != DownloadState::InProgress {
                        active.borrow_mut().remove(&current.id);
                    }
                    signal(EngineEvent::Download(current));
                    Ok(())
                });
                let bytes = update.clone();
                op.add_BytesReceivedChanged(&wv::BytesReceivedChangedEventHandler::create(
                    Box::new(move |sender, _| bytes(sender))), &mut 0)?;
                let state = update.clone();
                op.add_StateChanged(&wv::StateChangedEventHandler::create(
                    Box::new(move |sender, _| state(sender))), &mut 0)?;
                args.SetCancel(false)?;
                downloads.borrow_mut().insert(item.id.clone(), (op.clone(), path));
                if update(Some(op)).is_err() { emit(EngineEvent::Download(item)); }
                Ok(())
            })), &mut 0)
    }
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn fire_cdp(view: &ICoreWebView2, method: &str, params: &Value) {
    let cb = wv::CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
    unsafe {
        let _ = view.CallDevToolsProtocolMethod(
            &HSTRING::from(method),
            &HSTRING::from(params.to_string()),
            &cb,
        );
    }
}

fn subscribe_cdp_event(
    view: &ICoreWebView2,
    event_name: PCWSTR,
    handler: impl Fn(ICoreWebView2, Value) + 'static,
) -> WinResult<()> {
    unsafe {
        let receiver = view.GetDevToolsProtocolEventReceiver(event_name)?;
        receiver.add_DevToolsProtocolEventReceived(
            &wv::DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |sender, args| {
                let (Some(sender), Some(args)) = (sender, args) else {
                    return Ok(());
                };
                if let Ok(raw) = read_text(|p| args.ParameterObjectAsJson(p))
                    && let Ok(parsed) = serde_json::from_str::<Value>(&raw)
                {
                    handler(sender, parsed);
                }
                Ok(())
            })),
            &mut 0,
        )
    }
}

fn attach_cdp_events(
    view: &ICoreWebView2,
    buffers: Rc<RefCell<CdpTabBuffers>>,
    auto_capture_bodies: Rc<Cell<bool>>,
) -> WinResult<()> {
    // 1. Tracing.dataCollected + Tracing.tracingComplete
    {
        let buf = buffers.clone();
        subscribe_cdp_event(view, w!("Tracing.dataCollected"), move |_, payload| {
            if let Some(items) = payload.get("value").and_then(Value::as_array) {
                buf.borrow_mut().on_trace_data(items.clone());
            }
        })?;
    }
    {
        let buf = buffers.clone();
        subscribe_cdp_event(view, w!("Tracing.tracingComplete"), move |_, _| {
            buf.borrow_mut().on_trace_complete();
        })?;
    }

    // 2. Fetch.requestPaused (guaranteed to resolve every paused request)
    {
        let buf = buffers.clone();
        subscribe_cdp_event(view, w!("Fetch.requestPaused"), move |sender, payload| {
            let Some(request_id) = payload.get("requestId").and_then(Value::as_str) else {
                return;
            };
            let url = payload
                .get("request")
                .and_then(|r| r.get("url"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let matched = buf.borrow_mut().match_fetch_rule(url);
            match matched {
                Some(rule) if rule.block => {
                    fire_cdp(
                        &sender,
                        "Fetch.failRequest",
                        &json!({"requestId": request_id, "errorReason": "BlockedByClient"}),
                    );
                }
                Some(rule)
                    if rule.override_status.is_some() || rule.override_body_base64.is_some() =>
                {
                    let mut params = json!({
                        "requestId": request_id,
                        "responseCode": rule.override_status.unwrap_or(200),
                    });
                    if let Some(body) = rule.override_body_base64 {
                        params["body"] = json!(body);
                    }
                    fire_cdp(&sender, "Fetch.fulfillRequest", &params);
                }
                _ => {
                    fire_cdp(
                        &sender,
                        "Fetch.continueRequest",
                        &json!({"requestId": request_id}),
                    );
                }
            }
        })?;
    }

    // 3. Runtime.consoleAPICalled
    {
        let buf = buffers.clone();
        subscribe_cdp_event(view, w!("Runtime.consoleAPICalled"), move |_, payload| {
            let level = payload
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("log")
                .to_owned();
            let text = payload
                .get("args")
                .and_then(Value::as_array)
                .map(|args| {
                    args.iter()
                        .filter_map(|a| {
                            a.get("value")
                                .map(|v| match v {
                                    Value::String(s) => s.clone(),
                                    other => other.to_string(),
                                })
                                .or_else(|| {
                                    a.get("description").and_then(Value::as_str).map(String::from)
                                })
                        })
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .unwrap_or_default();
            let frame = payload
                .get("stackTrace")
                .and_then(|s| s.get("callFrames"))
                .and_then(Value::as_array)
                .and_then(|f| f.first());
            let url = frame
                .and_then(|f| f.get("url"))
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(String::from);
            let line = frame.and_then(|f| f.get("lineNumber")).and_then(Value::as_u64);
            buf.borrow_mut().push_console(ConsoleEntry {
                epoch_ms: now_epoch_ms(),
                level,
                text,
                url,
                line,
            });
        })?;
    }

    // 4. Network.* continuous accumulation + bounded response body capture
    {
        let buf = buffers.clone();
        subscribe_cdp_event(view, w!("Network.requestWillBeSent"), move |_, payload| {
            let Some(request_id) = payload.get("requestId").and_then(Value::as_str) else {
                return;
            };
            let req = &payload["request"];
            let url = req.get("url").and_then(Value::as_str).unwrap_or("").to_owned();
            let method = req
                .get("method")
                .and_then(Value::as_str)
                .unwrap_or("GET")
                .to_owned();
            let resource_type = payload
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("Other")
                .to_owned();
            let headers = req.get("headers").cloned().unwrap_or(Value::Null);
            buf.borrow_mut().on_network_request(
                now_epoch_ms(),
                request_id.to_owned(),
                url,
                method,
                resource_type,
                headers,
            );
        })?;
    }
    {
        let buf = buffers.clone();
        subscribe_cdp_event(view, w!("Network.responseReceived"), move |_, payload| {
            let Some(request_id) = payload.get("requestId").and_then(Value::as_str) else {
                return;
            };
            let resp = &payload["response"];
            let status = resp.get("status").and_then(Value::as_u64).unwrap_or(0) as u16;
            let mime = resp
                .get("mimeType")
                .and_then(Value::as_str)
                .map(String::from);
            let headers = resp.get("headers").cloned().unwrap_or(Value::Null);
            buf.borrow_mut()
                .on_network_response(request_id, status, mime, headers);
        })?;
    }
    {
        let buf = buffers.clone();
        subscribe_cdp_event(view, w!("Network.loadingFailed"), move |_, payload| {
            let Some(request_id) = payload.get("requestId").and_then(Value::as_str) else {
                return;
            };
            let error_text = payload
                .get("errorText")
                .and_then(Value::as_str)
                .unwrap_or("failed")
                .to_owned();
            buf.borrow_mut().on_network_failed(request_id, error_text);
        })?;
    }
    {
        let buf = buffers.clone();
        subscribe_cdp_event(view, w!("Network.loadingFinished"), move |sender, payload| {
            if !auto_capture_bodies.get() {
                return;
            }
            let Some(request_id) = payload.get("requestId").and_then(Value::as_str) else {
                return;
            };
            if !buf.borrow().should_fetch_body(request_id) {
                return;
            }
            let req_id = request_id.to_owned();
            let buf_cb = buf.clone();
            let cb = wv::CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
                move |status, raw| {
                    if status.is_ok()
                        && let Ok(parsed) = serde_json::from_str::<Value>(&raw)
                        && let Some(body) = parsed.get("body").and_then(Value::as_str)
                    {
                        buf_cb.borrow_mut().set_network_body(&req_id, body.to_owned());
                    }
                    Ok(())
                },
            ));
            unsafe {
                let _ = sender.CallDevToolsProtocolMethod(
                    w!("Network.getResponseBody"),
                    &HSTRING::from(json!({"requestId": request_id}).to_string()),
                    &cb,
                );
            }
        })?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_explicit_frame_destinations_are_filterable_documents() {
        let document = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT;
        for dest in ["", "document", "unknown"] {
            assert_eq!(resource_type(document, dest), "document");
        }
        for dest in ["iframe", "frame"] {
            assert_eq!(resource_type(document, dest), "sub_frame");
        }
        assert_eq!(
            resource_type(COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH, ""),
            "xmlhttprequest"
        );
        assert_eq!(
            resource_type(COREWEBVIEW2_WEB_RESOURCE_CONTEXT_OTHER, ""),
            "other"
        );
    }

    #[test]
    fn prevents_escaped_names_devices_and_alternate_streams() {
        assert_eq!(safe_leaf(r"C:\untrusted\..\file.zip"), "file.zip");
        for name in [
            "..",
            "NUL.txt",
            "com2",
            "LPT¹.pdf",
            "test:stream",
            "a*.html",
            "doc\u{202e}fdp.exe",
        ] {
            assert_eq!(safe_leaf(name), "download");
        }
    }

    #[test]
    fn preserves_extension_on_collision() {
        let dir = Path::new(r"C:\Users\user\Downloads");
        let path = destination(dir, "archive.tar.gz", |p| p == dir.join("archive.tar.gz")).unwrap();
        assert_eq!(path, dir.join("archive.tar (1).gz"));
    }
}
