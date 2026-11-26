//! Compatibility findings from what an extension declares in its manifest.
//! The legacy install warning projection still uses up-front declarations.

use serde_json::Value;

use crate::manifest::{Background, Manifest};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Macos,
    Windows,
}

const MAC: u8 = 1;
const WIN: u8 = 2;
const BOTH: u8 = MAC | WIN;

enum Uses {
    /// An API permission; a trailing `.` matches the whole family.
    Permission(&'static str),
    /// A dotted path into the manifest.
    Key(&'static str),
}
use Uses::{Key, Permission};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowsMv3Feature {
    SidePanel,
    DevToolsPanel,
    NewTabOverride,
    HistoryOverride,
    BookmarksOverride,
    NativeMessaging,
    DeclarativeNetRequest,
    DeclarativeNetRequestWithHostAccess,
    ActiveTab,
    ClassicServiceWorker,
    ModuleServiceWorker,
    OtherPermission(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowsMv3Declaration {
    ManifestKey,
    RequiredPermission,
    OptionalPermission,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowsMv3Status {
    KnownUnsupported,
    /// Zephium transforms this declaration in its package preparation path.
    /// For network permissions and activeTab this is limited to site access.
    SourcePreparedNotTested,
    /// No local compatibility preparation or runtime result is claimed.
    NotTested,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowsMv3Finding {
    pub feature: WindowsMv3Feature,
    pub declaration: WindowsMv3Declaration,
    pub status: WindowsMv3Status,
}

const WINDOWS_GAPS: &[(&[Uses], WindowsMv3Feature, &str, u8)] = &[
    (
        &[Permission("sidePanel"), Key("side_panel")],
        WindowsMv3Feature::SidePanel,
        "Can't show its side panel",
        BOTH,
    ),
    (
        &[Key("devtools_page")],
        WindowsMv3Feature::DevToolsPanel,
        "Developer tools panels aren't available",
        BOTH,
    ),
    (
        &[Key("chrome_url_overrides.newtab")],
        WindowsMv3Feature::NewTabOverride,
        "Can't replace the new tab page",
        BOTH,
    ),
    (
        &[Key("chrome_url_overrides.history")],
        WindowsMv3Feature::HistoryOverride,
        "Can't replace the history page",
        BOTH,
    ),
    (
        &[Key("chrome_url_overrides.bookmarks")],
        WindowsMv3Feature::BookmarksOverride,
        "Can't replace the bookmarks page",
        BOTH,
    ),
    (
        &[Permission("nativeMessaging")],
        WindowsMv3Feature::NativeMessaging,
        "Can't talk to apps on your computer (native messaging)",
        WIN,
    ),
];

/// The remaining limits are specific to the macOS compatibility runtime.
const MAC_GAPS: &[(&[Uses], &str, u8)] = &[
    (
        &[Permission("webRequestBlocking")],
        "Can't block requests the old way (webRequestBlocking)",
        MAC,
    ),
    (&[Permission("tabGroups")], "Can't manage tab groups", MAC),
    (
        &[Permission("readingList")],
        "Can't use the reading list",
        MAC,
    ),
    (&[Permission("userScripts")], "Can't run user scripts", MAC),
    (
        &[Permission("debugger")],
        "Can't use the page debugger",
        MAC,
    ),
    (&[Permission("proxy")], "Can't change proxy settings", MAC),
    (
        &[Permission("tts"), Permission("ttsEngine")],
        "Can't use text to speech",
        MAC,
    ),
    (
        &[Permission("fontSettings")],
        "Can't change font settings",
        MAC,
    ),
    (
        &[Permission("search")],
        "Can't search with the browser's search engine",
        MAC,
    ),
    (
        &[Permission("pageCapture")],
        "Can't save pages as MHTML",
        MAC,
    ),
    (
        &[Permission("desktopCapture")],
        "Can't capture your screen",
        MAC,
    ),
    (&[Permission("geolocation")], "Can't use your location", MAC),
    (&[Permission("gcm")], "Can't receive push messages", MAC),
    (
        &[Permission("management")],
        "Can't see or manage other extensions",
        MAC,
    ),
    (
        &[Permission("privacy")],
        "Can only change password and autofill privacy settings",
        MAC,
    ),
    (
        &[Key("oauth2")],
        "Can't sign in with a Google account (identity.getAuthToken)",
        MAC,
    ),
    (
        &[Permission("enterprise.")],
        "Enterprise features aren't available",
        MAC,
    ),
    (
        &[Permission("system.")],
        "Can't read system information",
        MAC,
    ),
];

/// The limitations of running `manifest` on `platform`. `permissions` are
/// the API permissions it asks for up front.
pub fn limitations(manifest: &Manifest, permissions: &[String], platform: Platform) -> Vec<String> {
    let bit = match platform {
        Platform::Macos => MAC,
        Platform::Windows => WIN,
    };
    WINDOWS_GAPS
        .iter()
        .map(|(uses, _, text, platforms)| (uses, text, platforms))
        .chain(
            MAC_GAPS
                .iter()
                .map(|(uses, text, platforms)| (uses, text, platforms)),
        )
        .filter(|(uses, _, platforms)| {
            **platforms & bit != 0
                && uses.iter().any(|used| match used {
                    Permission(name) => permissions
                        .iter()
                        .any(|permission| permission_matches(name, permission)),
                    Key(path) => declares(manifest.raw(), path),
                })
        })
        .map(|(_, text, _)| (*text).to_owned())
        .collect()
}

/// Source assessment of Windows MV3 declarations, without running an extension.
/// Each declaration is reported once per origin. An empty result gives no
/// runtime guarantee. Manifests outside MV3 are outside this report.
pub fn windows_mv3_compatibility(manifest: &Manifest) -> Option<Vec<WindowsMv3Finding>> {
    use WindowsMv3Declaration::*;
    use WindowsMv3Feature::*;
    use WindowsMv3Status::*;
    if manifest.manifest_version() != 3 {
        return None;
    }

    let mut findings = Vec::new();
    for (uses, feature, _, _) in WINDOWS_GAPS {
        if uses.iter().any(|used| match used {
            Key(path) => declares(manifest.raw(), path),
            Permission(_) => false,
        }) {
            findings.push(WindowsMv3Finding {
                feature: feature.clone(),
                declaration: ManifestKey,
                status: KnownUnsupported,
            });
        }
    }
    if let Some(Background::ServiceWorker { module, .. }) = manifest.background() {
        findings.push(WindowsMv3Finding {
            feature: if module {
                ModuleServiceWorker
            } else {
                ClassicServiceWorker
            },
            declaration: ManifestKey,
            status: SourcePreparedNotTested,
        });
    }
    for (declaration, mut permissions) in [
        (RequiredPermission, manifest.permissions()),
        (OptionalPermission, manifest.optional_permissions()),
    ] {
        permissions.sort();
        permissions.dedup();
        for permission in permissions {
            let gap = WINDOWS_GAPS.iter().find(|(uses, _, _, _)| {
                uses.iter().any(|used| match used {
                    Permission(name) => permission_matches(name, &permission),
                    Key(_) => false,
                })
            });
            let (feature, status) = if let Some((_, feature, _, _)) = gap {
                (feature.clone(), KnownUnsupported)
            } else {
                match permission.as_str() {
                    "declarativeNetRequest" => (DeclarativeNetRequest, SourcePreparedNotTested),
                    "declarativeNetRequestWithHostAccess" => {
                        (DeclarativeNetRequestWithHostAccess, SourcePreparedNotTested)
                    }
                    "activeTab" => (ActiveTab, SourcePreparedNotTested),
                    _ => (OtherPermission(permission), NotTested),
                }
            };
            findings.push(WindowsMv3Finding {
                feature,
                declaration,
                status,
            });
        }
    }
    Some(findings)
}

fn permission_matches(rule: &str, permission: &str) -> bool {
    permission == rule || (rule.ends_with('.') && permission.starts_with(rule))
}

fn declares(raw: &Value, path: &str) -> bool {
    let mut value = raw;
    for part in path.split('.') {
        match value.get(part) {
            Some(next) => value = next,
            None => return false,
        }
    }
    !value.is_null()
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    use super::*;

    fn assess(raw: Value, platform: Platform) -> Vec<String> {
        let manifest = Manifest::from_value(raw);
        limitations(&manifest, &manifest.permissions(), platform)
    }

    #[test]
    fn a_content_blocker_on_declarative_rules_is_unaffected() {
        let raw = json!({
            "manifest_version": 3,
            "permissions": ["declarativeNetRequest", "storage", "tabs", "scripting", "alarms"],
            "host_permissions": ["<all_urls>"],
            "background": {"service_worker": "sw.js"}
        });
        assert!(assess(raw.clone(), Platform::Macos).is_empty());
        assert!(assess(raw, Platform::Windows).is_empty());
    }

    #[test]
    fn a_password_manager_keeps_its_sign_in_answers_and_password_settings() {
        let raw = json!({
            "manifest_version": 3,
            "permissions": ["storage", "privacy", "webRequest", "webRequestAuthProvider",
                "nativeMessaging", "clipboardWrite", "notifications"],
        });
        assert_eq!(
            assess(raw.clone(), Platform::Macos),
            ["Can only change password and autofill privacy settings"]
        );
        assert_eq!(
            assess(raw, Platform::Windows),
            ["Can't talk to apps on your computer (native messaging)"]
        );
    }

    #[test]
    fn a_side_panel_is_missing_on_both_however_it_is_declared() {
        let both = json!({
            "manifest_version": 3,
            "permissions": ["sidePanel"],
            "side_panel": {"default_path": "panel.html"}
        });
        let key_only = json!({"manifest_version": 3, "side_panel": {"default_path": "p.html"}});
        for platform in [Platform::Macos, Platform::Windows] {
            assert_eq!(
                assess(both.clone(), platform),
                ["Can't show its side panel"]
            );
            assert_eq!(
                assess(key_only.clone(), platform),
                ["Can't show its side panel"]
            );
        }
    }

    #[test]
    fn optional_permissions_are_left_to_the_extension() {
        let raw = json!({
            "manifest_version": 3,
            "permissions": ["storage"],
            "optional_permissions": ["history", "downloads", "bookmarks"]
        });
        assert!(assess(raw, Platform::Macos).is_empty());
    }

    #[test]
    fn declared_pages_and_old_style_blocking_are_named() {
        let raw = json!({
            "manifest_version": 2,
            "permissions": ["webRequest", "webRequestBlocking", "tabGroups", "system.cpu", "<all_urls>"],
            "devtools_page": "devtools.html",
            "chrome_url_overrides": {"newtab": "tab.html"}
        });
        assert_eq!(
            assess(raw.clone(), Platform::Macos),
            [
                "Developer tools panels aren't available",
                "Can't replace the new tab page",
                "Can't block requests the old way (webRequestBlocking)",
                "Can't manage tab groups",
                "Can't read system information",
            ]
        );
        assert_eq!(
            assess(raw, Platform::Windows),
            [
                "Developer tools panels aren't available",
                "Can't replace the new tab page"
            ]
        );
    }

    #[test]
    fn browser_data_the_browser_keeps_is_not_named() {
        let raw = json!({"manifest_version": 3, "permissions": ["history", "bookmarks", "topSites", "sessions", "downloads"]});
        assert!(assess(raw, Platform::Macos).is_empty());
    }

    #[test]
    fn google_sign_in_is_flagged_by_its_manifest_key() {
        let raw = json!({"manifest_version": 3, "permissions": ["identity"], "oauth2": {"client_id": "x"}});
        assert_eq!(
            assess(raw.clone(), Platform::Macos),
            ["Can't sign in with a Google account (identity.getAuthToken)"]
        );
        assert!(assess(json!({"permissions": ["identity"]}), Platform::Macos).is_empty());
        assert!(assess(raw, Platform::Windows).is_empty());
    }

    #[test]
    fn explicit_permissions_replace_the_manifests() {
        let manifest = Manifest::from_value(json!({"permissions": ["nativeMessaging"]}));
        assert!(limitations(&manifest, &[], Platform::Windows).is_empty());
    }

    #[test]
    fn windows_mv3_distinguishes_required_and_optional_permission_evidence() {
        use WindowsMv3Declaration::*;
        use WindowsMv3Feature::*;
        use WindowsMv3Status::*;

        let manifest = Manifest::from_value(json!({
            "manifest_version": 3,
            "permissions": ["nativeMessaging", "storage", "nativeMessaging"],
            "optional_permissions": ["sidePanel", "declarativeNetRequest", "activeTab"],
            "optional_host_permissions": ["https://example.test/*"]
        }));
        let findings = windows_mv3_compatibility(&manifest).unwrap();
        assert_eq!(
            findings
                .into_iter()
                .map(|item| (item.feature, item.declaration, item.status))
                .collect::<Vec<_>>(),
            [
                (NativeMessaging, RequiredPermission, KnownUnsupported),
                (
                    OtherPermission("storage".into()),
                    RequiredPermission,
                    NotTested
                ),
                (ActiveTab, OptionalPermission, SourcePreparedNotTested),
                (
                    DeclarativeNetRequest,
                    OptionalPermission,
                    SourcePreparedNotTested
                ),
                (SidePanel, OptionalPermission, KnownUnsupported),
            ]
        );
        assert_eq!(
            limitations(&manifest, &manifest.permissions(), Platform::Windows),
            ["Can't talk to apps on your computer (native messaging)"]
        );
    }

    #[test]
    fn windows_mv3_manifest_features_are_typed_without_runtime_parity_claims() {
        use WindowsMv3Declaration::ManifestKey;
        use WindowsMv3Feature::*;
        use WindowsMv3Status::*;

        let manifest = Manifest::from_value(json!({
            "manifest_version": 3,
            "devtools_page": "devtools.html",
            "side_panel": {"default_path": "panel.html"},
            "chrome_url_overrides": {
                "newtab": "tab.html", "history": "history.html", "bookmarks": "bookmarks.html"
            },
            "background": {"service_worker": "background.mjs", "type": "module"}
        }));
        let findings = windows_mv3_compatibility(&manifest).unwrap();
        assert_eq!(
            findings
                .into_iter()
                .map(|item| (item.feature, item.declaration, item.status))
                .collect::<Vec<_>>(),
            [
                (SidePanel, ManifestKey, KnownUnsupported),
                (DevToolsPanel, ManifestKey, KnownUnsupported),
                (NewTabOverride, ManifestKey, KnownUnsupported),
                (HistoryOverride, ManifestKey, KnownUnsupported),
                (BookmarksOverride, ManifestKey, KnownUnsupported),
                (ModuleServiceWorker, ManifestKey, SourcePreparedNotTested),
            ]
        );
        assert!(windows_mv3_compatibility(&Manifest::from_value(json!({
            "manifest_version": 2, "permissions": ["nativeMessaging"]
        })))
        .is_none());
    }
}
