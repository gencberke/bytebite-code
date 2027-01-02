//! The files that a Turn hands over, in one row below its reply. The reply
//! names them by a link that stands alone. What the Turn's own measurement
//! found joins them, so a file without a link is not lost.
use super::*;
use bytebite_code_contracts::TurnChanges;
use bytebite_code_native::media::viewer::ASIDE;
mod previews;
use previews::Key;
pub(in crate::desktop) use previews::Previews;

/// The preview has this height before it is read, so nothing moves.
const PREVIEW: f32 = 128.;
const GAP: f32 = 8.;

#[derive(Clone, Debug, PartialEq)]
struct Handed {
    path: String,
    /// Its size when the Turn ended, if that was measured.
    size: Option<u64>,
}

/// Whether a card can say more about the file than its name in the text.
fn has_card(path: &str) -> bool {
    links::file_kind(path).0 != "File"
}

/// The links at the end of a reply that its file row replaces.
fn closing_links(blocks: &[Block]) -> usize {
    blocks
        .iter()
        .rev()
        .take_while(|block| matches!(block, Block::File { path, .. } if has_card(path)))
        .count()
}

fn handed(blocks: &[Block], changes: Option<&TurnChanges>) -> Vec<Handed> {
    let mut files: Vec<Handed> = Vec::new();
    let mut shown = HashSet::new();
    for block in blocks {
        match block {
            Block::File { path, .. } if has_card(path) => {
                if shown.insert(path.as_str()) {
                    files.push(Handed {
                        path: path.clone(),
                        size: None,
                    });
                }
            }
            // The reply already shows these where it speaks of them.
            Block::Image { path, .. } | Block::Audio { path, .. } => {
                shown.insert(path);
                files.retain(|file| &file.path != path);
            }
            _ => {}
        }
    }
    if let Some(TurnChanges::Measured { files: found, .. }) = changes {
        for file in found {
            if let Some(known) = files.iter_mut().find(|known| known.path == file.path) {
                known.size = Some(file.size);
            } else if shown.insert(&file.path) {
                files.push(Handed {
                    path: file.path.clone(),
                    size: Some(file.size),
                });
            }
        }
    }
    files
}

fn size_text(bytes: u64) -> String {
    match u32::try_from(bytes) {
        Ok(bytes) => size_label(bytes),
        Err(_) => format!("{:.1} MB", bytes as f64 / 1_048_576.),
    }
}

impl Conversation {
    fn handed_over(
        &self,
        turn: &TurnOverview,
        reply: Option<&HistoryItem>,
        cx: &App,
    ) -> Vec<Handed> {
        // The Side reader has no independent Files destination. An archive
        // keeps the links where they stand.
        let reply = reply.filter(|_| self.archive.is_none());
        if turn.status.is_active() || self.is_side(cx) {
            return Vec::new();
        }
        let workspace = self.summary(cx).map(|s| s.workspace.clone());
        let blocks = reply
            .zip(workspace)
            .and_then(|(reply, workspace)| self.reply_cards(reply, &workspace));
        handed(blocks.as_deref().unwrap_or_default(), turn.changes.as_ref())
    }

    /// How many blocks of this reply stay in it. The file row shows the others.
    pub(super) fn blocks_in_reply(&self, turn: &TurnOverview, blocks: &[Block], cx: &App) -> usize {
        if turn.status.is_active() || self.is_side(cx) {
            return blocks.len();
        }
        blocks.len() - closing_links(blocks)
    }

    /// The documents, pictures and recordings that a Turn left. What it edited
    /// stands in its work.
    pub(super) fn append_turn_files(
        &self,
        body: Div,
        turn: &TurnOverview,
        reply: Option<&HistoryItem>,
        width: f32,
        cx: &mut ViewCx,
    ) -> Div {
        let files = self.handed_over(turn, reply, cx);
        if files.is_empty() {
            return body;
        }
        self.previews
            .update(cx, |previews, cx| previews.show(&turn.session_id, cx));
        body.child(self.turn_files(turn, &files, width, cx))
    }

    pub(in crate::desktop) fn hold_previews(&self, held: bool, cx: &mut ViewCx) {
        self.previews
            .update(cx, |previews, cx| previews.hold(held, cx));
    }

    fn turn_files(
        &self,
        turn: &TurnOverview,
        files: &[Handed],
        width: f32,
        cx: &mut ViewCx,
    ) -> Div {
        let p = transcript(Palette::current(cx));
        let generation = self.generation;
        let fold = format!("turn-files-{}-{generation}-{}", self.key, turn.id);
        // The navigator and the margins take at least this much. The cards share
        // the room that is really left, so this only sizes their previews.
        let width = (width - 60.).min(COLUMN);
        let columns = if width >= 420. { 3 } else { 2 };
        let all = self.expanded.contains(&fold);
        let shown = if all {
            files
        } else {
            &files[..columns.min(files.len())]
        };
        let card = (width - GAP * (columns - 1) as f32) / columns as f32;
        // Preview eligibility follows the file's position, even if some
        // earlier cards are videos or have scrolled out of sight.
        let mut previews = std::iter::repeat_n(card, previews::LIMIT);
        let mut group = column().w_full().gap(px(GAP));
        for line in shown.chunks(columns) {
            let mut row = row().w_full().items_start().gap(px(GAP));
            for file in line {
                row = row.child(self.file_card(turn, file, &fold, previews.next(), p, cx));
            }
            for _ in line.len()..columns {
                row = row.child(div().flex_1().min_w_0());
            }
            group = group.child(row);
        }
        let more = files.len().saturating_sub(columns);
        if more > 0 {
            let label = if all {
                "Show fewer".to_owned()
            } else {
                format!("Show {more} more")
            };
            group = group.child(
                button(fold.clone(), label, p, cx, move |this, _, cx| {
                    if this.generation == generation {
                        this.fold(&fold, cx);
                    }
                })
                .aria_expanded(all)
                .self_start(),
            );
        }
        group
    }

    fn file_card(
        &self,
        turn: &TurnOverview,
        file: &Handed,
        fold: &str,
        preview_width: Option<f32>,
        p: Palette,
        cx: &mut ViewCx,
    ) -> impl IntoElement + use<> {
        let name = file.path.rsplit('/').next().unwrap_or(&file.path);
        let (kind, glyph) = links::file_kind(name);
        let (art, missing, now, watch) = if let Some(width) = preview_width
            && self.archive.is_none()
            && !matches!(kind, "Video" | "Audio")
        {
            let key = Key {
                turn: turn.id.clone(),
                path: file.path.clone(),
            };
            let preview = self.previews.read(cx).get(&key);
            let room = size(px(width), px(PREVIEW));
            (
                preview.and_then(|preview| preview.draw(room, p)),
                preview.is_some_and(|preview| preview.missing()),
                preview.and_then(|preview| preview.bytes),
                Previews::watch(&self.previews, key, cx),
            )
        } else {
            (None, false, None, None)
        };
        let detail = if missing {
            "No longer in the folder".to_owned()
        } else if file.size.zip(now).is_some_and(|(then, now)| then != now) {
            format!("{kind} · Changed after this turn")
        } else {
            match file.size.or(now) {
                Some(size) => format!("{kind} · {}", size_text(size)),
                None => kind.to_owned(),
            }
        };
        let art = art.unwrap_or_else(|| {
            let mark = if kind == "Video" {
                row()
                    .justify_center()
                    .size(px(40.))
                    .rounded_full()
                    .bg(p.background)
                    .child(mark("play-sm", 18., p.foreground))
            } else {
                row().child(mark(glyph, 24., faint(p)))
            };
            row()
                .size_full()
                .justify_center()
                .child(mark)
                .into_any_element()
        });
        let id = format!("{fold}-{}", file.path);
        let open = self.open_handed(turn, file, false, cx);
        let group: SharedString = format!("{id}-card").into();
        let card = action(
            id.clone(),
            format!("Open {}, {detail}", file.path),
            p,
            cx,
            open,
        )
        .flex_col()
        .items_stretch()
        .gap_0()
        .w_full()
        .h_auto()
        .rounded(px(12.))
        .overflow_hidden()
        .bg(p.user_message)
        .child(
            div()
                .relative()
                .w_full()
                .h(px(PREVIEW))
                .overflow_hidden()
                .child(art)
                .children(watch),
        )
        .child(
            column()
                .w_full()
                .min_w_0()
                .px(px(12.))
                .py(px(8.))
                .line_height(px(17.))
                .child(
                    div()
                        .truncate()
                        .text_size(px(p.ui_size))
                        .child(name.to_owned()),
                )
                .child(caption(detail, p).truncate()),
        );
        // The same way aside that the opened file has.
        let aside = (self.archive.is_none() && !missing).then(|| {
            icon(
                format!("open-aside-{id}"),
                format!("{ASIDE}: {name}"),
                "panel-right",
                p,
                cx,
                self.open_handed(turn, file, true, cx),
            )
            .absolute()
            .top(px(8.))
            .right(px(8.))
            .size(px(28.))
            .bg(p.background)
            .opacity(0.)
            .group_hover(group.clone(), |icon| icon.opacity(1.))
            .focus_visible(|icon| icon.opacity(1.))
        });
        div()
            .group(group)
            .relative()
            .flex_1()
            .min_w_0()
            .child(card)
            .children(aside)
    }

    /// A painted card can be older than the history that it came from.
    fn open_handed(
        &self,
        turn: &TurnOverview,
        file: &Handed,
        aside: bool,
        cx: &ViewCx,
    ) -> impl Fn(&mut Self, &mut Window, &mut ViewCx) + 'static + use<> {
        let generation = self.generation;
        let epoch = self.services.model.read(cx).snapshot.epoch.clone();
        let (session, id) = (turn.session_id.clone(), turn.id.clone());
        let path = file.path.clone();
        move |this, w, cx| {
            if this.generation != generation
                || this.services.model.read(cx).snapshot.epoch != epoch
                || this.state(cx).covered()
                || this.modal_blocks_input(w, cx)
                || this.state(cx).attachment
                || this.pages.read(cx).is_expanded()
                || !this.visible_conversation(cx)
            {
                return;
            }
            let current = this.history.as_ref().is_some_and(|h| {
                h.control.epoch == epoch
                    && h.control.session_id == session
                    && h.turns
                        .iter()
                        .any(|t| t.id == id && t.session_id == session && !t.status.is_active())
            });
            if !current {
                return;
            }
            if aside {
                this.file_link(&session, links::FileReference::at_path(path.clone()), w, cx);
            } else {
                let card = w.focused(cx).map(|focus| focus.downgrade());
                cx.emit(Event::OpenCard(session.clone(), path.clone(), card));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::TurnFile;
    use core::prelude::v1::test;

    fn measured(files: &[(&str, u64)]) -> TurnChanges {
        serde_json::from_value(serde_json::json!({
            "status":"measured","fileCount":files.len(),"additions":0,"deletions":0,
            "files":files.iter().map(|(path, size)| TurnFile {
                path: (*path).into(), size: *size,
            }).collect::<Vec<_>>()
        }))
        .unwrap()
    }

    fn of(text: &str, found: &[(&str, u64)]) -> (usize, Vec<(String, Option<u64>)>) {
        let blocks = links::blocks(text, "/work");
        let files = handed(&blocks, Some(&measured(found)));
        let files = files.into_iter().map(|f| (f.path, f.size)).collect();
        (blocks.len() - closing_links(&blocks), files)
    }

    #[test]
    fn a_linked_file_is_handed_over_once_with_its_measured_size() {
        let text = "Done.\n\n[Report](out/report.pdf)\n\n[Deck](/work/deck.pptx)\n";
        let (kept, files) = of(text, &[("deck.pptx", 9), ("data.csv", 4)]);
        assert_eq!(kept, 1);
        let expected = [
            ("out/report.pdf".to_owned(), None),
            ("deck.pptx".to_owned(), Some(9)),
            ("data.csv".to_owned(), Some(4)),
        ];
        assert_eq!(files, expected);
    }

    #[test]
    fn a_link_inside_the_reply_stays_and_a_shown_picture_has_no_card() {
        let text = "See\n\n[Report](report.pdf)\n\n![Chart](chart.png)\n\nand [main](src/main.rs).\n\n[main](src/main.rs)\n";
        let (kept, files) = of(text, &[("chart.png", 7)]);
        assert_eq!(kept, links::blocks(text, "/work").len());
        assert_eq!(files, [("report.pdf".to_owned(), None)]);
    }
}

#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod drawn {
    use super::*;
    use crate::desktop::test_window::{Shown, on_a_window, on_sized_window};
    use bytebite_code_native_client::workspace_access::LocalWorkspace;
    use core::prelude::v1::test;
    use serde_json::json;
    use std::path::Path;

    const TEXT: &str = "The report is ready. It compares the three regions and ends with what to do next.\n\n\
        | Region | Change |\n| - | -: |\n| North | 12% |\n| South | 4% |\n\n\
        The numbers come from the workbook.\n\n[Brief](Brief.docx)\n\n[Slides](Slides.pptx)\n\n\
        [Cities](Cities.xlsx)\n\n[Clip](Clip.mp4)\n\n[Gone](gone.csv)\n";

    /// A Session of the real engine whose last Turn handed over real files.
    fn hand_over(shown: &mut Shown, markdown: &str) {
        // The window's own engine has no provider that could start a Session.
        let files = shown.folder.path().join("files");
        std::fs::create_dir(&files).unwrap();
        let files = files.canonicalize().unwrap();
        let session: SessionSummary = serde_json::from_value(json!({
            "id":"handed","title":"Regions","workspace":files,"provider":"codex",
            "providerInstance":"codex","createdAtMs":1,"lastActivityAtMs":1,
            "latestTurnStatus":"completed","pendingRequests":0,
            "latestModelSelection":{"provider":"codex","model":"test"}
        }))
        .unwrap();
        let store = shown.folder.path().join("store");
        let engine = LocalWorkspace::fixture_with_session(&files, &store, &session);
        shown.event(json!({"kind":"sessionChanged","session":session}));
        let fixtures =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/native/fixtures/file-previews");
        for name in ["Brief.docx", "Slides.pptx", "Cities.xlsx", "Clip.mp4"] {
            std::fs::copy(
                fixtures.join(name),
                Path::new(&session.workspace).join(name),
            )
            .unwrap();
        }
        let text = |text: &str| {
            json!({
                "preview":text,"complete":true,"byteLength":text.len().to_string(),
                "textRef":{"id":text,"revision":"1"}
            })
        };
        let id = session.id.clone();
        let reply = json!({
            "id":"reply","sessionId":id,"turnId":"turn","position":1,
            "kind":"assistantMessage","completed":true,"createdAtMs":1,"text":text(markdown)
        });
        let turn = json!({
            "id":"turn","sessionId":id,"position":1,"origin":"user","status":"completed",
            "startedAtMs":1,"endedAtMs":2,"modelProvider":text("test"),"modelId":text("test"),
            "runtimeMode":text("test"),"itemCount":1,"requestCount":0,"noticeCount":0,
            "planCount":0,"hasUnfinishedContent":false,"hasUnfinishedMessageContent":false,
            "finalAssistantMessage":reply
        });
        shown.act(|this, _, cx| {
            this.file_viewer.read_from(engine.clone(), cx);
            (this.inspector).update(cx, |panel, _| panel.read_from(engine.clone()));
            let active = this.state(cx).active;
            let previews = this.tabs[&active].read(cx).previews.clone();
            previews.update(cx, |previews, _| previews.read_from(engine.clone()));
        });
        shown.act(|this, window, cx| {
            let snapshot = &this.model.read(cx).snapshot;
            let mut summary = serde_json::to_value(&session).unwrap();
            summary["latestTurnStatus"] = json!("completed");
            let control = json!({
                "epoch":snapshot.epoch,"sequence":snapshot.sequence,"sessionId":id,
                "summary":summary,"latestTurn":turn,"runtimePresent":false,"pendingRequests":[]
            });
            let history = crate::history::History::fixture(
                serde_json::from_value(control).unwrap(),
                serde_json::from_value(turn.clone()).unwrap(),
                serde_json::from_value(reply.clone()).unwrap(),
            );
            let active = this.state(cx).active;
            this.tabs[&active].update(cx, |tab, cx| {
                tab.session = Some(id.clone());
                tab.list.reset(1);
                tab.history = Some(history);
                cx.notify();
            });
            this.sync_surface(window, cx);
        });
    }

    fn cards_drawn(shown: &mut Shown) -> usize {
        shown.read(|this, cx| {
            let previews = this.tabs[&this.state(cx).active].read(cx).previews.read(cx);
            let drawn = |path: &str| {
                let key = Key {
                    turn: "turn".into(),
                    path: (*path).into(),
                };
                previews.get(&key).is_some_and(|preview| preview.drawn())
            };
            (["Brief.docx", "Slides.pptx", "Cities.xlsx"].iter())
                .filter(|path| drawn(path))
                .count()
        })
    }

    /// In both themes, for a look at what the assertions cannot see.
    fn picture(shown: &mut Shown, name: &str) {
        let Some(folder) = std::env::var_os("BYTEBITE_CODE_NOTICE_PICTURES") else {
            return;
        };
        for mode in ["dark", "light"] {
            shown.event(json!({
                "kind":"settingChanged","setting":{"key":"appearance","value":{"mode":mode}}
            }));
            shown.settle();
            let picture = shown.cx.capture_screenshot(shown.window.into()).unwrap();
            let path = Path::new(&folder).join(format!("{name}-{mode}.png"));
            picture.save(path).unwrap();
        }
    }

    /// Presses the card of this file, or its way into the side panel.
    fn press(shown: &mut Shown, path: &str, aside: bool) {
        shown.act(|this, window, cx| {
            let active = this.state(cx).active;
            this.tabs[&active].update(cx, |tab, cx| {
                let turn = tab.history.as_ref().unwrap().turns[0].clone();
                let file = Handed {
                    path: path.into(),
                    size: None,
                };
                tab.open_handed(&turn, &file, aside, cx)(tab, window, cx);
            });
        });
        for _ in 0..30 {
            shown.settle();
        }
    }

    #[test]
    fn a_grid_larger_than_the_preview_cache_stops_reading() {
        let name = "desktop::conversation::turn_files::drawn::a_grid_larger_than_the_preview_cache_stops_reading";
        on_sized_window(name, size(px(1200.), px(1500.)), |shown| {
            // Five rows fit on a tall screen. A missing file also has a
            // finished preview and must not be retried on every frame.
            // The video takes the first position without reading a preview.
            // A free cache slot must not make the thirteenth card eligible.
            let links = std::iter::once("[Clip](Clip.mp4)\n\n".to_owned())
                .chain((1..15).map(|i| format!("[Report {i}](gone-{i}.csv)\n\n")))
                .collect::<String>();
            hand_over(shown, &links);
            let changes = std::rc::Rc::new(std::cell::Cell::new(0));
            shown.act(|this, _, cx| {
                let key = this.state(cx).active;
                let previews = this.tabs[&key].read(cx).previews.clone();
                let count = changes.clone();
                cx.observe(&previews, move |_, _, _| {
                    count.set(count.get() + 1);
                })
                .detach();
                this.tabs[&key].update(cx, |tab, cx| {
                    tab.fold(&format!("turn-files-{key}-{}-turn", tab.generation), cx);
                });
            });
            let loaded = |shown: &mut Shown| {
                shown.read(|this, cx| {
                    let tab = this.tabs[&this.state(cx).active].read(cx);
                    let previews = tab.previews.read(cx);
                    (1..15)
                        .filter(|i| {
                            previews
                                .get(&Key {
                                    turn: "turn".into(),
                                    path: format!("gone-{i}.csv"),
                                })
                                .is_some_and(|card| card.missing())
                        })
                        .collect::<Vec<_>>()
                })
            };
            for _ in 0..60 {
                shown.settle();
                if loaded(shown).len() >= 11 {
                    break;
                }
            }
            let settled = changes.get();
            for _ in 0..5 {
                shown.settle();
            }
            assert_eq!(loaded(shown), (1..12).collect::<Vec<_>>());
            picture(shown, "preview-limit");
            assert_eq!(changes.get(), settled, "the expanded row never settled");
        });
    }

    #[test]
    fn a_card_opens_its_file_over_the_window_and_not_the_side_panel() {
        let name = "desktop::conversation::turn_files::drawn::a_card_opens_its_file_over_the_window_and_not_the_side_panel";
        on_a_window(name, |shown| {
            hand_over(shown, TEXT);
            for _ in 0..60 {
                shown.settle();
            }
            picture(shown, "cards");
            assert_eq!(cards_drawn(shown), 3, "a card in sight has no preview");
            press(shown, "Slides.pptx", false);
            shown.read(|this, cx| {
                assert!(this.file_viewer.is_open() && this.expanded_preview(cx));
                assert!(!this.show_inspector, "the side panel opened");
            });
            picture(shown, "over-slides");
            let page = |shown: &mut Shown| {
                shown.read(|this, cx| this.file_viewer.driver_state(cx).unwrap()["page"].clone())
            };
            assert_eq!(page(shown), 1);
            shown.key("pagedown");
            shown.settle();
            assert_eq!(page(shown), 2, "the keys do not reach the slides");
            shown.key("escape");
            shown.read(|this, cx| {
                assert!(!this.file_viewer.is_open(), "Escape left the file open");
                assert!(!this.expanded_preview(cx) && !this.show_inspector);
            });
            press(shown, "Brief.docx", false);
            picture(shown, "over-brief");
            shown.key("escape");
            press(shown, "Cities.xlsx", false);
            picture(shown, "over-cities");
            shown.act(|this, window, cx| this.move_file_aside(window, cx));
            for _ in 0..20 {
                shown.settle();
            }
            picture(shown, "aside-cities");
            shown.read(|this, _| {
                assert!(this.show_inspector && !this.file_viewer.is_open());
            });
        });
    }
}
