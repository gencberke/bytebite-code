//! Pane selection and transient surfaces. Only the window holds the views.
use super::*;

#[derive(Default)]
pub(super) struct WindowState {
    pub layout: navigation::Layout,
    pub active: TabId,
    pub sidebar: bool,
    pub sidebar_width: f32,
    pub peek: sidebar::Peek,
    pub switching_peer: bool,
    pub navigation_revision: u64,
    pub checkout: bool,
    pub remote: Option<TabId>,
    pub library: bool,
    pub settings: bool,
    pub setup_pending: bool,
    pub searching: bool,
    pub search_return: Option<FocusHandle>,
    pub importing: bool,
    pub popover: Option<Popover>,
    /// Session details are open beside the conversation (D-107).
    pub details: bool,
    pub menu_anchor: Bounds<Pixels>,
    pub menu_trigger: Option<SharedString>,
    pub menu_return: Option<FocusHandle>,
    pub filter_focus: Option<(FocusHandle, FocusHandle)>,

    // What the tabs, readers and panels currently show. Only
    // `Desktop::sync_selection` writes these, before anything can read them.
    // The shown Side chat, wherever it is mounted.
    pub side_focus: Option<FocusHandle>,
    pub session: Option<String>,
    pub draft: bool,
    pub archive: Option<ArchiveSelection>,
    pub peer_selection: Option<(crate::remote::Peer, crate::peer::Destination)>,
    pub reader: Option<WeakEntity<PeerView>>,
    pub find: bool,
    pub visible: Vec<TabId>,
    pub active_views: Vec<TabId>,
    pub attachment: bool,
    pub gallery: bool,
    pub expanded: bool,
}

impl Desktop {
    // Any explicit move or edit outdates work that would steal the selection.
    pub(super) fn moved(&self, cx: &mut App) {
        self.window_state
            .update(cx, |s, _| s.navigation_revision += 1);
    }

    pub(super) fn set_checkout(&mut self, view: Option<Entity<Checkout>>, cx: &mut App) {
        self.window_state
            .update(cx, |s, _| s.checkout = view.is_some());
        self.checkout = view;
    }

    pub(super) fn state<'a>(&self, cx: &'a App) -> &'a WindowState {
        self.window_state.read(cx)
    }
}

impl WindowState {
    pub fn ordinary_session(&self) -> Option<&str> {
        self.session.as_deref().filter(|_| self.archive.is_none())
    }
    pub fn close_menu(&mut self) -> Option<Popover> {
        self.menu_trigger = None;
        self.menu_return = None;
        self.filter_focus = None;
        self.popover.take()
    }

    pub fn active_conversation(&self, key: TabId, replaced: bool, side: Option<TabId>) -> bool {
        !self.on_remote_tab() && ((self.active == key && !replaced) || side == Some(key))
    }

    pub fn visible_conversation(
        &self,
        key: TabId,
        replaced: bool,
        tabs: &HashMap<TabId, Entity<Conversation>>,
        side_parent: Option<TabId>,
    ) -> bool {
        self.visible_tabs(tabs)
            .any(|main| (!replaced && main == key) || side_parent == Some(main))
    }

    pub fn focused_tab(&self) -> TabId {
        self.remote.unwrap_or(self.active)
    }

    pub fn on_remote_tab(&self) -> bool {
        self.remote.is_some()
    }

    pub fn onboarding(&self) -> bool {
        self.setup_pending
    }

    /// The hover reveal covers panes without changing the saved sidebar.
    pub fn peeking(&self) -> bool {
        matches!(self.peek, sidebar::Peek::Open | sidebar::Peek::Withdrawn)
    }

    pub fn side_focused(&self, window: &Window, cx: &App) -> bool {
        let focus = self.side_focus.as_ref();
        focus.is_some_and(|focus| focus.contains_focused(window, cx))
    }

    pub fn workspace_covered(&self) -> bool {
        self.importing || self.settings || self.onboarding() || self.library
    }

    pub fn conversation_replaced(&self) -> bool {
        self.workspace_covered() || self.on_remote_tab()
    }

    pub fn covered(&self) -> bool {
        self.conversation_replaced() || self.searching
    }

    pub fn visible_tabs(
        &self,
        tabs: &HashMap<TabId, Entity<Conversation>>,
    ) -> impl Iterator<Item = TabId> + use<> {
        // A split has at most two panes. Release the state before updating a view.
        [self.layout.panes.first(), self.layout.panes.get(1)]
            .map(|p| {
                p.map(|pane| pane.current)
                    .filter(|key| tabs.contains_key(key))
            })
            .into_iter()
            .flatten()
    }

    pub fn shows(&self, key: TabId) -> bool {
        self.layout.panes.iter().take(2).any(|p| p.current == key)
    }

    pub fn other_tab(&self, tabs: &HashMap<TabId, Entity<Conversation>>) -> Option<TabId> {
        self.visible_tabs(tabs).find(|k| *k != self.active)
    }
}

// The owning views supply the current overlays before the dialog check borrows App.
pub(super) fn modal_blocks_input(
    window_state: &Entity<WindowState>,
    expanded: bool,
    gallery: bool,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let state = window_state.read(cx);
    use gpui_component::WindowExt;
    // Desktop::new focuses the initial draft before Root::new installs
    // the dialog state. No component dialog can exist at that point.
    window.has_active_prompt()
        || (!state.conversation_replaced() && expanded)
        || (!state.covered() && state.popover.is_none() && gallery)
        || (window.root::<gpui_component::Root>().is_some() && window.has_active_dialog(cx))
}

pub(super) struct ArchiveSelection {
    pub epoch: String,
    pub observed: u32,
    pub archived_at_ms: f64,
}
