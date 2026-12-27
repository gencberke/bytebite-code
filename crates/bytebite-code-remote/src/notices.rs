//! A browser receives opaque, short-lived references. Session identity stays
//! on the host and is resolved only inside the approved device's connection.
use bytebite_code_contracts::{
    EngineUpdate, RemoteDirectoryCall, RemoteGrant, RemotePushCategory as Category, TurnStatus,
};
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    future::Future,
    time::{Duration, Instant},
};

const DELIVERY_ATTEMPTS: usize = 3;
const DELIVERY_RETRY: Duration = Duration::from_secs(1);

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

/// Deliver one notice with bounded retries. Reuse the same opaque reference and
/// event ID so a lost reply cannot create a second push.
pub(super) async fn deliver<F, Fut>(
    call: RemoteDirectoryCall,
    mut authorized: impl FnMut() -> bool,
    mut send: F,
) -> bool
where
    F: FnMut(RemoteDirectoryCall) -> Fut,
    Fut: Future<Output = Result<(), String>>,
{
    for attempt in 0..DELIVERY_ATTEMPTS {
        if !authorized() {
            return false;
        }
        match send(call.clone()).await {
            Ok(()) => return true,
            Err(message) if message == super::directory::DENIED => return false,
            Err(_) if attempt + 1 < DELIVERY_ATTEMPTS => {
                tokio::time::sleep(DELIVERY_RETRY * (1u32 << attempt)).await;
            }
            Err(_) => return false,
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::directory::OFFLINE;
    use std::cell::{Cell, RefCell};
    #[test]
    fn a_notice_only_navigates_the_current_grant_and_deduplicates() {
        let mut addresses = Addresses::default();
        let grant = RemoteGrant {
            client_id: "phone".into(),
            request_id: "once".into(),
            label: "Phone".into(),
            scopes: vec![],
            session_controls: None,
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

    fn notice_call(event: &str) -> RemoteDirectoryCall {
        RemoteDirectoryCall::Notify {
            client_id: "phone".into(),
            reference: "a".repeat(32),
            category: Category::Approval,
            event_id: format!("{event:0>64}"),
        }
    }

    #[tokio::test(start_paused = true)]
    async fn transient_failures_retry_the_same_id_within_a_bound() {
        let call = notice_call("1");
        let calls = RefCell::new(Vec::new());
        let failures = Cell::new(2);
        let started = tokio::time::Instant::now();
        let delivered = deliver(
            call.clone(),
            || true,
            |value| {
                calls
                    .borrow_mut()
                    .push(serde_json::to_value(&value).unwrap());
                let failed = failures.get() > 0;
                if failed {
                    failures.set(failures.get() - 1);
                }
                std::future::ready(if failed {
                    Err(OFFLINE.to_owned())
                } else {
                    Ok(())
                })
            },
        )
        .await;
        assert!(delivered);
        assert!(started.elapsed() >= Duration::from_secs(3));
        let calls = calls.into_inner();
        assert_eq!(calls.len(), 3);
        let first = serde_json::to_value(&call).unwrap();
        assert!(calls.iter().all(|value| value == &first));

        let exhausted = Cell::new(0);
        let delivered = deliver(
            call,
            || true,
            |_| {
                exhausted.set(exhausted.get() + 1);
                std::future::ready(Err(OFFLINE.to_owned()))
            },
        )
        .await;
        assert!(!delivered);
        assert_eq!(exhausted.get(), DELIVERY_ATTEMPTS);
    }

    #[tokio::test(start_paused = true)]
    async fn revoked_grants_and_denied_deliveries_stop_without_retrying() {
        let call = notice_call("2");
        let permitted = Cell::new(true);
        let calls = Cell::new(0);
        let delivered = deliver(
            call.clone(),
            || permitted.get(),
            |_| {
                calls.set(calls.get() + 1);
                permitted.set(false);
                std::future::ready(Err(OFFLINE.to_owned()))
            },
        )
        .await;
        assert!(!delivered);
        assert_eq!(calls.get(), 1);

        let calls = Cell::new(0);
        let delivered = deliver(
            call,
            || true,
            |_| {
                calls.set(calls.get() + 1);
                std::future::ready(Err(super::super::directory::DENIED.to_owned()))
            },
        )
        .await;
        assert!(!delivered);
        assert_eq!(calls.get(), 1);
    }
}
