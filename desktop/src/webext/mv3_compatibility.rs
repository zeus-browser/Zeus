//! A source assessment from the manifest already loaded by extension review
//! or the profile-scoped installed list. It adds no package read or authority.

use serde::Serialize;
#[cfg(any(target_os = "macos", target_os = "windows", test))]
use zephium_webext::limits::{
    self, Platform, WindowsMv3Declaration, WindowsMv3Feature, WindowsMv3Status,
};
#[cfg(any(target_os = "macos", target_os = "windows", test))]
use zephium_webext::manifest::Manifest;

#[derive(Clone, Copy, Debug, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub(super) enum WebExtensionMv3Source {
    ReviewedManifest,
    InstalledPreparedManifest,
}

#[derive(Clone, Debug, Serialize, specta::Type)]
#[serde(tag = "kind", content = "permission", rename_all = "snake_case")]
enum WebExtensionMv3Feature {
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

#[derive(Clone, Copy, Debug, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
enum WebExtensionMv3Declaration {
    ManifestKey,
    RequiredPermission,
    OptionalPermission,
}

#[derive(Clone, Copy, Debug, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
enum WebExtensionMv3Status {
    KnownUnsupported,
    SourcePreparedNotTested,
    NotTested,
}

#[derive(Clone, Debug, Serialize, specta::Type)]
struct WebExtensionMv3Finding {
    feature: WebExtensionMv3Feature,
    declaration: WebExtensionMv3Declaration,
    status: WebExtensionMv3Status,
}

#[derive(Clone, Debug, Serialize, specta::Type)]
pub(super) struct WebExtensionMv3Report {
    /// A prepared manifest can reflect narrower grants than the reviewed source.
    source: WebExtensionMv3Source,
    findings: Vec<WebExtensionMv3Finding>,
}

#[cfg(any(target_os = "macos", target_os = "windows", test))]
pub(super) fn report(
    manifest: &Manifest,
    platform: Platform,
    source: WebExtensionMv3Source,
) -> Option<WebExtensionMv3Report> {
    if platform != Platform::Windows || !valid_declarations(manifest) {
        return None;
    }
    let findings = limits::windows_mv3_compatibility(manifest)?
        .into_iter()
        .map(|finding| {
            use WebExtensionMv3Feature as Feature;
            let feature = match finding.feature {
                WindowsMv3Feature::SidePanel => Feature::SidePanel,
                WindowsMv3Feature::DevToolsPanel => Feature::DevToolsPanel,
                WindowsMv3Feature::NewTabOverride => Feature::NewTabOverride,
                WindowsMv3Feature::HistoryOverride => Feature::HistoryOverride,
                WindowsMv3Feature::BookmarksOverride => Feature::BookmarksOverride,
                WindowsMv3Feature::NativeMessaging => Feature::NativeMessaging,
                WindowsMv3Feature::DeclarativeNetRequest => Feature::DeclarativeNetRequest,
                WindowsMv3Feature::DeclarativeNetRequestWithHostAccess => {
                    Feature::DeclarativeNetRequestWithHostAccess
                }
                WindowsMv3Feature::ActiveTab => Feature::ActiveTab,
                WindowsMv3Feature::ClassicServiceWorker => Feature::ClassicServiceWorker,
                WindowsMv3Feature::ModuleServiceWorker => Feature::ModuleServiceWorker,
                WindowsMv3Feature::OtherPermission(permission) => {
                    if !valid_api_name(&permission) {
                        return None;
                    }
                    Feature::OtherPermission(permission)
                }
            };
            let declaration = match finding.declaration {
                WindowsMv3Declaration::ManifestKey => WebExtensionMv3Declaration::ManifestKey,
                WindowsMv3Declaration::RequiredPermission => {
                    WebExtensionMv3Declaration::RequiredPermission
                }
                WindowsMv3Declaration::OptionalPermission => {
                    WebExtensionMv3Declaration::OptionalPermission
                }
            };
            let status = match finding.status {
                WindowsMv3Status::KnownUnsupported => WebExtensionMv3Status::KnownUnsupported,
                WindowsMv3Status::SourcePreparedNotTested => {
                    WebExtensionMv3Status::SourcePreparedNotTested
                }
                WindowsMv3Status::NotTested => WebExtensionMv3Status::NotTested,
            };
            Some(WebExtensionMv3Finding {
                feature,
                declaration,
                status,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(WebExtensionMv3Report { source, findings })
}

// Bound the new IPC metadata independently of package admission. Failure
// withholds the report; it does not change installation warnings or grants.
#[cfg(any(target_os = "macos", target_os = "windows", test))]
fn valid_declarations(manifest: &Manifest) -> bool {
    const MAX_DECLARATIONS_PER_LIST: usize = 256;
    const MAX_DECLARATION_BYTES: usize = 2048;
    ["permissions", "optional_permissions"]
        .into_iter()
        .all(|field| {
            let Some(value) = manifest.raw().get(field) else {
                return true;
            };
            value.as_array().is_some_and(|items| {
                items.len() <= MAX_DECLARATIONS_PER_LIST
                    && items.iter().all(|value| {
                        value
                            .as_str()
                            .is_some_and(|name| name.len() <= MAX_DECLARATION_BYTES)
                    })
            })
        })
}

// Only a literal API identifier may occupy the open permission variant.
// Host patterns are already excluded by the source classifier.
#[cfg(any(target_os = "macos", target_os = "windows", test))]
fn valid_api_name(name: &str) -> bool {
    const MAX_API_NAME_BYTES: usize = 128;
    name.len() <= MAX_API_NAME_BYTES
        && name.split('.').all(|part| {
            let mut bytes = part.bytes();
            bytes.next().is_some_and(|byte| byte.is_ascii_alphabetic())
                && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn windows_mv3_ipc_distinguishes_declarations_and_reports_no_runtime_verdict() {
        let manifest = Manifest::from_value(json!({
            "manifest_version": 3,
            "side_panel": { "default_path": "private-name.html" },
            "permissions": ["nativeMessaging", "storage", "https://example.test/*"],
            "optional_permissions": ["declarativeNetRequest"]
        }));
        let report = report(
            &manifest,
            Platform::Windows,
            WebExtensionMv3Source::ReviewedManifest,
        )
        .unwrap();
        assert_eq!(
            serde_json::to_value(report).unwrap(),
            json!({
                "source": "reviewed_manifest",
                "findings": [
                    { "feature": { "kind": "side_panel" }, "declaration": "manifest_key", "status": "known_unsupported" },
                    { "feature": { "kind": "native_messaging" }, "declaration": "required_permission", "status": "known_unsupported" },
                    { "feature": { "kind": "other_permission", "permission": "storage" }, "declaration": "required_permission", "status": "not_tested" },
                    { "feature": { "kind": "declarative_net_request" }, "declaration": "optional_permission", "status": "source_prepared_not_tested" }
                ]
            })
        );
    }

    #[test]
    fn windows_mv3_ipc_marks_prepared_provenance_and_omits_other_platforms_or_versions() {
        let manifest = Manifest::from_value(json!({ "manifest_version": 3 }));
        let source = WebExtensionMv3Source::InstalledPreparedManifest;
        let prepared = report(&manifest, Platform::Windows, source).unwrap();
        assert_eq!(
            serde_json::to_value(prepared).unwrap(),
            json!({
                "source": "installed_prepared_manifest",
                "findings": []
            })
        );
        assert!(report(&manifest, Platform::Macos, source).is_none());
        let mv2 = Manifest::from_value(json!({ "manifest_version": 2 }));
        assert!(report(&mv2, Platform::Windows, source).is_none());
    }

    #[test]
    fn windows_mv3_ipc_rejects_invalid_or_oversized_permission_metadata() {
        for permissions in [
            json!("storage"),
            json!([true]),
            json!(["../../profiles/secret.json"]),
            json!(["a".repeat(129)]),
            json!(vec!["storage"; 257]),
        ] {
            let manifest = Manifest::from_value(json!({
                "manifest_version": 3,
                "optional_permissions": permissions
            }));
            assert!(report(
                &manifest,
                Platform::Windows,
                WebExtensionMv3Source::ReviewedManifest
            )
            .is_none());
        }
    }
}
