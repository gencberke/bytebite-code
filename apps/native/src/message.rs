//! Native rendering of an assistant reply in the session timeline.
//!
//! Assistant Markdown is treated as untrusted input. The text is parsed by
//! `gpui-base`'s TextView (the rich-text engine used by `gpui-component`) with
//! raw HTML disabled. Only a click can follow a validated web or workspace
//! link. Every image source is blocked so that neither the network, the
//! filesystem nor `data:` URLs are read.
//!
//! A [`Document`] keeps the parsed text. Appending text during streaming is
//! parsed incrementally and an unchanged message is not parsed again.

mod document;
pub use document::{Document, STEP, Text};
mod fences;
mod figure;
mod find;
pub use find::Find;
mod illustration;
mod places;
pub mod selection;
pub(crate) mod syntax;
mod table;
mod visual;

#[cfg(feature = "driver")]
pub struct ReplyProbe(pub fn(&str, &App) -> Option<AnyElement>);
#[cfg(feature = "driver")]
impl gpui::Global for ReplyProbe {}

#[cfg(feature = "driver")]
fn reply_target(id: &str, cx: &App) -> Option<AnyElement> {
    (cx.try_global::<ReplyProbe>()?.0)(id, cx)
}

pub(crate) fn render_illustration() -> bool {
    illustration::serve()
}

use std::{sync::OnceLock, time::Duration};

use gpui::{
    AnyElement, App, ClickEvent, ElementId, Entity, FontWeight, HighlightStyle, Hsla, ImageSource,
    InteractiveElement, IntoElement, MouseButton, Overflow, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, WhiteSpace, Window, div, prelude::FluentBuilder as _, px,
    relative, rems, svg, transparent_black,
};
use gpui_base::text::{CodeBlock, MarkdownExtensions, TableData, TextView, TextViewStyle};

/// Reading line height of chat prose: 24px on 15px text.
const READING_LINE_HEIGHT: f32 = 24.0 / 15.0;
/// Code line height: 16px on 12px code.
const CODE_LINE_HEIGHT: f32 = 16.0 / 12.0;
/// Beside the text in every cell of a table.
const CELL_PADDING: f32 = 12.;
const COPY_FEEDBACK: Duration = Duration::from_millis(1200);

/// Parse configuration shared by every reply. Building it once keeps the
/// parser revision stable, so TextView keeps its parsed document across frames.
fn markdown_extensions() -> MarkdownExtensions {
    static EXTENSIONS: OnceLock<MarkdownExtensions> = OnceLock::new();
    EXTENSIONS
        .get_or_init(|| MarkdownExtensions::default().raw_html(false))
        .clone()
}

/// Render an assistant reply.
///
/// `id` must be stable and unique per message while that message is on screen:
/// it keys the parsed document, selection and copy feedback. `completed` ends
/// the paced reveal and enables table actions.
pub fn assistant(
    id: &str,
    text: &str,
    completed: bool,
    palette: crate::theme::Palette,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let mode = if completed {
        Mode::Plain
    } else {
        Mode::Streaming
    };
    let actions = Interactions::default();
    markdown(id, text.into(), mode, palette, actions, window, cx)
}

/// The same for a caller that owns the document and reveals its new text.
#[allow(clippy::too_many_arguments)]
pub fn owned<'a>(
    id: &str,
    document: &Entity<Document>,
    text: impl Into<Text<'a>>,
    completed: bool,
    files: Option<FileLinks>,
    palette: crate::theme::Palette,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let mode = if completed {
        Mode::Plain
    } else {
        Mode::Streaming
    };
    let actions = Interactions {
        files,
        document: Some(document),
        ..Default::default()
    };
    markdown(id, text.into(), mode, palette, actions, window, cx)
}

/// An agent's thought, in the faint text of the lines around it.
#[allow(clippy::too_many_arguments)]
pub fn thought<'a>(
    id: &str,
    document: &Entity<Document>,
    text: impl Into<Text<'a>>,
    completed: bool,
    files: Option<FileLinks>,
    palette: crate::theme::Palette,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let mode = if completed {
        Mode::Plain
    } else {
        Mode::Streaming
    };
    let palette = crate::theme::Palette {
        chat_size: palette.ui_size,
        ..palette
    };
    let actions = Interactions {
        files,
        document: Some(document),
        faint: true,
        ..Default::default()
    };
    markdown(id, text.into(), mode, palette, actions, window, cx)
}

type OpenFile = Box<dyn Fn(crate::links::FileReference, &mut Window, &mut App) + Send + Sync>;

/// Only a local, completed assistant message can attach a file handler.
pub struct FileLinks {
    pub workspace: String,
    pub open: OpenFile,
}

#[derive(Default)]
pub struct Interactions<'a> {
    pub files: Option<FileLinks>,
    pub selection: Option<selection::Handler>,
    pub find: Option<&'a std::rc::Rc<Find>>,
    pub document: Option<&'a Entity<Document>>,
    pub faint: bool,
}

/// Rich fences apply only to complete, settled assistant messages.
pub fn reply<'a>(
    id: &str,
    text: impl Into<Text<'a>>,
    palette: crate::theme::Palette,
    actions: Interactions<'_>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    markdown(id, text.into(), Mode::Reply, palette, actions, window, cx)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Streaming,
    Plain,
    Reply,
}

pub fn found(
    id: &str,
    item: &bytebite_code_contracts::HistoryItem,
    palette: crate::theme::Palette,
    find: &std::rc::Rc<Find>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let mode = if item.completed {
        Mode::Plain
    } else {
        Mode::Streaming
    };
    markdown(
        id,
        (&item.text.preview).into(),
        mode,
        palette,
        Interactions {
            find: Some(find),
            ..Default::default()
        },
        window,
        cx,
    )
}

fn markdown(
    id: &str,
    text: Text<'_>,
    mode: Mode,
    palette: crate::theme::Palette,
    actions: Interactions<'_>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let Interactions {
        files,
        selection,
        find,
        document: owner,
        faint,
    } = actions;
    let files = files.map(std::sync::Arc::new);
    let mono = gpui_base::Theme::global(cx).tokens.typography.mono;
    let mut style = message_style(palette, mono);
    if faint {
        style = style.with_foreground(palette.chat_faint());
    }
    let completed = mode != Mode::Streaming;
    // A reply at work keeps the room too, or its end would move what follows.
    let mut table = style.table().clone();
    table.margin.top = Some(px(table::ACTIONS).into());
    style = style.with_table(table);

    let code_id = id.to_string();
    let (view, shared_text, shown, tables) = match find {
        Some(hit) => {
            let (shared, tables) = cached_text(id, text.as_str(), window, cx);
            (
                hit.view(text.as_str(), palette, window, cx),
                shared,
                None,
                tables,
            )
        }
        None => {
            let keyed;
            let document = match owner {
                Some(document) => document,
                None => {
                    keyed = window.use_keyed_state(
                        SharedString::from(format!("sphyrna.assistant/{id}")),
                        cx,
                        |window, cx| Document::watching(text.as_str(), window, cx),
                    );
                    &keyed
                }
            };
            // Only a caller without its own document learns of new text here.
            // Text that an owner did not reveal arrived out of sight.
            let unseen = document.read(cx).unseen;
            let moving = !cx.reduce_motion() && window.is_visible();
            let paced = owner.is_none() && !unseen && moving;
            if (!completed || !moving) && document.read(cx).soft != moving {
                document.update(cx, |document, cx| document.soften(moving, cx));
            }
            if completed
                || unseen
                || (!moving && document.read(cx).revealing())
                || !document.read(cx).holds(text)
            {
                let visible = window.is_visible();
                document.update(cx, |document, cx| {
                    document.unseen &= !visible;
                    if completed || !paced {
                        document.show(text, cx);
                    } else {
                        document.reveal(text, cx);
                    }
                    if completed {
                        document.settle();
                    }
                });
            }
            let document = document.read(cx);
            // Only the actions of a settled message quote its source.
            let shared = if completed {
                document.shared()
            } else {
                SharedString::default()
            };
            (
                TextView::new(&document.view),
                shared,
                Some(document.view.downgrade()),
                document.tables,
            )
        }
    };
    // Find marks the letters of a match, and a piece drawn whole has none.
    let places = find.is_none().then_some(&files);
    let rich = (mode == Mode::Reply).then(|| shared_text.clone());
    let extensions = if places.is_some() || rich.is_some() {
        message_extensions(id, rich, places, palette, window, cx)
    } else {
        markdown_extensions()
    };
    let mut view = secure_view(
        view.style(style).markdown_extensions(extensions),
        files.clone(),
    )
    .code_block_actions(move |block, window, cx| {
        code_block_actions(&code_id, block, palette, window, cx)
    });

    if mode == Mode::Reply {
        view = view.shared_code_block_highlighter(syntax::highlighter(palette.dark));
    }

    if completed {
        let table_id = id.to_string();
        view = view.table_actions(move |table, window, cx| {
            table::actions(
                &table_id,
                &shared_text,
                table,
                palette,
                files.clone(),
                window,
                cx,
            )
        });
    } else if tables {
        view =
            view.table_actions(move |table, window, cx| table::edges(table, palette, window, cx));
    }

    div()
        .group(MESSAGE)
        .w_full()
        .min_w_0()
        // The outer padding of a table hangs over both sides, see `table`.
        .when(tables, |el| el.overflow_hidden())
        .text_size(px(palette.chat_size))
        .line_height(relative(if faint { 1.5 } else { READING_LINE_HEIGHT }))
        .text_color(if faint {
            palette.chat_faint()
        } else {
            palette.foreground
        })
        .child(selection::attach(view, id, shown, selection).w_full())
        .into_any_element()
}

#[derive(Default)]
struct ExtensionsCache {
    built: bool,
    /// The text of a rich reply.
    text: Option<SharedString>,
    /// The workspace whose files open. The outer None knows no places.
    places: Option<Option<String>>,
    palette: Option<crate::theme::Palette>,
    extensions: MarkdownExtensions,
}

// Per thread, as the tests run beside each other.
#[cfg(test)]
thread_local! {
    static REPLY_EXTENSION_BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The extensions of one message, kept until what they hold changes. Comparing
/// the held `SharedString` uses pointer equality for the same allocation and
/// only reads the bytes when the allocation changed.
fn message_extensions(
    id: &str,
    text: Option<SharedString>,
    files: Option<&Option<std::sync::Arc<FileLinks>>>,
    palette: crate::theme::Palette,
    window: &mut Window,
    cx: &mut App,
) -> MarkdownExtensions {
    let key = SharedString::from(format!("sphyrna.assistant.extensions/{id}"));
    let cache: Entity<ExtensionsCache> =
        window.use_keyed_state(key, cx, |_, _| ExtensionsCache::default());
    let places = files.map(|files| files.as_ref().map(|files| files.workspace.as_str()));
    let same = {
        let cached = cache.read(cx);
        cached.built
            && cached.text == text
            && cached.places.as_ref().map(|root| root.as_deref()) == places
            && cached.palette == Some(palette)
    };
    if !same {
        #[cfg(test)]
        REPLY_EXTENSION_BUILDS.set(REPLY_EXTENSION_BUILDS.get() + 1);
        let mut extensions = match &text {
            Some(text) => fences::extensions(id, text.clone(), palette),
            None => markdown_extensions(),
        };
        if let Some(files) = files {
            extensions = extensions.plugin(places::Places {
                files: files.clone(),
                palette,
                mono: gpui_base::Theme::global(cx).tokens.typography.mono.clone(),
            });
        }
        let places = places.map(|root| root.map(str::to_owned));
        cache.update(cx, |cache, _| {
            *cache = ExtensionsCache {
                built: true,
                text,
                places,
                palette: Some(palette),
                extensions,
            };
        });
    }
    cache.read(cx).extensions.clone()
}

fn secure_view(view: TextView, files: Option<std::sync::Arc<FileLinks>>) -> TextView {
    let workspace = files.as_ref().map(|files| files.workspace.clone());
    view.link(move |link, _| {
        (is_allowed_link(&link.url)
            || workspace
                .as_ref()
                .is_some_and(|w| crate::links::reference(&link.url, w).is_some()))
        .then(|| link.clone())
    })
    .on_link_click(move |url, _: &ClickEvent, window, cx| {
        if is_allowed_link(url) {
            cx.open_url(url);
        } else if let Some(files) = &files
            && let Some(reference) = crate::links::reference(url, &files.workspace)
        {
            (files.open)(reference, window, cx);
        }
    })
    .image_source(blocked_image_source)
}

/// One allocation per text, so that a settled message's table snapshots can be
/// recognized by pointer.
fn cached_text(id: &str, text: &str, window: &mut Window, cx: &mut App) -> (SharedString, bool) {
    let key = ElementId::Name(SharedString::from(format!("sphyrna.assistant.text/{id}")));
    let source = || (SharedString::from(text.to_owned()), text.contains('|'));
    let slot = window.use_keyed_state(key, cx, |_, _| source());
    if slot.read(cx).0.as_str() != text {
        slot.update(cx, |slot, _| *slot = source());
    }
    slot.read(cx).clone()
}

fn tint(base: Hsla, color: Hsla, alpha: f32) -> Hsla {
    base.blend(color.opacity(alpha))
}

fn code_text(palette: crate::theme::Palette) -> Hsla {
    tint(palette.background, palette.foreground, 0.88)
}

fn inline_code_surface(palette: crate::theme::Palette) -> Hsla {
    palette
        .foreground
        .opacity(if palette.dark { 0.08 } else { 0.06 })
}

fn message_style(palette: crate::theme::Palette, mono: SharedString) -> TextViewStyle {
    let reading = tint(palette.background, palette.foreground, 0.94);
    let code_text = code_text(palette);
    let inline_code_bg = inline_code_surface(palette);
    let body_size = px(palette.chat_size);
    let code_size = px(palette.code_size);

    let strong = HighlightStyle {
        color: Some(palette.foreground),
        font_weight: Some(FontWeight::SEMIBOLD),
        ..Default::default()
    };

    let inline_code = HighlightStyle {
        color: Some(code_text),
        background_color: Some(inline_code_bg),
        ..Default::default()
    };
    let inline_code_style =
        StyleRefinementExt::inline_code(code_size, &mono, inline_code_bg, code_text);

    let list_style = StyleRefinementExt::list(reading);
    let blockquote_style = StyleRefinementExt::blockquote(palette.chat_faint(), palette.border);

    let mut code_block = StyleRefinementExt::code_block(&mono, code_size, code_text, palette.code);
    code_block.overflow.x = Some(Overflow::Scroll);
    code_block.text.white_space = Some(WhiteSpace::Nowrap);

    let code_label = style_base()
        .text_size(px((palette.ui_size - 2.0).max(10.0)))
        .line_height(relative(CODE_LINE_HEIGHT))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.chat_faint());

    // A table has no well (D-62), and the window can be translucent. Without
    // a fill of its own it would get the one of the library.
    let clear = transparent_black();
    let mut table = StyleRefinementExt::table(body_size, reading, clear);
    table.overflow.x = Some(Overflow::Scroll);
    let table_head = StyleRefinementExt::table_head(clear, palette.foreground);
    let mut table_cell = StyleRefinementExt::table_cell(palette.background);
    table_cell.text.white_space = Some(WhiteSpace::Nowrap);

    TextViewStyle::default()
        .with_foreground(reading)
        .with_muted_foreground(palette.muted)
        .with_link(palette.chat_link())
        .with_web_flow(true)
        .with_code_label(code_label)
        .with_selection(palette.diff_selection())
        .with_code_background(palette.code)
        .with_border(palette.border)
        .with_paragraph_gap(rems(1.0))
        .with_strong(strong)
        .with_heading(move |_| {
            // Headings keep the reading size and line; hierarchy is weight,
            // color and spacing (STYLEGUIDE, Chat surface).
            StyleRefinementExt::heading(palette.foreground, body_size)
        })
        .with_inline_code(inline_code)
        .with_inline_code_style(inline_code_style)
        .with_list_style(list_style)
        .with_blockquote_style(blockquote_style)
        .with_code_block(code_block)
        .with_table(table)
        .with_table_head(table_head)
        .with_table_cell(table_cell)
        .with_dark(palette.dark)
}

/// Small constructors for the style refinements passed to TextViewStyle.
struct StyleRefinementExt;

impl StyleRefinementExt {
    fn heading(color: Hsla, size: gpui::Pixels) -> gpui::StyleRefinement {
        style_base()
            .text_color(color)
            .text_size(size)
            .line_height(relative(READING_LINE_HEIGHT))
            .font_weight(FontWeight::SEMIBOLD)
            .p_0()
    }

    fn inline_code(
        size: gpui::Pixels,
        mono: &SharedString,
        background: Hsla,
        color: Hsla,
    ) -> gpui::StyleRefinement {
        style_base()
            .font_family(mono.clone())
            .text_size(size)
            .text_color(color)
            .bg(background)
            .px(px(4.))
            .py(px(1.))
            .rounded(px(4.))
    }

    fn list(color: Hsla) -> gpui::StyleRefinement {
        style_base().text_color(color)
    }

    fn blockquote(color: Hsla, border: Hsla) -> gpui::StyleRefinement {
        style_base()
            .text_color(color)
            .border_color(border)
            .pl(px(12.))
    }

    fn code_block(
        mono: &SharedString,
        size: gpui::Pixels,
        color: Hsla,
        surface: Hsla,
    ) -> gpui::StyleRefinement {
        style_base()
            .font_family(mono.clone())
            .text_size(size)
            .line_height(relative(CODE_LINE_HEIGHT))
            .text_color(color)
            .bg(surface)
            .border_0()
            .rounded(px(12.))
            .px(px(12.))
            .pt(px(8.))
            .pb(px(8.))
    }

    /// The first and the last column stand on the edges of the text. All cells
    /// have one padding, so the frame is wider by it and what is around it cuts
    /// that off.
    fn table(size: gpui::Pixels, color: Hsla, surface: Hsla) -> gpui::StyleRefinement {
        style_base()
            .w_auto()
            .mx(px(-CELL_PADDING))
            .text_size(size)
            .line_height(relative(READING_LINE_HEIGHT))
            .text_color(color)
            .bg(surface)
            .border_0()
            .rounded(px(0.))
    }

    fn table_head(surface: Hsla, color: Hsla) -> gpui::StyleRefinement {
        style_base()
            .bg(surface)
            .text_color(color)
            .font_weight(FontWeight::SEMIBOLD)
    }

    fn table_cell(surface: Hsla) -> gpui::StyleRefinement {
        style_base()
            .px(px(CELL_PADDING))
            .py(px(8.))
            .border_color(surface.opacity(0.0))
    }
}

fn style_base() -> gpui::StyleRefinement {
    gpui::StyleRefinement::default()
}

/// Copy, at the end of a code block's header or over a block without one.
fn code_block_actions(
    message_id: &str,
    block: &CodeBlock,
    palette: crate::theme::Palette,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    // The start of a block does not move while its reply grows, so the button
    // keeps its hover, focus and notice. Copy takes the text of the last draw.
    let code = block.code();
    let id = match &block.span {
        Some(span) => format!("{message_id}/code/{}", span.start),
        None => format!("{message_id}/code/text/{code}"),
    };
    let lang = block.lang().filter(|lang| !lang.is_empty());
    let words = CopyWords {
        label: "Copy code",
        copied: "Copied",
        icon: true,
        // Beside a language it always shows.
        pointed: lang.is_none(),
    };
    copy_button(
        &id,
        "code",
        move || code.to_string(),
        words,
        palette,
        window,
        cx,
    )
}

#[derive(Default)]
struct CopyFeedback {
    result: Option<Result<(), String>>,
    reset: Option<gpui::Task<()>>,
}

impl CopyFeedback {
    fn copy(&mut self, value: String, cx: &mut gpui::Context<Self>) {
        self.result = Some(crate::clipboard::CopyIntent::begin(cx).write(value, cx));
        // Replacing the task cancels the previous notice's deadline. A new
        // click always owns the clipboard, even when the text is identical.
        self.reset = Some(cx.spawn(async move |state, cx| {
            cx.background_executor().timer(COPY_FEEDBACK).await;
            let _ = state.update(cx, |feedback, cx| {
                feedback.result = None;
                cx.notify();
            });
        }));
        cx.notify();
    }
}

/// The message under the pointer, which shows the controls of its blocks.
const MESSAGE: &str = "message-text";

#[derive(Clone, Copy)]
struct CopyWords {
    label: &'static str,
    copied: &'static str,
    /// An icon that turns into a check, named by its tooltip.
    icon: bool,
    /// Shows only under the pointer, with the focus or to tell a result.
    pointed: bool,
}

fn copy_button(
    message_id: &str,
    kind: &'static str,
    value: impl Fn() -> String + 'static,
    words: CopyWords,
    palette: crate::theme::Palette,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let key = SharedString::from(format!("sphyrna.assistant.copy/{kind}/{message_id}"));
    let state: Entity<CopyFeedback> =
        window.use_keyed_state(key.clone(), cx, |_, _| CopyFeedback::default());
    let (caption, text_color) = match &state.read(cx).result {
        Some(Ok(())) => (words.copied, palette.success),
        Some(Err(_)) => ("Copy failed", palette.danger),
        None => (words.label, palette.chat_faint()),
    };
    let glyph = match &state.read(cx).result {
        Some(Ok(())) => "check-lg",
        _ => "copy",
    };
    let hidden = words.pointed && state.read(cx).result.is_none();
    let hover_bg = palette.hover;
    let hover_fg = palette.foreground;
    let focus = palette.focus_ring();

    let button = div().id(ElementId::NamedChild(
        std::sync::Arc::new(ElementId::Name(key)),
        "button".into(),
    ));
    #[cfg(feature = "driver")]
    let button = match (message_id, kind) {
        ("expanded", "table-markdown" | "table-csv") => button.children(reply_target(kind, cx)),
        (_, "table-markdown") => button.children(reply_target("inline-markdown", cx)),
        _ => button,
    };
    button
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .h(px(24.))
        .map(|button| {
            if words.icon {
                button.w(px(24.)).tooltip(move |window, cx| {
                    crate::tooltip::Tooltip::new(caption).build(window, cx)
                })
            } else {
                button
                    .px(px(8.))
                    .rounded(px(8.))
                    .font_weight(FontWeight::MEDIUM)
            }
        })
        .when(hidden, |button| {
            button
                .opacity(0.)
                .group_hover(MESSAGE, |style| style.opacity(1.))
                .focus(|style| style.opacity(1.))
        })
        .when(words.icon, |button| button.rounded(px(6.)))
        .cursor_default()
        .text_size(px((palette.ui_size - 2.0).max(10.0)))
        .line_height(relative(CODE_LINE_HEIGHT))
        .text_color(text_color)
        .role(gpui::Role::Button)
        .aria_label(caption)
        .tab_index(0)
        .focus_visible(move |style| style.shadow(focus.clone()))
        .hover(move |style| {
            let style = style.bg(hover_bg);
            if words.icon {
                style.text_color(hover_fg)
            } else {
                style
            }
        })
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            state.update(cx, |feedback, cx| feedback.copy(value(), cx));
        })
        .map(|button| {
            if words.icon {
                button.child(
                    svg()
                        .path(format!("icons/{glyph}.svg"))
                        .size(px(14.))
                        .flex_shrink_0()
                        .text_color(text_color),
                )
            } else {
                button.child(caption)
            }
        })
        .into_any_element()
}

fn is_allowed_link(url: &str) -> bool {
    if url
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
    {
        return false;
    }
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
        return false;
    }
    if rest.starts_with('/') {
        return false;
    }
    reqwest::Url::parse(url)
        .is_ok_and(|url| url.has_host() && url.username().is_empty() && url.password().is_none())
}

/// Block every image load, including HTTP, file and inline data URLs.
fn blocked_image_source(_: &gpui::SharedUri) -> ImageSource {
    ImageSource::from(|_: &mut Window, _: &mut App| None)
}

fn table_markdown(table: &TableData) -> String {
    if !table.markdown.is_empty() {
        return table.markdown.clone();
    }
    let escape = |cell: &str| cell.trim().replace('\n', " ").replace('|', "\\|");
    let header = table
        .headers
        .iter()
        .map(|cell| escape(cell))
        .collect::<Vec<_>>();
    let mut lines = vec![
        format!("| {} |", header.join(" | ")),
        format!("| {} |", vec!["---"; table.headers.len()].join(" | ")),
    ];
    for row in &table.rows {
        let cells = row.iter().map(|cell| escape(cell)).collect::<Vec<_>>();
        lines.push(format!("| {} |", cells.join(" | ")));
    }
    lines.join("\n")
}

fn export_table_csv(table: &TableData) -> String {
    let mut lines = Vec::with_capacity(table.rows.len() + 1);
    lines.push(
        table
            .headers
            .iter()
            .map(|cell| csv_field(cell))
            .collect::<Vec<_>>()
            .join(","),
    );
    for row in &table.rows {
        lines.push(
            row.iter()
                .map(|cell| csv_field(cell))
                .collect::<Vec<_>>()
                .join(","),
        );
    }
    lines.join("\r\n")
}

fn csv_field(value: &str) -> String {
    let prefix = if !is_decimal(value.trim()) && starts_formula(value) {
        "'"
    } else {
        ""
    };
    let escaped = value.replace('"', "\"\"");
    format!("\"{prefix}{escaped}\"")
}

/// Spreadsheet formula guard matching the desktop table export.
fn starts_formula(value: &str) -> bool {
    value
        .chars()
        .find(|ch| !ch.is_whitespace() && !is_format_char(*ch))
        .is_some_and(|ch| matches!(ch, '=' | '+' | '-' | '@' | '＝' | '＋' | '＠' | '－'))
}

fn is_format_char(ch: char) -> bool {
    matches!(
        ch as u32,
        0x00AD
            | 0x0600..=0x0605
            | 0x061C
            | 0x06DD
            | 0x070F
            | 0x0890..=0x0891
            | 0x08E2
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2064
            | 0x2066..=0x206F
            | 0xFEFF
            | 0xFFF9..=0xFFFB
            | 0x110BD
            | 0x110CD
            | 0x13430..=0x1343F
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0001
            | 0xE0020..=0xE007F
    )
}

fn is_decimal(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    let mut index = 0;
    if matches!(bytes[index], b'+' | b'-') {
        index += 1;
    }
    let mut digits = 0;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
        digits += 1;
    }
    if index < bytes.len() && bytes[index] == b'.' {
        index += 1;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return false;
    }
    if index < bytes.len() && matches!(bytes[index], b'e' | b'E') {
        index += 1;
        if index < bytes.len() && matches!(bytes[index], b'+' | b'-') {
            index += 1;
        }
        let exponent_start = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        if index == exponent_start {
            return false;
        }
    }
    index == bytes.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "driver")]
    #[gpui::test]
    fn repeated_copy_wins_before_feedback_expires(cx: &mut gpui::TestAppContext) {
        use gpui::AppContext;
        let first = cx.new(|_| CopyFeedback::default());
        let next = cx.new(|_| CopyFeedback::default());
        for (state, value) in [(&first, "A"), (&next, "B"), (&first, "A")] {
            state.update(cx, |feedback, cx| feedback.copy(value.into(), cx));
            assert_eq!(
                cx.read_from_clipboard().unwrap().text().as_deref(),
                Some(value)
            );
        }
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        {
            first.update(cx, |feedback, cx| {
                feedback.copy("broken\0value".into(), cx);
                assert!(matches!(feedback.result, Some(Err(_))));
            });
            assert_eq!(
                cx.read_from_clipboard().unwrap().text().as_deref(),
                Some("A")
            );
        }
    }

    struct ExtensionsView {
        id: String,
        text: SharedString,
        palette: crate::theme::Palette,
    }

    impl gpui::Render for ExtensionsView {
        fn render(
            &mut self,
            window: &mut Window,
            cx: &mut gpui::Context<Self>,
        ) -> impl IntoElement {
            let text = Some(self.text.clone());
            let _ = message_extensions(&self.id, text, Some(&None), self.palette, window, cx);
            div()
        }
    }

    #[gpui::test]
    fn rich_reply_extensions_are_reused_until_text_or_palette_changes(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let palette = crate::theme::Palette::from_preferences(&Default::default(), false);
        let text: SharedString = "A reply with ~~~math\nx\n~~~ fences".into();
        let (view, cx) = cx.add_window_view(|_, _| ExtensionsView {
            id: "message".into(),
            text: text.clone(),
            palette,
        });
        cx.run_until_parked();
        let start = REPLY_EXTENSION_BUILDS.get();

        view.update(cx, |view, cx| {
            view.text = text.clone();
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(
            REPLY_EXTENSION_BUILDS.get(),
            start,
            "unchanged text and palette rebuilt the extensions"
        );

        view.update(cx, |view, cx| {
            view.text = "A reply with ~~~math\ny\n~~~ fences".into();
            cx.notify();
        });
        cx.run_until_parked();
        let rebuilt = REPLY_EXTENSION_BUILDS.get();
        assert_eq!(rebuilt, start + 1, "changed text reused stale extensions");

        view.update(cx, |view, cx| {
            view.palette = crate::theme::Palette::from_preferences(&Default::default(), true);
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(
            REPLY_EXTENSION_BUILDS.get(),
            rebuilt + 1,
            "changed palette reused stale extensions"
        );
    }

    struct Measured {
        text: String,
        height: std::rc::Rc<std::cell::Cell<f32>>,
    }

    impl gpui::Render for Measured {
        fn render(
            &mut self,
            window: &mut Window,
            cx: &mut gpui::Context<Self>,
        ) -> impl IntoElement {
            let palette = crate::theme::Palette::from_preferences(&Default::default(), true);
            let height = self.height.clone();
            let actions = Interactions::default();
            div()
                .w(px(600.))
                .on_children_prepainted(move |bounds, _, _| {
                    height.set(bounds[0].size.height.into());
                })
                .child(reply("measured", &self.text, palette, actions, window, cx))
        }
    }

    /// The margins of the beta's `markdownDocumentComponents`: the larger one
    /// of two neighbors counts, and only a code block with a language has a
    /// header row.
    #[gpui::test]
    fn blocks_of_a_reply_keep_the_margins_of_the_web_chat(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let mut height = |text: &str| {
            let height = std::rc::Rc::new(std::cell::Cell::new(0.));
            let (text, seen) = (text.to_owned(), height.clone());
            let (_, cx) = cx.add_window_view(move |_, _| Measured { text, height: seen });
            cx.run_until_parked();
            height.get()
        };
        let text = height("One line.");
        let code = height("```\ncargo test\n```");
        assert!(text > 0. && code > 0.);
        assert_eq!(height("```sh\ncargo test\n```") - code, 32.);
        for (source, blocks, gap) in [
            ("One.\n\nTwo.", 2. * text, 16.),
            ("One.\n\n- Two.", 2. * text, 16.),
            ("- One.\n- Two.", 2. * text, 4.),
            ("- One.\n  - Two.", 2. * text, 4.),
            ("- One.\n\n1. Two.", 2. * text, 8.),
            ("- One.\n\n  Two.", 2. * text, 16.),
            ("- One.\n\n> Two.", 2. * text, 8.),
            ("## One\n\n- Two.", 2. * text, 8.),
            ("> One.\n\n```\ncargo test\n```", text + code, 12.),
            ("One.\n\n```\ncargo test\n```", text + code, 16.),
        ] {
            let between = height(source) - blocks;
            assert!((between - gap).abs() < 0.1, "{source:?} has {between}");
        }
    }

    #[test]
    fn only_explicit_safe_links_are_allowed() {
        assert!(is_allowed_link("https://example.com/docs?q=1#top"));
        assert!(is_allowed_link("http://localhost:3000"));
        assert!(!is_allowed_link("mailto:someone@example.com"));
        assert!(!is_allowed_link("file:///etc/passwd"));
        assert!(!is_allowed_link("javascript:alert(1)"));
        assert!(!is_allowed_link("data:text/html,hi"));
        assert!(!is_allowed_link("src/pty/reader.rs"));
        assert!(!is_allowed_link("//example.com/path"));
        assert!(!is_allowed_link("https://"));
        assert!(!is_allowed_link("https://example.com/a b"));
    }

    #[test]
    fn csv_export_quotes_and_guards_formulas() {
        let table = TableData {
            headers: vec!["Case".into(), "Before".into(), "After".into()],
            rows: vec![
                vec!["1 MiB burst".into(), "1.2 GB".into(), "70 MB".into()],
                vec!["=SUM(A1)".into(), "-3.5".into(), "say \"hi\"".into()],
            ],
            markdown: String::new(),
            span: None,
        };
        let csv = export_table_csv(&table);
        assert_eq!(
            csv,
            "\"Case\",\"Before\",\"After\"\r\n\"1 MiB burst\",\"1.2 GB\",\"70 MB\"\r\n\"'=SUM(A1)\",\"-3.5\",\"say \"\"hi\"\"\""
        );
        assert_eq!(csv_field("=cmd|' /C calc'!A0"), "\"'=cmd|' /C calc'!A0\"");
        assert_eq!(csv_field("=1+2"), "\"'=1+2\"");
    }

    #[test]
    fn markdown_table_fallback_escapes_cells() {
        let table = TableData {
            headers: vec!["A".into(), "B".into()],
            rows: vec![vec!["x|y".into(), "line\nbreak".into()]],
            markdown: String::new(),
            span: None,
        };
        assert_eq!(
            table_markdown(&table),
            "| A | B |\n| --- | --- |\n| x\\|y | line break |"
        );
    }
}
