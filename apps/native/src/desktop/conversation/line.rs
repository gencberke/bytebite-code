//! Presentation of the committed Turn header. Only a mounted live row owns
//! a one-second clock. Settled rows have no timer or engine reads.
use super::*;
use bytebite_code_contracts::{TokenCounts, TurnUsageCoverage};
pub(in crate::desktop) use bytebite_code_native::tool_run::duration;

pub(super) fn faint(p: Palette) -> Hsla {
    p.chat_faint()
}

pub(super) fn automatic_resume(turn: &TurnOverview, p: Palette) -> Option<Div> {
    turn.limit_continuation
        .as_ref()
        .filter(|c| c.automatic)
        .map(|_| {
            notices::plain(
                None,
                "Resumed automatically after the usage limit reset.",
                p,
            )
        })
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
    Some(day_name(day, today))
}

/// The name of a day, as `activityDateLabel` has it. Only the days since
/// Monday go by their weekday alone.
fn day_name(day: chrono::NaiveDate, today: chrono::NaiveDate) -> String {
    use chrono::Datelike as _;
    let ago = (today - day).num_days();
    let format = match ago {
        ..=0 => return "Today".into(),
        1 => return "Yesterday".into(),
        _ if ago <= i64::from(today.weekday().num_days_from_monday()) => "%A",
        _ if day.year() == today.year() => "%A, %B %-d",
        _ => "%A, %B %-d, %Y",
    };
    day.format(format).to_string()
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

/// A count and what it counts.
type Part = (&'static str, String);

fn grouped(tokens: u32) -> String {
    let digits = tokens.to_string();
    let mut text = String::with_capacity(digits.len() + 3);
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

fn breakdown(parts: Vec<Part>, window: &mut Window, cx: &mut App) -> AnyView {
    bytebite_code_native::tooltip::Tooltip::element(move |_, _| {
        let names = parts.iter().map(|(name, _)| div().child(*name));
        let counts = parts.iter().map(|(_, count)| div().child(count.clone()));
        row()
            .gap(px(16.))
            .child(column().children(names))
            .child(column().items_end().children(counts))
    })
    .build(window, cx)
}

fn usage(tokens: TokenCounts, complete: bool) -> (String, Option<Vec<Part>>) {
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
            parts.push(("Read from cache", grouped(cached)));
            parts.push(("New input", grouped(input.saturating_sub(cached))));
        } else {
            parts.push(("Input", grouped(input)));
        }
    }
    if let Some(output) = tokens.output_tokens {
        parts.push(("Output", grouped(output)));
    }
    (label, Some(parts))
}

/// The space a line has for a second that is wider than the one laid out.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Room {
    /// The whole row, for any text.
    Row,
    /// The gap after the line, whose words stand still.
    Right,
    /// The gap before the line, which ends where it ended.
    Left,
}

/// Two digits of another width fit in the gaps around a line.
const SLACK: Pixels = px(4.);

/// Words and the seconds of something at work, painted as a layer of their own.
struct Elapsed {
    words: String,
    started_at_ms: f64,
    second: u64,
    line_height: Pixels,
    room: Room,
    /// The width of the line as it was laid out.
    width: Pixels,
    /// Where the last frame that drew the line has it, and in which style.
    painted: Option<(gpui::LiveLayer, Bounds<Pixels>, gpui::TextStyle)>,
    /// The last frame showed a part of the line. One that is scrolled away is
    /// drawn again before it comes back.
    in_sight: bool,
    /// The line as it was shaped last, which the steps of a reply repeat.
    shaped: Option<Shaped>,
}

struct Shaped {
    text: String,
    style: gpui::TextStyle,
    rem: Pixels,
    line: gpui::ShapedLine,
}

impl Elapsed {
    fn new(words: String, started_at_ms: f64, line_height: Pixels, room: Room) -> Self {
        Self {
            words,
            started_at_ms,
            second: elapsed(started_at_ms),
            line_height,
            room,
            width: px(0.),
            painted: None,
            in_sight: false,
            shaped: None,
        }
    }

    fn text(&self) -> String {
        self.words.clone() + &duration(self.second)
    }

    fn origin(&self, line: &gpui::ShapedLine, bounds: Bounds<Pixels>) -> Point<Pixels> {
        match self.room {
            Room::Left => point(bounds.left() + self.width - line.width, bounds.top()),
            _ => bounds.origin,
        }
    }

    /// The text system of a window keeps every line until the next drawing,
    /// which may be an hour away. This one goes with its only line.
    fn shape(&mut self, style: &gpui::TextStyle, window: &Window, cx: &App) -> gpui::ShapedLine {
        let (text, rem) = (self.text(), window.rem_size());
        if let Some(last) = &self.shaped
            && last.text == text
            && last.rem == rem
            && last.style == *style
        {
            return last.line.clone();
        }
        let run = style.to_run(text.len());
        let size = style.font_size.to_pixels(rem);
        let line = gpui::WindowTextSystem::new(cx.text_system().clone()).shape_line(
            text.clone().into(),
            size,
            &[run],
            None,
        );
        self.shaped = Some(Shaped {
            text,
            style: style.clone(),
            rem,
            line: line.clone(),
        });
        line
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

    fn paint(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &App) {
        self.in_sight = bounds.intersects(&window.content_mask().bounds);
        if !self.in_sight {
            return;
        }
        let style = window.text_style();
        let line = self.shape(&style, window, cx);
        self.width = line.width;
        let area = if self.room == Room::Row {
            bounds
        } else {
            self.line_height = bounds.size.height;
            bounds.dilate(SLACK)
        };
        let origin = self.origin(&line, bounds);
        let layer = window.paint_live_layer(area, |painter| {
            self.glyphs(&line, origin, style.color, painter)
        });
        self.painted = Some((layer, bounds, style));
    }

    /// Puts the present second into the last frame of the window. Returns
    /// false when only a drawing can show it.
    fn show(&mut self, window: &mut Window, cx: &App) -> bool {
        let second = elapsed(self.started_at_ms);
        let (last, next) = (duration(self.second), duration(second));
        if next == last || !self.in_sight {
            // Nothing that is seen changes, or a frame that something else
            // asked for already shows it.
            self.second = second;
            return true;
        }
        if self.room != Room::Row && next.len() != last.len() {
            return false;
        }
        let Some((layer, bounds, style)) = self.painted.take() else {
            return false;
        };
        self.second = second;
        let line = self.shape(&style, window, cx);
        let origin = self.origin(&line, bounds);
        let shown = window.repaint_live_layer(&layer, cx, |painter| {
            self.glyphs(&line, origin, style.color, painter)
        });
        if shown {
            self.painted = Some((layer, bounds, style));
        }
        shown
    }
}

fn elapsed(started_at_ms: f64) -> u64 {
    let now = chrono::Utc::now().timestamp_millis() as f64;
    ((now - started_at_ms) / 1000.).max(0.) as u64
}

/// The wait for the next change of an elapsed time. Every clock changes with a
/// second of the wall clock, so several live rows and panes share one frame and
/// none drifts. After an hour a duration shows only minutes.
fn next_change(started_at_ms: Option<f64>, now_ms: i64) -> Duration {
    let mut next = now_ms + 1;
    if let Some(start) = started_at_ms {
        let minutes = ((now_ms as f64 - start) / 60_000.).floor();
        if minutes >= 60. {
            next = next.max((start + (minutes + 1.) * 60_000.).ceil() as i64);
        }
    }
    let past = next.rem_euclid(1000);
    let second = if past == 0 { next } else { next - past + 1000 };
    Duration::from_millis((second - now_ms) as u64)
}

struct Clock {
    timer: Option<Task<()>>,
    /// Since when the one duration counts that it draws.
    started_at_ms: Option<f64>,
    line: Option<Elapsed>,
    _visibility: gpui::Subscription,
}

/// Draws the view around it again each second.
pub(in crate::desktop) fn live_clock(name: String, window: &mut Window, cx: &mut App) {
    window.use_keyed_state(name, cx, Clock::new);
}

/// The same for a view that shows one duration.
fn redrawn(name: String, started_at_ms: f64, window: &mut Window, cx: &mut App) {
    let clock = window.use_keyed_state(name, cx, Clock::new);
    clock.update(cx, |clock, _| {
        clock.started_at_ms = Some(started_at_ms);
        clock.line = None;
    });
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
        clock.show_line(Elapsed::new(words, started_at_ms, line_height, Room::Row))
    });
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| Clock::paint(&clock, bounds, window, cx),
    )
    .w_full()
    .h(line_height)
}

/// The same for a line as wide as its text, beside something else.
pub(super) fn counted(
    name: String,
    words: String,
    started_at_ms: f64,
    room: Room,
    color: Hsla,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    // A line that is painted by itself has no accessible text.
    if window.is_a11y_active() {
        redrawn(name, started_at_ms, window, cx);
        let text = words + &duration(elapsed(started_at_ms));
        return div().text_color(color).child(text);
    }
    let clock = window.use_keyed_state(name, cx, Clock::new);
    let line = Elapsed::new(words, started_at_ms, px(0.), room);
    let text = line.text();
    clock.update(cx, |clock, _| clock.show_line(line));
    let wrapped = text.clone();
    let line = canvas(
        move |bounds, window, cx| {
            // A layer holds one line. A narrow pane breaks the text into more.
            (bounds.size.height > window.line_height() * 1.5).then(|| {
                let mut text = div().w(bounds.size.width).child(wrapped).into_any_element();
                text.layout_as_root(bounds.size.into(), window, cx);
                text.prepaint_at(bounds.origin, window, cx);
                text
            })
        },
        move |bounds, wrapped, window, cx| match wrapped {
            Some(mut text) => {
                clock.update(cx, |clock, _| clock.line = None);
                text.paint(window, cx)
            }
            None => Clock::paint(&clock, bounds, window, cx),
        },
    );
    div()
        .relative()
        // Gives the line its place.
        .child(div().text_color(transparent_black()).child(text))
        .child(
            div()
                .absolute()
                .inset_0()
                .text_color(color)
                .child(line.size_full()),
        )
}

impl Clock {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let visibility = cx.observe_window_visibility(window, |clock, state, window, cx| {
            clock.sync(state == WindowVisibility::Visible, window, cx);
        });
        let mut clock = Self {
            timer: None,
            started_at_ms: None,
            line: None,
            _visibility: visibility,
        };
        clock.sync(window.is_visible(), window, cx);
        clock
    }

    fn show_line(&mut self, mut line: Elapsed) {
        self.started_at_ms = Some(line.started_at_ms);
        line.shaped = self.line.take().and_then(|last| last.shaped);
        self.line = Some(line);
    }

    fn paint(this: &Entity<Self>, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        this.update(cx, |clock, cx| {
            if let Some(line) = &mut clock.line {
                line.paint(bounds, window, cx);
            }
        })
    }

    fn sync(&mut self, live: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !live {
            // No frame may run to unmount this row while the window is hidden.
            self.timer = None;
        } else if self.timer.is_none() {
            self.timer = Some(cx.spawn_in(window, async move |clock, cx| {
                loop {
                    let now = chrono::Utc::now().timestamp_millis();
                    let next = clock.update(cx, |clock, _| next_change(clock.started_at_ms, now));
                    let Ok(next) = next else {
                        break;
                    };
                    cx.background_executor().timer(next).await;
                    let ticked = clock.update_in(cx, |clock, window, cx| {
                        let line = clock.line.as_mut();
                        if !line.is_some_and(|line| line.show(window, cx)) {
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
    /// Only the active Turn of this Session can split at a wait. A replay
    /// of an older Turn must not inherit the latest Turn's clock.
    pub(super) fn turn_wait(
        &self,
        turn: &TurnOverview,
    ) -> Option<&bytebite_code_contracts::SubagentWait> {
        let control = self.control()?;
        let wait = control.summary.subagent_wait.as_deref()?;
        (turn.status.is_active()
            && turn.id == wait.turn_id
            && control.session_id == turn.session_id)
            .then_some(wait)
    }

    pub(super) fn resumed_line(
        &self,
        turn: &TurnOverview,
        since: f64,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> AnyElement {
        let p = transcript(Palette::current(cx));
        let words = if turn.status == TurnStatus::Stopping {
            "Stopping after "
        } else {
            "Working for "
        };
        row()
            .id(format!("resumed-status-{}-{}", self.key, turn.id))
            .role(Role::Label)
            .h(px(32.))
            .w_full()
            .text_size(px(p.ui_size))
            .line_height(relative(1.5))
            .child(counted(
                format!("resumed-{}-{}", self.key, turn.id),
                words.into(),
                since,
                Room::Left,
                faint(p),
                window,
                cx,
            ))
            .into_any_element()
    }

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
        let wait = self.turn_wait(turn);
        let live = turn.status.is_active() && wait.is_none();
        let mut text = match turn.status {
            _ if wait.is_some() => "Worked",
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
        if let Some(wait) = wait {
            text.push_str(" for ");
            text.push_str(&duration(
                ((wait.started_at_ms - turn.started_at_ms) / 1000.).max(0.) as u64,
            ));
            if wait.resumed_at_ms.is_none() && turn.status == TurnStatus::Working {
                text.push_str(" · waiting for subagents");
            }
        } else if turn.settled_at_ms.is_some() || current {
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
                    redrawn(clock, turn.started_at_ms, window, cx);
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
        let mut reported = None;
        if !live && wait.is_none() {
            let model = &turn.model_id.preview;
            if !model.is_empty() {
                let label = self
                    .check(cx)
                    .or_else(|| self.archived_check(cx))
                    .and_then(|c| c.availability.as_ref())
                    .and_then(|a| a.models.iter().find(|m| m.id == *model))
                    .map_or(model, |m| &m.label);
                text.push_str(" · ");
                text.push_str(label);
            }
            let known = turn.progress.as_ref().and_then(|progress| progress.usage);
            let usage = usage(
                known.map(|u| u.counts).unwrap_or_default(),
                known.is_some_and(|u| u.coverage == TurnUsageCoverage::Complete),
            );
            text.push_str(" · ");
            reported = usage.1.map(|parts| (text.len(), parts));
            text.push_str(&usage.0);
        }
        let color = match turn.status {
            TurnStatus::Failed if turn.limit.is_none() => p.danger,
            _ => faint(p),
        };
        let content = div()
            .min_w_0()
            .truncate()
            .map(|el| match (counting, reported) {
                (Some(line), _) => el.w_full().child(line),
                (None, None) => el.child(text.clone()),
                (None, Some((start, parts))) => el.child(
                    InteractiveText::new(
                        format!("turn-tokens-{key}-{}", turn.id),
                        StyledText::new(text.clone()),
                    )
                    .tooltip(move |index, w, cx| {
                        (index >= start).then(|| breakdown(parts.clone(), w, cx))
                    }),
                ),
            });
        #[cfg(feature = "driver")]
        let content = content.relative().children(acceptance::visible::status(
            key,
            &turn.session_id,
            &turn.id,
            turn.status,
            cx,
        ));
        // A fork keeps its source's harness, so this names an inherited Turn's too. It is as
        // quiet as the line, and stands there from the start so the words stay in place.
        let harness = self
            .history
            .as_ref()
            .map(|h| &h.control.summary)
            .or_else(|| self.summary(cx))
            .map(|summary| {
                let colors = cx.global::<Appearance>().preferences.provider_colors;
                let quiet = Palette {
                    foreground: faint(p),
                    ..p
                };
                sidebar::provider_mark(&summary.provider, colors, quiet).mr(px(2.))
            });
        if live {
            return row()
                .id(format!("turn-status-{key}-{}", turn.id))
                // No live region, or a screen reader would read every second.
                .role(Role::Label)
                .aria_label(text)
                .w_full()
                .h(px(32.))
                .gap(px(4.))
                .text_size(px(p.ui_size))
                .line_height(relative(1.5))
                .text_color(color)
                .children(harness)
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
                .when(self.archive.is_some() && !expanded, |row| {
                    row.child(acceptance::control_target(
                        key,
                        acceptance::Control::Archive(acceptance::ArchiveControl::Activity),
                    ))
                })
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
        .children(harness)
        .when(turn.status == TurnStatus::Failed, |row| {
            row.child(mark(
                if turn.limit.is_some() {
                    "clock"
                } else {
                    "record"
                },
                16.,
                if turn.limit.is_some() {
                    p.warning
                } else {
                    color
                },
            ))
        })
        .child(content.group_hover("turn-line", move |s| s.text_color(p.foreground)))
        .child(
            mark(
                if expanded {
                    "chevron-down-md"
                } else {
                    "chevron-right-md"
                },
                14.,
                color,
            )
            .group_hover("turn-line", move |s| s.text_color(p.foreground)),
        )
        .into_any_element()
    }
}
#[cfg(test)]
mod tests {
    use super::{TokenCounts, count, day_name, duration, grouped, next_change, usage};

    #[test]
    fn a_clock_waits_for_the_next_duration_that_looks_different() {
        let wait = |start, now| next_change(start, now).as_millis();
        // Whole seconds of the wall clock, whenever the work began.
        assert_eq!(wait(None, 5_000), 1_000);
        assert_eq!(wait(Some(300.), 5_999), 1);
        assert_eq!(wait(Some(300.), 3_600_000), 1_000);
        // An hour at work began at 300 ms, so a minute ends at 300 ms too.
        assert_eq!(wait(Some(300.), 3_601_000), 60_000);
        assert_eq!(wait(Some(300.), 3_660_000), 1_000);
        assert_eq!(wait(Some(0.), 3_600_000), 60_000);
    }

    #[test]
    fn a_day_line_names_the_day_as_the_activity_list_does() {
        let day = |text: &str| text.parse::<chrono::NaiveDate>().unwrap();
        // A Thursday.
        let name = |text| day_name(day(text), day("2026-12-31"));
        assert_eq!(name("2027-01-01"), "Today");
        assert_eq!(name("2026-12-31"), "Today");
        assert_eq!(name("2026-12-30"), "Yesterday");
        assert_eq!(name("2026-12-28"), "Monday");
        assert_eq!(name("2026-12-27"), "Sunday, December 27");
        assert_eq!(name("2026-12-22"), "Tuesday, December 22");
        assert_eq!(name("2025-12-31"), "Wednesday, December 31, 2025");
    }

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
        assert_eq!(
            tooltip.unwrap(),
            [
                ("Read from cache", "3,000".to_owned()),
                ("New input", "6,200".to_owned())
            ]
        );
        assert_eq!(grouped(861), "861");
        assert_eq!(grouped(1_861_184), "1,861,184");
        assert_eq!(usage(TokenCounts::default(), false).0, "Usage not reported");
    }
}

#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod pictures {
    // A glob would also import GPUI's own test attribute.
    use super::super::super::test_window::on_a_window;
    use super::{Room, counted, duration, elapsed_line, row};
    use gpui::{
        AppContext as _, Context, HeadlessAppContext, IntoElement, ParentElement as _, Render,
        Styled as _, Window, black, div, prelude::FluentBuilder as _, px, relative, size, white,
    };
    use std::{sync::Arc, time::Duration};

    struct Line {
        text_size: f32,
        room: Option<Room>,
        narrow: bool,
    }

    impl Render for Line {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            // It has not begun, so its second stands still.
            let words = "Working for ".to_owned();
            let text = words.clone() + &duration(0);
            let height = window.pixel_snap(px(self.text_size * 1.5));
            let color = black().opacity(0.6);
            let line = self.room.map(|room| {
                let name = "line".into();
                if room == Room::Row {
                    elapsed_line(name, words, 4e12, height, window, cx).into_any_element()
                } else {
                    let line = counted(name, words, 4e12, room, color, window, cx);
                    // Beside other things it is as wide as its text.
                    if self.narrow {
                        line.into_any_element()
                    } else {
                        row().child(line).into_any_element()
                    }
                }
            });
            let narrow = self.narrow;
            div().size_full().bg(white()).p(px(7.3)).child(
                row()
                    .map(|el| {
                        if narrow {
                            el.w(px(70.)).text_center()
                        } else {
                            el.w_full().h(px(32.))
                        }
                    })
                    .text_size(px(self.text_size))
                    .line_height(relative(1.5))
                    .text_color(color)
                    .child(div().min_w_0().when(!narrow, |el| el.truncate()).map(
                        |el| match line {
                            Some(line) if narrow => el.child(line),
                            Some(line) => el.w_full().child(line),
                            None => el.child(text),
                        },
                    )),
            )
        }
    }

    #[test]
    fn a_line_painted_by_itself_looks_like_text() {
        let wide = [None, Some(Room::Row), Some(Room::Left), Some(Room::Right)];
        for text_size in [12., 13., 14.5, 18.] {
            looks_like_text(text_size, false, &wide);
            looks_like_text(text_size, true, &[None, Some(Room::Right)]);
        }
    }

    fn looks_like_text(text_size: f32, narrow: bool, rooms: &[Option<Room>]) {
        let pictures: Vec<_> = rooms
            .iter()
            .map(|&room| {
                let mut cx = HeadlessAppContext::with_platform(
                    Arc::new(gpui_platform_apple::AppleTextSystem::new()),
                    Arc::new(()),
                    gpui_platform::current_headless_renderer,
                );
                let window = cx
                    .open_window(size(px(300.), px(90.)), |_, cx| {
                        cx.new(|_| Line {
                            text_size,
                            room,
                            narrow,
                        })
                    })
                    .unwrap();
                cx.run_until_parked();
                cx.capture_screenshot(window.into()).unwrap()
            })
            .collect();
        let (plain, layered) = pictures.split_first().unwrap();
        assert!(plain.pixels().any(|pixel| pixel[0] < 200));
        for (index, layered) in layered.iter().enumerate() {
            assert!(
                plain == layered,
                "another picture at {text_size}, narrow: {narrow}, room {index}"
            );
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
            // A paused machine may miss a boundary. Never loop forever if
            // the scheduler cannot fit the capture within the same second.
            for _ in 0..8 {
                // Past the change of the second, with room to look before the next.
                let past = (now() - start).rem_euclid(1000);
                std::thread::sleep(Duration::from_millis(1020 - past as u64));
                let second = (now() - start) / 1000;
                // Drive the GPUI timers without sleeping through the next
                // wall-clock boundary when the OS coalesces short sleeps.
                shown.cx.advance_clock(Duration::from_millis(1_200));
                shown.cx.run_until_parked();
                let after = shown.cx.capture_screenshot(window).unwrap();
                if (now() - start) / 1000 == second {
                    assert!(before != after, "second {second} does not show");
                    seconds += 1;
                    if seconds == 3 {
                        break;
                    }
                }
                before = after;
            }
            assert_eq!(seconds, 3, "could not sample three complete seconds");
            assert_eq!(shown.read(|this, _| this.render_count), frames);
        });
    }
}
