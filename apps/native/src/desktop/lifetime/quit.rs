//! Keep an explicit quit decision scoped to the drafts the user saw.
//! A failed write is not consent to discard a later edit.
use super::*;

#[derive(Default)]
pub(super) struct QuitRisks {
    pub(super) stop_work: bool,
    remote: bool,
    upload: bool,
    failed: HashMap<TabId, Draft>,
    side: HashMap<String, Draft>,
}

impl QuitRisks {
    pub(super) fn permits(&self, next: &Self) -> bool {
        (self.stop_work || !next.stop_work)
            && (self.remote || !next.remote)
            && (self.upload || !next.upload)
            && next
                .failed
                .iter()
                .all(|(key, draft)| self.failed.get(key) == Some(draft))
            && next
                .side
                .iter()
                .all(|(key, draft)| self.side.get(key) == Some(draft))
    }

    pub(super) fn prompt(&self) -> Option<(&'static str, String, &'static str)> {
        let mut losses = Vec::new();
        if !self.failed.is_empty() {
            losses.push("Some drafts could not be saved. Cancel to copy them or retry saving.");
        }
        if !self.side.is_empty() {
            losses.push("Unsent Side chat drafts will be lost.");
        }
        if self.upload {
            losses.push("A remote upload may stop or remain unconfirmed. Check the destination before retrying.");
        }
        if self.remote {
            losses.push(surfaces::REMOTE_LOSS);
        }
        match (self.stop_work, losses.is_empty()) {
            (false, true) => None,
            (true, true) => Some((
                "Stop work and quit ByteBite Code?",
                "Running tasks will stop. Your saved sessions and drafts will remain.".into(),
                "Stop and quit",
            )),
            (false, false) => Some((
                "Discard unsaved changes and quit?",
                losses.join(" "),
                "Discard and quit",
            )),
            (true, false) => Some((
                "Stop running tasks, discard unsaved changes and quit?",
                losses.join(" "),
                "Stop, discard and quit",
            )),
        }
    }
}

impl Desktop {
    pub(super) fn quit_risks(&mut self, raced: bool, cx: &Cx) -> QuitRisks {
        self.flush_drafts();
        let failed = self
            .tabs
            .iter()
            .filter(|(_, t)| t.saving.pending())
            .map(|(&key, t)| (key, t.draft.clone()))
            .collect();
        QuitRisks {
            stop_work: raced
                || self.host.engine.has_live_work()
                || self.host.remote.has_live_work()
                || self
                    .tabs
                    .values()
                    .any(|t| t.sending.is_some() || t.intake.busy()),
            remote: self.has_remote_work(cx),
            upload: self
                .peer
                .as_ref()
                .is_some_and(|peer| peer.read(cx).upload_at_risk(cx)),
            failed,
            side: self.unsaved_side_drafts(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Draft, QuitRisks};

    #[test]
    fn discard_covers_only_confirmed_drafts_and_work() {
        let mut shown = QuitRisks::default();
        assert!(shown.prompt().is_none());
        let draft = Draft {
            text: "Unsent".into(),
            ..Default::default()
        };
        shown.failed.insert(1, draft.clone());
        assert!(shown.prompt().unwrap().1.contains("could not be saved"));
        let mut current = QuitRisks::default();
        current.failed.insert(1, draft.clone());
        assert!(shown.permits(&current));
        current.failed.get_mut(&1).unwrap().text.push('!');
        assert!(!shown.permits(&current));
        current.failed.clear();
        assert!(shown.permits(&current));
        current.side.insert("side".into(), draft);
        assert!(!shown.permits(&current));
        assert!(current.prompt().unwrap().1.contains("Side chat"));
        current.side.clear();
        current.stop_work = true;
        assert!(!shown.permits(&current));
        current.stop_work = false;
        current.upload = true;
        assert!(!shown.permits(&current));
        assert!(current.prompt().unwrap().1.contains("remote upload"));
        current.upload = false;
        current.remote = true;
        assert!(!shown.permits(&current));
    }
}
