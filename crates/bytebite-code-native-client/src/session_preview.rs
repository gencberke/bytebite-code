//! One bounded control read. Never page history or expand an item for a hover.
use crate::{
    remote::{Peer, Remote, owned_read},
    workspace_access::LocalWorkspace,
};
use bytebite_code_contracts::{SessionControl, SessionSummary, TurnStatus};

#[derive(Default)]
pub struct Excerpt {
    pub prompt: String,
    pub reply: String,
    pub model: String,
}

enum Reader {
    Local(LocalWorkspace),
    Peer(Remote, Peer),
}

pub struct Request(Reader, Target);

struct Target {
    epoch: String,
    sequence: u32,
    session: String,
    started: Option<f64>,
    status: TurnStatus,
    last_activity: f64,
}

impl Request {
    pub fn local(
        workspace: &LocalWorkspace,
        epoch: &str,
        sequence: u32,
        row: &SessionSummary,
    ) -> Self {
        Self(
            Reader::Local(workspace.clone()),
            Target::new(epoch, sequence, row),
        )
    }

    pub fn peer(
        remote: &Remote,
        peer: &Peer,
        epoch: &str,
        sequence: u32,
        row: &SessionSummary,
    ) -> Self {
        Self(
            Reader::Peer(remote.clone(), peer.clone()),
            Target::new(epoch, sequence, row),
        )
    }

    pub async fn read(self) -> Option<Excerpt> {
        let Self(reader, target) = self;
        match reader {
            Reader::Local(local) => {
                // Once SQLite has started, dropping the hover cannot cancel
                // that read. Drop superseded waits before they reach a worker.
                static READER: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
                let permit = READER.acquire().await.ok()?;
                tokio::task::spawn_blocking(move || {
                    let _permit = permit;
                    // The card needs the latest Turn, never a checkout probe.
                    target.project(&local.read_session_activity(&target.session).ok()?)
                })
                .await
                .ok()?
            }
            Reader::Peer(remote, peer) => owned_read(async move {
                if !remote.readable(&peer) {
                    return None;
                }
                let result = remote
                    .control(&peer, &target.session, &target.epoch)
                    .await
                    .ok()?;
                if !remote.readable(&peer) {
                    return None;
                }
                target.project(&result.control)
            })
            .await
            .ok()?,
        }
    }
}

impl Target {
    fn new(epoch: &str, sequence: u32, row: &SessionSummary) -> Self {
        Self {
            epoch: epoch.into(),
            sequence,
            session: row.id.clone(),
            started: row.latest_turn_started_at_ms,
            status: row.latest_turn_status,
            last_activity: row.last_activity_at_ms,
        }
    }

    fn project(&self, control: &SessionControl) -> Option<Excerpt> {
        let turn = control.latest_turn.as_ref()?;
        if control.epoch != self.epoch
            || control.sequence < self.sequence
            || control.session_id != self.session
            || control.summary.id != self.session
            || control.summary.archive.is_some()
            || turn.session_id != self.session
            || (self.started.is_none() && self.last_activity != control.summary.last_activity_at_ms)
            || turn.status != self.status
            || self.started.is_some_and(|at| at != turn.started_at_ms)
        {
            return None;
        }
        for item in [&turn.user_message, &turn.final_assistant_message]
            .into_iter()
            .flatten()
        {
            if item.session_id != self.session || item.turn_id != turn.id {
                return None;
            }
        }
        let text = |s: &str| s.trim().chars().take(512).collect::<String>();
        Some(Excerpt {
            prompt: turn
                .user_message
                .as_ref()
                .map(|m| text(&m.text.preview))
                .unwrap_or_default(),
            reply: turn
                .final_assistant_message
                .as_ref()
                .map(|m| text(&m.text.preview))
                .unwrap_or_default(),
            model: text(
                turn.resolved_model
                    .as_deref()
                    .filter(|m| !m.trim().is_empty())
                    .unwrap_or(&turn.model_id.preview),
            ),
        })
    }
}
