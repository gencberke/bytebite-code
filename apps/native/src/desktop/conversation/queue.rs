//! The engine owns the queue. The tray holds only unsaved changes and a
//! command awaiting its own receipt. An edit has a field of its own, which
//! takes the composer's place, so the Session's draft is never touched.
use super::*;
use bytebite_code_contracts::{
    BackgroundTask, BackgroundTaskKind, BackgroundTaskState, CommandRefusal, InteractionMode,
    MessageAttachment, MessageAttachmentKind, ProviderCapabilities, ProviderCheck, QueuedMessage,
    SkillSelection, SteerStatus,
};
use bytebite_code_native_client::workspace_access::LocalTarget;

#[derive(Default)]
pub(in crate::desktop) struct Tray {
    pub(in crate::desktop) request_scroll: ScrollHandle,
    edit: Option<Edit>,
    pending: Option<Command>,
    resume: Option<Resume>,
    stray_enter: Option<StrayEnter>,
    /// Why the last Enter in the message field could not send.
    held: std::cell::RefCell<Option<String>>,
    /// Escape was pressed, so the next Tab leaves the message field.
    tab_leaves: bool,
}

/// Enter was meant for an edit that just ended. The own field ignores it until
/// another key, for a short time, or for as long as the key is still held.
struct StrayEnter {
    since: Instant,
    /// The last ignored press, until the key goes up.
    held: Option<Instant>,
    _keys: gpui::Subscription,
}

/// It also bounds the gap between two repeats, as a release can go unseen.
const STRAY_ENTER: Duration = Duration::from_secs(1);

/// One choice for the app run, in every Session and pane.
struct Folded(bool);
impl Global for Folded {}

fn folded(cx: &App) -> bool {
    cx.try_global::<Folded>().is_some_and(|folded| folded.0)
}

/// Resume's own progress. It waits until the queue has run. When the queue
/// pauses again, the tray says that Resume was tried just now and why.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Resume {
    Sent { ran: Option<Instant> },
    PausedAgain(Option<String>),
}

/// A queue that ran longer than this pauses for a reason of its own. It may
/// wait for background tasks in between.
const JUST_NOW: Duration = Duration::from_secs(10);

impl Resume {
    fn follow(self, session: &SessionSummary, now: Instant) -> Option<Self> {
        let queue = &session.queue;
        if session.latest_turn_status.is_active() || queue.entries.is_empty() {
            return None;
        }
        match self {
            Self::Sent { ran: Some(at) } if now.duration_since(at) > JUST_NOW => None,
            Self::Sent { ran: Some(_) } if queue.paused => {
                Some(Self::PausedAgain(queue.pause_reason.clone()))
            }
            Self::PausedAgain(reason) if !queue.paused || reason != queue.pause_reason => None,
            resume => Some(resume),
        }
    }
}

impl Tray {
    pub(super) fn busy(&self) -> bool {
        self.pending.is_some() || self.edit.is_some()
    }

    /// The command that the edit has to wait for, its own save or another.
    fn waits(&self) -> Option<&'static str> {
        self.pending.as_ref().map(|command| match command {
            Command::EditQueuedMessage { .. } => SAVING,
            _ => PENDING,
        })
    }
}

impl Conversation {
    pub(in crate::desktop) fn editing_queue(&self) -> bool {
        self.conversation.queue.edit.is_some()
    }
}

#[derive(PartialEq, Eq)]
enum EditSave {
    Editing,
    Accepted,
    Unconfirmed,
}

struct Edit {
    session: String,
    original: QueuedMessage,
    /// The message's text. Its Session references stay here, as chips.
    source: String,
    input: Entity<TextareaState>,
    attachments: Vec<String>,
    skills: Vec<SkillSelection>,
    save: EditSave,
}

impl Edit {
    fn text(&self, cx: &App) -> String {
        let body = self.input.read(cx).value().to_string();
        if body == navigation::editor_text(&self.source) {
            return self.source.clone();
        }
        navigation::edited_text(&self.source, body)
    }

    fn changed(&self, cx: &App) -> bool {
        self.text(cx) != self.original.text
            || self.attachments.len() != self.original.attachments.as_ref().map_or(0, Vec::len)
            || self.skills != self.original.skills.as_deref().unwrap_or_default()
    }
}

fn waiting(message: &QueuedMessage) -> bool {
    message.delivery_turn_id.is_none()
        && message.background_task_id.is_none()
        && message.delegated_task_ids.is_none()
        && message.child_request_id.is_none()
}

// Native subscriptions carry the complete queue in each SessionSummary.
// A missing summary is unknown. An empty queue has no LocalTarget and is
// still sufficient evidence that the last message left.
fn left_queue(summary: Option<&SessionSummary>, session: &str, message: &str) -> bool {
    summary.is_some_and(|row| {
        row.id == session
            && row.archive.is_none()
            && !row
                .queue
                .entries
                .iter()
                .any(|entry| entry.id == message && entry.delivery_turn_id.is_none())
    })
}

fn merge_edit(draft: &mut Draft, visible: String, text: &str, skills: Vec<SkillSelection>) {
    draft.text = navigation::edited_text(&draft.text, visible);
    draft.append_text(text);
    for skill in skills {
        if !draft.skills.contains(&skill) {
            draft.skills.push(skill);
        }
    }
}

fn steering(session: &SessionSummary, message: &QueuedMessage) -> bool {
    session.latest_steer.as_deref().is_some_and(|s| {
        s.status == SteerStatus::Submitting
            && s.queue_message_id.as_deref() == Some(message.id.as_str())
    })
}

fn held(tab: &Conversation, session: &SessionSummary) -> bool {
    !session.queue.paused
        && !session.queue.entries.is_empty()
        && tab.history.as_ref().is_some_and(|history| {
            history.control.session_id == session.id
                && history.control.waiting_for_background_tasks == Some(true)
        })
}

/// Why a waiting message cannot steer the working Turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Obstacle {
    Compaction,
    Provider,
    Plan,
    Attachments,
    Steering,
    Turn,
}

impl Obstacle {
    fn of(
        session: &SessionSummary,
        turn: &TurnOverview,
        caps: Option<&ProviderCapabilities>,
        message: &QueuedMessage,
    ) -> Self {
        let plan = turn
            .work_modes
            .as_ref()
            .is_some_and(|modes| modes.interaction_mode == InteractionMode::Plan);
        let images = caps.is_some_and(|c| c.attachments && c.image_steering == Some(true));
        let mut files = message.attachments.iter().flatten();
        if turn.compaction.is_some() {
            Self::Compaction
        } else if session.steering_unavailable == Some(true) || caps.is_some_and(|c| !c.steering) {
            Self::Provider
        } else if plan {
            Self::Plan
        } else if files.any(|file| !images || !file.sends_as_image()) {
            Self::Attachments
        } else if session
            .latest_steer
            .as_ref()
            .is_some_and(|s| s.turn_id == turn.id && s.status == SteerStatus::Submitting)
        {
            Self::Steering
        } else {
            Self::Turn
        }
    }

    /// Nothing the user waits for would end these, so no Steer is offered.
    fn lasting(self) -> bool {
        matches!(self, Self::Compaction | Self::Provider | Self::Plan)
    }

    fn text(self, provider: &str) -> String {
        match self {
            Self::Compaction => "Wait for context compaction to finish before steering.",
            Self::Provider => {
                return format!(
                    "{} can't steer a turn in progress.",
                    provider_label(provider)
                );
            }
            Self::Plan => "A turn in Plan can't be steered.",
            Self::Attachments => "Messages with attachments can't steer.",
            Self::Steering => "Another message is still steering this turn.",
            Self::Turn => "This turn isn't ready to steer yet.",
        }
        .into()
    }
}

fn hold_reason(tasks: &[BackgroundTask]) -> String {
    let running: Vec<_> = tasks
        .iter()
        .filter(|task| task.state == BackgroundTaskState::Running)
        .collect();
    if let [task] = running.as_slice() {
        let label = task.short_label.as_ref().unwrap_or(&task.label);
        return format!("\"{label}\" is still running. This sends when it ends.");
    }
    if running.is_empty() {
        return "Background tasks are still running. This sends when they end.".into();
    }
    let agents = running
        .iter()
        .filter(|task| task.kind == BackgroundTaskKind::Agent)
        .count();
    let counted = |count: usize, one: &str| match count {
        0 => None,
        1 => Some(format!("1 {one}")),
        _ => Some(format!("{count} {one}s")),
    };
    let counts: Vec<_> = [
        counted(running.len() - agents, "background task"),
        counted(agents, "subagent"),
    ]
    .into_iter()
    .flatten()
    .collect();
    format!(
        "{} are still running. This sends when they end.",
        counts.join(" and ")
    )
}

/// The model, effort and permission a message was queued with.
fn settings_label(message: &QueuedMessage, check: Option<&ProviderCheck>) -> String {
    let choice = &message.model_selection;
    let models = check.and_then(|check| {
        check
            .availability
            .as_ref()
            .map(|a| &a.models)
            .or_else(|| check.last_successful_catalog.as_ref().map(|c| &c.models))
    });
    let model = models
        .and_then(|models| models.iter().find(|m| m.id == choice.model))
        .map_or(&choice.model, |model| &model.label);
    let mut parts = vec![choices::model::selection_label(model, choice)];
    let catalog = check.and_then(|check| check.work_mode_catalog.as_ref());
    let plan = message
        .work_modes
        .as_ref()
        .is_some_and(|modes| modes.interaction_mode == InteractionMode::Plan);
    let mode = catalog
        .and_then(|catalog| {
            catalog
                .plan_runtime_label
                .as_ref()
                .filter(|_| plan)
                .or_else(|| {
                    let mut modes = catalog.runtime_modes.iter();
                    modes
                        .find(|mode| mode.id == message.runtime_mode)
                        .map(|mode| &mode.label)
                })
        })
        .unwrap_or(&message.runtime_mode);
    parts.push(mode.clone());
    if plan {
        parts.push("Plan".into());
    }
    parts.join(" · ")
}

#[derive(IntoElement)]
struct QueueReference {
    tab: WeakEntity<Conversation>,
    name: String,
    id: String,
    palette: Palette,
}

impl RenderOnce for QueueReference {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.tab
            .update(cx, |tab, cx| {
                tab.sent_reference(self.name, &self.id, self.palette, window, cx)
            })
            .unwrap_or_else(|_| div())
    }
}

fn pill(text: String, p: Palette) -> Div {
    caption(text, p)
        .max_w_full()
        .truncate()
        .px(px(6.))
        .rounded(px(4.))
        .bg(p.hover)
}

/// The composer's corner. The tray starts where that curve ends.
const TRAY_INSET: f32 = 23.;
const SAVING: &str = "Saving the queued message…";
const PENDING: &str = "Wait for the last change to the queue.";
const EDIT_FIRST: &str = "Save or cancel the queued edit first.";

/// The raised tone of a card. Light themes tell it apart by its border.
fn card(p: Palette) -> Hsla {
    p.popover
}

fn small(p: Palette) -> f32 {
    (p.ui_size - 2.).max(10.)
}

/// One line on why the queue waits. Its action follows at the end.
fn status_row(glyph: Svg, title: &'static str, reason: String, p: Palette) -> Div {
    row()
        .flex_shrink_0()
        .h(px(28.))
        .gap(px(8.))
        .pl(px(12.))
        .pr(px(4.))
        .child(glyph)
        .child(caption(title, p).flex_shrink_0().text_color(p.foreground))
        .child(
            caption(reason, p)
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(p.chat_faint()),
        )
}

enum Look {
    Icon(&'static str),
    Text(&'static str),
    Words,
}

enum Dropped {
    File(String),
    Skill(SkillSelection),
    Reference(usize, String),
}

/// What decides whether a waiting message can steer, read once for the list.
struct Steering<'a> {
    check: Option<&'a ProviderCheck>,
    working: Option<&'a TurnOverview>,
    preferred: bool,
    provider: String,
}

/// The tray's small controls. One that cannot act stays in its place and says why.
struct Controls {
    key: TabId,
    p: Palette,
    blocked: Option<&'static str>,
    observed: Option<LocalTarget>,
}

impl Controls {
    fn button(
        &self,
        name: &str,
        label: impl Into<SharedString>,
        look: Look,
        blocked: Option<String>,
        cx: &ViewCx,
        act: impl Fn(&mut Conversation, &mut Window, &mut ViewCx) + 'static,
    ) -> Stateful<Div> {
        let p = self.p;
        let label = label.into();
        let open = blocked.is_none();
        let (glyph, words) = match look {
            Look::Icon(glyph) => (Some(glyph), false),
            Look::Text(glyph) => (Some(glyph), true),
            Look::Words => (None, true),
        };
        let hint = match &blocked {
            Some(reason) => Some(reason.clone()),
            None => (!words).then(|| label.to_string()),
        };
        let spoken = blocked.map_or(label.to_string(), |reason| format!("{label}: {reason}"));
        let ink = if words { p.foreground } else { p.muted };
        action(
            format!("{name}-{}", self.key),
            spoken,
            Palette {
                hover: if open {
                    p.hover
                } else {
                    gpui::transparent_black()
                },
                ..p
            },
            cx,
            move |this, w, cx| {
                if open {
                    act(this, w, cx);
                }
            },
        )
        .h(px(24.))
        .rounded(px(6.))
        .justify_center()
        .map(|el| if words { el.px(px(8.)) } else { el.w(px(24.)) })
        .child(
            row()
                .gap(px(4.))
                .text_size(px(small(p)))
                .text_color(p.foreground)
                .when(!open, |el| el.opacity(0.5))
                .children(glyph.map(|glyph| mark(glyph, 14., ink)))
                .when(words, |el| el.child(label)),
        )
        .when_some(hint, |el, hint| {
            el.tooltip(move |w, cx| {
                bytebite_code_native::tooltip::Tooltip::new(hint.clone()).build(w, cx)
            })
        })
    }

    /// The command names the queue that this frame shows, not a later one.
    fn command(
        &self,
        name: &str,
        label: &'static str,
        look: Look,
        reason: Option<String>,
        cx: &ViewCx,
        command: impl Fn() -> Command + 'static,
    ) -> Stateful<Div> {
        let observed = self.observed.clone();
        let blocked = reason.or_else(|| self.blocked.map(str::to_owned));
        self.button(name, label, look, blocked, cx, move |this, window, cx| {
            if let Some(observed) = &observed {
                let command = command();
                let steer = matches!(command, Command::SteerQueuedMessage { .. });
                if this.queue_command(command, observed, cx) && steer {
                    this.after_queued_steer(window, cx);
                }
            }
        })
    }
}

fn queued_label(message: &QueuedMessage) -> String {
    let (text, refs) = crate::commands::split_session_references(&message.text);
    if !text.trim().is_empty() {
        // Two lines are shown. Line breaks would waste them.
        let start: String = text.chars().take(512).collect();
        return start.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    if !refs.is_empty() {
        return "Session reference".into();
    }
    if let Some(skills) = message.skills.as_ref().filter(|s| !s.is_empty()) {
        return skills
            .iter()
            .map(|s| format!("/{}", s.name))
            .collect::<Vec<_>>()
            .join(" ");
    }
    "Attachments".into()
}

impl Desktop {
    // The complete queue arrives with a Session event or a subscription.
    // Settlement can write a draft. It must never depend on painting a tab.
    pub(in crate::desktop) fn reconcile_queue_edits(&self, window: &mut Window, cx: &mut Cx) {
        for view in self.tabs.values() {
            view.update(cx, |tab, cx| tab.reconcile_queue(window, cx));
        }
    }

    // A queue can run and pause again within one batch of events. Only the
    // event itself still shows that it ran.
    pub(in crate::desktop) fn observe_queue_run(&self, event: &EngineEvent, cx: &mut Cx) {
        let EngineUpdate::SessionChanged { session } = &event.update else {
            return;
        };
        if session.queue.paused {
            return;
        }
        for view in self.tabs.values() {
            let tab = view.read(cx);
            if tab.conversation.queue.resume == Some(Resume::Sent { ran: None })
                && tab.session.as_deref() == Some(session.id.as_str())
            {
                view.update(cx, |tab, _| {
                    let ran = Some(Instant::now());
                    tab.conversation.queue.resume = Some(Resume::Sent { ran });
                });
            }
        }
    }

    // Events were missed. The run that Resume waits for may be among them.
    pub(in crate::desktop) fn forget_queue_resumes(&self, cx: &mut Cx) {
        for view in self.tabs.values() {
            if view.read(cx).conversation.queue.resume.is_some() {
                view.update(cx, |tab, _| tab.conversation.queue.resume = None);
            }
        }
    }
}

impl Conversation {
    /// Closing loses neither an unsaved comment nor a queued edit.
    pub(in crate::desktop) fn can_leave_edits(&self, cx: &mut ViewCx) -> bool {
        if !self.can_leave_selection(cx) {
            return false;
        }
        let tray = &self.conversation.queue;
        let Some(edit) = tray.edit.as_ref() else {
            return true;
        };
        if tray.pending.is_none() && !edit.input.read(cx).is_composing() && !edit.changed(cx) {
            return true;
        }
        let title = self
            .summary(cx)
            .map_or("this session", |s| s.title.as_str());
        // Name only what the composer offers now.
        let text = if let Some(reason) = tray.waits() {
            format!("{reason} Then close {title} again.")
        } else if self.keeps_edit(edit, cx) {
            format!("Keep the queued edit in {title} in the draft or cancel it before closing.")
        } else if self.edit_block(edit, cx).is_some() {
            format!("Finish or cancel the queued edit in {title} before closing.")
        } else {
            format!("Save or cancel the queued edit in {title} before closing.")
        };
        self.services.notices.show(text, cx);
        self.changed(cx);
        false
    }

    /// Both actions send the stored first entry, bypassing the editor.
    fn next_has_unsaved_edits(&self, session: &SessionSummary, cx: &App) -> bool {
        self.conversation.queue.edit.as_ref().is_some_and(|edit| {
            let next = session.queue.entries.first();
            next.is_some_and(|next| next.id == edit.original.id)
                && (edit.input.read(cx).is_composing() || edit.changed(cx))
        })
    }

    fn after_queued_steer(&mut self, window: &mut Window, cx: &mut ViewCx) {
        self.jump_latest(window, cx);
        // Steer removes its own button. Return focus now, never on
        // a delayed receipt after the user may have moved on.
        if self.conversation.passage.is_none() && !self.composer_read_only(cx) {
            self.ignore_stray_enter(cx);
            cx.emit(Event::FocusSteeredDraft);
        }
    }

    fn queue_command(&mut self, command: Command, observed: &LocalTarget, cx: &mut ViewCx) -> bool {
        let Some(session) = self.summary(cx) else {
            return false;
        };
        if self.conversation.queue.pending.is_some()
            || session.archive.is_some()
            || self.opening.is_some()
            || self.history.is_none()
        {
            return false;
        }
        let sends_next = matches!(
            &command,
            Command::ResumeQueue { .. } | Command::StopAllBackgroundTasks { .. }
        );
        if sends_next && self.next_has_unsaved_edits(session, cx) {
            self.services.notices.show(EDIT_FIRST.into(), cx);
            cx.emit(Event::QueueChanged);
            return false;
        }
        let current = match &command {
            Command::StopAllBackgroundTasks { session_id, .. } => {
                session_id == &session.id && held(self, session)
            }
            Command::ResumeQueue { session_id, .. } => {
                session_id == &session.id
                    && session.queue.paused
                    && !session.latest_turn_status.is_active()
                    && self.active_turn().is_none()
            }
            Command::EditQueuedMessage {
                session_id,
                message_id,
                ..
            } => {
                session_id == &session.id
                    && self.conversation.queue.edit.as_ref().is_some_and(|edit| {
                        edit.save == EditSave::Editing
                            && edit.original.id == *message_id
                            && session.queue.entries.contains(&edit.original)
                            && !steering(session, &edit.original)
                    })
            }
            Command::RemoveQueuedMessage {
                session_id,
                message_id,
                ..
            } => {
                session_id == &session.id
                    && session.queue.entries.iter().any(|m| {
                        m.id == *message_id && m.delivery_turn_id.is_none() && !steering(session, m)
                    })
            }
            Command::SteerQueuedMessage {
                session_id,
                message_id,
                expected_provider_instance,
                expected_turn_id,
                ..
            } => {
                session_id == &session.id
                    && expected_provider_instance == &session.provider_instance
                    && session.queue.entries.iter().any(|m| {
                        m.id == *message_id
                            && self.queue_steer_target(session, m, cx)
                                == Some(expected_turn_id.as_str())
                    })
            }
            _ => false,
        };
        if !current || self.services.model.read(cx).queue_target(&session.id) != Some(observed) {
            self.services.notices.show(
                "The queue changed. Review the current message before trying again.".into(),
                cx,
            );
            cx.emit(Event::QueueChanged);
            return false;
        }
        if self.services.submissions.send_observed(
            Purpose::Queue,
            command.clone(),
            Some(observed.clone()),
            cx,
        ) {
            let tray = &mut self.conversation.queue;
            if matches!(&command, Command::ResumeQueue { .. }) {
                tray.resume = Some(Resume::Sent { ran: None });
            }
            tray.pending = Some(command);
            cx.emit(Event::QueueChanged);
            true
        } else {
            false
        }
    }

    pub(in crate::desktop) fn awaits_queue(&self, token: &str) -> bool {
        let pending = self.conversation.queue.pending.as_ref();
        pending.is_some_and(|command| command.id() == token)
    }

    pub(in crate::desktop) fn queue_receipt(
        &mut self,
        token: &str,
        result: &Result<CommandReceipt, String>,
        window: &mut Window,
        cx: &mut ViewCx,
    ) {
        let command = self.conversation.queue.pending.take();
        let editing = matches!(&command, Some(Command::EditQueuedMessage { .. }));
        let resuming = matches!(&command, Some(Command::ResumeQueue { .. }));
        let edit = self.conversation.queue.edit.as_ref();
        let writing = edit.is_some_and(|edit| edit.input.focus_handle(cx).is_focused(window));
        if resuming && !result.as_ref().is_ok_and(|receipt| receipt.accepted) {
            self.conversation.queue.resume = None;
        }
        match result {
            Ok(receipt)
                if receipt.command_id == token
                    && receipt
                        .session_id
                        .as_ref()
                        .is_none_or(|id| self.session.as_ref() == Some(id)) =>
            {
                if receipt.accepted {
                    if let Some(Command::EditQueuedMessage {
                        session_id,
                        message_id,
                        text,
                        ..
                    }) = &command
                    {
                        // An accepted edit can already be running by the time
                        // the receipt arrives. Keep the user's work once, just
                        // as when the queue changes before they press Save.
                        if left_queue(
                            self.services.model.read(cx).session(session_id),
                            session_id,
                            message_id,
                        ) {
                            // Keep the acknowledgement with the edit if marked input delays the merge.
                            if let Some(edit) = &mut self.conversation.queue.edit {
                                edit.save = EditSave::Accepted;
                            }
                            self.keep_queue_edit(true, window, cx);
                        } else if self.conversation.queue.edit.as_ref().is_some_and(|edit| {
                            // A final input event may have arrived before the
                            // editor became read-only.
                            edit.text(cx) != *text
                        }) {
                            self.keep_queue_edit(false, window, cx);
                        } else if let Some(edit) = self.conversation.queue.edit.take()
                            && edit.input.focus_handle(cx).is_focused(window)
                        {
                            cx.emit(Event::FocusInput);
                        }
                        // The Enter that saved may be doubled or still held.
                        if writing && self.conversation.queue.edit.is_none() {
                            self.ignore_stray_enter(cx);
                        }
                    }
                } else if editing && receipt.refusal == Some(CommandRefusal::MessageNotQueued) {
                    self.keep_queue_edit(true, window, cx);
                } else {
                    self.services.notices.show(
                        receipt
                            .error
                            .clone()
                            .unwrap_or_else(|| "The queue action was declined.".into()),
                        cx,
                    );
                }
            }
            _ => {
                if editing && let Some(edit) = self.conversation.queue.edit.as_mut() {
                    edit.save = EditSave::Unconfirmed;
                }
                self.services.notices.show(
                    "Queue change unconfirmed. Check the current queue before trying again.".into(),
                    cx,
                );
            }
        }
        // A queue update may have arrived while reconciliation was waiting
        // for this receipt, including when the editing tab is now hidden.
        self.reconcile_queue(window, cx);
        if editing {
            self.changed(cx);
        } else {
            cx.emit(Event::QueueChanged);
        }
    }

    fn start_queue_edit(&mut self, message: &str, window: &mut Window, cx: &mut ViewCx) {
        // A controls-only tab cannot preserve an edit when the message leaves.
        if !self.editor.loaded() {
            return;
        }
        // A lost send receipt pins the command to the existing draft prefix.
        // Merging a queue edit now would make Send replay only that prefix.
        if self.uncertain {
            self.services.notices.show(
                "Resolve the unconfirmed send before editing the queue.".into(),
                cx,
            );
            self.changed(cx);
            return;
        }
        if self.intake.busy()
            || self.sending.is_some()
            || self.recalling()
            || self.retry_preparing()
            || self.input.read(cx).is_composing()
            || self.editing_passage()
        {
            self.services.notices.show(
                "Finish the current draft action before editing the queue.".into(),
                cx,
            );
            self.changed(cx);
            return;
        }
        let Some(session) = self.summary(cx).filter(|s| s.archive.is_none()) else {
            return;
        };
        let Some(entry) = session
            .queue
            .entries
            .iter()
            .find(|m| m.id == message && waiting(m) && !steering(session, m))
        else {
            return;
        };
        let original = entry.clone();
        let session = session.id.clone();
        let tray = &self.conversation.queue;
        if tray.pending.is_some() {
            return;
        }
        // Another message takes the composer only when nothing would be lost.
        if let Some(edit) = &tray.edit
            && (edit.save != EditSave::Editing
                || edit.input.read(cx).is_composing()
                || edit.changed(cx))
        {
            self.services.notices.show(
                "Save or cancel the current edit before editing another message.".into(),
                cx,
            );
            self.changed(cx);
            return;
        }
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 10)
                .submit_on_enter(true)
                .placeholder("Edit the queued message")
                .default_value(navigation::editor_text(&original.text))
        });
        self.conversation.queue.edit = Some(Edit {
            session,
            source: original.text.clone(),
            attachments: original
                .attachments
                .iter()
                .flatten()
                .map(|f| f.id.clone())
                .collect(),
            skills: original.skills.clone().unwrap_or_default(),
            original,
            input: input.clone(),
            save: EditSave::Editing,
        });
        cx.subscribe_in(
            &input,
            window,
            move |this, input, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.queue_edit_typed(input, window, cx);
                }
                if matches!(event, InputEvent::Blur | InputEvent::Change)
                    && this.state(cx).covered()
                {
                    cx.defer_in(window, move |this, w, cx| this.reconcile_queue(w, cx));
                }
                if matches!(event, InputEvent::PressEnter { shift: false, .. })
                    && !this.state(cx).covered()
                    && this.state(cx).popover.is_none()
                    && !this.pages.read(cx).is_expanded()
                    && !this.modal_blocks_input(window, cx)
                    && this.active_conversation(cx)
                    && this
                        .conversation
                        .queue
                        .edit
                        .as_ref()
                        .is_some_and(|edit| &edit.input == input && edit.save == EditSave::Editing)
                    && input.focus_handle(cx).is_focused(window)
                    && !input.read(cx).is_composing()
                {
                    if !this.suggestion_key("enter", window, cx) {
                        this.save_queue_edit(cx);
                    }
                } else if matches!(event, InputEvent::Focus) {
                    cx.emit(Event::QueueFocused);
                }
            },
        )
        .detach();
        // A cancelled preedit can end without a Change event. Reconcile
        // only after the field has committed its text, even if now covered.
        let mut composing = false;
        cx.observe_in(&input, window, move |_, input, window, cx| {
            let marked = input.read(cx).is_composing();
            if std::mem::replace(&mut composing, marked) && !marked {
                cx.defer_in(window, move |this, window, cx| {
                    this.reconcile_queue(window, cx);
                });
            }
        })
        .detach();
        input.update(cx, |editor, cx| {
            let end = editor.value().len();
            editor.set_selected_range(end..end, cx);
            editor.focus(window, cx);
        });
        self.changed(cx);
    }

    // A reference that was typed out becomes a chip, as in the own draft.
    fn queue_edit_typed(
        &mut self,
        input: &Entity<TextareaState>,
        window: &mut Window,
        cx: &mut ViewCx,
    ) {
        let edit = self.conversation.queue.edit.as_mut();
        let Some(edit) = edit.filter(|edit| &edit.input == input) else {
            return;
        };
        edit.source = edit.text(cx);
        cx.emit(Event::QueueTyped);
        let visible = navigation::editor_text(&edit.source);
        if visible != input.read(cx).value().as_ref() {
            let end = visible.len();
            input.update(cx, |input, cx| {
                input.set_value(visible, window, cx);
                input.set_selected_range(end..end, cx);
            });
            self.changed(cx);
        } else {
            App::notify(cx, self.foot.entity_id());
        }
    }

    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn queue_edit_focused(&self, window: &Window, cx: &App) -> bool {
        self.conversation
            .queue
            .edit
            .as_ref()
            .is_some_and(|edit| edit.input.focus_handle(cx).is_focused(window))
    }

    pub(in crate::desktop) fn escape_queue_edit(
        &mut self,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> bool {
        let Some(edit) = self
            .conversation
            .queue
            .edit
            .as_ref()
            .filter(|edit| edit.input.focus_handle(cx).is_focused(window))
        else {
            return false;
        };
        if edit.input.read(cx).is_composing() || self.suggestion_key("escape", window, cx) {
            return true;
        }
        let editing = edit.save == EditSave::Editing;
        cx.stop_propagation();
        // A failed acknowledgement leaves this as the only visible copy.
        // Require an explicit choice between Keep in draft and Cancel.
        if editing {
            self.cancel_queue_edit(cx);
        }
        true
    }

    fn cancel_queue_edit(&mut self, cx: &mut ViewCx) {
        let tray = &mut self.conversation.queue;
        if let Some(reason) = tray.waits() {
            self.services.notices.show(reason.into(), cx);
            self.changed(cx);
            return;
        }
        if tray.edit.take().is_some() {
            self.hide_edit_menu(cx);
            cx.emit(Event::FocusInput);
            self.changed(cx);
        }
    }

    fn hide_edit_menu(&self, cx: &mut ViewCx) {
        if self.state(cx).active == self.key {
            self.suggestions.update(cx, |list, cx| list.hide(cx));
        }
    }

    fn save_queue_edit(&mut self, cx: &mut ViewCx) {
        let Some(edit) = &self.conversation.queue.edit else {
            return;
        };
        if edit.input.read(cx).is_composing() {
            return;
        }
        if let Some(reason) = self.edit_block(edit, cx) {
            self.services.notices.show(reason.into(), cx);
            self.changed(cx);
            return;
        }
        let text = edit.text(cx);
        let Some(observed) = self
            .services
            .model
            .read(cx)
            .queue_target(&edit.session)
            .cloned()
        else {
            self.services.notices.show(
                "The queue changed. Check the current message before trying again.".into(),
                cx,
            );
            self.changed(cx);
            return;
        };
        self.hide_edit_menu(cx);
        let changed = edit.original.skills.as_deref().unwrap_or_default() != edit.skills.as_slice();
        self.queue_command(
            Command::EditQueuedMessage {
                command_id: id(),
                session_id: edit.session.clone(),
                message_id: edit.original.id.clone(),
                text,
                attachment_ids: edit.attachments.clone(),
                skills: changed.then(|| edit.skills.clone()),
            },
            &observed,
            cx,
        );
    }

    fn reconcile_queue(&mut self, window: &mut Window, cx: &mut ViewCx) {
        if let Some(resume) = self.conversation.queue.resume.take() {
            let next = match self.summary(cx) {
                Some(session) => resume.follow(session, Instant::now()),
                None => None,
            };
            self.conversation.queue.resume = next;
        }
        let tray = &self.conversation.queue;
        if let Some(edit) = &tray.edit
            && tray.pending.is_none()
            && self.services.submissions.read(cx).online
            && !self.services.model.read(cx).storage_unavailable()
            && self
                .services
                .model
                .read(cx)
                .snapshot
                .runtime_recovery_error
                .is_none()
            && !edit.input.read(cx).is_composing()
            && left_queue(self.summary(cx), &edit.session, &edit.original.id)
        {
            self.keep_queue_edit(true, window, cx);
        }
    }

    // Never transfer an attachment handle from a sent message to a new draft.
    // A failed disk write leaves the merged text visible and blocks normal close.
    fn keep_queue_edit(&mut self, automatic: bool, window: &mut Window, cx: &mut ViewCx) {
        let tray = &self.conversation.queue;
        if self.archive.is_some()
            || self.sending.is_some()
            || self.uncertain
            || self.input.read(cx).is_composing()
            || tray.pending.is_some()
            || tray.edit.as_ref().is_none_or(|edit| {
                self.session.as_deref() != Some(edit.session.as_str())
                    || edit.input.read(cx).is_composing()
            })
        {
            return;
        }
        let Some(edit) = self.conversation.queue.edit.take() else {
            return;
        };
        self.hide_edit_menu(cx);
        // The draft returns to the same place, and the caret with it.
        if edit.input.focus_handle(cx).is_focused(window) {
            cx.emit(Event::FocusInput);
            // An Enter on its way was meant to save the edit, not to send this.
            if automatic {
                self.ignore_stray_enter(cx);
            }
        }
        if automatic && !edit.changed(cx) {
            self.changed(cx);
            return;
        }
        let text = edit.text(cx);
        if text.trim().is_empty() && edit.skills.is_empty() {
            self.services
                .notices
                .show("The queued edit had no text or Skills to keep.".into(), cx);
            self.changed(cx);
            return;
        }
        let visible = self.input.read(cx).value().to_string();
        let mut draft = self.draft.clone();
        merge_edit(&mut draft, visible, &text, edit.skills);
        self.set_draft(draft, window, cx);
        if self.persist(cx) {
            self.services.notices.show(if edit.save == EditSave::Unconfirmed {
                    "Save unconfirmed. Your edit is in the draft. Check whether it already ran before sending."
                } else if edit.save == EditSave::Accepted {
                    "Edit saved. The message left the queue. Check history before resending."
                } else if automatic {
                    "Queued message is no longer queued. The edited text is in the draft."
                } else {
                    "Kept the text and Skills in the draft. Attachments stay with the queued message."
                }
                .into(), cx);
        }
        self.changed(cx);
    }

    fn ignore_stray_enter(&mut self, cx: &mut ViewCx) {
        let weak = cx.weak_entity();
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            let _ = weak.update(cx, |this, cx| {
                if event.keystroke.key != "enter" && this.input.focus_handle(cx).is_focused(window)
                {
                    this.accept_enter();
                }
            });
        });
        self.conversation.queue.stray_enter = Some(StrayEnter {
            since: Instant::now(),
            held: None,
            _keys: keys,
        });
    }

    /// Why the last Enter in the message field could not send.
    pub(in crate::desktop) fn enter_reason(&self) -> &std::cell::RefCell<Option<String>> {
        &self.conversation.queue.held
    }

    pub(in crate::desktop) fn tab_leaves(&mut self) -> &mut bool {
        &mut self.conversation.queue.tab_leaves
    }

    pub(in crate::desktop) fn accept_enter(&mut self) {
        self.conversation.queue.stray_enter = None;
    }

    pub(in crate::desktop) fn enter_released(&mut self) {
        if let Some(stray) = &mut self.conversation.queue.stray_enter {
            stray.held = None;
        }
    }

    pub(in crate::desktop) fn ignores_enter(&mut self) -> bool {
        let Some(stray) = &mut self.conversation.queue.stray_enter else {
            return false;
        };
        let now = Instant::now();
        let recent = |at: Instant| now.duration_since(at) < STRAY_ENTER;
        if recent(stray.since) || stray.held.is_some_and(recent) {
            stray.held = Some(now);
            return true;
        }
        self.accept_enter();
        false
    }

    fn queue_steer_target<'a>(
        &self,
        session: &'a SessionSummary,
        message: &QueuedMessage,
        cx: &App,
    ) -> Option<&'a str> {
        let turn = self.active_turn()?;
        if !waiting(message) || steering(session, message) {
            return None;
        }
        self.services.model.read(cx).queued_steer_target(
            session,
            turn,
            self.services
                .submissions
                .read(cx)
                .stops
                .stopping_turn_id(&session.id, turn)
                .is_some(),
            message,
        )
    }

    /// The tray above the composer, which covers its foot. It holds what waits
    /// for an answer, then the queue, and keeps room for the conversation.
    pub(in crate::desktop) fn composer_tray(
        &self,
        requests: Option<AnyElement>,
        tallest: Pixels,
        cx: &ViewCx,
    ) -> Option<AnyElement> {
        let p = Palette::current(cx);
        let asks = requests.is_some();
        let queue = self.queue_view(!asks, cx);
        if !asks && queue.is_none() {
            return None;
        }
        Some(
            column()
                .id(format!("composer-tray-{}", self.key))
                .mx(px(TRAY_INSET))
                .max_h(tallest)
                .rounded_t(px(12.))
                // The gap above the composer, then the part behind it.
                .mb(px(-18.))
                .pb(px(12.))
                .bg(card(p))
                .border_1()
                .border_color(if p.dark {
                    gpui::transparent_black()
                } else {
                    p.border
                })
                .shadow_sm()
                .map(|tray| {
                    // A lone queue keeps its header and scrolls its messages.
                    if asks {
                        tray.track_scroll(&self.conversation.queue.request_scroll)
                            .overflow_y_scroll()
                    } else {
                        tray.overflow_hidden()
                    }
                })
                .children(requests)
                .children(queue.map(|queue| {
                    if asks {
                        queue.flex_none().border_t_1().border_color(p.border)
                    } else {
                        queue
                    }
                }))
                .into_any_element(),
        )
    }

    /// `first` rounds its wash with the corner of the tray.
    fn queue_view(&self, first: bool, cx: &ViewCx) -> Option<Stateful<Div>> {
        let key = self.key;
        let tray = &self.conversation.queue;
        let p = Palette::current(cx);
        let session = self.summary(cx)?;
        let paused = session.queue.paused;
        if session.queue.entries.is_empty() {
            return None;
        }
        let entries: Vec<_> = bytebite_code_native_client::delivery::tray_messages(
            session,
            Some(&self.services.model.read(cx).snapshot),
        )
        .collect();
        let held = !paused && held(self, session);
        if entries.is_empty() && !paused && !held {
            return None;
        }
        let collapsed = folded(cx);
        let observed = self.services.model.read(cx).queue_target(&session.id);
        let blocked = if tray.pending.is_some() {
            Some(PENDING)
        } else if !self.services.submissions.read(cx).online {
            Some("Reconnect to change the queue.")
        } else if self.opening.is_some() || self.history.is_none() || observed.is_none() {
            Some("Wait for the session to finish opening.")
        } else {
            None
        };
        let control = Controls {
            key,
            p,
            blocked,
            observed: observed.cloned(),
        };
        let status = if paused {
            Some(self.paused_row(session, &control, cx))
        } else {
            held.then(|| self.held_row(session, &control, cx))
        };
        let tray = column()
            .id(format!("queue-{key}"))
            .role(Role::Group)
            .min_h_0()
            .flex_shrink(1.)
            .bg(p.code)
            .when(first, |inner| inner.rounded_t(px(11.)))
            .text_size(px(small(p)))
            .line_height(px(16.))
            .children(status);
        // Even an internal delivery may need an explicit Resume after Stop.
        let Some(next) = entries.first() else {
            return Some(tray);
        };
        let fold = control
            .button(
                "fold-queue",
                if collapsed {
                    "Show queued messages"
                } else {
                    "Hide queued messages"
                },
                Look::Icon(if collapsed {
                    "chevron-down"
                } else {
                    "chevron-up"
                }),
                None,
                cx,
                |_, _, cx| {
                    let next = !folded(cx);
                    cx.set_global(Folded(next));
                    cx.emit(Event::QueueChanged);
                },
            )
            .aria_expanded(!collapsed);
        let header = row()
            .flex_shrink_0()
            .h(px(32.))
            .gap(px(8.))
            .pl(px(16.))
            .pr(px(8.))
            .child(mark("followup", 14., p.chat_faint()))
            .child(
                caption("Queued", p)
                    .flex_shrink_0()
                    .text_color(p.foreground),
            )
            .child(
                caption(entries.len().to_string(), p)
                    .flex_shrink_0()
                    .text_color(p.chat_faint()),
            )
            .child(
                fill()
                    .truncate()
                    .text_size(px(small(p)))
                    .when(collapsed, |line| {
                        line.child(format!("Next: {}", queued_label(next)))
                    }),
            )
            .child(fold);
        let list = (!collapsed).then(|| {
            let mut list = column()
                .id(format!("queue-list-{key}"))
                .flex_shrink(1.)
                .min_h_0()
                .max_h(px(288.))
                .overflow_y_scroll()
                .gap(px(4.))
                .px(px(8.));
            let steer = self.steering_context(session, cx);
            for entry in entries.iter().copied() {
                list = list.child(self.queued_card(session, entry, &steer, &control, cx));
            }
            list
        });
        let count = entries.len();
        let name = format!(
            "{count} {} message{}",
            if held { "held" } else { "queued" },
            if count == 1 { "" } else { "s" }
        );
        Some(
            tray.aria_label(name)
                .when(!collapsed, |inner| inner.pb(px(8.)))
                .child(header)
                .children(list),
        )
    }

    fn paused_row(&self, session: &SessionSummary, control: &Controls, cx: &ViewCx) -> Div {
        let p = control.p;
        let resume = self.conversation.queue.resume.as_ref();
        let resuming = matches!(resume, Some(Resume::Sent { .. }));
        let active = session.latest_turn_status.is_active() || self.active_turn().is_some();
        let limited = session.limit.is_some();
        let reason = session.queue.pause_reason.as_deref();
        let why = if active {
            "Resume after current work ends.".into()
        } else if matches!(resume, Some(Resume::PausedAgain(_))) {
            format!(
                "Tried to resume just now. {}",
                reason.unwrap_or("It paused again.")
            )
        } else if limited {
            "Resume queue starts with the first queued message.".into()
        } else {
            reason.unwrap_or("Resume queued work when ready.").into()
        };
        let line = status_row(mark("pause-circle", 16., p.muted), "Queue paused", why, p);
        if session.archive.is_some() {
            return line;
        }
        let blocked = if active {
            Some("Resume after current work ends.".into())
        } else if resuming {
            Some("Resuming the queue.".into())
        } else if self.next_has_unsaved_edits(session, cx) {
            Some(EDIT_FIRST.into())
        } else {
            None
        };
        let session = session.id.clone();
        line.child(control.command(
            "resume",
            if limited { "Resume queue" } else { "Resume" },
            Look::Text(if resuming { "clock" } else { "play-sm" }),
            blocked,
            cx,
            move || Command::ResumeQueue {
                command_id: id(),
                session_id: session.clone(),
            },
        ))
    }

    fn held_row(&self, session: &SessionSummary, control: &Controls, cx: &ViewCx) -> Div {
        let p = control.p;
        let tasks = self.history.as_ref().map(|h| h.tasks.headers());
        let line = status_row(
            mark("clock", 14., p.chat_faint()),
            "Waiting for background tasks",
            hold_reason(tasks.unwrap_or_default()),
            p,
        );
        if session.archive.is_some() {
            return line;
        }
        let stopping = matches!(
            self.conversation.queue.pending,
            Some(Command::StopAllBackgroundTasks { .. })
        );
        let blocked = self
            .next_has_unsaved_edits(session, cx)
            .then(|| EDIT_FIRST.to_owned());
        let session = session.id.clone();
        line.child(control.command(
            "stop-held",
            "Stop tasks and send",
            Look::Text(if stopping { "clock" } else { "stop-circle" }),
            blocked,
            cx,
            move || Command::StopAllBackgroundTasks {
                command_id: id(),
                session_id: session.clone(),
            },
        ))
    }

    fn steering_context<'a>(&'a self, session: &SessionSummary, cx: &'a App) -> Steering<'a> {
        let model = self.services.model.read(cx);
        Steering {
            check: self.check(cx),
            working: self.active_turn().filter(|turn| {
                turn.status == TurnStatus::Working && self.stopping_turn(cx).is_none()
            }),
            preferred: model
                .setting("general.followUpBehavior")
                .and_then(|value| value.as_str())
                == Some("steer"),
            provider: session.provider.clone(),
        }
    }

    fn queued_card(
        &self,
        session: &SessionSummary,
        entry: &QueuedMessage,
        steer: &Steering,
        control: &Controls,
        cx: &ViewCx,
    ) -> Div {
        let p = control.p;
        let uid = format!("{}-{}", self.key, entry.id);
        let steered = steering(session, entry);
        let target = self.queue_steer_target(session, entry, cx);
        let obstacle = steer
            .working
            .filter(|_| target.is_none() && waiting(entry) && !steered)
            .map(|turn| Obstacle::of(session, turn, steer.check.map(|c| &c.capabilities), entry));
        let text = (p.ui_size * 1.5).round();
        let mut line = row().items_start().gap(px(8.)).child(
            div()
                .flex_1()
                .min_w_0()
                .py(px(2.))
                .text_size(px(p.ui_size))
                .line_height(px(text))
                .text_color(p.foreground)
                .line_clamp(2)
                .text_ellipsis()
                .child(queued_label(entry)),
        );
        if session.archive.is_none() {
            let reason = obstacle
                .filter(|obstacle| !obstacle.lasting())
                .map(|obstacle| obstacle.text(&steer.provider));
            line = line.child(self.card_actions(session, entry, target, reason, control, cx));
        }
        let mut body = column()
            .w_full()
            .flex_shrink_0()
            .bg(card(p))
            .rounded(px(8.))
            .pl(px(12.))
            .pr(px(4.))
            .py(px(6.))
            .gap(px(4.));
        if let Some(sender) = entry
            .sender_session_id
            .as_deref()
            .filter(|_| waiting(entry))
        {
            let uid = format!("queued-{uid}");
            body = body.child(self.sender_line(sender, &uid, p, cx).h(px(20.)));
        }
        let (_, refs) = crate::commands::split_session_references(&entry.text);
        if !refs.is_empty() {
            let links = refs
                .into_iter()
                .enumerate()
                .map(|(index, id)| QueueReference {
                    tab: cx.weak_entity(),
                    name: format!("queued-reference-{uid}-{index}"),
                    id: id.to_owned(),
                    palette: p,
                });
            body = body.child(row().flex_wrap().gap(px(6.)).children(links));
        }
        body = body.child(line);
        // A message that is only Skills already names them in its line.
        let skills = entry
            .skills
            .iter()
            .flatten()
            .filter(|_| !entry.text.is_empty());
        let skills: Vec<_> = skills.map(|s| pill(format!("/{}", s.name), p)).collect();
        if !skills.is_empty() {
            body = body.child(row().flex_wrap().gap(px(4.)).children(skills));
        }
        let mut files = entry.attachments.iter().flatten().peekable();
        if files.peek().is_some() {
            body = body.child(
                row()
                    .flex_wrap()
                    .gap(px(4.))
                    .children(files.map(|file| self.queued_file(&session.id, entry, file, p, cx))),
            );
        }
        // The queue itself shows a message that waits behind a compaction.
        let note = obstacle
            .filter(|obstacle| steer.preferred && *obstacle != Obstacle::Compaction)
            .map(|obstacle| format!("Sends after this turn. {}", obstacle.text(&steer.provider)));
        body.child(
            row()
                .gap(px(8.))
                .pr(px(8.))
                .text_color(p.chat_faint())
                .child(
                    div()
                        .max_w_full()
                        .flex_shrink_0()
                        .truncate()
                        .child(settings_label(entry, steer.check)),
                )
                .children(note.map(|note| {
                    div()
                        .id(format!("queue-note-{uid}"))
                        .min_w_0()
                        .truncate()
                        .child(note.clone())
                        .tooltip(move |w, cx| {
                            bytebite_code_native::tooltip::Tooltip::new(note.clone()).build(w, cx)
                        })
                })),
        )
    }

    fn card_actions(
        &self,
        session: &SessionSummary,
        entry: &QueuedMessage,
        target: Option<&str>,
        no_steer: Option<String>,
        control: &Controls,
        cx: &ViewCx,
    ) -> Div {
        let p = control.p;
        let steered = steering(session, entry);
        let editing = self
            .conversation
            .queue
            .edit
            .as_ref()
            .is_some_and(|edit| edit.original.id == entry.id);
        let mut actions = row().flex_shrink_0().gap(px(2.));
        if editing {
            let waits = self.conversation.queue.waits().map(str::to_owned);
            actions = actions
                .child(
                    caption("Editing in the composer", p)
                        .px(px(4.))
                        .text_color(p.foreground),
                )
                .child(
                    control
                        .button(
                            &format!("stop-edit-{}", entry.id),
                            "Cancel",
                            Look::Words,
                            waits,
                            cx,
                            |this, _, cx| this.cancel_queue_edit(cx),
                        )
                        .aria_label("Cancel editing the queued message"),
                );
        } else if entry.delivery_turn_id.is_some() {
            actions = actions.child(caption("Sending…", p).px(px(4.)));
        } else {
            let settling = steered.then(|| "Wait for this message to finish steering.".to_owned());
            let reason = settling.clone().or(no_steer);
            if target.is_some() || reason.is_some() {
                let (session, message) = (
                    (session.id.clone(), session.provider_instance.clone()),
                    entry.id.clone(),
                );
                let turn = target.unwrap_or_default().to_owned();
                let steer = control.command(
                    &format!("steer-{}", entry.id),
                    "Steer",
                    Look::Text("arrow-curved-right"),
                    reason,
                    cx,
                    move || Command::SteerQueuedMessage {
                        command_id: id(),
                        session_id: session.0.clone(),
                        message_id: message.clone(),
                        expected_turn_id: turn.clone(),
                        expected_provider_instance: session.1.clone(),
                    },
                );
                #[cfg(feature = "driver")]
                let steer = steer.relative().child(acceptance::control_target(
                    self.key,
                    acceptance::Control::SteerQueued,
                ));
                actions = actions.child(steer);
            }
            if waiting(entry) && !steered && self.editor.loaded() {
                let message = entry.id.clone();
                let edit = control.button(
                    &format!("edit-queue-{}", entry.id),
                    "Edit in the composer",
                    Look::Icon("pencil"),
                    control.blocked.map(str::to_owned),
                    cx,
                    move |this, w, cx| this.start_queue_edit(&message, w, cx),
                );
                #[cfg(feature = "driver")]
                let edit = edit.relative().child(acceptance::control_target(
                    self.key,
                    acceptance::Control::EditQueued,
                ));
                actions = actions.child(edit);
            }
            let (session, message) = (session.id.clone(), entry.id.clone());
            let remove = control.command(
                &format!("remove-{}", entry.id),
                "Delete queued message",
                Look::Icon("trash"),
                settling,
                cx,
                move || Command::RemoveQueuedMessage {
                    command_id: id(),
                    session_id: session.clone(),
                    message_id: message.clone(),
                },
            );
            #[cfg(feature = "driver")]
            let remove = remove.relative().child(acceptance::control_target(
                self.key,
                acceptance::Control::RemoveQueued,
            ));
            actions = actions.child(remove);
        }
        actions
    }

    fn queued_file(
        &self,
        session: &str,
        message: &QueuedMessage,
        file: &MessageAttachment,
        p: Palette,
        cx: &ViewCx,
    ) -> Stateful<Div> {
        let open = (session.to_owned(), message.id.clone(), file.clone());
        let name = file.name.clone();
        let tile = action(
            format!("queued-file-{}-{}-{}", self.key, message.id, file.id),
            format!("Inspect {name}"),
            p,
            cx,
            move |_, _, cx| {
                let (session, message, file) = open.clone();
                cx.emit(Event::Attachment(session, message, file));
            },
        )
        .max_w_full()
        .rounded(px(4.))
        .tooltip(move |w, cx| {
            bytebite_code_native::tooltip::Tooltip::new(name.clone()).build(w, cx)
        });
        if file.kind == MessageAttachmentKind::Image {
            return tile
                .h(px(32.))
                .focus_visible(move |style| style.shadow(p.focus_halo()))
                .child(self.queued_tile(session, &message.id, file, p, cx));
        }
        tile.h(px(20.))
            .max_w(px(192.))
            .px(px(6.))
            .gap(px(4.))
            .bg(p.hover)
            .child(mark("file-document", 14., p.muted))
            .child(caption(file.name.clone(), p).min_w_0().truncate())
    }

    /// The message under edit still waits in the queue as it was read.
    fn edit_current(&self, edit: &Edit, cx: &App) -> bool {
        self.summary(cx).is_some_and(|s| {
            s.id == edit.session
                && s.archive.is_none()
                && s.queue.entries.contains(&edit.original)
                && !steering(s, &edit.original)
        })
    }

    /// A save cannot reach the queue, and nothing in the composer changes that.
    fn edit_cut_off(&self, cx: &App) -> Option<&'static str> {
        let model = self.services.model.read(cx);
        if !self.services.submissions.read(cx).online {
            Some("Reconnect to save the queued message.")
        } else if model.storage_unavailable() {
            Some("The queued message can't be saved while storage is unavailable.")
        } else if self.opening.is_some() || self.history.is_none() {
            Some("Wait for the session to finish opening.")
        } else {
            None
        }
    }

    /// Why the edit cannot be saved right now.
    fn edit_block(&self, edit: &Edit, cx: &App) -> Option<&'static str> {
        self.conversation
            .queue
            .waits()
            .or_else(|| self.edit_cut_off(cx))
            .or_else(|| {
                let empty = edit.text(cx).trim().is_empty()
                    && edit.attachments.is_empty()
                    && edit.skills.is_empty();
                empty.then_some("Keep some text, a Skill or an attachment in the queued message.")
            })
    }

    /// The draft is offered where a changed edit has no other way to last.
    fn keeps_edit(&self, edit: &Edit, cx: &App) -> bool {
        edit.save != EditSave::Editing
            || !self.edit_current(edit, cx)
            || (edit.changed(cx) && self.edit_cut_off(cx).is_some())
    }

    pub(in crate::desktop) fn edit_hint(&self, cx: &App) -> Option<&'static str> {
        let edit = self.conversation.queue.edit.as_ref()?;
        if edit.source.trim().is_empty() && edit.attachments.is_empty() && edit.skills.is_empty() {
            return None;
        }
        Some(self.edit_block(edit, cx).unwrap_or("Enter to save"))
    }

    pub(in crate::desktop) fn suggestion_text(&self, cx: &App) -> Option<&str> {
        let tray = &self.conversation.queue;
        if let Some(edit) = &tray.edit {
            return (!matches!(tray.pending, Some(Command::EditQueuedMessage { .. })))
                .then_some(&edit.source);
        }
        (!self.composer_read_only(cx)).then_some(&self.draft.text)
    }

    pub(in crate::desktop) fn complete_text(
        &mut self,
        text: &str,
        skill: Option<&SkillSelection>,
        cx: &mut ViewCx,
    ) {
        let (source, skills) = match &mut self.conversation.queue.edit {
            Some(edit) => (&mut edit.source, &mut edit.skills),
            None => (&mut self.draft.text, &mut self.draft.skills),
        };
        text.clone_into(source);
        if let Some(skill) = skill {
            skills.retain(|s| s.name != skill.name);
            skills.push(skill.clone());
        }
        if !self.editing_queue() {
            self.persist(cx);
        }
        App::notify(cx, self.foot.entity_id());
    }

    /// The field that takes the keys: the edit, or else the Session's draft.
    pub(in crate::desktop) fn writing_field(&self) -> &Entity<TextareaState> {
        let edit = self.conversation.queue.edit.as_ref();
        edit.map_or(&self.input, |edit| &edit.input)
    }

    /// What the composer holds while it edits a queued message.
    pub(in crate::desktop) fn queue_edit_fields(&self, cx: &ViewCx) -> Option<Div> {
        let key = self.key;
        let p = Palette::current(cx);
        let edit = self.conversation.queue.edit.as_ref()?;
        let busy = matches!(
            self.conversation.queue.pending,
            Some(Command::EditQueuedMessage { .. })
        );
        let current = self.edit_current(edit, cx);
        let savable = current && edit.save == EditSave::Editing;
        let control = Controls {
            key,
            p,
            blocked: None,
            observed: None,
        };
        let mut header = row()
            .gap(px(8.))
            .pl(px(8.))
            .mt(px(4.))
            .h(px(24.))
            .child(mark("pencil", 14., p.chat_faint()))
            .child(
                caption(
                    if busy {
                        SAVING
                    } else {
                        "Editing a queued message"
                    },
                    p,
                )
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(p.foreground),
            );
        let waits = self.conversation.queue.waits().map(str::to_owned);
        if !busy && self.keeps_edit(edit, cx) {
            header = header.child(control.button(
                "keep-edit",
                "Keep in draft",
                Look::Words,
                waits.clone(),
                cx,
                |this, w, cx| {
                    this.keep_queue_edit(false, w, cx);
                    cx.emit(Event::FocusInput);
                },
            ));
        }
        header = header.child(
            control
                .button(
                    "cancel-edit",
                    "Cancel",
                    Look::Words,
                    waits,
                    cx,
                    |this, _, cx| this.cancel_queue_edit(cx),
                )
                .aria_label("Cancel editing the queued message"),
        );
        // A working Turn keeps Stop in the send slot, so the pointer saves here.
        if savable && self.active_turn().is_some() {
            header = header.child(
                control
                    .button(
                        "save-edit",
                        "Save",
                        Look::Words,
                        self.edit_block(edit, cx).map(str::to_owned),
                        cx,
                        |this, w, cx| this.save_from_pointer(w, cx),
                    )
                    .border_1()
                    .border_color(p.border),
            );
        }
        let warning = if busy {
            None
        } else if savable {
            self.edit_cut_off(cx).filter(|_| edit.changed(cx))
        } else if edit.save == EditSave::Unconfirmed {
            Some("Save unconfirmed. Check the queue before using this text again.")
        } else {
            Some("This queued message changed. Keep the edit in your draft or cancel.")
        };
        Some(
            column()
                .w_full()
                .child(header)
                .children(warning.map(|text| caption(text, p).px(px(8.)).text_color(p.warning)))
                .children(self.edit_chips(edit, &control, p, cx))
                .child(self.edit_field(edit, busy, p, cx)),
        )
    }

    fn edit_field(&self, edit: &Edit, busy: bool, p: Palette, cx: &ViewCx) -> Div {
        let weak = cx.weak_entity();
        use gpui_component::input::{Enter, IndentInline, MoveDown, MoveUp};
        composer::field_frame(p)
            .capture_action(cx.listener(|this, _: &MoveUp, w, cx| {
                this.suggestion_key("up", w, cx);
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, w, cx| {
                this.suggestion_key("down", w, cx);
            }))
            .capture_action(cx.listener(|this, _: &IndentInline, w, cx| {
                this.suggestion_key("tab", w, cx);
            }))
            .capture_action(cx.listener(|this, event: &Enter, w, cx| {
                if !event.shift {
                    this.suggestion_key("enter", w, cx);
                }
            }))
            .on_action(|_: &gpui_component::input::Enter, _, cx| cx.stop_propagation())
            .map(|field| {
                #[cfg(feature = "driver")]
                let field = field.relative().child(acceptance::control_target(
                    self.key,
                    acceptance::Control::QueueEditor,
                ));
                field
            })
            .child(
                composer::field_text(&edit.input, p, cx)
                    .aria_label("Edit queued message")
                    .on_paste(move |item, _, cx| {
                        let mut entries = item.entries().iter();
                        if entries.all(|entry| matches!(entry, ClipboardEntry::String(_))) {
                            return false;
                        }
                        weak.update(cx, |this, cx| this.refuse_edit_files(cx))
                            .is_ok()
                    })
                    .readonly(busy),
            )
    }

    /// The edit's files, Skills and Session references, each once.
    fn edit_chips(
        &self,
        edit: &Edit,
        control: &Controls,
        p: Palette,
        cx: &ViewCx,
    ) -> Option<Stateful<Div>> {
        let key = self.key;
        let waits = self.conversation.queue.waits().map(str::to_owned);
        let chip = |content: AnyElement, label: String, id: String, drop: Dropped| {
            row()
                .flex_shrink_0()
                .max_w_full()
                .rounded(px(6.))
                .bg(p.code)
                .child(content)
                .child(
                    control
                        .button(&id, label, Look::Icon("x"), waits.clone(), cx, {
                            move |this, w, cx| this.drop_from_edit(&drop, w, cx)
                        })
                        .size(px(20.)),
                )
        };
        let mut chips = Vec::new();
        for file in edit.original.attachments.iter().flatten() {
            if edit.attachments.contains(&file.id) {
                let tile = self.editing_tile(
                    &edit.session,
                    &edit.original.id,
                    file,
                    chips.len() + 1,
                    p,
                    cx,
                );
                let open = (edit.session.clone(), edit.original.id.clone(), file.clone());
                let dropped = Dropped::File(file.id.clone());
                chips.push(self.composer_tile(
                    &file.id,
                    file.name.clone(),
                    tile,
                    p,
                    cx,
                    move |_, _, cx| {
                        let (session, message, file) = open.clone();
                        cx.emit(Event::Attachment(session, message, file));
                    },
                    move |this, w, cx| this.drop_from_edit(&dropped, w, cx),
                ));
            }
        }
        for (index, skill) in edit.skills.iter().enumerate() {
            chips.push(chip(
                pill(format!("/{}", skill.name), p).into_any_element(),
                "Remove Skill".into(),
                format!("edit-skill-{index}"),
                Dropped::Skill(skill.clone()),
            ));
        }
        let (_, refs) = crate::commands::split_session_references(&edit.source);
        for (index, id) in refs.into_iter().enumerate() {
            let title = self
                .services
                .model
                .read(cx)
                .session(id)
                .map_or("Unavailable session", |s| s.title.as_str());
            chips.push(chip(
                QueueReference {
                    tab: cx.weak_entity(),
                    name: format!("edit-link-{key}-{index}"),
                    id: id.to_owned(),
                    palette: p,
                }
                .into_any_element(),
                format!("Remove session reference {title}"),
                format!("edit-reference-{index}"),
                Dropped::Reference(index, id.to_owned()),
            ));
        }
        (!chips.is_empty()).then(|| {
            row()
                .id(format!("edit-chips-{key}"))
                .max_h(px(184.))
                .overflow_y_scroll()
                .flex_wrap()
                .gap(px(8.))
                .px(px(8.))
                .pt(px(8.))
                .pb(px(4.))
                .children(chips)
        })
    }

    pub(in crate::desktop) fn refuse_edit_files(&self, cx: &mut ViewCx) {
        if self.editing_queue() {
            let text = "Attachments cannot be added while editing a queued message.";
            self.services.notices.show(text.into(), cx);
            cx.emit(Event::QueueChanged);
        }
    }

    fn drop_from_edit(&mut self, dropped: &Dropped, window: &mut Window, cx: &mut ViewCx) {
        let tray = &mut self.conversation.queue;
        if tray.pending.is_some() {
            return;
        }
        let Some(edit) = &mut tray.edit else {
            return;
        };
        match dropped {
            Dropped::File(id) => edit.attachments.retain(|file| file != id),
            Dropped::Skill(skill) => edit.skills.retain(|kept| kept != skill),
            Dropped::Reference(index, id) => {
                // The body belongs to the field. Only the references are read here.
                if let Some(next) = navigation::without_reference(&edit.source, *index, id) {
                    let body = edit.input.read(cx).value().to_string();
                    edit.source = navigation::edited_text(&next, body);
                }
            }
        }
        edit.input
            .clone()
            .update(cx, |input, cx| input.focus(window, cx));
        self.changed(cx);
    }

    /// The pointer took the focus to its button. The edit goes on in its field.
    fn save_from_pointer(&mut self, window: &mut Window, cx: &mut ViewCx) {
        self.writing_field()
            .clone()
            .update(cx, |input, cx| input.focus(window, cx));
        self.save_queue_edit(cx);
    }

    /// Without a Turn to stop, the send slot saves the edit.
    pub(in crate::desktop) fn save_edit_button(&self, cx: &ViewCx) -> Option<Stateful<Div>> {
        let edit = self.conversation.queue.edit.as_ref()?;
        let p = Palette::current(cx);
        let ready = self.edit_current(edit, cx)
            && edit.save == EditSave::Editing
            && self.edit_block(edit, cx).is_none();
        Some(
            composer::slot_button(
                format!("save-slot-{}", self.key),
                "Save",
                if ready {
                    composer::Slot::Ready("check-lg")
                } else {
                    composer::Slot::Held("check-lg")
                },
                p,
                cx,
                move |this, w, cx| {
                    if ready {
                        this.save_from_pointer(w, cx);
                    }
                },
            )
            .tooltip(|w, cx| bytebite_code_native::tooltip::Tooltip::new("Save").build(w, cx)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BackgroundTask, Draft, Obstacle, ProviderCapabilities, Resume, SessionSummary,
        TurnOverview, hold_reason, left_queue, merge_edit,
    };
    use serde_json::json;

    #[test]
    fn a_waiting_message_names_what_keeps_it_from_steering() {
        let mut row: SessionSummary = serde_json::from_value(json!({
            "id":"s", "title":"Work", "workspace":"/workspace", "provider":"claude",
            "providerInstance":"local", "createdAtMs":1, "lastActivityAtMs":10,
            "latestTurnStatus":"working", "pendingRequests":0,
            "latestModelSelection":{"provider":"claude","model":"model"},
            "queue":{"paused":false, "entries":[{
                "id":"m", "text":"look", "runtimeMode":"default",
                "modelSelection":{"provider":"claude","model":"model"},
                "attachments":[{"id":"f","name":"notes.txt","mimeType":"text/plain",
                    "sizeBytes":4,"kind":"text"}]
            }]}
        }))
        .unwrap();
        let text = json!({
            "preview":"x","complete":true,"byteLength":"1","textRef":{"id":"t","revision":"1"}
        });
        let mut turn: TurnOverview = serde_json::from_value(json!({
            "id":"turn","sessionId":"s","position":1,"origin":"user","status":"working",
            "startedAtMs":1,"modelProvider":text,"modelId":text,"runtimeMode":text,
            "itemCount":1,"requestCount":0,"noticeCount":0,"planCount":0,
            "hasUnfinishedContent":true,"hasUnfinishedMessageContent":true
        }))
        .unwrap();
        let mut caps: ProviderCapabilities = serde_json::from_value(json!({
            "continuation":true,"interrupt":true,"approvals":true,"steering":true,
            "questions":true,"rollback":true,"fork":true,"attachments":true,
            "imageSteering":true
        }))
        .unwrap();
        let of = |row: &SessionSummary, turn: &TurnOverview, caps: &ProviderCapabilities| {
            Obstacle::of(row, turn, Some(caps), &row.queue.entries[0])
        };
        assert_eq!(of(&row, &turn, &caps), Obstacle::Attachments);
        row.queue.entries[0].attachments = None;
        assert_eq!(of(&row, &turn, &caps), Obstacle::Turn);
        assert!(!Obstacle::Turn.lasting());
        turn.work_modes = Some(
            serde_json::from_value(json!({"runtimeMode":"default","interactionMode":"plan"}))
                .unwrap(),
        );
        assert_eq!(of(&row, &turn, &caps), Obstacle::Plan);
        caps.steering = false;
        let provider = of(&row, &turn, &caps);
        assert!(provider.lasting());
        assert_eq!(
            provider.text(&row.provider),
            "Claude Code can't steer a turn in progress."
        );
    }

    #[test]
    fn a_held_queue_names_the_work_it_waits_for() {
        let task = |id: &str, kind: &str, running: bool| -> BackgroundTask {
            let state = if running {
                json!({"kind":"running"})
            } else {
                json!({"kind":"ended","reason":"exited","exitCode":0,"atMs":2,"afterTurn":null})
            };
            serde_json::from_value(json!({
                "id":id,"turnId":null,"itemId":null,"label":id,"kind":kind,"startedAtMs":1,
                "state":state,"outputRevision":"1","outputWhileRunning":false
            }))
            .unwrap()
        };
        let mut tasks = vec![
            task("build", "command", true),
            task("old", "command", false),
        ];
        assert_eq!(
            hold_reason(&tasks),
            "\"build\" is still running. This sends when it ends."
        );
        tasks.push(task("review", "agent", true));
        assert_eq!(
            hold_reason(&tasks),
            "1 background task and 1 subagent are still running. This sends when they end."
        );
        assert_eq!(
            hold_reason(&[]),
            "Background tasks are still running. This sends when they end."
        );
    }

    #[test]
    fn a_queue_that_pauses_again_says_resume_was_tried() {
        let mut row: SessionSummary = serde_json::from_value(json!({
            "id":"s", "title":"Work", "workspace":"/workspace", "provider":"local",
            "providerInstance":"local", "createdAtMs":1, "lastActivityAtMs":10,
            "latestTurnStatus":"interrupted", "pendingRequests":0,
            "latestModelSelection":{"provider":"local","model":"model"},
            "queue":{"paused":true, "pauseReason":"Stopped by the user", "entries":[{
                "id":"m", "text":"next", "runtimeMode":"default",
                "modelSelection":{"provider":"local","model":"model"}
            }]}
        }))
        .unwrap();
        let now = std::time::Instant::now();
        let sent = Resume::Sent { ran: None };
        // Another change to the Session does not end the wait.
        assert_eq!(sent.clone().follow(&row, now), Some(sent));
        let ran = Resume::Sent { ran: Some(now) };
        row.queue.pause_reason = Some("The folder is missing".into());
        let again = ran.clone().follow(&row, now).unwrap();
        assert_eq!(
            again,
            Resume::PausedAgain(Some("The folder is missing".into()))
        );
        assert_eq!(again.clone().follow(&row, now), Some(again.clone()));
        // Background tasks held the queue in between. This pause is a new one.
        let later = now + std::time::Duration::from_secs(60);
        assert_eq!(ran.clone().follow(&row, later), None);
        row.queue.pause_reason = Some("Stopped by the user".into());
        assert_eq!(again.follow(&row, now), None);
        row.queue.paused = false;
        row.latest_turn_status = bytebite_code_contracts::TurnStatus::Working;
        assert_eq!(ran.follow(&row, now), None);
    }

    #[test]
    fn queue_edit_recovery_requires_the_same_known_queue() {
        let mut row: SessionSummary = serde_json::from_value(json!({
            "id":"s", "title":"Work", "workspace":"/workspace", "provider":"local",
            "providerInstance":"local", "createdAtMs":1, "lastActivityAtMs":10,
            "latestTurnStatus":"working", "pendingRequests":0,
            "latestModelSelection":{"provider":"local","model":"model"},
            "queue":{"paused":false, "entries":[{
                "id":"m", "text":"original", "runtimeMode":"default",
                "modelSelection":{"provider":"local","model":"model"}
            }]}
        }))
        .unwrap();
        assert!(!left_queue(None, "s", "m"));
        assert!(!left_queue(Some(&row), "s", "m"));
        row.queue.entries[0].delivery_turn_id = Some("turn".into());
        assert!(left_queue(Some(&row), "s", "m"));
        row.queue.entries.clear();
        assert!(!left_queue(Some(&row), "other", "m"));
        assert!(left_queue(Some(&row), "s", "m"));
        row.archive = Some(
            serde_json::from_value(json!({
                "archivedAtMs":20, "reason":"manual"
            }))
            .unwrap(),
        );
        assert!(!left_queue(Some(&row), "s", "m"));
    }

    #[test]
    fn queue_edit_recovery_keeps_live_draft_files_and_references() {
        let reference = r#"[[read_session session_id="context"]]"#;
        let mut draft = Draft {
            text: format!("old\n\n{reference}"),
            attachment_ids: vec!["draft-file".into()],
            ..Draft::default()
        };
        merge_edit(
            &mut draft,
            "unsaved".into(),
            &format!("edited\n\n{reference}"),
            vec![],
        );
        assert_eq!(draft.text, format!("unsaved\n\nedited\n\n{reference}"));
        assert_eq!(draft.attachment_ids, ["draft-file"]);
    }
}

#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod window {
    use super::super::super::test_window::{Shown, on_a_window};
    use crate::commands::with_session_reference;
    use crate::desktop::Conversation;
    use bytebite_code_contracts::{Command, EngineEvent, TurnStatus};
    use gpui::{App, Focusable as _, Keystroke, Window};
    use serde_json::{Value, json};

    fn summary(status: &str, queue: Value) -> Value {
        json!({"kind":"sessionChanged","session":{
            "id":"one","title":"One","workspace":"/test","provider":"codex",
            "providerInstance":"codex","createdAtMs":1,"lastActivityAtMs":2,
            "latestTurnStatus":status,"pendingRequests":0,
            "latestModelSelection":{"provider":"codex","model":"test"},
            "queue":queue
        }})
    }

    fn queue(shown: &mut Shown, entries: Value) {
        shown.event(summary(
            "working",
            json!({"paused":false,"entries":entries}),
        ));
    }

    /// Keys go through the window, to whatever field has the focus.
    fn keys(shown: &mut Shown, keys: &[&'static str]) {
        for key in keys {
            let key = Keystroke::parse(key).unwrap();
            // The typed handle would hold the root, which the keys go through.
            gpui::AnyWindowHandle::from(shown.window)
                .update(&mut shown.cx, |_, window, cx| {
                    window.dispatch_keystroke(key, cx);
                })
                .unwrap();
            shown.cx.run_until_parked();
        }
        shown.settle();
    }

    /// Whether the last Enter got as far as a send, which this store refuses.
    fn tried_to_send(shown: &mut Shown) -> bool {
        shown.read(|this, cx| {
            let tab = this.tabs[&this.state(cx).active].read(cx);
            tab.sending.is_some() || tab.fault.is_some()
        })
    }

    fn message(id: &str, text: &str) -> Value {
        json!({
            "id":id,"text":text,"runtimeMode":"default",
            "modelSelection":{"provider":"codex","model":"test"}
        })
    }

    fn with_tab(
        shown: &mut Shown,
        act: impl FnOnce(&mut Conversation, &mut Window, &mut super::ViewCx),
    ) {
        shown.act(|this, window, cx| {
            let active = this.state(cx).active;
            this.tabs[&active].update(cx, |tab, cx| act(tab, window, cx));
        });
    }

    fn drafts(shown: &mut Shown) -> (String, String, String) {
        shown.read(|this, cx: &App| {
            let tab = this.tabs[&this.state(cx).active].read(cx);
            (
                tab.draft.text.clone(),
                tab.input.read(cx).value().to_string(),
                tab.writing_field().read(cx).value().to_string(),
            )
        })
    }

    fn write(shown: &mut Shown, text: &'static str) {
        with_tab(shown, |tab, window, cx| {
            tab.draft.text = text.into();
            tab.input.update(cx, |input, cx| {
                input.set_value(text, window, cx);
                input.focus(window, cx);
            });
        });
    }

    #[test]
    fn internal_deliveries_have_no_cards_and_preserve_resume() {
        on_a_window(
            "desktop::conversation::queue::window::internal_deliveries_have_no_cards_and_preserve_resume",
            |shown| {
                shown.work(4_000_000_000_000);
                let mut report = message("report", "Delegated task ended");
                report["delegatedTaskIds"] = json!(["task"]);
                report["possibleRepeat"] = json!(true);
                let mut question = message("question", "Internal notice");
                question["childRequestId"] = json!("request");
                let mut child = summary("working", json!({"entries":[],"paused":false}));
                child["session"]["id"] = json!("child");
                child["session"]["delegatedBy"] = json!({"taskId":"task","parentSessionId":"one"});
                shown.event(child);
                let mut progress = message("progress", "Halfway");
                progress["senderSessionId"] = json!("child");
                let internal = json!([report, question, progress]);
                queue(shown, internal.clone());
                with_tab(shown, |tab, _, cx| {
                    assert!(tab.queue_view(true, cx).is_none())
                });
                let mut mixed = internal.clone();
                let mut other = message("other", "An independent Session");
                other["senderSessionId"] = json!("other");
                mixed
                    .as_array_mut()
                    .unwrap()
                    .extend([message("own", "My follow-up"), other]);
                queue(shown, mixed);
                with_tab(shown, |tab, _, cx| {
                    let session = tab.summary(cx).unwrap();
                    let snapshot = &tab.services.model.read(cx).snapshot;
                    let ids = bytebite_code_native_client::delivery::tray_messages(
                        session,
                        Some(snapshot),
                    )
                    .map(|entry| &*entry.id)
                    .collect::<Vec<_>>();
                    assert_eq!(ids, ["own", "other"]);
                    assert!(tab.queue_view(true, cx).is_some());
                });
                shown.event(summary(
                    "completed",
                    json!({"paused":true,"entries":internal}),
                ));
                with_tab(shown, |tab, _, cx| {
                    assert!(tab.queue_view(true, cx).is_some())
                });
            },
        );
    }

    #[test]
    fn backspace_at_the_start_of_the_draft_takes_its_last_skill() {
        let name = "desktop::conversation::queue::window::backspace_at_the_start_of_the_draft_takes_its_last_skill";
        on_a_window(name, |shown| {
            shown.work(4_000_000_000_000);
            write(shown, "Fix it");
            with_tab(shown, |tab, _, _| {
                for name in ["review", "tests"] {
                    let skill = json!({
                        "providerInstance":"codex","workspace":"/test",
                        "name":name,"source":"project"
                    });
                    tab.draft
                        .skills
                        .push(serde_json::from_value(skill).unwrap());
                }
            });
            let held = |shown: &mut Shown| {
                shown.read(|this, cx| {
                    let tab = this.tabs[&this.state(cx).active].read(cx);
                    let skills = tab.draft.skills.iter().map(|skill| skill.name.clone());
                    (
                        skills.collect::<Vec<_>>().join(" "),
                        tab.input.read(cx).value().to_string(),
                    )
                })
            };
            keys(shown, &["end", "backspace"]);
            assert_eq!(held(shown), ("review tests".into(), "Fix i".into()));
            keys(shown, &["home", "backspace"]);
            assert_eq!(held(shown), ("review".into(), "Fix i".into()));
        });
    }

    #[test]
    fn tab_indents_the_draft_and_leaves_it_after_escape() {
        let name = "desktop::conversation::queue::window::tab_indents_the_draft_and_leaves_it_after_escape";
        on_a_window(name, |shown| {
            shown.work(4_000_000_000_000);
            write(shown, "one\ntwo");
            let focused = |shown: &mut Shown| {
                let mut focused = false;
                with_tab(shown, |tab, window, cx| {
                    focused = tab.input.focus_handle(cx).is_focused(window);
                });
                focused
            };
            keys(shown, &["cmd-down", "tab"]);
            assert_eq!(drafts(shown).0, "one\ntwo    ");
            keys(shown, &["cmd-a", "tab"]);
            assert_eq!(drafts(shown).0, "    one\n    two    ");
            assert!(focused(shown));
            keys(shown, &["escape", "tab"]);
            assert_eq!(drafts(shown).0, "    one\n    two    ");
            assert!(!focused(shown));
        });
    }

    #[test]
    fn an_enter_that_cannot_send_says_why_until_that_ends() {
        let name = "desktop::conversation::queue::window::an_enter_that_cannot_send_says_why_until_that_ends";
        on_a_window(name, |shown| {
            shown.work(4_000_000_000_000);
            write(shown, "Later");
            let connect = |shown: &mut Shown, online: bool| {
                shown.act(|this, _, cx| this.submissions.update(cx, |sub, _| sub.online = online));
            };
            let reason = |shown: &mut Shown| {
                shown.read(|this, cx| this.tabs[&this.state(cx).active].read(cx).shown_reason(cx))
            };
            connect(shown, false);
            assert_eq!(reason(shown), None);
            keys(shown, &["enter"]);
            assert_eq!(reason(shown).as_deref(), Some("Connecting to the engine…"));
            assert_eq!(drafts(shown).0, "Later");
            assert!(!tried_to_send(shown));
            connect(shown, true);
            assert_eq!(reason(shown), None);
            connect(shown, false);
            assert_eq!(reason(shown), None);
        });
    }

    #[test]
    fn undoing_a_queue_completion_preserves_the_draft_and_earlier_typing() {
        let name = "desktop::conversation::queue::window::undoing_a_queue_completion_preserves_the_draft_and_earlier_typing";
        on_a_window(name, |shown| {
            shown.work(4_000_000_000_000);
            queue(shown, json!([message("a", "Read @")]));
            write(shown, "Mine");
            with_tab(shown, |tab, w, cx| tab.start_queue_edit("a", w, cx));
            keys(shown, &["f"]);
            shown.act(|this, w, cx| {
                this.command_event(
                    &crate::commands::CommandsEvent::Replace {
                        expected: "Read @f".into(),
                        range: 5..7,
                        text: "Read [f](f) ".into(),
                        cursor_byte: 12,
                        skill: None,
                    },
                    w,
                    cx,
                );
            });
            assert_eq!(drafts(shown).2, "Read [f](f) ");
            keys(shown, &["cmd-z"]);
            assert_eq!(drafts(shown).2, "Read @f");
            keys(shown, &["cmd-z"]);
            assert_eq!(
                drafts(shown),
                ("Mine".into(), "Mine".into(), "Read @".into())
            );
        });
    }

    #[test]
    fn the_own_draft_returns_after_a_queued_message_took_the_composer() {
        let name = "desktop::conversation::queue::window::the_own_draft_returns_after_a_queued_message_took_the_composer";
        on_a_window(name, |shown| {
            shown.work(4_000_000_000_000);
            let (first, second) = (message("a", "First"), message("b", "Second"));
            queue(shown, json!([first, second]));
            with_tab(shown, |tab, window, cx| {
                tab.draft.text = "Mine".into();
                tab.input
                    .update(cx, |input, cx| input.set_value("Mine", window, cx));
                tab.start_queue_edit("a", window, cx);
            });
            let own = |field: &str| ("Mine".to_owned(), "Mine".to_owned(), field.to_owned());
            assert_eq!(drafts(shown), own("First"));
            // Coming back to the composer comes back to the edit.
            shown.act(|this, window, cx| {
                window.blur(cx);
                this.focus_editor(window, cx);
                let tab = this.tabs[&this.state(cx).active].read(cx);
                assert!(tab.writing_field().focus_handle(cx).is_focused(window));
                assert!(!tab.input.focus_handle(cx).is_focused(window));
            });
            // An untouched edit gives its place to another message.
            with_tab(shown, |tab, window, cx| {
                tab.start_queue_edit("b", window, cx)
            });
            assert_eq!(drafts(shown), own("Second"));
            with_tab(shown, |tab, window, cx| {
                tab.writing_field().clone().update(cx, |input, cx| {
                    input.set_value("Second, edited", window, cx)
                });
                tab.start_queue_edit("a", window, cx);
            });
            assert_eq!(drafts(shown), own("Second, edited"));
            with_tab(shown, |tab, _, cx| tab.cancel_queue_edit(cx));
            assert_eq!(drafts(shown), own("Mine"));
            // A message that starts during its edit leaves the words in the draft.
            with_tab(shown, |tab, window, cx| {
                tab.start_queue_edit("a", window, cx)
            });
            keys(shown, &["!", "?"]);
            assert_eq!(drafts(shown), own("First!?"));
            queue(shown, json!([message("b", "Second")]));
            let all = |text: &str| (text.to_owned(), text.to_owned(), text.to_owned());
            assert_eq!(drafts(shown), all("Mine\n\nFirst!?"));
            // The Enter that was to save the edit arrives late. It sends nothing.
            keys(shown, &["enter"]);
            assert!(!tried_to_send(shown));
            assert_eq!(drafts(shown), all("Mine\n\nFirst!?"));
            // Typing goes on where it was, and the next Enter is the draft's own.
            keys(shown, &["x"]);
            assert_eq!(drafts(shown), all("Mine\n\nFirst!?x"));
            keys(shown, &["enter"]);
            assert!(tried_to_send(shown));
        });
    }

    #[test]
    fn a_queued_steer_leaves_an_unfinished_command_in_the_draft() {
        let name = "desktop::conversation::queue::window::a_queued_steer_leaves_an_unfinished_command_in_the_draft";
        on_a_window(name, |shown| {
            shown.work(4_000_000_000_000);
            write(shown, "");
            keys(shown, &["/"]);
            assert!(shown.read(|this, cx| this.suggestions.read(cx).is_open()));
            with_tab(shown, |tab, window, cx| tab.after_queued_steer(window, cx));
            keys(shown, &["enter"]);
            assert!(!shown.read(|this, cx| this.suggestions.read(cx).is_open()));
            assert_eq!(drafts(shown).1, "/");
            assert!(!tried_to_send(shown));
        });
    }

    #[test]
    fn a_queued_steer_in_the_other_pane_returns_to_that_panes_draft() {
        let name = "desktop::conversation::queue::window::a_queued_steer_in_the_other_pane_returns_to_that_panes_draft";
        on_a_window(name, |shown| {
            shown.work(4_000_000_000_000);
            write(shown, "First");
            let first = shown.read(|this, cx| this.state(cx).active);
            shown.act(|this, window, cx| this.toggle_split(window, cx));
            shown.settle();
            assert_ne!(shown.read(|this, cx| this.state(cx).active), first);
            write(shown, "Other");
            // Keyboard activation has no preceding mouse down to select the pane.
            shown.act(|this, window, cx| {
                this.tabs[&first].update(cx, |tab, cx| tab.after_queued_steer(window, cx));
            });
            shown.settle();
            assert_eq!(shown.read(|this, cx| this.state(cx).active), first);
            keys(shown, &["enter", "cmd-down", "!"]);
            assert_eq!(drafts(shown).1, "First!");
            assert!(!tried_to_send(shown));
        });
    }

    #[test]
    fn the_enter_that_saved_an_edit_never_sends_the_own_draft() {
        let name = "desktop::conversation::queue::window::the_enter_that_saved_an_edit_never_sends_the_own_draft";
        on_a_window(name, |shown| {
            shown.work(4_000_000_000_000);
            queue(shown, json!([message("a", "First")]));
            with_tab(shown, |tab, window, cx| {
                tab.draft.text = "Mine".into();
                tab.input
                    .update(cx, |input, cx| input.set_value("Mine", window, cx));
                tab.start_queue_edit("a", window, cx);
            });
            keys(shown, &["!"]);
            // The store here knows no such message, so its answer is made here.
            with_tab(shown, |tab, window, cx| {
                tab.save_queue_edit(cx);
                let token = tab
                    .conversation
                    .queue
                    .pending
                    .as_ref()
                    .unwrap()
                    .id()
                    .to_owned();
                let receipt = serde_json::from_value(json!({
                    "commandId":token,"accepted":true,"sessionId":"one"
                }));
                tab.queue_receipt(&token, &Ok(receipt.unwrap()), window, cx);
            });
            let mine = || ("Mine".to_owned(), "Mine".to_owned(), "Mine".to_owned());
            assert_eq!(drafts(shown), mine());
            keys(shown, &["enter", "enter"]);
            assert!(!tried_to_send(shown));
            // The time is up, but the key never went up.
            with_tab(shown, |tab, _, _| {
                let stray = tab.conversation.queue.stray_enter.as_mut().unwrap();
                stray.since = stray.since.checked_sub(super::STRAY_ENTER).unwrap();
            });
            keys(shown, &["enter"]);
            assert!(!tried_to_send(shown));
            let up = gpui::KeyUpEvent {
                keystroke: Keystroke::parse("enter").unwrap(),
            };
            gpui::AnyWindowHandle::from(shown.window)
                .update(&mut shown.cx, |_, window, cx| {
                    window.dispatch_event(gpui::PlatformInput::KeyUp(up), cx);
                })
                .unwrap();
            assert_eq!(drafts(shown), mine());
            keys(shown, &["enter"]);
            assert!(tried_to_send(shown));
        });
    }

    #[test]
    fn a_changed_edit_can_be_kept_offline() {
        let name = "desktop::conversation::queue::window::a_changed_edit_can_be_kept_offline";
        on_a_window(name, |shown| {
            shown.work(4_000_000_000_000);
            queue(shown, json!([message("a", "First")]));
            with_tab(shown, |tab, window, cx| {
                tab.start_queue_edit("a", window, cx)
            });
            shown.act(|this, _, cx| {
                this.submissions.update(cx, |sub, _| sub.online = false);
                cx.notify();
            });
            with_tab(shown, |tab, _, cx| {
                // An untouched edit loses nothing, so only Cancel is offered.
                let edit = tab.conversation.queue.edit.as_ref().unwrap();
                assert!(!tab.keeps_edit(edit, cx));
            });
            // A reference that arrives in the text is held, and removed, once.
            with_tab(shown, |tab, window, cx| {
                let edit = tab.conversation.queue.edit.as_ref().unwrap();
                edit.input.clone().update(cx, |input, cx| {
                    let text = with_session_reference("First", "two").unwrap();
                    input.set_value(text, window, cx);
                    cx.emit(gpui_component::input::InputEvent::Change);
                });
            });
            with_tab(shown, |tab, window, cx| {
                let edit = tab.conversation.queue.edit.as_ref().unwrap();
                assert_eq!(edit.input.read(cx).value().as_ref(), "First");
                assert_eq!(
                    edit.text(cx),
                    with_session_reference("First", "two").unwrap()
                );
                tab.drop_from_edit(&super::Dropped::Reference(0, "two".into()), window, cx);
                let edit = tab.conversation.queue.edit.as_ref().unwrap();
                assert!(!edit.changed(cx));
            });
            keys(shown, &["!", "enter"]);
            with_tab(shown, |tab, window, cx| {
                let edit = tab.conversation.queue.edit.as_ref().unwrap();
                assert!(tab.conversation.queue.pending.is_none());
                assert!(tab.keeps_edit(edit, cx));
                assert!(!tab.can_leave_edits(cx));
                let notice = tab.services.notices.read(cx).text.clone().unwrap();
                assert!(notice.starts_with("Keep the queued edit in One in the draft or cancel"));
                tab.keep_queue_edit(false, window, cx);
                assert!(tab.can_leave_edits(cx));
            });
            assert_eq!(drafts(shown).0, "First!");
        });
    }

    #[test]
    fn removing_a_file_blocks_both_ways_to_send_the_stored_entry() {
        let name = "desktop::conversation::queue::window::removing_a_file_blocks_both_ways_to_send_the_stored_entry";
        on_a_window(name, |shown| {
            shown.work(4_000_000_000_000);
            let mut first = message("a", "First");
            first["attachments"] = json!([{"id":"f","name":"notes.txt","mimeType":"text/plain",
                "sizeBytes":4,"kind":"text"}]);
            for paused in [true, false] {
                shown.event(summary(
                    "interrupted",
                    json!({"paused":paused,"entries":[first]}),
                ));
                with_tab(shown, |tab, window, cx| {
                    let control = &mut tab.history.as_mut().unwrap().control;
                    control.latest_turn.as_mut().unwrap().status = TurnStatus::Interrupted;
                    control.waiting_for_background_tasks = Some(!paused);
                    if paused {
                        tab.start_queue_edit("a", window, cx);
                        tab.drop_from_edit(&super::Dropped::File("f".into()), window, cx);
                    }
                    let observed = tab
                        .services
                        .model
                        .read(cx)
                        .queue_target("one")
                        .unwrap()
                        .clone();
                    let command = if paused {
                        Command::ResumeQueue {
                            command_id: "resume".into(),
                            session_id: "one".into(),
                        }
                    } else {
                        Command::StopAllBackgroundTasks {
                            command_id: "stop".into(),
                            session_id: "one".into(),
                        }
                    };
                    tab.queue_command(command, &observed, cx);
                    assert!(tab.conversation.queue.pending.is_none());
                    assert!(
                        tab.conversation
                            .queue
                            .edit
                            .as_ref()
                            .unwrap()
                            .attachments
                            .is_empty()
                    );
                });
            }
        });
    }

    #[test]
    fn resume_preserves_changes_to_the_first_queued_message() {
        let name = "desktop::conversation::queue::window::resume_preserves_changes_to_the_first_queued_message";
        on_a_window(name, |shown| {
            shown.work(4_000_000_000_000);
            let paused = json!({"paused":true,"pauseReason":"Stopped by the user","entries":[
                message("a", "First"), message("b", "Second")
            ]});
            shown.event(summary("interrupted", paused.clone()));
            with_tab(shown, |tab, window, cx| {
                let history = tab.history.as_mut().unwrap();
                history.control.latest_turn.as_mut().unwrap().status = TurnStatus::Interrupted;
                assert!(tab.active_turn().is_none());
                tab.start_queue_edit("b", window, cx);
            });
            let resume = |tab: &mut Conversation, cx: &mut super::ViewCx| {
                let observed = tab.services.model.read(cx).queue_target("one").cloned();
                let command = Command::ResumeQueue {
                    command_id: "resume".into(),
                    session_id: "one".into(),
                };
                tab.queue_command(command, &observed.unwrap(), cx);
                tab.conversation.queue.pending.take().is_some()
            };
            // A later message keeps its edit while the first one starts.
            keys(shown, &["!"]);
            with_tab(shown, |tab, window, cx| {
                assert!(resume(tab, cx));
                tab.cancel_queue_edit(cx);
                tab.start_queue_edit("a", window, cx);
                assert!(resume(tab, cx));
            });
            keys(shown, &["!"]);
            with_tab(shown, |tab, _, cx| {
                assert!(!resume(tab, cx));
            });
            // One batch brings the run and the new pause.
            shown.act(|this, window, cx| {
                let active = this.state(cx).active;
                let tab = this.tabs[&active].read(cx);
                let read = tab.history.as_ref().unwrap().control.sequence;
                let at = this.model.read(cx).snapshot.sequence.max(read);
                let mut running = paused.clone();
                running["paused"] = json!(false);
                let events = [running, paused.clone()].into_iter().enumerate();
                let events = events.map(|(index, queue)| EngineEvent {
                    sequence: at + 1 + index as u32,
                    update: serde_json::from_value(summary("interrupted", queue)).unwrap(),
                });
                this.apply(events.collect(), window, cx);
            });
            with_tab(shown, |tab, _, _| {
                let again = Some("Stopped by the user".to_owned());
                let resume = tab.conversation.queue.resume.clone();
                assert_eq!(resume, Some(super::Resume::PausedAgain(again)));
            });
            queue(shown, json!([message("b", "Second")]));
            assert_eq!(drafts(shown).0, "First!");
        });
    }
}
