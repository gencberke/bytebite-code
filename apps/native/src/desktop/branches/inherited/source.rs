//! The chain is grown only from verified, local Session metadata. One step
//! owns one exact anchor. Moving back down never looks up a sibling fork.
use super::*;
use bytebite_code_contracts::{HistoryReadError, HistoryReadErrorCode};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Hop {
    lineage: Box<SessionFork>,
    listed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Source {
    root: String,
    epoch: String,
    provider: String,
    instance: String,
    path: Vec<Hop>,
}

#[derive(Clone)]
pub(super) struct Place {
    pub source: Source,
    pub position: u32,
    pub window: HistoryWindow,
}

pub(super) enum Failure {
    Deleted,
    Invalid,
    Unavailable,
    Cancelled,
}

impl From<HistoryReadError> for Failure {
    fn from(value: HistoryReadError) -> Self {
        if value.code == HistoryReadErrorCode::SessionNotFound {
            Self::Deleted
        } else {
            Self::Unavailable
        }
    }
}

/// The only metadata retained from an archived Session. No control state,
/// queue, workspace, draft or approval is attached to the fork.
pub(super) struct Relative {
    pub title: String,
    pub parent: Option<Box<SessionFork>>,
}

pub(super) struct Page {
    pub relative: Relative,
    pub turn: String,
    pub items: Vec<HistoryItem>,
    pub older: Option<String>,
    pub newer: Option<String>,
}

impl Source {
    pub fn start(row: &SessionSummary, model: &Model) -> Option<Self> {
        let lineage = row.fork.as_ref()?;
        if row.remote_fork.is_some()
            || row.side_chat_parent_id.is_some()
            || row.provider_instance.is_empty()
        {
            return None;
        }
        let source = Self {
            root: row.id.clone(),
            epoch: model.snapshot.epoch.clone(),
            provider: row.provider.clone(),
            instance: row.provider_instance.clone(),
            path: Vec::new(),
        };
        source.parent(lineage, model.session(&lineage.source_id).is_some())
    }

    pub fn parent(&self, lineage: &SessionFork, listed: bool) -> Option<Self> {
        if lineage.source_id.is_empty()
            || lineage.source_reference.is_empty()
            || lineage.turn_id.is_empty()
            || self.contains(&lineage.source_id)
            || lineage.boundary.as_ref().is_some_and(|b| b.is_empty())
        {
            return None;
        }
        let mut next = self.clone();
        next.path.push(Hop {
            lineage: Box::new(lineage.clone()),
            listed,
        });
        Some(next)
    }

    pub fn contains(&self, id: &str) -> bool {
        self.root == id || self.path.iter().any(|h| h.lineage.source_id == id)
    }

    pub fn anchor(&self) -> &SessionFork {
        &self.path.last().expect("a source has a fork point").lineage
    }

    pub fn place(&self, position: u32) -> Place {
        Place {
            source: self.clone(),
            position,
            window: HistoryWindow::Latest,
        }
    }

    pub fn first_page(&self) -> Place {
        self.place(self.anchor().position)
    }

    pub fn child(&self) -> Option<Place> {
        if self.path.len() < 2 {
            return None;
        }
        let mut child = self.clone();
        child.path.pop();
        Some(child.place(0))
    }

    pub fn matches(&self, row: &SessionSummary, epoch: &str) -> bool {
        row.id == self.root
            && epoch == self.epoch
            && row.provider_instance == self.instance
            && row.provider == self.provider
            && row.remote_fork.is_none()
            && row.side_chat_parent_id.is_none()
            && row.fork.as_deref() == self.path.first().map(|h| h.lineage.as_ref())
    }

    pub(super) fn accepts(&self, lineage: &SessionFork, row: &SessionSummary) -> bool {
        row.id == lineage.source_id
            && row.provider == self.provider
            && row.provider_instance == self.instance
            && row.provider_conversation_reference.as_deref()
                == Some(lineage.source_reference.as_str())
            && row.remote_fork.is_none()
            && row.side_chat_parent_id.is_none()
    }

    pub fn visible(&self, model: &Model) -> bool {
        self.epoch == model.snapshot.epoch
            && self.path.iter().enumerate().all(|(index, hop)| {
                let Some(row) = model.session(&hop.lineage.source_id) else {
                    return !hop.listed;
                };
                self.accepts(&hop.lineage, row)
                    && self
                        .path
                        .get(index + 1)
                        .is_none_or(|next| row.fork.as_ref() == Some(&next.lineage))
            })
    }

    pub fn listed(&self, model: &Model) -> Option<Relative> {
        let row = model.session(&self.anchor().source_id)?;
        self.accepts(self.anchor(), row).then(|| Relative {
            title: row.title.clone(),
            parent: row.fork.clone(),
        })
    }

    fn archived(&self, engine: &LocalWorkspace) -> Result<Relative, Failure> {
        let lineage = self.anchor();
        let control = engine.read_session_activity(&lineage.source_id)?;
        if control.session_id != lineage.source_id
            || control.epoch != self.epoch
            || control.summary.archive.is_none()
            || !self.accepts(lineage, &control.summary)
        {
            return Err(Failure::Invalid);
        }
        Ok(Relative {
            title: control.summary.title,
            parent: control.summary.fork,
        })
    }

    fn permits(&self, position: u32, turn: &TurnOverview) -> bool {
        let anchor = self.anchor();
        position == turn.position
            && turn.session_id == anchor.source_id
            && !turn.id.is_empty()
            && !turn.status.is_active()
            && if position == anchor.position {
                turn.id == anchor.turn_id
                    && turn.status == TurnStatus::Completed
                    && turn.native_boundary == anchor.boundary
            } else {
                position < anchor.position && turn.id != anchor.turn_id
            }
    }

    fn read_turn(&self, engine: &LocalWorkspace, position: u32) -> Result<TurnOverview, Failure> {
        let lineage = self.anchor();
        if position > lineage.position {
            return Err(Failure::Invalid);
        }
        let mut page =
            engine.read_session_history(&lineage.source_id, HistoryWindow::AtTurn { position })?;
        if page.session_id != lineage.source_id
            || page.epoch != self.epoch
            || page.parent_id.is_some()
            || page.entries.len() != 1
        {
            return Err(Failure::Invalid);
        }
        let turn = page.entries.pop().ok_or(Failure::Invalid)?;
        self.permits(position, &turn)
            .then_some(turn)
            .ok_or(Failure::Invalid)
    }
}

impl Place {
    pub fn with_window(&self, window: HistoryWindow) -> Self {
        Self {
            window,
            ..self.clone()
        }
    }

    pub fn previous(&self, ancestor: Option<&Source>) -> Option<Self> {
        self.position
            .checked_sub(1)
            .map(|p| self.source.place(p))
            .or_else(|| ancestor.map(Source::first_page))
    }

    pub fn next(&self) -> Option<Self> {
        if self.position == self.source.anchor().position {
            return self.source.child();
        }
        self.position
            .checked_add(1)
            .filter(|n| *n <= self.source.anchor().position)
            .map(|p| self.source.place(p))
    }

    pub fn read(
        &self,
        engine: &LocalWorkspace,
        listed: Option<Relative>,
        lease: std::sync::Weak<()>,
    ) -> Result<Page, Failure> {
        let check = || {
            if lease.strong_count() == 0 {
                Err(Failure::Cancelled)
            } else {
                Ok(())
            }
        };
        check()?;
        let source = &self.source;
        let anchor = source.anchor();
        if self.position > anchor.position {
            return Err(Failure::Invalid);
        }
        let relative = match listed {
            Some(row) => row,
            None => source.archived(engine)?,
        };
        check()?;
        let point = source.read_turn(engine, anchor.position)?;
        let turn = if self.position == anchor.position {
            point
        } else {
            check()?;
            source.read_turn(engine, self.position)?
        };
        check()?;
        let mut page = engine.read_turn_items(
            &anchor.source_id,
            &turn.id,
            HistoryItemCollection::All,
            self.window.clone(),
        )?;
        if page.session_id != anchor.source_id
            || page.epoch != source.epoch
            || page.parent_id.as_ref() != Some(&turn.id)
            || page
                .entries
                .iter()
                .any(|i| i.session_id != anchor.source_id || i.turn_id != turn.id)
            || page
                .entries
                .windows(2)
                .any(|pair| pair[0].position >= pair[1].position)
            || page.has_older && page.before_cursor.is_none()
            || page.has_newer && page.after_cursor.is_none()
        {
            return Err(Failure::Invalid);
        }
        let mut budget = 512 * 1024;
        page.entries.retain(|item| item.child_item_id.is_none());
        for item in &mut page.entries {
            if !item.text.complete
                && matches!(
                    item.kind,
                    ItemKind::UserMessage | ItemKind::AssistantMessage
                )
                && let Ok(bytes) = item.text.byte_length.parse::<usize>()
                && bytes <= budget
            {
                check()?;
                budget -= bytes;
                item.text = History::expand(engine, &source.epoch, &anchor.source_id, &item.text)
                    .map_err(|_| Failure::Unavailable)?;
            }
        }
        Ok(Page {
            relative,
            turn: turn.id,
            items: page.entries,
            older: page.before_cursor.filter(|_| page.has_older),
            newer: page.after_cursor.filter(|_| page.has_newer),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn lineage(id: &str, position: u32) -> SessionFork {
        SessionFork {
            source_id: id.into(),
            source_reference: "native".into(),
            turn_id: format!("turn-{position}"),
            position,
            boundary: Some("point".into()),
        }
    }

    fn source() -> Source {
        Source {
            root: "child".into(),
            epoch: "epoch".into(),
            provider: "test".into(),
            instance: "instance".into(),
            path: vec![],
        }
        .parent(&lineage("source", 4), true)
        .unwrap()
    }

    #[::core::prelude::v1::test]
    fn each_ancestor_stops_at_its_own_fork_and_returns_to_the_immediate_child() {
        let parent = source();
        let grand = parent.parent(&lineage("grand", 0), false).unwrap();
        let oldest = grand.parent(&lineage("oldest", u32::MAX), true).unwrap();
        let earlier = parent.place(0).previous(Some(&grand)).unwrap();
        assert_eq!(earlier.source, grand);
        assert_eq!(earlier.position, 0);
        let back = earlier.previous(Some(&oldest)).unwrap();
        assert_eq!(back.source, oldest);
        assert_eq!(back.position, u32::MAX);
        let forward = back.next().unwrap().next().unwrap();
        assert_eq!(forward.source, parent);
        assert_eq!(forward.position, 0);
        assert!(parent.first_page().next().is_none());
        assert!(oldest.parent(&lineage("source", 0), true).is_none());
        assert!(oldest.parent(&lineage("child", 1), true).is_none());
        let mut redacted = lineage("other", 4);
        redacted.source_reference.clear();
        assert!(oldest.parent(&redacted, false).is_none());
    }

    #[::core::prelude::v1::test]
    fn inherited_turns_stop_at_the_exact_anchor_and_never_cross_sessions() {
        let source = source();
        let text = json!({"preview":"test","complete":true,"byteLength":"4","textRef":{"id":"field","revision":"1"}});
        let mut turn: TurnOverview = serde_json::from_value(json!({
            "id":"turn-4","sessionId":"source","position":4,"nativeBoundary":"point",
            "origin":"user","status":"completed","startedAtMs":1,
            "modelProvider":text,"modelId":text,"runtimeMode":text,
            "itemCount":1,"requestCount":0,"noticeCount":0,"planCount":0,
            "hasUnfinishedContent":false,"hasUnfinishedMessageContent":false
        }))
        .unwrap();
        assert!(source.permits(4, &turn));
        turn.native_boundary = Some("replacement".into());
        assert!(!source.permits(4, &turn));
        turn.native_boundary = Some("point".into());
        turn.id = "other".into();
        assert!(!source.permits(4, &turn));
        turn.position = 5;
        assert!(!source.permits(5, &turn));
        turn.position = 3;
        assert!(source.permits(3, &turn));
        turn.session_id = "child".into();
        assert!(!source.permits(3, &turn));
    }

    #[::core::prelude::v1::test]
    fn matching_ids_cannot_authorize_another_provider_instance_or_a_remote_projection() {
        let source = source();
        let mut row:SessionSummary = serde_json::from_value(json!({
            "id":"source","title":"Original","workspace":"/test","provider":"test","providerInstance":"instance",
            "providerConversationReference":"native",
            "createdAtMs":0,"lastActivityAtMs":0,"latestTurnStatus":"completed",
            "latestModelSelection":{"provider":"test","model":"test"},"pendingRequests":0
        })).unwrap();
        assert!(source.accepts(source.anchor(), &row));
        row.provider_conversation_reference = None;
        assert!(!source.accepts(source.anchor(), &row));
        row.provider_conversation_reference = Some("native".into());
        row.provider_instance = "other".into();
        assert!(!source.accepts(source.anchor(), &row));
        row.provider_instance = "instance".into();
        row.remote_fork = Some(bytebite_code_contracts::RemoteForkState {
            bound: true,
            available: true,
        });
        assert!(!source.accepts(source.anchor(), &row));
    }

    #[::core::prelude::v1::test]
    fn only_missing_sessions_are_reported_as_deleted() {
        let failure = |code| {
            Failure::from(HistoryReadError {
                code,
                message: String::new(),
                session_id: "source".into(),
                entity_id: None,
            })
        };
        assert!(matches!(
            failure(HistoryReadErrorCode::SessionNotFound),
            Failure::Deleted
        ));
        assert!(matches!(
            failure(HistoryReadErrorCode::EntityNotFound),
            Failure::Unavailable
        ));
        assert!(matches!(
            failure(HistoryReadErrorCode::StorageUnavailable),
            Failure::Unavailable
        ));
    }
}
