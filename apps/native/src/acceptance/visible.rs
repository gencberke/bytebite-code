//! Opt-in checks for a real viewport. An item in the history model is not
//! evidence that either pane painted it.
use super::*;
use bytebite_code_contracts::TurnStatus;

struct PaneFrames {
    window: gpui::AnyWindowHandle,
    painted: Vec<Paint>,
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
        });
    }
}

pub(in crate::desktop) fn start_frame(window: &Window, cx: &mut App) {
    if cx
        .try_global::<PaneFrames>()
        .is_some_and(|p| p.window == window.window_handle())
    {
        cx.global_mut::<PaneFrames>().painted.clear();
    }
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

pub(super) fn inspect(d: &Desktop, w: &Window, cx: &App, state: &mut Value) {
    if let Some(search) = d.search.as_ref().filter(|s| s.read(cx).is_find())
        && let Some(tab) = d.tabs.get(&d.active)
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
        && let Some(tab) = d.tabs.get(&d.active)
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
        state["history_paging"] = json!(tab.paging);
    }
    let Some(frame) = cx.try_global::<PaneFrames>() else {
        return;
    };
    let visible =
        w.is_visible() && w.is_window_active() && frame.window == w.window_handle() && !d.covered();
    state["pane_rows"] = Value::Array(
        d.visible_tabs()
            .filter_map(|key| {
                let tab = d.tabs.get(&key)?;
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
                    "sessionId":turn.session_id, "turnId":turn.id, "active":key == d.active,
                    "status":turn.status, "prompt":prompt, "reply":reply.unwrap_or_default(),
                    "lineVisible":status, "replyVisible":reply.is_some()
                }))
            })
            .collect(),
    );
}
