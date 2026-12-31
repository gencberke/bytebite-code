//! Driver-only timings, collected in memory. The first frame callback after
//! a clipped-in paint is a render opportunity, not a display timestamp.
use super::*;
use bytebite_code_contracts::TurnStatus;

#[derive(Copy, Clone, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub(in crate::desktop) enum Input {
    Send,
    Key,
    Stop,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Observation {
    round: usize,
    kind: Input,
    session_id: Option<String>,
    turn_id: Option<String>,
    input_ms: f64,
    render_ms: Option<f64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    callbacks: Vec<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    witness_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    callback_error: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<&'static str>,
}

struct Probe {
    origin: Instant,
    window: gpui::AnyWindowHandle,
    key: TabId,
    painted: bool,
    rows: Vec<Observation>,
    callback_diagnostic: bool,
}

impl Global for Probe {}

impl Probe {
    fn now(&self) -> f64 {
        self.origin.elapsed().as_secs_f64() * 1_000.
    }

    fn pending(&self, key: TabId, kind: Input) -> bool {
        !self.painted
            && key == self.key
            && self.rows.last().is_some_and(|row| {
                row.kind == kind && row.error.is_none() && row.render_ms.is_none()
            })
    }

    fn finish_pending(&mut self) {
        if let Some(previous) = self.rows.last_mut()
            && previous.render_ms.is_none()
            && previous.error.is_none()
        {
            previous.error = Some("no visible result before the next input or end of run");
        }
    }
}

pub(super) fn install(window: &Window, cx: &mut App) {
    if env::var_os("BYTEBITE_CODE_NATIVE_MEASURE_RENDER").as_deref() == Some("1".as_ref()) {
        cx.set_global(Probe {
            origin: Instant::now(),
            window: window.window_handle(),
            key: 0,
            painted: false,
            rows: Vec::with_capacity(9),
            callback_diagnostic: env::var_os("BYTEBITE_CODE_NATIVE_CALLBACK_MS").as_deref()
                == Some("3000".as_ref()),
        });
    }
}

/// The driver resumes right after a display tick, a person types at any time.
/// Spread the scored key over the frame so its latency is not always the worst.
pub(super) fn phase(cx: &App) -> Option<Duration> {
    let rounds = cx.try_global::<Probe>()?.rows.len() as u64 / 3;
    Some(Duration::from_millis((rounds * 7 + 5) % 17))
}

pub(super) fn begin(
    kind: Input,
    desktop: &WeakEntity<Desktop>,
    window: &Window,
    cx: &mut App,
) -> Result<()> {
    let Some(probe) = cx.try_global::<Probe>() else {
        return Ok(());
    };
    let round = probe
        .rows
        .iter()
        .filter(|row| row.kind == Input::Send)
        .count()
        .saturating_sub(usize::from(kind != Input::Send));
    let (key, session_id, turn_id, valid) = desktop.read_with(cx, |desktop, cx| {
        let key = desktop.state(cx).active;
        let tab = desktop.tabs[&key].read(cx);
        let editor = tab.input.read(cx).value();
        let turn = tab
            .active_turn()
            .filter(|t| t.status == TurnStatus::Working);
        let valid = match kind {
            Input::Send => {
                tab.session.is_none() && editor.as_str() == format!("Acceptance flow {round}")
            }
            Input::Key => turn.is_some() && editor.is_empty(),
            Input::Stop => turn.is_some() && editor.as_str() == "x",
        };
        (
            key,
            tab.session.clone(),
            turn.map(|turn| turn.id.clone()),
            valid,
        )
    })?;
    let probe = cx.global_mut::<Probe>();
    probe.finish_pending();
    probe.key = key;
    probe.painted = false;
    let visible =
        window.is_visible() && window.is_window_active() && window.window_handle() == probe.window;
    probe.rows.push(Observation {
        round,
        kind,
        session_id,
        turn_id,
        input_ms: probe.now(),
        render_ms: None,
        callbacks: Vec::new(),
        witness_ms: None,
        callback_error: None,
        error: if !visible {
            Some("inactive window at input")
        } else if !valid {
            Some("unexpected input target")
        } else {
            None
        },
    });
    if probe.callback_diagnostic && kind == Input::Key && visible && valid {
        sample_callback(window, desktop.clone(), probe.rows.len() - 1);
    }
    Ok(())
}

// Schedules callback opportunities during the bounded diagnostic only.
// No refresh, notify or scene mutation. GPUI still wakes the display link.
fn sample_callback(window: &Window, desktop: WeakEntity<Desktop>, index: usize) {
    window.on_next_frame(move |window, cx| {
        let probe = cx.global::<Probe>();
        let now = probe.now();
        let row = &probe.rows[index];
        let valid = probe.rows.len() == index + 1
            && window.window_handle() == probe.window
            && window.is_visible()
            && window.is_window_active()
            && row.callbacks.len() < 2048
            && desktop
                .read_with(cx, |d, _| {
                    d.state(cx).active == probe.key
                        && d.tab(probe.key, cx)
                            .and_then(|tab| tab.active_turn())
                            .is_some_and(|turn| {
                                turn.status == TurnStatus::Working
                                    && row.session_id.as_ref() == Some(&turn.session_id)
                                    && row.turn_id.as_ref() == Some(&turn.id)
                            })
                })
                .unwrap_or(false);
        let row = &mut cx.global_mut::<Probe>().rows[index];
        if !valid {
            row.callback_error = Some("stream window lost or interrupted");
            return;
        }
        row.callbacks.push(now);
        if now - row.input_ms < 3000. {
            sample_callback(window, desktop, index);
        }
    });
}

pub(in crate::desktop) fn editor(
    tab: &crate::desktop::Conversation,
    cx: &App,
) -> Option<gpui::AnyElement> {
    let key = tab.key;
    if !cx.try_global::<Probe>()?.pending(key, Input::Key) {
        return None;
    }
    let turn = tab.active_turn()?;
    if tab.input.read(cx).value().as_str() != "x" || turn.status != TurnStatus::Working {
        return None;
    }
    target(key, Input::Key, &turn.session_id, &turn.id, cx)
}

pub(in crate::desktop) fn target(
    key: TabId,
    kind: Input,
    session: &str,
    turn: &str,
    cx: &App,
) -> Option<gpui::AnyElement> {
    let probe = cx.try_global::<Probe>()?;
    if !probe.pending(key, kind) {
        return None;
    }
    let index = probe.rows.len() - 1;
    let row = &probe.rows[index];
    if kind != Input::Send
        && (row.session_id.as_deref() != Some(session) || row.turn_id.as_deref() != Some(turn))
    {
        return None;
    }
    let (session, turn) = (session.to_owned(), turn.to_owned());
    Some(
        canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                let probe = cx.global_mut::<Probe>();
                if !probe.pending(key, kind)
                    || probe.rows.len() != index + 1
                    || window.window_handle() != probe.window
                    || !window.is_visible()
                    || !window.is_window_active()
                    || bounds.size.width <= px(0.)
                    || bounds.size.height <= px(0.)
                    || !window.content_mask().bounds.contains(&bounds.center())
                {
                    return;
                }
                probe.painted = true;
                let now = probe.now();
                probe.rows[index].witness_ms = Some(now);
                window.on_next_frame(move |window, cx| {
                    let probe = cx.global_mut::<Probe>();
                    if probe.rows.len() != index + 1 {
                        return;
                    }
                    let now = probe.now();
                    let row = &mut probe.rows[index];
                    if !window.is_visible() || !window.is_window_active() {
                        row.error = Some("inactive window at render callback");
                        return;
                    }
                    row.session_id = Some(session);
                    row.turn_id = Some(turn);
                    row.render_ms = Some(now);
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .into_any_element(),
    )
}

pub(super) fn take(cx: &mut App) -> Option<Value> {
    if !cx.has_global::<Probe>() {
        return None;
    }
    let probe = cx.global_mut::<Probe>();
    probe.finish_pending();
    Some(json!({"op":"render_probe","rows":probe.rows}))
}
