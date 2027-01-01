//! Preview a saved attachment only on an explicit click in its original
//! message. Never treat an attachment name as a path or grant a draft handle.
use super::*;
use base64::Engine as _;
use bytebite_code_contracts::{MessageAttachment, MessageAttachmentKind as Kind};
use gpui::StyledImage;
use std::io::Cursor;

pub(super) struct Preview {
    item: String,
    file: String,
    content: Option<Content>,
    /// Releases the texture with this preview, however the reader closes it.
    cleanup: Option<Entity<()>>,
}

enum Content {
    Text(String),
    Picture(Arc<RenderImage>),
    Unavailable,
}

fn image_preview(data: &str, size: u32) -> Option<Arc<RenderImage>> {
    if size > 8 * 1024 * 1024 || data.len() != (size as usize).div_ceil(3) * 4 {
        return None;
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .ok()?;
    if bytes.len() != size as usize {
        return None;
    }
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    if !matches!(
        reader.format(),
        Some(
            image::ImageFormat::Png
                | image::ImageFormat::Jpeg
                | image::ImageFormat::WebP
                | image::ImageFormat::Gif
        )
    ) {
        return None;
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    // Render one bounded raster, including for animated input.
    let mut picture = reader.decode().ok()?.thumbnail(960, 540).into_rgba8();
    for pixel in picture.pixels_mut() {
        // GPUI draws BGRA.
        pixel.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(picture)])))
}

fn load(engine: &LocalWorkspace, session: &str, item: &str, file: &MessageAttachment) -> Content {
    if file.kind == Kind::Image && file.size_bytes > 8 * 1024 * 1024 {
        return Content::Unavailable;
    }
    let Ok(value) = engine.read_message_attachment(session, item, &file.id) else {
        return Content::Unavailable;
    };
    if &value.attachment != file {
        return Content::Unavailable;
    }
    if file.kind == Kind::Image {
        return image_preview(&value.data_base64, file.size_bytes)
            .map_or(Content::Unavailable, Content::Picture);
    }
    value
        .text_preview
        .filter(|s| !s.is_empty())
        .map_or(Content::Unavailable, Content::Text)
}

impl Page {
    fn attachment(&self, session: &str, item: &str, file: &str) -> Option<&MessageAttachment> {
        self.items
            .iter()
            .find(|i| {
                i.session_id == session
                    && i.id == item
                    && i.turn_id == self.turn.id
                    && i.child_item_id.is_none()
                    && i.kind == ItemKind::UserMessage
            })?
            .attachments
            .as_ref()?
            .iter()
            .find(|a| a.id == file)
    }
}

impl Conversation {
    fn preview_inherited(&mut self, ticket: &str, item: &str, file: &str, cx: &mut ViewCx) {
        let Some(reading) = self.reading(cx).filter(|r| r.ticket == ticket) else {
            return;
        };
        let session = reading.place.source.anchor().source_id.clone();
        let Some(saved) = reading
            .page()
            .and_then(|p| p.attachment(&session, item, file))
            .cloned()
        else {
            return;
        };
        if let Some(open) = &reading.preview {
            if open.content.is_none() {
                return;
            }
            if open.item == item && open.file == file {
                self.conversation.inherited.as_mut().unwrap().preview = None;
                cx.notify();
                return;
            }
        }
        let weak = Arc::downgrade(&reading.lease);
        let engine = self.workspace.clone();
        let ticket = ticket.to_owned();
        let item = item.to_owned();
        let file = file.to_owned();
        self.conversation.inherited.as_mut().unwrap().preview = Some(Preview {
            item: item.clone(),
            file: file.clone(),
            content: None,
            cleanup: None,
        });
        let owner = item.clone();
        let job = tokio::task::spawn_blocking(move || {
            if weak.strong_count() == 0 {
                return Content::Unavailable;
            }
            load(&engine, &session, &owner, &saved)
        });
        cx.spawn(async move |this, cx| {
            let content = job.await.unwrap_or(Content::Unavailable);
            let _ = this.update(cx, |s, cx| {
                if !s.reading(cx).is_some_and(|r| r.ticket == ticket) {
                    return;
                }
                if let Some(open) = s
                    .conversation
                    .inherited
                    .as_mut()
                    .and_then(|r| r.preview.as_mut())
                    && open.item == item
                    && open.file == file
                {
                    if let Content::Picture(image) = &content {
                        let image = image.clone();
                        open.cleanup = Some(cx.new(|cx| {
                            cx.on_release(move |_, cx| cx.drop_image(image, None))
                                .detach();
                        }));
                    }
                    open.content = Some(content);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn inherited_attachment(
        &self,

        reading: &Reading,
        item: &HistoryItem,
        file: &MessageAttachment,
        p: Palette,
        cx: &ViewCx,
    ) -> Div {
        let key = self.key;
        let ticket = reading.ticket.clone();
        let owner = item.id.clone();
        let file_id = file.id.clone();
        let name = file.name.clone();
        let mut body = column().w_full().gap(px(4.)).child(
            action(
                format!("source-file-{key}-{owner}-{file_id}"),
                format!("Preview {name}"),
                p,
                cx,
                move |s, _, cx| s.preview_inherited(&ticket, &owner, &file_id, cx),
            )
            .max_w_full()
            .self_start()
            .child(mark(
                if file.kind == Kind::Image {
                    "image-square"
                } else {
                    "file-document"
                },
                14.,
                p.muted,
            ))
            .child(div().min_w_0().truncate().child(name)),
        );
        if let Some(preview) = reading
            .preview
            .as_ref()
            .filter(|v| v.item == item.id && v.file == file.id)
        {
            body = match &preview.content {
                None => body.child(caption("Loading preview…", p)),
                Some(Content::Unavailable) => body.child(caption("Preview unavailable.", p)),
                Some(Content::Text(text)) => body
                    .child(caption("Text preview", p))
                    .child(div().child(text.clone())),
                Some(Content::Picture(data)) => body.child(
                    img(data.clone())
                        .object_fit(ObjectFit::Contain)
                        .w_full()
                        .h(px(200.)),
                ),
            };
        }
        body
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn attachment_requires_the_original_user_message_in_the_visible_turn() {
        let item:HistoryItem=serde_json::from_value(serde_json::json!({
            "sessionId":"parent","turnId":"turn","id":"message","kind":"userMessage","completed":true,"position":0,"createdAtMs":1,
            "text":{"preview":"","complete":true,"byteLength":"0","textRef":{"id":"t","revision":"1"}},
            "attachments":[{"id":"file","name":"file.txt","mimeType":"text/plain","kind":"text","sizeBytes":3}]
        })).unwrap();
        let text = serde_json::json!({"preview":"","complete":true,"byteLength":"0","textRef":{"id":"t","revision":"1"}});
        let turn = serde_json::from_value(serde_json::json!({
            "id":"turn","sessionId":"parent","position":0,"origin":"user","status":"completed",
            "startedAtMs":1,"modelProvider":text,"modelId":text,"runtimeMode":text,
            "itemCount":1,"requestCount":0,"noticeCount":0,"planCount":0,
            "hasUnfinishedContent":false,"hasUnfinishedMessageContent":false
        }))
        .unwrap();
        let mut page = Page {
            relative: source::Relative {
                title: "parent".into(),
                parent: None,
            },
            turn,
            items: vec![item],
            older: None,
            newer: None,
        };
        assert!(page.attachment("parent", "message", "file").is_some());
        assert!(page.attachment("child", "message", "file").is_none());
        assert!(page.attachment("parent", "other", "file").is_none());
        page.turn.id = "different".into();
        assert!(page.attachment("parent", "message", "file").is_none());
    }
}
