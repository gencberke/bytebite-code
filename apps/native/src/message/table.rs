//! Settled tables. Sorting belongs to a single dialog, never the source message.

mod references;

use std::{cmp::Ordering, rc::Rc, sync::Arc};

use gpui::{
    AnyElement, App, AppContext, BorderStyle, Bounds, Context, Div, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Pixels, Render, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Window, canvas, div, fill, linear_color_stop,
    linear_gradient, outline, point, px, relative, size,
};
use gpui_base::text::{TableData, TextView};
use gpui_component::{
    Sizable, WindowExt,
    button::{Button, ButtonVariants},
};

use super::{
    CELL_PADDING, CopyWords, FileLinks, READING_LINE_HEIGHT, copy_button, export_table_csv,
    is_decimal, markdown_extensions, message_style, secure_view, table_markdown,
};
use crate::theme::Palette;

pub(super) fn actions(
    message_id: &str,
    message: &SharedString,
    table: &TableData,
    palette: Palette,
    files: Option<Arc<FileLinks>>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let id = format!(
        "{message_id}/table/{}",
        table.span.as_ref().map_or(0, |span| span.start)
    );
    // The hook borrows TextView's parsed table. Keep one owned snapshot for
    // the click handler instead of cloning all the cells on every frame.
    let capture = || {
        (
            message.clone(),
            Rc::new(references::snapshot(message, table)),
        )
    };
    let snapshot = window.use_keyed_state(id.clone(), cx, |_, _| capture());
    if snapshot.read(cx).0.as_ptr() != message.as_ptr()
        || snapshot.read(cx).0.len() != message.len()
    {
        snapshot.update(cx, |data, _| *data = capture());
    }
    let source = snapshot.read(cx).1.clone();
    let shown = source.clone();
    let edges = edges(table, palette, window, cx);
    let expand = div().id("expand-table");
    #[cfg(feature = "driver")]
    let expand = expand.children(super::reply_target("expand-table", cx));
    let expand = expand
        .flex()
        .items_center()
        .h(px(ACTIONS))
        .px(px(8.))
        .rounded(px(8.))
        .cursor_default()
        .font_weight(FontWeight::MEDIUM)
        .text_size(px((palette.ui_size - 2.).max(10.)))
        .text_color(palette.chat_faint())
        .role(Role::Button)
        .aria_label("Expand table")
        .tab_index(0)
        .hover(move |style| style.bg(palette.hover))
        .active(move |style| style.bg(palette.pressed))
        .focus_visible(move |style| style.shadow(palette.focus_ring()))
        .child("Expand")
        // Starting text selection under this button takes focus back from
        // the dialog before its first frame, so it never receives Escape.
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            let view = cx.new(|_| Expanded {
                markdown: table_markdown(&source).into(),
                source: source.clone(),
                sorted: None,
                files: files.clone(),
                palette,
            });
            window.open_dialog(cx, move |dialog, window, _| {
                dialog
                    .title("Table")
                    .centered()
                    .w(window.viewport_size().width - px(32.))
                    .child(view.clone())
            });
        });
    let row = copy_actions(&id, &shown, palette, window, cx)
        .gap_0()
        .child(expand)
        .into_any_element();
    div()
        .child(above(row, table, window, cx))
        .child(edges)
        .into_any_element()
}

/// The room that a settled table leaves above itself for its actions.
pub(super) const ACTIONS: f32 = 24.;

/// TextView puts the actions below a table. The beta has them above it, where
/// the margin of the table leaves their room.
fn above(mut row: AnyElement, table: &TableData, window: &mut Window, cx: &mut App) -> AnyElement {
    let Some(scroll) = scroll(table, window, cx) else {
        return row;
    };
    canvas(
        move |place, window, cx| {
            let origin = point(place.left(), scroll.bounds().top() - px(ACTIONS));
            row.prepaint_as_root(
                origin,
                size(place.size.width, px(ACTIONS)).into(),
                window,
                cx,
            );
            row
        },
        |_, mut row, window, cx| row.paint(window, cx),
    )
    .w_full()
    .h_0()
    .into_any_element()
}

/// The scroll position that TextView keeps for a table, under its own name.
fn scroll(table: &TableData, window: &mut Window, cx: &mut App) -> Option<ScrollHandle> {
    let start = table.span.as_ref()?.start;
    let name = ("table-scroll", start);
    let state = window.use_keyed_state(name, cx, |_, _| ScrollHandle::default());
    Some(state.read(cx).clone())
}

/// An edge of a table that hides columns fades, and the scrolled part then takes
/// the focus. TextView draws the table and keeps its scroll position under the
/// name used here; this draws over it, as the row below a table comes later.
pub(super) fn edges(
    table: &TableData,
    p: Palette,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let Some(start) = table.span.as_ref().map(|span| span.start) else {
        return div().into_any_element();
    };
    let Some(scroll) = scroll(table, window, cx) else {
        return div().into_any_element();
    };
    let region = window.use_keyed_state(("table-region", start), cx, |_, cx| {
        (cx.focus_handle(), false)
    });
    let (focus, scrolls) = region.read(cx).clone();
    let shown = scrolls && focus.is_focused(window) && window.last_input_was_keyboard();
    let page = cx
        .has_global::<crate::appearance::Appearance>()
        .then(|| crate::appearance::page(cx))
        .filter(|page| !page.is_transparent());
    let moved = scroll.clone();
    let fades = canvas(
        move |_, _, cx| {
            // Known only after the layout, so the first frame draws once more.
            let hides = scroll.max_offset().x > px(1.);
            if hides != scrolls {
                cx.defer(move |cx| {
                    region.update(cx, |region, cx| {
                        region.1 = hides;
                        cx.notify();
                    })
                });
            }
            scroll
        },
        move |_, scroll, window, _| {
            let area = scroll.bounds();
            let area = Bounds::from_corners(
                area.origin + point(px(CELL_PADDING), px(0.)),
                area.bottom_right() - point(px(CELL_PADDING), px(0.)),
            );
            if let Some(page) = page {
                let width = area.size.width * 0.1;
                let clear = linear_color_stop(page.opacity(0.), 0.);
                let solid = linear_color_stop(page, 1.);
                let [start, end] = hidden(scroll.offset().x, scroll.max_offset().x);
                let strip = size(width, area.size.height);
                if start {
                    let fade = linear_gradient(270., clear, solid);
                    window.paint_quad(fill(Bounds::new(area.origin, strip), fade));
                }
                if end {
                    let at = point(area.right() - width, area.top());
                    let fade = linear_gradient(90., clear, solid);
                    window.paint_quad(fill(Bounds::new(at, strip), fade));
                }
            }
            if shown {
                window.paint_quad(outline(area, p.ring, BorderStyle::Solid).border_widths(px(2.)));
            }
        },
    )
    .absolute()
    .size_0();
    let edges = div()
        .id(("table-edges", start))
        .absolute()
        .size_0()
        .child(fades);
    if !scrolls {
        return edges.into_any_element();
    }
    edges
        .role(Role::Region)
        .aria_label("Scrollable table")
        .track_focus(&focus.tab_index(0).tab_stop(true))
        .on_key_down(move |event, window, cx| {
            let offset = moved.offset();
            let max = moved.max_offset();
            let next = match event.keystroke.key.as_str() {
                _ if event.keystroke.modifiers.modified() => return,
                "end" => point(-max.x, offset.y),
                key @ ("left" | "right" | "home") => {
                    crate::reading::scroll_target(key, offset, max, px(0.))
                }
                _ => return,
            };
            cx.stop_propagation();
            if next != offset {
                moved.set_offset(next);
                window.refresh();
            }
        })
        .into_any_element()
}

/// Whether columns are out of sight at the start and at the end.
fn hidden(offset: Pixels, max: Pixels) -> [bool; 2] {
    [-offset > px(1.), max + offset > px(1.)]
}

fn copy_actions(
    id: &str,
    table: &Rc<TableData>,
    palette: Palette,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    // The exports are built on a click, not whenever the table is drawn.
    let (markdown, csv) = (table.clone(), table.clone());
    // The dialog of a table always shows them.
    let pointed = id != "expanded";
    let words = |label, copied| CopyWords {
        label,
        copied,
        icon: false,
        pointed,
    };
    div()
        .flex()
        .items_center()
        .justify_end()
        .gap_1()
        .w_full()
        .child(copy_button(
            id,
            "table-markdown",
            move || table_markdown(&markdown),
            words("Copy as Markdown", "Markdown copied"),
            palette,
            window,
            cx,
        ))
        .child(copy_button(
            id,
            "table-csv",
            move || export_table_csv(&csv),
            words("Copy as CSV", "CSV copied"),
            palette,
            window,
            cx,
        ))
}

struct Expanded {
    source: Rc<TableData>,
    sorted: Option<(Sort, Rc<TableData>)>,
    /// The Markdown of the table in its current order.
    markdown: SharedString,
    files: Option<Arc<FileLinks>>,
    palette: Palette,
}

impl Render for Expanded {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Self {
            source,
            sorted,
            markdown,
            files,
            palette,
        } = self;
        let table = sorted.as_ref().map_or(&*source, |(_, data)| data);
        let mut toolbar = copy_actions("expanded", table, *palette, window, cx);
        if sorted.is_some() {
            let reset = Button::new("reset-table");
            #[cfg(feature = "driver")]
            let reset = reset.children(super::reply_target("reset-table", cx));
            toolbar = toolbar.child(reset.ghost().xsmall().label("Reset order").on_click(
                cx.listener(|view, _, _, cx| {
                    view.sorted = None;
                    view.markdown = table_markdown(&view.source).into();
                    cx.notify();
                }),
            ));
        }
        let mut content = div()
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .gap_2()
            .child(toolbar);
        if table.rows.len() > 1 {
            // TextView owns the rendered header. Keep its links clickable and
            // leave column controls in reach while the table scrolls.
            let mut columns = div()
                .id("sort-columns")
                .flex()
                .w_full()
                .overflow_x_scroll()
                .gap_1();
            for (column, label) in table.headers.iter().enumerate() {
                let name = if label.is_empty() {
                    format!("column {}", column + 1)
                } else {
                    label.clone()
                };
                let active = sorted
                    .as_ref()
                    .map(|(sort, _)| *sort)
                    .filter(|sort| sort.column == column);
                let arrow = match active {
                    Some(sort) if sort.descending => "↓",
                    Some(_) => "↑",
                    None => "↕",
                };
                let next = Sort {
                    column,
                    descending: active.is_some_and(|sort| !sort.descending),
                };
                let direction = if next.descending {
                    "descending"
                } else {
                    "ascending"
                };
                let sort = Button::new(("sort-table", column));
                #[cfg(feature = "driver")]
                let sort = if column == 0 {
                    sort.children(super::reply_target("sort-table-first", cx))
                } else {
                    sort
                };
                columns = columns.child(
                    sort.ghost()
                        .small()
                        .label(format!("{name} {arrow}"))
                        .accessibility_label(format!("Sort {name} {direction}"))
                        .on_click(cx.listener(move |view, _, _, cx| {
                            let sorted = next.apply(&view.source);
                            view.markdown = table_markdown(&sorted).into();
                            view.sorted = Some((next, Rc::new(sorted)));
                            cx.notify();
                        })),
                );
            }
            content = content.child(columns);
        }
        let mono = gpui_base::Theme::global(cx).tokens.typography.mono;
        let text = TextView::markdown("expanded-table", markdown.clone())
            .style(message_style(*palette, mono))
            .markdown_extensions(markdown_extensions());
        content.child(
            div()
                .id("expanded-table-scroll")
                .role(Role::Region)
                .aria_label("Expanded table")
                .tab_index(0)
                .max_h(window.viewport_size().height - px(208.))
                .w_full()
                .overflow_x_hidden()
                .overflow_y_scroll()
                .text_size(px(palette.chat_size))
                .line_height(relative(READING_LINE_HEIGHT))
                .child(secure_view(text, files.clone()).w_full()),
        )
    }
}

#[derive(Clone, Copy)]
struct Sort {
    column: usize,
    descending: bool,
}

impl Sort {
    fn apply(self, source: &TableData) -> TableData {
        // gpui-base serializes each row on one line, escaping pipes and
        // collapsing cell newlines. Move whole lines to retain link targets,
        // code, emphasis and alignment without interpreting Markdown again.
        let original = table_markdown(source);
        let lines: Vec<_> = original.lines().collect();
        let mut order: Vec<_> = (0..source.rows.len()).collect();
        let value = |i: usize| {
            source.rows[i]
                .get(self.column)
                .map_or("", |cell| cell.trim())
        };
        order.sort_by(|&a, &b| {
            let result = compare(value(a), value(b));
            if self.descending {
                result.reverse()
            } else {
                result
            }
        });
        let markdown = lines
            .iter()
            .take(2)
            .copied()
            .chain(order.iter().filter_map(|&i| lines.get(i + 2).copied()))
            .collect::<Vec<_>>()
            .join("\n");
        TableData {
            headers: source.headers.clone(),
            rows: order.into_iter().map(|i| source.rows[i].clone()).collect(),
            markdown,
            span: source.span.clone(),
        }
    }
}

fn compare(a: &str, b: &str) -> Ordering {
    let decimal = |s: &str| is_decimal(s).then(|| s.parse::<f64>().ok()).flatten();
    match (decimal(a), decimal(b)) {
        (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(Ordering::Equal),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => natural_cmp(a, b),
    }
}

// Compare digit runs by magnitude without overflowing on long identifiers.
fn natural_cmp(mut a: &str, mut b: &str) -> Ordering {
    while let (Some(x), Some(y)) = (a.chars().next(), b.chars().next()) {
        let result = if x.is_ascii_digit() && y.is_ascii_digit() {
            let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
            let (x, rest_a) = a.split_at(digits(a));
            let (y, rest_b) = b.split_at(digits(b));
            a = rest_a;
            b = rest_b;
            let (x, y) = (x.trim_start_matches('0'), y.trim_start_matches('0'));
            x.len().cmp(&y.len()).then_with(|| x.cmp(y))
        } else {
            a = &a[x.len_utf8()..];
            b = &b[y.len_utf8()..];
            x.to_lowercase().cmp(y.to_lowercase())
        };
        if result != Ordering::Equal {
            return result;
        }
    }
    a.len().cmp(&b.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::VisualTestContext;

    #[test]
    fn sorted_exports_keep_targets_with_labels_and_leave_inline_order_alone() {
        let table = TableData {
            headers: vec!["Link".into(), "Value".into()],
            rows: vec![
                vec!["A".into(), "12".into()],
                vec!["\u{180e}＝1+2".into(), "-3.5".into()],
                vec!["C".into(), "12".into()],
            ],
            markdown: "| Link | Value |\n| :-- | --: |\n| [A](a.rs) | 12 |\n| [\u{180e}＝1+2](b.rs) | -3.5 |\n| [C](c.rs) | 12 |".into(),
            span: None,
        };
        let sorted = Sort {
            column: 1,
            descending: false,
        }
        .apply(&table);
        assert_eq!(
            table_markdown(&sorted),
            "| Link | Value |\n| :-- | --: |\n| [\u{180e}＝1+2](b.rs) | -3.5 |\n| [A](a.rs) | 12 |\n| [C](c.rs) | 12 |"
        );
        assert_eq!(
            export_table_csv(&sorted),
            "\"Link\",\"Value\"\r\n\"'\u{180e}＝1+2\",\"-3.5\"\r\n\"A\",\"12\"\r\n\"C\",\"12\""
        );
        let reversed = Sort {
            column: 1,
            descending: true,
        }
        .apply(&table);
        assert_eq!(reversed.rows[1][0], "C");
        assert_eq!(table.rows[1][0], "\u{180e}＝1+2");
    }

    #[test]
    fn numeric_values_precede_naturally_ordered_labels() {
        let mut labels = ["item10", "2", "item2", "-3.5", "+1e-2", "10"];
        labels.sort_by(|a, b| compare(a, b));
        assert_eq!(labels, ["-3.5", "+1e-2", "2", "10", "item2", "item10"]);
    }

    struct Reply(SharedString);

    impl Render for Reply {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let p = crate::theme::Palette::from_preferences(&Default::default(), true);
            div().w(px(300.)).child(crate::message::assistant(
                "reply", &self.0, true, p, window, cx,
            ))
        }
    }

    fn regions(cx: &mut VisualTestContext) -> usize {
        let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
        tree.matches("Scrollable table").count()
    }

    #[gpui::test]
    fn only_a_table_with_hidden_columns_takes_the_focus(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        for (columns, expected) in [(2, 0), (40, 1)] {
            let row = |cell: &str| format!("|{}\n", format!(" {cell} |").repeat(columns));
            let text = row("Column") + &row("---") + &row("Value");
            let (_, cx) = cx.add_window_view(|_, _| Reply(text.into()));
            cx.simulate_accessibility_activation();
            cx.run_until_parked();
            assert_eq!(regions(cx), expected, "{columns} columns");
        }
    }

    #[test]
    fn an_edge_fades_only_while_it_hides_columns() {
        let at = |offset: f32| hidden(px(offset), px(200.));
        assert_eq!(at(0.), [false, true]);
        assert_eq!(at(-90.), [true, true]);
        assert_eq!(at(-200.), [true, false]);
        assert_eq!(hidden(px(0.), px(0.)), [false, false]);
    }
}
