//! Only this client may mint a pending message or interpret a receipt.
//! Publication remains deferred until the window checks visit and unsaved work.
use super::{Choice, Draft, DraftKey, Peer, Remote, SessionView, attachments, queue};
use bytebite_code_contracts::{
    ApprovalRequest, RemoteAgentCall as Call, RemoteAgentReply as Reply, RemoteScope as Scope,
    RemoteSendStatus, TurnStatus,
};

#[derive(Clone, PartialEq, Eq)]
pub enum Outcome {
    Accepted(Option<String>),
    Refused,
    NotSent,
    UploadStopped,
    Unknown,
}

fn receipt(reply: Reply, expected: &str, session: &str, starting: bool) -> Outcome {
    let Reply::Receipt {
        intent_id,
        status,
        session_id,
        ..
    } = reply
    else {
        return Outcome::Unknown;
    };
    if intent_id != expected || (!starting && session_id.as_deref().is_some_and(|id| id != session))
    {
        return Outcome::Unknown;
    }
    match status {
        RemoteSendStatus::Admitted | RemoteSendStatus::Queued => {
            if starting {
                match session_id {
                    Some(id)
                        if matches!(status, RemoteSendStatus::Admitted)
                            && !id.trim().is_empty()
                            && id != session =>
                    {
                        Outcome::Accepted(Some(id))
                    }
                    _ => Outcome::Unknown,
                }
            } else if session_id.as_deref() == Some(session) {
                Outcome::Accepted(None)
            } else {
                Outcome::Unknown
            }
        }
        RemoteSendStatus::Refused | RemoteSendStatus::ClosedUnseen => Outcome::Refused,
        _ => Outcome::Unknown,
    }
}

pub fn matches_review(view: &SessionView, call: &Call, reviewed: Option<&ApprovalRequest>) -> bool {
    let control = &view.control;
    if call.session_id() != Some(control.session_id.as_str()) || control.summary.archive.is_some() {
        return false;
    }
    let working = |id: &String| {
        control
            .latest_turn
            .as_ref()
            .is_some_and(|t| &t.id == id && t.status == TurnStatus::Working)
    };
    match call {
        Call::Start { revision, .. } => view.template.is_some() && revision == &view.revision,
        Call::Send { revision, .. } => revision == &view.revision,
        Call::SetModel {
            revision,
            selection,
            ..
        } => revision == &view.revision && selection.provider == control.summary.provider,
        Call::Stop { turn_id, .. } => working(turn_id),
        Call::QueueAction {
            revision, action, ..
        } => revision == &view.revision && queue::allowed(view, action),
        Call::Approve {
            turn_id,
            request_id,
            ..
        }
        | Call::Answer {
            turn_id,
            request_id,
            ..
        } => {
            working(turn_id)
                && reviewed.is_some_and(|r| {
                    &r.turn_id == turn_id
                        && &r.id == request_id
                        && crate::answers::actionable(r)
                        && control.pending_requests.contains(r)
                })
        }
        _ => false,
    }
}

struct Action {
    key: DraftKey,
    revision: String,
    request: Option<ApprovalRequest>,
    call: Call,
    intent: Option<String>,
    upload: Option<(attachments::Upload, Vec<attachments::Attachment>)>,
}

impl Action {
    async fn run(mut self, remote: Remote) -> Outcome {
        let peer = &self.key.peer;
        let checking = matches!(self.call, Call::Receipt { .. });
        let skipped = || {
            if checking {
                Outcome::Unknown
            } else {
                Outcome::NotSent
            }
        };
        if !peer.permits(self.call.scope()) || remote.cursor(peer).await.is_err() {
            return skipped();
        }
        if !checking {
            let Ok(now) = remote
                .control(peer, &self.key.session, &self.key.epoch)
                .await
            else {
                return Outcome::NotSent;
            };
            if now.control.epoch != self.key.epoch
                || self.revision != now.revision
                || !matches_review(&now, &self.call, self.request.as_ref())
                || !remote
                    .confirm_target(peer, &now, &self.call, self.upload.is_some())
                    .await
            {
                return Outcome::NotSent;
            }
        }
        if let Some((upload, files)) = self.upload.take() {
            let Some(intent) = self.intent.as_deref() else {
                return Outcome::NotSent;
            };
            if !peer.manage() || checking {
                return Outcome::NotSent;
            }
            let ready = async {
                let manifest = upload.stage(&remote, &self.key, intent, &files).await?;
                remote.cursor(peer).await.ok()?;
                let current = remote
                    .control(peer, &self.key.session, &self.key.epoch)
                    .await
                    .ok()?;
                if current.revision != self.revision
                    || !matches_review(&current, &self.call, None)
                    || !remote
                        .confirm_target(peer, &current, &self.call, true)
                        .await
                    || !upload.admit()
                {
                    return None;
                }
                Some(manifest)
            }
            .await;
            let Some(manifest) = ready else {
                if remote.cursor(peer).await.is_ok() {
                    let _ = remote
                        .agent(
                            peer,
                            Call::CloseUnseen {
                                intent_id: intent.to_owned(),
                            },
                        )
                        .await;
                }
                return Outcome::UploadStopped;
            };
            match &mut self.call {
                Call::Send { files, .. } | Call::Start { files, .. } => *files = Some(manifest),
                _ => return Outcome::NotSent,
            }
        }
        let Ok(mut reply) = remote.agent(peer, self.call).await else {
            return Outcome::Unknown;
        };
        let Some(intent_id) = self.intent else {
            return if matches!(reply, Reply::Accepted) {
                Outcome::Accepted(None)
            } else {
                Outcome::Unknown
            };
        };
        // An explicit receipt check may seal a never-admitted intent. It
        // cannot send the message or make a second attempt on its behalf.
        if checking
            && matches!(&reply,Reply::Receipt {intent_id:id, status:RemoteSendStatus::Uncertain,..} if *id == intent_id)
        {
            let Ok(closed) = remote
                .agent(
                    peer,
                    Call::CloseUnseen {
                        intent_id: intent_id.clone(),
                    },
                )
                .await
            else {
                return Outcome::Unknown;
            };
            reply = closed;
        }
        receipt(reply, &intent_id, &self.key.session, self.key.starting)
    }
}

const UNAVAILABLE: &str = "Check the selected computer and its access before continuing.";

pub struct Submission {
    remote: Remote,
    action: Action,
    held: bool,
}

pub struct Completion {
    remote: Remote,
    key: DraftKey,
    intent: Option<String>,
    held: bool,
    outcome: Outcome,
}

impl Submission {
    pub fn intent(&self) -> Option<&str> {
        self.action.intent.as_deref()
    }

    pub fn upload(&self) -> Option<attachments::Upload> {
        self.action
            .upload
            .as_ref()
            .map(|(transfer, _)| transfer.clone())
    }

    pub async fn run(self) -> Completion {
        let key = self.action.key.clone();
        let intent = self.action.intent.clone();
        let outcome = self.action.run(self.remote.clone()).await;
        Completion {
            remote: self.remote,
            key,
            intent,
            held: self.held,
            outcome,
        }
    }
}

impl Completion {
    pub fn outcome(&self) -> &Outcome {
        &self.outcome
    }

    /// Consume the sealed result. A caller cannot choose a draft, substitute
    /// a different intent or supply its own acceptance bit.
    pub fn publish(self) -> Result<(), &'static str> {
        let intent = self.intent.as_deref().ok_or(UNAVAILABLE)?;
        let accepted = match self.outcome {
            Outcome::Accepted(_) => true,
            Outcome::Refused => false,
            Outcome::NotSent | Outcome::UploadStopped if !self.held => false,
            _ => return Err(UNAVAILABLE),
        };
        self.remote.require_draft_grant(&self.key.peer)?;
        if self.held {
            self.remote.drafts.settle_aside(&self.key, intent, accepted)
        } else {
            self.remote.drafts.settle(&self.key, intent, accepted)
        }
    }
}

impl Remote {
    pub async fn stop_peer_turn(&self, key: &DraftKey, turn_id: &str) -> Option<Reply> {
        if !key.peer.permits(Scope::Operate) {
            return None;
        }
        self.cursor(&key.peer).await.ok()?;
        let current = self
            .control(&key.peer, &key.session, &key.epoch)
            .await
            .ok()?;
        let latest = current.control.latest_turn.as_ref()?;
        if current.control.epoch != key.epoch
            || current.control.session_id != key.session
            || latest.session_id != key.session
            || current.control.summary.archive.is_some()
            || latest.id != turn_id
            || latest.status != TurnStatus::Working
        {
            return None;
        }
        self.agent(
            &key.peer,
            Call::Stop {
                session_id: key.session.clone(),
                turn_id: turn_id.to_owned(),
            },
        )
        .await
        .ok()
    }

    pub(super) fn require_draft_grant(&self, peer: &Peer) -> Result<(), &'static str> {
        // Retention tolerates a temporary loss of presence, never an account,
        // grant or scope change. All network requests recheck the live route.
        (peer.permits(Scope::Operate)
            && self
                .drafts
                .directory
                .borrow()
                .as_ref()
                .is_some_and(|d| d.retains_read_grant(peer)))
        .then_some(())
        .ok_or(UNAVAILABLE)
    }

    pub fn composer_draft(&self, key: &DraftKey) -> Result<Draft, &'static str> {
        self.require_draft_grant(&key.peer)?;
        self.drafts.load(key)
    }

    pub fn edit_composer(&self, key: &DraftKey, draft: &Draft) -> Result<(), &'static str> {
        self.require_draft_grant(&key.peer)?;
        // A locked draft is never editable, even from an older view.
        self.drafts.edit(key, draft)
    }

    pub fn deliveries(
        &self,
        peer: &Peer,
        epoch: &str,
    ) -> Result<Vec<(DraftKey, String, bool)>, &'static str> {
        self.require_draft_grant(peer)?;
        self.drafts.deliveries(peer, epoch)
    }

    pub fn held_message(&self, key: &DraftKey, intent: &str) -> Result<String, &'static str> {
        self.require_draft_grant(&key.peer)?;
        self.drafts.held_text(key, intent)
    }

    pub fn set_aside(&self, key: &DraftKey, intent: &str) -> Result<(), &'static str> {
        self.require_draft_grant(&key.peer)?;
        self.drafts.set_aside(key, intent)
    }

    pub fn check_delivery(
        &self,
        key: &DraftKey,
        intent: &str,
        held: bool,
    ) -> Result<Submission, &'static str> {
        if !self
            .deliveries(&key.peer, &key.epoch)?
            .iter()
            .any(|(row, token, aside)| row == key && token == intent && *aside == held)
        {
            return Err(UNAVAILABLE);
        }
        Ok(Submission {
            remote: self.clone(),
            held,
            action: Action {
                key: key.clone(),
                revision: String::new(),
                request: None,
                call: Call::Receipt {
                    intent_id: intent.into(),
                },
                intent: Some(intent.into()),
                upload: None,
            },
        })
    }

    /// Reserve the exact reviewed composer bytes. No caller-provided intent
    /// or staged manifest ever reaches a send.
    pub fn prepare_message(
        &self,
        key: &DraftKey,
        revision: &str,
        draft: &Draft,
        files: &[attachments::Attachment],
        queue: bool,
    ) -> Result<Submission, &'static str> {
        self.require_draft_grant(&key.peer)?;
        if key.session.is_empty()
            || key.epoch.is_empty()
            || revision.is_empty()
            || (draft.text.trim().is_empty() && files.is_empty())
            || draft.text.len() > 65536
            || draft.pending.is_some()
            || draft.attachment_set.is_some() != !files.is_empty()
            || (!files.is_empty() && !key.peer.manage())
        {
            return Err(UNAVAILABLE);
        }
        let intent = uuid::Uuid::new_v4().to_string();
        let call = if key.starting {
            let review = draft.template_revision.as_deref();
            let choice = Choice::read(review);
            match &choice {
                Some(c) if key.peer.manage() && c.revision == revision => {}
                None if review == Some(revision) => {}
                _ => return Err(UNAVAILABLE),
            }
            Call::Start {
                session_id: key.session.clone(),
                revision: revision.into(),
                intent_id: intent.clone(),
                text: draft.text.clone(),
                selection: choice.as_ref().map(|c| c.selection.clone()),
                harness_revision: choice.and_then(|c| c.harness),
                files: None,
            }
        } else {
            Call::Send {
                session_id: key.session.clone(),
                revision: revision.into(),
                intent_id: intent.clone(),
                text: draft.text.clone(),
                queue,
                files: None,
            }
        };
        self.drafts.reserve(key, draft, &intent)?;
        Ok(Submission {
            remote: self.clone(),
            held: false,
            action: Action {
                key: key.clone(),
                revision: revision.into(),
                request: None,
                call,
                intent: Some(intent),
                upload: (!files.is_empty())
                    .then(|| (attachments::Upload::default(), files.to_vec())),
            },
        })
    }

    pub fn reviewed_action(
        &self,
        key: &DraftKey,
        revision: &str,
        request: Option<ApprovalRequest>,
        mut call: Call,
    ) -> Result<Submission, &'static str> {
        if call.session_id() != Some(key.session.as_str())
            || !key.peer.permits(call.scope())
            || (call.requires_session_controls() && !key.peer.manage())
            || (matches!(call, Call::SetModel { .. })
                && (key.starting || !key.peer.configure_models()))
        {
            return Err(UNAVAILABLE);
        }
        match &mut call {
            Call::QueueAction { intent_id, .. } | Call::SetModel { intent_id, .. } => {
                *intent_id = uuid::Uuid::new_v4().to_string();
            }
            Call::Approve { option_id, .. } => {
                let Some(reviewed) = request.as_ref() else {
                    return Err(UNAVAILABLE);
                };
                let mut choices = reviewed.options.iter().filter(|o| o.id == *option_id);
                if key.starting
                    || reviewed.question.is_some()
                    || option_id.is_empty()
                    || choices.next().is_none_or(|o| o.kind.is_none())
                    || choices.next().is_some()
                {
                    return Err(UNAVAILABLE);
                }
            }
            Call::Answer { answers, .. } => {
                let Some(prompt) = request.as_ref().and_then(|r| r.question.as_ref()) else {
                    return Err(UNAVAILABLE);
                };
                if key.starting
                    || prompt.questions.is_empty()
                    || prompt.questions.len() > 128
                    || answers.len() != prompt.questions.len()
                    || !prompt
                        .questions
                        .iter()
                        .zip(answers.iter())
                        .all(|(q, a)| crate::answers::valid_answer(q, a))
                {
                    return Err(UNAVAILABLE);
                }
            }
            _ => return Err(UNAVAILABLE),
        }
        Ok(Submission {
            remote: self.clone(),
            held: false,
            action: Action {
                key: key.clone(),
                revision: revision.into(),
                request,
                call,
                intent: None,
                upload: None,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Outcome, RemoteSendStatus, Reply, receipt};

    #[::core::prelude::v1::test]
    fn an_expired_or_unresolved_receipt_never_unlocks_a_send() {
        for status in [
            RemoteSendStatus::Expired,
            RemoteSendStatus::Uncertain,
            RemoteSendStatus::Conflict,
        ] {
            let reply = Reply::Receipt {
                intent_id: "original".into(),
                status,
                session_id: Some("here".into()),
                turn_id: None,
            };
            assert!(matches!(
                receipt(reply, "original", "here", false),
                Outcome::Unknown
            ));
        }
    }

    #[::core::prelude::v1::test]
    fn a_different_receipt_or_target_never_clears_an_unconfirmed_draft() {
        let acknowledged = |id: &str, session: Option<&str>| Reply::Receipt {
            intent_id: id.into(),
            status: RemoteSendStatus::Admitted,
            session_id: session.map(str::to_string),
            turn_id: None,
        };
        assert!(matches!(
            receipt(acknowledged("old", Some("here")), "new", "here", false),
            Outcome::Unknown
        ));
        assert!(matches!(
            receipt(acknowledged("new", Some("there")), "new", "here", false),
            Outcome::Unknown
        ));
        assert!(matches!(
            receipt(acknowledged("new", None), "new", "here", false),
            Outcome::Unknown
        ));
        assert!(matches!(
            receipt(acknowledged("new", None), "new", "here", true),
            Outcome::Unknown
        ));
        assert!(
            matches!(receipt(acknowledged("new",Some("created")),"new","here",true),Outcome::Accepted(Some(id)) if id == "created")
        );
        let queued = |session: &str| Reply::Receipt {
            intent_id: "new".into(),
            status: RemoteSendStatus::Queued,
            session_id: Some(session.into()),
            turn_id: None,
        };
        assert!(matches!(
            receipt(queued("created"), "new", "here", true),
            Outcome::Unknown
        ));
        assert!(matches!(
            receipt(queued("here"), "new", "here", false),
            Outcome::Accepted(None)
        ));
        assert!(matches!(
            receipt(acknowledged("new", Some("here")), "new", "here", false),
            Outcome::Accepted(None)
        ));
    }
}
