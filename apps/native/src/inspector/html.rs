//! Files hands the isolated runner a checked identity. Only the built-in
//! video player can send media events to the host.
mod video;
use super::*;
use gpui::{AnyElement, App, Div, div};
use gpui_component::{
    Sizable,
    button::{Button, ButtonVariants},
};
use sha2::{Digest, Sha256};
pub(super) use video::{Bookmark, Video};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HtmlFile {
    pub session: String,
    pub workspace: String,
    pub path: String,
    generation: u64,
    binding: String,
    revision: String,
    body: Body,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Body {
    Source([u8; 32]),
    Player(Video),
}

pub(super) fn complete_digest(path: &str, text: &str) -> Option<[u8; 32]> {
    std::path::Path::new(path)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("html") || ext.eq_ignore_ascii_case("htm"))
        .then(|| Sha256::digest(text.as_bytes()).into())
}

const STALE: &str = "The file changed or is unavailable. Refresh the source before previewing it.";

impl HtmlFile {
    fn checked(page: &Page, session: &Selection, generation: u64) -> Option<Self> {
        if !page.checked || session.archived || page.previous.is_some() || page.next.is_some() {
            return None;
        }
        Some(Self {
            session: session.id.clone(),
            workspace: session.workspace.clone(),
            path: page.title.clone(),
            generation,
            binding: page.binding.clone().filter(|s| !s.is_empty())?,
            revision: page.revision.clone().filter(|s| !s.is_empty())?,
            body: match (page.code, page.html_digest, page.video) {
                (true, Some(digest), None) => Body::Source(digest),
                (false, None, Some(video)) => Body::Player(video),
                _ => return None,
            },
        })
    }

    // Only used after isolation. Probe the engine's opaque revision, which
    // also binds the path and workspace, without fetching another body.
    pub async fn verify_revision(&self, engine: &LocalWorkspace) -> Result<(), String> {
        engine
            .read_workspace_file_range(
                self.session.clone(),
                self.path.clone(),
                0,
                0,
                Some(self.revision.clone()),
            )
            .await
            .map(|_| ())
            .map_err(|_| STALE.to_owned())
    }

    pub fn verify_content(&self, html: &str) -> Result<(), String> {
        let Body::Source(digest) = self.body else {
            return Err(STALE.into());
        };
        if complete_digest(&self.path, html) != Some(digest) {
            return Err(STALE.into());
        }
        Ok(())
    }
}

pub struct HtmlFrame {
    pub host: Option<AnyElement>,
    pub ready: bool,
    pub error: Option<String>,
}

type DrawFrame = Box<dyn Fn(&App) -> Option<HtmlFrame>>;

pub(super) struct Preview {
    id: String,
    frame: DrawFrame,
    playback: Option<crate::media::VideoPlayback>,
}

#[cfg(feature = "driver")]
impl Inspector {
    /// Shows a file as a finished read of it would. For the window tests.
    pub fn show_read_html(&mut self, path: &str, text: &str, cx: &mut Context<Self>) {
        self.invalidate(cx);
        self.error = None;
        self.screen.location = Location::File {
            path: path.into(),
            line: None,
            column: None,
            end_line: None,
        };
        self.screen.page = Page {
            code: true,
            checked: true,
            binding: Some("binding".into()),
            revision: Some("revision".into()),
            html_digest: complete_digest(path, text),
            ..Page::new(path)
        };
        cx.notify();
    }
}

impl Inspector {
    pub fn html_target(&self) -> Option<HtmlFile> {
        (!self.loading).then(|| self.html_offer()).flatten()
    }

    pub(super) fn html_offer(&self) -> Option<HtmlFile> {
        if !cfg!(any(
            target_os = "macos",
            target_os = "linux",
            target_os = "windows"
        )) || !self.visible
            || !self.shows_body()
            || self.error.is_some()
            || !matches!(self.screen.location, Location::File { .. })
        {
            return None;
        }
        HtmlFile::checked(&self.screen.page, self.session.as_ref()?, self.generation)
    }

    pub fn focus_page_expansion(&self, id: &str, window: &mut gpui::Window, cx: &mut App) -> bool {
        if self.html_id() != Some(id) || self.html_target().is_none() {
            return false;
        }
        self.expand_button.focus(window, cx);
        true
    }

    pub fn html_id(&self) -> Option<&str> {
        self.html.as_ref().map(|p| p.id.as_str())
    }

    pub fn mount_html(
        &mut self,
        id: String,
        frame: impl Fn(&App) -> Option<HtmlFrame> + 'static,
        cx: &mut Context<Self>,
    ) {
        self.html = Some(Preview {
            id,
            frame: Box::new(frame),
            playback: None,
        });
        cx.notify();
    }

    pub(super) fn close_html(&mut self, cx: &mut Context<Self>) {
        if self.html.take().is_some() {
            cx.notify();
        }
    }

    pub(super) fn html_frame(&self, cx: &App) -> Option<HtmlFrame> {
        (self.html.as_ref()?.frame)(cx)
    }

    pub(super) fn html_tools(
        &self,
        tools: Div,
        target: HtmlFile,
        frame: Option<&HtmlFrame>,
        cx: &Context<Self>,
    ) -> Div {
        let show_source = frame.is_some();
        let mounted = self.html_id().map(str::to_owned);
        let preview = Button::new("preview-html");
        #[cfg(feature = "driver")]
        let preview = preview.key_context("DriverPreviewHtml");
        let mut tools = tools.child(
            preview
                .small()
                .ghost()
                .label(match (target.is_video(), show_source) {
                    (true, true) => "Close video",
                    (true, false) => "Preview video",
                    (false, true) => "Source",
                    (false, false) => "Preview HTML",
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.html_id() != mounted.as_deref()
                        || this.html_target().as_ref() != Some(&target)
                    {
                        return;
                    }
                    if show_source {
                        this.close_html(cx);
                    } else {
                        cx.emit(InspectorEvent::PreviewHtml(target.clone()));
                    }
                })),
        );
        if frame.is_some_and(|f| f.ready)
            && let Some(id) = self.html_id().map(str::to_owned)
        {
            let expand = Button::new("expand-html").track_focus(&self.expand_button);
            #[cfg(feature = "driver")]
            let expand = expand.key_context("DriverExpandHtml");
            tools = tools.child(
                expand
                    .small()
                    .ghost()
                    .label("Expand file")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.html_id() == Some(id.as_str()) {
                            cx.emit(InspectorEvent::ExpandHtml(id.clone()));
                        }
                    })),
            );
        }
        tools
    }

    pub(super) fn html_body(&self, frame: HtmlFrame, cx: &Context<Self>) -> Div {
        let mut body = div()
            .relative()
            .w_full()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_2()
            .text_color(Palette::current(cx).muted);
        if let Some(error) = frame.error {
            body = body.p_3().child(error);
            if let (Some(id), Some(target)) =
                (self.html_id().map(str::to_owned), self.html_target())
            {
                body = body.child(Button::new("retry-html").small().label("Retry").on_click(
                    cx.listener(move |this, _, _, cx| {
                        if this.html_id() == Some(id.as_str())
                            && this.html_target().as_ref() == Some(&target)
                        {
                            cx.emit(InspectorEvent::PreviewHtml(target.clone()));
                        }
                    }),
                ));
            }
        } else {
            if !frame.ready {
                body = body.child("Loading page…");
            }
            if let Some(host) = frame.host {
                body = body.child(div().absolute().inset_0().size_full().child(host));
            }
        }
        body
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source() -> (Page, Selection) {
        let mut page = Page::new("docs/render.HtM");
        page.checked = true;
        page.code = true;
        page.binding = Some("binding".into());
        page.revision = Some("revision".into());
        page.html_digest = complete_digest(&page.title, "a\r\nb");
        (
            page,
            Selection {
                id: "session".into(),
                workspace: "root".into(),
                archived: false,
                status: TurnStatus::Completed,
            },
        )
    }

    #[test]
    fn source_requires_a_complete_checked_html_file() {
        let (mut page, mut session) = source();
        assert!(HtmlFile::checked(&page, &session, 1).is_some());
        assert!(complete_digest("render.HTML", "").is_some());
        assert!(complete_digest("render.html.txt", "").is_none());
        session.archived = true;
        assert!(HtmlFile::checked(&page, &session, 1).is_none());
        session.archived = false;
        page.next = Some(5);
        assert!(HtmlFile::checked(&page, &session, 1).is_none());
        page.next = None;
        page.html_digest = None;
        assert!(HtmlFile::checked(&page, &session, 1).is_none());
    }

    #[test]
    fn a_reopened_or_replaced_file_requires_another_click() {
        let (mut page, session) = source();
        let first = HtmlFile::checked(&page, &session, 1).unwrap();
        assert!(first.verify_content("a\r\nb").is_ok());
        assert!(first.verify_content("a\nb").is_err());
        assert_ne!(Some(&first), HtmlFile::checked(&page, &session, 2).as_ref());
        page.revision = Some("new revision".into());
        assert_ne!(Some(&first), HtmlFile::checked(&page, &session, 1).as_ref());
        page.binding = None;
        assert!(HtmlFile::checked(&page, &session, 1).is_none());
    }
}
