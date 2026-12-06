//! What a message carries besides its text and attachments (GEN-75): the Skills
//! chosen in the slash menu, resolved in the message's own provider instance and
//! folder, and the provider's refusal of a hidden command typed by hand.
use super::command_catalog::SkillResolution;
use super::{Engine, State};
use sphyrna_contracts::{Command, SkillSelection};

impl Engine {
    /// The message's resolved Skills, or the sentence that refuses it before
    /// anything is accepted. A queued message keeps its Skills as chosen; they
    /// are resolved when it is dispatched. Skills whose catalog has no list
    /// yet (after a restart, or once the folder's catalog was let go) start its
    /// read, and the message is refused only until that read lists them. A
    /// message refused for another reason (`may_read` false) starts no read:
    /// that other refusal answers it.
    pub(super) fn check_message(
        &self,
        state: &mut State,
        command: &Command,
        operation: &Command,
        may_read: bool,
    ) -> Result<Vec<SkillSelection>, String> {
        let unresolved = match check(state, command, operation)? {
            Checked::Ready(skills) => return Ok(skills),
            Checked::Unresolved(unresolved) => unresolved,
        };
        if !may_read {
            return Ok(Vec::new());
        }
        let Unresolved {
            instance,
            workspace,
            skills,
            steers,
        } = unresolved;
        match self.resolve_or_read_skills(state, &instance, &workspace, &skills) {
            SkillResolution::Ready(skills) => Ok(skills),
            SkillResolution::Refused(reason) => Err(reason),
            SkillResolution::Loading => {
                let provider = state
                    .provider_checks
                    .get(&instance)
                    .map_or("the provider", |check| check.provider.as_str());
                let again = if steers { "Steer" } else { "Send" };
                Err(format!(
                    "Reading {provider}'s Skills. {again} again in a moment."
                ))
            }
        }
    }
}

impl Engine {
    /// A first message that works in an existing worktree sends the Skills the
    /// worktree's folder lists, under the names chosen from the project's
    /// folder: the Turn runs there, so a Skill's path must point there. A new
    /// worktree does not exist before Send; it is made from the project's
    /// repository, whose folder resolved the Skills.
    pub(super) fn skills_in_launch_folder(
        &self,
        state: &mut State,
        instance: &str,
        provider: &str,
        target: &super::session_worktrees::LaunchTarget,
        skills: Vec<SkillSelection>,
    ) -> Result<Vec<SkillSelection>, String> {
        let reused = target.binding.as_ref().is_some_and(|binding| {
            binding.provenance == sphyrna_contracts::WorktreeProvenance::Reused
        });
        if skills.is_empty() || !reused {
            return Ok(skills);
        }
        let folder = target.session_workspace.as_str();
        let chosen: Vec<SkillSelection> = skills
            .into_iter()
            .map(|skill| SkillSelection {
                workspace: folder.to_owned(),
                path: None,
                ..skill
            })
            .collect();
        match self.resolve_or_read_skills(state, instance, folder, &chosen) {
            SkillResolution::Ready(skills) => Ok(skills),
            SkillResolution::Refused(reason) => Err(reason),
            SkillResolution::Loading => Err(format!(
                "Reading {provider}'s Skills. Send again in a moment."
            )),
        }
    }
}

/// Skills a message sends now, to be resolved in their catalog.
struct Unresolved {
    instance: String,
    workspace: String,
    skills: Vec<SkillSelection>,
    /// The message steers a running Turn.
    steers: bool,
}

enum Checked {
    Ready(Vec<SkillSelection>),
    Unresolved(Unresolved),
}

fn check(state: &State, command: &Command, operation: &Command) -> Result<Checked, String> {
    let mut requested = match command {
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
                return Ok(Checked::Ready(Vec::new()));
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
                return Ok(Checked::Ready(Vec::new()));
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
                return Ok(Checked::Ready(Vec::new()));
            };
            (
                session.summary.provider_instance.clone(),
                session.summary.workspace.clone(),
                text,
                true,
            )
        }
        // A queued message steered into the running Turn sends its own Skills
        // now, so their catalog must have a list.
        Command::SteerQueuedMessage {
            session_id,
            message_id,
            ..
        } => {
            let Some(session) = state.sessions.get(session_id) else {
                return Ok(Checked::Ready(Vec::new()));
            };
            let Some(entry) = session
                .summary
                .queue
                .entries
                .iter()
                .find(|entry| entry.id == *message_id)
            else {
                return Ok(Checked::Ready(Vec::new()));
            };
            requested = entry.skills.clone().unwrap_or_default();
            (
                session.summary.provider_instance.clone(),
                session.summary.workspace.clone(),
                &entry.text,
                true,
            )
        }
        // An edit replaces a queued message's Skills; they resolve at dispatch.
        Command::EditQueuedMessage {
            session_id, text, ..
        } => {
            let Some(session) = state.sessions.get(session_id) else {
                return Ok(Checked::Ready(Vec::new()));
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
                return Ok(Checked::Ready(Vec::new()));
            };
            (
                draft.provider_instance.clone(),
                draft.workspace.clone(),
                text,
                true,
            )
        }
        _ => return Ok(Checked::Ready(Vec::new())),
    };
    if let Some(refusal) = state
        .providers
        .adapter(&instance)
        .and_then(|provider| provider.message_refusal(text))
    {
        return Err(refusal);
    }
    if requested.is_empty() {
        return Ok(Checked::Ready(Vec::new()));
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
        return Ok(Checked::Ready(requested));
    }
    Ok(Checked::Unresolved(Unresolved {
        instance,
        workspace,
        skills: requested,
        steers: matches!(
            operation,
            Command::SteerTurn { .. } | Command::SteerQueuedMessage { .. }
        ),
    }))
}
