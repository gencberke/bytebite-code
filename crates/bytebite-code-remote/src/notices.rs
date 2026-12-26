//! A browser receives opaque, short-lived references. Session identity stays
//! on the host and is resolved only inside the approved device's connection.
use bytebite_code_contracts::{
    EngineUpdate, RemoteDirectoryCall, RemoteGrant, RemotePushCategory as Category, TurnStatus,
};
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

pub struct Notice {
    session: String,
    key: String,
    category: Category,
}

pub fn identify(update: &EngineUpdate) -> Option<Notice> {
    let (session, item, category) = match update {
        EngineUpdate::RequestChanged {
            session_id,
            request: Some(r),
            ..
        } if r.selected_option.is_none()
            && !r.response_submitted
            && !r.uncertain
            && r.question.as_ref().is_none_or(|q| q.answers.is_none()) =>
        {
            (
                session_id,
                &r.id,
                if r.question.is_some() {
                    Category::Question
                } else {
                    Category::Approval
                },
            )
        }
        EngineUpdate::TurnChanged { session_id, turn } => {
            let category = match turn.status {
                TurnStatus::Completed => Category::Completion,
                TurnStatus::Failed if turn.limit.is_some() => Category::Limit,
                TurnStatus::Failed => Category::Failure,
                _ => return None,
            };
            (session_id, &turn.id, category)
        }
        _ => return None,
    };
    Some(Notice {
        session: session.clone(),
        key: format!("{category:?}:{session}:{item}"),
        category,
    })
}

struct Entry {
    event_id: String,
    reference: String,
    grant_id: String,
    session: String,
    created: Instant,
}

#[derive(Default)]
pub struct Addresses(VecDeque<Entry>);
const LIFETIME: Duration = Duration::from_secs(24 * 60 * 60);

impl Addresses {
    pub fn insert(&mut self, notice: &Notice, grant: &RemoteGrant) -> Option<RemoteDirectoryCall> {
        let event_id = hex::encode(Sha256::digest(format!(
            "{}:{}",
            grant.request_id, notice.key
        )));
        self.0.retain(|e| e.created.elapsed() < LIFETIME);
        if self.0.iter().any(|e| e.event_id == event_id) {
            return None;
        }
        if self.0.len() >= 2048 {
            self.0.pop_front();
        }
        let reference = uuid::Uuid::new_v4().simple().to_string();
        self.0.push_back(Entry {
            event_id: event_id.clone(),
            reference: reference.clone(),
            grant_id: grant.request_id.clone(),
            session: notice.session.clone(),
            created: Instant::now(),
        });
        Some(RemoteDirectoryCall::Notify {
            client_id: grant.client_id.clone(),
            reference,
            category: notice.category,
            event_id,
        })
    }
    pub fn resolve(&self, reference: &str, grant: &str) -> Option<String> {
        self.0
            .iter()
            .find(|entry| {
                entry.grant_id == grant
                    && entry.reference == reference
                    && entry.created.elapsed() < LIFETIME
            })
            .map(|entry| entry.session.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_notice_only_navigates_the_current_grant_and_deduplicates() {
        let mut addresses = Addresses::default();
        let grant = RemoteGrant {
            client_id: "phone".into(),
            request_id: "once".into(),
            label: "Phone".into(),
            scopes: vec![],
        };
        let notice = Notice {
            session: "private-session-name".into(),
            key: "approval:private-session-name:2".into(),
            category: Category::Approval,
        };
        let call = addresses.insert(&notice, &grant).unwrap();
        assert!(
            !serde_json::to_string(&call)
                .unwrap()
                .contains("private-session-name")
        );
        let RemoteDirectoryCall::Notify { reference, .. } = call else {
            panic!()
        };
        assert_eq!(addresses.resolve(&reference, "again"), None);
        assert_eq!(
            addresses.resolve(&reference, "once"),
            Some(notice.session.clone())
        );
        assert!(addresses.insert(&notice, &grant).is_none());
    }
}
