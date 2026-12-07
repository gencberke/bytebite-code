use sphyrna_contracts::{InteractionMode, WorkModes};

/// The app's permission mode for a Turn (spec, Runtime modes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Mode {
    #[default]
    Manual,
    AcceptEdits,
    FullAccess,
    Plan,
}

/// How the `opencode acp` process is started. OpenCode has no permission
/// modes of its own; whether it asks follows the rules it was launched with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Launch {
    /// With the app's ask rules in `OPENCODE_CONFIG_CONTENT`: Manual, Accept
    /// edits and Plan share it, so moving between them needs no restart.
    AskRules,
    /// Without them (owner, 2026-12-06): Full access.
    Plain,
}

impl Launch {
    /// The part of the runtime reuse key that tells the launches apart.
    pub(crate) fn reuse_name(self) -> &'static str {
        match self {
            Self::AskRules => "opencode-ask-rules",
            Self::Plain => "opencode-plain",
        }
    }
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
            _ => return Err("Unsupported OpenCode permission mode".into()),
        };
        Ok(match modes.interaction_mode {
            InteractionMode::Default => execution,
            InteractionMode::Plan => Self::Plan,
        })
    }

    pub(crate) fn launch(self) -> Launch {
        match self {
            Self::FullAccess => Launch::Plain,
            Self::Manual | Self::AcceptEdits | Self::Plan => Launch::AskRules,
        }
    }

    /// The value of OpenCode's `mode` setting: its agent.
    pub(crate) fn native(self) -> &'static str {
        match self {
            Self::Plan => "plan",
            Self::Manual | Self::AcceptEdits | Self::FullAccess => "build",
        }
    }

    /// Whether the adapter allows this approval once without asking: every
    /// approval in Full access, edits in Accept edits.
    pub(crate) fn answers(self, kind: &str) -> bool {
        match self {
            Self::FullAccess => true,
            Self::AcceptEdits => kind == "edit",
            Self::Manual | Self::Plan => false,
        }
    }
}
