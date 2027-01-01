//! Local directory and themed artwork from the desktop's extension-artwork.tsx.
use super::discovery::DIRECTORY;
use super::render::{column, mark, title};
use super::*;
use gpui::{Div, Image, ImageFormat, div, img, px, svg};
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy)]
pub(super) struct Collection {
    title: &'static str,
    description: &'static str,
    services: &'static [&'static str],
    artwork: &'static [u8],
}

const COLLECTIONS: [Collection; 2] = [
    Collection {
        title: "Build and deploy",
        description: "Work from a design through deployment.",
        services: &["figma", "vercel", "cloudflare", "sentry"],
        artwork: include_bytes!("../../assets/extensions/build.svg"),
    },
    Collection {
        title: "Audio and video",
        description: "Create voiceovers, music and video.",
        services: &["elevenlabs", "hyperframes"],
        artwork: include_bytes!("../../assets/extensions/audio.svg"),
    },
];

/// The mark of a directory entry. Any other server gets the common one.
pub fn logo(id: &str, small: bool, p: Palette) -> Div {
    if small {
        drawn(id, "mcp", 16., frame(28., 8., p.panel), p)
    } else {
        drawn(id, "mcp", 24., frame(40., 12., p.code), p)
    }
}

/// The picture of an installed extension, in its row or on its own page.
pub(super) fn artwork(service: Option<&str>, kind: ExtensionKind, large: bool, p: Palette) -> Div {
    let common = match kind {
        ExtensionKind::McpServer => "mcp",
        ExtensionKind::Skill => "tools-skills",
        ExtensionKind::Plugin => "plugin",
    };
    let (size, side) = if large { (36., 64.) } else { (24., 40.) };
    drawn(
        service.unwrap_or_default(),
        common,
        size,
        frame(side, 12., p.code),
        p,
    )
}

fn frame(side: f32, radius: f32, color: gpui::Hsla) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .flex_none()
        .size(px(side))
        .rounded(px(radius))
        .bg(color)
}

fn drawn(id: &str, common: &'static str, size: f32, frame: Div, p: Palette) -> Div {
    let data: &[u8] = match id {
        "figma" | "cloudflare" => {
            static FIGMA: OnceLock<Arc<Image>> = OnceLock::new();
            static CLOUDFLARE: OnceLock<Arc<Image>> = OnceLock::new();
            let (cache, bytes): (_, &[u8]) = if id == "figma" {
                (
                    &FIGMA,
                    include_bytes!("../../../desktop/src/assets/extension-marks/figma-color.svg"),
                )
            } else {
                (
                    &CLOUDFLARE,
                    include_bytes!(
                        "../../../desktop/src/assets/extension-marks/cloudflare-color.svg"
                    ),
                )
            };
            let source =
                cache.get_or_init(|| Arc::new(Image::from_bytes(ImageFormat::Svg, bytes.to_vec())));
            return frame.child(img(source.clone()).size(px(size)));
        }
        "linear" => include_bytes!("../../../desktop/src/assets/extension-marks/linear.svg"),
        "notion" => include_bytes!("../../../desktop/src/assets/extension-marks/notion.svg"),
        "sentry" => include_bytes!("../../../desktop/src/assets/extension-marks/sentry.svg"),
        "vercel" => include_bytes!("../../../desktop/src/assets/extension-marks/vercel.svg"),
        "openai-docs" => include_bytes!("../../../desktop/src/assets/provider-marks/openai.svg"),
        _ => return frame.child(mark(common, size, p.foreground)),
    };
    frame.child(svg().data(data).size(px(size)).text_color(p.foreground))
}

impl Extensions {
    fn collection_card(&self, entry: Collection, cx: &Context<Self>) -> Div {
        let p = Palette::current(cx);
        let card_width = if self.panel_width >= 768. {
            (self.content_width() - 16.) / 2.
        } else {
            self.content_width()
        };
        let artwork_width = (card_width - 180.).clamp(0., 204.);
        let icons = div()
            .flex()
            .gap(px(6.))
            .children(entry.services.iter().take(3).map(|id| logo(id, true, p)));
        let mut card = self
            .control(
                entry.title,
                format!("Browse {}", entry.title),
                cx,
                move |view, window, cx| {
                    view.collection = Some(entry);
                    view.change_page(window, cx);
                },
            )
            .hover(move |style| style.bg(p.hover))
            .relative()
            .size_full()
            .flex_col()
            .items_start()
            .justify_center()
            .overflow_hidden()
            .rounded(px(8.))
            .bg(p.code)
            .gap(px(16.))
            .px(px(if card_width < 320. { 16. } else { 24. }));
        if artwork_width >= 100. {
            card = card.child(
                svg()
                    .absolute()
                    .right_0()
                    .top_0()
                    .w(px(artwork_width))
                    .h(px(144.))
                    .data(entry.artwork)
                    .text_color(p.foreground),
            );
        }
        div().flex_1().min_w_0().h(px(144.)).child(
            card.child(icons).child(
                column()
                    .gap(px(4.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .line_height(px(24.))
                            .child(title(entry.title).text_size(px(p.ui_size + 1.)))
                            .child(mark("chevron-right-md", 16., p.foreground)),
                    )
                    .child(
                        self.note(format!("{} extensions", entry.services.len()), cx)
                            .text_size(px(p.ui_size - 2.))
                            .line_height(px(16.)),
                    ),
            ),
        )
    }

    fn directory_entry(
        &self,
        entry: (&'static str, &'static str, &'static str, &'static str),
        cx: &Context<Self>,
    ) -> Div {
        let (id, name, description, url) = entry;
        let p = Palette::current(cx);
        let current = self.products.iter().position(|product| {
            self.items(product)
                .any(|(_, e)| e.service.as_deref() == Some(id))
        });
        let setup = move |view: &mut Extensions, _: &mut Window, cx: &mut Context<Self>| {
            view.setup_server(id.into(), url.into(), None, cx);
        };
        let open = self
            .control(id, name, cx, move |view, window, cx| {
                if let Some(index) = current {
                    view.tab = Tab::Installed;
                    view.detail = Some(index);
                    view.page = 0;
                    view.change_page(window, cx);
                } else {
                    setup(view, window, cx);
                }
            })
            .flex_1()
            .min_w_0()
            .hover(move |style| style.bg(p.hover))
            .h_full()
            .gap(px(12.))
            .rounded(px(8.))
            .child(logo(id, false, p))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .line_height(px(20.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(title(name).truncate())
                            .when(current.is_some(), |line| {
                                line.child(self.note("Installed", cx))
                            }),
                    )
                    .child(div().truncate().text_color(p.muted).child(description)),
            );
        div()
            .flex()
            .items_center()
            .gap(px(4.))
            .flex_1()
            .min_w_0()
            .h(px(64.))
            .child(open)
            .child(
                self.control(format!("setup-{id}"), format!("Install {name}"), cx, setup)
                    .hover(move |style| style.bg(p.hover))
                    .size(px(32.))
                    .justify_center()
                    .rounded(px(8.))
                    .child(mark("plus", 16., p.muted)),
            )
    }

    pub(super) fn discover(&self, cx: &Context<Self>) -> Div {
        let p = Palette::current(cx);
        let query = self.query(cx);
        let mut body = column().gap(px(32.));
        if let Some(collection) = self.collection {
            body = body.child(
                column()
                    .items_start()
                    .child(
                        super::render::button(
                            "back-directory",
                            "All extensions",
                            cx,
                            |view, window, cx| {
                                view.back(window, cx);
                            },
                        )
                        .icon(super::render::named("arrow-left")),
                    )
                    .child(title(collection.title).text_size(px(p.ui_size + 6.)))
                    .child(self.note(collection.description, cx)),
            );
        } else if query.is_empty() {
            let stacked = self.panel_width < 768.;
            let mut cards = div()
                .flex()
                .gap(px(16.))
                .flex_none()
                .when(stacked, |grid| grid.flex_col());
            for entry in COLLECTIONS {
                let card = self.collection_card(entry, cx);
                cards = cards.child(if stacked {
                    card.flex_none().w_full()
                } else {
                    card
                });
            }
            body = body.child(cards);
        }
        let matches = DIRECTORY
            .iter()
            .copied()
            .filter(|(id, name, description, url)| {
                self.collection.is_none_or(|c| c.services.contains(id))
                    && format!("{id} {name} {description} MCP server {url}")
                        .to_lowercase()
                        .contains(&query)
            })
            .collect::<Vec<_>>();
        if matches.is_empty() {
            return body.child(
                column()
                    .items_center()
                    .py_8()
                    .child(self.note("No matching extensions to install", cx))
                    .child(super::render::button(
                        "clear-directory",
                        "Clear filters",
                        cx,
                        |view, window, cx| {
                            view.collection = None;
                            view.search
                                .update(cx, |input, cx| input.set_value("", window, cx));
                            view.change_page(window, cx);
                        },
                    )),
            );
        }
        let columns = if self.panel_width >= 672. { 2 } else { 1 };
        let mut grid = column().gap(px(4.));
        for entries in matches.chunks(columns) {
            let mut line = div().flex().flex_none().gap(px(48.)).min_w_0();
            for entry in entries {
                line = line.child(self.directory_entry(*entry, cx));
            }
            if entries.len() < columns {
                line = line.child(div().flex_1().min_w_0());
            }
            grid = grid.child(line);
        }
        body.child(
            column()
                .gap(px(12.))
                .child(
                    title("MCP servers")
                        .text_size(px(p.ui_size + 1.))
                        .line_height(px(24.)),
                )
                .child(grid),
        )
    }
}
