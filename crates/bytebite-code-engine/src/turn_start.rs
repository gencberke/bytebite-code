//! A prompted Turn, its opening Item and its provider start, from a first
//! message, a follow-up or a dispatched queue head.

use super::{Effect, Engine, State, StoreRuntimeRegistry, id};
use bytebite_code_contracts::{
    ChildRequestNotice, CompactionTrigger, Item, ItemKind, MessageAttachment, ModelSelection,
    SkillSelection, Turn, TurnOrigin, TurnStatus, WorkModes,
};
use bytebite_code_provider::{
    RuntimeGeneration, RuntimeLaunch, TurnRequest, attached_input::PreparedAttachment,
};
use std::path::PathBuf;
use std::sync::Arc;

/// Where a new Turn's runtime-mode label comes from.
pub(super) enum RuntimeModeLabel {
    /// The provider catalog's label for the Turn's work modes, or this
    /// fallback when the catalog has none.
    FromWorkModes { fallback: String },
    /// A label already chosen, as a queued message saves it when queued.
    Chosen(String),
}

/// Everything a new Turn is built from; each command supplies its own values.
pub(super) struct NewTurn {
    pub background_task_id: Option<String>,
    /// The delegated tasks a delivery Turn delivers (GEN-69).
    pub delegated_task_ids: Option<Vec<String>>,
    pub session_id: String,
    pub turn_position: u32,
    pub item_position: u32,
    pub model_selection: ModelSelection,
    /// The requested work modes; without them the provider's default modes apply.
    pub work_modes: Option<WorkModes>,
    pub runtime_mode: RuntimeModeLabel,
    pub provider_instance: String,
    pub workspace: PathBuf,
    pub text: String,
    pub opening_notice: Option<String>,
    pub attachment_summaries: Option<Vec<MessageAttachment>>,
    pub attachment_input: Vec<PreparedAttachment>,
    /// Skills already resolved in the Turn's catalog (GEN-75).
    pub skills: Vec<SkillSelection>,
    pub conversation_reference: Option<String>,
    pub timestamp: f64,
    /// The Session whose agent sent the opening message (GEN-301).
    pub sender_session_id: Option<String>,
    /// What the reader is shown of a delegated child's Request notice (GEN-69).
    pub child_request: Option<ChildRequestNotice>,
    /// An automatic compaction Turn's trigger: its compaction notice opens
    /// it and `/compact` is sent (GEN-73). A message that is the provider's
    /// compaction command makes a manual one by itself.
    pub compaction: Option<CompactionTrigger>,
    /// The context the latest Turn reported, a compaction's "before".
    pub context_before: Option<u32>,
}

/// A started Turn, its opening Item and the effect that starts the provider.
pub(super) struct StartedTurn {
    pub turn: Turn,
    pub item: Item,
    /// A manual compaction's notice, after the user's message.
    pub compaction: Option<Item>,
    pub effect: Effect,
}

impl Engine {
    pub(super) fn start_turn(&self, state: &State, new: NewTurn) -> StartedTurn {
        let catalog = state
            .providers
            .adapter(&new.provider_instance)
            .and_then(|p| p.work_mode_catalog());
        let modes = new
            .work_modes
            .or_else(|| catalog.as_ref().map(|c| c.default_modes.clone()));
        let runtime_mode = match new.runtime_mode {
            RuntimeModeLabel::FromWorkModes { fallback } => modes
                .as_ref()
                .and_then(|m| catalog.as_ref().and_then(|c| c.label(m)))
                .unwrap_or(fallback),
            RuntimeModeLabel::Chosen(label) => label,
        };
        let turn_id = id();
        // A compaction continues a conversation: a first message is sent as text.
        let compaction = new.compaction.or_else(|| {
            (new.opening_notice.is_none()
                && new.conversation_reference.is_some()
                && state.is_compaction(
                    &new.provider_instance,
                    &new.text,
                    new.attachment_input.is_empty() && new.skills.is_empty(),
                ))
            .then_some(CompactionTrigger::Manual)
        });
        let automatic = compaction.filter(|trigger| trigger.is_automatic());
        let (origin, kind, text) = match (automatic, new.opening_notice) {
            (Some(_), _) => (TurnOrigin::Provider, ItemKind::Notice, String::new()),
            (None, Some(notice)) => (TurnOrigin::Provider, ItemKind::Notice, notice),
            (None, None) => (TurnOrigin::User, ItemKind::UserMessage, new.text.clone()),
        };
        let notice = |position| {
            compaction.map(|trigger| {
                super::compaction::new_notice(
                    &new.session_id,
                    &turn_id,
                    position,
                    trigger,
                    new.context_before,
                    new.timestamp,
                )
            })
        };
        let (item, manual_notice) = match automatic {
            Some(_) => (notice(new.item_position), None),
            None => (None, notice(new.item_position + 1)),
        };
        let turn = Turn {
            native_boundary: None,
            changes: None,
            compaction,
            origin,
            background_task_id: new.background_task_id,
            delegated_task_ids: new.delegated_task_ids,
            automatic_restart_chain: None,
            work_modes: modes.clone(),
            position: new.turn_position,
            id: turn_id.clone(),
            session_id: new.session_id.clone(),
            model_selection: new.model_selection.clone(),
            resolved_model: None,
            progress: None,
            runtime_mode,
            status: TurnStatus::Working,
            error: None,
            failure_detail: None,
            limit: None,
            limit_continuation: None,
            started_at_ms: new.timestamp,
            settled_at_ms: None,
        };
        let item = item.unwrap_or_else(|| Item {
            delegated_task_ids: None,
            child_request: new.child_request,
            skills: (!new.skills.is_empty()).then(|| new.skills.clone()),
            attachments: new.attachment_summaries,
            position: new.item_position,
            completed: true,
            id: id(),
            session_id: new.session_id.clone(),
            turn_id: turn_id.clone(),
            kind,
            text,
            created_at_ms: new.timestamp,
            provider_reference: None,
            work: None,
            subagent: None,
            child_item_id: None,
            sender_session_id: new.sender_session_id,
            compaction: None,
            inline_compaction: None,
        });
        let effect = Effect::Start {
            session_id: new.session_id,
            turn_id,
            launch: Box::new(RuntimeLaunch {
                fork: None,
                reviewed_transcript: None,
                provider_instance: new.provider_instance.clone(),
                generation: RuntimeGeneration::next(),
                workspace: new.workspace,
                model_selection: new.model_selection.clone(),
                work_modes: modes.clone(),
                conversation_reference: new.conversation_reference,
                runtime_registry: Some(Arc::new(StoreRuntimeRegistry::new(
                    Arc::downgrade(&self.0),
                    new.provider_instance,
                ))),
                agent_endpoint: None,
            }),
            request: TurnRequest {
                attachments: new.attachment_input,
                skills: new.skills,
                work_modes: modes,
                text: match automatic {
                    Some(_) => super::compaction::COMMAND.into(),
                    None => new.text,
                },
                model_selection: new.model_selection,
                compaction: compaction.is_some(),
            },
        };
        StartedTurn {
            turn,
            item,
            compaction: manual_notice,
            effect,
        }
    }
}
