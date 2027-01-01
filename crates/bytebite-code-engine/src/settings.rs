//! Saving and clearing one setting. A key with an owner is validated by it.

use super::command_decision::{Decision, Refused};
use super::{
    State, default_runtime_mode, hidden_models, history_output_retention, provider_maintenance,
    provider_profiles, restart_continuation, session_archive, session_title,
};
use bytebite_code_contracts::{
    ARCHIVE_RETENTION_SETTING_KEY, EntityUpdate, INACTIVITY_ARCHIVE_SETTING_KEY, Setting,
    TITLE_MODEL_SETTING_KEY,
};

fn accepts(key: &str) -> Result<(), Refused> {
    if provider_profiles::owns_setting(key) {
        return Err("Providers require a provider command".into());
    }
    if key.trim().is_empty() {
        return Err("Setting key must not be empty".into());
    }
    Ok(())
}

impl State {
    pub(super) fn save_setting(&self, setting: Setting) -> Result<Decision, Refused> {
        accepts(&setting.key)?;
        let changed = self.settings.get(&setting.key) != Some(&setting);
        match setting.key.as_str() {
            provider_maintenance::CHECKS_SETTING if !setting.value.is_boolean() => {
                return Err("Provider update checks require a boolean setting".into());
            }
            restart_continuation::SETTING if !setting.value.is_boolean() => {
                return Err("Automatic continuation requires a boolean setting".into());
            }
            default_runtime_mode::SETTING_KEY => default_runtime_mode::validate(&setting)?,
            INACTIVITY_ARCHIVE_SETTING_KEY | ARCHIVE_RETENTION_SETTING_KEY => {
                session_archive::validate_archive_setting(&setting)?;
            }
            history_output_retention::KEY
                if history_output_retention::period(&setting.value).is_none() =>
            {
                return Err("Choose 7, 14, 30 or 90 days".into());
            }
            key if hidden_models::owns_setting(key) => hidden_models::validate(&setting)?,
            TITLE_MODEL_SETTING_KEY if changed => {
                session_title::validate_title_setting(self, &setting)?;
            }
            _ => {}
        }
        let mut changes = vec![];
        if changed {
            if setting.key == default_runtime_mode::SETTING_KEY {
                default_runtime_mode::follow(self, &mut changes, Some(&setting));
            }
            changes.push(EntityUpdate::SettingChanged { setting });
        }
        Ok(Decision {
            changes,
            ..Default::default()
        })
    }

    pub(super) fn clear_setting(&self, key: String) -> Result<Decision, Refused> {
        accepts(&key)?;
        let mut changes = vec![];
        if self.settings.contains_key(&key) {
            if key == default_runtime_mode::SETTING_KEY {
                default_runtime_mode::follow(self, &mut changes, None);
            }
            changes.push(EntityUpdate::SettingRemoved { key });
        }
        Ok(Decision {
            changes,
            ..Default::default()
        })
    }
}
