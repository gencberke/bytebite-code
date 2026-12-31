//! These files were measured separately from the textual changes.
//! Their saved paths open the current workspace through ordinary file links.
use super::*;
use bytebite_code_contracts::{TurnChanges, TurnFile};
use gpui_component::tooltip::Tooltip;

const FIRST: usize = 4;

fn file_kind(name: &str) -> (&'static str, &'static str) {
    let ext = name.rsplit_once('.').map_or("", |(_, ext)| ext);
    match ext.to_ascii_lowercase().as_str() {
        "pdf" => ("PDF", "file-document"),
        "docx" => ("Word", "file-document"),
        "pptx" => ("PowerPoint", "bar-chart"),
        "xlsx" => ("Excel", "file-document"),
        "csv" | "tsv" => ("Table", "file-document"),
        "png" | "apng" | "jpg" | "jpeg" | "gif" | "webp" | "svg" => ("Image", "image-square"),
        "mp4" | "mov" | "m4v" | "webm" | "ogv" => ("Video", "play-sm"),
        "mp3" | "m4a" | "wav" | "flac" | "ogg" | "opus" | "aac" => ("Audio", "sound-on"),
        _ => ("File", "file-document"),
    }
}

const DESTINATION: &str = "Open current workspace changes";

fn count(value: u64) -> String {
    let mut digits = value.to_string();
    let mut i = digits.len();
    while i > 3 {
        i -= 3;
        digits.insert(i, ',');
    }
    digits
}

impl Desktop {
    pub(super) fn append_turn_changes(
        &self,
        mut body: Div,
        key: TabId,
        turn: &TurnOverview,
        width: f32,
        cx: &Cx,
    ) -> Div {
        let Some(TurnChanges::Measured {
            file_count,
            additions,
            deletions,
            files,
            kind,
            single_path,
        }) = &turn.changes
        else {
            return body;
        };
        let p = transcript(Palette::current(cx));
        // The Side reader has no independent Files destination.
        let side = !files.is_empty() && self.is_side(key, cx);
        if !files.is_empty() && !side {
            body = body.child(self.turn_files(key, turn, files, width, cx));
        }
        let title = if side {
            let count = *file_count as usize + files.len();
            Some(format!(
                "{count} {} changed",
                if count == 1 { "file" } else { "files" }
            ))
        } else if *file_count > 0
            && let Some(kind) = kind
        {
            use bytebite_code_contracts::TurnChangesKind;
            let verb = match kind {
                TurnChangesKind::Added => "Created",
                TurnChangesKind::Deleted => "Deleted",
                TurnChangesKind::Edited => "Edited",
            };
            Some(match (*file_count, single_path.as_deref()) {
                (1, Some(path)) => format!("{verb} {path}"),
                (1, None) => format!("{verb} 1 file"),
                _ => format!("{verb} {} files", count((*file_count).into())),
            })
        } else {
            None
        };
        if let Some(title) = title {
            let mut spoken = title.clone();
            if *additions > 0 {
                spoken.push_str(&format!(", {} added", count(*additions)));
            }
            if *deletions > 0 {
                spoken.push_str(&format!(", {} removed", count(*deletions)));
            }
            let session = turn.session_id.clone();
            let generation = self.tabs[&key].generation;
            body = body.child(
                action(
                    format!("show-changes-{key}-{}", turn.id),
                    format!("{spoken}. {DESTINATION}"),
                    p,
                    cx,
                    move |this, w, cx| {
                        if !this.visible_conversation(key, cx)
                            || this.state(cx).covered()
                            || this.modal_blocks_input(w, cx)
                            || !this.tabs.get(&key).is_some_and(|tab| {
                                tab.generation == generation
                                    && tab.session.as_ref() == Some(&session)
                            })
                        {
                            return;
                        }
                        this.activate(key, w, cx);
                        this.show_inspector = true;
                        this.sync_surface(w, cx);
                        this.inspector
                            .update(cx, |view, cx| view.show_changes(w, cx));
                    },
                )
                .tooltip(|w, cx| Tooltip::new(DESTINATION).build(w, cx))
                .w_full()
                .h(px(44.))
                .px(px(12.))
                .bg(p.user_message)
                .child(mark("pencil", 16., faint(p)))
                .text_size(px(p.ui_size))
                .max_w_full()
                .child(div().min_w_0().truncate().child(title))
                .when(*additions > 0, |row| {
                    row.child(
                        div()
                            .text_color(p.success)
                            .child(format!("+{}", count(*additions))),
                    )
                })
                .when(*deletions > 0, |row| {
                    row.child(
                        div()
                            .text_color(p.danger)
                            .child(format!("−{}", count(*deletions))),
                    )
                })
                .child(fill())
                .child(mark("chevron-right", 16., faint(p))),
            );
        }
        body
    }

    fn turn_files(
        &self,
        key: TabId,
        turn: &TurnOverview,
        files: &[TurnFile],
        width: f32,
        cx: &Cx,
    ) -> Div {
        let tab = &self.tabs[&key];
        let p = transcript(Palette::current(cx));
        let generation = tab.generation;
        let fold = format!("turn-files-{key}-{generation}-{}", turn.id);
        let shown = if tab.expanded.contains(&fold) {
            files
        } else {
            &files[..FIRST.min(files.len())]
        };
        let destination = if self
            .model
            .read(cx)
            .setting("general.fileLinkTarget")
            .and_then(|v| v.as_str())
            == Some("editor")
        {
            "in your editor"
        } else {
            "in the side panel"
        };
        let mut group = column().w_full().gap(px(8.));
        let columns = if width >= 472. { 2 } else { 1 };
        for pair in shown.chunks(columns) {
            let mut line = row().w_full().gap(px(8.));
            for file in pair {
                let name = file.path.rsplit('/').next().unwrap_or(&file.path);
                let (kind, glyph) = file_kind(name);
                let size = match u32::try_from(file.size) {
                    Ok(bytes) => size_label(bytes),
                    Err(_) => format!("{:.1} MB", file.size as f64 / 1_048_576.),
                };
                let detail = format!("{kind} · {size}");
                let tip = file.path.clone();
                let target = file.clone();
                let session = turn.session_id.clone();
                let id = turn.id.clone();
                let epoch = self.model.read(cx).snapshot.epoch.clone();
                let card = action(
                    format!("{fold}-{}", file.path),
                    format!("Open {name} {destination}, {detail}"),
                    p,
                    cx,
                    move |this, w, cx| {
                        if this.model.read(cx).snapshot.epoch != epoch
                            || this.state(cx).covered()
                            || this.modal_blocks_input(w, cx)
                            || this.attachment_open(cx)
                            || this.pages.is_expanded()
                            || !this.visible_conversation(key, cx)
                        {
                            return;
                        }
                        let Some(history) = this
                            .tabs
                            .get(&key)
                            .filter(|tab| tab.generation == generation)
                            .and_then(|tab| tab.history.as_ref())
                            .filter(|h| {
                                h.control.epoch == epoch && h.control.session_id == session
                            })
                        else {
                            return;
                        };
                        let measured = history
                            .turns
                            .iter()
                            .find(|t| {
                                t.id == id && t.session_id == session && !t.status.is_active()
                            })
                            .and_then(|t| t.changes.as_ref());
                        if let Some(TurnChanges::Measured { files, .. }) = measured
                            && files.contains(&target)
                        {
                            let reference = links::FileReference::at_path(target.path.clone());
                            this.file_link(key, &session, reference, w, cx);
                        }
                    },
                )
                .flex_1()
                .min_w_0()
                .h(px(52.))
                .px(px(12.))
                .gap(px(12.))
                .bg(p.user_message)
                .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
                .child(mark(glyph, 16., faint(p)))
                .child(
                    column()
                        .min_w_0()
                        .flex_1()
                        .line_height(px(17.))
                        .child(
                            div()
                                .truncate()
                                .text_size(px(p.ui_size))
                                .child(name.to_owned()),
                        )
                        .child(caption(detail, p).truncate()),
                )
                .child(mark("chevron-right", 16., faint(p)));
                line = line.child(card);
            }
            if pair.len() < columns && shown.len() > 1 {
                line = line.child(fill());
            }
            group = group.child(line);
        }
        if shown.len() < files.len() {
            group = group.child(
                button(
                    fold.clone(),
                    format!("Show all {} files", files.len()),
                    p,
                    cx,
                    move |this, _, cx| {
                        if this.tabs.get(&key).is_some_and(|tab| {
                            tab.generation == generation && !tab.expanded.contains(&fold)
                        }) {
                            this.fold(key, &fold, cx);
                        }
                    },
                )
                .self_start(),
            );
        }
        group
    }
}
