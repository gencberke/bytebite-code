//! Resolve effective delivery shortcuts from saved attempts and fresh capabilities.
use super::{Draft, DraftStore, Entry, LOCAL, Outgoing, Submission, target};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Send,
    Queue,
    Steer,
}

impl Mode {
    fn of(s: &Submission<'_>) -> Self {
        match s.mode {
            "steer" => Self::Steer,
            "queue" => Self::Queue,
            _ => Self::Send,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Action {
    pub mode: Mode,
    pub checking: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcuts {
    pub primary: Action,
    pub alternate: Option<Action>,
}

impl Shortcuts {
    /// A modifier has no effect unless a distinct action is offered.
    pub fn select(self, modified: bool) -> (Action, bool) {
        match (modified, self.alternate) {
            (true, Some(action)) => (action, true),
            _ => (self.primary, false),
        }
    }
}

#[derive(Default)]
pub struct ReceiptHints {
    entries: Vec<SavedAction>,
    pending: bool,
    files: bool,
}

struct SavedAction {
    alternate: bool,
    mode: Mode,
    turn: Option<String>,
    files: bool,
    sent: Draft,
}

// A settled Turn still owns its receipt shortcut. A replacement Turn does not.
pub(super) fn same_turn(expected: Option<&str>, latest: Option<&str>) -> bool {
    expected.is_none() || expected == latest
}

impl ReceiptHints {
    pub fn is_empty(&self) -> bool {
        !self.pending
    }

    pub fn has_files(&self) -> bool {
        self.files
    }

    /// A corrected draft can acquire new context without changing any of
    /// its earlier attempts. Empty hints cannot prove a pending row was
    /// readable. A check-only sibling no longer owns the current edit.
    pub fn independent_edit(&self, draft: &Draft) -> bool {
        self.pending
            && !self
                .entries
                .iter()
                .any(|saved| draft.continues(&saved.sent))
    }

    /// These hints own no command or token. A real action re-reads the journal.
    pub fn shortcuts(
        &self,
        draft: &Draft,
        latest: Option<&str>,
        primary: Mode,
        modified: Mode,
    ) -> Shortcuts {
        let mut saved_primary = None;
        let mut saved_steer = None;
        let mut alternate_queue = false;
        let mut send = false;
        let mut queue = false;
        for saved in &self.entries {
            if !same_turn(saved.turn.as_deref(), latest) || !draft.continues(&saved.sent) {
                continue;
            }
            // Never offer another action that would reuse unresolved handles.
            if saved.files {
                return Shortcuts {
                    primary: Action {
                        mode: saved.mode,
                        checking: true,
                    },
                    alternate: None,
                };
            }
            match saved.mode {
                Mode::Steer => saved_steer = Some(saved.alternate),
                Mode::Queue => {
                    queue = true;
                    alternate_queue |= saved.alternate;
                }
                Mode::Send => send = true,
            }
            // Plain Send never had an alternate binding. Older native
            // records sometimes stored a raw modifier instead.
            if !saved.alternate || saved.mode == Mode::Send {
                saved_primary = Some(saved.mode);
            }
        }
        let action = |mode| Action {
            mode,
            checking: match mode {
                Mode::Send => send,
                Mode::Queue => queue,
                Mode::Steer => saved_steer.is_some(),
            },
        };
        let chosen = if saved_steer == Some(false) {
            Mode::Steer
        } else {
            saved_primary.unwrap_or(primary)
        };
        let alternate = match (saved_steer, alternate_queue) {
            // A preference swap can put both attempts on the modifier.
            // Expose the other receipt, never a new Queue over a lost Steer.
            (Some(true), true) if chosen == Mode::Steer => Some(Mode::Queue),
            (Some(true), _) => Some(Mode::Steer),
            (_, true) if chosen != Mode::Queue => Some(Mode::Queue),
            // A saved Send cannot invent an alternate for a Turn that
            // never offered a modifier.
            _ => (primary != modified).then_some(modified),
        };
        Shortcuts {
            primary: action(chosen),
            alternate: alternate.filter(|m| *m != chosen).map(action),
        }
    }
}

impl DraftStore {
    pub fn receipt_hints(&self, key: &str) -> Result<ReceiptHints, String> {
        let mut hints = ReceiptHints::default();
        for a in self.entry(LOCAL, key)?.attempts {
            let saved = Submission::inspect(key, &a.command)?;
            let files = !saved.files.is_empty();
            hints.pending = true;
            hints.files |= files;
            if a.check_only {
                continue;
            }
            hints.entries.push(SavedAction {
                mode: Mode::of(&saved),
                turn: saved.turn.map(str::to_owned),
                alternate: a.alternate,
                files,
                sent: a.sent,
            });
        }
        Ok(hints)
    }

    pub fn retry_local(
        &self,
        key: &str,
        mode: Mode,
        latest: Option<&str>,
    ) -> Result<Option<Outgoing>, String> {
        let session = target(key)?[0] == "session";
        let Entry { draft, attempts } = self.entry(LOCAL, key)?;
        for attempt in attempts.into_iter().rev() {
            let saved = Submission::inspect(key, &attempt.command)?;
            if !attempt.check_only
                && Mode::of(&saved) == mode
                && same_turn(saved.turn, latest)
                && draft.continues(&attempt.sent)
            {
                return Ok(Some(attempt.outgoing(session)));
            }
        }
        Ok(None)
    }
}
