//! The local archive tray offers one undo. Receipts and session events
//! arrive independently, and closing the archived tab can dismiss its dialog.
use super::*;
use bytebite_code_native_client::workspace_access::LocalTarget;

pub(super) const OFFER: Duration = Duration::from_secs(8);
const BUSY: &str = "Wait for the previous archive or restore to finish, then try again.";

#[derive(Clone)]
struct Pending {
    token: String,
    epoch: String,
    session: String,
    title: String,
    origin: Option<(TabId, u64)>,
    accepted: bool,
    observed: Option<u32>,
}

impl Pending {
    fn complete(&self) -> bool {
        self.accepted && self.observed.is_some()
    }
}

#[derive(Default)]
pub(in crate::desktop) struct Undo {
    archive: Option<Pending>,
    offer: Option<(Pending, Instant)>,
    restore: Option<Pending>,
    expiry: Option<Task<()>>,
    focus: Option<FocusHandle>,
}

impl Undo {
    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn driver_pending(&self) -> bool {
        self.busy()
    }

    pub(in crate::desktop) fn disconnect(&mut self) {
        // Receipts after a gap cannot establish a new offer or reclaim focus.
        // An already confirmed offer keeps its original expiry across a retry.
        self.archive = None;
        self.restore = None;
    }

    fn busy(&self) -> bool {
        self.archive.is_some() || self.restore.is_some()
    }

    fn begin_archive(
        &mut self,
        command: &Command,
        epoch: &str,
        sequence: u32,
        title: String,
        origin: Option<(TabId, u64)>,
    ) -> Option<LocalTarget> {
        let Command::ArchiveSession {
            command_id,
            session_id,
        } = command
        else {
            return None;
        };
        if self.busy() {
            return None;
        }
        self.archive = Some(Pending {
            token: command_id.clone(),
            epoch: epoch.to_owned(),
            session: session_id.clone(),
            title,
            origin,
            accepted: false,
            observed: None,
        });
        Some(LocalTarget::archive(epoch, session_id, sequence))
    }

    pub(in crate::desktop) fn receipt(
        &mut self,
        token: &str,
        result: &Result<CommandReceipt, String>,
    ) -> bool {
        for slot in [&mut self.archive, &mut self.restore] {
            let Some(pending) = slot.as_mut().filter(|p| p.token == token) else {
                continue;
            };
            if result.as_ref().is_ok_and(|r| {
                r.command_id == token
                    && r.session_id.as_ref() == Some(&pending.session)
                    && r.accepted
                    && r.archive_blocker.is_none()
                    && r.error.is_none()
            }) {
                pending.accepted = true;
            } else {
                *slot = None;
            }
            return true;
        }
        false
    }

    pub(in crate::desktop) fn observe(&mut self, event: &EngineEvent) {
        match &event.update {
            EngineUpdate::SessionArchived { session_id } => {
                // Changes to an already archived Session can repeat this event.
                // Only its first transition identifies the archive we can undo.
                if let Some(p) = self.archive.as_mut().filter(|p| p.session == *session_id) {
                    p.observed.get_or_insert(event.sequence);
                }
                if self
                    .restore
                    .as_ref()
                    .is_some_and(|p| p.session == *session_id && p.observed.is_some())
                {
                    self.restore = None;
                }
            }
            EngineUpdate::SessionChanged { session } if session.archive.is_none() => {
                self.active(&session.id, event.sequence);
            }
            EngineUpdate::SessionRemoved { session_id } => {
                self.forget_offer(session_id);
                for slot in [&mut self.archive, &mut self.restore] {
                    if slot.as_ref().is_some_and(|p| p.session == *session_id) {
                        *slot = None;
                    }
                }
            }
            _ => {}
        }
    }

    fn active(&mut self, session: &str, sequence: u32) {
        self.forget_offer(session);
        if self
            .archive
            .as_ref()
            .is_some_and(|p| p.session == session && p.observed.is_some())
        {
            self.archive = None;
        }
        if let Some(p) = self.restore.as_mut().filter(|p| p.session == session) {
            p.observed.get_or_insert(sequence);
        }
    }

    fn forget_offer(&mut self, session: &str) {
        if self
            .offer
            .as_ref()
            .is_some_and(|(p, _)| p.session == session)
        {
            self.offer = None;
            self.expiry = None;
        }
    }

    // The tab selected automatically as the archived one closes is not a
    // new user choice. Never make the same exception for a later switch.
    pub(in crate::desktop) fn follow_close(&mut self, key: TabId, before: u64, after: u64) {
        // A failed draft save can defer the close until after publication or Undo.
        for p in self
            .archive
            .iter_mut()
            .filter(|p| p.observed.is_some())
            .chain(self.offer.iter_mut().map(|(p, _)| p))
            .chain(self.restore.iter_mut())
        {
            if p.origin == Some((key, before)) {
                p.origin = Some((key, after));
            }
        }
    }

    fn publish(&mut self, now: Instant) -> bool {
        if !self.archive.as_ref().is_some_and(Pending::complete) {
            return false;
        }
        self.offer = Some((self.archive.take().unwrap(), now + OFFER));
        true
    }

    fn offered(&self, now: Instant) -> Option<&Pending> {
        self.offer
            .as_ref()
            .filter(|(_, until)| now < *until)
            .map(|(p, _)| p)
    }

    fn begin_restore(
        &mut self,
        expected: &str,
        epoch: &str,
        now: Instant,
    ) -> Option<(Command, LocalTarget)> {
        let offered = self.offered(now)?;
        if self.busy() || offered.token != expected || offered.epoch != epoch {
            return None;
        }
        let target = LocalTarget::undo_archive(epoch, &offered.session, offered.observed?);
        // Keep the original deadline if the dispatcher cannot queue Undo.
        let p = offered.clone();
        let token = id();
        let command = Command::RestoreSession {
            command_id: token.clone(),
            session_id: p.session.clone(),
        };
        self.restore = Some(Pending {
            token,
            accepted: false,
            observed: None,
            ..p
        });
        Some((command, target))
    }

    fn restore_submitted(&mut self, sent: bool) {
        if sent {
            self.offer = None;
            self.expiry = None;
        } else {
            self.restore = None;
        }
    }

    fn reopen(&mut self, revision: u64) -> Option<String> {
        if !self.restore.as_ref().is_some_and(Pending::complete) {
            return None;
        }
        let p = self.restore.take().unwrap();
        p.origin
            .filter(|(_, before)| *before == revision)
            .map(|_| p.session)
    }
}

struct Visible<'a> {
    token: &'a str,
    title: &'a str,
    session: &'a str,
    focus: &'a FocusHandle,
    peer: Option<&'a crate::remote::archive::Archived>,
}

impl Desktop {
    fn latest_archive(&self) -> Option<Visible<'_>> {
        let now = Instant::now();
        let undo = &self.sidebar_state.undo;
        let local = undo.offer.as_ref().filter(|(_, end)| now < *end);
        let remote = self
            .sidebar_state
            .peer_offers
            .iter()
            .filter(|offer| now < offer.until && self.remote.readable(&offer.row.peer))
            .max_by_key(|o| o.until);
        if let Some(offer) = remote
            && local.is_none_or(|(_, end)| offer.until > *end)
        {
            return Some(Visible {
                token: &offer.token,
                title: &offer.title,
                session: &offer.row.session,
                peer: Some(&offer.row),
                focus: &offer.focus,
            });
        }
        let (row, _) = local?;
        Some(Visible {
            token: &row.token,
            title: &row.title,
            session: &row.session,
            peer: None,
            focus: undo.focus.as_ref()?,
        })
    }

    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn driver_offer(&self) -> Option<(&str, &str, bool)> {
        let offer = self.latest_archive()?;
        Some((offer.session, offer.token, offer.peer.is_some()))
    }

    pub(super) fn send_archive(&mut self, command: Command, title: String, cx: &mut Cx) -> bool {
        let selected = (!self.state(cx).covered() || self.visible_find(cx))
            && self.tabs.get(&self.state(cx).active).is_some_and(|t| {
                t.session.is_some() && t.session.as_deref() == command.session_id()
            });
        let Some(target) = self.sidebar_state.undo.begin_archive(
            &command,
            &self.model.read(cx).snapshot.epoch,
            self.model.read(cx).snapshot.sequence,
            title,
            selected.then_some((self.state(cx).active, self.navigation.revision)),
        ) else {
            self.notices.show(BUSY.into(), cx);
            cx.notify();
            return false;
        };
        if self
            .submissions
            .send_observed(Purpose::SessionAction, command, Some(target), cx)
        {
            true
        } else {
            self.sidebar_state.undo.archive = None;
            false
        }
    }

    pub(in crate::desktop) fn release_undo_focus(&mut self, window: &mut Window, cx: &mut Cx) {
        if let Some(focus) = self.sidebar_state.undo.focus.take()
            && focus.is_focused(window)
            && (self.sidebar || self.sidebar_peeking())
            && !self.state(cx).on_remote_tab()
        {
            self.archive_heading.focus(window, cx);
        }
    }

    pub(in crate::desktop) fn settle_archive_undo(&mut self, window: &mut Window, cx: &mut Cx) {
        let published = self.sidebar_state.undo.publish(Instant::now());
        if published || self.sidebar_state.undo.offer.is_none() {
            self.release_undo_focus(window, cx);
        }
        let undo = &mut self.sidebar_state.undo;
        if published {
            undo.focus = Some(cx.focus_handle().tab_stop(true));
            undo.expiry = Some(cx.spawn_in(window, async move |view, cx| {
                cx.background_executor().timer(OFFER).await;
                let _ = view.update_in(cx, |this, window, cx| {
                    let undo = &mut this.sidebar_state.undo;
                    if undo
                        .offer
                        .as_ref()
                        .is_some_and(|(_, until)| Instant::now() >= *until)
                    {
                        undo.offer = None;
                        undo.expiry = None;
                        this.release_undo_focus(window, cx);
                        cx.notify();
                    }
                });
            }));
            cx.notify();
        }
        if let Some(session) = undo.reopen(self.navigation.revision)
            && self.submissions.read(cx).online
            && !self.closing()
            && !self.state(cx).covered()
            && self.state(cx).popover.is_none()
            && !self.pages.is_expanded()
            && self.can_select_tab(cx)
            && self
                .model
                .read(cx)
                .session(&session)
                .is_some_and(|s| s.archive.is_none() && s.side_chat_parent_id.is_none())
        {
            // Keep the fallback tab and its draft intact.
            self.open(Some(session), true, window, cx);
        }
    }

    fn undo_archive(&mut self, expected: &str, window: &mut Window, cx: &mut Cx) {
        if self.closing() || self.state(cx).popover.is_some() || self.state(cx).on_remote_tab() {
            return;
        }
        let Some(offer) = self.latest_archive().filter(|p| p.token == expected) else {
            return;
        };
        if let Some(row) = offer.peer.cloned() {
            if row.peer.manage() && !self.restoring_peer(&row) {
                self.remove_peer_offer(expected, window, cx);
                self.submit_peer_restore(&row, window, cx);
            }
            return;
        }
        if !self.submissions.read(cx).online {
            return;
        }
        let undo = &mut self.sidebar_state.undo;
        let now = Instant::now();
        let Some(offer) = undo.offered(now).filter(|p| p.token == expected) else {
            return;
        };
        if self.model.read(cx).session(&offer.session).is_some()
            || self.archive.read(cx).restoring(&offer.session)
        {
            return;
        }
        if undo.busy() {
            self.notices.show(BUSY.into(), cx);
            cx.notify();
            return;
        }
        let session = offer.session.clone();
        if let Some((command, target)) =
            undo.begin_restore(expected, &self.model.read(cx).snapshot.epoch, now)
        {
            let token = command.id().to_owned();
            let sent =
                self.submissions
                    .send_observed(Purpose::UndoArchive, command, Some(target), cx);
            if sent {
                self.release_undo_focus(window, cx);
                self.archive.update(cx, |archive, cx| {
                    archive.track_external_restore(token, &session, cx)
                });
            }
            self.sidebar_state.undo.restore_submitted(sent);
        }
    }

    pub(super) fn archive_undo_row(&self, p: Palette, cx: &Cx) -> Option<Div> {
        let archived = self.latest_archive()?;
        let token = archived.token.to_owned();
        let text = format!("Archived “{}”", archived.title);
        let pending = match archived.peer {
            Some(row) => self.restoring_peer(row),
            None => self.archive.read(cx).restoring(archived.session),
        };
        Some(
            row()
                .pl(px(8.))
                .gap(px(8.))
                .child(
                    caption(text.clone(), p)
                        .id("just-archived")
                        .role(Role::Status)
                        .aria_label(text)
                        .text_color(p.foreground.opacity(0.8))
                        .flex_1()
                        .truncate(),
                )
                .child(
                    button(
                        format!("undo-archive-{token}"),
                        "Undo",
                        p,
                        cx,
                        move |this, window, cx| this.undo_archive(&token, window, cx),
                    )
                    .track_focus(archived.focus)
                    .on_mouse_down(MouseButton::Left, |_, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                    })
                    .when(pending, |b| b.tab_stop(false).cursor_default().opacity(0.5))
                    .h(px(24.))
                    .text_size(px((p.ui_size - 2.).max(10.))),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Command, CommandReceipt, Duration, EngineEvent, EngineUpdate, Instant, LocalTarget, OFFER,
        Undo,
    };

    fn request(undo: &mut Undo, token: &str, session: &str) -> Option<LocalTarget> {
        undo.begin_archive(
            &Command::ArchiveSession {
                command_id: token.into(),
                session_id: session.into(),
            },
            "epoch",
            40,
            "First".into(),
            Some((7, 4)),
        )
    }

    fn requested() -> Undo {
        let mut undo = Undo::default();
        assert_eq!(
            request(&mut undo, "archive", "one"),
            Some(LocalTarget::archive("epoch", "one", 40))
        );
        undo
    }

    fn receipt(token: &str, session: &str) -> Result<CommandReceipt, String> {
        Ok(CommandReceipt {
            provider_profile_id: None,
            project_id: None,
            command_id: token.into(),
            session_id: Some(session.into()),
            accepted: true,
            turn_id: None,
            error: None,
            archive_blocker: None,
        })
    }

    fn archived(session: &str, sequence: u32) -> EngineEvent {
        EngineEvent {
            sequence,
            update: EngineUpdate::SessionArchived {
                session_id: session.into(),
            },
        }
    }

    #[test]
    fn undo_targets_the_first_archive_event_even_after_later_project_updates() {
        let now = Instant::now();
        for event_first in [false, true] {
            let mut undo = requested();
            undo.observe(&archived("other", 41));
            if event_first {
                undo.observe(&archived("one", 42));
                undo.observe(&archived("one", 43));
            }
            assert!(!undo.publish(now));
            undo.receipt("archive", &receipt("archive", "one"));
            if !event_first {
                assert!(!undo.publish(now));
                undo.observe(&archived("one", 42));
            }
            assert!(undo.publish(now));
            undo.observe(&archived("one", 44));
            assert!(undo.begin_restore("old", "epoch", now).is_none());
            assert!(undo.begin_restore("archive", "later", now).is_none());
            let (command, target) = undo.begin_restore("archive", "epoch", now).unwrap();
            assert_eq!(command.session_id(), Some("one"));
            assert_eq!(target, LocalTarget::undo_archive("epoch", "one", 42));
            assert!(undo.begin_restore("archive", "epoch", now).is_none());
        }
    }

    #[test]
    fn a_full_dispatcher_keeps_undo_available_until_the_original_deadline() {
        let now = Instant::now();
        let mut undo = requested();
        undo.observe(&archived("one", 41));
        undo.receipt("archive", &receipt("archive", "one"));
        assert!(undo.publish(now));
        let (_, first) = undo.begin_restore("archive", "epoch", now).unwrap();
        undo.restore_submitted(false);
        assert!(
            undo.begin_restore("archive", "epoch", now + OFFER)
                .is_none()
        );
        let (_, second) = undo
            .begin_restore("archive", "epoch", now + Duration::from_secs(1))
            .unwrap();
        assert_eq!(first, second);
        undo.restore_submitted(true);
        assert!(undo.offered(now + Duration::from_secs(1)).is_none());
        assert!(undo.begin_restore("archive", "epoch", now).is_none());
    }

    #[test]
    fn another_archive_cannot_replace_a_request_awaiting_either_confirmation() {
        let now = Instant::now();
        for event_first in [false, true] {
            let mut undo = requested();
            if event_first {
                undo.observe(&archived("one", 42));
            } else {
                undo.receipt("archive", &receipt("archive", "one"));
            }
            assert!(request(&mut undo, "second", "two").is_none());
            if event_first {
                undo.receipt("archive", &receipt("archive", "one"));
            } else {
                undo.observe(&archived("one", 42));
            }
            assert!(undo.publish(now));
            assert_eq!(undo.offered(now).unwrap().session, "one");
            assert!(request(&mut undo, "second", "two").is_some());
            assert!(undo.begin_restore("archive", "epoch", now).is_none());
            undo.receipt("second", &Err("busy".into()));
            assert!(undo.begin_restore("archive", "epoch", now).is_some());
            assert!(request(&mut undo, "third", "three").is_none());
        }
    }

    #[test]
    fn a_later_archive_of_the_same_session_cannot_revive_the_old_offer() {
        let now = Instant::now();
        for first_confirmed in [false, true] {
            let mut undo = requested();
            undo.observe(&archived("one", 41));
            if first_confirmed {
                undo.receipt("archive", &receipt("archive", "one"));
                assert!(undo.publish(now));
            }
            undo.active("one", 42);
            undo.observe(&archived("one", 43));
            undo.receipt("archive", &receipt("archive", "one"));
            assert!(!undo.publish(now));
            assert!(undo.begin_restore("archive", "epoch", now).is_none());
        }
    }

    #[test]
    fn a_rearchive_before_the_restore_receipt_cannot_take_focus() {
        let now = Instant::now();
        let mut undo = requested();
        undo.observe(&archived("one", 41));
        undo.receipt("archive", &receipt("archive", "one"));
        assert!(undo.publish(now));
        let (restore, _) = undo.begin_restore("archive", "epoch", now).unwrap();
        undo.active("one", 42);
        undo.observe(&archived("one", 43));
        assert!(!undo.receipt(restore.id(), &receipt(restore.id(), "one")));
        assert!(undo.reopen(4).is_none());
        assert!(request(&mut undo, "next", "two").is_some());
    }

    #[test]
    fn removal_expiry_and_unverified_receipts_prevent_restore() {
        let now = Instant::now();
        for bad in [
            receipt("old", "one"),
            receipt("archive", "other"),
            Err("offline".into()),
        ] {
            let mut undo = requested();
            undo.observe(&archived("one", 41));
            undo.receipt("archive", &bad);
            assert!(!undo.publish(now));
            assert!(request(&mut undo, "retry", "one").is_some());
        }
        let mut undo = requested();
        undo.observe(&archived("one", 41));
        undo.receipt("archive", &receipt("archive", "one"));
        assert!(undo.publish(now));
        let expires = now + Duration::from_secs(8);
        assert!(undo.offered(expires - Duration::from_millis(1)).is_some());
        assert!(undo.begin_restore("archive", "epoch", expires).is_none());
        undo.observe(&EngineEvent {
            sequence: 42,
            update: EngineUpdate::SessionRemoved {
                session_id: "one".into(),
            },
        });
        assert!(undo.begin_restore("archive", "epoch", now).is_none());
    }

    #[test]
    fn a_background_archive_or_a_refused_restore_never_takes_focus() {
        for background in [true, false] {
            let now = Instant::now();
            let mut undo = requested();
            if background {
                undo.archive.as_mut().unwrap().origin = None;
            }
            undo.receipt("archive", &receipt("archive", "one"));
            undo.observe(&archived("one", 41));
            assert!(undo.publish(now));
            let (restore, _) = undo.begin_restore("archive", "epoch", now).unwrap();
            undo.active("one", 42);
            assert!(undo.reopen(4).is_none());
            let result = if background {
                receipt(restore.id(), "one")
            } else {
                Err("declined".into())
            };
            undo.receipt(restore.id(), &result);
            assert!(undo.reopen(4).is_none());
        }
    }

    #[test]
    fn a_deferred_close_follows_the_offer_or_restore_only_without_intervening_edits() {
        let now = Instant::now();
        for submitted in [false, true] {
            for before in [4, 5] {
                let mut undo = requested();
                undo.observe(&archived("one", 41));
                undo.follow_close(7, 4, 4); // Draft save failed.
                undo.receipt("archive", &receipt("archive", "one"));
                assert!(undo.publish(now));
                if !submitted {
                    undo.follow_close(7, before, before + 1);
                }
                let (command, _) = undo.begin_restore("archive", "epoch", now).unwrap();
                undo.restore_submitted(true);
                if submitted {
                    undo.follow_close(7, before, before + 1);
                }
                undo.active("one", 42);
                undo.receipt(command.id(), &receipt(command.id(), "one"));
                assert_eq!(
                    undo.reopen(before + 1).as_deref(),
                    (before == 4).then_some("one")
                );
            }
        }
    }

    #[test]
    fn restoring_follows_the_automatic_close_but_never_a_later_selection_or_edit() {
        let now = Instant::now();
        for revision in [5, 6] {
            let mut undo = requested();
            undo.observe(&archived("one", 41));
            undo.follow_close(7, 4, 5);
            undo.receipt("archive", &receipt("archive", "one"));
            assert!(undo.publish(now));
            let (command, _) = undo.begin_restore("archive", "epoch", now).unwrap();
            undo.observe(&archived("one", 42));
            undo.receipt(command.id(), &receipt(command.id(), "one"));
            assert!(undo.reopen(revision).is_none());
            undo.active("one", 43);
            assert_eq!(
                undo.reopen(revision).as_deref(),
                (revision == 5).then_some("one")
            );
            assert!(undo.reopen(revision).is_none());
        }
    }
}
