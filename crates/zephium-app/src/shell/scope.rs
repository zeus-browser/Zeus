//! Profile, space, and item authorization scope helpers.

use super::*;

#[cfg(feature = "zeus")]
use crate::BrowserPage;
#[cfg(feature = "zeus")]
use zephium_core::item::{BrowserOwnedTab, TabContent};

#[cfg(all(feature = "zeus", test))]
#[test]
fn zeus_opens_and_renavigates_before_document_commit() {
    use std::sync::{atomic::AtomicBool, mpsc::sync_channel, Arc};
    use std::time::{Duration, Instant};

    for background in [false, true] {
        let (mut shell, _, _) = super::tests::setup_with(Arc::default());
        shell.handle(Command::Bootstrap);
        let source = shell
            .zeus_selected_browse_scope_with_readiness(false, true)
            .unwrap();
        let state = shell.items.tab(source.tab).unwrap();
        assert!(!state.has_view());
        assert!(state.url.is_none());
        assert_eq!(shell.zeus_selected_browse_scope(false), None);

        let dispatch = |shell: &mut Shell, source, navigate_existing: bool, url: &str| {
            let (send, receive) = sync_channel(1);
            shell.handle(Command::ZeusOpenBrowseTab {
                source,
                selected_source: !navigate_existing,
                url: url.into(),
                background,
                navigate_existing,
                revoked: Arc::new(AtomicBool::new(false)),
                deadline: Instant::now() + Duration::from_secs(1),
                done: crate::TabCompletion::new(move |tab| send.send(tab).unwrap()),
            });
            receive.try_recv().unwrap()
        };
        let url = "https://example.test/open";
        let tab = dispatch(&mut shell, source, false, url).unwrap();
        assert_ne!(tab, source.tab);
        assert_eq!(
            shell.windows.focused().unwrap().active,
            Some(if background { source.tab } else { tab })
        );
        assert!(shell.items.tab(tab).unwrap().has_view());
        let request = shell.items.pending_navigation_request(tab).unwrap();
        shell.handle(Command::Engine(EngineEvent::LoadingChanged {
            id: tab,
            loading: true,
        }));
        assert_eq!(shell.zeus_browse_scope_for_tab(source.profile, tab), None);
        let pending = shell
            .zeus_browse_scope_for_tab_with_readiness(source.profile, tab, true)
            .unwrap();
        assert_eq!(pending, crate::ZeusSelectedBrowseScope { tab, ..source });
        assert_eq!(
            dispatch(&mut shell, pending, true, "https://example.test/follow-up"),
            Some(tab)
        );
        assert_ne!(shell.items.pending_navigation_request(tab), Some(request));
    }
}

impl Shell {
    /// QA-only authoritative selected ordinary Browse scope, with no page
    /// bytes, URL, navigation identity, consent or model-visible output.
    /// An engine native witness must independently prove the exact committed
    /// document, and a privileged UI action must independently prove consent.
    #[cfg(all(feature = "zeus", test))]
    pub(super) fn zeus_selected_browse_scope(
        &self,
        require_foreground: bool,
    ) -> Option<crate::ZeusSelectedBrowseScope> {
        self.zeus_selected_browse_scope_with_readiness(require_foreground, false)
    }

    #[cfg(feature = "zeus")]
    pub(super) fn zeus_selected_browse_scope_with_readiness(
        &self,
        require_foreground: bool,
        allow_uncommitted: bool,
    ) -> Option<crate::ZeusSelectedBrowseScope> {
        if require_foreground && !self.window_focused {
            return None;
        }
        let window = self.zeus_preferred_main_window(None, require_foreground)?;
        self.zeus_browse_window(window.profile)?;
        let page = self.active_browser_page();
        if require_foreground && !matches!(page, None | Some(BrowserPage::Work)) {
            return None;
        }
        let active_content = window
            .active
            .and_then(|tab| self.items.tab(tab))
            .map(|state| state.content);
        if !require_foreground
            && active_content != Some(TabContent::Web)
            && (page.is_some_and(zeus_allows_background_browse)
                || matches!(
                    active_content,
                    Some(TabContent::BrowserOwned(
                        BrowserOwnedTab::Work
                            | BrowserOwnedTab::Settings
                            | BrowserOwnedTab::History
                            | BrowserOwnedTab::Downloads
                    ))
                ))
        {
            let candidate_scope = |tab| {
                if self
                    .work_pane
                    .as_ref()
                    .is_some_and(|pane| pane.owned && pane.tab == tab)
                {
                    return None;
                }
                self.zeus_browse_tab_scope(window, window.space, tab, allow_uncommitted)
            };
            return window.active.and_then(candidate_scope).or_else(|| {
                self.residency
                    .recent
                    .iter()
                    .rev()
                    .copied()
                    .find_map(candidate_scope)
                    .or_else(|| {
                        self.keyboard_tabs(window.space)
                            .into_iter()
                            .find_map(candidate_scope)
                    })
            });
        }
        let tab = window.active?;
        if self
            .work_pane
            .as_ref()
            .is_some_and(|pane| pane.owned || pane.tab != tab)
        {
            return None;
        }
        self.zeus_browse_tab_scope(window, window.space, tab, allow_uncommitted)
    }

    #[cfg(feature = "zeus")]
    pub(super) fn zeus_browse_profile(&self) -> Option<(ProfileId, usize)> {
        let focused_profile = self.windows.focused().map(|window| window.profile);
        let window = self.zeus_preferred_main_window(focused_profile, false)?;
        self.zeus_browse_window(window.profile)?;
        let open_tabs = self
            .spaces
            .iter()
            .filter(|space| space.profile == window.profile)
            .map(|space| self.keyboard_tabs(space.id).len())
            .sum();
        Some((window.profile, open_tabs))
    }

    #[cfg(feature = "zeus")]
    pub(super) fn zeus_research_profile(&self) -> Option<ProfileId> {
        let eligible = |profile| {
            !self.profile_deletion_quarantines(profile)
                && self
                    .profiles
                    .get(profile)
                    .is_some_and(|p| p.kind != zephium_core::profiles::ProfileKind::Incognito)
        };
        let main = |window: &&zephium_core::windows::Window| {
            matches!(window.kind, zephium_core::windows::WindowKind::Main)
                && eligible(window.profile)
        };
        self.windows
            .focused()
            .filter(main)
            .or_else(|| self.windows.iter().find(main))
            .map(|window| window.profile)
            .or_else(|| {
                self.profiles
                    .iter()
                    .map(|profile| profile.id)
                    .find(|profile| eligible(*profile))
            })
    }

    #[cfg(feature = "zeus")]
    pub(super) fn zeus_preferred_main_window(
        &self,
        profile: Option<ProfileId>,
        require_focused: bool,
    ) -> Option<&zephium_core::windows::Window> {
        let valid = |window: &&zephium_core::windows::Window| {
            self.window_visible
                && profile.is_none_or(|p| window.profile == p)
                && matches!(window.kind, zephium_core::windows::WindowKind::Main)
                && window.splits.is_none()
                && !self.profile_deletion_quarantines(window.profile)
                && self
                    .profiles
                    .get(window.profile)
                    .is_some_and(|prof| prof.kind != zephium_core::profiles::ProfileKind::Incognito)
        };
        if let Some(focused) = self.windows.focused().filter(valid) {
            return Some(focused);
        }
        if require_focused {
            return None;
        }
        self.windows.iter().find(valid)
    }

    #[cfg(all(feature = "zeus", test))]
    pub(super) fn zeus_browse_scope_for_tab(
        &self,
        profile: ProfileId,
        tab: ItemId,
    ) -> Option<crate::ZeusSelectedBrowseScope> {
        self.zeus_browse_scope_for_tab_with_readiness(profile, tab, false)
    }

    #[cfg(feature = "zeus")]
    pub(super) fn zeus_browse_scope_for_tab_with_readiness(
        &self,
        profile: ProfileId,
        tab: ItemId,
        allow_uncommitted: bool,
    ) -> Option<crate::ZeusSelectedBrowseScope> {
        let focused = self.zeus_browse_window(profile)?;
        if self
            .work_pane
            .as_ref()
            .is_some_and(|pane| pane.owned && pane.tab == tab)
        {
            return None;
        }
        let (Placement::Favorites { space } | Placement::Space { space, .. }) =
            self.items.get(tab)?.placement;
        let other_main_windows = || {
            self.windows.iter().filter(|window| {
                window.id != focused.id
                    && window.profile == profile
                    && matches!(window.kind, zephium_core::windows::WindowKind::Main)
            })
        };
        let window = if focused.space == space {
            focused
        } else if let Some(window) = other_main_windows().find(|window| window.space == space) {
            window
        } else {
            // A Space can retain live views when the only main window shows
            // another Space. Refuse when its window identity is ambiguous.
            if other_main_windows().next().is_some() {
                return None;
            }
            focused
        };
        self.zeus_browse_tab_scope(window, space, tab, allow_uncommitted)
    }

    #[cfg(feature = "zeus")]
    pub(super) fn zeus_browse_tabs(&self, profile: ProfileId) -> Option<Vec<crate::ZeusBrowseTab>> {
        let focused = self.zeus_browse_window(profile)?;
        let mut tabs = Vec::new();
        for space in std::iter::once(focused.space).chain(
            self.spaces
                .iter()
                .filter(|space| space.profile == profile && space.id != focused.space)
                .map(|space| space.id),
        ) {
            for tab in self.keyboard_tabs(space) {
                if self
                    .work_pane
                    .as_ref()
                    .is_some_and(|pane| pane.owned && pane.tab == tab)
                {
                    continue;
                }
                let Some(state) = self.items.tab(tab) else {
                    continue;
                };
                #[cfg(feature = "zeus-qa-trace")]
                let mut query_redacted = false;
                let url = match state.url.as_ref() {
                    Some(url) if matches!(url.scheme(), "http" | "https") => {
                        let path = format!("{}{}", url.origin().ascii_serialization(), url.path());
                        #[cfg(feature = "zeus-qa-trace")]
                        let path = project_browse_query(url, path, &mut query_redacted);
                        Some(path)
                    }
                    Some(url) if url.as_str() == "about:blank" => Some("about:blank".into()),
                    None if self.is_untouched_new_tab(tab) => Some("zeus://newtab".into()),
                    _ => None,
                };
                let title_is_url = state
                    .url
                    .as_ref()
                    .is_some_and(|url| state.title == url.as_str())
                    || (cfg!(feature = "zeus-qa-trace")
                        && state.title.contains("://")
                        && state.title.contains(['?', '#']));
                let title = if title_is_url {
                    url.as_deref().unwrap_or_default()
                } else {
                    &state.title
                };
                tabs.push(crate::ZeusBrowseTab {
                    tab_id: tab,
                    title: zephium_core::work::agent::clip_text(title, 160),
                    url_origin_path: url
                        .map(|url| zephium_core::work::agent::clip_text(&url, 2048)),
                    #[cfg(feature = "zeus-qa-trace")]
                    query_redacted,
                    #[cfg(feature = "zeus-qa-trace")]
                    url_revision: state.url.as_ref().map(|url| {
                        use std::hash::{DefaultHasher, Hash, Hasher};
                        let mut hasher = DefaultHasher::new();
                        url.as_str().hash(&mut hasher);
                        hasher.finish()
                    }),
                    selected: focused.active == Some(tab),
                    webview_ready: state.has_view(),
                    committed: self.zeus_has_committed_http_document(tab, state),
                });
            }
        }
        Some(tabs)
    }

    #[cfg(feature = "zeus")]
    pub(super) fn zeus_focus_browse_tab(&mut self, profile: ProfileId, tab: ItemId) -> bool {
        let Some(window) = self.zeus_browse_window(profile) else {
            return false;
        };
        if self.windows.focused().map(|focused| focused.id) != Some(window.id)
            || self
                .work_pane
                .as_ref()
                .is_some_and(|pane| pane.owned && pane.tab == tab)
        {
            return false;
        }
        let Some(item) = self.items.get(tab) else {
            return false;
        };
        let (Placement::Favorites { space } | Placement::Space { space, .. }) = item.placement;
        if !self.item_in_scope(tab, profile, space)
            || item
                .tab()
                .is_none_or(|state| state.content != TabContent::Web)
        {
            return false;
        }
        let effects = if window.space == space {
            self.focus_tab(tab)
        } else {
            // Switch to the requested tab without discarding the New Tab left behind.
            self.show_space_at(space, tab).0
        };
        self.commit(effects);
        self.windows
            .focused()
            .is_some_and(|window| window.active == Some(tab))
    }

    #[cfg(feature = "zeus")]
    fn zeus_browse_window(&self, profile: ProfileId) -> Option<&zephium_core::windows::Window> {
        self.zeus_preferred_main_window(Some(profile), false)
            .filter(|_| {
                self.active_browser_page()
                    .is_none_or(zeus_allows_background_browse)
            })
    }

    #[cfg(feature = "zeus")]
    fn zeus_browse_tab_scope(
        &self,
        window: &zephium_core::windows::Window,
        space: SpaceId,
        tab: ItemId,
        allow_uncommitted: bool,
    ) -> Option<crate::ZeusSelectedBrowseScope> {
        if !matches!(window.kind, zephium_core::windows::WindowKind::Main)
            || window.splits.is_some()
            || !self.item_in_scope(tab, window.profile, space)
        {
            return None;
        }
        let state = self.items.tab(tab)?;
        let eligible = if allow_uncommitted && cfg!(any(feature = "zeus-qa-trace", test)) {
            !matches!(
                state.content,
                TabContent::ExtensionOwned
                    | TabContent::BrowserOwned(
                        BrowserOwnedTab::Work
                            | BrowserOwnedTab::Settings
                            | BrowserOwnedTab::History
                            | BrowserOwnedTab::Downloads
                    )
            )
        } else {
            self.zeus_has_committed_http_document(tab, state)
        };
        if !eligible {
            return None;
        }
        Some(crate::ZeusSelectedBrowseScope {
            profile: window.profile,
            space,
            tab,
            window: window.id,
        })
    }

    #[cfg(feature = "zeus")]
    fn zeus_has_committed_http_document(
        &self,
        tab: ItemId,
        state: &zephium_core::item::TabState,
    ) -> bool {
        state.content == zephium_core::item::TabContent::Web
            && state.has_view()
            && !state.loading
            && self.items.pending_navigation_request(tab).is_none()
            && state.failure.is_none()
            && state
                .url
                .as_ref()
                .is_some_and(|url| matches!(url.scheme(), "http" | "https"))
    }

    /// Extensions may address Browse tabs throughout their profile, but never
    /// the tab currently borrowed or owned by the Work pane. Agent contexts
    /// have separate identities and are never members of `items`.
    pub(super) fn extension_tab_in_scope(&self, id: ItemId, profile: ProfileId) -> bool {
        !self.profile_deletion_quarantines(profile)
            && self.profile_of_item(id) == Some(profile)
            && self.items.tab(id).is_some()
            && self.work_pane.as_ref().is_none_or(|pane| pane.tab != id)
    }

    pub(super) fn profile_of_item(&self, id: ItemId) -> Option<ProfileId> {
        let (Placement::Favorites { space } | Placement::Space { space, .. }) =
            self.items.get(id)?.placement;
        self.spaces.get(space).map(|s| s.profile)
    }

    /// A space is an authorization boundary for UI-directed item IDs: its
    /// Essentials and its tabs both require an exact match.
    pub(super) fn item_in_scope(&self, id: ItemId, profile: ProfileId, space: SpaceId) -> bool {
        if self.profile_deletion_quarantines(profile) {
            return false;
        }
        if self
            .spaces
            .get(space)
            .is_none_or(|candidate| candidate.profile != profile)
        {
            return false;
        }
        let Some(item) = self.items.get(id).filter(|item| item.tab().is_some()) else {
            return false;
        };
        let (Placement::Favorites { space: item_space }
        | Placement::Space {
            space: item_space, ..
        }) = item.placement;
        item_space == space
    }

    pub(super) fn item_in_focused_scope(&self, id: ItemId) -> bool {
        self.windows
            .focused()
            .is_some_and(|win| self.item_in_scope(id, win.profile, win.space))
    }

    pub(super) fn pane_in_scope(&self, tree: &Pane, profile: ProfileId, space: SpaceId) -> bool {
        let tabs = tree.tabs();
        tabs.len() <= MAX_VISIBLE_PANES
            && tabs.into_iter().all(|id| {
                self.item_in_scope(id, profile, space)
                    && self
                        .items
                        .tab(id)
                        .is_some_and(|tab| tab.content == zephium_core::item::TabContent::Web)
            })
    }

    pub(super) fn partition_of(&self, id: ItemId) -> Partition {
        let profile = self
            .profile_of_item(id)
            .or_else(|| self.windows.focused().map(|w| w.profile))
            .unwrap_or_else(|| {
                self.profiles
                    .default_profile()
                    .unwrap_or(ProfileId::from(0))
            });
        self.partition_of_profile(profile)
    }

    pub(super) fn partition_of_profile(&self, profile: ProfileId) -> Partition {
        match self.profiles.get(profile).map(|p| p.kind) {
            Some(ProfileKind::Named) => Partition::Persistent(profile),
            Some(ProfileKind::Incognito) => Partition::Ephemeral(profile),
            Some(ProfileKind::Default) | None => Partition::Default(profile),
        }
    }

    pub(super) fn tab_metadata(
        &self,
        profile: ProfileId,
        ids: &[ItemId],
    ) -> Vec<crate::TabMetadata> {
        ids.iter()
            .filter(|id| self.profile_of_item(**id) == Some(profile))
            .filter_map(|id| {
                let tab = self.items.tab(*id)?;
                Some(crate::TabMetadata {
                    id: *id,
                    title: tab.title.clone(),
                    url: tab.url.as_ref().map(|url| url.to_string()),
                })
            })
            .collect()
    }

    /// The open tabs of the focused window, when it shows `profile`.
    pub(super) fn window_tabs(&self, profile: ProfileId) -> Vec<crate::TabMetadata> {
        let Some(window) = self
            .windows
            .focused()
            .filter(|window| window.profile == profile)
        else {
            return Vec::new();
        };
        let ids = self.today_tabs(window.space);
        self.tab_metadata(profile, &ids)
    }

    /// Tabs in the order the sidebar reads top to bottom: Essentials, pinned
    /// (folders opened in place), then today. Keyboard selection and cycling
    /// walk this one list so a pinned tab is never a dead end.
    pub(super) fn keyboard_tabs(&self, space: SpaceId) -> Vec<ItemId> {
        let mut ordered = self.placement_tabs(Placement::Favorites { space });
        ordered.extend(self.placement_tabs(Placement::Space {
            space,
            section: SpaceSection::Pinned,
        }));
        ordered.extend(self.regular_tabs(space));
        ordered
    }

    /// The tabs of a space's Today section in sidebar order, folders opened
    /// in place: the ones a closing tab may hand the window to.
    pub(super) fn regular_tabs(&self, space: SpaceId) -> Vec<ItemId> {
        self.placement_tabs(Placement::Space {
            space,
            section: SpaceSection::Today,
        })
    }

    fn placement_tabs(&self, placement: Placement) -> Vec<ItemId> {
        let mut ordered = Vec::new();
        let mut pending: Vec<ItemId> = self.items.roots(placement).iter().rev().copied().collect();
        while let Some(id) = pending.pop() {
            if self.items.tab(id).is_some() {
                ordered.push(id);
            } else {
                pending.extend(self.items.children(id).iter().rev().copied());
            }
        }
        ordered
    }

    pub(super) fn today_tabs(&self, space: SpaceId) -> Vec<ItemId> {
        self.items
            .roots(Placement::Space {
                space,
                section: SpaceSection::Today,
            })
            .iter()
            .copied()
            .filter(|id| self.items.tab(*id).is_some())
            .collect()
    }
}

#[cfg(all(feature = "zeus", test))]
mod tests {
    use super::*;
    use crate::shell::profile_deletion::{ProfileDeletionPhase, ProfileDeletionState};
    use crate::shell::tests::{setup_with, FakeStore};
    use zephium_core::profiles::{Profile, ProfileKind};

    #[test]
    fn zeus_research_profile_works_when_hidden_and_excludes_ineligible_profiles() {
        let (mut shell, _, _) = setup_with(Arc::new(FakeStore::default()));
        shell.handle(Command::Bootstrap);
        let regular = shell.windows.focused().unwrap().profile;
        shell.window_visible = false;
        assert_eq!(shell.zeus_browse_profile(), None);
        assert_eq!(shell.zeus_research_profile(), Some(regular));

        let private = ProfileId::from(2);
        assert!(shell.profiles.insert(Profile {
            id: private,
            name: "Private".into(),
            kind: ProfileKind::Incognito,
        }));
        shell.profile_deletion.states.insert(
            regular,
            ProfileDeletionState::new(ProfileDeletionPhase::FailedClosed, None, 0),
        );
        assert_eq!(shell.zeus_research_profile(), None);

        let named = ProfileId::from(3);
        assert!(shell.profiles.insert(Profile {
            id: named,
            name: "Research".into(),
            kind: ProfileKind::Named,
        }));
        assert_eq!(shell.zeus_research_profile(), Some(named));
    }
}

#[cfg(feature = "zeus")]
fn zeus_allows_background_browse(page: BrowserPage) -> bool {
    matches!(
        page,
        BrowserPage::Work | BrowserPage::Settings | BrowserPage::History | BrowserPage::Downloads
    )
}

#[cfg(feature = "zeus-qa-trace")]
fn project_browse_query(url: &url::Url, mut path: String, redacted: &mut bool) -> String {
    const PUBLIC_KEYS: &[&str] = &[
        "q", "s", "search", "query", "page", "p", "v", "t", "tab", "sort", "filter", "lang", "hl",
        "id", "episode", "chapter", "index", "list", "start", "limit", "offset", "category", "tag",
    ];
    for (key, value) in url.query_pairs() {
        // Reject nested URLs, encoded values and credential-like assignments.
        let lower = value.to_ascii_lowercase();
        let credential_assignment = lower.split_once('=').is_some_and(|(key, _)| {
            matches!(
                key.trim(),
                "token"
                    | "auth"
                    | "key"
                    | "secret"
                    | "pass"
                    | "password"
                    | "pwd"
                    | "session"
                    | "sid"
                    | "sig"
                    | "signature"
                    | "cookie"
                    | "code"
                    | "oauth"
                    | "jwt"
                    | "bearer"
                    | "cred"
                    | "credential"
                    | "api_key"
                    | "apikey"
                    | "access_token"
                    | "refresh_token"
                    | "id_token"
                    | "csrf"
                    | "nonce"
                    | "state"
                    | "email"
                    | "phone"
            )
        });
        let sensitive = value.chars().any(char::is_control)
            || credential_assignment
            || (value.contains('=') && value.contains(['&', '?', '#', ';']))
            || value.contains('@')
            || value.as_bytes().windows(3).any(|bytes| {
                bytes[0] == b'%' && bytes[1].is_ascii_hexdigit() && bytes[2].is_ascii_hexdigit()
            })
            || lower.contains("://")
            || (value.starts_with("eyJ") && value.matches('.').count() >= 2)
            || lower.contains("bearer ")
            || lower.contains("sapisidhash ");
        if !PUBLIC_KEYS.contains(&key.as_ref()) || value.len() > 256 || sensitive {
            *redacted = true;
            continue;
        }
        let pair = url::form_urlencoded::Serializer::new(String::new())
            .append_pair(&key, &value)
            .finish();
        if path.len() + 1 + pair.len() > 2048 {
            *redacted = true;
            continue;
        }
        path.push(if path.contains('?') { '&' } else { '?' });
        path.push_str(&pair);
    }
    path
}
