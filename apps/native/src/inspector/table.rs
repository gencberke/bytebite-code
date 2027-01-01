//! Rows and columns. The first row names the columns and stays in sight.
//! Columns are as wide as what they hold and numbers stand at the right.
use super::{Context, Inspector, Page, Row, Window, viewer};
use crate::{theme::Palette, tooltip::Tooltip};
use gpui::{
    Div, Font, FontWeight, ListHorizontalSizingBehavior, Pixels, SharedString, div, prelude::*, px,
    uniform_list,
};
use gpui_component::scroll::{ScrollableElement, ScrollbarAxis};
use std::{cell::RefCell, sync::Arc};

const NUMBERS: f32 = 40.;
/// No column takes the whole panel. The rest of a value is in its tooltip.
const WIDEST: f32 = 360.;
const SHOWN: usize = 512;
/// How many of a column's longest values are measured.
const MEASURED: usize = 16;

type Measured = (Pixels, Font, Arc<Vec<Pixels>>);

#[derive(Default)]
pub(super) struct Table {
    /// The longest values of each column. The widest is as wide as the column.
    longest: Vec<Vec<SharedString>>,
    numeric: Vec<bool>,
    /// The widths, as long as the letters stay the same.
    measured: RefCell<Option<Measured>>,
}

/// "-1,204.50%" and the like.
fn numeric(value: &str) -> bool {
    let value = value.strip_prefix(['-', '−']).unwrap_or(value);
    let value = value.strip_suffix('%').unwrap_or(value);
    value.bytes().any(|b| b.is_ascii_digit())
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || b",.".contains(&b))
}

fn shown(value: &str) -> String {
    let end = value
        .char_indices()
        .nth(SHOWN)
        .map_or(value.len(), |(at, _)| at);
    value[..end].replace(['\n', '\r'], " ")
}

impl Table {
    pub fn new(rows: &[Row]) -> Option<Self> {
        let cells = || rows.iter().filter_map(|row| row.cells.as_ref());
        let columns = cells().map(Vec::len).max()?;
        let mut longest: Vec<Vec<&str>> = vec![vec![]; columns];
        let mut numbers = vec![None; columns];
        for (index, row) in cells().enumerate() {
            for (column, value) in row.iter().enumerate() {
                // Letters differ in width, so some values near the longest count.
                let longest = &mut longest[column];
                let at = longest.partition_point(|other| other.len() >= value.len());
                if at < MEASURED {
                    longest.truncate(MEASURED - 1);
                    longest.insert(at, value);
                }
                // The first value below the header decides.
                if index > 0 && numbers[column].is_none() && !value.is_empty() {
                    numbers[column] = Some(numeric(value));
                }
            }
        }
        Some(Self {
            longest: (longest.into_iter())
                .map(|values| values.into_iter().map(|v| shown(v).into()).collect())
                .collect(),
            numeric: numbers.into_iter().map(|n| n == Some(true)).collect(),
            measured: RefCell::default(),
        })
    }

    fn widths(&self, size: Pixels, window: &Window) -> Arc<Vec<Pixels>> {
        let style = window.text_style();
        let font = style.font();
        if let Some((known, same, widths)) = &*self.measured.borrow()
            && *known == size
            && *same == font
        {
            return widths.clone();
        }
        let width = |text: &SharedString| {
            let run = style.to_run(text.len());
            let line = window
                .text_system()
                .shape_line(text.clone(), size, &[run], None);
            line.width().ceil() + px(25.)
        };
        let widest = |values: &Vec<SharedString>| {
            let width = values.iter().map(width).fold(px(48.), Pixels::max);
            width.min(px(WIDEST))
        };
        let widths: Arc<Vec<_>> = Arc::new(self.longest.iter().map(widest).collect());
        *self.measured.borrow_mut() = Some((size, font, widths.clone()));
        widths
    }
}

/// How the rows of one table are laid out.
#[derive(Clone)]
struct Columns {
    widths: Arc<Vec<Pixels>>,
    numbers: Pixels,
    p: Palette,
}

impl Page {
    /// "5,208 rows, 6 columns"
    fn table_size(&self, columns: usize) -> String {
        let rows = self.rows.len().saturating_sub(1);
        let plural = |count: usize, word: &str| {
            let end = if count == 1 { "" } else { "s" };
            format!("{} {word}{end}", viewer::grouped(count as u64))
        };
        format!("{}, {}", plural(rows, "row"), plural(columns, "column"))
    }
}

impl Inspector {
    pub(super) fn table_body(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let p = Palette::current(cx);
        let page = &self.screen.page;
        let table = page.table.as_ref()?;
        let size = px(p.ui_size);
        let digits = page.rows.last().map_or(1, |row| row.note.len());
        let columns = Columns {
            widths: table.widths(size, window),
            numbers: px(NUMBERS.max(digits as f32 * p.ui_size * 0.62 + 20.)),
            p,
        };
        let aside = self.screen.scroll.0.borrow().base_handle.offset().x;
        let header = div()
            .flex_none()
            .w_full()
            .overflow_hidden()
            .border_b_1()
            .border_color(p.border)
            .child(
                self.cells(0, &columns, cx)
                    .ml(aside)
                    .h(px(32.))
                    .text_size(px((p.ui_size - 2.).max(10.)))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.muted),
            );
        let of = columns.clone();
        let rows = uniform_list(
            "table-rows",
            page.rows.len() - 1,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|row| {
                        this.cells(row + 1, &of, cx)
                            .h(px(32.))
                            .hover(move |row| row.bg(p.hover))
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.screen.scroll)
        .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained);
        Some(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .w_full()
                .text_size(size)
                .line_height(px(20.))
                .child(header)
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .overflow_hidden()
                        .child(rows.size_full())
                        .scrollbar(&self.screen.scroll, ScrollbarAxis::Both),
                )
                .child(
                    div()
                        .flex_none()
                        .px(px(16.))
                        .py(px(8.))
                        .text_size(px((p.ui_size - 2.).max(10.)))
                        .line_height(px(16.))
                        .text_color(p.muted)
                        .child(page.table_size(columns.widths.len())),
                ),
        )
    }

    fn cells(&self, index: usize, columns: &Columns, cx: &Context<Self>) -> gpui::Stateful<Div> {
        let Columns { widths, numbers, p } = columns;
        let p = *p;
        let page = &self.screen.page;
        let row = &page.rows[index];
        // A table that is read again can be painted once more under the new
        // generation. Only resolve clicks from a settled page.
        let generation = (!self.loading).then_some(self.generation);
        let right = |column: usize| (page.table.as_ref()).is_some_and(|t| t.numeric[column]);
        div()
            .id(("table-row", index))
            .flex()
            .items_center()
            .min_w_full()
            .whitespace_nowrap()
            .child(
                div()
                    .flex_none()
                    .w(*numbers)
                    .pr(px(8.))
                    .text_right()
                    .text_size(px((p.ui_size - 2.).max(10.)))
                    .text_color(p.muted)
                    .children((index > 0).then(|| row.note.clone())),
            )
            .children(widths.iter().enumerate().map(|(column, width)| {
                let value = (row.cells.as_ref()).and_then(|cells| cells.get(column));
                let value = value.map(String::as_str).unwrap_or_default();
                let tip = shown(value);
                div()
                    .id(("cell", column))
                    .flex_none()
                    .w(*width)
                    .px(px(12.))
                    .truncate()
                    .when(right(column), |cell| cell.text_right())
                    .child(tip.clone())
                    .when(!value.is_empty(), |cell| {
                        cell.cursor_pointer()
                            .active(move |cell| cell.bg(p.pressed))
                            .tooltip(move |w, cx| {
                                Tooltip::new(format!("{tip}\nClick to copy")).build(w, cx)
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let rows = &this.screen.page.rows;
                                if generation == Some(this.generation)
                                    && !this.loading
                                    && let Some(cells) =
                                        rows.get(index).and_then(|row| row.cells.as_ref())
                                    && let Some(value) = cells.get(column)
                                {
                                    crate::clipboard::write(value.clone(), cx);
                                }
                            }))
                    })
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_value_says_which_columns_hold_numbers() {
        let mut page = Page::default();
        for (number, row) in [
            ["name", "count", "rate"],
            ["", "1,204", "-3.5%"],
            ["a", "n/a", ""],
        ]
        .into_iter()
        .enumerate()
        {
            page.table_row(number.to_string(), row.map(String::from).to_vec());
        }
        let table = Table::new(&page.rows).unwrap();
        assert_eq!(table.numeric, [false, true, true]);
        assert_eq!(table.longest[1][0].as_ref(), "count");
        assert_eq!(page.table_size(3), "2 rows, 3 columns");
        for text in ["", "-", "1a", "2026-01-02", "."] {
            assert!(!numeric(text), "{text}");
        }
    }
}
