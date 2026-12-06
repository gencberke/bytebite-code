//! What a message carries besides its text and attachments (GEN-75): the Skills
//! chosen in the slash menu, resolved in the message's own provider instance and
//! folder, and the provider's refusal of a hidden command typed by hand.
use super::State;
use super::command_catalog::SkillResolution;
use sphyrna_contracts::{Command, SkillSelection};

/// The message's resolved Skills, or the sentence that refuses it before
/// anything is accepted. A queued message keeps its Skills as chosen; they are
/// resolved when it is dispatched.
pub(super) fn check(
    state: &State,
    command: &Command,
    operation: &Command,
) -> Result<Vec<SkillSelection>, String> {
    let requested = match command {
        Command::SubmitAttachedMessage { skills, .. }
        | Command::SteerTurn { skills, .. }
        | Command::EditQueuedMessage { skills, .. } => skills.clone().unwrap_or_default(),
        _ => Vec::new(),
    };
    let (instance, workspace, text, dispatch_now) = match operation {
        Command::SendMessage {
            session_id, text, ..
        } => {
            let Some(session) = state.sessions.get(session_id) else {
                return Ok(Vec::new());
            };
            (
                session.summary.provider_instance.clone(),
                session.summary.workspace.clone(),
                text,
                true,
            )
        }
        Command::QueueMessage {
            session_id, text, ..
        } => {
            let Some(session) = state.sessions.get(session_id) else {
                return Ok(Vec::new());
            };
            (
                session.summary.provider_instance.clone(),
                session.summary.workspace.clone(),
                text,
                false,
            )
        }
        Command::SteerTurn {
            session_id, text, ..
        } => {
            let Some(session) = state.sessions.get(session_id) else {
                return Ok(Vec::new());
            };
            (
                session.summary.provider_instance.clone(),
                session.summary.workspace.clone(),
                text,
                true,
            )
        }
        // An edit replaces a queued message's Skills; they resolve at dispatch.
        Command::EditQueuedMessage {
            session_id, text, ..
        } => {
            let Some(session) = state.sessions.get(session_id) else {
                return Ok(Vec::new());
            };
            (
                session.summary.provider_instance.clone(),
                session.summary.workspace.clone(),
                text,
                false,
            )
        }
        Command::StartSession { text, .. } => {
            let Some(draft) = state.draft.as_ref() else {
                return Ok(Vec::new());
            };
            (
                draft.provider_instance.clone(),
                draft.workspace.clone(),
                text,
                true,
            )
        }
        _ => return Ok(Vec::new()),
    };
    if let Some(refusal) = state
        .providers
        .adapter(&instance)
        .and_then(|provider| provider.message_refusal(text))
    {
        return Err(refusal);
    }
    if requested.is_empty() {
        return Ok(Vec::new());
    }
    // A Skill resolves only in the instance and folder it was chosen for, never
    // against a same-named Skill elsewhere.
    if let Some(skill) = requested
        .iter()
        .find(|skill| skill.provider_instance != instance || skill.workspace != workspace)
    {
        return Err(format!(
            "{} belongs to another provider or folder. Remove it and choose again.",
            skill.name
        ));
    }
    if !dispatch_now {
        // Captured as chosen; resolved when the message is dispatched.
        return Ok(requested);
    }
    match state.resolve_skills(&instance, &workspace, &requested) {
        SkillResolution::Ready(skills) => Ok(skills),
        SkillResolution::Loading => {
            Err("The provider's Skills are still loading. Send again in a moment.".into())
        }
        SkillResolution::Refused(reason) => Err(reason),
    }
}
