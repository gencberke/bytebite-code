//! Disposable history stores of a known size for measurement builds (GEN-62).
//!
//! The store is written through the engine's own commit path, so it has the
//! current schema and opens like a store the app wrote. Content is generated
//! from a fixed seed; it never contains user data.

use super::history_store::{CommitError, HistoryStore};
use bytebite_code_contracts::*;
use serde::Serialize;
use std::path::{Path, PathBuf};

/// The acceptance host registers its Codex provider (scripted in native runs)
/// as the primary instance `default`.
const PROVIDER_INSTANCE: &str = "default";
const PROVIDER: &str = "Codex";
const MODEL: &str = "scripted-model";
const EFFORT: &str = "low";
/// 2026-01-01T00:00:00Z, so generated times are stable between runs.
const BASE_TIME_MS: f64 = 1_767_225_600_000.0;
const WORDS: [&str; 16] = [
    "engine", "session", "turn", "item", "history", "stream", "provider", "commit", "budget",
    "measure", "window", "store", "answer", "stop", "queue", "lock",
];

#[derive(Clone, Debug)]
pub struct StoreSpec {
    pub sessions: u32,
    pub turns_per_session: u32,
    /// One user message followed by assistant messages.
    pub items_per_turn: u32,
    pub text_bytes: usize,
    pub seed: u64,
    /// Workspace folder recorded on every Session.
    pub workspace: PathBuf,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreSummary {
    pub directory: PathBuf,
    pub file: PathBuf,
    pub sessions: u64,
    pub turns: u64,
    pub items: u64,
    pub text_bytes: usize,
    pub file_bytes: u64,
    pub schema: u32,
    pub seed: u64,
    pub workspace: PathBuf,
    pub provider_instance: &'static str,
    /// Session `n` (0-based) has provider conversation `generated-<n>`.
    pub conversation_reference_prefix: &'static str,
}

/// xorshift64*: small, deterministic and good enough for filler text and ids.
struct Seeded(u64);

impl Seeded {
    fn new(seed: u64) -> Self {
        Self(seed ^ 0x9E37_79B9_7F4A_7C15 | 1)
    }
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn id(&mut self) -> String {
        let mut bytes = [0; 16];
        bytes[..8].copy_from_slice(&self.next().to_le_bytes());
        bytes[8..].copy_from_slice(&self.next().to_le_bytes());
        uuid::Builder::from_random_bytes(bytes)
            .into_uuid()
            .to_string()
    }
    fn text(&mut self, bytes: usize) -> String {
        let mut text = String::with_capacity(bytes + 16);
        while text.len() < bytes {
            let value = self.next();
            text.push_str(WORDS[(value % WORDS.len() as u64) as usize]);
            text.push(if value.is_multiple_of(23) { '\n' } else { ' ' });
        }
        // ASCII only, so any byte length is a character boundary.
        text.truncate(bytes);
        text
    }
}

/// Write a new store in `directory`. Refuses to touch an existing store.
pub fn generate_store(directory: &Path, spec: &StoreSpec) -> Result<StoreSummary, String> {
    if spec.sessions == 0 || spec.turns_per_session == 0 || spec.items_per_turn == 0 {
        return Err("Sessions, Turns per Session and Items per Turn must be at least 1".into());
    }
    let file = directory.join("history.sqlite3");
    if file.exists() {
        return Err(format!(
            "{} already exists; generated stores are written only to a new folder",
            file.display()
        ));
    }
    let workspace = spec.workspace.to_string_lossy().into_owned();
    let selection = ModelSelection {
        provider: PROVIDER.into(),
        model: MODEL.into(),
        effort: Some(EFFORT.into()),
        modes: vec![],
    };
    let store = HistoryStore::open(directory)?;
    let mut random = Seeded::new(spec.seed);
    let (mut turns_written, mut items_written) = (0_u64, 0_u64);
    for session_index in 0..spec.sessions {
        let session_id = random.id();
        let created = BASE_TIME_MS + f64::from(session_index) * 1_000_000.0;
        let mut turns = Vec::new();
        let mut items = Vec::new();
        let mut position = 0_u32;
        for turn_index in 0..spec.turns_per_session {
            let started = created + f64::from(turn_index) * 1_000.0;
            let turn = Turn {
                native_boundary: None,
                changes: None,
                background_task_id: None,
                origin: bytebite_code_contracts::TurnOrigin::User,
                compaction: None,
                automatic_restart_chain: None,
                delegated_task_ids: None,
                work_modes: None,
                id: random.id(),
                session_id: session_id.clone(),
                position: turn_index,
                model_selection: selection.clone(),
                resolved_model: Some(MODEL.into()),
                progress: None,
                runtime_mode: "workspace-write · on-request · user approvals".into(),
                status: TurnStatus::Completed,
                error: None,
                failure_detail: None,
                limit: None,
                limit_continuation: None,
                started_at_ms: started,
                settled_at_ms: Some(started + 500.0),
            };
            for item_index in 0..spec.items_per_turn {
                items.push(Item {
                    attachments: None,
                    skills: None,
                    id: random.id(),
                    session_id: session_id.clone(),
                    turn_id: turn.id.clone(),
                    position,
                    completed: true,
                    kind: if item_index == 0 {
                        ItemKind::UserMessage
                    } else {
                        ItemKind::AssistantMessage
                    },
                    text: random.text(spec.text_bytes),
                    created_at_ms: started + f64::from(item_index),
                    provider_reference: (item_index > 0)
                        .then(|| format!("generated-{session_index}-{turn_index}-{item_index}")),
                    work: None,
                    subagent: None,
                    child_item_id: None,
                    sender_session_id: None,
                    child_request: None,
                    compaction: None,
                    inline_compaction: None,
                    delegated_task_ids: None,
                });
                position += 1;
            }
            turns.push(turn);
        }
        let last_activity = turns
            .last()
            .and_then(|turn| turn.settled_at_ms)
            .unwrap_or(created);
        let session = Session {
            provider_config_home: None,
            next_model_selection: None,
            next_work_modes: None,
            id: session_id.clone(),
            title: format!("Generated session {}", session_index + 1),
            workspace: workspace.clone(),
            provider: PROVIDER.into(),
            provider_instance: PROVIDER_INSTANCE.into(),
            provider_conversation_reference: Some(format!("generated-{session_index}")),
            created_at_ms: created,
            last_activity_at_ms: last_activity,
            queue: MessageQueue::default(),
            project_id: None,
            pinned: false,
            unread: false,
            turns: vec![],
            items: vec![],
            requests: vec![],
        };
        let mut summary_source = session.clone();
        summary_source.turns = turns.clone();
        let mut updates = vec![EntityUpdate::SessionChanged {
            session: summary_source.summary(),
        }];
        turns_written += turns.len() as u64;
        items_written += items.len() as u64;
        updates.extend(turns.into_iter().map(|turn| EntityUpdate::TurnChanged {
            session_id: session_id.clone(),
            turn,
        }));
        updates.extend(items.into_iter().map(|item| EntityUpdate::ItemChanged {
            session_id: session_id.clone(),
            item,
        }));
        store
            .commit_with(session_index + 1, updates, None, None, |_, _| Ok(()))
            .map_err(|error| match error {
                CommitError::Write(error) | CommitError::Projection(error) => error,
            })?;
    }
    let schema: u32 = store
        .connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(|error| error.to_string())?;
    let file = store.path.clone();
    drop(store);
    let file_bytes = std::fs::metadata(&file)
        .map_err(|error| error.to_string())?
        .len();
    Ok(StoreSummary {
        directory: directory.to_path_buf(),
        file,
        sessions: u64::from(spec.sessions),
        turns: turns_written,
        items: items_written,
        text_bytes: spec.text_bytes,
        file_bytes,
        schema,
        seed: spec.seed,
        workspace: spec.workspace.clone(),
        provider_instance: PROVIDER_INSTANCE,
        conversation_reference_prefix: "generated-",
    })
}
