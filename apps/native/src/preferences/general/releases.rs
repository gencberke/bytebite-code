use super::*;
use gpui_base::text::{MarkdownExtensions, TextView, TextViewStyle};
use gpui_component::{WindowExt, accordion::Accordion};
use std::sync::OnceLock;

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
}

impl Preferences {
    pub fn open_release_notes(palette: Palette, window: &mut Window, cx: &mut App) {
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
        });
        window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .title("What's New?")
                .centered()
                .w(px(512.))
                .child(releases.clone())
        });
    }
}

impl Render for Releases {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let mut history = Accordion::new("release-history")
            .multiple(true)
            .bordered(false)
            .h_auto()
            .flex_shrink_0()
            .on_toggle_click(cx.listener(|this, open: &[usize], _, cx| {
                this.open = open.to_vec();
                cx.notify();
            }));
        for (index, &(version, notes)) in HISTORY.iter().enumerate() {
            let title = div()
                .flex()
                .items_center()
                .gap_2()
                .font_weight(FontWeight::MEDIUM)
                .child(version)
                .when(index == 0, |row| {
                    row.child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::NORMAL)
                            .text_color(p.muted)
                            .child("Installed"),
                    )
                });
            history = history.item(|item| {
                let item = item.title(title).open(self.open.contains(&index));
                if notes.trim().is_empty() {
                    return item.child(
                        div()
                            .text_color(p.muted)
                            .child("No notes for this version."),
                    );
                }
                item.child(
                    // Bundled notes are read-only: no links, raw HTML or images.
                    TextView::markdown(("release", index), SharedString::new_static(notes))
                        .style(self.style.clone())
                        .markdown_extensions(markdown_extensions())
                        .link(|_, _| None)
                        .image_source(|_| ImageSource::from(|_: &mut Window, _: &mut App| None))
                        .w_full(),
                )
            });
        }
        div()
            .id("release-history-scroll")
            .role(Role::Region)
            .aria_label("Release notes")
            .tab_index(0)
            .w_full()
            .max_h((window.viewport_size().height - px(160.)).max(px(60.)))
            .overflow_y_scroll()
            .text_size(px(p.ui_size))
            .child(history)
    }
}
