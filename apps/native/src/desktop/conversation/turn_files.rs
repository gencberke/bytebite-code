//! These files were measured separately from the textual changes.
//! Their saved paths open the current workspace through ordinary file links.
use super::*;
use bytebite_code_contracts::{TurnChanges, TurnFile};
use bytebite_code_native::tooltip::Tooltip;

const FIRST: usize = 4;

fn file_kind(name: &str) -> (&'static str, &'static str) {
    let ext = name.rsplit_once('.').map_or("", |(_, ext)| ext);
    let kind = match ext.to_ascii_lowercase().as_str() {
        "pdf" => "PDF",
        "docx" => "Word",
        "pptx" => return ("PowerPoint", "bar-chart"),
        "xlsx" => "Excel",
        "csv" | "tsv" => "Table",
        "png" | "apng" | "jpg" | "jpeg" | "gif" | "webp" | "svg" => "Image",
        "mp4" | "mov" | "m4v" | "webm" | "ogv" => "Video",
        "mp3" | "m4a" | "wav" | "flac" | "ogg" | "opus" | "aac" => "Audio",
        _ => "File",
    };
    (kind, crate::links::file_glyph(name))
}

impl Conversation {
    /// The documents, pictures and recordings that a Turn left. What it edited
    /// stands in its work.
    pub(super) fn append_turn_files(
        &self,
        body: Div,
        turn: &TurnOverview,
        width: f32,
        cx: &ViewCx,
    ) -> Div {
        match &turn.changes {
            // The Side reader has no independent Files destination.
            Some(TurnChanges::Measured { files, .. }) if !files.is_empty() && !self.is_side(cx) => {
                body.child(self.turn_files(turn, files, width, cx))
            }
            _ => body,
        }
    }

    fn turn_files(&self, turn: &TurnOverview, files: &[TurnFile], width: f32, cx: &ViewCx) -> Div {
        let key = self.key;

        let p = transcript(Palette::current(cx));
        let generation = self.generation;
        let fold = format!("turn-files-{key}-{generation}-{}", turn.id);
        let shown = if self.expanded.contains(&fold) {
            files
        } else {
            &files[..FIRST.min(files.len())]
        };
        let editor = self.archive.is_some()
            || (self.services.model.read(cx))
                .setting("general.fileLinkTarget")
                .and_then(|v| v.as_str())
                == Some("editor");
        let destination = if editor {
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
                let epoch = self.services.model.read(cx).snapshot.epoch.clone();
                let card = action(
                    format!("{fold}-{}", file.path),
                    format!("Open {name} {destination}, {detail}"),
                    p,
                    cx,
                    move |this, w, cx| {
                        if this.services.model.read(cx).snapshot.epoch != epoch
                            || this.state(cx).covered()
                            || this.modal_blocks_input(w, cx)
                            || this.state(cx).attachment
                            || this.pages.read(cx).is_expanded()
                            || !this.visible_conversation(cx)
                        {
                            return;
                        }
                        let Some(history) = this
                            .history
                            .as_ref()
                            .filter(|_| this.generation == generation)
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
                            this.file_link(&session, reference, w, cx);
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
                // The cards' own padding, or the last card would be wider.
                line = line.child(fill().px(px(12.)));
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
                        if this.generation == generation && !this.expanded.contains(&fold) {
                            this.fold(&fold, cx);
                        }
                    },
                )
                .self_start(),
            );
        }
        group
    }
}
