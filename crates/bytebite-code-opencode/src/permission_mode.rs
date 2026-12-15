use bytebite_code_contracts::{InteractionMode, WorkModes};

/// The one permission mode OpenCode offers: Full access, without Plan (owner,
/// 2026-12-07, D-76). OpenCode has no permission modes of its own; launched
/// without the app's rules, its own policy and the user's rules apply, and
/// the adapter allows once each approval that still arrives.
pub(crate) const FULL_ACCESS: &str = "full-access";

/// The value of OpenCode's `mode` setting, its agent. It is set on every
/// launch, so a conversation last run in `plan` never stays there.
pub(crate) const NATIVE_MODE: &str = "build";

/// Refuse work modes OpenCode does not offer. None is the catalog's default,
/// Full access.
pub(crate) fn check(modes: Option<&WorkModes>) -> Result<(), String> {
    match modes {
        None => Ok(()),
        Some(modes)
            if modes.runtime_mode == FULL_ACCESS
                && modes.interaction_mode == InteractionMode::Default =>
        {
            Ok(())
        }
        Some(_) => Err("OpenCode offers only Full access".into()),
    }
}
