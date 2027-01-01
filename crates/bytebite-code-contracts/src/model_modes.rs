//! What a model can do beyond its effort (D-106). Every mode spends more of
//! the user's allowance, so each is off until the user turns it on.
use serde::{Deserialize, Deserializer, Serialize};
use ts_rs::TS;

/// The effort Codex reports for work that runs on by itself. It is an effort
/// value, yet like a mode it is never a default or a remembered choice.
pub const PERSISTENT_EFFORT: &str = "persistent";

/// The effort a model starts with when nobody named one: its own default, or
/// one that it offers when that is Persistent. None when it has no other.
pub fn automatic_effort<'a>(default: Option<&'a str>, offered: &'a [String]) -> Option<&'a str> {
    let allowed = |effort: &&str| !effort.is_empty() && *effort != PERSISTENT_EFFORT;
    let offered = || offered.iter().map(String::as_str).filter(allowed);
    default
        .filter(allowed)
        .or_else(|| offered().find(|effort| *effort == "medium"))
        .or_else(|| offered().next())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ModelMode {
    /// Claude Code plans a workflow of several agents for each large task.
    Ultracode,
    /// Codex answers faster at a higher usage rate.
    Fast,
}

impl ModelMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ultracode => "Ultracode",
            Self::Fast => "Fast",
        }
    }

    /// What the mode costs, as its tooltip says it.
    pub fn cost(self) -> &'static str {
        match self {
            Self::Ultracode => "Runs several agents on big tasks. Uses more tokens.",
            Self::Fast => "Quicker replies for 2 to 2.5 times the usage.",
        }
    }
}

/// Reads the modes this version knows. One from a newer version counts as off
/// instead of making the whole selection unreadable.
pub(crate) fn known_modes<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<ModelMode>, D::Error> {
    let mut modes = Vec::new();
    for name in Vec::<String>::deserialize(deserializer)? {
        if let Ok(mode) = ModelMode::deserialize(serde_json::Value::String(name))
            && !modes.contains(&mode)
        {
            modes.push(mode);
        }
    }
    Ok(modes)
}

#[cfg(test)]
mod tests {
    use crate::{ModelMode, ModelSelection, automatic_effort};
    use serde_json::json;

    #[test]
    fn persistent_is_never_picked_by_itself() {
        let offered = |names: &[&str]| names.iter().map(|name| (*name).into()).collect::<Vec<_>>();
        let pick =
            |default, names: &[&str]| automatic_effort(default, &offered(names)).map(str::to_owned);
        let all = ["persistent", "low", "medium"];
        assert_eq!(pick(Some("low"), &all).as_deref(), Some("low"));
        assert_eq!(pick(Some("persistent"), &all).as_deref(), Some("medium"));
        assert_eq!(pick(None, &all[..2]).as_deref(), Some("low"));
        assert_eq!(pick(Some("persistent"), &all[..1]), None);
    }

    #[test]
    fn a_selection_without_modes_reads_and_writes_as_before() {
        let old = json!({"provider": "Codex", "model": "m", "effort": "high"});
        let selection: ModelSelection = serde_json::from_value(old.clone()).unwrap();
        assert!(selection.modes.is_empty());
        assert_eq!(serde_json::to_value(&selection).unwrap(), old);
    }

    #[test]
    fn a_mode_from_a_newer_version_counts_as_off() {
        let selection: ModelSelection = serde_json::from_value(json!({
            "provider": "Codex", "model": "m", "effort": null, "modes": ["warp", "fast", "fast"]
        }))
        .unwrap();
        assert_eq!(selection.modes, [ModelMode::Fast]);
    }
}
