//! Opt-in checks for a real viewport. An item in the history model is not
//! evidence that either pane painted it.
use super::*;
use bytebite_code_contracts::TurnStatus;

struct PaneFrames {
    window: gpui::AnyWindowHandle,
    painted: Vec<Paint>,
    generated: Vec<(TabId, String, Point<Pixels>)>,
}
struct Paint {
    key: TabId,
    session: String,
    turn: String,
    content: Content,
}
enum Content {
    Status(TurnStatus),
    Reply(String),
}

impl Global for PaneFrames {}

struct HistoryRoute;
impl Global for HistoryRoute {}

pub(super) fn install(window: &Window, cx: &mut App) {
    if env::var_os("BYTEBITE_CODE_NATIVE_MEASURE_HISTORY").as_deref() == Some("1".as_ref()) {
        cx.set_global(HistoryRoute);
    }
    if env::var_os("BYTEBITE_CODE_NATIVE_MEASURE_PANES").as_deref() == Some("1".as_ref()) {
        cx.set_global(PaneFrames {
            window: window.window_handle(),
            painted: Vec::new(),
            generated: Vec::new(),
        });
    }
}

/// A transcript draws again on its own, or is shown again as it was. What it
/// painted last counts until then, for as long as its pane is on screen.
fn forget(window: &Window, cx: &mut App, gone: impl Fn(TabId) -> bool) {
    if cx
        .try_global::<PaneFrames>()
        .is_some_and(|p| p.window == window.window_handle())
    {
        let frame = cx.global_mut::<PaneFrames>();
        frame.painted.retain(|paint| !gone(paint.key));
        frame.generated.retain(|(key, ..)| !gone(*key));
    }
}

pub(in crate::desktop) fn start_frame(shown: &[TabId], window: &Window, cx: &mut App) {
    forget(window, cx, |key| !shown.contains(&key));
}

pub(in crate::desktop) fn start_transcript(key: TabId, window: &Window, cx: &mut App) {
    forget(window, cx, |drawn| drawn == key);
}

pub(in crate::desktop) fn status(
    key: TabId,
    session: &str,
    turn: &str,
    status: TurnStatus,
    cx: &App,
) -> Option<gpui::AnyElement> {
    cx.try_global::<PaneFrames>()?;
    Some(witness(key, session, turn, Content::Status(status)))
}

pub(in crate::desktop) fn reply(
    key: TabId,
    session: &str,
    turn: &str,
    text: &str,
    cx: &App,
) -> Option<gpui::AnyElement> {
    cx.try_global::<PaneFrames>()?;
    // This route uses only short, literal, scripted responses.
    if text.is_empty() || text.len() > 512 {
        return None;
    }
    Some(witness(key, session, turn, Content::Reply(text.to_owned())))
}

fn witness(key: TabId, session: &str, turn: &str, content: Content) -> gpui::AnyElement {
    let paint = Paint {
        key,
        session: session.to_owned(),
        turn: turn.to_owned(),
        content,
    };
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| {
            let panes = cx.global_mut::<PaneFrames>();
            let visible = window.content_mask().bounds.intersect(&bounds);
            if panes.window == window.window_handle()
                && window.is_visible()
                && window.is_window_active()
                && visible.size.width > px(0.)
                && visible.size.height > px(0.)
            {
                panes.painted.push(paint);
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
    .into_any_element()
}

pub(super) fn generated_target(id: &str, cx: &App) -> Option<gpui::AnyElement> {
    cx.try_global::<PaneFrames>()?;
    if !id.starts_with("turn-files-") && !id.starts_with("show-changes-") {
        return None;
    }
    // turn-files-<tab>-… or show-changes-<tab>-…
    let key = id.split('-').nth(2)?.parse().ok()?;
    let id = id.to_owned();
    Some(
        canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                let frame = cx.global_mut::<PaneFrames>();
                let point = bounds.center();
                if frame.window == window.window_handle()
                    && window.content_mask().bounds.contains(&point)
                {
                    frame.generated.push((key, id, point));
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .into_any_element(),
    )
}

pub(super) fn generated<'a>(
    d: &Desktop,
    w: &Window,
    cx: &'a App,
) -> Option<Vec<(&'a str, Point<Pixels>)>> {
    let frame = cx.try_global::<PaneFrames>()?;
    if !w.is_visible()
        || !w.is_window_active()
        || frame.window != w.window_handle()
        || d.state(cx).covered()
        || d.state(cx).popover.is_some()
    {
        return None;
    }
    let key = d.state(cx).active;
    let tab = d.tab(key, cx)?;
    let turn = tab.history.as_ref()?.control.latest_turn.as_ref()?;
    let fold = format!("turn-files-{key}-{}-{}", tab.generation, turn.id);
    let prefix = format!("{fold}-");
    let changes = format!("show-changes-{key}-{}", turn.id);
    Some(
        frame
            .generated
            .iter()
            .filter_map(|(_, id, point)| {
                let name = if id == &fold {
                    "show all"
                } else if id == &changes {
                    "changes"
                } else {
                    id.strip_prefix(prefix.as_str())?
                };
                Some((name, *point))
            })
            .collect(),
    )
}

pub(super) fn inspect(d: &Desktop, w: &Window, cx: &App, state: &mut Value) {
    if let Some(search) = d.search.as_ref().filter(|s| s.read(cx).is_find())
        && let Some(tab) = d.tab(d.state(cx).active, cx)
    {
        state["find_position"] = json!(search.read(cx).driver_find_position());
        let list = &tab.list;
        let viewport = list.viewport_bounds();
        // A long answer can contain many matches in the same Turn. Inspect
        // its measured edges independently of the search counter.
        let edge = list
            .bounds_for_item(list.logical_scroll_top().item_ix)
            .and_then(|bounds| {
                let height = viewport.size.height;
                if height <= px(0.) || bounds.size.height <= height * 2. {
                    None
                } else if bounds.top() >= viewport.top() - height * 0.5 {
                    Some("start")
                } else if bounds.bottom() <= viewport.bottom() + height * 0.5 {
                    Some("end")
                } else {
                    Some("middle")
                }
            });
        state["find_edge"] = json!(edge);
    }
    if cx.has_global::<HistoryRoute>()
        && let Some(tab) = d.tab(d.state(cx).active, cx)
    {
        let list = &tab.list;
        let index = list.logical_scroll_top().item_ix;
        let top = tab
            .history
            .as_ref()
            .and_then(|h| h.turns.get(index))
            .filter(|_| {
                list.bounds_for_item(index).is_some_and(|b| {
                    let shown = b.intersect(&list.viewport_bounds());
                    shown.size.height > px(0.) && shown.size.width > px(0.)
                })
            });
        state["history_top_id"] = json!(top.map(|t| &t.id));
        // A virtual list can keep older rows unmeasured indefinitely. Check
        // the bottom edge of the actual latest Turn in the viewport instead
        // of interpreting an unknown total height as a missing tail.
        let at_end = top.and_then(|_| {
            let history = tab.history.as_ref()?;
            let last = history.turns.last()?;
            if last.id != history.control.latest_turn.as_ref()?.id {
                return Some(false);
            }
            let viewport = list.viewport_bounds();
            let tail = history.turns.len() - 1;
            // A freshly prepended page can invalidate the measurements below
            // the viewport. A measured earlier row covering its bottom edge
            // still proves there is more to scroll.
            if !list.is_following_tail()
                && (index..tail)
                    .map_while(|i| list.bounds_for_item(i))
                    .any(|row| row.bottom() >= viewport.bottom())
            {
                return Some(false);
            }
            let bounds = list.bounds_for_item(tail)?;
            Some(
                bounds.bottom() > viewport.top()
                    && bounds.bottom() <= viewport.bottom() + px(1.)
                    && bounds.intersect(&viewport).size.width > px(0.),
            )
        });
        state["history_at_end"] = json!(at_end.or_else(|| list.is_scrolled_to_end()));
        state["history_paging"] = json!(tab.paging.is_some());
    }
    let Some(frame) = cx.try_global::<PaneFrames>() else {
        return;
    };
    let visible = w.is_visible()
        && w.is_window_active()
        && frame.window == w.window_handle()
        && !d.state(cx).covered();
    state["generated_files"] = json!(
        generated(d, w, cx)
            .unwrap_or_default()
            .into_iter()
            .map(|(file, _)| file)
            .collect::<Vec<_>>()
    );
    state["pane_rows"] = Value::Array(
        d.state(cx).visible_tabs(&d.tabs)
            .filter_map(|key| {
                let tab = d.tab(key,cx)?;
                let history = tab.history.as_ref()?;
                let turn = history.control.latest_turn.as_ref()?;
                let items = history.items.get(&turn.id);
                let prompt = items
                    .and_then(|items| items.iter().find(|i| i.kind == ItemKind::UserMessage))
                    .map(|i| i.text.preview.as_str());
                let mut status = false;
                let mut reply = None;
                for paint in &frame.painted {
                    if !visible
                        || paint.key != key
                        || paint.session != turn.session_id
                        || paint.turn != turn.id
                    {
                        continue;
                    }
                    match &paint.content {
                        Content::Status(s) => status |= *s == turn.status,
                        Content::Reply(text) => reply = Some(text.as_str()),
                    }
                }
                Some(json!({
                    "sessionId":turn.session_id, "turnId":turn.id, "active":key == d.state(cx).active,
                    "status":turn.status, "prompt":prompt, "reply":reply.unwrap_or_default(),
                    "lineVisible":status, "replyVisible":reply.is_some()
                }))
            })
            .collect(),
    );
}
