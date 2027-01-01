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
    fn fork_source<'a>(&self, key: TabId, cx: &'a App) -> Option<&'a SessionSummary> {
        self.tab(key, cx)?.marker_source(cx)
    }

    pub(super) fn open_reference(&mut self, session: &str, w: &mut Window, cx: &mut Cx) {
        if self.model.read(cx).session(session).is_some() {
            self.open(Some(session.to_owned()), false, w, cx);
        } else {
            self.read_branch(session.to_owned(), w, cx, |this, control, w, cx| {
                this.open_archived_relative(&control, w, cx);
            });
        }
    }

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
        if from_turn && let Some(op) = self.branches.pending(source, true) {
            let token = op.token().to_owned();
            self.tabs[&key].update(cx, |tab, _| {
                tab.conversation.forking = Some((token, point.to_owned()));
            });
        }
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

    /// The rows of Session details that lead to where a Session came from, or fork it.
    pub(super) fn branch_actions(&self, key: TabId, p: Palette, cx: &Cx) -> Vec<AnyElement> {
        let mut rows = Vec::new();
        let Some(source) = self.summary(key, cx) else {
            return rows;
        };
        let line = |control: Stateful<Div>, glyph: &'static str, name: &'static str| {
            let glyph = mark(glyph, 16., p.muted).into_any_element();
            details::filled(control, Some(glyph), name, None).into_any_element()
        };
        if let Some(parent) = &source.side_chat_parent_id {
            let parent = parent.clone();
            let label = "Main session";
            let control = action(
                format!("side-parent-{key}"),
                label,
                p,
                cx,
                move |this, w, cx| this.open(Some(parent.clone()), true, w, cx),
            );
            rows.push(line(control, "chat", label));
            return rows;
        }
        if let Some(fork) = &source.fork
            && self
                .model
                .read(cx)
                .session(&fork.source_id)
                .is_some_and(|s| relatives::child_of(s, source))
        {
            let parent = fork.source_id.clone();
            let label = "Source session";
            let control = action(
                format!("fork-parent-{key}"),
                label,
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
            );
            rows.push(line(control, "chat", label));
        }
        if let Some(op) = self.branches.pending(&source.id, true) {
            if op.sending() || op.destination().is_some() {
                let glyph = mark("branch-alt", 16., p.muted).into_any_element();
                let quiet = row().text_color(p.muted);
                rows.push(
                    details::filled(quiet, Some(glyph), "Opening fork…", None).into_any_element(),
                );
            } else {
                let token = op.token().to_owned();
                let label = "Check fork";
                let control = action(
                    format!("retry-fork-{key}"),
                    label,
                    p,
                    cx,
                    move |this, _, cx| this.check_launch(key, &token, cx),
                );
                rows.push(line(control, "branch-alt", label));
            }
        } else if let Some(point) = self.tabs[&key].read(cx).fork_point(None, cx) {
            let source = source.id.clone();
            let label = "Fork session";
            let control = action(
                format!("fork-session-{key}"),
                label,
                p,
                cx,
                move |this, _, cx| this.create_fork(key, &source, &point, false, cx),
            );
            rows.push(line(control, "branch-alt", label));
        }
        rows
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
    fn marker_source<'a>(&'a self, cx: &'a App) -> Option<&'a SessionSummary> {
        if let Some(entry) = &self.archive {
            let control = &self.history.as_ref()?.control;
            return (control.epoch == self.services.model.read(cx).snapshot.epoch
                && control.summary.id == entry.details.session_id
                && control.summary.archive.is_some())
            .then_some(&control.summary);
        }
        self.summary(cx)
    }

    pub(super) fn fork_lines(&self, turn: &TurnOverview, p: Palette, cx: &ViewCx) -> Vec<Div> {
        let Some(source) = self
            .marker_source(cx)
            .filter(|s| s.id == turn.session_id && s.side_chat_parent_id.is_none())
        else {
            return vec![];
        };
        source
            .fork_markers
            .iter()
            .flatten()
            .filter(|m| m.after_position == turn.position)
            .map(|marker| self.fork_marker(source, marker, p, cx))
            .collect()
    }

    pub(super) fn reply_fork(
        &self,
        turn: &TurnOverview,
        revealed: bool,
        p: Palette,
        cx: &ViewCx,
    ) -> Option<Stateful<Div>> {
        let point = self.fork_point(Some(turn), cx)?;
        let busy = self.controls.fork_pending.as_ref().is_some_and(|pending| {
            self.conversation
                .forking
                .as_ref()
                .is_some_and(|(token, id)| token == pending && id == &point)
        });
        if self.controls.fork_pending.is_some() && !busy {
            return None;
        }
        let source = turn.session_id.clone();
        let label = if busy {
            "Creating fork…"
        } else {
            "Fork from this response"
        };
        let icon = if busy { "clock" } else { "branch-alt" };
        Some(
            action(
                format!("fork-turn-{}-{point}", self.key),
                label,
                p,
                cx,
                move |_, _, cx| {
                    if !busy {
                        cx.emit(conversation::Event::Fork(source.clone(), point.clone()));
                    }
                },
            )
            .size(px(24.))
            .justify_center()
            .when(busy, |b| b.cursor_default())
            .when(!busy && !revealed, |b| {
                b.opacity(0.).group_hover("reply", |s| s.opacity(1.))
            })
            .child(mark(icon, 14., p.chat_faint()))
            .tooltip(move |w, cx| bytebite_code_native::tooltip::Tooltip::new(label).build(w, cx)),
        )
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
