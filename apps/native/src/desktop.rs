//! Window composition and lifetime. Each open pane owns its input, scroll anchor,
//! pending action and history reads. The whole window shares one engine stream.
#[cfg(feature = "driver")]
#[path = "acceptance.rs"]
pub(crate) mod acceptance;
mod app_updates;
use bytebite_code_native::appearance::Appearance;
mod branches;
mod choices;
mod chrome;
mod composer;
mod conversation;
mod delivery;
mod details;
mod display_rate;
mod draft;
mod editor;
mod external;
mod fading_line;
mod file_viewer;
mod hidden_history;
mod intake;
mod lifetime;
mod menus;
mod navigation;
use bytebite_code_native::notices::{NoticeSink, Notices};
mod archive_wait;
mod pages;
mod primitives;
mod readers;
mod recovery;
mod region;
mod repaint;
mod requests;
mod sidebar;
mod sidebar_events;
mod status;
use region::Region;
use sidebar::{Sidebar, SidebarEvent};
#[derive(Clone)]
struct Services {
    model: Entity<Model>,
    window_state: Entity<WindowState>,
    submissions: Entity<Submissions>,
    notices: Entity<Notices>,
    attention: Entity<conversation::Attention>,
}
#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod color_drag;
#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod scene_rest;
mod surfaces;
#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod test_window;
use bytebite_code_native::submissions::{Submissions, Submit};
mod usage_watch;
mod window_layout;
mod window_state;
pub(crate) use window_layout::WindowLayout;
use window_state::WindowState;

use crate::{
    activity,
    awake::Awake,
    checkout::{Checkout, CheckoutEvent},
    commands::{Commands, CommandsEvent},
    connection::{Connection, Delivery, Model},
    extensions::{Extensions, ExtensionsEvent},
    history::History,
    host::Host,
    inspector::{EditorAttempt, EditorOrigin, EditorStatus, Inspector, InspectorEvent},
    message, motion,
    peer::{PeerEvent, PeerView, Retained},
    preferences::{Preferences, PreferencesEvent, SharedViews},
    preview,
    remote::Remote,
    scene::Scene,
    search::{SearchEvent, SearchView},
    theme::{self, Palette},
    usage,
};
use async_channel::{Receiver, Sender};
use bytebite_code_contracts::{
    BranchTarget, Command, CommandReceipt, EngineEvent, EngineUpdate, HistoryItem,
    HistoryTextValue, ItemKind, ModelSelection, QuestionAnswer, SessionSummary, Setting,
    SwitchBranchRequest, TurnOverview, TurnStatus, WorkModes,
};
use bytebite_code_native::archive::LocalArchive;
use bytebite_code_native_client::delivery::{
    self as edits, Composers, Draft, Editor, LocalMessages,
};
use bytebite_code_native_client::{connection::Changes, dispatch::Purpose};
use gpui::{prelude::*, *};
use gpui_component::{
    Theme, ThemeMode,
    input::{InputEvent, Textarea, TextareaState},
};
use primitives::{fill, *};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::{Duration, Instant},
};
use uuid::Uuid;

type TabId = u64;
type Cx<'a> = Context<'a, Desktop>;
type Stream = (Connection, Model, Receiver<Delivery>);

fn id() -> String {
    Uuid::new_v4().to_string()
}

struct RetainedStop {
    epoch: String,
    parent: Option<String>,
    turn: TurnOverview,
}

struct Conversation {
    composers: std::rc::Rc<Composers>,
    suggestions: Entity<Commands>,
    responses: Entity<requests::Responses>,
    pages: Entity<pages::Cards>,
    controls: conversation::Controls,
    local_archive: Entity<LocalArchive>,
    key: TabId,
    /// The scrolling part. Streamed text draws only this again.
    body: Entity<Region<Self, f32>>,
    /// Everything under it, up to the composer.
    foot: Entity<Region<Desktop, conversation::Foot>>,
    /// A second field in the foot that has the caret, such as a queue edit.
    foot_field: Option<(EntityId, gpui::Subscription)>,
    services: Services,
    workspace: bytebite_code_native_client::workspace_access::LocalWorkspace,
    #[cfg(feature = "driver")]
    transcript_renders: std::rc::Rc<std::cell::Cell<u64>>,
    #[cfg(feature = "driver")]
    composer_renders: std::rc::Rc<std::cell::Cell<u64>>,
    editor: Editor,
    editor_attempt: Option<std::rc::Rc<EditorAttempt>>,
    // Archive membership never enters the active session snapshot.
    archive: Option<bytebite_code_native_client::workspace_access::LocalArchiveEntry>,
    archive_restore: Option<String>,
    session: Option<String>,
    input: Entity<TextareaState>,
    _listen: gpui::Subscription,
    _caret: gpui::Subscription,
    draft: Draft,
    media: Entity<crate::media::Media>,
    previews: Entity<conversation::Previews>,
    conversation: conversation::ConversationState,
    sending: Option<String>,
    deferred_delivery: Option<Box<conversation::Deferred>>,
    // Held only until the window hears that a check or fork confirmed it.
    proof: Option<Result<crate::connection::CommandOutcome, String>>,
    fork_wait: Option<branches::binding::Wait>,
    saving: draft::DraftSave,
    intake: intake::Intake,
    draft_files: HashMap<String, edits::DraftFile>,
    uncertain: bool,
    receipts: edits::ReceiptHints,
    checking_delivery: bool,
    fault: Option<String>,
    history: Option<History>,
    // Control reads outlive transcript failures but never a connection gap.
    fallback_control: Option<Box<bytebite_code_contracts::SessionControl>>,
    control_reading: bool,
    control_floor: u32,
    retained_stop: Option<Box<RetainedStop>>,
    generation: u64,
    // Explicit navigation blocks conflicting actions. Recovery reads do not.
    opening: Option<u64>,
    loading: conversation::loading::Loading,
    paging: Option<crate::history::Edge>,
    list: ListState,
    expanded: HashSet<String>,
    pending_branch: Option<SwitchBranchRequest>,
}

impl Conversation {
    fn empty_composer(&self, cx: &App) -> bool {
        self.draft == Draft::default()
            && self.input.read(cx).text().len() == 0
            && !self.input.read(cx).is_composing()
    }

    fn update_history(&mut self, update: impl FnOnce(&mut History)) {
        self.invalidate_gallery();
        self.splice_history(update);
    }

    /// Text that grows belongs to a Turn at work, which has no pictures in the
    /// gallery. It can only push older rows out.
    fn grow_history(&mut self, update: impl FnOnce(&mut History)) {
        let loaded = |tab: &Self| {
            let history = tab.history.as_ref()?;
            Some((history.window(), history.item_before.len()))
        };
        let before = loaded(self);
        self.splice_history(update);
        if loaded(self) != before {
            self.invalidate_gallery();
        }
    }

    // Splice only the two changed edges. GPUI tracks the measured rows and
    // scroll anchor inside the overlap, even when the row count is unchanged.
    fn splice_history(&mut self, update: impl FnOnce(&mut History)) {
        let Some(history) = self.history.as_mut() else {
            return;
        };
        let old = history.window();
        let limited = history.limited;
        update(history);
        let new = history.window();
        let len = history.turns.len();
        // The last resident row can stop being the live end when an earlier
        // read fills the history budget. Layout must not follow this edge.
        if history.has_newer && old != new {
            self.list.set_follow_mode(FollowMode::Normal);
        }
        if old.start != new.start || limited != history.limited {
            self.conversation
                .page
                .preserve(&self.list, history, new.start - old.start);
        }
        if old == new {
            return;
        }
        if old.end <= new.start || new.end <= old.start {
            self.list.reset(len);
            return;
        }
        if new.start != old.start {
            let shift = new.start - old.start;
            self.list
                .splice(0..shift.max(0) as usize, (-shift).max(0) as usize);
        }

        let count = self.list.item_count();
        if len != count {
            self.list
                .splice(count.min(len)..count, len.saturating_sub(count));
        }
    }

    fn control(&self) -> Option<&bytebite_code_contracts::SessionControl> {
        self.history
            .as_ref()
            .map(|history| &history.control)
            .or_else(|| self.current_fallback())
    }

    fn active_turn(&self) -> Option<&TurnOverview> {
        self.control()
            .and_then(|control| control.latest_turn.as_ref())
            .or_else(|| self.retained_stop.as_ref().map(|stop| &stop.turn))
            .filter(|turn| {
                turn.status.is_active() && Some(&turn.session_id) == self.session.as_ref()
            })
    }
}

#[derive(Clone, PartialEq, Eq)]
enum Popover {
    Model(TabId),
    Permissions(TabId),
    Workspace(TabId),
    Session(String),
    Project(String),
    Usage,
    Resources,
    Updates,
    Activity,
    ArchiveIds(sidebar::ArchiveTarget),
    PeerSession(activity::preview::PeerRow),
    ReaderSession(TabId, String, String),
    Shortcuts,
    Awake,
    Checkout,
    Environment,
}

#[derive(Default)]
struct Batch {
    changes: Changes,
    new_activity_workspace: bool,
    children_changed: bool,
    restored_tab: bool,
    retry: HashSet<TabId>,
    controls: HashSet<TabId>,
    archived_while_loading: HashSet<TabId>,
    histories: HashSet<TabId>,
}

pub struct Desktop {
    window_state: Entity<WindowState>,
    external: Option<external::Import>,
    responses: Entity<requests::Responses>,
    launch: Entity<choices::workspace::Launch>,
    focus_checks: choices::accounts::FocusChecks,
    model_picker: Option<Entity<choices::model::Picker>>,

    environment: choices::Environment,
    host: Arc<Host>,
    composers: std::rc::Rc<Composers>,
    branches: branches::State,
    notifications: bytebite_code_native::notifications::Notifications,
    model: Entity<Model>,
    _connection: Connection,
    _receive: Task<()>,
    submissions: Entity<Submissions>,
    status_requests: Entity<bytebite_code_native::dispatch::StatusRequests>,
    awake: Awake,
    remote: Remote,
    readers: readers::ReaderTabs,
    remote_drafts: crate::peer::Parked,
    attachment_budget: crate::peer::WindowBudget,
    extensions: Entity<Extensions>,
    suggestions: Entity<Commands>,
    checkout: Option<Entity<Checkout>>,
    preparing: Option<(TabId, Draft, String)>,
    recovery: recovery::Recovery,
    usage_watch: usage_watch::State,
    close_phase: lifetime::Phase,
    question: Option<lifetime::Question>,
    start_pending: bool,
    app_updates: bytebite_code_native_client::app_updates::AppUpdates,
    upgrade_notice: bool,
    #[cfg(feature = "driver")]
    editor_probe: Option<acceptance::EditorProbe>,
    notices: Entity<Notices>,
    attention: Entity<conversation::Attention>,

    tabs: HashMap<TabId, Entity<Conversation>>,
    other_panel: Option<navigation::OtherPanel>,
    next_tab: TabId,
    navigation: navigation::Navigation,
    window_layout: window_layout::Store,
    sidebar: Entity<Sidebar>,
    frame: Entity<repaint::Frame<Self>>,
    bar: Entity<Region<Self, chrome::Bar>>,
    bar_drag: region::DragArea,
    title_drag: region::TitleDrag,
    /// One for each pane slot.
    strips: [chrome::TabStrip; 2],
    menu_focus: FocusHandle,
    status: Entity<Region<Self, status::Footer>>,
    /// The right panel of each pane slot in its last frame, and its page.
    /// Empty after a change that the panels can also show.
    panel_pages: std::cell::RefCell<[chrome::ShownPanel; 2]>,
    /// The cached views were told of the changes in the next frame.
    refreshed: bool,
    covered_pages: bool,
    panel_width: f32,
    drag: Option<chrome::Resize>,
    file_drag: Option<intake::Drag>,
    #[cfg(feature = "driver")]
    render_count: u64,
    #[cfg(feature = "driver")]
    receipt_log: Vec<(Purpose, bool)>,
    #[cfg(feature = "driver")]
    transcript_renders: std::rc::Rc<std::cell::Cell<u64>>,
    #[cfg(feature = "driver")]
    composer_renders: std::rc::Rc<std::cell::Cell<u64>>,
    details: Option<Entity<details::Details>>,
    details_card: Entity<Region<Self, details::Card>>,
    sidebar_toggle: FocusHandle,
    escape_press: chrome::EscapePress,
    _stop_keys: gpui::Subscription,
    escape: Option<chrome::StopConfirmation>,
    scene: Entity<Scene>,
    archive: Entity<LocalArchive>,
    preferences: Entity<Preferences>,
    inspector: Entity<Inspector>,
    show_inspector: bool,
    file_viewer: file_viewer::FileViewer,
    panel_store: crate::inspector::PanelStore,
    panel_owner: Option<(String, String)>,
    panel_side: bool,
    panel_drained: Option<Sender<()>>,
    search: Option<Entity<SearchView>>,
    search_picks: crate::search::Picks,
    pages: Entity<pages::Cards>,
    focus: FocusHandle,
}

impl Desktop {
    fn tab<'a>(&self, key: TabId, cx: &'a App) -> Option<&'a Conversation> {
        self.tabs.get(&key).map(|view| view.read(cx))
    }

    #[cfg(feature = "driver")]
    fn active_tab<'a>(&self, cx: &'a App) -> Option<&'a Conversation> {
        self.tab(self.state(cx).active, cx)
    }

    pub(crate) fn prepare_for_quit(&mut self, cx: &mut App) {
        if self.close_phase == lifetime::Phase::Restarting {
            // The history and application locks may already belong to the new process.
            return;
        }
        self.flush_drafts(cx);
        self.flush_layout(cx);
        self.pages.update(cx, |pages, _| pages.clear());
        self.awake.end();
    }

    pub fn new(
        host: Arc<Host>,
        (composers, results): LocalMessages,
        remote: Remote,
        (connection, model, events): Stream,
        layout: WindowLayout,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Self {
        let palette = Palette::from_settings(&model.settings, dark(window));
        let mut style = Appearance::new(palette, cx);
        Theme::change(
            if palette.dark {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            },
            Some(window),
            cx,
        );
        // Inputs read their caret policy at construction. Their theme observers
        // activate after this update, too late to see the initial theme change.
        style.sync(
            theme::appearance_from_settings(&model.settings),
            palette,
            window,
            cx,
        );
        cx.set_global(style);
        let (notifications, clicks) = bytebite_code_native::notifications::Notifications::new(
            window.is_window_active() && window.is_visible(),
        );
        notifications.connected(&model);
        #[cfg(target_os = "windows")]
        notifications.bind_taskbar(window, cx);
        cx.set_global(notifications.clone());
        Self::watch_grants(&remote, window, cx);
        let cleanup = notifications.clone();
        gpui::App::on_app_quit(cx, move |_| {
            let cleanup = cleanup.clone();
            async move {
                cleanup.shutdown().await;
            }
        })
        .detach();
        Self::watch_reopen(&host, clicks, window, cx);
        let scene = cx.new(|cx| Scene::new(host.scene_folder(), cx));
        let dispatch = composers.actions();
        let awake = Awake::new(&model.settings, &model.snapshot);
        #[cfg(all(target_os = "linux", not(any(test, feature = "acceptance"))))]
        {
            let updates = awake.updates();
            cx.spawn(async move |this, cx| {
                while updates.recv().await.is_ok() {
                    if this.update(cx, |_, cx| cx.notify()).is_err() {
                        break;
                    }
                }
            })
            .detach();
        }
        Self::watch_results(results, window, cx);
        let receive = Self::listen(events, window, cx);
        let extensions = cx.new(|cx| Extensions::new(host.workspace.clone(), window, cx));
        cx.subscribe_in(
            &extensions,
            window,
            |this, _, event: &ExtensionsEvent, window, cx| this.extension_event(event, window, cx),
        )
        .detach();
        let suggestions = cx.new(|cx| Commands::new(host.workspace.clone(), window, cx));
        cx.subscribe_in(
            &suggestions,
            window,
            |this, _, event: &CommandsEvent, window, cx| this.command_event(event, window, cx),
        )
        .detach();
        cx.observe(&suggestions, |this, _, cx| {
            // A new Session draws them inside its own view.
            let key = this.state(cx).active;
            if let Some(view) = this.tabs.get(&key)
                && view.read(cx).session.is_none()
            {
                App::notify(cx, view.entity_id());
            }
            if let Some(foot) = this.tab(key, cx).map(|tab| tab.foot.entity_id()) {
                App::notify(cx, foot);
            }
        })
        .detach();
        let responses = cx.new(|_| requests::Responses::default());
        cx.observe(&responses, |this, _, cx| this.redraw(cx))
            .detach();
        let status_requests =
            cx.new(|_| bytebite_code_native::dispatch::StatusRequests::new(dispatch.clone()));
        cx.observe(&status_requests, |this, _, cx| {
            if matches!(
                this.state(cx).popover,
                Some(Popover::Usage | Popover::Updates)
            ) {
                this.redraw(cx);
            }
        })
        .detach();
        let notices = cx.new(|_| Notices::default());
        cx.observe(&notices, |this, _, cx| this.redraw(cx)).detach();
        let submissions = cx.new(|_| Submissions::new(dispatch.clone(), notices.clone()));
        cx.observe(&submissions, |_, _, cx| cx.notify()).detach();
        let archive = cx.new(|_| LocalArchive::new(host.workspace.clone(), submissions.clone()));
        cx.observe(&archive, |_, _, cx| cx.notify()).detach();
        let preferences = cx.new(|cx| {
            Preferences::new(
                &host,
                remote.clone(),
                submissions.clone(),
                SharedViews {
                    archive: archive.clone(),
                    status_requests: status_requests.clone(),
                    scene: scene.clone(),
                },
                window,
                cx,
            )
        });
        cx.observe(&preferences, |this, _, cx| {
            this.sync_usage_watch(cx);
            if this.notifications.save_feedback().is_some()
                || this.archive.read(cx).tray().is_some()
            {
                this.redraw(cx);
            }
        })
        .detach();
        cx.subscribe_in(
            &preferences,
            window,
            |this, _, event: &PreferencesEvent, window, cx| {
                this.preferences_event(event, window, cx)
            },
        )
        .detach();
        let inspector = Self::make_inspector(&host, window, cx);
        let file_viewer = file_viewer::FileViewer::new(&host, window, cx);
        let activity = sidebar::activity_view(&model);
        let focus = cx.focus_handle();
        let branches = branches::State::open(host.branches(&dispatch));
        let pages = pages::Cards::open(host.page_recovery(), cx);
        // Only a readable startup snapshot can establish that setup is
        // needed. A later write failure is not evidence of completion.
        let skip_setup = cfg!(feature = "acceptance")
            && std::env::var_os("BYTEBITE_CODE_NATIVE_FIRST_RUN").is_none();
        let setup_pending = !skip_setup
            && model
                .snapshot
                .storage
                .as_ref()
                .is_none_or(|s| s.error.is_none())
            && model
                .setting("firstRun.completed")
                .and_then(|v| v.as_bool())
                != Some(true);
        let model = cx.new(|_| model);
        let window_state = cx.new(|_| WindowState {
            setup_pending,
            sidebar: layout.saved.sidebar,
            sidebar_width: layout.saved.sidebar_width,
            ..Default::default()
        });
        let attention = cx.new(|cx| {
            conversation::Attention::new(
                model.clone(),
                notices.clone(),
                submissions.clone(),
                status_requests.clone(),
                cx,
            )
        });
        Self::watch_attention(&attention, window, cx);
        let services = Services {
            model: model.clone(),
            window_state: window_state.clone(),
            submissions: submissions.clone(),
            notices: notices.clone(),
            attention: attention.clone(),
        };
        let launch = cx.new(|_| {
            choices::workspace::Launch::new(services.clone(), host.workspace_preferences())
        });
        cx.observe(&launch, |_, _, cx| cx.notify()).detach();
        cx.subscribe_in(&launch, window, |this, _, chosen, window, cx| {
            this.choose_place(chosen, window, cx)
        })
        .detach();
        let sidebar_toggle = cx.focus_handle().tab_stop(true);
        let rail = cx.new(|cx| Sidebar {
            services,
            host: host.clone(),
            remote: remote.clone(),
            archive: archive.clone(),
            preferences: preferences.clone(),
            sidebar_toggle: sidebar_toggle.clone(),
            focus: focus.clone(),
            activity,
            collapsed: layout.saved.collapsed,
            show_counts: HashMap::new(),
            sidebar_rows: vec![],
            sidebar_clock: None,
            sidebar_state: sidebar::State::new(layout.filters),
            sidebar_list: ListState::new(0, ListAlignment::Top, px(240.)),
            session_rows: sidebar::SessionRows::new(cx),
            head: Region::fitted(cx, Sidebar::draw_head),
            tray: Region::fitted(cx, Sidebar::draw_tray),
            frame: repaint::Frame::new(cx),
            peek_focus: cx.focus_handle(),
            session_menu_rename: cx.focus_handle().tab_stop(true),
            archive_heading: cx.focus_handle().tab_stop(true),
        });
        cx.subscribe_in(&rail, window, |this, _, event: &SidebarEvent, w, cx| {
            this.sidebar_event(event, w, cx)
        })
        .detach();
        // Its clock also carries the marks in the tab strips.
        cx.observe(&rail, |this, _, cx| this.redraw_rail(cx))
            .detach();
        Self::watch_changes(cx);
        let mut this = Self {
            external: None,
            responses,
            launch,
            focus_checks: Default::default(),
            model_picker: None,
            environment: Default::default(),
            branches,
            notifications,
            usage_watch: usage_watch::State::new(
                host.local_settings.watch_usage(),
                window.visibility() == WindowVisibility::Visible,
            ),
            app_updates: host.app_updates(
                bytebite_code_native_client::app_updates::Channel::saved(
                    model
                        .read(cx)
                        .setting(bytebite_code_native_client::app_updates::CHANNEL),
                ),
            ),
            upgrade_notice: host.show_upgrade_notice(),
            host,
            composers: std::rc::Rc::new(composers),
            model,
            _connection: connection,
            _receive: receive,
            submissions,
            status_requests,
            awake,
            remote,
            readers: Default::default(),
            remote_drafts: Default::default(),
            attachment_budget: Default::default(),
            extensions,
            suggestions,
            checkout: None,
            preparing: None,
            recovery: Default::default(),
            close_phase: Default::default(),
            question: None,
            start_pending: true,
            #[cfg(feature = "driver")]
            editor_probe: None,
            notices,
            attention,

            tabs: HashMap::new(),
            other_panel: None,
            next_tab: 1,
            navigation: navigation::Navigation::default(),
            window_layout: window_layout::Store::new(layout.saved.frame),
            sidebar: rail,
            frame: repaint::Frame::new(cx),
            bar: Region::new(cx, Self::draw_bar),
            bar_drag: Default::default(),
            title_drag: Default::default(),
            strips: std::array::from_fn(|_| chrome::TabStrip::new(cx)),
            menu_focus: cx.focus_handle(),
            status: Region::fitted(cx, Self::draw_status),
            panel_pages: Default::default(),
            refreshed: false,
            covered_pages: false,
            panel_width: layout.saved.panel_width,
            drag: None,
            file_drag: None,
            #[cfg(feature = "driver")]
            render_count: 0,
            #[cfg(feature = "driver")]
            receipt_log: Vec::new(),
            #[cfg(feature = "driver")]
            transcript_renders: Default::default(),
            #[cfg(feature = "driver")]
            composer_renders: Default::default(),
            details: None,
            details_card: Region::fitted(cx, Self::draw_details),
            sidebar_toggle,
            escape_press: chrome::EscapePress::Up,
            _stop_keys: Self::watch_stop_keys(window, cx),
            escape: None,
            scene,
            archive,
            preferences,
            window_state,
            inspector,
            show_inspector: false,
            file_viewer,
            panel_store: Default::default(),
            panel_owner: None,
            panel_side: false,
            panel_drained: None,
            search: None,
            search_picks: Default::default(),
            pages,
            focus,
        };
        this.rebuild_sidebar(cx);
        this.panel_store.connect(this.model.read(cx));
        this.reconcile_panels(true, cx);
        this.open(None, true, window, cx);
        this.restore_project(true, cx);
        this.sync_initial_provider(cx);
        this.sync_branches(window, cx);
        Self::watch_window(window, cx);
        this
    }

    fn watch_grants(remote: &Remote, window: &Window, cx: &mut Cx) {
        // A parked composer has no reader of its own. Observe the existing
        // status reads from the environment picker and Settings without polling.
        let mut grants = remote.grant_changes();
        cx.spawn_in(window, async move |this, cx| {
            while grants.changed().await.is_ok() {
                // Closing a reader can call back into the directory. Release
                // the watch borrow before touching any view.
                let directory = grants.borrow_and_update().clone();
                if this
                    .update_in(cx, |this, window, cx| {
                        this.sidebar.update(cx, |s, cx| {
                            activity::preview::check_grant(s, directory.as_ref(), cx)
                        });
                        this.sidebar.update(cx, |rail, cx| {
                            rail.check_archive_grants(directory.as_ref(), cx)
                        });
                        if let Some(directory) = directory.as_ref() {
                            this.remote_drafts.reconcile(directory);
                            for view in this.mounted_readers() {
                                view.update(cx, |v, _| v.clear_read_marks(Some(directory)));
                            }
                            this.sidebar
                                .update(cx, |rail, cx| rail.check_activity_grants(directory, cx));
                            this.retire_readers(Some(directory), window, cx);
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    fn watch_reopen(
        host: &Host,
        clicks: async_channel::Receiver<String>,
        window: &Window,
        cx: &mut Cx,
    ) {
        if let Some(requests) = host.reopen.clone() {
            cx.spawn_in(window, async move |this, cx| {
                while requests.recv().await.is_ok() {
                    if this
                        .update_in(cx, |this, window, cx| this.reopen(window, cx))
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .detach();
        }
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(session) = clicks.recv().await {
                if this
                    .update_in(cx, |this, window, cx| {
                        this.reopen(window, cx);
                        this.open_notification(session, window, cx);
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    fn watch_results(
        results: bytebite_code_native_client::dispatch::Receipts,
        window: &Window,
        cx: &mut Cx,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            while let Ok((token, purpose, result)) = results.recv().await {
                if this
                    .update_in(cx, |this, window, cx| {
                        #[cfg(feature = "driver")]
                        {
                            let accepted = result.as_ref().is_ok_and(|r| r.receipt().accepted);
                            if !this.receipt_log.contains(&(purpose, accepted)) {
                                this.receipt_log.push((purpose, accepted));
                            }
                        }
                        this.received(purpose, &token, result, window, cx);
                        this.flush_selection(cx);
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    /// The component library fills the window with an opaque color, which would
    /// cover the window material. The desktop paints every surface itself.
    pub(crate) fn root(
        desktop: Entity<Self>,
        window: &mut Window,
        cx: &mut Context<gpui_component::Root>,
    ) -> gpui_component::Root {
        let root = gpui_component::Root::new(desktop, window, cx).bg(transparent_black());
        if cfg!(target_os = "linux") {
            // The app draws its own frame there, without a shadow, as the web app does.
            root.undecorated()
        } else {
            root
        }
    }

    fn watch_window(window: &mut Window, cx: &mut Cx) {
        display_rate::follow(window);
        cx.observe_window_bounds(window, |this, window, cx| {
            display_rate::follow(window);
            this.schedule_layout(window, cx);
        })
        .detach();
        // A display can change its rate while the window stays where it is.
        cx.observe_window_display(window, |_, window, _| display_rate::follow(window))
            .detach();
        cx.observe_window_appearance(window, |this, window, cx| this.sync_surface(window, cx))
            .detach();
        cx.observe_window_visibility(window, |this, visibility, window, cx| {
            display_rate::follow(window);
            this.sync_attachments(window, cx);
            let visible = visibility == WindowVisibility::Visible;
            if !visible {
                this.sidebar
                    .update(cx, |rail, cx| rail.dismiss_session_preview(cx));
                this.sidebar
                    .update(cx, |rail, cx| rail.close_sidebar_peek(window, cx));
                this.settle_reveals(cx);
                #[cfg(target_os = "linux")]
                crate::preview::pause_all();
            } else if cfg!(target_os = "linux") {
                // Only a new paint resumes a paused page, and a region that
                // did not change would show its last frame.
                window.refresh();
            }
            this.sync_window_reads(visible, cx);
            if let Some(search) = &this.search {
                search.update(cx, |view, cx| view.refresh_find(window, cx));
            }
            this.notifications
                .foreground(visible && window.is_window_active());
            // The next visible paint reconsiders only cards in the viewport.
            cx.notify();
        })
        .detach();
        cx.observe_window_activation(window, |this, window, cx| {
            // A variable rate that becomes fixed at the same maximum is not announced.
            display_rate::follow(window);
            this.notifications
                .foreground(window.is_window_active() && window.is_visible());
            if !window.is_window_active() {
                this.pause_updated_notice();
                this.sidebar
                    .update(cx, |rail, cx| rail.dismiss_session_preview(cx));
                this.sidebar
                    .update(cx, |rail, cx| rail.close_sidebar_peek(window, cx));
                this.cancel_pending_copies(cx);
                this.escape_press = chrome::EscapePress::Up;
                let disarmed = this.escape.take().is_some();
                if this.pages.update(cx, |pages, _| pages.close_files()) || disarmed {
                    cx.notify();
                }
            }
            if window.is_window_active() {
                // macOS and Windows sample accessibility settings on demand.
                #[cfg(any(target_os = "macos", target_os = "windows"))]
                if cx.global::<Appearance>().preferences.motion
                    == bytebite_code_contracts::MotionPreference::System
                {
                    gpui_base::apply_system_reduce_motion(cx);
                }
                this.resume_viewer_page(window, cx);
                if let Some(details) = &this.details {
                    details.update(cx, |view, cx| view.refresh_changes(true, cx));
                }
                this.check_accounts_on_focus(cx);
                this.sidebar
                    .update(cx, |rail, cx| rail.refresh_activity_checkouts(cx));
            }
            if window.is_window_active() && !cfg!(feature = "acceptance") {
                this.preferences
                    .update(cx, |prefs, cx| prefs.refresh_notifications(cx));
                let engine = this.host.workspace.clone();
                tokio::spawn(async move {
                    engine.check_provider_updates_on_focus().await;
                });
            }
            this.sync_surface(window, cx);
        })
        .detach();
    }

    fn preferences_event(&mut self, event: &PreferencesEvent, window: &mut Window, cx: &mut Cx) {
        if let PreferencesEvent::ReviewRemoval(request) = event {
            self.preferences.update(cx, |prefs, cx| {
                prefs.review_removal(request, &self.model, window, cx)
            });
            return;
        }
        if let PreferencesEvent::SidebarSubmitted { token, value } = event {
            self.sidebar.update(cx, |rail, cx| {
                rail.sidebar_submitted(token.clone(), value.clone(), cx)
            });
            return;
        }
        if matches!(event, PreferencesEvent::SigningOut) {
            for view in self.mounted_readers() {
                view.update(cx, |v, _| v.clear_read_marks(None));
            }
            self.sidebar
                .update(cx, |rail, cx| rail.suspend_activity_for_sign_out(cx));
            self.remote_drafts = Default::default();
            self.retire_readers(None, window, cx);
            return;
        }
        if matches!(event, PreferencesEvent::AppearancePreviewed) {
            self.sync_surface(window, cx);
            return;
        }
        if let PreferencesEvent::OpenPeer(peer, label) = event {
            self.open_peer(peer.clone(), label.clone(), window, cx);
            return;
        }
        if let PreferencesEvent::OpenArchive(entry) = event {
            self.open_archived(entry.clone(), window, cx);
            return;
        }
        self.supersede_traversal();
        self.window_state
            .update(cx, |state, _| state.settings = false);
        if matches!(event, PreferencesEvent::Close) {
            self.window_state
                .update(cx, |state, _| state.layout.settings_slot = None);
        }
        self.preferences.update(cx, |prefs, cx| prefs.hide(cx));
        self.sync_surface(window, cx);
        self.focus_editor(window, cx);
    }

    /// The draft takes a comment unless it is being sent or holds a queued message.
    fn draft_ready(&self, cx: &App) -> bool {
        self.tabs.get(&self.state(cx).active).is_none_or(|tab| {
            let tab = tab.read(cx);
            tab.sending.is_none() && !tab.editing_queue()
        })
    }

    fn make_inspector(host: &Host, window: &mut Window, cx: &mut Cx) -> Entity<Inspector> {
        let inspector = cx.new(|cx| Inspector::new(host.workspace.clone(), window, cx));
        let desktop = cx.weak_entity();
        inspector.update(cx, |view, _| {
            view.set_draft_check(move |cx| {
                desktop
                    .upgrade()
                    .is_none_or(|desktop| desktop.read(cx).draft_ready(cx))
            })
        });
        cx.observe(&inspector, |this, source, cx| {
            this.prune_file_pages(cx);
            this.mark_shown_children(cx);
            // A native browser child can draw over an ordinary GPUI overlay.
            if this.pages.read(cx).active() && source.read(cx).expanded_file() {
                this.pages.update(cx, |pages, _| pages.cover());
                cx.notify();
            }
            if (this.inspector == source && this.panel_side) || this.other_has_side(&source) {
                this.redraw(cx);
            }
        })
        .detach();
        cx.subscribe_in(
            &inspector,
            window,
            |this, source, event: &InspectorEvent, window, cx| {
                if let InspectorEvent::PanelChanged {
                    id,
                    workspace,
                    panel,
                } = event
                {
                    this.panel_changed(source, id, workspace, panel, window, cx);
                    return;
                }
                if !this.focus_inspector_source(source, window, cx) {
                    return;
                }
                match event {
                    // Only the viewer over the window has the way aside.
                    InspectorEvent::PanelChanged { .. } | InspectorEvent::Aside => return,
                    InspectorEvent::StopTask(command) => {
                        let allowed = this.show_inspector
                            && !this.state(cx).on_remote_tab()
                            && !this.state(cx).settings
                            && !this.state(cx).library
                            && command.session_id().is_some_and(|id| {
                                this.tab(this.state(cx).active, cx)
                                    .and_then(|tab| tab.session.as_deref())
                                    == Some(id)
                                    && this
                                        .model
                                        .read(cx)
                                        .session(id)
                                        .is_some_and(|s| s.archive.is_none())
                            });
                        if !allowed
                            || !this
                                .submissions
                                .send(Purpose::StopTask, command.clone(), cx)
                        {
                            this.inspector.update(cx, |view, cx| {
                                view.task_receipt(
                                    command.id(),
                                    &Err("Task stop was not sent.".into()),
                                    window,
                                    cx,
                                )
                            });
                        }
                    }
                    InspectorEvent::PreviewHtml(file) => this.preview_file(file, window, cx),
                    InspectorEvent::ExpandHtml(id) => this.expand_file(id, window, cx),
                    InspectorEvent::SideChat(id) => {
                        let key = this.state(cx).active;
                        if this.summary(key, cx).is_some_and(|s| &s.id == id)
                            && this.side_tool_available(key, cx)
                        {
                            this.open_side(key, window, cx);
                        }
                    }
                    InspectorEvent::CloseSideChat(id) => this.close_side_tab(id, window, cx),
                    InspectorEvent::Close => this.toggle_panel(window, cx),
                    InspectorEvent::Comment {
                        session_id,
                        workspace,
                        comment,
                    } => {
                        let key = this.state(cx).active;
                        let matches = this.summary(key, cx).is_some_and(|session| {
                            &session.id == session_id
                                && &session.workspace == workspace
                                && session.archive.is_none()
                        });
                        let result = if matches {
                            this.tabs[&key].update(cx, |tab, cx| {
                                tab.edit_comments(cx, |draft| {
                                    draft.comments.push(comment.clone());
                                    Ok(true)
                                })
                            })
                        } else {
                            Err("The review no longer belongs to the selected workspace.".into())
                        };
                        source.update(cx, |view, cx| {
                            view.comment_result(result.is_ok(), window, cx)
                        });
                        match result {
                            Ok(()) => this.focus_editor(window, cx),
                            Err(error) => this.notices.show(error, cx),
                        }
                    }
                    InspectorEvent::OpenEditor {
                        session_id,
                        path,
                        line,
                        column,
                    } => this.open_editor(
                        session_id,
                        path.clone(),
                        *line,
                        *column,
                        EditorOrigin::Panel,
                        cx,
                    ),
                    InspectorEvent::RetryEditor(attempt) => {
                        this.retry_editor(this.state(cx).active, attempt, cx)
                    }
                    InspectorEvent::OpenChild {
                        epoch,
                        parent,
                        child,
                    } => {
                        let valid = this.submissions.read(cx).online
                            && !this.closing()
                            && this.show_inspector
                            && &this.model.read(cx).snapshot.epoch == epoch
                            && this
                                .summary(this.state(cx).active, cx)
                                .is_some_and(|s| &s.id == parent && s.archive.is_none())
                            && this.model.read(cx).session(child).is_some_and(|s| {
                                s.archive.is_none()
                                    && s.delegated_by
                                        .as_ref()
                                        .is_some_and(|d| &d.parent_session_id == parent)
                            });
                        if valid {
                            this.open(Some(child.clone()), false, window, cx);
                        } else {
                            this.notices
                                .show("The child session is unavailable.".into(), cx);
                        }
                    }
                    InspectorEvent::OpenSession(session) => {
                        this.open(Some(session.clone()), false, window, cx)
                    }
                }
                cx.notify();
            },
        )
        .detach();
        inspector
    }

    // A missing active row can also mean Archive. Only a committed engine
    // removal can retire an editor without flushing it to a dead Session.
    fn remove_if_confirmed(&mut self, session_id: &str, window: &mut Window, cx: &mut Cx) {
        match self.composers.confirmed_missing(session_id) {
            Ok(true) => {}
            Ok(false) => return,
            Err(error) => {
                self.notices.show(error, cx);
                return;
            }
        }
        self.cancel_selection_for(session_id, cx);
        self.submissions
            .update(cx, |s, _| s.stops.remove(session_id));
        self.panel_store.remove(session_id);
        self.save_panels(cx);
        self.inspector
            .update(cx, |v, cx| v.forget_session(session_id, cx));
        if let Some(other) = &self.other_panel {
            other
                .view
                .update(cx, |v, cx| v.forget_session(session_id, cx));
        }
        self.submissions
            .update(cx, |sub, _| sub.configuration.remove(session_id));
        self.forget_inherited_source(session_id, cx);
        self.forget_side(session_id, cx);
        if let Some(key) = self
            .tabs
            .iter()
            .map(|(key, view)| (key, view.read(cx)))
            .find_map(|(k, t)| (t.session.as_deref() == Some(session_id)).then_some(*k))
        {
            self.forget_tab(key, None, window, cx);
        }
        // A busy draft writer must not resurrect this tab. A failed write
        // leaves the removal pending for the next subscription.
        if let Err(error) = self.composers.session_removed(session_id) {
            self.notices.show(error, cx);
        }
    }

    fn apply(&mut self, events: Vec<EngineEvent>, window: &mut Window, cx: &mut Cx) {
        // Every event advances its projections. What it draws again is decided
        // once, at the end of the batch. The inspector owns its child updates.
        let settling = self
            .submissions
            .read(cx)
            .configuration
            .awaiting_projection();
        let arrivals = conversation::Arrival::collect(&events);
        self.refresh_find(&events, window, cx);
        if let Some(details) = &self.details {
            let visible = self.usage_watch.visible;
            details.update(cx, |view, cx| view.follow_events(&events, visible, cx));
        }
        self.inspector
            .update(cx, |view, cx| view.child_updates(&events, window, cx));
        if let Some(other) = &self.other_panel {
            other
                .view
                .update(cx, |view, cx| view.child_updates(&events, window, cx));
        }
        let mut batch = Batch::default();
        for event in events {
            let change = self.model.read(cx).change(&event);
            self.observe_request_change(&event, window, cx);
            self.observe_queue_run(&event, cx);
            self.sidebar
                .update(cx, |s, _| s.sidebar_state.undo.observe(&event));
            use EngineUpdate::*;
            match &event.update {
                CheckoutSwitched { .. } => self.before_checkout(cx),
                DraftChanged { draft: Some(next) } => self.reconcile_branch(next, cx),
                BackgroundTaskChanged { session_id, task } => {
                    if let Some(details) = &self.details {
                        details.update(cx, |view, _| {
                            view.task_changed(session_id, task, event.sequence)
                        });
                    }
                    self.inspector.update(cx, |view, cx| {
                        view.task_changed(session_id, task, window, cx)
                    });
                    if let Some(other) = &self.other_panel {
                        other.view.update(cx, |view, cx| {
                            view.task_changed(session_id, task, window, cx)
                        });
                    }
                }
                WorktreeRemoval { outcome } if !outcome.removed => {
                    self.notices.show(
                        format!(
                            "Worktree “{}” kept. {}",
                            outcome.name,
                            outcome.message.as_deref().unwrap_or("Removal failed.")
                        ),
                        cx,
                    );
                }
                TurnChanged { session_id, turn } => {
                    self.submissions
                        .update(cx, |s, _| s.stops.observe(session_id, turn));
                }
                SessionArchived { session_id } => {
                    self.cancel_selection_for(session_id, cx);
                    self.submissions
                        .update(cx, |s, _| s.stops.remove(session_id))
                }
                _ => {}
            }
            if let ExtensionProposalChanged {
                session_id,
                proposal,
            } = &event.update
            {
                self.attention.update(cx, |attention, cx| {
                    attention.proposal_changed(session_id, proposal.as_deref(), cx)
                });
                if self.state(cx).library {
                    self.extensions.update(cx, |view, cx| {
                        view.proposal_changed(session_id, proposal.as_deref(), cx)
                    });
                }
            }
            if let Some(session) = change.active_summary {
                if change.appeared || change.restored || change.moved {
                    batch.new_activity_workspace |= self
                        .sidebar
                        .read(cx)
                        .new_activity_workspace(&session.workspace, cx);
                }
                if let Some((&key, tab)) = self.tabs.iter().find(|(_, t)| {
                    t.read(cx)
                        .archive
                        .as_ref()
                        .is_some_and(|a| a.details.session_id == session.id)
                }) {
                    tab.update(cx, |tab, cx| {
                        tab.set_archive(None, &self.submissions, cx);
                        tab.archive_restore = None;
                        tab.history = None;
                        tab.list.reset(0);
                    });
                    batch.retry.insert(key);
                    batch.restored_tab = true;
                }
                if change.appeared {
                    // If closing was deferred while a draft was being saved,
                    // a later Restore must also restart the first transcript.
                    for (&key, view) in &self.tabs {
                        let tab = view.read(cx);
                        if tab.session.as_ref() == Some(&session.id)
                            && tab.history.is_none()
                            && tab.archive.is_none()
                            && tab.opening.is_none()
                        {
                            batch.retry.insert(key);
                        }
                    }
                }
            }
            if change.moved
                && let SessionChanged { session } = &event.update
            {
                self.panel_store.bind(&session.id, &session.workspace);
                self.save_panels(cx);
            }
            if let SessionRemoved { session_id } = &event.update {
                self.remove_if_confirmed(session_id, window, cx);
            }
            if let Some(session) = change.session {
                for (&key, view) in &self.tabs {
                    if view.read(cx).session.as_deref() != Some(session) {
                        continue;
                    }
                    view.update(cx, |tab, cx| {
                        if change.archived && tab.archive.is_none() {
                            // A first read has no History yet. Only an explicit archive
                            // can retire that tab before the first transcript arrives.
                            // The same event can mark an already open archive as read.
                            if tab.history.is_none() {
                                batch.archived_while_loading.insert(key);
                                batch.retry.remove(&key);
                            }
                            tab.cancel_loading();
                            tab.loading.behind = false;
                        }
                        tab.loading.record(&event);
                        if tab.observe_fallback(&event, self.model.read(cx)) {
                            batch.controls.insert(key);
                        }
                        if tab.loading.behind {
                            if let Some(history) = tab.history.as_mut() {
                                crate::history::control_event(&mut history.control, &event);
                            }
                        } else {
                            let reading = tab.reader_anchor().map(|(position, _)| position);
                            // Text can also push old rows out of the budget.
                            let loaded = |tab: &Conversation| {
                                let history = tab.history.as_ref()?;
                                Some((
                                    history.window(),
                                    history.has_newer,
                                    history.item_before.len(),
                                ))
                            };
                            let before = loaded(tab);
                            if matches!(event.update, ContentAppended { .. }) {
                                tab.grow_history(|h| h.apply_visible(&event, reading));
                            } else {
                                tab.update_history(|h| h.apply_visible(&event, reading));
                            }
                            // The notch follows launches and new Turns, never token events.
                            batch.children_changed |= matches!(event.update, TurnChanged { .. })
                                || matches!(&event.update, ItemChanged { item, .. } if item.kind == ItemKind::Subagent);
                            batch.histories.insert(key);
                            if loaded(tab) != before {
                                cx.notify();
                            }
                        }
                    });
                }
            }
            if self
                .notifications
                .event(&event, &self.model.read(cx).settings)
            {
                if self.preferences.read(cx).showing_notifications() {
                    self.preferences.update(cx, |_, cx| cx.notify());
                }
                cx.notify();
            }
            let panels = change.setting == Some(crate::inspector::PANEL_SETTING);
            let updates_changed = change.provider_updates;
            batch.changes.record(change);
            if matches!(event.update, EngineUpdate::ResourceUsageChanged { .. }) {
                self.usage_watch.awaiting_sample = false;
            }
            self.model.update(cx, |model, _| model.apply(event));
            if updates_changed {
                // Updating and Updated for the same version can arrive in a
                // single batch. Retire the old deadline before the next paint.
                self.usage_watch.updated.observe(
                    &self.model.read(cx).snapshot,
                    false,
                    Instant::now(),
                );
            }
            if panels && self.panel_store.setting(self.model.read(cx)) {
                self.reset_panels(cx);
            }
        }
        self.notify_transcripts(&arrivals, window, cx);
        self.finish_batch(batch, settling, window, cx);
    }

    fn finish_batch(&mut self, batch: Batch, settling: bool, window: &mut Window, cx: &mut Cx) {
        let Batch {
            changes,
            new_activity_workspace,
            children_changed,
            restored_tab,
            retry,
            controls,
            archived_while_loading,
            histories,
        } = batch;
        let changed_workspaces = changes.workspaces;
        let mut drawn = changes.drawn;
        if changes.queue_inputs {
            self.reconcile_queue_edits(window, cx);
        }
        if !changed_workspaces.is_empty() {
            self.refresh_workspace_views(
                |workspace| {
                    let path = std::path::Path::new(workspace);
                    !workspace.is_empty()
                        && changed_workspaces.iter().any(|other| {
                            !other.is_empty()
                                && (path.starts_with(other)
                                    || std::path::Path::new(other).starts_with(path))
                        })
                },
                window,
                cx,
            );
        }
        let sidebar = self
            .sidebar
            .update(cx, |rail, cx| rail.observe_sidebar_choices(false, cx))
            || changes.summaries;
        if changes.archive {
            self.archive.update(cx, |archive, cx| archive.refresh(cx));
        }
        self.observe_app_channel(window, cx);
        self.sync_configuration(cx);
        self.pages.update(cx, |pages, cx| {
            pages.retain_current(&self.tabs, self.model.read(cx), cx)
        });
        drawn.window |= settling || sidebar || !retry.is_empty() || !controls.is_empty();
        for key in retry {
            self.tabs[&key].update(cx, |tab, cx| tab.load(window, cx));
        }
        for key in controls {
            self.tabs[&key].update(cx, |tab, cx| tab.read_fallback_control(window, cx));
        }
        if sidebar {
            self.awake
                .sync(&self.model.read(cx).settings, &self.model.read(cx).snapshot);
            self.rebuild_sidebar(cx);
            let gone: Vec<_> = self
                .tabs
                .iter()
                .map(|(key, view)| (key, view.read(cx)))
                .filter_map(|(&k, t)| {
                    t.session
                        .as_ref()
                        .filter(|s| {
                            t.archive.is_none()
                                && self.model.read(cx).session(s).is_none()
                                && (t.history.is_some() || archived_while_loading.contains(&k))
                                && self.composers.confirmed_archived(s)
                        })
                        .map(|_| k)
                })
                .collect();
            for k in gone {
                let before = self.state(cx).navigation_revision;
                self.retire_tab(k, window, cx);
                let after = self.state(cx).navigation_revision;
                self.sidebar.update(cx, |s, _| {
                    s.sidebar_state.undo.follow_close(k, before, after)
                });
            }
            self.settle_archive_undo(window, cx);
        }
        let stop_changed = self.submissions.update(cx, |sub, cx| {
            sub.task_stops
                .observed(self.model.read(cx).snapshot.sequence)
        });
        self.observe_status_requests(false, cx);
        if changes.checkout_or_terminal_turn || new_activity_workspace {
            self.sidebar
                .update(cx, |rail, cx| rail.refresh_activity_checkouts(cx));
        }
        if sidebar {
            self.sync_branches(window, cx);
        }
        let sync = changes.configuration
            || restored_tab
            || ((self.state(cx).settings || self.state(cx).onboarding())
                && self
                    .preferences
                    .read(cx)
                    .receipt_observed(self.model.read(cx).snapshot.sequence));
        if sync {
            self.sync_surface(window, cx);
        } else {
            if children_changed {
                self.mark_shown_children(cx);
            }
            if !histories.is_empty() {
                let shown = self.shown_tabs(cx);
                if histories.iter().any(|key| !shown.contains(key)) {
                    self.limit_hidden_histories(cx);
                }
            }
            if changes.membership && (self.state(cx).settings || self.state(cx).onboarding()) {
                self.preferences
                    .update(cx, |prefs, cx| prefs.recheck_removal(&self.model, cx));
            }
        }
        self.sync_import(window, cx);
        drawn.window |= sync || stop_changed;
        self.draw_changes(drawn, cx);
    }

    fn refresh_workspace_views(
        &mut self,
        affected: impl Fn(&str) -> bool,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        for reader in
            std::iter::once(&self.inspector).chain(self.other_panel.as_ref().map(|p| &p.view))
        {
            reader.update(cx, |view, cx| {
                view.refresh_changes_if(&affected, window, cx)
            });
        }
        if let Some(details) = &self.details {
            let visible = self.usage_watch.visible;
            details.update(cx, |view, cx| {
                view.refresh_changes_if(affected, visible, cx)
            });
        }
    }

    /// Starts what became visible and stops what did not. Media, the scene, the
    /// catalog and the inspector read or animate only while they are shown, and
    /// a tab, page, pane, setting or side chat can each change that.
    fn sync_surface(&mut self, window: &mut Window, cx: &mut Cx) {
        let dark_changed = self.sync_appearance(window, cx);
        let finished_setup = self.finish_setup(cx);
        self.sync_local_selection(cx);
        self.limit_hidden_histories(cx);
        self.limit_hidden_documents(cx);
        let onboarding = self.state(cx).onboarding();
        let covered = self.state(cx).covered();
        if !covered {
            self.sync_panel_owner(window, cx);
            self.resume_initial_provider(cx);
        }
        self.retain_inherited(cx);
        self.drop_stale_branches(cx);
        self.mark_shown_children(cx);
        let hidden = self.workspace_replaced(cx);
        let new_session = cx.global::<Appearance>().preferences.scene_in_sessions
            || self
                .state(cx)
                .visible_tabs(&self.tabs)
                .any(|k| self.tab(k, cx).is_some_and(|t| t.session.is_none()));
        if covered {
            self.pages.update(cx, |pages, _| pages.cover());
        }
        self.sync_media(cx);
        if self.state(cx).settings || onboarding {
            self.preferences.update(cx, |prefs, cx| {
                prefs.sync(&self.model, dark_changed, onboarding, window, cx)
            });
        } else {
            self.preferences.update(cx, |prefs, cx| {
                prefs.hide(cx);
            });
            let look = bytebite_code_native::scene::theme::resolve(
                &self.model.read(cx).settings,
                Palette::current(cx).dark,
            );
            self.scene.update(cx, |scene, cx| {
                scene.configure_resolved(look, new_session && !hidden, cx)
            });
            self.rest_scene(window, cx);
        }
        let session = self
            .tab(self.state(cx).active, cx)
            .and_then(|t| t.session.clone());
        let session = session.as_deref();
        if self.state(cx).library {
            self.extensions
                .update(cx, |view, cx| view.sync(&self.model, session, window, cx));
        } else {
            self.extensions.update(cx, |view, cx| view.hide(cx));
        }
        self.sync_inspector(session, window, cx);
        self.sync_usage_watch(cx);
        self.sync_other_panel(!self.panels_shown(cx), window, cx);
        if finished_setup {
            self.focus_editor(window, cx);
        }
        self.suggest(window, cx);
        cx.notify();
    }

    /// The scene rests while a dialog covers the draft. Menus leave it moving.
    fn rest_scene(&self, window: &mut Window, cx: &mut Cx) {
        let state = self.state(cx);
        let resting = state.importing
            || (state.searching && !self.visible_find(cx))
            || state.popover == Some(Popover::Shortcuts)
            || self.attachment_open(cx)
            || window_state::modal_blocks_input(
                &self.window_state,
                false,
                self.visible_gallery(cx).is_some(),
                window,
                cx,
            );
        self.scene.update(cx, |scene, cx| scene.rest(resting, cx));
    }

    fn sync_appearance(&mut self, window: &mut Window, cx: &mut Cx) -> bool {
        // A color shows while it is dragged, before it is saved.
        let preview = self.preferences.read(cx).appearance_preview().cloned();
        let preferences = preview
            .unwrap_or_else(|| theme::appearance_from_settings(&self.model.read(cx).settings));
        let palette = Palette::from_preferences(&preferences, dark(window));
        let dark_changed = Palette::current(cx).dark != palette.dark;
        if dark_changed {
            Theme::change(
                if palette.dark {
                    ThemeMode::Dark
                } else {
                    ThemeMode::Light
                },
                Some(window),
                cx,
            );
        }
        let was_reduced = cx.reduce_motion();
        cx.update_global::<Appearance, _>(|style, cx| style.sync(preferences, palette, window, cx));
        if !was_reduced && cx.reduce_motion() {
            self.settle_reveals(cx);
        }
        dark_changed
    }

    fn finish_setup(&mut self, cx: &mut Cx) -> bool {
        let finished_setup = self.state(cx).setup_pending
            && self
                .model
                .read(cx)
                .setting("firstRun.completed")
                .and_then(|v| v.as_bool())
                == Some(true);
        if finished_setup
            || self
                .model
                .read(cx)
                .snapshot
                .storage
                .as_ref()
                .is_some_and(|s| s.fault == Some(bytebite_code_contracts::StorageFault::Unreadable))
        {
            self.window_state
                .update(cx, |state, _| state.setup_pending = false);
        }
        finished_setup
    }

    // A branch request belongs to the new Session draft it was checked against.
    fn drop_stale_branches(&mut self, cx: &mut Cx) {
        let revision = self
            .model
            .read(cx)
            .snapshot
            .draft
            .as_ref()
            .map(|d| d.work_mode_revision.clone());
        for view in self.tabs.values() {
            let mut tab = view.as_mut(cx);
            if tab
                .pending_branch
                .as_ref()
                .is_some_and(|r| r.expected_draft_revision.as_deref() != revision.as_deref())
            {
                tab.pending_branch = None;
            }
        }
    }

    fn settle_reveals(&mut self, cx: &mut Cx) {
        for view in self.tabs.values() {
            view.update(cx, |tab, cx| tab.settle_reveals(cx));
        }
    }

    fn sync_media(&mut self, cx: &mut Cx) {
        // Find and the palette leave the transcript in sight. Pictures stay
        // and a recording plays on, without reading either again.
        let hidden = self.workspace_replaced(cx);
        let visible: HashSet<_> = if hidden {
            HashSet::new()
        } else {
            self.state(cx).visible_tabs(&self.tabs).collect()
        };
        let model = self.model.clone();
        for (&key, view) in &self.tabs {
            let (session, media) = {
                let tab = view.read(cx);
                let session = if visible.contains(&key) {
                    tab.session.clone()
                } else {
                    None
                };
                (session, tab.media.clone())
            };
            let workspace = session
                .as_deref()
                .and_then(|id| model.read(cx).session(id))
                .map(|s| s.workspace.clone());
            media.update(cx, |media, cx| match &workspace {
                Some(workspace) => media.begin(session.as_deref(), workspace, cx),
                None => media.hide(cx),
            });
            let source = session.zip(workspace);
            view.update(cx, |tab, cx| {
                // A hidden conversation keeps no pixels for its file cards.
                if source.is_none() {
                    tab.previews
                        .update(cx, |previews, cx| previews.show("", cx));
                }
                tab.sync_media_order_source(source)
            });
        }
    }

    /// Find and the palette block input to a panel that stays in sight.
    fn panels_shown(&self, cx: &App) -> bool {
        !self.workspace_replaced(cx) && !self.state(cx).on_remote_tab()
    }

    fn sync_inspector(&mut self, session: Option<&str>, window: &mut Window, cx: &mut Cx) {
        if (self.show_inspector || self.side_shown(self.state(cx).active, cx))
            && self.panels_shown(cx)
        {
            let side = self.side_shown(self.state(cx).active, cx)
                || self.side_tool_available(self.state(cx).active, cx);
            let side_status = self.side_status(self.state(cx).active, cx);
            self.inspector.update(cx, |view, cx| {
                view.set_tools(side, side_status, cx);
                let attempt = self
                    .tab(self.state(cx).active, cx)
                    .and_then(|t| t.editor_attempt.clone());
                view.set_editor_attempt(attempt.as_ref(), cx);

                view.sync(
                    &self.model,
                    session,
                    session.and_then(|s| self.panel_store.get(s)),
                    window,
                    cx,
                )
            });
        } else {
            self.inspector.update(cx, |view, cx| view.hide(cx));
        }
    }

    fn save_setting(&mut self, key: &str, value: serde_json::Value, cx: &mut Cx) {
        self.submissions.send(
            Purpose::Other,
            Command::SaveSetting {
                command_id: id(),
                setting: Setting {
                    key: key.into(),
                    value,
                },
            },
            cx,
        );
    }
}

fn dark(window: &Window) -> bool {
    matches!(
        window.appearance(),
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}
