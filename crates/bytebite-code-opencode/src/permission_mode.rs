use bytebite_code_contracts::{InteractionMode, PermissionLevel, WorkModes};

pub(crate) const FULL_ACCESS: &str = "full-access";
pub(crate) const NATIVE_MODE: &str = "build";

/// OpenCode reads permission rules at launch. A process cannot switch modes.
pub(crate) fn selected(modes: Option<&WorkModes>) -> Result<PermissionLevel, String> {
    match modes {
        None => Ok(PermissionLevel::FullAccess),
        Some(modes) if modes.interaction_mode == InteractionMode::Default => {
            match modes.runtime_mode.as_str() {
                FULL_ACCESS => Ok(PermissionLevel::FullAccess),
                "manual" => Ok(PermissionLevel::ApprovalRequired),
                "read-only" => Ok(PermissionLevel::ReadOnly),
                _ => Err("Unsupported OpenCode permission mode".into()),
            }
        }
        Some(_) => Err("OpenCode does not support Plan".into()),
    }
}
