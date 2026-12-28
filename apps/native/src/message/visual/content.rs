use super::{Fence, Visual, change, fragment::Part};
use crate::theme::Palette;
use gpui::{
    App, Div, Entity, FontStyle, FontWeight, HighlightStyle, Role, SharedString, StyledText, div,
    prelude::*, px, relative,
};
use gpui_component::{
    IconName, Sizable,
    button::{Button, ButtonVariants, Toggle, ToggleGroup},
    slider::Slider,
};
use std::{cell::Cell, ops::Range};

pub(super) fn number(value: f64) -> String {
    if !value.is_finite() {
        return "—".to_owned();
    }
    if value == 0. {
        return "0".to_owned();
    }
    // Round to ten significant digits, then expand the exponent so very
    // small nonzero results remain visible and whole numbers are grouped.
    let rounded = format!("{:.9e}", value.abs());
    let (digits, exponent) = rounded.split_once('e').unwrap();
    let point = exponent.parse::<i32>().unwrap() + 1;
    let digits = digits.replace('.', "");
    let digits = digits.trim_end_matches('0');
    let mut text = if value < 0. {
        "-".to_owned()
    } else {
        String::new()
    };
    if point <= 0 {
        text.push_str("0.");
        text.push_str(&"0".repeat((-point) as usize));
        text.push_str(digits);
    } else {
        let point = point as usize;
        for i in 0..point {
            if i != 0 && (point - i).is_multiple_of(3) {
                text.push(',');
            }
            text.push(digits.as_bytes().get(i).copied().unwrap_or(b'0') as char);
        }
        if digits.len() > point {
            text.push('.');
            text.push_str(&digits[point..]);
        }
    }
    text
}

struct Content<'a> {
    view: &'a Visual,
    fence: &'a Entity<Fence>,
    palette: Palette,
    mono: SharedString,
    next_id: Cell<usize>,
}

impl Visual {
    pub(super) fn content(&self, fence: &Entity<Fence>, palette: Palette, cx: &App) -> Div {
        let content = Content {
            next_id: Cell::new(0),
            view: self,
            fence,
            palette,
            mono: gpui_base::Theme::global(cx).tokens.typography.mono.clone(),
        };
        let mut body = div()
            .min_w_0()
            .text_size(px(palette.chat_size))
            .text_color(palette.foreground)
            .line_height(relative(1.6))
            .child(content.parts(&self.model.content));
        if let Some((_, active)) = self.model.tabs.get(self.tab) {
            let fence = fence.clone();
            let tabs = ToggleGroup::new("views")
                .small()
                .single()
                .accessibility_label("Views")
                .children(self.model.tabs.iter().enumerate().map(|(i, (title, _))| {
                    Toggle::new(("tab", i))
                        .label(title.clone())
                        .checked(i == self.tab)
                }))
                .on_click(move |checked, _, cx| {
                    if let Some(i) = checked.iter().position(|checked| *checked) {
                        change(&fence, cx, |view, _| view.tab = i);
                    }
                });
            body = body
                .child(
                    div()
                        .id("visual-tabs")
                        .my(px(12.))
                        .overflow_x_scroll()
                        .child(tabs),
                )
                .child(content.parts(active));
        }
        body
    }
}

// A paragraph's words and computed outputs share one native text layout,
// so styling and controls do not introduce synthetic line breaks.
#[derive(Default)]
struct Line {
    text: String,
    highlights: Vec<(Range<usize>, HighlightStyle)>,
    code: Vec<(Range<usize>, SharedString)>,
    labels: Vec<String>,
}

impl Line {
    fn append(&mut self, text: &str, style: HighlightStyle, mono: Option<&SharedString>) {
        let start = self.text.len();
        for c in text.chars() {
            if matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c') {
                if !self.text.is_empty() && !self.text.ends_with([' ', '\n']) {
                    self.text.push(' ');
                }
            } else {
                self.text.push(c);
            }
        }
        let range = start..self.text.len();
        if range.is_empty() {
            return;
        }
        if let Some(mono) = mono {
            self.code.push((range.clone(), mono.clone()));
        }
        self.highlights.push((range, style));
    }

    fn flush(&mut self, body: Div, content: &Content<'_>) -> Div {
        if self.text.is_empty() {
            return body;
        }
        let line = std::mem::take(self);
        let text = StyledText::new(line.text)
            .with_highlights(line.highlights)
            .with_font_family_overrides(line.code);
        body.child(
            div()
                .id(content.reading_id())
                .min_w_0()
                .when(!line.labels.is_empty(), |d| {
                    d.role(Role::Group).aria_description(line.labels.join(", "))
                })
                .child(text),
        )
    }
}

impl Content<'_> {
    fn reading_id(&self) -> (&'static str, usize) {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        ("visual-reading", id)
    }

    fn parts(&self, parts: &[Part]) -> Div {
        let mut line = Line::default();
        let body = self.flow(
            parts,
            &mut line,
            div().min_w_0(),
            HighlightStyle::default(),
            false,
        );
        line.flush(body, self)
    }

    fn flow(
        &self,
        parts: &[Part],
        line: &mut Line,
        mut body: Div,
        style: HighlightStyle,
        code: bool,
    ) -> Div {
        let p = self.palette;
        for part in parts {
            match part {
                Part::Text(text) => line.append(text, style, code.then_some(&self.mono)),
                Part::Reading {
                    value,
                    meter: None,
                    label,
                } => {
                    let value = value.evaluate(&self.view.values);
                    let text = number(value);
                    if !value.is_finite() {
                        line.labels.push("Undefined result".to_owned());
                    } else if let Some(label) = label {
                        line.labels.push(format!("{label} {text}"));
                    }
                    line.append(
                        &text,
                        HighlightStyle {
                            font_weight: Some(FontWeight::MEDIUM),
                            ..style
                        },
                        None,
                    );
                }
                Part::Group { tag, children } => match tag.as_str() {
                    "br" => line.text.push('\n'),
                    "span" | "strong" | "b" | "em" | "small" | "code" => {
                        let mut nested = style;
                        match tag.as_str() {
                            "strong" | "b" => nested.font_weight = Some(FontWeight::BOLD),
                            "em" => nested.font_style = Some(FontStyle::Italic),
                            "small" => nested.color = Some(p.muted),
                            "code" => nested.background_color = Some(p.hover),
                            _ => (),
                        }
                        body = self.flow(children, line, body, nested, code || tag == "code");
                    }
                    "ul" | "ol" => {
                        body = line.flush(body, self);
                        let mut index = 0;
                        for child in children {
                            if let Part::Group {
                                tag: item,
                                children,
                            } = child
                                && item == "li"
                            {
                                index += 1;
                                let bullet = if tag == "ul" {
                                    "•".to_owned()
                                } else {
                                    format!("{index}.")
                                };
                                body = body.child(
                                    div()
                                        .flex()
                                        .gap(px(6.))
                                        .pl(px(4.))
                                        .child(bullet)
                                        .child(self.parts(children).flex_1()),
                                );
                            } else {
                                body = body.child(self.parts(std::slice::from_ref(child)));
                            }
                        }
                    }
                    _ => {
                        let group = self
                            .parts(children)
                            .when(tag == "p", |d| d.my(px(8.)))
                            .when(matches!(tag.as_str(), "h3" | "h4" | "summary"), |d| {
                                d.font_weight(FontWeight::MEDIUM)
                            });
                        body = line.flush(body, self).child(group);
                    }
                },
                Part::Input(i) => {
                    let range = &self.view.model.sliders[*i];
                    let text = number(self.view.values[*i]);
                    let label = div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .text_size(px(12.))
                        .child(range.label.clone())
                        .child(div().font_family(self.mono.clone()).child(text.clone()));
                    body = line.flush(body, self).child(
                        div().my(px(12.)).child(label).child(
                            Slider::new(&self.view.sliders[*i])
                                .w_full()
                                .bg(p.foreground)
                                .accessibility_label(if range.indexed() {
                                    format!("{} {text}", range.label)
                                } else {
                                    range.label.clone()
                                }),
                        ),
                    );
                }
                Part::Reading {
                    value,
                    meter: Some((min, max)),
                    label,
                } => {
                    let value = value.evaluate(&self.view.values);
                    if !value.is_finite() {
                        line.append("—", style, None);
                        line.labels.push("Undefined result".to_owned());
                        continue;
                    }
                    let fraction = ((value - min) / (max - min)).clamp(0., 1.);
                    let text = number(value);
                    let meter = div()
                        .id(self.reading_id())
                        .role(Role::Meter)
                        .aria_label(label.as_deref().unwrap_or("Value").to_owned())
                        .aria_min_numeric_value(*min)
                        .aria_max_numeric_value(*max)
                        .aria_numeric_value(value.clamp(*min, *max))
                        .aria_value(text.clone())
                        .flex_1()
                        .h(px(8.))
                        .rounded_full()
                        .bg(p.hover)
                        .child(
                            div()
                                .h_full()
                                .rounded_full()
                                .w(relative(fraction as f32))
                                .bg(p.foreground),
                        );
                    body = line.flush(body, self).child(
                        div().flex().items_center().gap(px(8.)).child(meter).child(
                            div()
                                .font_family(self.mono.clone())
                                .text_size(px(12.))
                                .child(text),
                        ),
                    );
                }
                Part::Details { index, children } => {
                    let index = *index;
                    let open = self.view.disclosures[index];
                    let summary = children
                        .iter()
                        .position(|child| matches!(child, Part::Group{tag,..} if tag=="summary"));
                    let title = match summary.map(|i| &children[i]) {
                        Some(Part::Group { children, .. }) => self.parts(children),
                        _ => div().child("Details"),
                    };
                    let fence = self.fence.clone();
                    let button = Button::new(("details", index))
                        .ghost()
                        .small()
                        .aria_expanded(open)
                        .icon(if open {
                            IconName::ChevronDown
                        } else {
                            IconName::ChevronRight
                        })
                        .child(title)
                        .on_click(move |_, _, cx| {
                            change(&fence, cx, |v, _| v.disclosures[index] = !open)
                        });
                    let mut details = div().my(px(8.)).child(button);
                    if open {
                        if let Some(i) = summary {
                            details = details
                                .child(self.parts(&children[..i]))
                                .child(self.parts(&children[i + 1..]));
                        } else {
                            details = details.child(self.parts(children));
                        }
                    }
                    body = line.flush(body, self).child(details);
                }
            }
        }
        body
    }
}
