//! Remote queue actions address one waiting entry. The host supplies identity,
//! revision, authority and any derived Turn/provider fields; a peer never sends
//! an engine command or asks to preserve or replace host metadata.
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum RemoteQueueAction {
    /// Replace a complete, ordinary queued message. `expected_text` fences a
    /// concurrent desktop edit; attachments and Skills stay untouched and are
    /// refused by the host when present.
    Edit {
        entry_id: String,
        expected_text: String,
        text: String,
    },
    /// Remove a complete, ordinary queued message that is still this entry.
    Remove {
        entry_id: String,
        expected_text: String,
    },
    /// Resume a paused queue.
    Resume,
    /// Steer a complete, ordinary queued message into the host's current
    /// steerable Turn. The host derives the Turn and provider instance.
    Steer {
        entry_id: String,
        expected_text: String,
    },
}

pub(crate) fn declarations(config: &ts_rs::Config) -> Vec<String> {
    vec![RemoteQueueAction::decl(config)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_actions_use_compact_tagged_wire_names_and_refuse_unknown_fields() {
        let edit = RemoteQueueAction::Edit {
            entry_id: "entry".into(),
            expected_text: "before".into(),
            text: "after".into(),
        };
        assert_eq!(
            serde_json::to_value(&edit).unwrap(),
            serde_json::json!({
                "kind": "edit",
                "entryId": "entry",
                "expectedText": "before",
                "text": "after"
            })
        );
        assert_eq!(
            serde_json::to_value(RemoteQueueAction::Resume).unwrap(),
            serde_json::json!({"kind": "resume"})
        );
        let remove: RemoteQueueAction = serde_json::from_value(serde_json::json!({
            "kind": "remove",
            "entryId": "entry",
            "expectedText": "before"
        }))
        .unwrap();
        assert!(matches!(remove, RemoteQueueAction::Remove { .. }));
        let steer: RemoteQueueAction = serde_json::from_value(serde_json::json!({
            "kind": "steer",
            "entryId": "entry",
            "expectedText": "before"
        }))
        .unwrap();
        assert!(matches!(steer, RemoteQueueAction::Steer { .. }));
        assert!(
            serde_json::from_value::<RemoteQueueAction>(serde_json::json!({
                "kind": "edit",
                "entryId": "entry",
                "expectedText": "before",
                "text": "after",
                "command": {"kind": "deleteSession"}
            }))
            .is_err()
        );
        assert!(
            serde_json::from_value::<RemoteQueueAction>(serde_json::json!({
                "kind": "run",
                "command": "anything"
            }))
            .is_err()
        );
    }
}
