//! Convert each retention choice to its matching settings operation.
use bytebite_code_contracts::{Command, INACTIVITY_ARCHIVE_SETTING_KEY as INACTIVE, Setting};
use serde_json::json;

pub fn period_command(key: &'static str, days: Option<u32>) -> Command {
    let command_id = uuid::Uuid::new_v4().to_string();
    match (key, days) {
        (INACTIVE, _) => Command::SetInactivityArchive { command_id, days },
        (_, Some(days)) => Command::SaveSetting {
            command_id,
            setting: Setting {
                key: key.into(),
                value: json!(days),
            },
        },
        (_, None) => Command::ClearSetting {
            command_id,
            key: key.into(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::ARCHIVE_RETENTION_SETTING_KEY as ARCHIVED;
    use bytebite_code_engine::Engine;
    const OUTPUT: &str = "general.deleteOutputAfterDays";
    #[tokio::test]
    async fn the_engine_applies_each_period_independently_and_off_removes_only_its_setting() {
        let root = tempfile::tempdir().unwrap();
        let engine = Engine::new(
            root.path().to_owned(),
            std::sync::Arc::new(bytebite_code_codex::CodexProvider::new(
                root.path().join("unused"),
            )),
        );
        for (key, days) in [
            (INACTIVE, Some(7)),
            (ARCHIVED, Some(20)),
            (OUTPUT, Some(90)),
            (ARCHIVED, None),
        ] {
            assert!(engine.dispatch(period_command(key, days)).accepted);
        }
        let saved = engine.read_settings().unwrap();
        let read = |key: &str| {
            saved
                .settings
                .iter()
                .find(|s| s.key == key)
                .and_then(|s| s.value.as_u64())
        };
        assert_eq!(read(INACTIVE), Some(7));
        assert_eq!(read(ARCHIVED), None);
        assert_eq!(read(OUTPUT), Some(90));
        // Repeating the same decision must not re-enable deletion after
        // Off. These two settings have separate reviews even at equal days.
        let epoch = engine.subscribe().snapshot.epoch;
        for key in [ARCHIVED, OUTPUT] {
            let target = bytebite_code_engine::LocalTarget::retention(&epoch, key, None);
            assert!(engine.dispatch(period_command(key, None)).accepted);
            assert!(
                engine
                    .dispatch_current(period_command(key, Some(7)), &target)
                    .accepted
            );
            let extension = bytebite_code_engine::LocalTarget::retention(&epoch, key, Some(7));
            assert!(engine.dispatch(period_command(key, None)).accepted);
            let stale = engine.dispatch_current(period_command(key, Some(30)), &extension);
            assert!(!stale.accepted);
            assert!(
                !engine
                    .read_settings()
                    .unwrap()
                    .settings
                    .iter()
                    .any(|s| s.key == key)
            );
        }
        engine.shutdown().await;
    }
}
