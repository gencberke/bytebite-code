//! The child first proves isolation using trusted documents. Only then is
//! one confined read allowed. Each continuation belongs to the same attempt.
use super::*;

const TIMEOUT: Duration = Duration::from_secs(12);
const TIMEOUT_MESSAGE: &str = "Page timed out.";

impl Desktop {
    pub(super) fn start_page(
        &mut self,
        page: Page,
        manual: bool,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        if !preview::SUPPORTED
            || self.pages.read(cx).entries.contains_key(&page.id)
            || self.pages.read(cx).live() >= 2
            || self.pages.read(cx).expanded.is_some()
            || !self.page_wanted(&page, window, cx, true)
        {
            return;
        }
        let target = page.target();
        if !manual && self.pages.read(cx).recovery.read(cx).held(&target) {
            return;
        }
        let marker = self.pages.read(cx).recovery.read(cx).prepare(&target);
        let (escape, events) = async_channel::bounded(1);
        let (failure, failures) = async_channel::bounded(1);
        let start = Instant::now();
        let key = page.id.clone();
        let stamp = id();
        let card = Card {
            page: page.clone(),
            expand: cx.focus_handle().tab_stop(true),
            stamp: stamp.clone(),
            host: None,
            error: marker.as_ref().err().cloned(),
            ready: false,
            isolated: false,
            reading: None,
            pending: None,
        };
        self.pages
            .update(cx, |pages, _| pages.entries.insert(key.clone(), card));
        #[cfg(feature = "driver")]
        {
            self.pages.update(cx, |pages, _| pages.driver_starts += 1);
        }
        cx.notify();
        let Ok(marker) = marker else { return };

        let escape_key = key.clone();
        let ticket = stamp.clone();
        cx.spawn_in(window, async move |this, cx| {
            while events.recv().await.is_ok() {
                if this
                    .update_in(cx, |this, window, cx| {
                        let pages = this.pages.read(cx);
                        let Some(card) = pages.get(&escape_key, &ticket) else {
                            return;
                        };
                        if pages.expanded.as_ref() == Some(&escape_key) {
                            this.return_from_page(window, cx);
                        } else if this.in_file_viewer(&card.page) {
                            #[cfg(any(target_os = "windows", target_os = "macos"))]
                            if let Some(host) = &card.host {
                                host.focus_parent();
                            }
                            this.close_file_viewer(window, cx);
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();

        // WebKit/WebView2 or the sandbox worker may also exit after load.
        let failed_key = key.clone();
        let ticket = stamp.clone();
        cx.spawn_in(window, async move |this, cx| {
            if failures.recv().await.is_ok() {
                let _ = this.update_in(cx, |this, _, cx| {
                    this.pages.update(cx, |pages, _| {
                        pages.fail(
                            &failed_key,
                            &ticket,
                            "The isolated page stopped. Open the source or try again.".into(),
                        )
                    });
                    cx.notify();
                });
            }
        })
        .detach();

        let video = match &page.origin {
            Origin::File(file) if file.target.is_video() => {
                let Some((player, pauses, millis)) = self.watch_file(file, cx) else {
                    self.pages.update(cx, |pages, _| pages.entries.remove(&key));
                    return;
                };
                let player_key = key.clone();
                let ticket = stamp.clone();
                cx.spawn_in(window, async move |this, cx| {
                    while pauses.recv().await.is_ok() {
                        if !matches!(
                            this.update_in(cx, |this, _, cx| {
                                let host = this
                                    .pages
                                    .read(cx)
                                    .get(&player_key, &ticket)?
                                    .host
                                    .as_ref()?;
                                host.pause_video();
                                Some(())
                            }),
                            Ok(Some(()))
                        ) {
                            break;
                        }
                    }
                })
                .detach();
                Some((player, millis))
            }
            _ => None,
        };
        let engine = self.host.workspace.clone();
        cx.spawn_in(window, async move |this, cx| {
            // The native child may enter its own message loop while opening.
            // Reserve and revalidate the attempt on both sides of that call.
            let valid = |this: &mut Desktop, w: &mut Window, cx: &mut Cx| {
                if !this
                    .pages
                    .read(cx)
                    .get(&key, &stamp)
                    .is_some_and(|card| card.error.is_none())
                {
                    return false;
                }
                if this.card_wanted(&key, w, cx, true) {
                    return true;
                }
                this.pages.update(cx, |pages, _| pages.remove(&key));
                cx.notify();
                false
            };
            if !matches!(this.update_in(cx, valid), Ok(true)) {
                return;
            }
            let host = preview::PageHost::open(cx, Some(failure), move || {
                let _ = escape.try_send(());
            });
            let Ok(true) = this.update_in(cx, |this, w, cx| {
                if !valid(this, w, cx) {
                    return false;
                }
                match host {
                    Ok(host) => {
                        #[cfg(feature = "driver")]
                        this.pages
                            .read(cx)
                            .observations
                            .borrow_mut()
                            .push(host.observe_child());
                        this.pages.update(cx, |pages, _| {
                            pages.entries.get_mut(&key).expect("verified attempt").host =
                                Some(std::rc::Rc::new(host));
                        });
                        cx.notify();
                        true
                    }
                    Err(error) => {
                        this.pages
                            .update(cx, |pages, _| pages.fail(&key, &stamp, error));
                        cx.notify();
                        false
                    }
                }
            }) else {
                return;
            };
            let mut offered = false;
            let result: Result<(), String> = loop {
                if start.elapsed() >= TIMEOUT {
                    break Err(TIMEOUT_MESSAGE.into());
                }
                let Ok(Some(status)) = this.update_in(cx, |this, w, cx| {
                    if !this.running(&page, &stamp, w, cx, false) {
                        return None;
                    }
                    let host = this.pages.read(cx).get(&key, &stamp)?.host.as_ref()?;
                    Some(if offered {
                        host.loaded()
                    } else {
                        host.isolated()
                    })
                }) else {
                    return;
                };
                match status {
                    Err(error) => break Err(error),
                    Ok(true) if offered => break Ok(()),
                    Ok(true) => {
                        let Ok(Some(read)) = this.update_in(cx, |this, w, cx| {
                            if !this.running(&page, &stamp, w, cx, true) {
                                return None;
                            }
                            this.pages.update(cx, |pages, _| {
                                let card = pages.get_mut(&key, &stamp)?;
                                card.isolated = true;
                                let resume = if let Some((playback, millis)) = &video {
                                    std::rc::Rc::get_mut(card.host.as_mut()?)?
                                        .watch_video(playback.clone());
                                    Some(*millis)
                                } else {
                                    None
                                };
                                let reader = engine.clone();
                                let session = page.session.clone();
                                let path = page.path.clone();
                                let file = match &page.origin {
                                    Origin::File(selection) => Some(selection.target.clone()),
                                    Origin::Reply { .. } => None,
                                };
                                let marker = marker.clone();
                                let read = tokio::spawn(async move {
                                    let remaining = TIMEOUT.saturating_sub(start.elapsed());
                                    tokio::time::timeout(remaining, async move {
                                        if let Some(file) = &file {
                                            file.verify_revision(&reader).await?;
                                        }
                                        let html = match (&file, resume) {
                                            (Some(target), Some(millis)) => {
                                                target.read_video(&reader, millis).await?
                                            }
                                            _ => {
                                                let html =
                                                    preview::read_page(&reader, session, path)
                                                        .await?;
                                                if let Some(target) = &file {
                                                    target.verify_content(&html)?;
                                                }
                                                html
                                            }
                                        };
                                        if let Some(target) = &file {
                                            target.verify_revision(&reader).await?;
                                        }
                                        let note = tokio::task::spawn_blocking(move || {
                                            Pending::record(marker)
                                        })
                                        .await
                                        .map_err(|_| "Could not protect this page on restart.")??;
                                        Ok::<_, String>((html, note))
                                    })
                                    .await
                                    .unwrap_or_else(|_| Err(TIMEOUT_MESSAGE.into()))
                                });
                                card.reading = Some(read.abort_handle());
                                Some(read)
                            })
                        }) else {
                            return;
                        };
                        let (html, note) = match read.await {
                            Ok(Ok(data)) => data,
                            Ok(Err(error)) => break Err(error),
                            Err(_) => break Err("Could not read this workspace page.".into()),
                        };
                        let Ok(Some(show)) = this.update_in(cx, |this, w, cx| {
                            if !this.running(&page, &stamp, w, cx, true) {
                                return None;
                            }
                            let shown = this.pages.update(cx, |pages, _| {
                                let card = pages.get_mut(&key, &stamp)?;
                                card.reading = None;
                                if start.elapsed() >= TIMEOUT {
                                    return Some(Err(TIMEOUT_MESSAGE.into()));
                                }
                                card.pending = Some(note);
                                Some(std::rc::Rc::get_mut(card.host.as_mut()?)?.show(html))
                            });
                            cx.notify();
                            shown
                        }) else {
                            return;
                        };
                        if let Err(error) = show {
                            break Err(error);
                        }
                        offered = true;
                    }
                    Ok(false) => {}
                }
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
            };
            let Ok(true) = this.update_in(cx, |this, w, cx| {
                if !this.running(&page, &stamp, w, cx, false) {
                    return false;
                }
                if let Err(error) = result {
                    this.pages
                        .update(cx, |pages, _| pages.fail(&key, &stamp, error));
                    cx.notify();
                    return false;
                }
                // running() has just proved this attempt still owns its card.
                this.pages.update(cx, |pages, _| {
                    if let Some(card) = pages.get_mut(&key, &stamp) {
                        card.ready = true;
                    }
                });
                this.focus_viewer_video(&key, w, cx);
                tokio::task::spawn_blocking(move || engine.set_page_previews(true));
                cx.notify();
                true
            }) else {
                return;
            };
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let _ = this.update_in(cx, |this, w, cx| {
                if !this.running(&page, &stamp, w, cx, false) {
                    return;
                }
                let note = this
                    .pages
                    .update(cx, |pages, _| pages.get_mut(&key, &stamp)?.pending.take());
                if let Some(note) = note {
                    let recovery = this.pages.read(cx).recovery.clone();
                    recovery.update(cx, |r, _| r.responsive(note));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// A file moves between the window and the side panel while its page runs.
    fn card_wanted(&self, id: &str, w: &mut Window, cx: &mut Cx, verify: bool) -> bool {
        let page = self.pages.read(cx).entries.get(id);
        let page = page.map(|card| card.page.clone());
        page.is_some_and(|page| self.page_wanted(&page, w, cx, verify))
    }

    fn running(
        &mut self,
        page: &Page,
        stamp: &str,
        w: &mut Window,
        cx: &mut Cx,
        verify: bool,
    ) -> bool {
        if !self
            .pages
            .read(cx)
            .get(&page.id, stamp)
            .is_some_and(|card| card.host.is_some())
        {
            return false;
        }
        if self.card_wanted(&page.id, w, cx, verify) {
            return true;
        }
        self.pages.update(cx, |pages, _| pages.remove(&page.id));
        cx.notify();
        false
    }
}
