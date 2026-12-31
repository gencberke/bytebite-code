//! Presentation of the committed Turn header. Only a mounted live row owns
//! a one-second clock. Settled rows have no timer or engine reads.
use super::*;
use bytebite_code_contracts::{TokenCounts, TurnUsageCoverage};

pub(super) fn faint(p: Palette) -> Hsla {
    p.chat_faint()
}

pub(super) fn timestamp(ms: f64) -> String {
    chrono::DateTime::from_timestamp_millis(ms as i64)
        .map(|date| {
            date.with_timezone(&chrono::Local)
                .format("%-I:%M %p")
                .to_string()
        })
        .unwrap_or_default()
}

pub(super) fn day_label(history: &History, index: usize) -> Option<String> {
    let local = |ms: f64| {
        chrono::DateTime::from_timestamp_millis(ms as i64)
            .map(|date| date.with_timezone(&chrono::Local).date_naive())
    };
    let day = local(history.turns.get(index)?.started_at_ms)?;
    let today = chrono::Local::now().date_naive();
    if index == 0 {
        if history.before.is_some() || (day >= today && history.control.summary.fork.is_none()) {
            return None;
        }
    } else if local(history.turns[index - 1].started_at_ms) == Some(day) {
        return None;
    }
    Some(if day == today {
        "Today".into()
    } else if today.pred_opt() == Some(day) {
        "Yesterday".into()
    } else {
        day.format("%b %-d, %Y").to_string()
    })
}

pub(in crate::desktop) fn duration(seconds: u64) -> String {
    match seconds {
        0..60 => format!("{seconds}s"),
        60..3600 => format!("{}m {}s", seconds / 60, seconds % 60),
        _ => format!("{}h {}m", seconds / 3600, (seconds / 60) % 60),
    }
}

fn count(tokens: u64) -> String {
    if tokens < 1000 {
        return tokens.to_string();
    }
    let (unit, scale) = if tokens < 999_500 {
        ("k", 1000)
    } else {
        ("M", 1_000_000)
    };
    let tenths = (tokens * 10 + scale / 2) / scale;
    if tenths < 100 && tenths % 10 != 0 {
        format!("{}.{}{unit}", tenths / 10, tenths % 10)
    } else {
        format!("{}{unit}", (tokens + scale / 2) / scale)
    }
}

fn usage(tokens: TokenCounts, complete: bool) -> (String, Option<String>) {
    let label = match (tokens.input_tokens, tokens.output_tokens) {
        (Some(input), Some(output)) => format!(
            "{} tokens{}",
            count(u64::from(input) + u64::from(output)),
            if complete { "" } else { " reported (partial)" }
        ),
        (Some(input), None) => format!("{} input tokens (partial)", count(input.into())),
        (None, Some(output)) => format!("{} output tokens (partial)", count(output.into())),
        _ => return ("Usage not reported".into(), None),
    };
    let mut parts = Vec::new();
    if let Some(input) = tokens.input_tokens {
        if let Some(cached) = tokens.cached_input_tokens.filter(|c| *c > 0) {
            parts.push(format!("Read from cache  {cached}"));
            parts.push(format!("New input  {}", input.saturating_sub(cached)));
        } else {
            parts.push(format!("Input  {input}"));
        }
    }
    if let Some(output) = tokens.output_tokens {
        parts.push(format!("Output  {output}"));
    }
    (label, Some(parts.join("\n")))
}

/// The words and seconds of the Turn at work, painted as a layer of their own.
struct Elapsed {
    words: String,
    started_at_ms: f64,
    second: u64,
    line_height: Pixels,
    /// Where the last frame that drew the line has it, and in which style.
    painted: Option<(gpui::LiveLayer, Point<Pixels>, gpui::TextStyle)>,
}

impl Elapsed {
    fn new(words: String, started_at_ms: f64, line_height: Pixels) -> Self {
        Self {
            words,
            started_at_ms,
            second: elapsed(started_at_ms),
            line_height,
            painted: None,
        }
    }

    fn shape(&self, style: &gpui::TextStyle, window: &Window) -> gpui::ShapedLine {
        let text = self.words.clone() + &duration(self.second);
        let run = style.to_run(text.len());
        let size = style.font_size.to_pixels(window.rem_size());
        window
            .text_system()
            .shape_line(text.into(), size, &[run], None)
    }

    /// Places the glyphs as a text element does.
    fn glyphs(
        &self,
        line: &gpui::ShapedLine,
        origin: Point<Pixels>,
        color: Hsla,
        painter: &mut gpui::GlyphPainter,
    ) {
        let above = (self.line_height - line.ascent - line.descent) / 2. + line.ascent;
        for run in &line.runs {
            for glyph in run.glyphs.iter() {
                let at = origin + point(glyph.position.x, above + glyph.position.y);
                let _ = painter.paint_glyph(at, run.font_id, glyph.id, line.font_size, color);
            }
        }
    }

    fn paint(&mut self, bounds: Bounds<Pixels>, window: &mut Window) {
        let style = window.text_style();
        let line = self.shape(&style, window);
        let layer = window.paint_live_layer(bounds, |painter| {
            self.glyphs(&line, bounds.origin, style.color, painter)
        });
        self.painted = Some((layer, bounds.origin, style));
    }

    /// Puts the present second into the last frame of the window. Returns
    /// false when only a drawing can show it.
    fn show(&mut self, window: &mut Window) -> bool {
        let second = elapsed(self.started_at_ms);
        if second == self.second {
            // A frame that something else asked for already shows it.
            return true;
        }
        let Some((layer, origin, style)) = self.painted.take() else {
            return false;
        };
        self.second = second;
        let line = self.shape(&style, window);
        let shown = window.repaint_live_layer(&layer, |painter| {
            self.glyphs(&line, origin, style.color, painter)
        });
        if shown {
            self.painted = Some((layer, origin, style));
        }
        shown
    }
}

fn elapsed(started_at_ms: f64) -> u64 {
    let now = chrono::Utc::now().timestamp_millis() as f64;
    ((now - started_at_ms) / 1000.).max(0.) as u64
}

struct Clock {
    timer: Option<Task<()>>,
    line: Option<Elapsed>,
    _visibility: gpui::Subscription,
}

/// Draws the view around it again each second.
pub(in crate::desktop) fn live_clock(name: String, window: &mut Window, cx: &mut App) {
    window.use_keyed_state(name, cx, Clock::new);
}

/// A line that counts seconds without drawing the transcript around it.
fn elapsed_line(
    name: String,
    words: String,
    started_at_ms: f64,
    line_height: Pixels,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let clock = window.use_keyed_state(name, cx, Clock::new);
    clock.update(cx, |clock, _| {
        clock.line = Some(Elapsed::new(words, started_at_ms, line_height))
    });
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| {
            clock.update(cx, |clock, _| {
                if let Some(line) = &mut clock.line {
                    line.paint(bounds, window);
                }
            })
        },
    )
    .w_full()
    .h(line_height)
}

impl Clock {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let visibility = cx.observe_window_visibility(window, |clock, state, window, cx| {
            clock.sync(state == WindowVisibility::Visible, window, cx);
        });
        let mut clock = Self {
            timer: None,
            line: None,
            _visibility: visibility,
        };
        clock.sync(window.is_visible(), window, cx);
        clock
    }

    fn sync(&mut self, live: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !live {
            // No frame may run to unmount this row while the window is hidden.
            self.timer = None;
        } else if self.timer.is_none() {
            self.timer = Some(cx.spawn_in(window, async move |clock, cx| {
                loop {
                    // Every clock ticks on the same second, so several live
                    // rows and panes share one frame and none drifts.
                    let past = chrono::Utc::now().timestamp_subsec_millis().min(999);
                    let next = Duration::from_millis(u64::from(1000 - past));
                    cx.background_executor().timer(next).await;
                    let ticked = clock.update_in(cx, |clock, window, cx| {
                        if !clock.line.as_mut().is_some_and(|line| line.show(window)) {
                            cx.notify();
                        }
                    });
                    if ticked.is_err() {
                        break;
                    }
                }
            }));
        }
    }
}

impl Conversation {
    pub(super) fn turn_line(
        &self,
        turn: &TurnOverview,
        fold: String,
        expanded: bool,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> AnyElement {
        let key = self.key;
        let p = transcript(Palette::current(cx));
        let live = turn.status.is_active();
        let mut text = match turn.status {
            TurnStatus::Working
                if self
                    .summary(cx)
                    .and_then(|s| s.worktree.as_ref())
                    .is_some_and(|t| {
                        t.state == bytebite_code_contracts::SessionWorktreeState::Provisioning
                    }) =>
            {
                "Creating worktree"
            }
            TurnStatus::Working => "Working",
            TurnStatus::Stopping => "Stopping",
            TurnStatus::Completed => "Worked",
            TurnStatus::Interrupted => "Interrupted",
            TurnStatus::Failed => "Failed",
        }
        .to_owned();
        let current = self.active_turn().is_some_and(|t| t.id == turn.id);
        let mut counting = None;
        if turn.settled_at_ms.is_some() || current {
            text.push_str(
                if matches!(turn.status, TurnStatus::Working | TurnStatus::Completed) {
                    " for "
                } else {
                    " after "
                },
            );
            if live && turn.settled_at_ms.is_none() {
                let clock = format!("clock-{key}-{}", turn.id);
                // A line that is painted by itself has no accessible text.
                if window.is_a11y_active() {
                    live_clock(clock, window, cx);
                } else {
                    let height = window.pixel_snap(px(p.ui_size * 1.5));
                    let words = text.clone();
                    let started = turn.started_at_ms;
                    counting = Some(elapsed_line(clock, words, started, height, window, cx));
                }
            }
            text.push_str(&duration(match turn.settled_at_ms {
                Some(end) => ((end - turn.started_at_ms) / 1000.).max(0.) as u64,
                None => elapsed(turn.started_at_ms),
            }));
        }
        let mut breakdown = None;
        if !live {
            let model = &turn.model_id.preview;
            if !model.is_empty() {
                let label = self
                    .check(cx)
                    .and_then(|c| c.availability.as_ref())
                    .and_then(|a| a.models.iter().find(|m| m.id == *model))
                    .map_or(model, |m| &m.label);
                text.push_str(" · ");
                text.push_str(label);
            }
            let reported = turn.progress.as_ref().and_then(|progress| progress.usage);
            let (tokens, tip) = usage(
                reported.map(|u| u.counts).unwrap_or_default(),
                reported.is_some_and(|u| u.coverage == TurnUsageCoverage::Complete),
            );
            breakdown = tip;
            text.push_str(" · ");
            text.push_str(&tokens);
        }
        let color = match turn.status {
            TurnStatus::Failed if turn.limit.is_none() => p.danger,
            _ => faint(p),
        };
        let content = div().min_w_0().truncate().map(|el| match counting {
            Some(line) => el.w_full().child(line),
            None => el.child(text.clone()),
        });
        #[cfg(feature = "driver")]
        let content = content.relative().children(acceptance::visible::status(
            key,
            &turn.session_id,
            &turn.id,
            turn.status,
            cx,
        ));
        if live {
            return row()
                .w_full()
                .h(px(32.))
                .text_size(px(p.ui_size))
                .line_height(relative(1.5))
                .text_color(color)
                .child(content)
                .into_any_element();
        }
        let quiet = Palette {
            hover: transparent_black(),
            ..p
        };
        action(fold.clone(), text, quiet, cx, move |this, _, cx| {
            this.fold(&fold, cx)
        })
        .self_start()
        .max_w_full()
        .h(px(32.))
        .gap(px(4.))
        .text_size(px(p.ui_size))
        .line_height(relative(1.5))
        .text_color(color)
        .group("turn-line")
        .map(|row| {
            #[cfg(feature = "driver")]
            let row = row
                .relative()
                .child(acceptance::control_target(
                    key,
                    acceptance::Control::Output(acceptance::OutputControl::Activity),
                ))
                .when(turn.status == TurnStatus::Interrupted, |row| {
                    row.children(acceptance::render::target(
                        key,
                        acceptance::render::Input::Stop,
                        &turn.session_id,
                        &turn.id,
                        cx,
                    ))
                });
            row
        })
        .when(turn.status == TurnStatus::Failed, |row| {
            row.child(mark(
                if turn.limit.is_some() {
                    "clock"
                } else {
                    "circle-alert"
                },
                14.,
                if turn.limit.is_some() {
                    p.warning
                } else {
                    color
                },
            ))
        })
        .child(content.group_hover("turn-line", move |s| s.text_color(p.foreground)))
        .child(mark(
            if expanded {
                "chevron-down"
            } else {
                "chevron-right"
            },
            14.,
            color,
        ))
        .when_some(breakdown, |row, tip| {
            row.tooltip(move |w, cx| {
                gpui_component::tooltip::Tooltip::new(tip.clone()).build(w, cx)
            })
        })
        .into_any_element()
    }
}
#[cfg(test)]
mod tests {
    use super::{TokenCounts, count, duration, usage};
    #[test]
    fn durations_and_reported_counts_keep_their_units() {
        assert_eq!(duration(59), "59s");
        assert_eq!(duration(60), "1m 0s");
        assert_eq!(duration(3605), "1h 0m");
        assert_eq!(count(999_499), "999k");
        assert_eq!(count(999_500), "1M");
        let counts = TokenCounts {
            input_tokens: Some(9200),
            cached_input_tokens: Some(3000),
            ..Default::default()
        };
        let (label, tooltip) = usage(counts, false);
        assert_eq!(label, "9.2k input tokens (partial)");
        assert_eq!(tooltip.unwrap(), "Read from cache  3000\nNew input  6200");
        assert_eq!(usage(TokenCounts::default(), false).0, "Usage not reported");
    }
}

#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod pictures {
    // A glob would also import GPUI's own test attribute.
    use super::super::super::test_window::on_a_window;
    use super::{duration, elapsed_line, row};
    use gpui::{
        AppContext as _, Context, HeadlessAppContext, IntoElement, ParentElement as _, Render,
        Styled as _, Window, black, div, prelude::FluentBuilder as _, px, relative, size, white,
    };
    use std::{sync::Arc, time::Duration};

    struct Line {
        text_size: f32,
        layered: bool,
    }

    impl Render for Line {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            // It has not begun, so its second stands still.
            let words = "Working for ".to_owned();
            let text = words.clone() + &duration(0);
            let height = window.pixel_snap(px(self.text_size * 1.5));
            let line = self
                .layered
                .then(|| elapsed_line("line".into(), words, 4e12, height, window, cx));
            div().size_full().bg(white()).p(px(7.3)).child(
                row()
                    .w_full()
                    .h(px(32.))
                    .text_size(px(self.text_size))
                    .line_height(relative(1.5))
                    .text_color(black().opacity(0.6))
                    .child(div().min_w_0().truncate().map(|el| match line {
                        Some(line) => el.w_full().child(line),
                        None => el.child(text),
                    })),
            )
        }
    }

    #[test]
    fn a_line_painted_by_itself_looks_like_text() {
        for text_size in [12., 13., 14.5, 18.] {
            let [plain, layered] = [false, true].map(|layered| {
                let mut cx = HeadlessAppContext::with_platform(
                    Arc::new(gpui_platform_apple::AppleTextSystem::new()),
                    Arc::new(()),
                    gpui_platform::current_headless_renderer,
                );
                let window = cx
                    .open_window(size(px(300.), px(60.)), |_, cx| {
                        cx.new(|_| Line { text_size, layered })
                    })
                    .unwrap();
                cx.run_until_parked();
                cx.capture_screenshot(window.into()).unwrap()
            });
            assert!(plain.pixels().any(|pixel| pixel[0] < 200));
            assert!(plain == layered, "another picture at {text_size}");
        }
    }

    #[test]
    fn a_second_at_work_draws_no_transcript() {
        let name = "desktop::conversation::line::pictures::a_second_at_work_draws_no_transcript";
        on_a_window(name, |shown| {
            let now = || chrono::Utc::now().timestamp_millis();
            let start = now();
            shown.work(start);
            // The caret stands still after a while.
            for _ in 0..15 {
                shown.settle();
            }
            let window = shown.window.into();
            let frames = shown.read(|this, _| this.render_count);
            let mut before = shown.cx.capture_screenshot(window).unwrap();
            let mut seconds = 0;
            while seconds < 3 {
                // Past the change of the second, with room to look before the next.
                let past = (now() - start).rem_euclid(1000);
                std::thread::sleep(Duration::from_millis(1020 - past as u64));
                let second = (now() - start) / 1000;
                // Every clock ticks with the wall clock, up to a second later.
                for _ in 0..3 {
                    shown.settle();
                }
                let after = shown.cx.capture_screenshot(window).unwrap();
                if (now() - start) / 1000 == second {
                    assert!(before != after, "second {second} does not show");
                    seconds += 1;
                }
                before = after;
            }
            assert_eq!(shown.read(|this, _| this.render_count), frames);
        });
    }
}
