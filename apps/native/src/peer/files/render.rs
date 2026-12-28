use super::*;
use std::ops::Range;

// Treat file contents as text only. Never pass a remote document or link
// through a local file loader, Markdown asset resolver or embedded browser.
pub(super) fn preview(bytes: Vec<u8>, size: u64) -> (Vec<SharedString>, String) {
    let complete = bytes.len() as u64 == size;
    if bytes.contains(&0) {
        return (vec![], "Binary file. Download to save a copy.".into());
    }
    let text = match std::str::from_utf8(&bytes) {
        Ok(text) => text,
        Err(error) if !complete && error.error_len().is_none() => {
            std::str::from_utf8(&bytes[..error.valid_up_to()]).unwrap_or_default()
        }
        Err(_) => return (vec![], "Unsupported text encoding.".into()),
    };
    let normalized = text
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let mut lines = normalized.lines();
    let visible = lines.by_ref().take(10000).map(SharedString::from).collect();
    let detail = if lines.next().is_some() {
        "Showing the first 10,000 lines.".into()
    } else if !complete {
        format!("Showing the first 96 KiB of {size} bytes.")
    } else if size == 0 {
        "Empty file.".into()
    } else {
        format!("{size} bytes · SHA-256 verified")
    };
    (visible, detail)
}

fn row() -> Div {
    div().flex().items_center().gap_2().min_w_0().flex_wrap()
}

impl Files {
    fn back(&self, cx: &Context<Self>, label: &'static str) -> Button {
        Button::new("back-files")
            .small()
            .ghost()
            .label(label)
            .on_click(cx.listener(|files, _, _, cx| files.cancel(cx)))
    }

    fn download(&self, path: String, id: usize, cx: &Context<Self>) -> Button {
        Button::new(("download", id))
            .small()
            .ghost()
            .label("Download")
            .on_click(
                cx.listener(move |files, _, _, cx| files.begin(path.clone(), None, false, cx)),
            )
    }

    fn browser(&self, mut body: Div, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let read = self.route.peer.permits(Scope::FileRead);
        let mut tools = row();
        if read {
            if !self.folder.is_empty() {
                tools = tools.child(
                    Button::new("up-folder")
                        .small()
                        .ghost()
                        .label("Up")
                        .on_click(cx.listener(|files, _, _, cx| {
                            let parent = files
                                .folder
                                .rsplit_once('/')
                                .map(|v| v.0)
                                .unwrap_or_default();
                            files.open(parent.to_owned(), None, cx);
                        })),
                );
            }
            tools = tools.child(
                Button::new("refresh-folder")
                    .small()
                    .ghost()
                    .label("Refresh folder")
                    .on_click(cx.listener(|files, _, _, cx| files.refresh(cx))),
            );
        }
        if self.route.peer.permits(Scope::FileWrite) {
            tools = tools.child(
                Button::new("choose-upload")
                    .small()
                    .label("Upload")
                    .on_click(cx.listener(|files, _, w, cx| files.choose(w, cx))),
            );
        }
        body = body.child(tools.child(div().text_color(p.muted).child("32 MiB limit")));
        if !read {
            return body.child(
                "This computer allows uploads only. Enter the destination after choosing a file.",
            );
        }
        body = body.child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .child(if self.folder.is_empty() {
                    "Workspace".to_string()
                } else {
                    format!("Workspace / {}", self.folder)
                }),
        );
        let Some(page) = &self.page else { return body };
        let mut rows = div().id("file-rows").flex_1().min_h_0().overflow_y_scroll();
        if page.items.is_empty() {
            rows = rows.child(div().text_color(p.muted).child("No files on this page."));
        }
        for (index, item) in page.items.iter().enumerate() {
            let path = protocol::join(&self.folder, &item.name);
            let directory = item.directory;
            let target = path.clone();
            let mut entry = div()
                .flex()
                .min_w_0()
                .items_center()
                .gap_2()
                .py_1()
                .border_b_1()
                .border_color(p.border)
                .child(div().flex_1().min_w_0().truncate().child(item.name.clone()))
                .child(div().text_color(p.muted).child(if directory {
                    "Folder".into()
                } else {
                    format!("{} B", item.size)
                }))
                .child(
                    Button::new(("view-file", index))
                        .small()
                        .ghost()
                        .label(if directory { "Open" } else { "Preview" })
                        .on_click(cx.listener(move |files, _, _, cx| {
                            if directory {
                                files.open(target.clone(), None, cx);
                            } else {
                                files.begin(target.clone(), None, true, cx);
                            }
                        })),
                );
            if !directory {
                entry = entry.child(self.download(path, index, cx));
            }
            rows = rows.child(entry);
        }
        let mut pages = row();
        if self.after.is_some() {
            pages = pages.child(
                Button::new("first-page")
                    .small()
                    .ghost()
                    .label("First page")
                    .on_click(cx.listener(|files, _, _, cx| files.refresh(cx))),
            );
        }
        if page.next.is_some() {
            pages = pages.child(
                Button::new("next-page")
                    .small()
                    .label("Next page")
                    .on_click(cx.listener(|files, _, _, cx| {
                        if let Some(after) = files.page.as_ref().and_then(|page| page.next.clone())
                        {
                            files.open(files.folder.clone(), Some(after), cx);
                        }
                    })),
            );
        }
        body.child(rows).child(pages)
    }
}

impl Render for Files {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let mut body = div()
            .flex()
            .flex_col()
            .min_w_0()
            .min_h_0()
            .flex_1()
            .p_4()
            .gap_3()
            .text_color(p.foreground)
            .overflow_hidden();
        if let Some(note) = &self.notice {
            body = body.child(div().text_color(p.warning).child(note.clone()));
        }
        if self.stale {
            body = body.child(
                div()
                    .text_color(p.muted)
                    .child("Workspace activity changed. Refresh to see the latest files."),
            );
        }
        if self.task.is_some() {
            let mut controls = row().child(self.progress.clone());
            if self.pausable {
                controls = controls.child(
                    Button::new("pause-transfer")
                        .small()
                        .label(if self.pause { "Pausing…" } else { "Pause" })
                        .disabled(self.pause)
                        .on_click(cx.listener(|files, _, _, cx| {
                            files.pause = true;
                            cx.notify();
                        })),
                );
            }
            if self.write != UploadPhase::Committing {
                controls = controls.child(self.back(cx, "Cancel"));
            }
            return body.child(controls);
        }
        match &self.view {
            View::Browse => self.browser(body, cx),
            View::Upload { local, destination } => body
                .child(format!(
                    "Upload {} ({} bytes) to this remote workspace?",
                    local.name, local.size
                ))
                .child("Destination relative to workspace")
                .child(Input::new(destination))
                .child(
                    row().child(self.back(cx, "Cancel")).child(
                        Button::new("upload-file")
                            .small()
                            .primary()
                            .label("Upload file")
                            .on_click(cx.listener(|files, _, _, cx| files.upload(cx))),
                    ),
                ),
            View::Replace { path, size, upload } => body
                .child(format!(
                    "Replace {path} ({size} bytes) on the remote computer with {} bytes?",
                    upload.bytes.len()
                ))
                .child(
                    row().child(self.back(cx, "Cancel")).child(
                        Button::new("replace-file")
                            .small()
                            .label("Replace remote file")
                            .on_click(cx.listener(|files, _, _, cx| {
                                if let View::Replace { path, upload, .. } =
                                    std::mem::replace(&mut files.view, View::Browse)
                                {
                                    files.begin(path, Some(upload), false, cx);
                                }
                            })),
                    ),
                ),
            View::Paused(transfer) => body
                .child(format!(
                    "Paused · {} · {} / {} bytes",
                    transfer.path, transfer.offset, transfer.size
                ))
                .child(
                    row().child(self.back(cx, "Cancel")).child(
                        Button::new("resume-transfer")
                            .small()
                            .label("Resume")
                            .on_click(cx.listener(|files, _, _, cx| {
                                if let View::Paused(transfer) =
                                    std::mem::replace(&mut files.view, View::Browse)
                                {
                                    files.drive(transfer, true, cx);
                                }
                            })),
                    ),
                ),
            View::Download { path, bytes } => body
                .child(format!("{path} · {} bytes · SHA-256 verified", bytes.len()))
                .child(
                    row().child(self.back(cx, "Discard")).child(
                        Button::new("save-download")
                            .small()
                            .primary()
                            .label("Save file…")
                            .on_click(cx.listener(|files, _, _, cx| files.save(cx))),
                    ),
                ),
            View::Preview {
                path,
                content,
                detail,
            } => {
                body = body
                    .child(row().child(self.back(cx, "Back")).child(self.download(
                        path.clone(),
                        0,
                        cx,
                    )))
                    .child(path.clone())
                    .child(div().text_color(p.muted).child(detail.clone()));
                if content.is_empty() {
                    return body;
                }
                let widest = content
                    .iter()
                    .enumerate()
                    .max_by_key(|(_, s)| s.len())
                    .map(|(i, _)| i);
                let list = uniform_list(
                    "file-preview",
                    content.len(),
                    cx.processor(|files, range: Range<usize>, _, _| {
                        let View::Preview { content, .. } = &files.view else {
                            return Vec::new();
                        };
                        range
                            .filter_map(|i| {
                                content.get(i).map(|line| {
                                    div()
                                        .font_family("monospace")
                                        .text_size(px(files.palette.code_size))
                                        .whitespace_nowrap()
                                        .h(px(files.palette.code_size * 1.5))
                                        .child(line.clone())
                                })
                            })
                            .collect::<Vec<_>>()
                    }),
                )
                .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
                .with_width_from_item(widest)
                .size_full();
                body.child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .bg(p.panel)
                        .overflow_hidden()
                        .child(list),
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::preview;
    #[test]
    fn previews_without_a_complete_utf8_tail_do_not_claim_verification() {
        let bytes = vec![b'a', 0xe2, 0x82];
        let (lines, detail) = preview(bytes.clone(), 120000);
        assert_eq!(lines[0].as_ref(), "a");
        assert!(detail.contains("96 KiB"));
        assert!(preview(bytes, 3).0.is_empty());
        assert!(preview(vec![b'a', 0], 2).0.is_empty());
    }
}
