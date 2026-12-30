//! One inventory per palette. Stable source indices are never reused for a
//! different computer. A missing route drops that source's reads and rows.
use super::*;
use crate::{
    activity::state::session_state,
    peer::ActivityLease,
    remote::{Peer, SearchHit, owned_read},
};
use std::collections::HashMap;

#[derive(Clone, PartialEq)]
pub struct PeerChoice {
    pub peer: Peer,
    pub grant: crate::remote::ReadGrant,
    pub label: String,
    pub epoch: String,
    pub query: String,
    pub session: String,
    pub hit: Option<SearchHit>,
    title: String,
    floor: u32,
    view: gpui::EntityId,
    generation: u64,
}

impl PeerChoice {
    // After a discard dialog the previous confirmation can no longer
    // authorize switching. Read the precise title or Item again.
    pub async fn confirm(&mut self, remote: &crate::remote::Remote) -> Result<(), String> {
        if let Some(hit) = &mut self.hit {
            *hit = SearchHit::new(hit.hit().clone());
            hit.confirm(remote, &self.peer, &self.epoch).await?;
            Ok(())
        } else {
            remote
                .confirm_title(
                    &self.peer,
                    &self.epoch,
                    self.floor,
                    &self.session,
                    &self.title,
                )
                .await
        }
    }
}

impl std::fmt::Debug for PeerChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PeerChoice").finish_non_exhaustive()
    }
}

pub(super) struct Computer {
    binding: crate::remote::ReadGrant,
    peer: Option<Peer>,
    pub label: String,
    pub page: Option<SessionSearchResults>,
    pub rows: HashMap<String, context::Row>,
    pub task: Option<Task<()>>,
}

impl SearchView {
    pub fn current_choice(&self, choice: &PeerChoice, view: gpui::EntityId) -> bool {
        choice.view == view
            && choice.generation == self.generation
            && !self.is_find()
            && self.remote.readable(&choice.peer)
            && self.computers.iter().any(|c| {
                c.peer.as_ref() == Some(&choice.peer)
                    && c.binding == choice.grant
                    && c.label == choice.label
                    && c.page.as_ref().is_some_and(|p| {
                        p.epoch == choice.epoch
                            && p.query == choice.query
                            && match &choice.hit {
                                Some(hit) => {
                                    hit.hit().session_id == choice.session
                                        && p.messages.contains(hit.hit())
                                }
                                None => p.sessions.iter().any(|s| s.session_id == choice.session),
                            }
                    })
            })
    }

    pub(super) fn choose_computer(
        &mut self,
        index: usize,
        session: String,
        hit: Option<SessionMessageMatch>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(c) = self.computers.get(index) else {
            return;
        };
        let (Some(peer), Some(page), Some(row)) = (&c.peer, &c.page, c.rows.get(&session)) else {
            return;
        };
        if !self.remote.readable(peer) {
            self.unavailable(window, cx);
            return;
        }
        let title = row.title.clone();
        let floor = page.sequence;
        let ticket = self.generation;
        let mut choice = Box::new(PeerChoice {
            peer: peer.clone(),
            grant: c.binding.clone(),
            label: c.label.clone(),
            epoch: page.epoch.clone(),
            query: page.query.clone(),
            session,
            hit: hit.map(SearchHit::new),
            title,
            floor,
            view: cx.entity_id(),
            generation: ticket,
        });
        let remote = self.remote.clone();
        // The results are hidden while opening. Keep the chosen page for
        // current_choice, but cancel the other reads ahead of confirmation.
        for computer in &mut self.computers {
            computer.task = None;
        }
        let limit = self.remote_reads.clone();
        self.opening = true;
        cx.notify();
        self.open_task = Some(cx.spawn_in(window, async move |this, cx| {
            let checked = owned_read(async move {
                let _permit = limit.acquire().await.ok()?;
                if !remote.readable(&choice.peer) {
                    return None;
                }
                choice.confirm(&remote).await.ok()?;
                Some(choice)
            })
            .await;
            let _ = this.update_in(cx, |view, window, cx| {
                if ticket != view.generation {
                    return;
                }
                view.opening = false;
                if let Ok(Some(choice)) = checked
                    && view.current_choice(&choice, cx.entity_id())
                {
                    cx.emit(SearchEvent::OpenPeer(choice));
                    cx.notify();
                } else {
                    view.unavailable(window, cx);
                }
            });
        }));
    }

    pub(super) fn watch_computers(&mut self, cx: &mut Context<Self>) {
        let remote = self.remote.clone();
        let mut grants = remote.grant_changes();
        // No account discovery just to open local search. The shared directory
        // is populated by the account, Activity and archive owners.
        if !grants.borrow().as_ref().is_some_and(|d| d.has_read_grant()) {
            self.discovering = false;
            return;
        }
        self.inventory = Some(cx.spawn(async move |this, cx| {
            let inventory = ActivityLease::new(grants.clone())
                .read(remote.clone())
                .await;
            let _ = this.update(cx, |view, cx| {
                if view.is_find() {
                    return;
                }
                view.discovering = false;
                view.inventory_failed = !inventory.confirmed();
                let current = grants.borrow();
                view.computers = inventory
                    .archives
                    .into_iter()
                    .filter(|device| {
                        current
                            .as_ref()
                            .is_some_and(|d| device.binding.retained_by(d))
                    })
                    .map(|device| Computer {
                        binding: device.binding,
                        peer: device
                            .peer
                            .filter(|peer| current.as_ref().is_some_and(|d| d.lists(peer))),
                        label: device.label,
                        page: None,
                        rows: HashMap::new(),
                        task: None,
                    })
                    .collect();
                drop(current);
                view.search_computers(cx);
                cx.notify();
            });
            while grants.changed().await.is_ok() {
                if this
                    .update(cx, |view, cx| {
                        let current = grants.borrow();
                        for computer in &mut view.computers {
                            let visible = current
                                .as_ref()
                                .is_some_and(|d| computer.binding.retained_by(d));
                            if !visible {
                                computer.label.clear();
                            }
                            if !visible
                                || computer.peer.as_ref().is_some_and(|peer| {
                                    !current.as_ref().is_some_and(|d| d.lists(peer))
                                })
                            {
                                computer.peer = None;
                                computer.page = None;
                                computer.rows.clear();
                                computer.task = None;
                                cx.notify();
                            }
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
    }

    pub(super) fn search_computers(&mut self, cx: &mut Context<Self>) {
        if self.computers.is_empty() {
            return;
        }
        let ticket = self.generation;
        for (index, c) in self.computers.iter_mut().enumerate() {
            c.task = None;
            c.page = None;
            c.rows.clear();
            let Some(peer) = c.peer.clone() else { continue };
            if self.opening || asks_for_actions(&self.query) || !self.remote.readable(&peer) {
                continue;
            }
            let input = SessionSearchQuery {
                query: self.query.trim().into(),
                active_session_id: None,
                picked_session_id: self.context.picks.peer_pick(&c.binding, &self.query),
            };
            let remote = self.remote.clone();
            let limit = self.remote_reads.clone();
            c.task = Some(cx.spawn(async move |this, cx| {
                if !input.query.is_empty() {
                    cx.background_executor().timer(PALETTE_DEBOUNCE).await;
                }
                let Ok(permit) = limit.acquire_owned().await else {
                    return;
                };
                let target = peer.clone();
                // Hold the permit until the owned job finishes or is actually
                // dropped, including cancellation by a newer query.
                let answer = owned_read(async move {
                    let _permit = permit;
                    remote.search_palette(&target, input).await
                })
                .await;
                let _ = this.update(cx, |view, cx| {
                    if view.generation != ticket {
                        return;
                    }
                    let Some(c) = view
                        .computers
                        .get_mut(index)
                        .filter(|c| c.peer.as_ref() == Some(&peer))
                    else {
                        return;
                    };
                    c.task = None;
                    if let Ok(Ok((page, rows))) = answer
                        && view.remote.readable(&peer)
                    {
                        for s in rows {
                            c.rows.insert(
                                s.id.clone(),
                                context::Row {
                                    state: session_state(&s, false),
                                    title: s.title,
                                    provider: s.provider,
                                    unread: s.unread,
                                    project: c.label.clone(),
                                },
                            );
                        }
                        c.page = Some(page);
                    }
                    cx.notify();
                });
            }));
        }
    }
}
