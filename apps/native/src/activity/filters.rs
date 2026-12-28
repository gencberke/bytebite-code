use bytebite_code_contracts::SessionSummary;
use serde_json::Value;

use crate::activity::state::{self, SessionState};
use crate::activity::time;

const DATE_PERIODS: [&str; 3] = ["today", "week", "month"];

/// The device-local Activity filters, in the shape saved under
/// `bytebite.activityFilters` (`{ filters: { ... } }`).
///
/// An empty field is unset. Within a field any selected value matches; every
/// selected field must match.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActivityFilters {
    pub environment: Vec<String>,
    pub status: Vec<String>,
    pub project: Vec<String>,
    pub provider: Vec<String>,
    pub read: Vec<String>,
    pub worktree: Vec<String>,
    pub date: Vec<String>,
}

impl ActivityFilters {
    /// Reads the saved `bytebite.activityFilters` value leniently: unreadable
    /// JSON or an invalid field starts that field over, as the client does.
    pub fn from_storage_json(text: &str) -> Self {
        let Ok(root) = serde_json::from_str::<Value>(text) else {
            return Self::default();
        };
        let Some(saved) = root.get("filters").and_then(Value::as_object) else {
            return Self::default();
        };
        Self {
            environment: values(saved.get("environment"), false),
            status: values(saved.get("status"), false),
            project: values(saved.get("project"), false),
            provider: values(saved.get("provider"), false),
            read: values(saved.get("read"), false),
            worktree: values(saved.get("worktree"), false),
            date: values(saved.get("date"), true),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.environment.is_empty()
            && self.status.is_empty()
            && self.project.is_empty()
            && self.provider.is_empty()
            && self.read.is_empty()
            && self.worktree.is_empty()
            && self.date.is_empty()
    }

    pub(crate) fn period_start_ms(&self, today_start_ms: i64) -> f64 {
        time::period_start_ms(self.date.first().map(String::as_str), today_start_ms)
    }

    pub(crate) fn matches(
        &self,
        computer: &str,
        session: &SessionSummary,
        state: SessionState,
        attention: bool,
        now_ms: f64,
        since_ms: f64,
    ) -> bool {
        if !self.environment.is_empty() && !self.environment.iter().any(|value| value == computer) {
            return false;
        }
        if !self.status.is_empty() {
            let mut visible_state = state;
            // The Done and Failed marks turn into Idle after the read grace
            // period; an excluded Session can become visible at that instant.
            if !session.unread
                && matches!(state, SessionState::Done | SessionState::Failed)
                && state::mark_expires_at(session.last_activity_at_ms, None) <= now_ms
            {
                visible_state = SessionState::Idle;
            }
            let name = status_name(visible_state);
            let matches_state = self.status.iter().any(|value| value == name);
            let matches_attention =
                attention && self.status.iter().any(|value| value == "attention");
            if !matches_state && !matches_attention {
                return false;
            }
        }
        if !self.project.is_empty() && !self.matches_project(computer, session) {
            return false;
        }
        if !self.provider.is_empty()
            && !self.provider.iter().any(|value| value == &session.provider)
        {
            return false;
        }
        if !self.read.is_empty() {
            let read = if session.unread { "unread" } else { "read" };
            if !self.read.iter().any(|value| value == read) {
                return false;
            }
        }
        if !self.worktree.is_empty() {
            let worktree = if session.worktree.is_some() {
                "linked"
            } else {
                "plain"
            };
            if !self.worktree.iter().any(|value| value == worktree) {
                return false;
            }
        }
        if !self.date.is_empty() && session.last_activity_at_ms < since_ms {
            return false;
        }
        true
    }

    fn matches_project(&self, computer: &str, session: &SessionSummary) -> bool {
        let project_id = session
            .project_id
            .as_deref()
            .filter(|project| !project.is_empty());
        match project_id {
            None => self.project.iter().any(|value| value == "none"),
            Some(project_id) => {
                let key = serde_json::to_string(&[computer, project_id]).unwrap_or_default();
                self.project
                    .iter()
                    .any(|value| (computer == "local" && value == project_id) || value == &key)
            }
        }
    }
}

fn values(value: Option<&Value>, date: bool) -> Vec<String> {
    let Some(Value::Array(items)) = value else {
        return Vec::new();
    };
    if items.is_empty() {
        return Vec::new();
    }
    let mut parsed = Vec::with_capacity(items.len());
    for item in items {
        match item.as_str() {
            Some(text) if !text.is_empty() => parsed.push(text.to_owned()),
            _ => return Vec::new(),
        }
    }
    if date
        && !parsed
            .first()
            .is_some_and(|first| DATE_PERIODS.contains(&first.as_str()))
    {
        return Vec::new();
    }
    parsed
}

fn status_name(state: SessionState) -> &'static str {
    match state {
        SessionState::Working | SessionState::Background => "working",
        SessionState::NeedsApproval => "needs-approval",
        SessionState::NeedsAnswer => "needs-answer",
        SessionState::Paused => "paused",
        SessionState::Done => "done",
        SessionState::Failed => "failed",
        SessionState::Limited => "limited",
        SessionState::Error => "error",
        SessionState::Idle => "idle",
    }
}
