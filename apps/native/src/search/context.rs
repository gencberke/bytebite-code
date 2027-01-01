use super::{MAX_PICKS, Palette, commands};
use crate::remote::ReadGrant;
use crate::{
    activity::{
        listed_sessions,
        state::{SessionState, session_state},
    },
    connection::Model,
    theme::appearance_from_settings,
};
use bytebite_code_contracts::{SessionSearchResults, Snapshot};
use gpui::Div;
use std::{cell::RefCell, collections::HashMap, rc::Rc};

/// In-memory ranking belongs to a window and disappears with it.
#[derive(Clone, Default)]
pub struct Picks(Rc<RefCell<Vec<Pick>>>);
struct Pick {
    grant: Option<ReadGrant>,
    query: String,
    session: String,
}

impl Picks {
    pub fn remember(&self, query: &str, id: &str) {
        self.record(None, query, id)
    }
    pub fn remember_peer(&self, grant: &ReadGrant, query: &str, id: &str) {
        self.record(Some(grant), query, id)
    }
    fn record(&self, grant: Option<&ReadGrant>, query: &str, id: &str) {
        let key = query.trim().to_lowercase();
        if key.is_empty() {
            return;
        }
        let mut picks = self.0.borrow_mut();
        picks.retain(|p| p.query != key || p.grant.as_ref() != grant);
        picks.push(Pick {
            grant: grant.cloned(),
            query: key,
            session: id.into(),
        });
        if picks.len() > MAX_PICKS {
            picks.remove(0);
        }
    }
    pub(super) fn get(&self, query: &str) -> Option<String> {
        self.lookup(None, query)
    }
    pub(super) fn peer_pick(&self, grant: &ReadGrant, query: &str) -> Option<String> {
        self.lookup(Some(grant), query)
    }
    fn lookup(&self, grant: Option<&ReadGrant>, query: &str) -> Option<String> {
        let key = query.trim().to_lowercase();
        self.0
            .borrow()
            .iter()
            .find(|p| p.query == key && p.grant.as_ref() == grant)
            .map(|p| p.session.clone())
    }
}

pub(super) struct Row {
    pub title: String,
    pub project: String,
    pub provider: String,
    pub state: SessionState,
}

pub struct SearchContext {
    pub(super) epoch: String,
    pub(super) active: Option<String>,
    pub(super) rows: HashMap<String, Row>,
    pub(super) actions: Vec<commands::Spec>,
    pub(super) provider: fn(&str, bool, Palette) -> Div,
    pub(super) picks: Picks,
}
impl SearchContext {
    pub fn new(
        model: &Model,
        active: Option<String>,
        waiting: Option<String>,
        turn: Option<String>,
        fork: Option<String>,
        provider: fn(&str, bool, Palette) -> Div,
        picks: Picks,
    ) -> Self {
        let snap = &model.snapshot;
        let actions = commands::commands(
            &snap.projects,
            waiting.as_deref().and_then(|id| model.session(id)),
            active.as_deref().and_then(|id| model.session(id)),
            turn,
            fork,
            appearance_from_settings(&model.settings).mode,
        );
        let projects: HashMap<_, _> = snap.projects.iter().map(|p| (&p.id, &p.name)).collect();
        let rows = listed_sessions(snap)
            .into_iter()
            .map(|s| {
                let project = s
                    .project_id
                    .as_ref()
                    .and_then(|id| projects.get(id))
                    .map(|name| name.to_string())
                    .unwrap_or_else(|| {
                        s.workspace
                            .rsplit(['/', '\\'])
                            .find(|p| !p.is_empty())
                            .unwrap_or_default()
                            .into()
                    });
                let background = snap
                    .background_task_sessions
                    .as_ref()
                    .is_some_and(|sessions| sessions.contains(&s.id));
                (
                    s.id.clone(),
                    Row {
                        title: s.title.clone(),
                        provider: s.provider.clone(),
                        project,
                        state: session_state(s, background),
                    },
                )
            })
            .collect();
        Self {
            epoch: snap.epoch.clone(),
            active,
            rows,
            actions,
            provider,
            picks,
        }
    }
    pub fn hide_conversation_tools(&mut self) {
        use super::PaletteAction::{Changes, Files, Find};
        self.actions
            .retain(|spec| !matches!(spec.action, Changes | Files | Find));
    }

    pub fn restrict_to_window(&mut self) {
        self.actions.retain(|spec| spec.action.window_command());
    }
    pub(super) fn retain_listed(&self, rows: &mut SessionSearchResults) {
        rows.sessions
            .retain(|s| self.rows.contains_key(&s.session_id));
        rows.messages
            .retain(|m| self.rows.contains_key(&m.session_id));
    }
    pub fn available(snapshot: &Snapshot, session: &str) -> bool {
        listed_sessions(snapshot).iter().any(|s| s.id == session)
    }
}
