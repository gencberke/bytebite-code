use super::*;
use bytebite_code_native_client::workspace_access::LocalWorkspace;
#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Key {
    session: String,
    request: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Target {
    pub key: Key,
    epoch: String,
    pub request: ApprovalRequest,
    pub title: Option<String>,
}

impl Target {
    /// The delegated session that asks.
    pub(super) fn child(&self) -> Option<&str> {
        let request = self.request.child_title.as_deref();
        request.or(self.title.as_deref())
    }

    #[cfg(feature = "driver")]
    pub(super) fn driver_owner(&self) -> &str {
        &self.key.session
    }

    pub fn command(
        &self,
        command_id: String,
        option: Option<String>,
        answers: Option<Vec<QuestionAnswer>>,
    ) -> Option<Command> {
        let session_id = self.key.session.clone();
        let request_id = self.key.request.clone();
        if !actionable(&self.request) {
            return None;
        }
        match (&self.request.question, option, answers) {
            (None, Some(option_id), None)
                if !option_id.is_empty()
                    && self
                        .request
                        .options
                        .iter()
                        .filter(|o| o.id == option_id)
                        .count()
                        == 1 =>
            {
                Some(Command::AnswerRequest {
                    command_id,
                    session_id,
                    request_id,
                    option_id,
                })
            }
            (Some(group), None, Some(answers))
                if !answers.is_empty()
                    && answers.len() == group.questions.len()
                    && group
                        .questions
                        .iter()
                        .zip(&answers)
                        .all(|(q, a)| valid_local_answer(q, a)) =>
            {
                Some(Command::AnswerQuestion {
                    command_id,
                    session_id,
                    request_id,
                    answers,
                })
            }
            _ => None,
        }
    }
}

enum Child {
    Loading { token: String, through: u32 },
    Ready(Box<SessionControl>),
    Failed,
}

/// Session-scoped, never tab-scoped. A tab can disappear during navigation, and
/// a delegated request can show in its parent's pane and its own.
#[derive(Default)]
pub(in crate::desktop) struct Responses {
    pub(super) forms: HashMap<Key, Form>,
    children: HashMap<String, Child>,
}

#[derive(Default)]
pub(super) struct Dock {
    pub targets: Vec<Arc<Target>>,
    pub missing: Vec<String>,
    pub failed: Vec<String>,
    pub waiting: bool,
}

impl Responses {
    /// A retryable answer owns its delivery warning until retry or retirement.
    /// Other failures still need the desktop's general error reporting.
    pub(in crate::desktop) fn receipt(
        &mut self,
        token: &str,
        result: &Result<CommandReceipt, String>,
    ) -> bool {
        for form in self.forms.values_mut() {
            let Some(submission) = form.submitted.as_mut() else {
                continue;
            };
            if submission.command.id() != token {
                continue;
            }
            match result {
                Ok(r) if r.command_id == token && !r.accepted => form.submitted = None,
                Ok(r)
                    if r.command_id == token
                        && r.session_id.as_ref() == Some(&form.target.key.session) =>
                {
                    submission.unconfirmed = false
                }
                _ => {
                    submission.unconfirmed = true;
                    return submission.retry().is_some() && actionable(&form.target.request);
                }
            }
            break;
        }
        false
    }

    pub(in crate::desktop) fn reconnect(&mut self, epoch: &str) {
        self.children.clear();
        // An engine restart expires all live requests. A stream gap does not.
        self.forms.retain(|_, form| form.target.epoch == epoch);
    }

    pub(super) fn observe(&mut self, event: &EngineEvent, cx: &mut Context<Self>) -> Option<Form> {
        let mut retired = None;
        use EngineUpdate::*;
        let session = match &event.update {
            SessionRemoved { session_id } | SessionArchived { session_id } => {
                self.forms.retain(|k, _| k.session != *session_id);
                self.children.remove(session_id);
                return None;
            }
            RequestChanged {
                session_id,
                history,
                request,
            } => {
                if !self.forms.is_empty() {
                    let key = Key {
                        session: session_id.clone(),
                        request: history.id.clone(),
                    };
                    if self.forms.get(&key).is_some_and(|form| {
                        event.sequence > form.through
                            && (request.as_deref() != Some(&form.target.request)
                                || history.status != RequestStatus::Pending)
                    }) {
                        retired = self.forms.remove(&key);
                    }
                }
                session_id
            }
            SessionChanged { session } => &session.id,
            TurnChanged { session_id, .. } | SessionControlChanged { session_id, .. } => session_id,
            _ => return None,
        };
        match self.children.get_mut(session) {
            Some(Child::Loading { through, .. }) => *through = (*through).max(event.sequence),
            Some(Child::Ready(control)) if control.sequence >= event.sequence => {}
            Some(_) => {
                self.children.remove(session);
                // The card can show in the parent's pane, which the child's own
                // events do not draw. Only a frame reads the child again.
                cx.notify();
            }
            None => {}
        }
        retired
    }

    fn finish(
        &mut self,
        session: String,
        token: &str,
        epoch: &str,
        result: Option<SessionControl>,
    ) {
        let Some(Child::Loading {
            token: current,
            through,
        }) = self.children.get(&session)
        else {
            return;
        };
        if current != token {
            return;
        }
        let through = *through;
        let child = match result {
            Some(c) if c.epoch == epoch && c.session_id == session && c.summary.id == session => {
                if c.sequence < through {
                    // An event advanced the request during checkout inspection.
                    self.children.remove(&session);
                    return;
                }
                self.reconcile(&c);
                Child::Ready(Box::new(c))
            }
            _ => Child::Failed,
        };
        self.children.insert(session, child);
    }

    pub fn retry(&mut self, failed: &[String]) {
        for id in failed {
            if !matches!(self.children.get(id), Some(Child::Loading { .. })) {
                self.children.remove(id);
            }
        }
    }

    pub(super) fn dock(&self, root: &SessionControl) -> Dock {
        let mut dock = Dock::default();
        let mut seen = HashSet::from([root.session_id.as_str()]);
        let mut queue = std::collections::VecDeque::from([root]);
        while let Some(control) = queue.pop_front() {
            let is_child = control.session_id != root.session_id;
            let mut count = 0;
            let mut ids = HashSet::new();
            let duplicates: HashSet<_> = control
                .pending_requests
                .iter()
                .filter(|r| !ids.insert(r.id.as_str()))
                .map(|r| r.id.as_str())
                .collect();
            for request in &control.pending_requests {
                if request.status != RequestStatus::Pending {
                    continue;
                }
                if request.id.is_empty()
                    || !control.latest_turn.as_ref().is_some_and(|turn| {
                        control.runtime_present
                            && turn.status == TurnStatus::Working
                            && turn.session_id == control.session_id
                            && turn.id == request.turn_id
                    })
                    || duplicates.contains(request.id.as_str())
                {
                    dock.waiting = true;
                    continue;
                }
                count += 1;
                dock.targets.push(Arc::new(Target {
                    key: Key {
                        session: control.session_id.clone(),
                        request: request.id.clone(),
                    },
                    epoch: control.epoch.clone(),
                    request: request.clone(),
                    title: is_child.then(|| control.summary.title.clone()),
                }));
            }
            dock.waiting |= control.summary.pending_requests > count;
            for link in control.summary.child_requests.iter().flatten() {
                if link.requests == 0 || !seen.insert(&link.session_id) {
                    continue;
                }
                match self.children.get(&link.session_id) {
                    Some(Child::Ready(c))
                        if c.epoch == root.epoch
                            && c.session_id == link.session_id
                            && c.summary
                                .delegated_by
                                .as_ref()
                                .is_some_and(|d| d.parent_session_id == control.session_id) =>
                    {
                        queue.push_back(c.as_ref())
                    }
                    Some(Child::Loading { .. }) => dock.waiting = true,
                    Some(Child::Failed) | Some(Child::Ready(_)) => {
                        dock.failed.push(link.session_id.clone())
                    }
                    None => dock.missing.push(link.session_id.clone()),
                }
            }
        }
        dock.targets
            .sort_by_key(|t| (t.request.question.is_some(), t.title.is_some()));
        dock
    }

    pub fn reconcile(&mut self, control: &SessionControl) {
        self.forms.retain(|key, form| {
            key.session != control.session_id
                || control.sequence < form.through
                || (control.epoch == form.target.epoch
                    && control.pending_requests.contains(&form.target.request))
        });
    }

    pub(super) fn prepare(
        &mut self,
        target: Arc<Target>,
        session: &str,
        sequence: u32,
        window: &mut Window,
        cx: &mut App,
    ) {
        let through = match self.children.get(&target.key.session) {
            Some(Child::Ready(c)) if session != target.key.session => c.sequence,
            _ => sequence,
        };
        if let Some(form) = self.forms.get_mut(&target.key)
            && form.target.request == target.request
            && form.target.epoch == target.epoch
        {
            form.through = form.through.max(through);
            return;
        }
        self.forms
            .insert(target.key.clone(), Form::new(target, through, window, cx));
    }
}

impl Responses {
    // The read belongs to the Session, so it outlives the tab that asked.
    pub(super) fn read_children(
        &mut self,
        missing: &[String],
        engine: &LocalWorkspace,
        model: &Entity<Model>,
        cx: &mut Context<Self>,
    ) {
        let active = self
            .children
            .values()
            .filter(|c| matches!(c, Child::Loading { .. }))
            .count();
        for session in missing.iter().take(4usize.saturating_sub(active)).cloned() {
            let token = id();
            self.children.insert(
                session.clone(),
                Child::Loading {
                    token: token.clone(),
                    through: model.read(cx).snapshot.sequence,
                },
            );
            let engine = engine.clone();
            let model = model.clone();
            let child = session.clone();
            let task =
                tokio::task::spawn_blocking(move || engine.read_session_control(&child).ok());
            cx.spawn(async move |this, cx| {
                let result = task.await.ok().flatten();
                let _ = this.update(cx, |this, cx| {
                    this.finish(session, &token, &model.read(cx).snapshot.epoch, result);
                    cx.notify();
                });
            })
            .detach();
        }
    }
}
