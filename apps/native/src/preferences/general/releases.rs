use super::*;
use crate::app_updates::Offer;
use gpui_base::text::{MarkdownExtensions, TextView, TextViewStyle};
use gpui_base::{Accordion, AccordionHeader, AccordionItem, AccordionPanel, AccordionTrigger};
use gpui_component::{WindowExt, scroll::ScrollableElement};
use std::sync::{Arc, OnceLock};

const HISTORY: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/release_notes.rs"));

// One stable parse configuration keeps TextView's parsed document across frames.
fn markdown_extensions() -> MarkdownExtensions {
    static EXTENSIONS: OnceLock<MarkdownExtensions> = OnceLock::new();
    EXTENSIONS
        .get_or_init(|| MarkdownExtensions::default().raw_html(false))
        .clone()
}

struct Releases {
    palette: Palette,
    style: TextViewStyle,
    open: Vec<usize>,
    offered: Option<(SharedString, SharedString)>,
}

impl Preferences {
    pub fn open_release_notes(palette: Palette, window: &mut Window, cx: &mut App) {
        Self::open_update_notes(palette, None, window, cx);
    }

    pub fn open_update_notes(
        palette: Palette,
        offer: Option<Arc<Offer>>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let style = TextViewStyle::default()
            .with_foreground(palette.muted)
            .with_paragraph_gap(rems(0.5))
            .with_dark(palette.dark)
            .with_heading(move |_| {
                StyleRefinement::default()
                    .text_size(px(palette.ui_size))
                    .text_color(palette.foreground)
                    .font_weight(FontWeight::MEDIUM)
            });
        let releases = cx.new(|_| Releases {
            palette,
            style,
            open: vec![0],
            offered: offer.map(|o| (o.version.to_string().into(), o.notes.clone().into())),
        });
        window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .title("What's New?")
                .centered()
                .w(px(512.))
                .bg(palette.popover)
                .p(px(24.))
                .rounded(px(16.))
                .child(releases.clone())
        });
    }
}

impl Render for Releases {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let offered = &self.offered;
        let last = (HISTORY.len() + usize::from(offered.is_some())).saturating_sub(1);
        // Base accordion primitives keep heading, button and region semantics
        // while rows follow the beta summary/content spacing and focus ring.
        let mut history = Accordion::new("release-history").flex().flex_col().w_full();
        let rows = offered.iter().cloned().chain(
            HISTORY
                .iter()
                .map(|&(v, n)| (SharedString::new_static(v), SharedString::new_static(n))),
        );
        for (index, (version, notes)) in rows.enumerate() {
            let open = self.open.contains(&index);
            let toggle = cx.listener(move |this, next: &bool, _, cx| {
                if !*next {
                    this.open.retain(|item| *item != index);
                } else if !this.open.contains(&index) {
                    this.open.push(index);
                }
                cx.notify();
            });
            let marker = if open {
                "chevron-down-md"
            } else {
                "chevron-right-md"
            };
            let trigger = AccordionTrigger::new(("release-trigger", index))
                .open(open)
                .tab_index(0)
                .border_2()
                .border_color(transparent_black())
                .focus_visible(move |style| style.border_color(p.ring))
                .flex()
                .items_center()
                .gap(px(8.))
                .w_full()
                .min_w_0()
                .px(px(6.))
                .py(px(2.))
                .rounded(px(8.))
                .cursor_default()
                .font_weight(FontWeight::MEDIUM)
                .child(
                    crate::preferences::dialog::glyph(marker)
                        .size(px(14.))
                        .flex_shrink_0()
                        .text_color(p.muted),
                )
                .child(version)
                .when(index == usize::from(offered.is_some()), |row| {
                    row.child(
                        div()
                            .text_size(px((p.ui_size - 2.).max(10.)))
                            .line_height(relative(16. / 12.))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(p.muted)
                            .child("Installed"),
                    )
                })
                .on_change(move |next, _, window, cx| toggle(&next, window, cx));
            let header = AccordionHeader::new(trigger)
                .id(("release-header", index))
                .w_full();
            let body = div()
                .w_full()
                .min_w_0()
                .px(px(8.))
                .py(px(12.))
                .text_size(px(p.ui_size))
                .line_height(relative(1.5))
                .child(if notes.trim().is_empty() {
                    div()
                        .text_color(p.muted)
                        .child("No notes for this version.")
                        .into_any_element()
                } else {
                    // All release notes are read-only: no links, raw HTML or images.
                    TextView::markdown(("release", index), notes)
                        .style(self.style.clone())
                        .markdown_extensions(markdown_extensions())
                        .link(|_, _| None)
                        .image_source(|_| ImageSource::from(|_: &mut Window, _: &mut App| None))
                        .w_full()
                        .into_any_element()
                });
            let panel = AccordionPanel::new()
                .id(("release-panel", index))
                .open(open)
                .w_full()
                .child(body);
            let entry = div()
                .flex()
                .flex_col()
                .min_w_0()
                .w_full()
                .when(index > 0, |entry| entry.border_t_1().border_color(p.border))
                .pt(px(if index == 0 { 0. } else { 12. }))
                .pb(px(if index == last { 0. } else { 12. }))
                .child(
                    AccordionItem::new()
                        .open(open)
                        .w_full()
                        .header(header)
                        .panel(panel),
                );
            history = history.child(entry);
        }
        div()
            .id("release-history-scroll")
            .role(Role::Region)
            .aria_label("Release notes")
            .tab_index(0)
            .w_full()
            .mt(px(8.))
            .max_h((window.viewport_size().height - px(160.)).max(px(60.)))
            .overflow_y_scrollbar()
            .text_size(px(p.ui_size))
            .line_height(relative(1.5))
            .text_color(p.foreground)
            .child(history)
    }
}
