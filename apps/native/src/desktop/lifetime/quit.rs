//! Keep an explicit quit decision scoped to the drafts the user saw.
//! A failed write is not consent to discard a later edit.
use super::*;

#[derive(Default)]
pub(super) struct QuitRisks {
    pub(super) stop_work: bool,
    remote: bool,
    access: Option<u64>,
    upload: bool,
    failed: HashMap<TabId, Draft>,
    side: HashMap<String, Draft>,
    comments: HashMap<gpui::EntityId, (gpui::SharedString, bool)>,
}

impl QuitRisks {
    pub(super) fn permits(&self, next: &Self) -> bool {
        (self.stop_work || !next.stop_work)
            && (self.remote || !next.remote)
            && (next.access.is_none() || self.access == next.access)
            && (self.upload || !next.upload)
            && next
                .comments
                .iter()
                .all(|(editor, text)| self.comments.get(editor) == Some(text))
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
        if !self.comments.is_empty() {
            losses.push("Unsaved diff comments will be lost. Cancel to add them to your drafts.");
        }
        if self.upload {
            losses.push("A remote upload may stop or remain unconfirmed. Check the destination before retrying.");
        }
        if self.remote {
            losses.push(surfaces::REMOTE_LOSS);
        }
        if self.access.is_some() {
            losses.push("Remote access changes are unfinished. Devices may regain access on restart. Cancel and check Remote access in Settings.");
        }
        match (self.stop_work, losses.is_empty()) {
            (false, true) => None,
            (true, true) => Some((
                "Stop running work and quit?",
                concat!(
                    "Some sessions are still working or waiting for you. Closing the window quits ",
                    native_app_name!(),
                    " and stops them. ",
                )
                .to_owned()
                    + if cfg!(target_os = "macos") {
                        "To let work continue when the window closes, turn on Keep sessions running in Settings."
                    } else {
                        "To keep working, cancel and minimize the window."
                    },
                "Quit",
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
    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn would_prompt_on_quit(&mut self, cx: &mut Cx) -> bool {
        self.quit_risks(false, cx).prompt().is_some()
    }

    pub(super) fn quit_risks(&mut self, raced: bool, cx: &mut Cx) -> QuitRisks {
        self.flush_drafts(cx);
        let failed = self
            .tabs
            .iter()
            .map(|(key, view)| (key, view.read(cx)))
            .filter(|(_, t)| t.saving.pending())
            .map(|(&key, t)| (key, t.draft.clone()))
            .collect();
        QuitRisks {
            stop_work: raced
                || self.host.workspace.has_live_work()
                || self.host.remote_has_live_work()
                || self
                    .tabs
                    .values()
                    .map(|view| view.read(cx))
                    .any(|t| t.sending.is_some() || t.intake.busy()),
            remote: self.has_remote_work(cx),
            access: self
                .preferences
                .read(cx)
                .access_quit_risk(self.host.remote_access_at_risk()),
            upload: self
                .mounted_readers()
                .any(|peer| peer.read(cx).upload_at_risk(cx)),
            failed,
            side: self.unsaved_side_drafts(cx),
            comments: std::iter::once(&self.inspector)
                .chain(self.other_panel.iter().map(|other| &other.view))
                .flat_map(|panel| panel.read(cx).pending_comments(cx))
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Draft, QuitRisks};

    #[cfg(feature = "driver")]
    #[gpui::test]
    fn discard_only_covers_the_review_text_and_composition_that_were_shown(
        cx: &mut gpui::TestAppContext,
    ) {
        use gpui::AppContext;
        let editor = cx.new(|_| ()).entity_id();
        let mut shown = QuitRisks::default();
        let mut current = QuitRisks::default();
        current
            .comments
            .insert(editor, ("check line".into(), false));
        assert!(!shown.permits(&current));
        assert!(current.prompt().unwrap().1.contains("diff comments"));
        shown.comments.clone_from(&current.comments);
        assert!(shown.permits(&current));
        current.comments.insert(editor, ("check line".into(), true));
        assert!(!shown.permits(&current));
        current.comments.insert(editor, ("revised".into(), false));
        assert!(!shown.permits(&current));
        current.comments.clear();
        assert!(shown.permits(&current));
        assert!(current.prompt().is_none());
    }

    #[test]
    fn a_later_access_change_requires_a_new_quit_decision() {
        let mut shown = QuitRisks::default();
        let mut current = QuitRisks {
            access: Some(1),
            ..Default::default()
        };
        assert!(!shown.permits(&current));
        assert!(current.prompt().unwrap().1.contains("regain access"));
        shown.access = current.access;
        assert!(shown.permits(&current));
        current.access = Some(2);
        assert!(!shown.permits(&current));
        current.access = None;
        assert!(shown.permits(&current));
        assert!(current.prompt().is_none());
    }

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
