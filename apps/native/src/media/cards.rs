use super::*;
use base64::Engine as _;
use bytebite_code_contracts::WorkspaceFileContent;
use gpui::{Image, ImageFormat, ObjectFit, Role, StyledImage, img, px};
use gpui_component::{
    IconName, Sizable,
    button::{Button, ButtonVariants},
    slider::Slider,
    tooltip::Tooltip,
};

const IMAGE_BUDGET: u64 = 64 * 1024 * 1024;
const PICTURES: usize = 24;
const RECHECK_AFTER: std::time::Duration = std::time::Duration::from_secs(1);

impl Media {
    pub(super) fn link(
        &self,
        path: &str,
        label: &str,
        p: Palette,
        cx: &Context<Self>,
    ) -> AnyElement {
        let generation = self.generation;
        let file = path.to_owned();
        let tip = file.clone();
        div()
            .id(format!("media-file-{path}"))
            .role(Role::Link)
            .tab_index(0)
            .focus_visible(|style| style.underline())
            .cursor_pointer()
            .truncate()
            .text_color(p.accent)
            .hover(|el| el.underline())
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .on_click(cx.listener(move |view, _, _, cx| {
                cx.stop_propagation();
                if generation == view.generation
                    && let Some(session_id) = &view.session
                {
                    if view.selection.take().is_some() {
                        cx.notify();
                    }
                    cx.emit(MediaEvent::OpenFile {
                        session_id: session_id.clone(),
                        path: file.clone(),
                    });
                }
            }))
            .child(label.to_owned())
            .into_any_element()
    }

    pub(super) fn image_card(
        &mut self,
        node: &str,
        path: &str,
        label: &str,
        p: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.order.len() < 512 && !self.order.iter().any(|p| p == path) {
            self.order.push(path.into());
        }
        let mut body = div()
            .flex()
            .flex_col()
            .items_start()
            .gap_1()
            .min_w_0()
            .max_w_full()
            .my_2();
        let generation = self.generation;
        let key = path.to_owned();
        self.recheck_picture(node, path, window, cx);
        if let Some(picture) = self.pictures.get(path) {
            // The same path may occur in several replies or twice in one message.
            let trigger = window.use_keyed_state(format!("reply-image-{node}"), cx, |_, cx| {
                cx.focus_handle().tab_stop(true)
            });
            let opener = trigger.downgrade();
            let height = (picture.height as f32).min(240.);
            let width = height * picture.width as f32 / picture.height as f32;
            let thumbnail = div()
                .id(format!("media-image-{path}"))
                .track_focus(trigger.read(cx))
                .focus_visible(move |style| style.border_1().border_color(p.accent))
                .role(Role::Button)
                .aria_label(format!("Open image {label}"))
                .w(px(width))
                .max_w_full()
                .h(px(height))
                .rounded_lg()
                .overflow_hidden()
                .cursor_pointer()
                .bg(p.code)
                .hover(|el| el.opacity(0.9))
                .on_click(cx.listener(move |view, _, window, cx| {
                    cx.stop_propagation();
                    if generation == view.generation
                        && view.selection.is_none()
                        && view.pictures.contains_key(&key)
                    {
                        view.selection = Some(gallery::Selection::new(key.clone(), opener.clone()));
                        view.gallery_focus.focus(window, cx);
                        cx.notify();
                    }
                }))
                .child(
                    img(picture.data.clone())
                        .size_full()
                        .object_fit(ObjectFit::Contain),
                );
            #[cfg(feature = "driver")]
            let thumbnail = if self.order.first().is_some_and(|first| first == path) {
                let center = self.driver_thumbnail.clone();
                thumbnail.key_context("DriverReplyImage").relative().child(
                    gpui::canvas(
                        |_, _, _| (),
                        move |bounds, _, w, _| {
                            let point = bounds.center();
                            center.set(w.content_mask().bounds.contains(&point).then_some(point));
                        },
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
                )
            } else {
                thumbnail
            };
            body = body.child(thumbnail);
        } else {
            if self.can_preview(path) {
                body = body.relative().child(self.watch_image(key, cx));
            } else if self.loading.len() < 2
                && !self.loading.contains_key(path)
                && (self.attempted.contains(path) || self.attempted.len() >= PICTURES)
            {
                let failed = self.failed.get(path).copied();
                if let Some(reason) = failed {
                    body = body.child(div().text_color(p.muted).child(reason));
                }
                body = body.child(
                    Button::new(format!("show-image-{path}"))
                        .small()
                        .ghost()
                        .label(if failed.is_some() {
                            "Retry preview"
                        } else {
                            "Show preview"
                        })
                        .on_click(cx.listener(move |view, _, window, cx| {
                            cx.stop_propagation();
                            if generation == view.generation {
                                view.load_picture(&key, window, cx);
                                cx.notify();
                            }
                        })),
                );
            }
        }
        body.child(self.link(path, label, p, cx)).into_any_element()
    }

    fn can_preview(&self, path: &str) -> bool {
        self.loading.len() < 2
            && self.attempted.len() < PICTURES
            && !self.attempted.contains(path)
            && self.selection.is_none()
    }

    // A virtual row can contain many screens of text. Only a painted card
    // may compete for the bounded automatic reads, after layout is complete.
    fn watch_image(&self, path: String, cx: &Context<Self>) -> impl IntoElement + use<> {
        let weak = cx.weak_entity();
        let generation = self.generation;
        gpui::canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                if !window.is_visible()
                    || bounds.intersect(&window.content_mask().bounds).is_empty()
                {
                    return;
                }
                window.defer(cx, move |window, cx| {
                    let _ = weak.update(cx, |view, cx| {
                        if view.generation == generation
                            && window.is_visible()
                            && view.can_preview(&path)
                        {
                            view.load_picture(&path, window, cx);
                        }
                    });
                });
            },
        )
        .absolute()
        .inset_0()
        .size_full()
    }

    // A new reply can show a file that an earlier one already loaded. Compare
    // its revision once the reply is quiet, and keep the old pixels until the
    // new ones are ready.
    fn recheck_picture(
        &mut self,
        node: &str,
        path: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.nodes.contains(node) {
            return;
        }
        if self.nodes.len() >= 512 {
            self.nodes.clear();
        }
        self.nodes.insert(node.to_owned());
        let (Some(session), Some(picture)) = (&self.session, self.pictures.get(path)) else {
            return;
        };
        let (engine, session) = (self.engine.clone(), session.clone());
        let revision = picture.revision.clone();
        let key = path.to_owned();
        let generation = self.generation;
        let check = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(RECHECK_AFTER).await;
            let executor = cx.background_executor().clone();
            let read = revision::check(&engine, session, key.clone(), revision, &executor).await;
            let _ = this.update_in(cx, |view, window, cx| {
                if generation != view.generation {
                    return;
                }
                view.rechecks.remove(&key);
                if matches!(read, Err(WorkspaceFileContent::StaleCursor)) {
                    view.reload_picture(key, window, cx);
                }
            });
        });
        // A streaming reply renames its nodes. Only the last one is checked.
        self.rechecks.insert(path.to_owned(), check);
    }

    pub(super) fn reload_picture(
        &mut self,
        path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.outdated.insert(path);
        self.load_outdated(window, cx);
    }

    // One reply can replace more pictures than may load at once.
    fn load_outdated(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.outdated
            .retain(|path| self.pictures.contains_key(path));
        while self.loading.len() < 2
            && let Some(path) = self
                .outdated
                .iter()
                .find(|path| !self.loading.contains_key(*path))
                .cloned()
        {
            self.outdated.remove(&path);
            self.load_picture(&path, window, cx);
        }
    }

    fn load_picture(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        if self.loading.len() >= 2 || self.loading.contains_key(path) {
            return;
        }
        let engine = self.engine.clone();
        let key = path.to_owned();
        let generation = self.generation;
        let renderer = cx.svg_renderer();
        if self.attempted.len() < PICTURES {
            self.attempted.insert(key.clone());
        }
        self.failed.remove(path);
        let task = cx.spawn_in(window, async move |this, cx| {
            let read = engine.read_workspace_file(request(&session, &key)).await;
            let result = tokio::task::spawn_blocking(move || {
                if read.session_id != session || read.workspace_binding.is_none() {
                    return Err("The image is unavailable.");
                }
                let revision = read.revision.ok_or("The image is unavailable.")?;
                let WorkspaceFileContent::Image {
                    width,
                    height,
                    mime_type,
                    data_base64,
                    animated,
                    ..
                } = read.content
                else {
                    return Err("Could not preview this image.");
                };
                if width == 0 || height == 0 || u64::from(width) * u64::from(height) > 16_000_000 {
                    return Err("The image exceeds the preview limit.");
                }
                let format = match mime_type.as_str() {
                    "image/png" => ImageFormat::Png,
                    "image/jpeg" => ImageFormat::Jpeg,
                    "image/webp" => ImageFormat::Webp,
                    "image/gif" => ImageFormat::Gif,
                    _ => return Err("Unsupported image format."),
                };
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(data_base64)
                    .map_err(|_| "Could not decode the preview.")?;
                let data = Image::from_bytes(format, bytes)
                    .to_image_data(renderer)
                    .map_err(|_| "Could not decode the preview.")?;
                Ok(Picture {
                    data,
                    width,
                    height,
                    animated,
                    revision,
                    inserted: 0,
                })
            })
            .await
            .unwrap_or(Err("Could not decode the preview."));
            let _ = this.update_in(cx, |view, window, cx| {
                if generation != view.generation {
                    return;
                }
                view.loading.remove(&key);
                match result {
                    Ok(mut picture) => {
                        if let Some(old) = view.pictures.remove(&key) {
                            cx.drop_image(old.data, Some(window));
                        }
                        let mut size = view.pictures.values().map(Picture::bytes).sum::<u64>()
                            + picture.bytes();
                        while size > IMAGE_BUDGET || view.pictures.len() >= PICTURES {
                            let oldest = view
                                .pictures
                                .iter()
                                .filter(|(path, _)| {
                                    view.selection.as_ref().is_none_or(|s| !s.keeps(path))
                                })
                                .min_by_key(|(_, picture)| picture.inserted)
                                .map(|(path, _)| path.clone());
                            let Some(old) = oldest.and_then(|path| view.pictures.remove(&path))
                            else {
                                break;
                            };
                            size -= old.bytes();
                            cx.drop_image(old.data, Some(window));
                        }
                        if size <= IMAGE_BUDGET {
                            view.inserted += 1;
                            picture.inserted = view.inserted;
                            view.pictures.insert(key, picture);
                        }
                    }
                    Err(reason) => {
                        if view.failed.len() >= PICTURES {
                            view.failed.clear();
                        }
                        view.failed.insert(key, reason);
                    }
                }
                view.load_outdated(window, cx);
                cx.notify();
            });
        });
        self.loading.insert(path.to_owned(), task);
    }

    fn active_audio(&self, node: &str, path: &str) -> Option<&Playback> {
        self.audio
            .as_ref()
            .filter(|a| a.node == node && a.path == path && audio::current(a.player.id()))
    }

    pub(super) fn audio_card(
        &self,
        node: &str,
        path: &str,
        label: &str,
        p: Palette,
        cx: &Context<Self>,
    ) -> AnyElement {
        // A repeated link must not mount the same GPUI sliders twice.
        let active = self.active_audio(node, path);
        let failed = self
            .error
            .as_ref()
            .filter(|(name, _)| name == path)
            .map(|(_, message)| *message);
        let playing = active.is_some_and(|a| !a.player.paused());
        let action = if failed.is_some() {
            "Retry"
        } else if playing {
            "Pause"
        } else {
            "Play"
        };
        let owner = active.map(|a| a.player.id());
        let node = node.to_owned();
        let key = path.to_owned();
        let generation = self.generation;
        let mut line = div()
            .flex()
            .items_center()
            .min_w_0()
            .gap_1()
            .p_1()
            .rounded_lg()
            .bg(p.code)
            .child(
                Button::new(format!("play-{path}"))
                    .small()
                    .ghost()
                    .icon(if playing {
                        IconName::Pause
                    } else {
                        IconName::Play
                    })
                    .tooltip(action)
                    .accessibility_label(format!("{action} {label}"))
                    .when(failed.is_some(), |button| button.label("Retry"))
                    .on_click(cx.listener(move |view, _, window, cx| {
                        cx.stop_propagation();
                        if generation != view.generation {
                            return;
                        }
                        // A painted Pause cannot become a new Play during handoff.
                        match (owner, view.active_audio(&node, &key)) {
                            (Some(id), Some(active)) if active.player.id() == id => {
                                active.player.toggle();
                                cx.notify();
                            }
                            (None, None) => view.start_audio(&node, &key, window, cx),
                            _ => {}
                        }
                    })),
            );
        if let Some(active) = active {
            let at = active.display_seconds();
            let time = if active.recording.is_none() {
                "Opening…".into()
            } else {
                playback_time(at, active.position.duration)
            };
            line = line.child(time);
            if active.position.duration.is_some() {
                line = line.child(active.seek_bar(cx));
            } else {
                line = line.child(div().flex_1());
            }
            let muted = audio::volume() == 0;
            line = line
                .child(
                    Button::new(format!("mute-{path}"))
                        .small()
                        .ghost()
                        .label(if muted { "Unmute" } else { "Mute" })
                        .on_click(cx.listener(move |view, _, window, cx| {
                            cx.stop_propagation();
                            if view.generation != generation {
                                return;
                            }
                            let level = if audio::volume() == 0 {
                                view.audible
                            } else {
                                0
                            };
                            audio::set_volume(level);
                            view.volume.update(cx, |slider, cx| {
                                slider.set_value(level as f32, window, cx)
                            });
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .w(px(62.))
                        .child(Slider::new(&self.volume).accessibility_label("Volume")),
                )
                .child(
                    Button::new(format!("stop-{path}"))
                        .small()
                        .ghost()
                        .icon(IconName::Square)
                        .tooltip("Stop")
                        .accessibility_label("Stop playback")
                        .on_click(cx.listener(move |view, _, _, cx| {
                            cx.stop_propagation();
                            if generation == view.generation
                                && owner == view.audio.as_ref().map(|a| a.player.id())
                            {
                                view.stop_audio();
                                cx.notify();
                            }
                        })),
                );
        } else if let Some(reason) = failed {
            line = line.child(div().text_color(p.danger).child(reason));
        } else {
            line = line.child(if let Some(recording) = &self.checked_audio {
                clock(self.bookmarks.resume(recording).as_secs_f32())
            } else {
                let position = self.paused.get(path).unwrap_or_default();
                playback_time(position.seconds, position.duration)
            });
        }
        div()
            .flex()
            .flex_col()
            .gap_1()
            .my_2()
            .w_full()
            .max_w(px(490.))
            .min_w_0()
            .text_size(px((p.ui_size - 2.).max(11.)))
            .text_color(p.foreground)
            .child(self.link(path, label, p, cx))
            .child(line)
            .into_any_element()
    }

    fn stop_audio(&mut self) {
        let Some(active) = self.audio.take() else {
            return;
        };
        // Release first so the decoder cannot publish progress after Stop.
        drop(active.player);
        self.paused.forget(&active.path);
        if let Some(session) = &self.session {
            let recording = active.recording.as_deref().or(self.checked_audio.as_ref());
            self.bookmarks.restart(session, &active.path, recording);
        }
    }

    fn interrupt_audio(&mut self) {
        if let Some(active) = self.audio.take()
            && self.checked_audio.is_none()
            && let Some(recording) = active.recording
        {
            // A seek may still be in flight. Show the offset Play will actually resume.
            drop(active.player);
            let seconds = self.bookmarks.resume(&recording).as_secs_f32();
            self.paused.pause(
                active.path,
                recording,
                audio::Position {
                    seconds,
                    ..active.position
                },
            );
        }
    }

    fn start_audio(&mut self, node: &str, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        self.interrupt_audio();
        self.error = None;
        let key = path.to_owned();
        let generation = self.generation;
        let (player, updates) = match audio::Player::start(
            self.engine.clone(),
            session,
            key.clone(),
            self.checked_audio.clone(),
            self.bookmarks.clone(),
        ) {
            Ok(started) => started,
            Err(error) => {
                self.error = Some((key, error));
                cx.notify();
                return;
            }
        };
        self.volume.update(cx, |slider, cx| {
            slider.set_value(audio::volume() as f32, window, cx)
        });
        let owner = player.id();
        let watch = cx.spawn_in(window, async move |this, cx| {
            loop {
                let update = updates
                    .recv()
                    .await
                    .unwrap_or(audio::Update::Error("The audio player stopped."));
                let done = !matches!(update, audio::Update::Playing { .. });
                if this
                    .update_in(cx, |view, window, cx| {
                        if view.generation != generation {
                            return;
                        }
                        let Some(active) = view.audio.as_mut().filter(|a| a.player.id() == owner)
                        else {
                            return;
                        };
                        match update {
                            audio::Update::Playing {
                                position,
                                recording,
                                seek_id,
                            } => {
                                if !audio::current(owner) || !active.player.accepts(seek_id) {
                                    return;
                                }
                                let opened = active.recording.is_none();
                                if opened {
                                    view.paused.forget(&active.path);
                                    view.paused.verified(&recording);
                                    active.recording = Some(recording);
                                }
                                if !active.update_position(position, window, cx) && !opened {
                                    return;
                                }
                            }
                            audio::Update::End => view.audio = None,
                            audio::Update::Interrupted => view.interrupt_audio(),
                            audio::Update::Error(error) => {
                                view.audio = None;
                                view.error = Some((key.clone(), error));
                            }
                        }
                        cx.notify();
                    })
                    .is_err()
                    || done
                {
                    break;
                }
            }
        });
        self.audio = Some(Playback {
            node: node.into(),
            path: path.into(),
            player,
            position: Default::default(),
            recording: None,
            seek: seek::SeekBar::new(owner, window, cx),
            _watch: watch,
        });
        cx.notify();
    }
}

pub(super) fn playback_time(at: f32, duration: Option<f32>) -> String {
    match duration {
        Some(length) => format!("{} / {}", clock(at), clock(length)),
        None => clock(at),
    }
}

fn clock(seconds: f32) -> String {
    let whole = seconds as u64;
    if whole >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            whole / 3600,
            (whole / 60) % 60,
            whole % 60
        )
    } else {
        format!("{}:{:02}", whole / 60, whole % 60)
    }
}
