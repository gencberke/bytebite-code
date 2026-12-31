//! One lease per expanded task. Only the painted part of a virtual Turn
//! watches output. Revision events update the target, never the polling rate.
use super::*;
use crate::history::{display, tools};
use bytebite_code_contracts::{BackgroundTaskEnd, BackgroundTaskOutput};
use bytebite_code_native_client::workspace_access::LocalWorkspace;
use tokio::sync::Semaphore;

// A blocking read can finish after its disclosure disappears. Hold the permit
// on that thread so scrolling through many open rows cannot queue disk work.
static READS: Semaphore = Semaphore::const_new(1);

struct Tail {
    output: BackgroundTaskOutput,
    shown: String,
    dropped: u32,
}

impl Tail {
    fn new(output: BackgroundTaskOutput, command: bool) -> Self {
        let dropped = output.dropped_bytes.parse().unwrap_or(u32::MAX);
        let shown = tools::output_prefix(dropped) + &display::terminal(&output.tail, command);
        Self {
            output,
            shown,
            dropped,
        }
    }
}

struct Watch {
    revision: String,
    tail: Option<Arc<Tail>>,
    error: Option<String>,
    job: Option<Task<()>>,
    last_read: Option<Instant>,
    _visibility: Subscription,
}

impl Watch {
    fn new(revision: String, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let visibility = cx.observe_window_visibility(w, |watch, state, _, cx| {
            if state != WindowVisibility::Visible {
                watch.job = None;
            }
            cx.notify();
        });
        Self {
            revision,
            tail: None,
            error: None,
            job: None,
            last_read: None,
            _visibility: visibility,
        }
    }

    fn start(&mut self, source: Source, w: &mut Window, cx: &mut Context<Self>) {
        if self.job.is_some() || self.error.is_some() || w.visibility() != WindowVisibility::Visible
        {
            return;
        }
        let delay = self
            .last_read
            .map(|last| Duration::from_secs(1).saturating_sub(last.elapsed()));
        let mut seen = self.tail.as_ref().map(|t| t.output.revision.clone());
        self.job = Some(cx.spawn_in(w, async move |this, cx| {
            if let Some(wait) = delay {
                cx.background_executor().timer(wait).await;
            }
            loop {
                let Ok(permit) = READS.acquire().await else {
                    return;
                };
                let Source {
                    engine,
                    session,
                    task,
                    command,
                    ..
                } = source.clone();
                let previous = seen.take();
                let result = tokio::task::spawn_blocking(move || {
                    let _permit = permit;
                    let output = engine
                        .read_background_task_output(&session, &task)
                        .map_err(|e| e.message)?;
                    Ok::<_, String>(
                        (previous.as_ref() != Some(&output.revision))
                            .then(|| Arc::new(Tail::new(output, command))),
                    )
                })
                .await
                .map_err(|e| e.to_string())
                .and_then(|value| value);
                let poll = this.update_in(cx, |watch, w, cx| {
                    if w.visibility() != WindowVisibility::Visible {
                        return false;
                    }
                    watch.last_read = Some(Instant::now());
                    match result {
                        Err(error) => watch.error = Some(error),
                        // Reads of one watch are sequential, so a live read is
                        // never older than the tail shown. The header that
                        // names its revision may still be on the way.
                        Ok(Some(tail)) if source.poll || tail.output.revision == watch.revision => {
                            if watch
                                .tail
                                .as_ref()
                                .is_none_or(|t| t.output.revision != tail.output.revision)
                            {
                                watch.tail = Some(tail);
                                cx.notify();
                            }
                        }
                        Ok(_) if !source.poll => {
                            watch.error =
                                Some("Output changed. Retry to read the current revision.".into());
                        }
                        _ => {}
                    }
                    if watch.error.is_some() || !source.poll {
                        watch.job = None;
                        cx.notify();
                        return false;
                    }
                    seen = watch.tail.as_ref().map(|t| t.output.revision.clone());
                    true
                });
                if !matches!(poll, Ok(true)) {
                    break;
                }
                cx.background_executor().timer(Duration::from_secs(1)).await;
            }
        }));
    }
}

#[derive(Clone)]
struct Source {
    engine: LocalWorkspace,
    session: String,
    task: String,
    command: bool,
    poll: bool,
}

pub(super) fn details(
    d: &Conversation,
    key: TabId,
    session: &str,
    task: &BackgroundTask,
    window: &mut Window,
    cx: &mut ViewCx,
) -> Div {
    let p = transcript(Palette::current(cx));
    let Some(tab) = Some(d).filter(|t| t.session.as_deref() == Some(session)) else {
        return div();
    };
    let epoch = &d.services.model.read(cx).snapshot.epoch;
    if !d.visible_conversation(cx)
        || task.id.is_empty()
        || !tab
            .history
            .as_ref()
            .is_some_and(|h| h.control.epoch == *epoch && h.control.session_id == session)
    {
        return div();
    }
    let poll = d.services.submissions.read(cx).online
        && !d.closing(cx)
        && !tab.loading.behind
        && matches!(task.state, Status::Running)
        && task.output_while_running;
    let generation = tab.generation;
    let scope = (
        key,
        generation,
        epoch,
        session,
        &task.id,
        task.started_at_ms,
        &task.turn_id,
        &task.item_id,
        task.kind,
        &task.state,
        poll,
        (!task.state.is_live()).then_some(&task.output_revision),
    );
    let id = format!("task-output-{scope:?}");
    let expected = task.output_revision.clone();
    let epoch = epoch.clone();
    let state = window.use_keyed_state(id.clone(), cx, move |w, cx| Watch::new(expected, w, cx));
    if state.read(cx).revision != task.output_revision {
        state.update(cx, |watch, _| {
            watch.revision.clone_from(&task.output_revision)
        });
    }
    let command = task.kind == BackgroundTaskKind::Command;
    let source = Source {
        engine: d.workspace.clone(),
        session: session.into(),
        task: task.id.clone(),
        command,
        poll,
    };
    let weak = state.downgrade();
    let paint = canvas(
        |_, _, _| (),
        move |bounds, _, w, cx| {
            let visible = w.visibility() == WindowVisibility::Visible
                && !bounds.intersect(&w.content_mask().bounds).is_empty();
            let Some(state) = weak.upgrade() else { return };
            let watch = state.read(cx);
            let wanted = visible
                && watch.error.is_none()
                && (poll
                    || watch
                        .tail
                        .as_ref()
                        .is_none_or(|v| v.output.revision != watch.revision));
            if wanted == watch.job.is_some() {
                return;
            }
            w.defer(cx, move |w, cx| {
                let _ = weak.update(cx, |watch, cx| {
                    if wanted {
                        watch.start(source, w, cx);
                    } else {
                        watch.job = None;
                    }
                });
            });
        },
    )
    .absolute()
    .inset_0()
    .size_full();
    let mut well = column()
        .relative()
        .w_full()
        .rounded(px(8.))
        .bg(p.code)
        .gap(px(4.))
        .p(px(8.))
        .child(paint);
    if command && task.short_label.is_some() {
        well = well.child(d.tool_text(
            format!("command-{id}"),
            &task.label,
            p.foreground,
            window,
            cx,
        ));
    }
    if let Some(error) = state.read(cx).error.clone() {
        let retry = state.downgrade();
        well = well.child(
            row()
                .gap(px(6.))
                .child(caption(format!("Could not read output. {error}"), p).flex_1())
                .child(button(
                    format!("retry-{id}"),
                    "Retry",
                    p,
                    cx,
                    move |_, _, cx| {
                        let _ = retry.update(cx, |watch, cx| {
                            watch.error = None;
                            watch.job = None;
                            watch.last_read = None;
                            cx.notify();
                        });
                    },
                )),
        );
    }
    let Some(tail) = state.read(cx).tail.clone() else {
        return well.when(state.read(cx).error.is_none(), |el| {
            el.child(caption("Loading output…", p))
        });
    };
    if tail.output.tail.is_empty() && tail.dropped == 0 {
        let message = if !task.state.is_live() {
            "No output reported."
        } else if task.output_while_running {
            "No output yet."
        } else if command {
            "Output appears when this command finishes."
        } else {
            "Output appears when this task finishes."
        };
        let label = caption(message, p);
        #[cfg(feature = "driver")]
        let label = label.when(acceptance::measuring_output(cx), |el| {
            el.relative()
                .child(acceptance::output_body(key, 0, 1, message))
        });
        return well.child(label);
    }
    let failed = matches!(task.state, Status::Ended { reason: BackgroundTaskEnd::Exited, exit_code: Some(code), .. } if code != 0);
    let color = if failed { p.danger } else { p.muted };
    let copy = state.downgrade();
    let session = session.to_owned();
    let revision = tail.output.revision.clone();
    well.child(
        icon(
            format!("copy-{id}"),
            "Copy output",
            "copy",
            p,
            cx,
            move |s, w, cx| {
                if !w.is_window_active()
                    || !w.is_visible()
                    || !s.can_copy_conversation(cx)
                    || s.services.model.read(cx).snapshot.epoch != epoch
                    || !(s.generation == generation
                        && s.session.as_ref() == Some(&session)
                        && s.opening.is_none())
                {
                    return;
                }
                let Some(mounted) = copy.upgrade() else {
                    return;
                };
                let Some(value) = mounted
                    .read(cx)
                    .tail
                    .as_ref()
                    .filter(|v| v.output.revision == revision)
                else {
                    return;
                };
                let literal = tools::output_prefix(value.dropped) + &value.output.tail;
                let intent = crate::clipboard::CopyIntent::begin(cx);
                if let Err(error) = intent.write(literal, cx) {
                    s.services.notices.first(error, cx);
                    cx.notify();
                }
            },
        )
        .size(px(22.))
        .self_end(),
    )
    .child(d.tool_text(id, &tail.shown, color, window, cx))
}
