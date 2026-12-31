//! A matching host reply and lineage check bind the fork to its saved ticket.
use super::{DraftKey, Remote, SessionView, forks::Ticket as ForkTicket};
use bytebite_code_contracts::{
    RemoteAgentCall as Call, RemoteAgentReply as Reply, RemoteSessionAction,
};

pub fn eligible(view: &SessionView) -> bool {
    let row = &view.control.summary;
    row.archive.is_none()
        && row.delegated_by.is_none()
        && row.remote_fork.as_ref().is_some_and(|f| f.available)
        && view.template.is_some()
        && !view.revision.is_empty()
}

#[derive(Clone, PartialEq)]
pub struct Point {
    pub key: DraftKey,
    pub turn: String,
    pub revision: String,
}

fn matches_child(source: &str, turn: &str, child: &str, lineage: Option<(&str, &str)>) -> bool {
    !child.trim().is_empty() && child != source && lineage == Some((source, turn))
}

// Only an accepted receipt with the exact intent and a distinct child
// permits the local recovery choice. No branch deletion is inferred.
#[derive(Clone, PartialEq)]
pub struct Recovery {
    key: DraftKey,
    turn: String,
    ticket: ForkTicket,
    child: String,
    pub confirming: bool,
}

impl Recovery {
    fn accepted(
        point: &Point,
        ticket: ForkTicket,
        receipt: &bytebite_code_contracts::CommandReceipt,
    ) -> Option<Self> {
        let id = receipt.session_id.as_ref()?;
        if !receipt.accepted
            || receipt.command_id != ticket.intent
            || id.trim().is_empty()
            || id == &point.key.session
        {
            return None;
        }
        Some(Self {
            key: point.key.clone(),
            turn: point.turn.clone(),
            ticket,
            child: id.clone(),
            confirming: false,
        })
    }

    pub fn key(&self) -> &DraftKey {
        &self.key
    }

    pub fn close_local(&self, remote: &Remote) -> Result<(), &'static str> {
        remote.require_draft_grant(&self.key.peer)?;
        remote
            .drafts
            .finish_fork(&self.key, &self.turn, &self.ticket)
    }

    // Re-check only the destination named by the matching receipt. This
    // does not reserve another ticket or send a second SessionAction.
    pub async fn check(mut self, remote: Remote) -> Outcome {
        self.confirming = false;
        let key = &self.key;
        if !key.peer.can_fork() || remote.cursor(&key.peer).await.is_err() {
            return Outcome::Unconfirmed;
        }
        let Ok(child) = remote.control(&key.peer, &self.child, &key.epoch).await else {
            if remote.cursor(&key.peer).await.is_err() {
                return Outcome::Unconfirmed;
            }
            return Outcome::Unavailable(self);
        };
        let lineage = child
            .control
            .summary
            .fork
            .as_ref()
            .map(|f| (f.source_id.as_str(), f.turn_id.as_str()));
        if !matches_child(&key.session, &self.turn, &self.child, lineage) {
            return Outcome::Unconfirmed;
        }
        Outcome::Confirmed(Confirmed {
            remote,
            key: self.key,
            turn: self.turn,
            ticket: self.ticket,
            child: Some(self.child),
        })
    }
}

pub enum Outcome {
    Confirmed(Confirmed),
    Unavailable(Recovery),
    Unconfirmed,
    Changed,
    Storage(&'static str),
}

impl Point {
    pub async fn create(&self, remote: Remote) -> Outcome {
        let key = &self.key;
        let peer = &key.peer;
        if !peer.can_fork() || remote.cursor(peer).await.is_err() {
            return Outcome::Changed;
        }
        let Ok(view) = remote.control(peer, &key.session, &key.epoch).await else {
            return Outcome::Changed;
        };
        if !eligible(&view) || view.revision != self.revision {
            return Outcome::Changed;
        }
        // On explicit retry, use the exact saved revision even if a new
        // epoch was reviewed. A fresh revision would create a different call.
        let ticket = match remote.drafts.reserve_fork(key, &self.turn, &self.revision) {
            Ok(ticket) => ticket,
            Err(error) => return Outcome::Storage(error),
        };
        let call = Call::SessionAction {
            session_id: key.session.clone(),
            intent_id: ticket.intent.clone(),
            action: RemoteSessionAction::Fork {
                revision: ticket.revision.clone(),
                turn_id: Some(self.turn.clone()),
            },
        };
        let Ok(Reply::SessionAction { receipt }) = remote.agent(peer, call).await else {
            return Outcome::Unconfirmed;
        };
        if !receipt.accepted
            && receipt.command_id == ticket.intent
            && receipt.session_id.as_deref() == Some(key.session.as_str())
        {
            return Outcome::Confirmed(Confirmed {
                remote,
                key: key.clone(),
                turn: self.turn.clone(),
                ticket,
                child: None,
            });
        }
        let Some(recovery) = Recovery::accepted(self, ticket, &receipt) else {
            return Outcome::Unconfirmed;
        };
        recovery.check(remote).await
    }
}

pub struct Confirmed {
    remote: Remote,
    key: DraftKey,
    turn: String,
    ticket: ForkTicket,
    child: Option<String>,
}

impl Confirmed {
    /// Retire only the exact durable ticket that produced this response.
    pub fn publish(self) -> Result<Option<String>, &'static str> {
        self.remote.require_draft_grant(&self.key.peer)?;
        self.remote
            .drafts
            .finish_fork(&self.key, &self.turn, &self.ticket)?;
        Ok(self.child)
    }
}

#[cfg(test)]
mod tests {
    use super::matches_child;
    #[test]
    fn local_recovery_requires_an_accepted_matching_receipt_with_a_distinct_child() {
        use super::{DraftKey, ForkTicket, Point, Recovery};
        let point = Point {
            key: DraftKey::test_key(),
            turn: "response".into(),
            revision: "current".into(),
        };
        let ticket = ForkTicket {
            intent: "first".into(),
            revision: "original".into(),
        };
        let mut receipt = bytebite_code_contracts::CommandReceipt {
            command_id: "first".into(),
            session_id: Some("child".into()),
            accepted: true,
            project_id: None,
            provider_profile_id: None,
            turn_id: None,
            error: None,
            archive_blocker: None,
            refusal: None,
        };
        let recover = |r: &bytebite_code_contracts::CommandReceipt| {
            Recovery::accepted(&point, ticket.clone(), r)
        };
        let saved = recover(&receipt).unwrap();
        assert_eq!(saved.turn, point.turn);
        assert_eq!(saved.ticket.revision, "original");
        assert!(!saved.confirming);
        receipt.accepted = false;
        assert!(recover(&receipt).is_none());
        receipt.accepted = true;
        receipt.command_id = "wrong".into();
        assert!(recover(&receipt).is_none());
        receipt.command_id = "first".into();
        for child in [None, Some(String::new()), Some(point.key.session.clone())] {
            receipt.session_id = child;
            assert!(recover(&receipt).is_none());
        }
    }
    #[test]
    fn a_receipt_without_the_reviewed_lineage_cannot_open_a_branch() {
        assert!(matches_child("s", "t", "child", Some(("s", "t"))));
        for pair in [None, Some(("s", "other")), Some(("other", "t"))] {
            assert!(!matches_child("s", "t", "child", pair));
        }
        assert!(!matches_child("s", "t", "s", Some(("s", "t"))));
    }
}
