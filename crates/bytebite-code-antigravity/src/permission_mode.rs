use bytebite_code_contracts::{InteractionMode, WorkModes};

/// The app's permission mode for a Turn.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Mode {
    #[default]
    Manual,
    AcceptEdits,
    FullAccess,
    Plan,
}

impl Mode {
    pub(crate) fn selected(modes: Option<&WorkModes>, default: Self) -> Result<Self, String> {
        let Some(modes) = modes else {
            return Ok(default);
        };
        let execution = match modes.runtime_mode.as_str() {
            "manual" => Self::Manual,
            "accept-edits" => Self::AcceptEdits,
            "full-access" => Self::FullAccess,
            _ => return Err("Unsupported Antigravity permission mode".into()),
        };
        Ok(match modes.interaction_mode {
            InteractionMode::Default => execution,
            InteractionMode::Plan => Self::Plan,
        })
    }

    /// The value of Antigravity's `mode` setting. Full access stays in
    /// `default`, where the agent asks and the adapter answers.
    pub(crate) fn native(self) -> &'static str {
        match self {
            Self::Manual | Self::FullAccess => "default",
            Self::AcceptEdits => "accept-edits",
            Self::Plan => "plan",
        }
    }

    /// Whether the adapter allows each approval once without asking.
    pub(crate) fn answers_approvals(self) -> bool {
        self == Self::FullAccess
    }

    pub(crate) fn runtime_mode(self) -> &'static str {
        match self {
            Self::AcceptEdits => "accept-edits",
            Self::FullAccess => "full-access",
            Self::Manual | Self::Plan => "manual",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Manual => "Manual",
            Self::AcceptEdits => "Accept edits",
            Self::FullAccess => "Full access",
            Self::Plan => "Plan",
        }
    }
}
