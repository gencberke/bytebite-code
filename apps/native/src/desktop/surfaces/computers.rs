//! Check remote destinations before changing the window's active computer.
//! Remote drafts stay parked until the checked switch commits in this window.
use super::*;
use crate::remote::archive::Archived;

#[derive(Clone)]
pub(in crate::desktop) enum Listed {
    Active { epoch: String, session: String },
    Project(crate::peer::ProjectStart),
    Archived(Archived),
    Search(Box<crate::search::PeerChoice>),
}

impl Listed {
    fn destination(&self) -> crate::peer::Destination {
        let session = match self {
            Self::Active { session, .. } => session,
            Self::Project(start) => &start.session,
            Self::Archived(row) => &row.session,
            Self::Search(hit) => &hit.session,
        };
        crate::peer::Destination {
            epoch: Some(self.epoch().to_owned()),
            session: Some(session.clone()),
            archived: matches!(self, Self::Archived(_)),
            starting: matches!(self, Self::Project(_)),
            project: match self {
                Self::Project(start) => Some(start.clone()),
                _ => None,
            },
        }
    }

    fn epoch(&self) -> &str {
        match self {
            Self::Active { epoch, .. } => epoch,
            Self::Project(start) => &start.epoch,
            Self::Archived(row) => &row.epoch,
            Self::Search(hit) => &hit.epoch,
        }
    }

    fn current(&self, desktop: &Desktop, peer: &crate::remote::Peer, cx: &Cx) -> bool {
        match self {
            Self::Active { epoch, session } => desktop
                .sidebar
                .read(cx)
                .listed_peer(peer, epoch, session, cx),
            Self::Project(start) => desktop.sidebar.read(cx).listed_project(peer, start),
            Self::Archived(row) => {
                &row.peer == peer && desktop.sidebar.read(cx).listed_archive(row, cx)
            }
            Self::Search(hit) => {
                &hit.peer == peer
                    && desktop
                        .search
                        .as_ref()
                        .is_some_and(|s| s.read(cx).current_choice(hit, s.entity_id()))
            }
        }
    }
}

// A Settings or machine-picker click has no listed epoch. Pin the actual
// store before presenting a destructive option, then verify it again on OK.
async fn check_destination(
    remote: Remote,
    peer: crate::remote::Peer,
    label: String,
    target: Option<Listed>,
) -> Option<String> {
    crate::remote::owned_read(async move {
        tokio::time::timeout(Duration::from_secs(8), async {
            let epoch = remote.visit_epoch(&peer, &label).await.ok()?;
            if let Some(row) = target {
                if row.epoch() != epoch {
                    return None;
                }
                let session = match &row {
                    Listed::Active { session, .. } => session,
                    Listed::Project(start) => &start.session,
                    Listed::Archived(entry) => &entry.session,
                    Listed::Search(hit) => &hit.session,
                };
                let view = remote.control(&peer, session, &epoch).await.ok()?;
                if let Listed::Project(start) = &row
                    && !start.accepts(&view)
                {
                    return None;
                }
                match (row, view.control.summary.archive) {
                    (Listed::Active { .. } | Listed::Project(_), None) => {}
                    (Listed::Search(mut hit), None) => hit.confirm(&remote).await.ok()?,
                    (Listed::Archived(entry), Some(stamp)) if entry.matches(stamp) => {}
                    _ => return None,
                }
            }
            remote.cursor(&peer).await.ok()?;
            Some(epoch)
        })
        .await
        .ok()
        .flatten()
    })
    .await
    .ok()
    .flatten()
}

impl Desktop {
    pub(in crate::desktop) fn open_peer(
        &mut self,
        peer: crate::remote::Peer,
        label: String,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        self.open_peer_at(peer, label, None, window, cx);
    }

    pub(in crate::desktop) fn open_peer_at(
        &mut self,
        peer: crate::remote::Peer,
        label: String,
        target: Option<Listed>,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        if self.closing()
            || self.state(cx).switching_peer
            || !self.dismiss(cx)
            || !self.preferences.read(cx).can_close()
        {
            return;
        }
        if target
            .as_ref()
            .is_some_and(|row| !row.current(self, &peer, cx))
        {
            return;
        }
        use crate::peer::Switch;
        let destination = target.as_ref().map(Listed::destination).unwrap_or_default();
        if let Some(key) = self.readers.existing(&peer, &destination, cx)
            && self.remote.readable(&peer)
            && (self.reader_for(key).is_some()
                || self.readers.live().iter().any(|(p, _)| p == &peer)
                || self
                    .remote_drafts
                    .review(
                        &peer,
                        destination.epoch.as_deref().unwrap_or_default(),
                        &self.readers.live(),
                    )
                    .is_none())
        {
            self.focus_reader(key, window, cx);
            if self.state(cx).focused_tab() == key
                && let Some(Listed::Search(choice)) = target
                && let Some(view) = self.reader_for(key).cloned()
            {
                self.search_picks
                    .remember_peer(&choice.grant, &choice.query, &choice.session);
                if let Some(hit) = choice.hit {
                    view.update(cx, |v, cx| {
                        v.reveal_hit(&choice.epoch, &choice.session, hit, cx)
                    });
                }
            }
            return;
        }
        if !self.remote_drafts.is_empty() {
            // A directory change can be pending on the observer.
            let grants = self.remote.grant_changes();
            let directory = grants.borrow();
            if let Some(directory) = directory.as_ref() {
                self.remote_drafts.reconcile(directory);
            }
            if !directory.as_ref().is_some_and(|d| d.lists(&peer)) {
                self.notices.show(
                    "Check the connection before opening this computer.".into(),
                    cx,
                );
                cx.notify();
                return;
            }
        }
        let epoch = target.as_ref().map(Listed::epoch);
        let initial = match self
            .remote_drafts
            .take_for_epoch(&peer, epoch, &self.readers.live())
        {
            Ok(retained) => return self.enter_peer(peer, label, target, retained, window, cx),
            Err(Switch::Mounted) => {
                if let Some(key) =
                    self.open_related_reader(peer.clone(), label, destination, window, cx)
                {
                    match target {
                        Some(Listed::Project(start)) => self.sidebar.update(cx, |s, _| {
                            s.sidebar_state.project_starts.remember(&peer, start)
                        }),
                        Some(Listed::Search(choice)) => {
                            self.search_picks.remember_peer(
                                &choice.grant,
                                &choice.query,
                                &choice.session,
                            );
                            if let Some(hit) = choice.hit
                                && let Some(view) = self.reader_for(key)
                            {
                                view.update(cx, |v, cx| {
                                    v.reveal_hit(&choice.epoch, &choice.session, hit, cx)
                                });
                            }
                        }
                        _ => {}
                    }
                }
                return;
            }
            Err(reason) => reason,
        };
        let origin = |this: &Desktop, cx: &Cx| {
            (
                this.state(cx).navigation_revision,
                this.state(cx).focused_tab(),
                this.state(cx).settings,
                this.preferences.read(cx).active_page(),
                this.state(cx).library,
                this.search.as_ref().map(|s| s.entity_id()),
            )
        };
        let start = origin(self, cx);
        let remote = self.remote.clone();
        self.window_state.update(cx, |s, _| s.switching_peer = true);
        cx.spawn_in(window, async move |this, cx| {
            let valid = |desktop: &Desktop, cx: &Cx| {
                !desktop.closing()
                    && desktop.preferences.read(cx).can_close()
                    && origin(desktop, cx) == start
                    && remote.readable(&peer)
                    && target
                        .as_ref()
                        .is_none_or(|row| row.current(desktop, &peer, cx))
            };
            let probe = || check_destination(remote.clone(), peer.clone(), label.clone(), target.clone());
            let result = async {
                let epoch = probe().await.ok_or(())?;
                let review = this
                    .update_in(cx, |desktop, window, cx| {
                        if !valid(desktop, cx)
                            || desktop.modal_blocks_input(window, cx)
                            || desktop.remote_drafts.pending(&peer, &desktop.readers.live()).as_ref() != Some(&initial)
                        {
                            return Err(());
                        }
                        Ok(desktop.remote_drafts.review(&peer, &epoch, &desktop.readers.live()))
                    })
                    .map_err(|_| ())??;
                let choice = match review {
                    // No Session was selected and the current store matches.
                    None => return Ok(Some((epoch, None))),
                    Some(Switch::Conflict(visit)) => visit,
                    Some(Switch::Mounted) => return Err(()),
                    Some(Switch::Full(visits)) => {
                        // A name alone cannot identify one of two identically named visits.
                        let choices = visits
                            .iter()
                            .filter(|v| v.identifiable(&visits))
                            .collect::<Vec<_>>();
                        if choices.is_empty() {
                            let _ = this.update_in(cx, |desktop, _, cx| {
                                desktop.notices.show("Close a computer or finish its unsaved work. No saved visit can be safely discarded.".into(), cx);
                                cx.notify();
                            });
                            return Ok(None);
                        }
                        let mut buttons = vec![PromptButton::cancel("Cancel")];
                        buttons.extend(
                            choices
                                .iter()
                                .map(|v| PromptButton::new(format!("Choose {}…", v.label))),
                        );
                        let picker = this
                            .update_in(cx, |_, window, cx| {
                                window.prompt(
                                    PromptLevel::Warning,
                                    "Four computers are open or have unsaved work",
                                    Some("Choose which computer’s unsaved work to discard. You’ll be asked to confirm."),
                                    &buttons,
                                    cx,
                                )
                            })
                            .map_err(|_| ())?;
                        let Some(i) = picker.await.ok().and_then(|i| i.checked_sub(1)) else {
                            return Ok(None);
                        };
                        choices.into_iter().nth(i).cloned().ok_or(())?
                    }
                };
                let title = format!(
                    "Discard unsaved work from the previous visit to {}?",
                    choice.label
                );
                let detail = format!(
                    "Attachments, unsent answers, draft edits and queue edits from that visit will be lost. Other visits are unaffected. Continue to {label}?"
                );
                let answer = this
                    .update_in(cx, |desktop, window, cx| {
                        if !valid(desktop, cx)
                            || desktop.modal_blocks_input(window, cx)
                            || desktop.remote_drafts.review(&peer, &epoch, &desktop.readers.live()).as_ref() != Some(&initial)
                        {
                            return None;
                        }
                        Some(window.prompt(
                            PromptLevel::Warning,
                            &title,
                            Some(&detail),
                            &[
                                PromptButton::cancel("Cancel"),
                                PromptButton::new("Discard and switch"),
                            ],
                            cx,
                        ))
                    })
                    .map_err(|_| ())?
                    .ok_or(())?;
                if answer.await != Ok(1) {
                    return Ok(None);
                }
                if probe().await.as_ref() != Some(&epoch) {
                    return Err(());
                }
                Ok(Some((epoch, Some(choice))))
            }.await;
            let _ = this.update_in(cx, |desktop, window, cx| {
                desktop.window_state.update(cx, |s, _| s.switching_peer = false);
                if let Ok(None) = result {
                    return;
                }
                if let Ok(Some((epoch, choice))) = result
                    && valid(desktop, cx)
                    && !desktop.modal_blocks_input(window, cx)
                {
                    let grants = remote.grant_changes();
                    let directory = grants.borrow();
                    if let Some(d) = directory.as_ref().filter(|d| d.lists(&peer)) {
                        desktop.remote_drafts.reconcile(d);
                        let retained = desktop.remote_drafts.resolve(&peer, &epoch, &initial, choice.as_ref(), &desktop.readers.live());
                        drop(directory);
                        if let Some(retained) = retained {
                            return desktop.enter_peer(
                                peer.clone(),
                                label.clone(),
                                target.clone(),
                                retained,
                                window,
                                cx,
                            );
                        }
                    }
                }
                desktop.notices.show("The connection or selection changed. Choose the computer again.".into(), cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn enter_peer(
        &mut self,
        peer: crate::remote::Peer,
        label: String,
        target: Option<Listed>,
        retained: Retained,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        let destination = target.as_ref().map(Listed::destination).unwrap_or_default();
        let existing = self.readers.existing(&peer, &destination, cx);
        let key = existing.unwrap_or(self.next_tab);
        let mut next = self.state(cx).layout.clone();
        let placed = if existing.is_some() {
            next.select(key).is_some()
        } else {
            next.open(self.state(cx).focused_tab(), key, false)
        };
        if !placed || !self.prepare_layout(&next, Some(key), window, cx) {
            let mut retained = retained;
            let returned = self.remote_drafts.put(label, &mut retained);
            debug_assert!(returned);
            return;
        }
        self.window_state.update(cx, |state, _| state.layout = next);
        if existing.is_none() {
            self.next_tab += 1;
        }
        if let Some(Listed::Project(start)) = &target {
            self.sidebar.update(cx, |s, _| {
                s.sidebar_state
                    .project_starts
                    .remember(&peer, start.clone())
            });
        }
        if let Some(Listed::Search(choice)) = &target {
            self.search_picks
                .remember_peer(&choice.grant, &choice.query, &choice.session);
        }
        self.sidebar.update(cx, |s, _| {
            s.sidebar_state.visiting_archive = destination.archived
        });
        self.mount_reader(
            key,
            peer,
            label,
            readers::ReaderInput::Parked(retained),
            window,
            cx,
            |view| {
                if let Some(Listed::Search(choice)) = target {
                    view.open_search(choice.epoch, choice.session, choice.hit);
                } else {
                    view.resume(destination);
                }
            },
        );
        self.reader_focused(key, window, cx);
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::desktop) fn mount_reader(
        &mut self,
        key: TabId,
        peer: crate::remote::Peer,
        label: String,
        input: readers::ReaderInput,
        window: &mut Window,
        cx: &mut Cx,
        seed: impl FnOnce(&mut PeerView),
    ) -> bool {
        let (retained, sibling) = match input {
            readers::ReaderInput::Shared { owner, replacing } => {
                (Retained::default(), Some((owner, replacing)))
            }
            readers::ReaderInput::Parked(work) => (work, None),
        };
        let view = cx.new(|cx| {
            let mut view = PeerView::new(
                self.remote.clone(),
                peer.clone(),
                label.clone(),
                Palette::current(cx),
                retained,
                self.attachment_budget.clone(),
                cx,
            );
            seed(&mut view);
            if sibling.is_none() {
                self.sidebar.update(cx, |s, _| {
                    s.sidebar_state.transfer_to_reader(&peer, &mut view)
                });
            }
            view.set_window_visible(self.usage_watch.visible, cx);
            view
        });
        if let Some((owner, replacing)) = sibling {
            let previous = replacing.and_then(|key| {
                let old = self.reader_for(key)?.clone();
                let destination = old.read(cx).destination();
                Some((key, old, destination))
            });
            if replacing.is_some() != previous.is_some()
                || !view.update(cx, |v, cx| {
                    let outgoing = previous
                        .as_ref()
                        .map(|(_, old, _)| (old, &mut self.remote_drafts));
                    v.share_with(&owner, outgoing, cx)
                })
            {
                self.notices.show(
                    "The other pane changed. Open this session again.".into(),
                    cx,
                );
                cx.notify();
                return false;
            }
            if let Some((key, _, destination)) = previous {
                self.reader_parked(key, destination, cx);
            }
        }
        cx.subscribe_in(
            &view,
            window,
            move |this, source, event: &PeerEvent, window, cx| {
                if this.reader_for(key) != Some(source) {
                    return;
                }
                let archive = this.sidebar.read(cx).sidebar_state.visiting_archive
                    && this.state(cx).sidebar
                    && this.archive.read(cx).tray().is_some();
                match event {
                    PeerEvent::Archived(row) => this.sidebar.update(cx, |rail, cx| {
                        rail.confirm_peer_archive(row.clone(), window, cx)
                    }),
                    _ if this.state(cx).focused_tab() != key => (),
                    PeerEvent::Edited => {
                        this.moved(cx);
                        this.supersede_traversal();
                    }
                    _ if !this.leave_peer(window, cx) => (),
                    PeerEvent::Close => {
                        this.sync_surface(window, cx);
                        if archive {
                            this.sidebar
                                .read(cx)
                                .archive_heading
                                .clone()
                                .focus(window, cx);
                        } else {
                            this.focus_editor(window, cx);
                        }
                    }
                    PeerEvent::Settings => this.show_settings(false, window, cx),
                }
            },
        )
        .detach();
        self.observe_reader(key, &view, cx);
        self.readers.register(key, peer, label, view, cx);
        true
    }
}
