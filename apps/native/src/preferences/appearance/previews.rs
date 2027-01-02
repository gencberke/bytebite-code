//! The examples in the production Settings UI (sidebar-examples.tsx,
//! app-picture.tsx, scene-preview.tsx). These are inert illustrations of the
//! active appearance choices. No session or transcript data is read.
use super::*;
use crate::scene::{Place, SceneBackdrop};
fn glyph(name: &'static str, size: f32, color: Hsla) -> Svg {
    svg()
        .path(format!("icons/{name}.svg"))
        .size(px(size))
        .flex_none()
        .text_color(color)
}

pub(super) fn swatch(p: Palette) -> Div {
    let stroke = |fraction: f32, color: Hsla| {
        div()
            .w(relative(fraction))
            .h(px(2.))
            .rounded_full()
            .bg(color)
    };
    div()
        .flex()
        .h(px(56.))
        .w_full()
        .rounded_md()
        .overflow_hidden()
        .border_1()
        .border_color(p.border)
        .bg(p.background)
        .child(
            div()
                .w(relative(1. / 3.))
                .bg(p.sidebar)
                .flex()
                .flex_col()
                .p_1p5()
                .gap_1()
                .child(stroke(1., p.foreground))
                .child(stroke(0.67, p.foreground.opacity(0.5)))
                .child(stroke(0.83, p.foreground.opacity(0.5))),
        )
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .justify_between()
                .p_1p5()
                .child(stroke(0.8, p.foreground))
                .child(div().size(px(10.)).rounded_full().bg(p.accent).self_end()),
        )
}

struct Example {
    group: &'static str,
    project: &'static str,
    age: &'static str,
    title: &'static str,
    reply: &'static str,
}
const EXAMPLES: [Example; 3] = [
    Example {
        group: "Needs you",
        project: "storefront",
        age: "2m",
        title: "Choose a chart library for the usage page",
        reply: "A small SVG library or a canvas one?",
    },
    Example {
        group: "Done",
        project: "payments-api",
        age: "4m",
        title: "Fix the retry test that fails now and then",
        reply: "The test follows the queue now and passed 200 runs.",
    },
    Example {
        group: "Today",
        project: "storefront",
        age: "3h",
        title: "Match the documents with the code",
        reply: "Four pages described settings that no longer exist.",
    },
];

impl Preferences {
    pub(in crate::preferences) fn content_width(&self) -> f32 {
        let nav = if self.panel_width >= 672. { 208. } else { 0. };
        let pad = if self.panel_width >= 896. { 48. } else { 32. };
        ((self.panel_width - nav).min(784.) - pad).max(1.)
    }

    fn example_row(&self, index: usize, layout: &str, scale: f32, cx: &App) -> Div {
        let p = Palette::current(cx);
        let example = &EXAMPLES[index];
        let cards = &self.value("general.sidebar")["cards"];
        let project = layout == "projects";
        let bottom = !project && cards["harness"] == "end" && self.page == Page::Sidebar;
        let bytes: &[u8] = if index == 0 {
            include_bytes!("../../../../desktop/src/assets/provider-marks/claude.svg")
        } else {
            include_bytes!("../../../../desktop/src/assets/provider-marks/openai.svg")
        };
        let mark = || {
            svg().size(px(14. * scale)).data(bytes).text_color(
                if index == 0 && self.appearance.provider_colors {
                    Hsla::from(rgb(0xd97757))
                } else {
                    p.foreground
                },
            )
        };
        let meta = || {
            div()
                .text_color(p.muted)
                .text_size(px((p.ui_size - 2.) * scale))
                .line_height(px(16. * scale))
                .min_w_0()
                .truncate()
        };
        let status = || {
            if index == 0 {
                let question = rgb(if p.dark { 0xff6900 } else { 0xf54900 });
                glyph("question-mark-circle", 16. * scale, question.into())
            } else {
                glyph("check-circle", 16. * scale, p.success)
            }
        };
        let device =
            index == 1 || (self.page == Page::Sidebar && cards["computerNames"] == "every");
        let computer = || {
            glyph(
                if index == 1 { "desktop" } else { "laptop" },
                14. * scale,
                p.muted,
            )
        };
        let compact = layout == "compact";
        let first = layout == "title";
        let title = div()
            .flex()
            .gap(px(8. * scale))
            .items_center()
            .w_full()
            .min_w_0()
            .when(!bottom, |row| row.child(mark()))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .when(index == 1, |t| t.font_weight(FontWeight::MEDIUM))
                    .child(example.title)
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .right_0()
                            .w(px(10. * scale))
                            .bg(linear_gradient(
                                90.,
                                linear_color_stop(p.sidebar.opacity(0.), 0.),
                                linear_color_stop(p.sidebar, 1.),
                            )),
                    ),
            )
            .when(compact, |row| {
                row.when(device, |d| d.child(computer())).child(glyph(
                    "folder",
                    14. * scale,
                    p.muted,
                ))
            })
            .when(index < 2 && (first || compact || project), |row| {
                row.child(status())
            })
            .when(bottom && matches!(layout, "compact" | "details"), |row| {
                row.child(mark())
            });
        let detail = div()
            .flex()
            .w_full()
            .min_w_0()
            .items_center()
            .gap(px(6. * scale))
            .pl(px(if bottom { 0. } else { 22. * scale }))
            .child(glyph("folder", 14. * scale, p.muted))
            .child(meta().child(example.project))
            .when(first, |d| d.child(div().flex_1()))
            .when(device, |d| {
                d.child(computer()).child(meta().child(if index == 1 {
                    "Studio"
                } else {
                    "This computer"
                }))
            })
            .when(!first, |d| d.child(div().flex_1()))
            .child(meta().child(example.age))
            .when(index < 2 && !first, |row| row.child(status()))
            .when(bottom && first, |row| row.child(mark()));
        let body = div()
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .gap(px(2. * scale))
            .px(px(8. * scale))
            .py(px(if compact { 4. * scale } else { 6. * scale }))
            .text_size(px(p.ui_size * scale))
            .font_weight(FontWeight::NORMAL)
            .line_height(px((p.ui_size + 6.) * scale));
        if project || compact {
            return body.child(title);
        }
        if first {
            return body.child(title).child(detail);
        }
        body.child(detail)
            .child(title)
            .when(layout == "reply", |row| {
                row.child(
                    div()
                        .flex()
                        .w_full()
                        .min_w_0()
                        .items_center()
                        .gap(px(8. * scale))
                        .pl(px(if bottom { 0. } else { 22. * scale }))
                        .child(meta().flex_1().child(example.reply))
                        .when(bottom, |row| row.child(mark())),
                )
            })
    }

    pub(in crate::preferences) fn layout_tile(&self, layout: &str, cx: &App) -> Div {
        div()
            .w_full()
            .bg(Palette::current(cx).sidebar)
            .border_1()
            .border_color(Palette::current(cx).border)
            .rounded_md()
            .p_1()
            .child(self.example_row(1, layout, 1., cx))
    }

    pub(in crate::preferences) fn sidebar_preview(
        &self,
        scale: f32,
        appearance: bool,
        cx: &App,
    ) -> Div {
        let p = Palette::current(cx);
        let mut panel = div()
            .w(px(280. * scale))
            .flex_shrink_0()
            .min_w_0()
            .overflow_hidden()
            .flex()
            .flex_col()
            .gap(px(12. * scale))
            .font_weight(FontWeight::NORMAL)
            .px(px(8. * scale))
            .py(px(12. * scale))
            .bg(p.sidebar)
            .text_color(p.foreground);
        let saved = self.value("general.sidebar");
        if !appearance && saved["view"] != "activity" {
            for (project, ids) in [("storefront", &[0usize, 2][..]), ("payments-api", &[1][..])] {
                let mut group = div().flex().flex_col().gap_0p5().child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .h(px(32.))
                        .px_2()
                        .child(glyph("folder-open", 16., p.muted))
                        .child(project),
                );
                for &index in ids {
                    group = group.child(
                        div()
                            .pl_6()
                            .h(px(32.))
                            .child(self.example_row(index, "projects", 1., cx)),
                    );
                }
                panel = panel.child(group);
            }
        } else {
            let layout = if appearance {
                "reply"
            } else {
                saved["cards"]["layout"].as_str().unwrap_or("reply")
            };
            for (index, example) in EXAMPLES.iter().enumerate() {
                panel = panel.child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(px((p.ui_size - 2.) * scale))
                                .flex()
                                .items_center()
                                .justify_between()
                                .line_height(px(30. * scale))
                                .px(px(8. * scale))
                                .text_color(p.muted)
                                .child(example.group)
                                .when(index < 2, |heading| heading.child("1")),
                        )
                        .child(self.example_row(index, layout, scale, cx)),
                );
            }
        }
        panel
    }

    fn pictured_column(&self, app: bool) -> f32 {
        // The 1240 px app picture includes a 280 px sidebar and pane gutters.
        let limit = crate::theme::conversation_column(self.appearance.conversation_width);
        if app { limit.min(936.) } else { limit }
    }

    pub(super) fn preview_message(&self, scale: f32, launch: bool, app: bool, cx: &App) -> Div {
        let p = Palette::current(cx);
        let mut view = div()
            .relative()
            .flex()
            .flex_col()
            .min_w_0()
            .h_full()
            .mx_auto()
            .justify_end()
            .gap(px(16. * scale))
            .pb(px(if launch {
                48.
            } else if app {
                16.
            } else {
                24.
            } * scale))
            .font_weight(FontWeight::NORMAL)
            .w(px(if launch {
                896.
            } else {
                self.pictured_column(app)
            } * scale))
            .text_size(px(p.chat_size * scale))
            .line_height(px(24. * scale))
            .text_color(p.foreground)
            .when(
                self.appearance.conversation_font == ConversationFont::Serif,
                |v| v.font_family("Georgia"),
            )
            .when(
                self.appearance.conversation_font == ConversationFont::Geist,
                |v| v.font_family("Geist"),
            );
        if launch {
            view = view.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4. * scale))
                    .text_center()
                    .pb(px(16. * scale))
                    .child(
                        div()
                            .text_size(px(p.ui_size * scale))
                            .line_height(px(20. * scale))
                            .text_color(p.muted.opacity(0.82))
                            .child("Welcome back"),
                    )
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .text_size(px((p.ui_size + 6.) * scale))
                            .line_height(px(28. * scale))
                            .child("What should we work on?"),
                    ),
            );
        } else {
            view = view.child(
                div()
                    .self_end()
                    .when(app, |bubble| bubble.mb(px(28. * scale)))
                    .rounded(px(12. * scale))
                    .px(px(12. * scale))
                    .py(px(8. * scale))
                    .bg(p.user_message)
                    .child("Why does the retry test fail now and then?"),
            );
            if app {
                view = view
                    .child(self.example_reply(scale, cx))
                    .child("It now follows the queue itself and passed 200 runs in a row.");
            } else {
                view=view.child("The test waits a fixed 200 ms for the second attempt. On a busy machine the attempt starts later than that, so the test reads the count too early and sees one request instead of two.")
                    .child("I replaced the wait with a check that follows the queue itself. It passed 200 runs in a row, and the whole suite finishes a little sooner because nothing sleeps any more.")
                    .child("The same fixed wait appears in two other tests. I left those alone and listed them below.");
            }
        }
        let composer = div()
            .flex_none()
            .w_full()
            .rounded(px(16. * scale))
            .bg(p.popover)
            .border_1()
            .border_color(p.border)
            .shadow_md()
            .pl(px(16. * scale));
        if !app {
            return view.child(
                composer
                    .h(px(48. * scale))
                    .flex()
                    .items_center()
                    .text_color(p.muted.opacity(0.82))
                    .child("Message ByteBite Code"),
            );
        }
        view.child(
            composer
                .flex()
                .items_center()
                .justify_between()
                .h(px(48. * scale))
                .pr(px(7. * scale))
                .child("Fix the other two tests as well")
                .child(
                    div()
                        .size(px(32. * scale))
                        .rounded_full()
                        .bg(p.accent)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(glyph("arrow-up", 20. * scale, p.accent_text)),
                ),
        )
    }

    fn example_reply(&self, scale: f32, cx: &App) -> Div {
        let p = Palette::current(cx);
        let mono = crate::scene::mono_font_family(cx);
        // The same light and dark syntax tokens as main.css.
        let token = |light, dark| Hsla::from(rgb(if p.dark { dark } else { light }));
        let link = p.foreground.blend(token(0x0969da, 0x4493f8).opacity(0.7));
        let keyword = token(0xc8285b, 0xff6a8f);
        let function = token(0x693acf, 0xad89fb);
        let number = token(0x117490, 0x68cdf2);
        let intro = "The test waits a fixed 200 ms. On a busy machine the second attempt starts later, so it reads the count too early. See ";
        let link_range = intro.len()..intro.len() + "the queue".len();
        let message = format!("{intro}the queue and the ");
        let inline = message.len()..message.len() + "Backoff".len();
        let paragraph = StyledText::new(format!("{message}Backoff type."))
            .with_highlights([
                (
                    link_range,
                    HighlightStyle {
                        color: Some(link),
                        underline: Some(UnderlineStyle {
                            thickness: px(scale),
                            color: Some(link.opacity(0.5)),
                            wavy: false,
                        }),
                        ..Default::default()
                    },
                ),
                (
                    inline.clone(),
                    HighlightStyle {
                        background_color: Some(p.code),
                        ..Default::default()
                    },
                ),
            ])
            .with_font_family_overrides([(inline, mono.clone())]);
        let mut source = String::new();
        let mut highlights = Vec::new();
        for (part, color) in [
            ("while", Some(keyword)),
            (" queue.", None),
            ("pending", Some(function)),
            ("() > ", None),
            ("0", Some(number)),
            (
                " {
    queue.",
                None,
            ),
            ("settled", Some(function)),
            ("().", None),
            ("await", Some(keyword)),
            (
                ";
}", None,
            ),
        ] {
            let start = source.len();
            source.push_str(part);
            if let Some(color) = color {
                highlights.push((
                    start..source.len(),
                    HighlightStyle {
                        color: Some(color),
                        ..Default::default()
                    },
                ));
            }
        }
        div()
            .flex()
            .flex_col()
            .gap(px(16. * scale))
            .child(paragraph)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .rounded(px(12. * scale))
                    .bg(p.code)
                    .px(px(12. * scale))
                    .pb(px(8. * scale))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .h(px(40. * scale))
                            .text_color(p.muted)
                            .text_size(px(p.code_size * scale))
                            .child("rust")
                            .child(glyph("copy", 14. * scale, p.muted)),
                    )
                    .child(
                        div()
                            .font_family(mono)
                            .text_size(px(p.code_size * scale))
                            .line_height(px(16. * scale))
                            .child(StyledText::new(source).with_highlights(highlights)),
                    ),
            )
    }

    pub(in crate::preferences) fn app_picture(&self, cx: &App) -> Div {
        let scale = self.content_width() / 1240.;
        div().pb_2().child(
            div()
                .relative()
                .flex()
                .w_full()
                .h(px(500. * scale))
                .rounded(px(12.))
                .border_1()
                .border_color(Palette::current(cx).border)
                .bg(Palette::current(cx).background)
                .overflow_hidden()
                .child(self.sidebar_preview(scale, true, cx))
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .h_full()
                        // A still of the scene's first moment, at the picture's own size.
                        .child(SceneBackdrop::new(
                            &self.scene,
                            Place::Picture {
                                zoom: scale,
                                column: self.pictured_column(true),
                            },
                        ))
                        .child(self.preview_message(scale, false, true, cx)),
                ),
        )
    }
}
