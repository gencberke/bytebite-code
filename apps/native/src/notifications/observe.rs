//! Follow only committed projections. No prompt, tool input or answer crosses
//! the boundary to the system notification service.
use super::{Kind, Notification};
use bytebite_code_contracts::{
    ApprovalRequest, EngineUpdate, RequestStatus, SessionSummary, TurnOrigin, TurnOverview,
    TurnStatus,
};
use std::collections::{HashMap, HashSet};

struct Latest {
    id: String,
    position: u32,
    status: TurnStatus,
    settled: Option<f64>,
    stopping: bool,
    limited: bool,
    user_started: bool,
    sender: Option<String>,
    quiet: bool,
}

impl From<&TurnOverview> for Latest {
    fn from(turn: &TurnOverview) -> Self {
        let message = turn
            .user_message
            .as_ref()
            .filter(|_| turn.origin == TurnOrigin::User);
        let sender = message.and_then(|item| item.sender_session_id.clone());
        Self {
            id: turn.id.clone(),
            position: turn.position,
            status: turn.status,
            settled: turn.settled_at_ms,
            stopping: turn.status == TurnStatus::Stopping,
            limited: turn.limit.is_some(),
            user_started: message.is_some() && sender.is_none(),
            sender,
            quiet: turn.compaction.is_some_and(|c| c.is_automatic()),
        }
    }
}

struct Session {
    title: String,
    parent: Option<String>,
    side_chat_parent: Option<String>,
    status: TurnStatus,
    idle: bool,
    latest: Option<Latest>,
    baseline: f64,
    handled: Option<(String, f64)>,
    stopping_unseen: bool,
    requests: HashSet<String>,
}

impl Session {
    fn new(summary: &SessionSummary, snapshot: bool) -> Self {
        let mut session = Self {
            title: String::new(),
            parent: None,
            side_chat_parent: None,
            status: summary.latest_turn_status,
            idle: false,
            latest: None,
            baseline: if snapshot && !summary.latest_turn_status.is_active() {
                summary.last_activity_at_ms
            } else {
                f64::NEG_INFINITY
            },
            handled: None,
            stopping_unseen: false,
            requests: HashSet::new(),
        };
        session.update(summary);
        session
    }

    fn update(&mut self, summary: &SessionSummary) {
        self.title.clone_from(&summary.title);
        self.parent = summary
            .delegated_by
            .as_ref()
            .map(|d| d.parent_session_id.clone());
        self.side_chat_parent
            .clone_from(&summary.side_chat_parent_id);
        self.status = summary.latest_turn_status;
        self.idle = summary.queue.entries.is_empty() || summary.queue.paused;
        if self.status == TurnStatus::Stopping {
            if let Some(turn) = self.latest.as_mut().filter(|t| t.settled.is_none()) {
                turn.stopping = true;
            } else {
                self.stopping_unseen = true;
            }
        }
    }

    fn adopt(&mut self, mut next: Latest) -> bool {
        match &self.latest {
            Some(old) if old.position > next.position => return false,
            Some(old) if old.id == next.id => {
                next.stopping |= old.stopping;
            }
            old => {
                if old.is_some() {
                    self.requests.clear();
                }
                next.stopping |=
                    self.stopping_unseen && old.as_ref().is_none_or(|t| t.settled.is_some());
                self.stopping_unseen = false;
            }
        }
        self.latest = Some(next);
        true
    }

    fn settle(&mut self, parent: Option<&str>) -> Option<Kind> {
        let turn = self.latest.as_ref()?;
        let at = turn.settled?;
        if self.status != turn.status
            || at <= self.baseline
            || self
                .handled
                .as_ref()
                .is_some_and(|(id, time)| id == &turn.id && *time >= at)
            || (turn.status == TurnStatus::Completed && !self.idle)
        {
            return None;
        }
        // Mark even silent settlements. A later focus or permission change
        // must not replay an earlier event.
        self.handled = Some((turn.id.clone(), at));
        if parent.is_some()
            && !turn.user_started
            && (turn.sender.is_none() || turn.sender.as_deref() == parent)
        {
            return None;
        }
        match turn.status {
            TurnStatus::Failed if turn.limited => Some(Kind::UsageLimit),
            TurnStatus::Failed => Some(Kind::Failure),
            TurnStatus::Completed if !turn.stopping && !turn.quiet => Some(Kind::Completion),
            _ => None,
        }
    }

    fn request(&mut self, request: &ApprovalRequest) -> Option<Kind> {
        if request.status != RequestStatus::Pending
            || request.response_submitted
            || request.selected_option.is_some()
            || request
                .question
                .as_ref()
                .is_some_and(|q| q.answers.is_some())
            || !self.requests.insert(request.id.clone())
        {
            return None;
        }
        Some(if request.question.is_some() {
            Kind::Question
        } else {
            Kind::Approval
        })
    }
}

pub(super) struct Observer(HashMap<String, Session>);

impl Observer {
    pub(super) fn snapshot(sessions: &[SessionSummary]) -> Self {
        Self(
            sessions
                .iter()
                .filter(|s| s.archive.is_none())
                .map(|s| (s.id.clone(), Session::new(s, true)))
                .collect(),
        )
    }

    pub(super) fn resume(&mut self, mut previous: Self) {
        // A gap can replay an unanswered request. Keep its attention key,
        // but trust the new snapshot for settlement baselines and parents.
        for (id, session) in &mut self.0 {
            if let Some(old) = previous.0.remove(id) {
                session.requests = old.requests;
            }
        }
    }

    pub(super) fn target<'a>(&'a self, id: &'a str, request: bool) -> Option<&'a str> {
        let session = self.0.get(id)?;
        if let Some(parent) = &session.side_chat_parent {
            return self.0.contains_key(parent).then_some(parent);
        }
        if request
            && let Some(parent) = &session.parent
            && self.0.contains_key(parent)
        {
            return Some(parent);
        }
        Some(id)
    }

    pub(super) fn event(&mut self, update: &EngineUpdate) -> Option<Notification> {
        use EngineUpdate::*;
        let (id, request) = match update {
            SessionChanged { session } if session.archive.is_some() => {
                self.0.remove(&session.id);
                return None;
            }
            SessionChanged { session } => {
                self.0
                    .entry(session.id.clone())
                    .and_modify(|s| s.update(session))
                    .or_insert_with(|| Session::new(session, false));
                (&session.id, None)
            }
            TurnChanged { session_id, turn } => {
                if !self
                    .0
                    .get_mut(session_id)?
                    .adopt(Latest::from(turn.as_ref()))
                {
                    return None;
                }
                (session_id, None)
            }
            RequestChanged {
                session_id,
                request,
                ..
            } => (session_id, Some(request.as_deref()?)),
            SessionRemoved { session_id } | SessionArchived { session_id } => {
                self.0.remove(session_id);
                return None;
            }
            _ => return None,
        };
        let session = self.0.get(id)?;
        let parent = session
            .parent
            .as_ref()
            .filter(|p| self.0.contains_key(*p))
            .cloned();
        let session = self.0.get_mut(id)?;
        let kind = match request {
            Some(r) => session.request(r)?,
            None => session.settle(parent.as_deref())?,
        };
        let body = session.title.clone();
        Some(Notification {
            session_id: self.target(id, request.is_some())?.to_owned(),
            source: id.clone(),
            kind,
            title: kind.title(),
            body,
        })
    }
}
