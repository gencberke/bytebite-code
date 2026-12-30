//! Keep data only, never a live input, submission intent or approval.
//! Returning to a session requires a new host control before any restoration.
use super::*;

struct Saved {
    key: DraftKey,
    sequence: u32,
    request: ApprovalRequest,
    answers: Vec<QuestionAnswer>,
    selected: bool,
}

#[derive(Default)]
pub(in crate::peer) struct Drafts(Vec<Saved>);

impl Drafts {
    pub(in crate::peer) fn key(&self) -> Option<&DraftKey> {
        self.0.first().map(|saved| &saved.key)
    }

    pub(in crate::peer) fn keys(&self) -> impl Iterator<Item = &DraftKey> {
        self.0.iter().map(|saved| &saved.key)
    }

    pub(in crate::peer) fn take_session(&mut self, session: &str) -> Self {
        Self(
            self.0
                .extract_if(.., |s| s.key.session == session)
                .collect(),
        )
    }

    pub(in crate::peer) fn append(&mut self, other: &mut Self) {
        self.0.append(&mut other.0);
    }

    pub(in crate::peer) fn forget_session(&mut self, id: &str) {
        self.0.retain(|saved| saved.key.session != id);
    }

    // A newer overview may close an inactive question, but cannot authorize
    // its restoration. A control can be newer than the overview it followed.
    pub(in crate::peer) fn reconcile_overview(
        &mut self,
        snapshot: &Snapshot,
        refreshed: Option<&[String]>,
    ) {
        self.0.retain(|saved| {
            saved.key.epoch == snapshot.epoch
                && (refreshed.is_some_and(|ids| !ids.contains(&saved.key.session))
                    || saved.sequence > snapshot.sequence
                    || snapshot.sessions.iter().any(|row| {
                        row.id == saved.key.session
                            && row.archive.is_none()
                            && row.latest_turn_status == TurnStatus::Working
                            && row.pending_requests > 0
                    }))
        });
    }

    fn keep(&mut self, saved: Saved) {
        if saved.key.peer.permits(Scope::Respond)
            && actionable(&saved.request)
            && saved
                .answers
                .iter()
                .any(|answer| !answer.option_ids.is_empty() || !answer.text.is_empty())
        {
            self.0.push(saved);
        }
    }

    fn reconcile(
        &mut self,
        key: &DraftKey,
        working: Option<&str>,
        pending: &[ApprovalRequest],
    ) -> Option<String> {
        let mut selected = None;
        self.0.retain(|saved| {
            if saved.key.session != key.session {
                return true;
            }
            if &saved.key != key || !current(&saved.request, working, pending) {
                return false;
            }
            if saved.selected {
                selected = Some(saved.request.id.clone());
            }
            true
        });
        selected
    }

    pub(super) fn take(
        &mut self,
        key: &DraftKey,
        request: &ApprovalRequest,
    ) -> Vec<QuestionAnswer> {
        if !key.peer.permits(Scope::Respond) || !actionable(request) {
            return Vec::new();
        }
        let Some(i) = self
            .0
            .iter()
            .position(|saved| &saved.key == key && &saved.request == request)
        else {
            return Vec::new();
        };
        self.0.swap_remove(i).answers
    }
}

fn current(request: &ApprovalRequest, working: Option<&str>, pending: &[ApprovalRequest]) -> bool {
    working == Some(request.turn_id.as_str()) && actionable(request) && pending.contains(request)
}

impl PeerView {
    pub(super) fn question_key(&self) -> Option<DraftKey> {
        let mut key = self.draft_key()?;
        key.starting = false;
        Some(key)
    }

    pub(in crate::peer) fn park_questions(&mut self, cx: &App) {
        let forms = std::mem::take(&mut self.questions);
        let (Some(key), Some(session)) = (self.question_key(), self.session.as_ref()) else {
            return;
        };
        if self.archived || session.control.summary.archive.is_some() {
            return;
        }
        for saved in &mut self.retained.questions.0 {
            if saved.key == key {
                saved.selected = self.request_id.as_ref() == Some(&saved.request.id);
            }
        }
        for form in forms.into_values() {
            if !form.edited(cx) {
                continue;
            }
            if let Some(answers) = form.answers(cx) {
                self.retained.questions.keep(Saved {
                    key: key.clone(),
                    sequence: session.control.sequence,
                    selected: self.request_id.as_ref() == Some(&form.request.id),
                    request: form.request,
                    answers,
                });
            }
        }
    }

    pub(in crate::peer) fn reconcile_questions(&mut self) {
        let (Some(key), Some(session)) = (self.question_key(), self.session.as_ref()) else {
            return;
        };
        let control = &session.control;
        let working = control
            .latest_turn
            .as_ref()
            .filter(|turn| {
                !self.archived
                    && control.summary.archive.is_none()
                    && self.peer.permits(Scope::Respond)
                    && turn.status == TurnStatus::Working
            })
            .map(|t| t.id.as_str());
        self.questions
            .retain(|_, form| current(&form.request, working, &control.pending_requests));
        let selected = self
            .retained
            .questions
            .reconcile(&key, working, &control.pending_requests);
        if self.request_id.is_none() {
            self.request_id = selected;
        }
    }

    pub(in crate::peer) fn accepted_answer(&mut self, key: &DraftKey, request: &ApprovalRequest) {
        // The receipt can arrive after a transient disconnect parked the form.
        self.retained.questions.take(key, request);
        if self.question_key().as_ref() == Some(key)
            && self
                .questions
                .get(&request.id)
                .is_some_and(|form| &form.request == request)
        {
            self.questions.remove(&request.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{DraftKey, QuestionAnswer, Saved};
    use crate::peer::{
        Parked, Retained,
        retention::tests::{connected_peer, status},
    };
    use bytebite_code_contracts::RequestStatus;
    use serde_json::{from_value, json};

    fn partial() -> Saved {
        Saved {
            key: DraftKey {
                peer: connected_peer("account", "host", "grant", &["read", "respond"]),
                ..DraftKey::test_key()
            },
            sequence: 3,
            selected: true,
            request: from_value(json!({
                "id":"request","turnId":"turn","providerReference":"ref","title":"Review",
                "subject":"","isCommand":false,"reason":"","scope":"","details":"","options":[],
                "status":"pending","responseSubmitted":false,"uncertain":false,
                "question":{"questions":[
                    {"id":"q","prompt":"Which?","options":[{"id":"one","label":"First"}],
                        "multiSelect":true,"allowFreeText":true,"optional":false},
                    {"id":"other","prompt":"Why?","options":[],
                        "multiSelect":false,"allowFreeText":true,"optional":false}
                ]}
            }))
            .unwrap(),
            answers: vec![
                QuestionAnswer {
                    question_id: "q".into(),
                    option_ids: vec!["one".into()],
                    text: "  draft  ".into(),
                },
                QuestionAnswer {
                    question_id: "other".into(),
                    option_ids: vec![],
                    text: String::new(),
                },
            ],
        }
    }

    #[test]
    fn partial_answer_survives_switch_and_reconnect_only_to_original_grant_and_session() {
        let mut pool = Retained::default();
        let saved = partial();
        let key = saved.key.clone();
        let request = saved.request.clone();
        let answers = saved.answers.clone();
        pool.questions.keep(saved);
        let mut window = Parked::default();
        assert!(window.put("Remote".into(), &mut pool));
        let scopes = &["read", "respond"];
        for peer in [
            connected_peer("account", "other", "grant", scopes),
            connected_peer("other", "host", "grant", scopes),
            connected_peer("account", "host", "new", scopes),
            connected_peer("account", "host", "grant", &["read"]),
        ] {
            // Unrelated grants can open independently, with no answers.
            assert!(window.take_for_epoch(&peer, None, &[]).unwrap().is_empty());
        }
        let mut visit = window
            .take_for_epoch(&key.peer, Some(&key.epoch), &[])
            .unwrap();
        let other = DraftKey {
            session: "other".into(),
            ..key.clone()
        };
        let mut sibling = visit
            .take_session(&key.peer, &key.epoch, &key.session)
            .unwrap();
        assert!(visit.is_empty());
        assert!(visit.questions.take(&key, &request).is_empty());
        assert!(visit.merge(&key.peer, &key.epoch, &mut sibling));
        assert!(sibling.is_empty());
        let pending = std::slice::from_ref(&request);
        assert_eq!(
            visit.questions.reconcile(&other, Some("turn"), pending),
            None
        );
        assert!(visit.questions.take(&other, &request).is_empty());
        assert_eq!(
            visit.questions.reconcile(&key, Some("turn"), pending),
            Some(request.id.clone())
        );
        assert_eq!(visit.questions.take(&key, &request), answers);
        assert!(visit.is_empty());
    }

    #[test]
    fn only_verified_absence_discards_a_parked_answer_during_a_moving_scan() {
        let mut retained = Retained::default();
        let saved = partial();
        let key = saved.key.clone();
        let request = saved.request.clone();
        let answers = saved.answers.clone();
        retained.questions.keep(saved);
        let protected = retained.protected_sessions(&key.peer, &key.epoch, Some("other"));
        assert_eq!(protected, ["other", key.session.as_str()]);
        let snapshot = from_value(json!({
            "epoch":key.epoch, "sequence":4, "projects":[], "sessions":[],
            "providerUpdates":{"checksEnabled":false,"entries":[],"manualCommands":[]}
        }))
        .unwrap();
        retained
            .questions
            .reconcile_overview(&snapshot, Some(&protected[..1]));
        retained
            .questions
            .reconcile(&key, Some("turn"), std::slice::from_ref(&request));
        assert_eq!(retained.questions.take(&key, &request), answers);
        for checked in [Some(protected.as_slice()), None] {
            retained.questions.keep(partial());
            retained.questions.reconcile_overview(&snapshot, checked);
            assert!(retained.is_empty());
        }
    }

    #[test]
    fn changed_or_finished_requests_cannot_recover_an_earlier_answer() {
        for case in 0..9 {
            let mut pool = Retained::default();
            let saved = partial();
            let mut key = saved.key.clone();
            let mut pending = vec![saved.request.clone()];
            let mut working = Some("turn");
            pool.questions.keep(saved);
            assert!(!pool.is_empty());
            match case {
                0 => pending[0].question.as_mut().unwrap().questions[0]
                    .prompt
                    .push('?'),
                1 => pending[0].response_submitted = true,
                2 => pending[0].status = RequestStatus::Resolved,
                3 => pending[0].uncertain = true,
                4 => pending[0].question.as_mut().unwrap().answers = Some(vec![]),
                5 => working = None,
                6 => working = Some("next"),
                7 => key.epoch = "next".into(),
                _ => pending.clear(),
            }
            assert_eq!(pool.questions.reconcile(&key, working, &pending), None);
            assert!(pool.is_empty());
        }
    }

    #[test]
    fn losing_respond_permission_discards_parked_answers() {
        let mut status = status("account", "host", "grant", &["read", "respond"]);
        status.client.origin = Some("server".into());
        let mut saved = partial();
        saved.key.peer = status.devices().pop().unwrap().peer.unwrap();
        let mut pool = Retained::default();
        pool.questions.keep(saved);
        assert!(!pool.is_empty());
        status.client.snapshot.as_mut().unwrap().bindings[0]
            .scopes
            .pop();
        pool.reconcile(&crate::remote::Directory::read(&status.client, None).unwrap());
        assert!(pool.is_empty());
    }
}
