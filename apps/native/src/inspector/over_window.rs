//! A file over the whole window, in the dress of an opened picture: the scrim,
//! its name and details in the middle of the top, and round buttons beside
//! them. The side panel expands its file into it, and a file card of the chat
//! opens in an inspector that is nothing else (`over`), so the side panel and
//! the conversation behind it keep their places.
use super::{
    Context, Entity, Inspector, InspectorEvent, Location, Screen, Selection, Window, html::Preview,
    names, tabs,
};
use crate::{media::viewer, theme::Palette};
use gpui::{AnyElement, Div, prelude::*, px};
use gpui_base::FocusTrapElement;

/// Text, code and tables lie on a sheet no wider than this.
const SHEET: f32 = 1120.;

/// A file on its way from the window to the side panel.
pub struct Moved {
    path: String,
    screen: Screen,
    page: Option<Preview>,
}

impl Inspector {
    /// An inspector without tabs, which covers the window while it is shown.
    pub fn over_window(
        engine: super::LocalWorkspace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut view = Self::new(engine, window, cx);
        view.over = true;
        view
    }

    /// For the window tests, whose own engine has no Session to read from.
    #[cfg(feature = "driver")]
    pub fn read_from(&mut self, engine: super::LocalWorkspace) {
        self.engine = engine;
    }

    pub(super) fn covers_window(&self) -> bool {
        self.over || self.expanded_file()
    }

    /// Shows one file of a Session over the window.
    pub fn cover(
        &mut self,
        model: &Entity<crate::connection::Model>,
        session: &str,
        path: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(summary) = model
            .read(cx)
            .session(session)
            .filter(|s| s.archive.is_none())
        else {
            return false;
        };
        let selection = Selection {
            id: summary.id.clone(),
            workspace: summary.workspace.clone(),
            archived: false,
            status: summary.latest_turn_status,
        };
        self.uncover(cx);
        self.tabs.show_only(path, &selection.workspace);
        self.session = Some(selection);
        self.share(model, cx);
        self.screen = Screen::new(Location::File {
            path: path.to_owned(),
            line: None,
            column: None,
            end_line: None,
        });
        self.visible = true;
        self.preview_focus.focus(window, cx);
        self.reload(window, cx);
        cx.notify();
        true
    }

    pub fn has_focus(&self, window: &Window, cx: &gpui::App) -> bool {
        self.preview_focus.contains_focused(window, cx)
    }

    /// Gives back the document worker, the pixels and the player.
    pub fn uncover(&mut self, cx: &mut Context<Self>) {
        self.invalidate(cx);
        self.screen = Screen::new(Location::Root(super::Tab::New));
        self.visible = false;
        self.session = None;
        cx.notify();
    }

    /// Takes the file out of the window, with its reading place and the page
    /// that runs in it.
    pub fn leave_window(&mut self, cx: &mut Context<Self>) -> Option<Moved> {
        let Location::File { path, .. } = &self.screen.location else {
            return None;
        };
        let path = path.clone();
        let page = self.html.take();
        let screen = std::mem::replace(
            &mut self.screen,
            Screen::new(Location::Root(super::Tab::New)),
        );
        self.uncover(cx);
        Some(Moved { path, screen, page })
    }

    /// Opens a file that was over the window in a tab, where it stood. Returns
    /// whether its page runs on.
    pub fn receive(
        &mut self,
        mut moved: Moved,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.visible || self.session.is_none() {
            return false;
        }
        if !self.show_moved(&moved.path, cx) {
            return false;
        }
        self.back.clear();
        let running = moved.page.is_some() && moved.screen.page.checked;
        if !running {
            tabs::clear_body(&mut moved.screen);
        }
        self.screen = moved.screen;
        if running {
            self.remember_binding();
            self.html = moved.page;
        } else {
            self.reload(window, cx);
        }
        self.panel_changed(cx);
        cx.notify();
        running
    }

    /// Escape and the round Close.
    pub(super) fn leave_full_size(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.over {
            cx.emit(InspectorEvent::Close);
        } else if self.document_expanded {
            self.toggle_document_size(window, cx);
        }
    }

    /// The file's name, then its type and its size or its pages.
    pub(super) fn full_size_name(&self) -> (String, String) {
        let page = &self.screen.page;
        let path = match &self.screen.location {
            _ if !page.title.is_empty() => page.title.as_str(),
            Location::File { path, .. } => path,
            _ => "",
        };
        let name = names::split_path(path).1.to_owned();
        let (kind, _) = crate::links::file_kind(&name);
        let size = match &page.document {
            Some(document) => document.length(),
            None => page.subtitle.clone(),
        };
        // The details of a picture start with its format.
        // A reader that leaves something out says so, as no sheet shows its note.
        let note = (page.notice.split(" · ").next()).filter(|_| !self.on_sheet());
        let kind = (kind != "File" && page.image.is_none()).then_some(kind);
        let detail = [kind, Some(size.as_str()), note]
            .into_iter()
            .flatten()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        (name, detail)
    }

    /// Whether the body needs a sheet below it. Pages, pictures and players
    /// bring their own, and a message stands on the scrim.
    pub(super) fn on_sheet(&self) -> bool {
        let page = &self.screen.page;
        self.error.is_none()
            && self.html.is_none()
            && self.document_index().is_none()
            && (page.code || page.markdown.is_some() || page.table.is_some())
    }

    pub(super) fn dressed(
        &mut self,
        body: Div,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let own = Palette::current(cx);
        let p = viewer::palette(own);
        let size = window.viewport_size();
        let (title, detail) = self.full_size_name();
        let label = title.clone();
        let sheet = self.on_sheet();
        let weak = cx.weak_entity();
        let close = viewer::round_button("close-file", "Close", "x", p, move |window, cx| {
            let _ = weak.update(cx, |this, cx| this.leave_full_size(window, cx));
        });
        #[cfg(feature = "driver")]
        let close = close.key_context("DriverAttachmentClose");
        let aside = self.over.then(|| {
            let weak = cx.weak_entity();
            viewer::round_button(
                "file-aside",
                viewer::ASIDE,
                "panel-right",
                p,
                move |_, cx| {
                    let _ = weak.update(cx, |_, cx| cx.emit(InspectorEvent::Aside));
                },
            )
        });
        let band = gpui::div()
            .relative()
            .flex_none()
            .w_full()
            .h(px(viewer::BAND))
            .child(
                viewer::name(title, detail, 1, p)
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .px(px(224.))
                    .pt(px(12.)),
            )
            .child(
                gpui::div()
                    .absolute()
                    .top(px(12.))
                    .right(px(12. + crate::window_frame::room(window)))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        gpui::div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .children(self.file_tools(p, cx)),
                    )
                    .children(aside)
                    .child(close),
            );
        let body = if sheet {
            gpui::div()
                .flex()
                .flex_1()
                .min_h_0()
                .w_full()
                .justify_center()
                .px(px(24.))
                .pb(px(24.))
                .child(
                    body.max_w(px(SHEET))
                        .rounded(px(12.))
                        .bg(own.background)
                        .shadow(own.floating_shadow()),
                )
        } else {
            gpui::div().flex().flex_1().min_h_0().w_full().child(body)
        };
        // The path of the body's elements is the same as in the panel, so text
        // selection and scrolling outlive a change of size.
        let stage = gpui::div()
            .id("inspector")
            .relative()
            .flex()
            .flex_col()
            .w(size.width)
            .h(size.height)
            .text_color(p.foreground)
            .bg(viewer::scrim(own))
            .occlude()
            .role(gpui::Role::Dialog)
            .aria_label(label)
            .capture_key_down(cx.listener(Self::document_escape))
            .when(self.document_index().is_some(), |stage| {
                stage.on_key_down(cx.listener(Self::document_key))
            })
            .child(band)
            .child(body)
            .focus_trap("inspector", &self.preview_focus);
        gpui::deferred(
            gpui::anchored()
                .position(gpui::point(px(0.), px(0.)))
                .child(stage),
        )
        .into_any_element()
    }
}
