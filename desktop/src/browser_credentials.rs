//! Privileged browser credential capabilities and Zeus autofill settings.
//!
//! Password AutoFill remains owned by the native web engine. This module owns
//! the privileged-chrome visibility boundary for system credential
//! integration and browser-level passkey authorization. Windows WebView2
//! autosave is exposed separately by the focused-profile browsing-data IPC.

#[cfg(target_os = "macos")]
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use tauri::{Manager as _, WebviewWindow};
use tauri_specta::Event;
use zephium_account::zeus_autofill;
use zephium_app::Handle;
use zephium_core::ids::ProfileId;
use zephium_ipc::{ProfileKindView, ProfilesView};

use crate::{authorize, shutdown_started, CallerPolicy};
#[cfg(target_os = "macos")]
use crate::{emit_to_privileged, MAIN_LABEL};

#[cfg(target_os = "macos")]
const EVENT_BROWSER_CREDENTIAL_CAPABILITY: &str = "zephium:browser-credential-capability";
#[cfg(target_os = "macos")]
static PASSKEY_AUTHORIZATION_REQUEST_PENDING: AtomicBool = AtomicBool::new(false);

#[derive(Serialize, Deserialize, specta::Type)]
pub(crate) struct SavedLoginView {
    pub id: String,
    pub origin: String,
    pub username: String,
    #[specta(type = f64)]
    pub updated_epoch_ms: u64,
}

impl From<zeus_autofill::SavedLoginSummary> for SavedLoginView {
    fn from(login: zeus_autofill::SavedLoginSummary) -> Self {
        Self {
            id: login.id,
            origin: login.origin,
            username: login.username,
            updated_epoch_ms: login.updated_epoch_ms,
        }
    }
}

#[derive(Serialize, Deserialize, specta::Type)]
pub(crate) struct QuickFillContactView {
    pub email: String,
    pub phone: String,
    #[specta(type = f64)]
    pub updated_epoch_ms: u64,
}

impl From<zeus_autofill::QuickFillContact> for QuickFillContactView {
    fn from(contact: zeus_autofill::QuickFillContact) -> Self {
        Self {
            email: contact.email,
            phone: contact.phone,
            updated_epoch_ms: contact.updated_epoch_ms,
        }
    }
}

fn validate_autofill_profile(profile_id: &str, profiles: &ProfilesView) -> Result<(), String> {
    if profiles.private
        || !ProfileId::parse(profile_id).is_some_and(|id| id.to_string() == profile_id)
        || !profiles.profiles.iter().any(|profile| {
            profile.id == profile_id
                && matches!(
                    profile.kind,
                    ProfileKindView::Default | ProfileKindView::Named
                )
        })
    {
        return Err("Invalid autofill profile".into());
    }
    Ok(())
}

async fn with_autofill_profile<T: Send + 'static>(
    caller: WebviewWindow,
    command: &'static str,
    profile_id: String,
    operation: impl FnOnce(&str) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    if !authorize(&caller, CallerPolicy::Main, command) || shutdown_started(caller.app_handle()) {
        return Err("Autofill unavailable".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let app = caller.app_handle();
        let profiles = app
            .state::<Handle>()
            .profiles()
            .recv_timeout(std::time::Duration::from_secs(2))
            .ok()
            .flatten()
            .ok_or("Autofill profiles unavailable")?;
        validate_autofill_profile(&profile_id, &profiles)?;
        if shutdown_started(app) {
            return Err("Autofill unavailable".into());
        }
        operation(&profile_id)
    })
    .await
    .map_err(|_| "Autofill operation unavailable".to_owned())?
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn zeus_autofill_list_logins(
    caller: WebviewWindow,
    profile_id: String,
) -> Result<Vec<SavedLoginView>, String> {
    with_autofill_profile(
        caller,
        "zeus_autofill_list_logins",
        profile_id,
        move |profile| {
            zeus_autofill::list_logins(profile)
                .map(|logins| logins.into_iter().map(Into::into).collect())
                .map_err(|error| format!("Autofill vault: {error:?}"))
        },
    )
    .await
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn zeus_autofill_save_login(
    caller: WebviewWindow,
    profile_id: String,
    origin: String,
    username: String,
    password: String,
) -> Result<SavedLoginView, String> {
    with_autofill_profile(
        caller,
        "zeus_autofill_save_login",
        profile_id,
        move |profile| {
            zeus_autofill::save_login(profile, &origin, &username, &password)
                .map(Into::into)
                .map_err(|error| format!("Autofill vault: {error:?}"))
        },
    )
    .await
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn zeus_autofill_delete_login(
    caller: WebviewWindow,
    profile_id: String,
    entry_id: String,
) -> Result<(), String> {
    with_autofill_profile(
        caller,
        "zeus_autofill_delete_login",
        profile_id,
        move |profile| {
            zeus_autofill::delete_login(profile, &entry_id)
                .map_err(|error| format!("Autofill vault: {error:?}"))
        },
    )
    .await
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn zeus_autofill_clear_logins(
    caller: WebviewWindow,
    profile_id: String,
) -> Result<u32, String> {
    with_autofill_profile(
        caller,
        "zeus_autofill_clear_logins",
        profile_id,
        move |profile| {
            zeus_autofill::clear_profile_logins(profile)
                .map_err(|error| format!("Autofill vault: {error:?}"))
                .and_then(|count| {
                    u32::try_from(count).map_err(|_| "Too many saved logins".to_owned())
                })
        },
    )
    .await
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn zeus_autofill_get_contact(
    caller: WebviewWindow,
    profile_id: String,
) -> Result<Option<QuickFillContactView>, String> {
    with_autofill_profile(
        caller,
        "zeus_autofill_get_contact",
        profile_id,
        move |profile| {
            zeus_autofill::get_contact(profile)
                .map(|contact| contact.map(Into::into))
                .map_err(|error| format!("Autofill vault: {error:?}"))
        },
    )
    .await
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn zeus_autofill_save_contact(
    caller: WebviewWindow,
    profile_id: String,
    email: String,
    phone: String,
) -> Result<QuickFillContactView, String> {
    with_autofill_profile(
        caller,
        "zeus_autofill_save_contact",
        profile_id,
        move |profile| {
            zeus_autofill::save_contact(profile, &email, &phone)
                .map(Into::into)
                .map_err(|error| format!("Autofill vault: {error:?}"))
        },
    )
    .await
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn zeus_autofill_clear_contact(
    caller: WebviewWindow,
    profile_id: String,
) -> Result<(), String> {
    with_autofill_profile(
        caller,
        "zeus_autofill_clear_contact",
        profile_id,
        move |profile| {
            zeus_autofill::clear_contact(profile)
                .map_err(|error| format!("Autofill vault: {error:?}"))
        },
    )
    .await
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Event)]
pub(crate) struct BrowserCredentialCapabilityChanged(BrowserCredentialCapabilityView);

#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
enum BrowserPasskeyAuthorizationView {
    Authorized,
    Denied,
    NotDetermined,
    EntitlementRequired,
    Unknown,
    Unavailable,
    Unsupported,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type)]
pub(crate) struct BrowserCredentialCapabilityView {
    system_password_autofill: bool,
    passkey_authorization: BrowserPasskeyAuthorizationView,
    can_request_passkey_authorization: bool,
}

#[cfg(target_os = "macos")]
fn capability_view() -> BrowserCredentialCapabilityView {
    capability_view_from_state(zephium_engine::macos_passkey_authorization_state())
}

#[cfg(target_os = "macos")]
fn capability_view_from_state(
    state: zephium_engine::MacosPasskeyAuthorizationState,
) -> BrowserCredentialCapabilityView {
    let passkey_authorization = match state {
        zephium_engine::MacosPasskeyAuthorizationState::Authorized => {
            BrowserPasskeyAuthorizationView::Authorized
        }
        zephium_engine::MacosPasskeyAuthorizationState::Denied => {
            BrowserPasskeyAuthorizationView::Denied
        }
        zephium_engine::MacosPasskeyAuthorizationState::NotDetermined => {
            BrowserPasskeyAuthorizationView::NotDetermined
        }
        zephium_engine::MacosPasskeyAuthorizationState::EntitlementRequired => {
            BrowserPasskeyAuthorizationView::EntitlementRequired
        }
        zephium_engine::MacosPasskeyAuthorizationState::Unknown => {
            BrowserPasskeyAuthorizationView::Unknown
        }
        zephium_engine::MacosPasskeyAuthorizationState::Unavailable => {
            BrowserPasskeyAuthorizationView::Unavailable
        }
    };
    if !matches!(
        passkey_authorization,
        BrowserPasskeyAuthorizationView::NotDetermined
    ) {
        PASSKEY_AUTHORIZATION_REQUEST_PENDING.store(false, Ordering::Release);
    }
    BrowserCredentialCapabilityView {
        system_password_autofill: true,
        passkey_authorization,
        can_request_passkey_authorization: matches!(
            passkey_authorization,
            BrowserPasskeyAuthorizationView::NotDetermined
        ),
    }
}

#[cfg(not(target_os = "macos"))]
const fn capability_view() -> BrowserCredentialCapabilityView {
    BrowserCredentialCapabilityView {
        system_password_autofill: false,
        passkey_authorization: BrowserPasskeyAuthorizationView::Unsupported,
        can_request_passkey_authorization: false,
    }
}

/// Reads only platform capability state. It never enumerates credentials,
/// relying parties, or extension-owned vault data and never opens native UI.
#[tauri::command]
#[specta::specta]
pub(crate) fn browser_credential_capability(
    caller: WebviewWindow,
) -> BrowserCredentialCapabilityView {
    if !authorize(&caller, CallerPolicy::Main, "browser_credential_capability") {
        return BrowserCredentialCapabilityView {
            system_password_autofill: false,
            passkey_authorization: BrowserPasskeyAuthorizationView::Unavailable,
            can_request_passkey_authorization: false,
        };
    }
    capability_view()
}

/// Admits one user-initiated AuthenticationServices request. Native
/// settlement is projected back only to privileged browser chrome, and a
/// second request cannot overlap the first.
#[tauri::command]
#[specta::specta]
pub(crate) fn browser_passkey_authorization_request(caller: WebviewWindow) -> bool {
    if !authorize(
        &caller,
        CallerPolicy::Main,
        "browser_passkey_authorization_request",
    ) || shutdown_started(caller.app_handle())
    {
        return false;
    }

    #[cfg(not(target_os = "macos"))]
    {
        false
    }

    #[cfg(target_os = "macos")]
    {
        let current = capability_view();
        if !current.can_request_passkey_authorization
            || PASSKEY_AUTHORIZATION_REQUEST_PENDING
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
        {
            return false;
        }
        let app = caller.app_handle().clone();
        let callback_app = app.clone();
        let scheduled = app.run_on_main_thread(move || {
            let completion_app = callback_app.clone();
            let result = zephium_engine::request_macos_passkey_authorization(move |state| {
                PASSKEY_AUTHORIZATION_REQUEST_PENDING.store(false, Ordering::Release);
                let view = capability_view_from_state(state);
                emit_to_privileged(
                    &completion_app,
                    MAIN_LABEL,
                    EVENT_BROWSER_CREDENTIAL_CAPABILITY,
                    &view,
                );
            });
            if result.is_err() {
                PASSKEY_AUTHORIZATION_REQUEST_PENDING.store(false, Ordering::Release);
                let view = BrowserCredentialCapabilityView {
                    system_password_autofill: true,
                    passkey_authorization: BrowserPasskeyAuthorizationView::Unavailable,
                    can_request_passkey_authorization: false,
                };
                emit_to_privileged(
                    &callback_app,
                    MAIN_LABEL,
                    EVENT_BROWSER_CREDENTIAL_CAPABILITY,
                    &view,
                );
            }
        });
        if scheduled.is_err() {
            PASSKEY_AUTHORIZATION_REQUEST_PENDING.store(false, Ordering::Release);
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autofill_accepts_only_known_regular_profiles_outside_private_browsing() {
        let regular = ProfileId::from(1).to_string();
        let private = ProfileId::from(2).to_string();
        let unknown = ProfileId::from(3).to_string();
        let entry = |id, kind| zephium_ipc::ProfileEntryView {
            id,
            kind,
            name: String::new(),
            avatar: zephium_ipc::ProfileAvatarView {
                style: zephium_ipc::ProfileAvatarStyleView::Initials,
                color: 0,
                symbol: 0,
                revision: 0,
            },
        };
        let mut profiles = ProfilesView {
            current: Some(regular.clone()),
            private: false,
            private_tabs: None,
            profiles: vec![
                entry(regular.clone(), ProfileKindView::Default),
                entry(private.clone(), ProfileKindView::Incognito),
            ],
        };

        for rejected in ["", "../profile", "incognito", &private, &unknown] {
            assert!(validate_autofill_profile(rejected, &profiles).is_err());
        }
        assert!(validate_autofill_profile(&regular, &profiles).is_ok());
        profiles.profiles[0].kind = ProfileKindView::Named;
        assert!(validate_autofill_profile(&regular, &profiles).is_ok());
        profiles.private = true;
        assert!(validate_autofill_profile(&regular, &profiles).is_err());
    }

    #[test]
    fn commands_are_main_only_on_demand_and_single_flight() {
        let source = include_str!("browser_credentials.rs");
        let query = source
            .split("fn browser_credential_capability(")
            .nth(1)
            .expect("browser credential query")
            .split("#[tauri::command]")
            .next()
            .expect("bounded browser credential query");
        assert!(query.contains("CallerPolicy::Main"));
        assert!(!query.contains("platformCredentialsForRelyingParty"));

        let request = source
            .split("fn browser_passkey_authorization_request(")
            .nth(1)
            .expect("browser passkey request")
            .split("#[cfg(test)]")
            .next()
            .expect("bounded browser passkey request");
        for required in [
            "CallerPolicy::Main",
            "shutdown_started",
            "PASSKEY_AUTHORIZATION_REQUEST_PENDING",
            "compare_exchange(false, true",
            "run_on_main_thread",
            "request_macos_passkey_authorization",
            "MAIN_LABEL",
            "EVENT_BROWSER_CREDENTIAL_CAPABILITY",
        ] {
            assert!(
                request.contains(required),
                "browser passkey request lost invariant: {required}"
            );
        }
        assert!(!request.contains("platformCredentialsForRelyingParty"));
    }
}
