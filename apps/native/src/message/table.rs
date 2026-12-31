//! Settled tables. Sorting belongs to a single dialog, never the source message.

mod references;

use std::{cmp::Ordering, rc::Rc, sync::Arc};

use gpui::{
    AnyElement, App, AppContext, Context, Div, InteractiveElement, IntoElement, ParentElement,
    Render, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, px, relative,
};
use gpui_base::text::{TableData, TextView};
use gpui_component::{
    Sizable, WindowExt,
    button::{Button, ButtonVariants},
};

use super::{
    FileLinks, READING_LINE_HEIGHT, copy_button, export_table_csv, is_decimal, markdown_extensions,
    message_style, secure_view, table_markdown,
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
    let expand = Button::new("expand-table");
    #[cfg(feature = "driver")]
    let expand = expand.children(super::table_target("expand-table", cx));
    copy_actions(&id, &source, palette, window, cx)
        .child(
            expand
                .ghost()
                .xsmall()
                .label("Expand")
                .accessibility_label("Expand table")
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
                }),
        )
        .into_any_element()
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
            "Copy as Markdown",
            "Markdown copied",
            palette,
            window,
            cx,
        ))
        .child(copy_button(
            id,
            "table-csv",
            move || export_table_csv(&csv),
            "Copy as CSV",
            "CSV copied",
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
            let reset = reset.children(super::table_target("reset-table", cx));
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
                    sort.children(super::table_target("sort-table-first", cx))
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
}
