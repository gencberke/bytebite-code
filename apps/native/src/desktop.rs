//! Window composition and lifetime. Each open pane owns its input, scroll anchor,
//! pending action and history reads. The whole window shares one engine stream.
#[cfg(feature = "driver")]
#[path = "acceptance.rs"]
pub(crate) mod acceptance;
mod app_updates;
mod appearance;
mod branches;
mod choices;
mod chrome;
mod composer;
mod conversation;
mod delivery;
mod details;
mod editor;
mod external;
mod intake;
mod lifetime;
mod menus;
mod navigation;
mod pages;
mod primitives;
mod readers;
mod recovery;
mod requests;
mod sidebar;
mod surfaces;
mod usage_watch;
mod window_layout;
pub(crate) use window_layout::WindowLayout;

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
    message,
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

struct Tab {
    editor: Editor,
    editor_attempt: Option<std::rc::Rc<EditorAttempt>>,
    // Archive membership never enters the active session snapshot.
    archive: Option<bytebite_code_native_client::workspace_access::LocalArchiveEntry>,
    archive_restore: Option<String>,
    session: Option<String>,
    input: Entity<TextareaState>,
    _listen: gpui::Subscription,
    draft: Draft,
    media: Entity<crate::media::Media>,
    conversation: conversation::ConversationState,
    sending: Option<String>,
    deferred_delivery: Option<Box<delivery::Deferred>>,
    saving: delivery::DraftSave,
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
    loading: navigation::Loading,
    paging: bool,
    list: ListState,
    expanded: HashSet<String>,
    pending_branch: Option<SwitchBranchRequest>,
}

impl Tab {
    fn empty_composer(&self, cx: &App) -> bool {
        self.draft == Draft::default()
            && self.input.read(cx).text().len() == 0
            && !self.input.read(cx).is_composing()
    }

    // Splice only the two changed edges. GPUI tracks the measured rows and
    // scroll anchor inside the overlap, even when the row count is unchanged.
    fn update_history(&mut self, update: impl FnOnce(&mut History)) {
        let Some(history) = self.history.as_mut() else {
            return;
        };
        let old = history.window();
        update(history);
        let new = history.window();
        if old == new {
            return;
        }
        if old.end <= new.start || new.end <= old.start {
            self.list.reset(history.turns.len());
            return;
        }
        if new.start != old.start {
            let shift = new.start - old.start;
            self.list
                .splice(0..shift.max(0) as usize, (-shift).max(0) as usize);
        }
        let len = history.turns.len();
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
    Detail,
    Usage,
    Resources,
    Updates,
    Activity,
    ArchiveIds(sidebar::ArchiveTarget),
    PeerSession(activity::preview::PeerRow),
    Shortcuts,
    Awake,
    Checkout,
    Environment,
}

pub struct Desktop {
    external: Option<external::Import>,
    responses: requests::Responses,
    configuration: choices::configuration::Configuration,
    initial_provider: choices::accounts::InitialProvider,
    focus_checks: choices::accounts::FocusChecks,
    model_picker: Option<choices::model::Picker>,
    projects: choices::workspace::Preferences,
    style: appearance::Style,
    environment: choices::Environment,
    host: Arc<Host>,
    composers: Composers,
    branches: branches::State,
    stops: delivery::stop::Stops,
    task_stops: details::TaskStops,
    restarts: conversation::restart::Restarts,
    notifications: bytebite_code_native::notifications::Notifications,
    model: Model,
    _connection: Connection,
    _receive: Task<()>,
    dispatch: bytebite_code_native::dispatch::Dispatch,
    status_requests: Entity<bytebite_code_native::dispatch::StatusRequests>,
    awake: Awake,
    remote: Remote,
    readers: readers::ReaderTabs,
    remote_drafts: crate::peer::Parked,
    attachment_budget: crate::peer::WindowBudget,
    switching_peer: bool,
    extensions: Entity<Extensions>,
    library: bool,
    suggestions: Entity<Commands>,
    checkout: Option<Entity<Checkout>>,
    preparing: Option<(TabId, Draft, String)>,
    online: bool,
    recovery: recovery::Recovery,
    usage_watch: usage_watch::State,
    close_phase: lifetime::Phase,
    start_pending: bool,
    app_updates: bytebite_code_native_client::app_updates::AppUpdates,
    upgrade_notice: bool,
    #[cfg(feature = "driver")]
    editor_probe: Option<acceptance::EditorProbe>,
    notice: Option<String>,
    palette: Palette,
    tabs: HashMap<TabId, Tab>,
    layout: navigation::Layout,
    active: TabId,
    other_panel: Option<navigation::OtherPanel>,
    next_tab: TabId,
    navigation: navigation::Navigation,
    window_layout: window_layout::Store,
    sidebar: bool,
    sidebar_width: f32,
    panel_width: f32,
    drag: Option<chrome::Resize>,
    file_drag: Option<intake::Drag>,
    activity: bool,
    collapsed: HashSet<String>,
    show_counts: HashMap<String, usize>,
    sidebar_state: sidebar::State,
    sidebar_rows: Vec<sidebar::Row>,
    sidebar_clock: Option<(i64, Task<()>)>,
    sidebar_list: ListState,
    session_rows: Entity<sidebar::SessionRows>,
    #[cfg(feature = "driver")]
    render_count: u64,
    #[cfg(feature = "driver")]
    transcript_renders: u64,
    #[cfg(feature = "driver")]
    composer_renders: std::cell::Cell<u64>,
    details: Option<details::State>,
    popover: Option<Popover>,
    menu_anchor: Bounds<Pixels>,
    menu_trigger: Option<SharedString>,
    sidebar_toggle: FocusHandle,
    peek_focus: FocusHandle,
    menu_return: Option<FocusHandle>,
    session_menu_rename: FocusHandle,
    escape_press: chrome::EscapePress,
    _stop_keys: gpui::Subscription,
    escape: Option<chrome::StopConfirmation>,
    scene: Entity<Scene>,
    archive: Entity<LocalArchive>,
    preferences: Entity<Preferences>,
    settings: bool,
    setup_pending: bool,
    inspector: Entity<Inspector>,
    show_inspector: bool,
    panel_store: crate::inspector::PanelStore,
    panel_owner: Option<(String, String)>,
    panel_side: bool,
    panel_drained: Option<Sender<()>>,
    search: Option<Entity<SearchView>>,
    search_picks: crate::search::Picks,
    pages: pages::Cards,
    archive_heading: FocusHandle,
    focus: FocusHandle,
}

impl Desktop {
    pub(crate) fn prepare_for_quit(&mut self) {
        if self.close_phase == lifetime::Phase::Restarting {
            // The history and application locks may already belong to the new process.
            return;
        }
        self.flush_drafts();
        self.flush_layout();
        self.pages.clear();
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
        let mut style = appearance::Style::new(cx);
        let palette = Palette::from_settings(&model.settings, dark(window));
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
        style.sync(&model, palette, window, cx);
        let (notifications, clicks) = bytebite_code_native::notifications::Notifications::new(
            window.is_window_active() && window.is_visible(),
        );
        notifications.connected(&model);
        #[cfg(target_os = "windows")]
        notifications.bind_taskbar(window, cx);
        cx.set_global(notifications.clone());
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
                        activity::preview::check_grant(this, directory.as_ref(), cx);
                        this.check_archive_grants(directory.as_ref(), cx);
                        if let Some(directory) = directory.as_ref() {
                            this.remote_drafts.reconcile(directory);
                            this.check_activity_grants(directory, cx);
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
        let cleanup = notifications.clone();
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
        gpui::App::on_app_quit(cx, move |_| {
            let cleanup = cleanup.clone();
            async move {
                cleanup.shutdown().await;
            }
        })
        .detach();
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
        cx.spawn_in(window, async move |this, cx| {
            while let Ok((token, result)) = results.recv().await {
                if this
                    .update_in(cx, |this, window, cx| {
                        this.received(&token, result, window, cx);
                        this.flush_selection(cx);
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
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
        cx.observe(&suggestions, |_, _, cx| cx.notify()).detach();
        let status_requests =
            cx.new(|_| bytebite_code_native::dispatch::StatusRequests::new(dispatch.clone()));
        cx.observe(&status_requests, |this, _, cx| {
            if matches!(this.popover, Some(Popover::Usage | Popover::Updates)) {
                cx.notify();
            }
        })
        .detach();
        let archive = cx.new(|_| LocalArchive::new(host.workspace.clone(), dispatch.clone()));
        cx.observe(&archive, |_, _, cx| cx.notify()).detach();
        let preferences = cx.new(|cx| {
            Preferences::new(
                &host,
                remote.clone(),
                dispatch.clone(),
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
                cx.notify();
            }
        })
        .detach();
        cx.subscribe_in(
            &preferences,
            window,
            |this, _, event: &PreferencesEvent, window, cx| {
                if let PreferencesEvent::ReviewRemoval(request) = event {
                    this.preferences.update(cx, |prefs, cx| {
                        prefs.review_removal(request, &this.model, window, cx)
                    });
                    return;
                }
                if let PreferencesEvent::SidebarSubmitted { token, value } = event {
                    this.sidebar_submitted(token.clone(), value.clone(), cx);
                    return;
                }
                if matches!(event, PreferencesEvent::SigningOut) {
                    this.suspend_activity_for_sign_out(cx);
                    this.remote_drafts = Default::default();
                    this.retire_readers(None, window, cx);
                    return;
                }
                if let PreferencesEvent::OpenPeer(peer, label) = event {
                    this.open_peer(peer.clone(), label.clone(), window, cx);
                    return;
                }
                if let PreferencesEvent::OpenArchive(entry) = event {
                    this.open_archived(entry.clone(), window, cx);
                    return;
                }
                this.supersede_traversal();
                this.settings = false;
                if matches!(event, PreferencesEvent::Close) {
                    this.layout.settings_slot = None;
                }
                this.preferences.update(cx, |prefs, cx| prefs.hide(cx));
                this.sync_surface(window, cx);
                this.focus_editor(window, cx);
            },
        )
        .detach();
        let inspector = Self::make_inspector(&host, window, cx);
        let activity = sidebar::activity_view(&model);
        let focus = cx.focus_handle();
        let branches = branches::State::open(host.branches(&dispatch));
        let pages = pages::Cards::open(host.page_recovery());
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
        let mut this = Self {
            external: None,
            responses: Default::default(),
            configuration: Default::default(),
            initial_provider: Default::default(),
            focus_checks: Default::default(),
            model_picker: None,
            projects: choices::workspace::Preferences::new(host.workspace_preferences()),
            style,
            environment: Default::default(),
            branches,
            stops: Default::default(),
            task_stops: Default::default(),
            restarts: Default::default(),
            notifications,
            usage_watch: usage_watch::State::new(
                host.local_settings.watch_usage(),
                window.visibility() == WindowVisibility::Visible,
            ),
            app_updates: host.app_updates(
                bytebite_code_native_client::app_updates::Channel::saved(
                    model.setting(bytebite_code_native_client::app_updates::CHANNEL),
                ),
            ),
            upgrade_notice: host.upgraded,
            host,
            composers,
            model,
            _connection: connection,
            _receive: receive,
            dispatch,
            status_requests,
            awake,
            remote,
            readers: Default::default(),
            remote_drafts: Default::default(),
            attachment_budget: Default::default(),
            switching_peer: false,
            extensions,
            library: false,
            suggestions,
            checkout: None,
            preparing: None,
            online: true,
            recovery: Default::default(),
            close_phase: Default::default(),
            start_pending: true,
            #[cfg(feature = "driver")]
            editor_probe: None,
            notice: None,
            palette,
            tabs: HashMap::new(),
            layout: Default::default(),
            active: 0,
            other_panel: None,
            next_tab: 1,
            navigation: navigation::Navigation::default(),
            window_layout: window_layout::Store::new(layout.saved.frame),
            sidebar: layout.saved.sidebar,
            sidebar_width: layout.saved.sidebar_width,
            panel_width: layout.saved.panel_width,
            drag: None,
            file_drag: None,
            activity,
            collapsed: layout.saved.collapsed,
            show_counts: HashMap::new(),
            sidebar_rows: vec![],
            sidebar_clock: None,
            sidebar_state: sidebar::State::new(layout.filters),
            sidebar_list: ListState::new(0, ListAlignment::Top, px(240.)),
            session_rows: sidebar::SessionRows::new(cx),
            #[cfg(feature = "driver")]
            render_count: 0,
            #[cfg(feature = "driver")]
            transcript_renders: 0,
            #[cfg(feature = "driver")]
            composer_renders: Default::default(),
            details: None,
            popover: None,
            menu_anchor: Bounds::default(),
            menu_trigger: None,
            sidebar_toggle: cx.focus_handle().tab_stop(true),
            peek_focus: cx.focus_handle(),
            menu_return: None,
            session_menu_rename: cx.focus_handle().tab_stop(true),
            escape_press: chrome::EscapePress::Up,
            _stop_keys: Self::watch_stop_keys(window, cx),
            escape: None,
            scene,
            archive,
            preferences,
            settings: false,
            setup_pending,
            inspector,
            show_inspector: false,
            panel_store: Default::default(),
            panel_owner: None,
            panel_side: false,
            panel_drained: None,
            search: None,
            search_picks: Default::default(),
            pages,
            archive_heading: cx.focus_handle().tab_stop(true),
            focus,
        };
        this.rebuild_sidebar();
        this.panel_store.connect(&this.model);
        this.reconcile_panels(true, cx);
        this.open(None, true, window, cx);
        this.restore_project(true, cx);
        this.sync_initial_provider(cx);
        this.sync_branches(window, cx);
        cx.observe_window_bounds(window, |this, window, cx| this.schedule_layout(window, cx))
            .detach();
        cx.observe_window_appearance(window, |this, window, cx| this.sync_surface(window, cx))
            .detach();
        cx.observe_window_visibility(window, |this, visibility, window, cx| {
            this.sync_attachments(window, cx);
            let visible = visibility == WindowVisibility::Visible;
            if !visible {
                this.dismiss_session_preview(cx);
                this.close_sidebar_peek(window, cx);
            }
            this.sync_window_reads(visible, cx);
            this.notifications
                .foreground(visible && window.is_window_active());
            // The next visible paint reconsiders only cards in the viewport.
            cx.notify();
        })
        .detach();
        cx.observe_window_activation(window, |this, window, cx| {
            this.notifications
                .foreground(window.is_window_active() && window.is_visible());
            if !window.is_window_active() {
                this.pause_updated_notice();
                this.dismiss_session_preview(cx);
                this.close_sidebar_peek(window, cx);
                this.cancel_pending_copies(cx);
                this.escape_press = chrome::EscapePress::Up;
                let disarmed = this.escape.take().is_some();
                if this.pages.close_files() || disarmed {
                    cx.notify();
                }
            }
            if window.is_window_active() {
                this.refresh_detail_changes(true, cx);
                this.check_accounts_on_focus();
                this.refresh_activity_checkouts(cx);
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
        this
    }

    fn make_inspector(host: &Host, window: &mut Window, cx: &mut Cx) -> Entity<Inspector> {
        let inspector = cx.new(|cx| Inspector::new(host.workspace.clone(), window, cx));
        cx.observe(&inspector, |this, source, cx| {
            this.prune_file_pages(cx);
            // A native browser child can draw over an ordinary GPUI overlay.
            if this.pages.active() && source.read(cx).expanded_file() {
                this.pages.cover();
                cx.notify();
            }
            if (this.inspector == source && this.panel_side) || this.other_has_side(&source) {
                cx.notify();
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
                if !this.focus_inspector_source(&source, window, cx) {
                    return;
                }
                match event {
                    InspectorEvent::PanelChanged { .. } => return,
                    InspectorEvent::StopTask(command) => {
                        let allowed = this.show_inspector
                            && !this.on_remote_tab()
                            && !this.settings
                            && !this.library
                            && command.session_id().is_some_and(|id| {
                                this.tabs
                                    .get(&this.active)
                                    .and_then(|tab| tab.session.as_deref())
                                    == Some(id)
                                    && this.model.session(id).is_some_and(|s| s.archive.is_none())
                            });
                        if !allowed || !this.send(command.clone(), cx) {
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
                        let key = this.active;
                        if this.summary(key).is_some_and(|s| &s.id == id)
                            && this.side_tool_available(key)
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
                        let key = this.active;
                        let matches = this.summary(key).is_some_and(|session| {
                            &session.id == session_id
                                && &session.workspace == workspace
                                && session.archive.is_none()
                        });
                        let result = if matches {
                            this.edit_comments(key, cx, |draft| {
                                draft.comments.push(comment.clone());
                                Ok(true)
                            })
                        } else {
                            Err("The review no longer belongs to the selected workspace.".into())
                        };
                        source.update(cx, |view, cx| view.comment_result(result.is_ok(), cx));
                        match result {
                            Ok(()) => this.focus_editor(window, cx),
                            Err(error) => this.notice = Some(error),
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
                        this.retry_editor(this.active, attempt, cx)
                    }
                    InspectorEvent::OpenChild {
                        epoch,
                        parent,
                        child,
                    } => {
                        let valid = this.online
                            && !this.closing()
                            && this.show_inspector
                            && &this.model.snapshot.epoch == epoch
                            && this
                                .summary(this.active)
                                .is_some_and(|s| &s.id == parent && s.archive.is_none())
                            && this.model.session(child).is_some_and(|s| {
                                s.archive.is_none()
                                    && s.delegated_by
                                        .as_ref()
                                        .is_some_and(|d| &d.parent_session_id == parent)
                            });
                        if valid {
                            this.open(Some(child.clone()), false, window, cx);
                        } else {
                            this.notice = Some("The child session is unavailable.".into());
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
                self.notice = Some(error);
                return;
            }
        }
        self.cancel_selection_for(session_id);
        self.stops.remove(session_id);
        self.panel_store.remove(session_id);
        self.save_panels(cx);
        self.inspector
            .update(cx, |v, cx| v.forget_session(session_id, cx));
        if let Some(other) = &self.other_panel {
            other
                .view
                .update(cx, |v, cx| v.forget_session(session_id, cx));
        }
        self.configuration.remove(session_id);
        self.forget_inherited_source(session_id);
        self.forget_side(session_id);
        if let Some(key) = self
            .tabs
            .iter()
            .find_map(|(k, t)| (t.session.as_deref() == Some(session_id)).then_some(*k))
        {
            self.forget_tab(key, None, window, cx);
        }
        // A busy draft writer must not resurrect this tab. A failed write
        // leaves the removal pending for the next subscription.
        if let Err(error) = self.composers.session_removed(session_id) {
            self.notice = Some(error);
        }
    }

    fn apply(&mut self, events: Vec<EngineEvent>, window: &mut Window, cx: &mut Cx) {
        // A text-only batch still advances every projection and replay floor.
        // The inspector owns its child updates. The sidebar reads summaries,
        // which change in separate events. Split and Side chat panes both read
        // live history, even when they do not own keyboard focus.
        let hidden_text = self.popover.is_none()
            && !self.configuration.awaiting_projection()
            && events.iter().all(|event| matches!(event.update, EngineUpdate::ContentAppended { .. }))
            && (self.settings || !self.visible_tabs().any(|key| {
                let reads = |id: TabId| self.tabs[&id].session.as_ref().is_some_and(|session| {
                    events.iter().any(|event| matches!(
                        &event.update, EngineUpdate::ContentAppended { session_id, .. } if session == session_id
                    ))
                });
                reads(key) || self.side_of(key).is_some_and(reads)
            }));
        self.update_detail_agents(&events, cx);
        self.inspector
            .update(cx, |view, cx| view.child_updates(&events, window, cx));
        if let Some(other) = &self.other_panel {
            other
                .view
                .update(cx, |view, cx| view.child_updates(&events, window, cx));
        }
        let mut refresh_checkouts = false;
        let mut changed_workspaces = HashSet::new();
        let mut sidebar = false;
        let mut refresh = false;
        let mut archive_changed = false;
        let mut sessions_changed = false;
        let mut queue_changed = false;
        let mut retry = HashSet::new();
        let mut controls = HashSet::new();
        let mut archived_while_loading = HashSet::new();
        for event in events {
            self.observe_request_change(&event, window, cx);
            self.sidebar_state.undo.observe(&event);
            use EngineUpdate::*;
            match &event.update {
                CheckoutSwitched { session_ids } => {
                    for id in session_ids {
                        if let Some(session) = self.model.session(id) {
                            changed_workspaces.insert(session.workspace.clone());
                        }
                    }
                    refresh_checkouts = true;
                    self.before_checkout(cx);
                }
                DraftChanged { draft: Some(next) } => self.reconcile_branch(next),
                BackgroundTaskChanged { session_id, task } => {
                    if let Some(details) = &mut self.details {
                        details.task_changed(session_id, task, event.sequence);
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
                    self.notice = Some(format!(
                        "Worktree “{}” kept. {}",
                        outcome.name,
                        outcome.message.as_deref().unwrap_or("Removal failed.")
                    ));
                }
                TurnChanged { session_id, turn } => {
                    refresh_checkouts |= matches!(
                        turn.status,
                        TurnStatus::Completed | TurnStatus::Failed | TurnStatus::Interrupted
                    );
                    self.stops.observe(session_id, turn);
                }
                SessionArchived { session_id } => {
                    self.cancel_selection_for(session_id);
                    self.stops.remove(session_id)
                }
                _ => {}
            }
            if let ExtensionProposalChanged {
                session_id,
                proposal,
            } = &event.update
                && self.library
            {
                self.extensions.update(cx, |view, cx| {
                    view.proposal_changed(session_id, proposal.as_deref(), cx)
                });
            }
            refresh |= matches!(
                event.update,
                DraftChanged { .. } | CommandCatalogChanged { .. } | CommandCatalogRemoved { .. }
            );
            sessions_changed |= matches!(
                &event.update,
                SessionArchived { .. } | SessionRemoved { .. }
            );
            queue_changed |= matches!(
                &event.update,
                SessionChanged { .. } | StorageChanged { .. } | RuntimeRecoveryChanged { .. }
            );
            archive_changed |= matches!(
                &event.update,
                SessionArchived { .. } | SessionRemoved { .. }
            );
            if let SessionChanged { session } = &event.update
                && session.archive.is_none()
            {
                let previous = self.model.session(&session.id);
                sessions_changed |= previous.is_none_or(|old| {
                    old.provider_instance != session.provider_instance
                        || old.archive.is_some()
                        || old.side_chat_parent_id.is_some()
                            != session.side_chat_parent_id.is_some()
                });
                // Refresh once on settlement. Later checkpoint and usage
                // updates can repeat the final Turn status.
                if previous.is_some_and(|old| old.latest_turn_status.is_active())
                    && !session.latest_turn_status.is_active()
                {
                    changed_workspaces.insert(session.workspace.clone());
                }
                if previous
                    .is_none_or(|old| old.workspace != session.workspace || old.archive.is_some())
                {
                    refresh_checkouts |= self.new_activity_workspace(&session.workspace);
                }
                if let Some((&key, tab)) = self.tabs.iter_mut().find(|(_, t)| {
                    t.archive
                        .as_ref()
                        .is_some_and(|a| a.details.session_id == session.id)
                }) {
                    tab.archive = None;
                    tab.archive_restore = None;
                    tab.history = None;
                    tab.list.reset(0);
                    retry.insert(key);
                    refresh = true;
                }
                if previous.is_none() {
                    // If closing was deferred while a draft was being saved,
                    // a later Restore must also restart the first transcript.
                    for (&key, tab) in &self.tabs {
                        if tab.session.as_ref() == Some(&session.id)
                            && tab.history.is_none()
                            && tab.archive.is_none()
                            && tab.opening.is_none()
                        {
                            retry.insert(key);
                        }
                    }
                    archive_changed = true;
                }
            }
            if let SessionChanged { session } = &event.update
                && self
                    .model
                    .session(&session.id)
                    .is_some_and(|old| old.workspace != session.workspace)
            {
                self.panel_store.bind(&session.id, &session.workspace);
                self.save_panels(cx);
                refresh = true;
            }
            if let SessionRemoved { session_id } = &event.update {
                self.remove_if_confirmed(session_id, window, cx);
            }
            let relevant = match &event.update {
                SessionChanged { session } => Some(&session.id),
                TurnChanged { session_id, .. }
                | BackgroundTaskChanged { session_id, .. }
                | ItemChanged { session_id, .. }
                | RequestChanged { session_id, .. }
                | ContentAppended { session_id, .. }
                | SessionControlChanged { session_id, .. }
                | RestartContinuationChanged { session_id, .. }
                | ExtensionProposalChanged { session_id, .. }
                | SessionRemoved { session_id }
                | SessionArchived { session_id } => Some(session_id),
                _ => None,
            };
            if let Some(session) = relevant {
                for (&key, tab) in &mut self.tabs {
                    if tab.session.as_ref() != Some(session) {
                        continue;
                    }
                    if matches!(event.update, SessionArchived { .. }) && tab.archive.is_none() {
                        // A first read has no History yet. Only an explicit archive
                        // can retire that tab before the first transcript arrives.
                        // The same event can mark an already open archive as read.
                        if tab.history.is_none() {
                            archived_while_loading.insert(key);
                            retry.remove(&key);
                        }
                        tab.cancel_loading();
                        tab.loading.behind = false;
                    }
                    tab.loading.record(&event);
                    if tab.observe_fallback(&event, &self.model) {
                        controls.insert(key);
                    }
                    if tab.loading.behind {
                        if let Some(history) = &mut tab.history {
                            crate::history::control_event(&mut history.control, &event);
                        }
                    } else {
                        let following = tab.list.is_following_tail();
                        tab.update_history(|history| history.apply_visible(&event, following));
                    }
                }
            }
            sidebar |= matches!(
                &event.update,
                SessionChanged { .. }
                    | SessionArchived { .. }
                    | SessionRemoved { .. }
                    | ProjectChanged { .. }
                    | ProjectRemoved { .. }
                    | SessionControlChanged { .. }
                    | SettingChanged { .. }
                    | SettingRemoved { .. }
            );
            refresh |= matches!(
                &event.update,
                SettingChanged { .. }
                    | SettingRemoved { .. }
                    | StorageChanged { .. }
                    | ProviderCheckChanged { .. }
                    | ProviderCheckRemoved { .. }
                    | ProviderProfilesChanged { .. }
                    | ProviderUpdatesChanged { .. }
                    | RemovedProvidersChanged { .. }
                    | UsageLimitsChanged { .. }
                    | UsageLimitsRemoved { .. }
                    | CheckoutSwitched { .. }
            );
            if self.notifications.event(&event, &self.model.settings) {
                if self.preferences.read(cx).showing_notifications() {
                    self.preferences.update(cx, |_, cx| cx.notify());
                }
                cx.notify();
            }
            let panels = match &event.update {
                SettingChanged { setting } => setting.key == crate::inspector::PANEL_SETTING,
                SettingRemoved { key } => key == crate::inspector::PANEL_SETTING,
                _ => false,
            };
            let updates_changed = matches!(&event.update, ProviderUpdatesChanged { .. });
            self.model.apply(event);
            if updates_changed {
                // Updating and Updated for the same version can arrive in a
                // single batch. Retire the old deadline before the next paint.
                self.usage_watch
                    .updated
                    .observe(&self.model.snapshot, false, Instant::now());
            }
            if panels && self.panel_store.setting(&self.model) {
                self.reset_panels(cx);
            }
        }
        if queue_changed {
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
        sidebar |= self.observe_sidebar_choices(false, cx);
        if archive_changed {
            self.archive.update(cx, |archive, cx| archive.refresh(cx));
        }
        self.observe_app_channel(window, cx);
        self.sync_configuration(cx);
        self.pages.retain_current(&self.tabs, &self.model);
        let redraw = !hidden_text || sidebar || !retry.is_empty() || !controls.is_empty();
        for key in retry {
            self.load(key, None, window, cx);
        }
        for key in controls {
            self.read_fallback_control(key, window, cx);
        }
        if sidebar {
            self.awake.sync(&self.model.settings, &self.model.snapshot);
            self.rebuild_sidebar();
            let gone: Vec<_> = self
                .tabs
                .iter()
                .filter_map(|(&k, t)| {
                    t.session
                        .as_ref()
                        .filter(|s| {
                            t.archive.is_none()
                                && self.model.session(s).is_none()
                                && (t.history.is_some() || archived_while_loading.contains(&k))
                                && self.composers.confirmed_archived(s)
                        })
                        .map(|_| k)
                })
                .collect();
            for k in gone {
                let before = self.navigation.revision;
                self.retire_tab(k, window, cx);
                self.sidebar_state
                    .undo
                    .follow_close(k, before, self.navigation.revision);
            }
            self.settle_archive_undo(window, cx);
        }
        let stop_changed = self.task_stops.observed(self.model.snapshot.sequence);
        self.observe_status_requests(false, cx);
        if refresh_checkouts {
            self.refresh_activity_checkouts(cx);
        }
        if sidebar {
            self.sync_branches(window, cx);
        }
        let sync = refresh
            || ((self.settings || self.onboarding())
                && self
                    .preferences
                    .read(cx)
                    .receipt_observed(self.model.snapshot.sequence));
        if sync {
            self.sync_surface(window, cx);
        } else if sessions_changed && (self.settings || self.onboarding()) {
            self.preferences
                .update(cx, |prefs, cx| prefs.recheck_removal(&self.model, cx));
        }
        self.sync_import(window, cx);
        if redraw || sync || stop_changed {
            cx.notify();
        }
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
        if self.detail_workspace().is_some_and(affected) {
            self.refresh_detail_changes(false, cx);
        }
    }

    fn onboarding(&self) -> bool {
        self.setup_pending
    }

    fn sync_surface(&mut self, window: &mut Window, cx: &mut Cx) {
        let palette = Palette::from_settings(&self.model.settings, dark(window));
        if self.palette.dark != palette.dark {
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
        self.style.sync(&self.model, palette, window, cx);
        self.palette = palette;
        let finished_setup = self.setup_pending
            && self
                .model
                .setting("firstRun.completed")
                .and_then(|v| v.as_bool())
                == Some(true);
        if finished_setup
            || self
                .model
                .snapshot
                .storage
                .as_ref()
                .is_some_and(|s| s.fault == Some(bytebite_code_contracts::StorageFault::Unreadable))
        {
            self.setup_pending = false;
        }
        self.sync_local_selection(cx);
        let onboarding = self.onboarding();
        let covered = self.covered();
        if !covered {
            self.sync_panel_owner(window, cx);
            self.resume_initial_provider(cx);
        }
        self.retain_inherited();
        let revision = self
            .model
            .snapshot
            .draft
            .as_ref()
            .map(|d| d.work_mode_revision.as_str());
        for tab in self.tabs.values_mut() {
            if tab
                .pending_branch
                .as_ref()
                .is_some_and(|r| r.expected_draft_revision.as_deref() != revision)
            {
                tab.pending_branch = None;
            }
        }
        let new_session = self.style.preferences.scene_in_sessions
            || self
                .visible_tabs()
                .any(|k| self.tabs.get(&k).is_some_and(|t| t.session.is_none()));
        if covered {
            self.pages.cover();
        }
        for (&key, tab) in &self.tabs {
            let session = if !covered && self.visible_tabs().any(|k| k == key) {
                self.summary(key)
            } else {
                None
            };
            tab.media.update(cx, |media, cx| match session {
                Some(s) => media.begin(Some(&s.id), &s.workspace, cx),
                None => media.hide(cx),
            });
        }
        if self.settings || onboarding {
            self.preferences.update(cx, |prefs, cx| {
                prefs.sync(&self.model, palette, onboarding, window, cx)
            });
        } else {
            self.preferences.update(cx, |prefs, cx| {
                prefs.sync_palette(palette);
                prefs.hide(cx);
            });
            self.scene.update(cx, |scene, cx| {
                scene.configure(
                    &self.model.settings,
                    palette.dark,
                    new_session && !covered,
                    cx,
                )
            });
        }
        let summary = self
            .tabs
            .get(&self.active)
            .and_then(|t| t.session.as_deref())
            .and_then(|s| self.model.session(s));
        if self.library {
            self.extensions.update(cx, |view, cx| {
                view.sync(&self.model, summary, palette, window, cx)
            });
        } else {
            self.extensions.update(cx, |view, cx| view.hide(cx));
        }
        if (self.show_inspector || self.side_shown(self.active)) && !covered {
            let side = self.side_shown(self.active) || self.side_tool_available(self.active);
            let side_status = self.side_status(self.active);
            self.inspector.update(cx, |view, cx| {
                view.set_tools(side, side_status, cx);
                view.set_editor_attempt(
                    self.tabs
                        .get(&self.active)
                        .and_then(|tab| tab.editor_attempt.as_ref()),
                    cx,
                );
                view.sync(
                    summary,
                    summary.and_then(|s| self.panel_store.get(&s.id)),
                    palette,
                    window,
                    cx,
                )
            });
        } else {
            self.inspector.update(cx, |view, cx| view.hide(cx));
        }
        self.sync_usage_watch(cx);
        self.sync_other_panel(covered, window, cx);
        if finished_setup {
            self.focus_editor(window, cx);
        }
        self.suggest(window, cx);
        cx.notify();
    }

    fn send(&mut self, command: Command, cx: &mut Cx) -> bool {
        let target = matches!(&command, Command::Interrupt { .. }).then(|| {
            bytebite_code_native_client::workspace_access::LocalTarget::stop(
                &self.model.snapshot.epoch,
            )
        });
        self.send_observed(command, target, cx)
    }

    fn send_observed(
        &mut self,
        command: Command,
        target: Option<bytebite_code_native_client::workspace_access::LocalTarget>,
        cx: &mut Cx,
    ) -> bool {
        let token = command.id().to_owned();
        if let Command::StopBackgroundTask {
            session_id,
            task_id,
            ..
        } = &command
            && !self.task_stops.begin(&token, session_id, task_id)
        {
            return false;
        }
        let result = self.try_submit(command, target);
        if let Err(message) = result {
            self.task_stops.refused(&token);
            self.configuration.rejected(&token);
            self.notice = Some(message.into());
        }
        cx.notify();
        result.is_ok()
    }

    // Only explicit choices leave a failed configuration guard and a notice.
    // The caller rolls back a refused automatic choice without blocking input.
    fn try_submit(
        &mut self,
        command: Command,
        target: Option<bytebite_code_native_client::workspace_access::LocalTarget>,
    ) -> Result<(), &'static str> {
        if !matches!(
            &command,
            Command::SelectSession { .. } | Command::RestoreSession { .. }
        ) && command.session_id().is_some_and(|id| {
            self.tabs.values().any(|t| {
                t.archive
                    .as_ref()
                    .is_some_and(|row| row.details.session_id == id)
            })
        }) {
            return Err("This session is archived. Restore it first.");
        }
        self.configuration.begin(&command)?;
        // A broken event subscription must not strand a running provider.
        // The in-process engine still validates the runtime and epoch.
        let stop = target.is_some() && matches!(&command, Command::Interrupt { .. });
        if (!self.online && !stop) || self.closing() || !self.dispatch.submit(command, target) {
            Err("The engine is busy or disconnected. Nothing was sent.")
        } else {
            Ok(())
        }
    }

    fn save_setting(&mut self, key: &str, value: serde_json::Value, cx: &mut Cx) {
        self.send(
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
