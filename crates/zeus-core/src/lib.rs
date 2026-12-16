//! Shared domain and persistence. All timestamps are Unix milliseconds.

pub mod navigation;
pub mod store;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabInfo {
    pub id: String,
    pub title: String,
    pub url: Option<String>,
    pub loading: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub favicon_url: Option<String>,
    #[serde(default)]
    pub audible: bool,
    #[serde(default)]
    pub muted: bool,
    #[serde(default = "default_tab_kind")]
    pub kind: String,
}

fn default_tab_kind() -> String {
    "web".into()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadState {
    InProgress,
    Completed,
    Cancelled,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadItem {
    pub id: String,
    pub filename: String,
    pub url: String,
    pub save_path: String,
    pub received_bytes: u64,
    pub total_bytes: Option<u64>,
    pub state: DownloadState,
    pub started_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub visited_at: i64,
    pub visit_count: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookmarkEntry {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OmniboxSuggestion {
    pub kind: String,
    pub title: String,
    pub url: String,
    pub tab_id: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkMode {
    Closed,
    Fullscreen,
    SidePanel,
}

impl WorkMode {
    pub fn for_tab(open: bool, tab: &TabInfo) -> Self {
        match (open, tab.url.is_some()) {
            (false, _) => Self::Closed,
            (true, false) => Self::Fullscreen,
            (true, true) => Self::SidePanel,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserSnapshot {
    pub blocker_enabled: bool,
    pub blocked_count: u64,
    pub tabs: Vec<TabInfo>,
    pub active_tab_id: String,
    pub page_view: Option<String>,
    pub work_mode: WorkMode,
    pub downloads: Vec<DownloadItem>,
    pub theme: String,
    pub fullscreen: bool,
}

/// Job Object and future ETW providers distinguish a failed read from a zero sample.
pub trait TelemetrySource: Send + Sync {
    fn name(&self) -> &'static str;
    fn sample(&self) -> Result<serde_json::Value, String>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_tracks_the_active_tab() {
        let mut tab = TabInfo {
            id: "1".into(),
            title: String::new(),
            url: None,
            loading: false,
            can_go_back: false,
            can_go_forward: false,
            favicon_url: None,
            audible: false,
            muted: false,
            kind: "web".into(),
        };
        assert_eq!(WorkMode::for_tab(true, &tab), WorkMode::Fullscreen);
        assert_eq!(WorkMode::for_tab(false, &tab), WorkMode::Closed);
        tab.url = Some("https://example.com/".into());
        assert_eq!(WorkMode::for_tab(true, &tab), WorkMode::SidePanel);
        assert_eq!(WorkMode::for_tab(false, &tab), WorkMode::Closed);
        assert_eq!(serde_json::json!(WorkMode::SidePanel), "side_panel");
        assert_eq!(serde_json::json!(DownloadState::InProgress), "in_progress");
    }
}
