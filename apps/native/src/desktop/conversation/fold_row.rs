//! The quiet lines of a transcript that open what is below them. Their text
//! and chevron answer the pointer, with no wash.
use super::*;

const ROW: &str = "fold-row";

/// Keep the row's tab stop in the same scope as its nested controls.
pub(super) fn focus(id: &str, window: &mut Window, cx: &App) -> (FocusHandle, bool) {
    window.with_global_id(id.to_owned().into(), |id, window| {
        window.with_element_state(id, |prior: Option<FocusHandle>, window| {
            let handle = prior.unwrap_or_else(|| cx.focus_handle().tab_stop(true));
            let visible = window.last_input_was_keyboard() && handle.contains_focused(window, cx);
            ((handle.clone(), visible), handle)
        })
    })
}

/// The reading color, between the strong and the faint text of a transcript.
pub(super) fn reading(p: Palette) -> Hsla {
    p.background.blend(p.foreground.opacity(0.94))
}

/// The smaller words after a line.
pub(super) fn aside(text: impl Into<SharedString>, p: Palette) -> Div {
    div()
        .flex_shrink_0()
        .text_size(px((p.ui_size - 2.).max(10.)))
        .child(text.into())
}

/// What stands on a line. The label starts where the content below it does.
pub(super) struct Line {
    pub(super) glyph: &'static str,
    /// A color of its own for the glyph.
    pub(super) tint: Option<Hsla>,
    pub(super) label: Div,
    pub(super) trailing: Option<Div>,
    /// As wide as its text, with the chevron beside it, as a heading is.
    pub(super) inline: bool,
}

impl Line {
    fn lit<E: InteractiveElement>(el: E, answers: bool, p: Palette) -> E {
        if answers {
            el.group_hover(ROW, move |s| s.text_color(reading(p)))
        } else {
            el
        }
    }

    fn on(self, row: Stateful<Div>, answers: bool, p: Palette) -> Stateful<Div> {
        let glyph = mark(self.glyph, 14., self.tint.unwrap_or(faint(p)));
        let glyph = Self::lit(glyph, answers && self.tint.is_none(), p);
        let wide = !self.inline;
        row.min_w_0()
            .px(px(4.))
            .gap(px(8.))
            .text_size(px(p.ui_size))
            .line_height(relative(1.5))
            .text_color(faint(p))
            .map(|row| {
                if wide {
                    row.w_full().flex_1().flex_shrink(1.)
                } else {
                    row.max_w_full().self_start()
                }
            })
            .child(
                self::row()
                    .when(wide, |el| el.flex_1())
                    .gap(px(4.))
                    .child(
                        self::row()
                            .w(px(16.))
                            .justify_center()
                            .flex_shrink_0()
                            .child(glyph),
                    )
                    .child(Self::lit(
                        self.label
                            .flex()
                            .items_center()
                            .min_w_0()
                            .when(wide, |el| el.flex_1())
                            .gap(px(8.)),
                        answers,
                        p,
                    )),
            )
            .children(self.trailing.map(|el| Self::lit(el, answers, p)))
    }

    /// The same line where nothing opens below it.
    pub(super) fn still(self, id: String, p: Palette) -> Stateful<Div> {
        // The chevron's place, so that the ends of all lines are in one column.
        self.on(row().id(id).h(px(28.)), false, p)
            .child(div().w(px(14.)).flex_shrink_0())
    }

    pub(super) fn opens(
        self,
        id: String,
        title: String,
        fold: DetailFold,
        p: Palette,
        window: &mut Window,
        cx: &ViewCx,
    ) -> Stateful<Div> {
        let name = id.clone();
        self.opens_by(name, title, fold.open, p, window, cx, move |this, cx| {
            this.toggle_detail(&id, fold, cx)
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn opens_by(
        self,
        id: String,
        title: String,
        open: bool,
        p: Palette,
        window: &mut Window,
        cx: &ViewCx,
        toggle: impl Fn(&mut Conversation, &mut ViewCx) + 'static,
    ) -> Stateful<Div> {
        let (handle, visible) = focus(&id, window, cx);
        let button = action(id, title, within_row(p), cx, move |this, _, cx| {
            toggle(this, cx)
        })
        .track_focus(&handle)
        .aria_expanded(open)
        .group(ROW);
        self.on(button, true, p)
            .child(chevron(open, p).when(visible, |el| el.opacity(1.).text_color(reading(p))))
    }
}

/// A line that opens what is below it, without anything on it yet.
pub(super) fn bare(
    id: String,
    title: String,
    open: bool,
    p: Palette,
    cx: &ViewCx,
    toggle: impl Fn(&mut Conversation, &mut ViewCx) + 'static,
) -> Stateful<Div> {
    action(id, title, within_row(p), cx, move |this, _, cx| {
        toggle(this, cx)
    })
    .aria_expanded(open)
    .group(ROW)
    .min_w_0()
    .px(px(4.))
    .gap(px(8.))
    .text_size(px(p.ui_size))
    .line_height(relative(1.5))
    .text_color(faint(p))
}

/// What a line has on it answers the pointer with it.
pub(super) fn lit<E: InteractiveElement>(el: E, p: Palette) -> E {
    Line::lit(el, true, p)
}

/// Shows that a line opens: always while it is open, else under the pointer.
pub(super) fn chevron(open: bool, p: Palette) -> Svg {
    let glyph = if open {
        "chevron-down-md"
    } else {
        "chevron-right-md"
    };
    mark(glyph, 14., faint(p))
        .when(!open, |el| el.opacity(0.))
        .group_hover(ROW, move |s| s.opacity(1.).text_color(reading(p)))
}

/// What a line opened, under its label.
pub(super) fn opened() -> Div {
    column().w_full().pl(px(24.)).pb(px(8.)).gap(px(8.))
}

impl Conversation {
    /// The file that a line names. It opens from its name, and is plain text
    /// where there is nothing to open. It never folds the line it is in.
    pub(super) fn named_file(
        &self,
        id: String,
        path: Option<&str>,
        name: String,
        item: &HistoryItem,
        cx: &ViewCx,
    ) -> AnyElement {
        let p = transcript(Palette::current(cx));
        let text = div()
            .min_w_0()
            .truncate()
            .text_color(reading(p))
            .child(name);
        let reference = path
            .filter(|path| self.archive.is_none() && !path.contains("://"))
            .zip(self.summary(cx).filter(|s| s.id == item.session_id))
            .and_then(|(path, summary)| links::tool_reference(path, &summary.workspace));
        let Some(reference) = reference else {
            return text.into_any_element();
        };
        const FILE: &str = "named-file";
        let session = item.session_id.clone();
        let title = SharedString::from(format!("Open {}", path.unwrap_or_default()));
        action(id, title.clone(), within_row(p), cx, move |this, w, cx| {
            this.file_link(&session, reference.clone(), w, cx)
        })
        .group(FILE)
        .flex_shrink(1.)
        .min_w_0()
        .h(px(20.))
        .child(
            text.underline()
                .text_decoration_color(faint(p))
                .group_hover(FILE, move |s| {
                    s.underline().text_decoration_color(reading(p))
                }),
        )
        .tooltip(move |w, cx| {
            bytebite_code_native::tooltip::Tooltip::new(title.clone()).build(w, cx)
        })
        .into_any_element()
    }
}
