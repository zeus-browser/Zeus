//! Profile, space, and item authorization scope helpers.

use super::*;

#[cfg(feature = "zeus")]
const ZEUS_BROWSE_TAB_LIMIT: usize = 50;

impl Shell {
    /// QA-only authoritative selected ordinary Browse scope, with no page
    /// bytes, URL, navigation identity, consent or model-visible output.
    /// An engine native witness must independently prove the exact committed
    /// document, and a privileged UI action must independently prove consent.
    #[cfg(feature = "zeus")]
    pub(super) fn zeus_selected_browse_scope(
        &self,
        require_foreground: bool,
    ) -> Option<crate::ZeusSelectedBrowseScope> {
        if require_foreground && !self.window_focused {
            return None;
        }
        let window = self.zeus_preferred_main_window(None, require_foreground)?;
        self.zeus_browse_window(window.profile)?;
        let tab = window.active?;
        if self
            .work_pane
            .as_ref()
            .is_some_and(|pane| pane.owned || pane.tab != tab)
        {
            return None;
        }
        self.zeus_committed_browse_scope(window, window.space, tab)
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
    fn zeus_preferred_main_window(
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

    #[cfg(feature = "zeus")]
    pub(super) fn zeus_browse_scope_for_tab(
        &self,
        profile: ProfileId,
        tab: ItemId,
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
        self.zeus_committed_browse_scope(window, space, tab)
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
                let Some(scope) = self.zeus_browse_scope_for_tab(profile, tab) else {
                    continue;
                };
                let state = self.items.tab(tab)?;
                let url = state.url.as_ref()?;
                let origin_path = format!("{}{}", url.origin().ascii_serialization(), url.path());
                let title = if state.title == url.as_str() {
                    &origin_path
                } else {
                    &state.title
                };
                tabs.push(crate::ZeusBrowseTab {
                    tab_id: tab,
                    window: scope.window,
                    space: scope.space,
                    title: zephium_core::work::agent::clip_text(title, 160),
                    url_origin_path: zephium_core::work::agent::clip_text(&origin_path, 2048),
                    selected: focused.active == Some(tab),
                });
                if tabs.len() == ZEUS_BROWSE_TAB_LIMIT {
                    return Some(tabs);
                }
            }
        }
        Some(tabs)
    }

    #[cfg(feature = "zeus")]
    fn zeus_browse_window(&self, profile: ProfileId) -> Option<&zephium_core::windows::Window> {
        self.zeus_preferred_main_window(Some(profile), false)
            .filter(|_| {
                // Work chrome may sit above the Browse tab.
                self.active_browser_page()
                    .is_none_or(|page| page == crate::BrowserPage::Work)
            })
    }

    #[cfg(feature = "zeus")]
    fn zeus_committed_browse_scope(
        &self,
        window: &zephium_core::windows::Window,
        space: SpaceId,
        tab: ItemId,
    ) -> Option<crate::ZeusSelectedBrowseScope> {
        if !matches!(window.kind, zephium_core::windows::WindowKind::Main)
            || window.splits.is_some()
            || !self.item_in_scope(tab, window.profile, space)
        {
            return None;
        }
        let state = self.items.tab(tab)?;
        if state.content != zephium_core::item::TabContent::Web
            || !state.has_view()
            || state.loading
            || self.items.pending_navigation_request(tab).is_some()
            || state.failure.is_some()
            || state
                .url
                .as_ref()
                .is_none_or(|url| !matches!(url.scheme(), "http" | "https"))
        {
            return None;
        }
        Some(crate::ZeusSelectedBrowseScope {
            profile: window.profile,
            space,
            tab,
            window: window.id,
        })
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
