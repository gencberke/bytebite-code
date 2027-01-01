//! Local conversation branches. Forks retain an exact completed turn and
//! side chats get an independent draft, history and approval target.
use super::conversation::{ViewCx, notices};
use super::*;
use bytebite_code_contracts::SessionWorktreeState;
use bytebite_code_native::submissions::configuration::Configuration;
use bytebite_code_native_client::{
    branches::{Branches, Destination, Intent, Launch, STORAGE, UNCONFIRMED},
    connection::CommandOutcome,
};

pub(super) mod binding;
mod close;
mod control;
pub(super) use control::matches_control;
pub(super) mod fork;
pub(super) mod inherited;
mod relatives;
mod side;

const MISMATCH: &str = "The created session does not match its source.";
const UNVERIFIED: &str = "Could not verify the created session.";

pub(super) struct State {
    lookup: Option<(String, String)>,
    pub(super) deleted_forks: HashSet<(String, String)>,
    client: Option<Branches>,
    origins: HashMap<String, fork::Origin>,
    verifying: HashSet<String>,
    /// Problems already shown for a launch that is still open. Every sidebar
    /// change checks such a launch again, and a dismissed notice stays closed.
    reported: HashSet<(String, String)>,
    cards: side::Cards,
    closing: HashMap<String, close::Closing>,
}

impl State {
    pub(super) fn open(client: Result<Branches, String>) -> Self {
        Self {
            client: client.ok(),
            origins: HashMap::new(),
            verifying: HashSet::new(),
            reported: HashSet::new(),
            lookup: None,
            deleted_forks: HashSet::new(),
            cards: Default::default(),
            closing: HashMap::new(),
        }
    }

    pub(super) fn navigated(&mut self) {
        self.lookup = None;
        self.deleted_forks.clear();
        self.origins.clear();
    }

    fn launches(&self) -> &[Launch] {
        self.client.as_ref().map_or(&[], Branches::pending)
    }

    pub(super) fn pending(&self, parent: &str, fork: bool) -> Option<&Launch> {
        self.launches()
            .iter()
            .find(|op| op.fork() == fork && op.source() == parent)
    }

    fn client(&self) -> Result<&Branches, String> {
        self.client.as_ref().ok_or_else(|| STORAGE.into())
    }

    fn client_mut(&mut self) -> Result<&mut Branches, String> {
        self.client.as_mut().ok_or_else(|| STORAGE.into())
    }
}

fn authorize(parent: &str, configuration: &Configuration) -> Result<(), &'static str> {
    match configuration.blocked(Some(parent)) {
        Some(reason) => Err(reason),
        None => Ok(()),
    }
}

fn ready(row: &SessionSummary) -> bool {
    row.side_chat_parent_id.is_none()
        && row.archive.is_none()
        && row
            .worktree
            .as_ref()
            .is_none_or(|w| w.state == SessionWorktreeState::Ready)
}

impl Desktop {
    pub(super) fn selection_target(&self, session: Option<String>, cx: &App) -> Option<String> {
        let id = session?;
        self.model
            .read(cx)
            .session(&id)
            .and_then(|s| s.side_chat_parent_id.clone())
            .or(Some(id))
    }
}
impl Conversation {
    pub(super) fn fork_point(&self, turn: Option<&TurnOverview>, cx: &App) -> Option<String> {
        let source = self.summary(cx)?;
        if !ready(source)
            || source
                .provider_conversation_reference
                .as_deref()?
                .is_empty()
            || !self.check(cx)?.capabilities.fork
        {
            return None;
        }
        let history = self.history.as_ref()?;
        let latest = history.control.latest_turn.as_ref();
        if let Some(t) = turn {
            return (t.session_id == source.id
                && t.status == TurnStatus::Completed
                && (t.native_boundary.is_some()
                    || t.has_native_boundary == Some(true)
                    || latest.is_some_and(|l| l.id == t.id)))
            .then(|| t.id.clone());
        }
        if source.latest_turn_status == TurnStatus::Completed {
            latest
                .filter(|t| t.status == TurnStatus::Completed && t.session_id == source.id)
                .map(|t| t.id.clone())
        } else {
            source.earlier_fork_point.as_deref().map(str::to_owned)
        }
    }
}
impl Desktop {
    pub(super) fn create_fork(
        &mut self,
        key: TabId,
        source: &str,
        point: &str,
        from_turn: bool,
        cx: &mut Cx,
    ) {
        if self.state(cx).covered()
            || self.state(cx).active != key
            || self.summary(key, cx).is_none_or(|s| s.id != source)
            || self.branches.pending(source, true).is_some()
        {
            return;
        }
        let now = if from_turn {
            self.tabs[&key]
                .read(cx)
                .history
                .as_ref()
                .and_then(|h| h.turns.iter().find(|t| t.id == point))
                .and_then(|t| self.tabs[&key].read(cx).fork_point(Some(t), cx))
        } else {
            self.tabs[&key].read(cx).fork_point(None, cx)
        };
        if now.as_deref() != Some(point) {
            self.notices.show(
                "This response changed. Choose a completed response to fork.".into(),
                cx,
            );
            cx.notify();
            return;
        }
        self.launch(
            key,
            source,
            Intent::Fork {
                turn_id: point.into(),
            },
            cx,
        );
    }

    fn launch(&mut self, key: TabId, parent: &str, intent: Intent, cx: &mut Cx) {
        self.dispatch_launch(key, parent, Some(intent), cx);
    }

    fn check_launch(&mut self, key: TabId, token: &str, cx: &mut Cx) {
        if self.notices.read(cx).text.as_deref() == Some(UNCONFIRMED) {
            self.notices.clear(cx);
        }
        self.dispatch_launch(key, token, None, cx);
    }

    fn dispatch_launch(&mut self, key: TabId, id: &str, fresh: Option<Intent>, cx: &mut Cx) {
        if self.state(cx).active != key
            || self.state(cx).covered()
            || self.closing()
            || !self.submissions.read(cx).online
        {
            return;
        }
        let parent = if fresh.is_some() {
            id
        } else {
            let Some(op) = self.branches.launches().iter().find(|op| op.token() == id) else {
                return;
            };
            if op.sending() || op.destination().is_some() {
                return;
            }
            op.source()
        };
        // Read-only checks remain available when launch settings have
        // changed. Only a new menu fork can originate from another tab.
        if !matches!(&fresh, Some(Intent::Fork { .. }))
            && self.summary(key, cx).is_none_or(|s| s.id != parent)
        {
            return;
        }
        if fresh.is_some() {
            if self
                .model
                .read(cx)
                .session(parent)
                .is_none_or(|s| !ready(s))
            {
                return;
            }
            if let Err(reason) = authorize(parent, &self.submissions.read(cx).configuration) {
                self.notices.show(reason.into(), cx);
                cx.notify();
                return;
            }
            if self.tabs.values().map(|view| view.read(cx)).any(|tab| {
                tab.archive
                    .as_ref()
                    .is_some_and(|row| row.details.session_id == parent)
            }) {
                self.notices
                    .show("This session is archived. Restore it first.".into(), cx);
                cx.notify();
                return;
            }
        }
        let origin = self.branch_origin(cx);
        let result = self.branches.client_mut().and_then(|client| match fresh {
            Some(intent) => client.start(id.into(), intent),
            None => client.check(id).map(|()| id.to_owned()),
        });
        match result {
            Ok(token) => {
                self.branches.origins.remove(&token);
                if let Some(origin) = origin {
                    self.branches.origins.insert(token, origin);
                }
            }
            Err(error) => self.notices.show(error, cx),
        }
        cx.notify();
    }

    pub(super) fn branch_receipt(
        &mut self,
        token: &str,
        result: &Result<CommandReceipt, String>,
        outcome: Option<&CommandOutcome>,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(op) = self
            .branches
            .launches()
            .iter()
            .find(|op| op.token() == token)
        else {
            return self.shared_receipt(result, cx);
        };
        if !op.sending() {
            return;
        }
        let side = (!op.fork()).then(|| op.source().to_owned());
        // A retry after reopening may have no in-memory editor yet.
        // Restore the question before the client retires a verified refusal.
        let missing_editor = outcome.is_some_and(|o| {
            let receipt = o.receipt();
            receipt.command_id == token && !receipt.accepted
        }) && side.as_deref().is_some_and(|parent| {
            !self.branches.cards.has_draft(parent) && !self.new_side_editor(parent, window, cx)
        });
        let result = self
            .branches
            .client_mut()
            .and_then(|client| client.received(token, if missing_editor { None } else { outcome }));
        match result {
            Ok(()) => {
                if let Some(parent) = side {
                    self.branches
                        .cards
                        .accepted(&parent, outcome.map(|o| o.receipt()));
                }
            }
            Err(error) => {
                self.branches.origins.remove(token);
                self.notices.show(
                    if missing_editor {
                        STORAGE.into()
                    } else {
                        error
                    },
                    cx,
                );
            }
        }
        self.sync_branches(window, cx);
        cx.notify();
    }

    pub(super) fn sync_branches(&mut self, window: &mut Window, cx: &mut Cx) {
        self.sync_fork_reads(cx);
        self.sync_close(window, cx);
        // A Session event can arrive before a launch receipt. Keep its own
        // interrupt and requests available while the original Send is checked.
        let waiting = self
            .branches
            .launches()
            .iter()
            .filter(|op| {
                !op.fork()
                    && op.destination().is_none()
                    && self.side_row(op.source(), false, cx).is_some()
            })
            .map(|op| op.source().to_owned())
            .collect::<Vec<_>>();
        for parent in waiting {
            self.mount_sent_side(&parent, window, cx);
        }
        if !self.branches.reported.is_empty() {
            let open: HashSet<_> = self
                .branches
                .launches()
                .iter()
                .map(|op| op.token().to_owned())
                .collect();
            let reported = &mut self.branches.reported;
            reported.retain(|(token, _)| open.contains(token));
        }
        for index in (0..self.branches.launches().len()).rev() {
            let op = &self.branches.launches()[index];
            let Some(dest) = op.destination() else {
                continue;
            };
            let token = op.token().to_owned();
            // A removed destination has no projected row. Its durable
            // opening can still be verified against the surviving source.
            if self
                .model
                .read(cx)
                .session(dest)
                .is_some_and(|row| !op.matches(row))
            {
                self.report_launch(&token, MISMATCH.into(), cx);
                continue;
            }
            if self.branches.verifying.contains(&token) {
                continue;
            }
            let job = match self
                .branches
                .client()
                .and_then(|client| client.verify_destination(&token))
            {
                Ok(job) => job,
                Err(error) => {
                    self.report_launch(&token, error, cx);
                    continue;
                }
            };
            self.branches.verifying.insert(token.clone());
            cx.spawn_in(window, async move |this, cx| {
                let result = job.await;
                let _ = this.update_in(cx, |this, window, cx| {
                    this.branches.verifying.remove(&token);
                    match result {
                        Ok(Ok(checked))
                            if checked.epoch() == this.model.read(cx).snapshot.epoch =>
                        {
                            this.open_verified_branch(&token, checked, window, cx);
                            cx.notify();
                        }
                        // A later model update can retry verification. Never spin
                        // if the connection still reports an older epoch.
                        Ok(Ok(_)) | Err(_) => {
                            this.report_launch(&token, UNVERIFIED.into(), cx);
                        }
                        Ok(Err(error)) => this.report_launch(&token, error, cx),
                    }
                });
            })
            .detach();
        }
    }

    fn report_launch(&mut self, token: &str, message: String, cx: &mut Cx) {
        let problem = (token.to_owned(), message.clone());
        if self.branches.reported.insert(problem) {
            self.notices.show(message, cx);
        }
    }

    fn open_verified_branch(
        &mut self,
        token: &str,
        checked: Destination,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(op) = self
            .branches
            .launches()
            .iter()
            .find(|op| op.token() == token)
        else {
            return;
        };
        if !checked.available() {
            let result = self
                .branches
                .client_mut()
                .and_then(|client| client.reconcile(checked));
            self.branches.origins.remove(token);
            match result {
                Ok(_) => self.notices.show(
                    "The session was created but is no longer available.".into(),
                    cx,
                ),
                Err(error) => self.report_launch(token, error, cx),
            }
            return;
        }
        let Some(row) = op
            .destination()
            .and_then(|dest| self.model.read(cx).session(dest))
        else {
            return;
        };
        if !op.matches(row) {
            self.report_launch(token, MISMATCH.into(), cx);
            return;
        }
        let open = self
            .branches
            .origins
            .get(token)
            .is_some_and(|o| o.current(self, cx))
            && !self.state(cx).covered()
            && !self.closing()
            && self.state(cx).popover.is_none()
            && row.side_chat_expires_at_ms.is_none()
            && self
                .model
                .read(cx)
                .session(op.source())
                .is_some_and(|s| ready(s) && (!op.fork() || relatives::child_of(s, row)));
        let op = match self
            .branches
            .client_mut()
            .and_then(|client| client.reconcile(checked))
        {
            Ok(op) => op,
            Err(error) => {
                self.report_launch(token, error, cx);
                return;
            }
        };
        self.branches.origins.remove(token);
        if !op.fork() {
            self.mount_sent_side(op.source(), window, cx);
        } else if open {
            self.open(op.destination().map(str::to_owned), true, window, cx);
        } else {
            self.session_started(cx);
        }
    }

    pub(super) fn branch_actions(&self, key: TabId, p: Palette, cx: &Cx) -> Div {
        let mut buttons = row().gap(px(2.));
        let Some(source) = self.summary(key, cx) else {
            return buttons;
        };
        if let Some(parent) = &source.side_chat_parent_id {
            let parent = parent.clone();
            return buttons.child(button(
                format!("side-parent-{key}"),
                "Main session",
                p,
                cx,
                move |this, w, cx| this.open(Some(parent.clone()), true, w, cx),
            ));
        }
        if let Some(fork) = &source.fork
            && self
                .model
                .read(cx)
                .session(&fork.source_id)
                .is_some_and(|s| relatives::child_of(s, source))
        {
            let parent = fork.source_id.clone();
            buttons = buttons.child(button(
                format!("fork-parent-{key}"),
                "Source",
                p,
                cx,
                move |this, w, cx| {
                    if this.summary(key, cx).is_some_and(|child| {
                        this.model
                            .read(cx)
                            .session(&parent)
                            .is_some_and(|s| relatives::child_of(s, child))
                    }) {
                        this.open(Some(parent.clone()), true, w, cx);
                    }
                },
            ));
        }
        if let Some(op) = self.branches.pending(&source.id, true) {
            if op.sending() || op.destination().is_some() {
                buttons = buttons.child(caption("Opening fork…", p));
            } else {
                let token = op.token().to_owned();
                buttons = buttons.child(button(
                    format!("retry-fork-{key}"),
                    "Check fork",
                    p,
                    cx,
                    move |this, _, cx| this.check_launch(key, &token, cx),
                ));
            }
        } else if let Some(point) = self.tabs[&key].read(cx).fork_point(None, cx) {
            let source = source.id.clone();
            buttons = buttons.child(icon(
                format!("fork-session-{key}"),
                "Fork session",
                "branch-alt",
                p,
                cx,
                move |this, _, cx| this.create_fork(key, &source, &point, false, cx),
            ));
        }
        buttons
    }

    pub(super) fn side_undo_toast(&self, key: TabId, p: Palette, cx: &Cx) -> Option<Div> {
        let parent = &self.summary(key, cx)?.id;
        if self.state(cx).active != key || self.branches.closing.contains_key(parent) {
            return None;
        }
        let undo = if let Some(undo) = self.undo_side_draft(key, p, cx) {
            undo
        } else {
            let chat = self.side_row(parent, true, cx)?.id.clone();
            if !self.can_undo_side(parent, &chat, cx) {
                return None;
            }
            button(
                format!("undo-side-{key}"),
                "Undo (10s)",
                p,
                cx,
                move |this, w, cx| this.restore_side(key, &chat, w, cx),
            )
        };
        Some(
            panel(p)
                .absolute()
                .right(px(16.))
                .top(px(60.))
                .p(px(4.))
                .pl(px(12.))
                .child(row().gap(px(8.)).child("Side chat discarded").child(undo)),
        )
    }
}
impl Conversation {
    pub(super) fn turn_branches(&self, turn: &TurnOverview, p: Palette, cx: &ViewCx) -> Div {
        let key = self.key;
        let mut buttons = row().gap(px(4.)).flex_wrap();
        let Some(source) = self
            .summary(cx)
            .filter(|s| s.id == turn.session_id && s.side_chat_parent_id.is_none())
        else {
            return buttons;
        };
        if !self.controls.fork_pending
            && let Some(point) = self.fork_point(Some(turn), cx)
        {
            let source = source.id.clone();
            buttons = buttons.child(icon(
                format!("fork-turn-{key}-{point}"),
                "Fork from this response",
                "branch-alt",
                p,
                cx,
                move |_, _, cx| cx.emit(conversation::Event::Fork(source.clone(), point.clone())),
            ));
        }
        for marker in source
            .fork_markers
            .iter()
            .flatten()
            .filter(|m| m.after_position == turn.position)
        {
            buttons = buttons.child(self.fork_marker(source, marker, p, cx));
        }
        buttons
    }
}
#[cfg(test)]
mod permission_tests {
    use super::{Command, Configuration, authorize};

    #[test]
    fn pending_and_failed_permission_changes_block_only_their_parent() {
        let mut config = Configuration::default();
        assert!(authorize("parent", &config).is_ok());
        config
            .begin(&Command::ConfigureWorkModes {
                command_id: "change".into(),
                session_id: Some("parent".into()),
                expected_provider_instance: "scripted".into(),
                expected_draft_revision: None,
                modes: bytebite_code_contracts::WorkModes {
                    runtime_mode: "ask".into(),
                    interaction_mode: Default::default(),
                },
            })
            .unwrap();
        let blocked = |config: &Configuration| {
            assert!(authorize("parent", config).is_err());
            assert!(authorize("other", config).is_ok());
        };
        blocked(&config);
        config.rejected("change");
        blocked(&config);
    }
}
