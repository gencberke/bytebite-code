use bytebite_code_contracts::{InteractionMode, WorkModes};

pub(crate) const FULL_ACCESS: &str = "full-access";
pub(crate) const MANUAL: &str = "manual";
pub(crate) const NATIVE_MODE: &str = "build";

/// OpenCode reads permission rules at launch. A process cannot switch modes.
pub(crate) fn manual(modes: Option<&WorkModes>) -> Result<bool, String> {
    match modes {
        None => Ok(false),
        Some(modes) if modes.interaction_mode == InteractionMode::Default => {
            match modes.runtime_mode.as_str() {
                FULL_ACCESS => Ok(false),
                MANUAL => Ok(true),
                _ => Err("Unsupported OpenCode permission mode".into()),
            }
        }
        Some(_) => Err("OpenCode does not support Plan".into()),
    }
}
