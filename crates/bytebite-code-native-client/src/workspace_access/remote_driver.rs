//! The isolated loopback driver can verify a completed message without
//! receiving a diagnostic snapshot, transcript, workspace path or engine.
use super::LocalWorkspace;
use bytebite_code_contracts::{ItemKind, Session, TurnStatus};

const PROMPT: &str = "Read fixture.txt and summarize this project.";

pub struct RemoteSeed {
    source: LocalWorkspace,
    id: String,
    title: String,
    project: String,
    workspace: String,
}

fn completed_turn<'a>(session: &'a Session, text: &str) -> Result<&'a str, &'static str> {
    let mut messages = session
        .items
        .iter()
        .filter(|item| item.kind == ItemKind::UserMessage && item.text == text);
    let item = messages.next().ok_or("missing message in host history")?;
    if messages.next().is_some() {
        return Err("duplicate message");
    }
    if !session
        .turns
        .iter()
        .any(|turn| turn.id == item.turn_id && turn.status == TurnStatus::Completed)
    {
        return Err("incomplete turn");
    }
    Ok(&item.turn_id)
}

impl LocalWorkspace {
    pub fn remote_seed(&self) -> Result<RemoteSeed, &'static str> {
        let snapshot = self.engine.snapshot();
        let [seed] = snapshot.sessions.as_slice() else {
            return Err("expected one seed session");
        };
        completed_turn(seed, PROMPT)?;
        if !seed.workspace.ends_with("remote-workbench") {
            return Err("unexpected seed workspace");
        }
        Ok(RemoteSeed {
            source: self.clone(),
            id: seed.id.clone(),
            title: seed.title.clone(),
            project: seed.project_id.clone().ok_or("missing seed project")?,
            workspace: seed.workspace.clone(),
        })
    }
}

impl RemoteSeed {
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn prompt(&self) -> &'static str {
        PROMPT
    }

    pub fn follow_up(&self, text: &str) -> Result<Option<String>, &'static str> {
        let snapshot = self.source.engine.snapshot();
        let session = snapshot
            .sessions
            .iter()
            .find(|s| s.id == self.id)
            .ok_or("missing seed session")?;
        // The driver's existing bounded wait retries until exactly one message
        // with this text belongs to a completed turn.
        Ok(completed_turn(session, text).ok().map(str::to_owned))
    }

    pub fn new_session(&self, id: &str, text: &str) -> Result<String, &'static str> {
        let snapshot = self.source.engine.snapshot();
        if id == self.id || snapshot.sessions.len() != 2 {
            return Err("expected one new session");
        }
        let session = snapshot
            .sessions
            .iter()
            .find(|s| s.id == id)
            .ok_or("missing session")?;
        if session.project_id.as_deref() != Some(self.project.as_str())
            || session.workspace != self.workspace
        {
            return Err("unexpected session destination");
        }
        completed_turn(session, text).map(str::to_owned)
    }
}
