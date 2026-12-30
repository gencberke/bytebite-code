//! Local conversation branches. Forks retain an exact completed turn and
//! side chats get an independent draft, history and approval target.
use super::choices::configuration::Configuration;
use super::*;
use bytebite_code_contracts::SessionWorktreeState;
use pending::{Journal, Launch, STORAGE};

mod binding;
mod close;
mod control;
pub(super) use control::matches_control;
mod fork;
mod inherited;
mod pending;
mod relatives;
mod side;

pub(super) struct State {
    waits: HashMap<TabId, binding::Wait>,
    inherited: HashMap<TabId, inherited::Reading>,
    lookup: Option<(String, String)>,
    deleted_forks: HashSet<(String, String)>,
    journal: Option<Journal>,
    launches: Vec<Launch>,
    cards: side::Cards,
    closing: HashMap<String, close::Closing>,
}

impl State {
    pub(super) fn open(dir: &std::path::Path) -> Self {
        let (journal, launches) = match Journal::open(dir) {
            Ok((journal, launches)) => (Some(journal), launches),
            Err(_) => (None, vec![]),
        };
        Self {
            journal,
            lookup: None,
            deleted_forks: HashSet::new(),
            waits: HashMap::new(),
            inherited: HashMap::new(),
            launches,
            cards: Default::default(),
            closing: HashMap::new(),
        }
    }

    pub(super) fn navigated(&mut self) {
        self.lookup = None;
        self.deleted_forks.clear();
        for op in &mut self.launches {
            op.origin = None;
        }
    }

    fn pending(&self, parent: &str, fork: bool) -> Option<&Launch> {
        self.launches
            .iter()
            .find(|op| op.fork() == fork && op.source() == parent)
    }

    // A queued or failed permission change must not send a branch with
    // older access. Check before reserving and again on every explicit retry.
    fn reserve(&self, command: Command, configuration: &Configuration) -> Result<Launch, String> {
        authorize(&command, configuration)?;
        self.journal()?.reserve(command)
    }

    fn journal(&self) -> Result<&Journal, String> {
        self.journal.as_ref().ok_or_else(|| STORAGE.into())
    }
}

fn authorize<'a>(
    command: &'a Command,
    configuration: &Configuration,
) -> Result<&'a Command, &'static str> {
    let parent = match command {
        Command::StartSideChat { session_id, .. } | Command::CreateFork { session_id, .. } => {
            session_id
        }
        _ => return Err("Unknown operation."),
    };
    match configuration.blocked(Some(parent)) {
        Some(reason) => Err(reason),
        None => Ok(command),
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
    pub(super) fn selection_target(&self, session: Option<String>) -> Option<String> {
        let id = session?;
        self.model
            .session(&id)
            .and_then(|s| s.side_chat_parent_id.clone())
            .or(Some(id))
    }

    pub(super) fn is_side(&self, key: TabId) -> bool {
        self.summary(key)
            .is_some_and(|s| s.side_chat_parent_id.is_some())
    }

    pub(super) fn fork_point(&self, key: TabId, turn: Option<&TurnOverview>) -> Option<String> {
        let source = self.summary(key)?;
        if !ready(source)
            || source
                .provider_conversation_reference
                .as_deref()?
                .is_empty()
            || !self.check(key)?.capabilities.fork
        {
            return None;
        }
        let history = self.tabs.get(&key)?.history.as_ref()?;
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

    pub(super) fn create_fork(
        &mut self,
        key: TabId,
        source: &str,
        point: &str,
        from_turn: bool,
        cx: &mut Cx,
    ) {
        if self.covered()
            || self.active != key
            || self.summary(key).is_none_or(|s| s.id != source)
            || self.branches.pending(source, true).is_some()
        {
            return;
        }
        let now = if from_turn {
            self.tabs[&key]
                .history
                .as_ref()
                .and_then(|h| h.turns.iter().find(|t| t.id == point))
                .and_then(|t| self.fork_point(key, Some(t)))
        } else {
            self.fork_point(key, None)
        };
        if now.as_deref() != Some(point) {
            self.notice =
                Some("This response changed. Choose a completed response to fork.".into());
            cx.notify();
            return;
        }
        self.launch(
            key,
            Command::CreateFork {
                command_id: id(),
                session_id: source.into(),
                turn_id: Some(point.into()),
            },
            cx,
        );
    }

    fn launch(&mut self, key: TabId, command: Command, cx: &mut Cx) {
        if !self.online || self.closing() || self.active != key || self.covered() {
            return;
        }
        match self.branches.reserve(command, &self.configuration) {
            Ok(op) => {
                let token = op.command.id().to_owned();
                self.branches.launches.push(op);
                self.dispatch_launch(key, &token, true, cx);
            }
            Err(error) => {
                self.notice = Some(error);
                cx.notify();
            }
        }
    }

    fn send_launch(&mut self, key: TabId, token: &str, cx: &mut Cx) {
        self.dispatch_launch(key, token, false, cx);
    }

    fn dispatch_launch(&mut self, key: TabId, token: &str, fresh: bool, cx: &mut Cx) {
        let Some(index) = self
            .branches
            .launches
            .iter()
            .position(|op| op.command.id() == token)
        else {
            return;
        };
        let op = &self.branches.launches[index];
        if self.active != key
            || self.covered()
            || op.sending
            || op.destination.is_some()
            || self.model.session(op.source()).is_none_or(|s| !ready(s))
            // Only a newly verified menu fork can originate from another tab.
            || (!(fresh && op.fork()) && self.summary(key).is_none_or(|s| s.id != op.source()))
        {
            return;
        }
        let command = match authorize(&op.command, &self.configuration) {
            Ok(command) => command.clone(),
            Err(message) => {
                self.notice = Some(message.into());
                cx.notify();
                return;
            }
        };
        let origin = self.branch_origin();
        let sending = self.send(command, cx);
        let op = &mut self.branches.launches[index];
        op.sending = sending;
        op.origin = if sending { origin } else { None };
        cx.notify();
    }

    pub(super) fn branch_receipt(
        &mut self,
        token: &str,
        result: &Result<CommandReceipt, String>,
        window: &mut Window,
        cx: &mut Cx,
    ) -> bool {
        if self.close_receipt(token, result, window, cx) {
            return true;
        }
        let Some(index) = self
            .branches
            .launches
            .iter()
            .position(|op| op.command.id() == token)
        else {
            return false;
        };
        if !self.branches.launches[index].sending {
            return true;
        }
        self.branches.launches[index].sending = false;
        let op = self.branches.launches[index].clone();
        let settled = (|| -> Result<(), String> {
            let receipt = result
                .as_ref()
                .map_err(|_| "Delivery is unknown. Retry the original operation to check it.")?;
            if receipt.command_id != token {
                return Err("Unexpected receipt. Retry the original operation.".into());
            }
            if !receipt.accepted {
                // A retry after reopening may have no in-memory editor yet.
                // Keep the refused question editable, but retire its durable copy.
                if !op.fork()
                    && !self.branches.cards.has_draft(op.source())
                    && !self.new_side_editor(op.source(), window, cx)
                {
                    return Err(STORAGE.into());
                }
                self.branches.journal()?.reject(&op)?;
                self.branches.launches.remove(index);
                return Err(receipt
                    .error
                    .clone()
                    .unwrap_or_else(|| "The operation was declined.".into()));
            }
            let dest = receipt
                .session_id
                .as_deref()
                .ok_or("Missing session in receipt. Retry the original operation.")?;
            self.branches.journal()?.accept(&op, dest)?;
            if !op.fork() {
                self.branches.cards.accepted(op.source());
            }
            self.branches.launches[index].destination = Some(dest.into());
            Ok(())
        })();
        if let Err(error) = settled {
            self.notice = Some(error);
        }
        self.sync_branches(window, cx);
        cx.notify();
        true
    }

    pub(super) fn sync_branches(&mut self, window: &mut Window, cx: &mut Cx) {
        self.sync_fork_reads();
        self.sync_close(window, cx);
        // A Session event can arrive before a launch receipt. Keep its own
        // interrupt and requests available while the original Send is checked.
        let waiting = self
            .branches
            .launches
            .iter()
            .filter(|op| {
                !op.fork()
                    && op.destination.is_none()
                    && self.side_row(op.source(), false).is_some()
            })
            .map(|op| op.source().to_owned())
            .collect::<Vec<_>>();
        for parent in waiting {
            self.mount_sent_side(&parent, window, cx);
        }
        for index in (0..self.branches.launches.len()).rev() {
            let op = &self.branches.launches[index];
            let Some(dest) = op.destination.as_ref() else {
                continue;
            };
            let Some(row) = self.model.session(dest) else {
                continue;
            };
            if !op.matches(row) {
                self.notice = Some("The created session does not match its source.".into());
                continue;
            }
            let open = op.origin.as_ref().is_some_and(|o| o.current(self))
                && !self.covered()
                && !self.closing()
                && self.popover.is_none()
                && row.side_chat_expires_at_ms.is_none()
                && self
                    .model
                    .session(op.source())
                    .is_some_and(|s| ready(s) && (!op.fork() || relatives::child_of(s, row)));
            if let Err(error) = self
                .branches
                .journal()
                .and_then(|db| db.finish(op.command.id()))
            {
                self.notice = Some(error);
                continue;
            }
            let op = self.branches.launches.remove(index);
            if !op.fork() {
                self.mount_sent_side(op.source(), window, cx);
            } else if open {
                self.open(op.destination, true, window, cx);
            } else {
                self.session_started(cx);
            }
        }
    }

    pub(super) fn branch_actions(&self, key: TabId, p: Palette, cx: &Cx) -> Div {
        let mut buttons = row().gap(px(2.));
        let Some(source) = self.summary(key) else {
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
                    if this.summary(key).is_some_and(|child| {
                        this.model
                            .session(&parent)
                            .is_some_and(|s| relatives::child_of(s, child))
                    }) {
                        this.open(Some(parent.clone()), true, w, cx);
                    }
                },
            ));
        }
        if let Some(op) = self.branches.pending(&source.id, true) {
            if op.sending || op.destination.is_some() {
                buttons = buttons.child(caption("Opening fork…", p));
            } else {
                let token = op.command.id().to_owned();
                buttons = buttons.child(button(
                    format!("retry-fork-{key}"),
                    "Retry fork",
                    p,
                    cx,
                    move |this, _, cx| this.send_launch(key, &token, cx),
                ));
            }
        } else if let Some(point) = self.fork_point(key, None) {
            let source = source.id.clone();
            buttons = buttons.child(icon(
                format!("fork-session-{key}"),
                "Fork session",
                "git-fork",
                p,
                cx,
                move |this, _, cx| this.create_fork(key, &source, &point, false, cx),
            ));
        }
        buttons
    }

    pub(super) fn side_undo_toast(&self, key: TabId, p: Palette, cx: &Cx) -> Option<Div> {
        let parent = &self.summary(key)?.id;
        if self.active != key || self.branches.closing.contains_key(parent) {
            return None;
        }
        let undo = if let Some(undo) = self.undo_side_draft(key, p, cx) {
            undo
        } else {
            let chat = self.side_row(parent, true)?.id.clone();
            if !self.can_undo_side(parent, &chat) {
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

    pub(super) fn turn_branches(
        &self,
        key: TabId,
        turn: &TurnOverview,
        p: Palette,
        cx: &Cx,
    ) -> Div {
        let mut buttons = row().gap(px(4.)).flex_wrap();
        let Some(source) = self
            .summary(key)
            .filter(|s| s.id == turn.session_id && s.side_chat_parent_id.is_none())
        else {
            return buttons;
        };
        if self.branches.pending(&source.id, true).is_none()
            && let Some(point) = self.fork_point(key, Some(turn))
        {
            let source = source.id.clone();
            buttons = buttons.child(icon(
                format!("fork-turn-{key}-{point}"),
                "Fork from here",
                "git-fork",
                p,
                cx,
                move |this, _, cx| this.create_fork(key, &source, &point, true, cx),
            ));
        }
        for marker in source
            .fork_markers
            .iter()
            .flatten()
            .filter(|m| m.after_position == turn.position)
        {
            buttons = buttons.child(self.fork_marker(key, source, marker, p, cx));
        }
        buttons
    }
}

#[cfg(test)]
mod permission_tests {
    use super::{Command, Configuration, State, authorize};

    #[test]
    fn branch_reservations_and_retries_wait_for_parent_permissions() {
        let dir = tempfile::tempdir().unwrap();
        let state = State::open(dir.path());
        state.journal().unwrap().save("parent", "my draft").unwrap();
        let mut config = Configuration::default();
        let start = Command::StartSideChat {
            command_id: "start".into(),
            session_id: "parent".into(),
            text: "pending".into(),
        };
        let fork = |parent: &str| Command::CreateFork {
            command_id: "fork".into(),
            session_id: parent.into(),
            turn_id: None,
        };
        assert!(authorize(&start, &config).is_ok());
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
            assert!(state.reserve(start.clone(), config).is_err());
            assert!(state.reserve(fork("parent"), config).is_err());
            assert!(authorize(&start, config).is_err());
            assert!(authorize(&fork("parent"), config).is_err());
            assert!(authorize(&fork("other"), config).is_ok());
        };
        blocked(&config);
        config.rejected("change");
        blocked(&config);
        drop(state);
        let reopened = State::open(dir.path());
        assert!(reopened.launches.is_empty());
        assert_eq!(
            reopened.journal().unwrap().draft("parent").unwrap(),
            "my draft"
        );
    }
}
