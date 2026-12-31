//! What a command family decides under the engine lock: the outcome its receipt
//! names, what is committed with it, and what follows that commit.

use super::Effect;
use bytebite_code_contracts::EntityUpdate;

/// An accepted command.
#[derive(Default)]
pub(super) struct Decision {
    pub project_id: Option<String>,
    pub provider_profile_id: Option<String>,
    /// The Session the receipt names; `None` keeps the one the command names.
    pub session_id: Option<String>,
    pub changes: Vec<EntityUpdate>,
    pub effect: Option<Effect>,
}

/// A refused command.
pub(super) enum Refused {
    /// The receipt is saved, and the refusal settles what the command had claimed.
    Recorded {
        error: String,
        /// What the refusal itself changed, such as a draft whose folder is gone.
        changes: Vec<EntityUpdate>,
    },
}

impl From<String> for Refused {
    fn from(error: String) -> Self {
        Self::Recorded {
            error,
            changes: vec![],
        }
    }
}
impl From<&str> for Refused {
    fn from(error: &str) -> Self {
        Self::from(error.to_owned())
    }
}
