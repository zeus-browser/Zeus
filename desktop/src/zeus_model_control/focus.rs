//! Focus observation for the single pending native Control confirmation.

use std::cell::RefCell;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

use tauri::{AppHandle, Manager, WebviewWindow};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::{
    GetAncestor, GetForegroundWindow, GetWindow, GetWindowThreadProcessId, InternalGetWindowText,
    EVENT_SYSTEM_FOREGROUND, GA_ROOT, GA_ROOTOWNER, GW_OWNER, WINEVENT_OUTOFCONTEXT,
};

use super::PROBE_TIMEOUT;

thread_local! {
    static PENDING: RefCell<Option<PendingFocus>> = const { RefCell::new(None) };
}

struct PendingFocus {
    hook: HWINEVENTHOOK,
    owner: HWND,
    revoked: Arc<AtomicBool>,
    dialog_title: &'static str,
}

impl Drop for PendingFocus {
    fn drop(&mut self) {
        // SAFETY: registration and removal both run on the Tauri UI thread.
        unsafe {
            let _ = UnhookWinEvent(self.hook);
        }
    }
}

unsafe extern "system" fn foreground_changed(
    hook: HWINEVENTHOOK,
    event: u32,
    foreground: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND {
        let _ = PENDING.try_with(|slot| {
            if let Ok(slot) = slot.try_borrow() {
                if let Some(active) = slot.as_ref().filter(|active| active.hook == hook) {
                    if !same_consent_foreground(active.owner, foreground, active.dialog_title) {
                        active.revoked.store(true, Ordering::Release);
                    }
                }
            }
        });
    }
}

fn same_consent_foreground(owner: HWND, foreground: HWND, dialog_title: &str) -> bool {
    if foreground == owner {
        return true;
    }
    // SAFETY: only reads transient handles and a bounded stack buffer.
    // InternalGetWindowText reads the cached caption without sending an
    // in-process WM_GETTEXT while the dialog's own thread is activating.
    unsafe {
        if foreground.0.is_null() || GetWindow(foreground, GW_OWNER).ok() != Some(owner) {
            return false;
        }
        let mut process = 0;
        if GetWindowThreadProcessId(foreground, Some(&mut process)) == 0
            || process != std::process::id()
        {
            return false;
        }
        let mut title = [0; 64];
        let len = InternalGetWindowText(foreground, &mut title) as usize;
        title
            .get(..len)
            .is_some_and(|title| title.iter().copied().eq(dialog_title.encode_utf16()))
    }
}

pub(crate) fn main_foreground(main: &WebviewWindow) -> bool {
    main.hwnd().is_ok_and(|window| {
        let owner = HWND(window.0);
        // SAFETY: these queries only read opaque HWNDs to compare ancestry.
        unsafe {
            let foreground = GetForegroundWindow();
            !foreground.0.is_null()
                && (foreground == owner
                    || GetAncestor(foreground, GA_ROOT) == owner
                    || GetAncestor(foreground, GA_ROOTOWNER) == owner)
        }
    })
}

pub(super) struct FocusWatch {
    app: AppHandle,
    revoked: Arc<AtomicBool>,
}

impl FocusWatch {
    pub(super) async fn attach(
        main: &WebviewWindow,
        revoked: Arc<AtomicBool>,
        dialog_title: &'static str,
    ) -> Option<Self> {
        let watch = Self {
            app: main.app_handle().clone(),
            revoked,
        };
        let main = main.clone();
        let revoked = watch.revoked.clone();
        let (send, receive) = tokio::sync::oneshot::channel();
        watch
            .app
            .run_on_main_thread(move || {
                let ready = PENDING.with(|slot| {
                    let Ok(owner) = main.hwnd() else {
                        return false;
                    };
                    let mut slot = slot.borrow_mut();
                    if slot.is_some() || revoked.load(Ordering::Acquire) || !main_foreground(&main)
                    {
                        return false;
                    }
                    // SAFETY: an out-of-context hook is delivered on this
                    // message-loop thread. The callback only fences this Watch.
                    let hook = unsafe {
                        SetWinEventHook(
                            EVENT_SYSTEM_FOREGROUND,
                            EVENT_SYSTEM_FOREGROUND,
                            None,
                            Some(foreground_changed),
                            0,
                            0,
                            WINEVENT_OUTOFCONTEXT,
                        )
                    };
                    if hook.is_invalid() {
                        return false;
                    }
                    *slot = Some(PendingFocus {
                        hook,
                        owner: HWND(owner.0),
                        revoked,
                        dialog_title,
                    });
                    true
                });
                let _ = send.send(ready);
            })
            .ok()?;
        matches!(
            tokio::time::timeout(PROBE_TIMEOUT, receive).await,
            Ok(Ok(true))
        )
        .then_some(watch)
    }
}

impl Drop for FocusWatch {
    fn drop(&mut self) {
        let revoked = self.revoked.clone();
        let _ = self.app.run_on_main_thread(move || {
            PENDING.with(|slot| {
                let mut slot = slot.borrow_mut();
                if slot
                    .as_ref()
                    .is_some_and(|active| Arc::ptr_eq(&active.revoked, &revoked))
                {
                    slot.take();
                }
            });
        });
    }
}
