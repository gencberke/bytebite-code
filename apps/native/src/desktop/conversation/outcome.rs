//! Read-only in both the transcript and archive. Delivery controls belong
//! to the current conversation, never to a history disclosure.
use super::*;
use history_page::{Revision, Scope};

pub(super) fn unsaved_message(turn: &TurnOverview, p: Palette) -> Option<Div> {
    (!turn.status.is_active() && turn.compaction.is_none() && turn.has_unfinished_message_content)
        .then(|| caption("Unfinished message content was not saved.", p).text_color(faint(p)))
}

impl Desktop {
    pub(super) fn failure_notice(
        &self,
        key: TabId,
        turn: &TurnOverview,
        shows_limit: bool,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Option<Div> {
        let error = turn.error.as_ref()?;
        let revision = Revision::Error(error.text_ref.clone(), error.byte_length.clone());
        let scope = Scope::new(self, key, turn, revision, cx)?;
        let p = transcript(Palette::current(cx));
        let detail = turn.failure_detail.as_deref().filter(|s| !s.is_empty());
        let mut body = column()
            .w_full()
            .min_w_0()
            .gap(px(6.))
            .text_size(px(p.ui_size));
        if !shows_limit {
            let title = match (turn.compaction.is_some(), turn.status) {
                (true, TurnStatus::Interrupted) => "Compaction interrupted",
                (true, _) => "Compaction failed",
                (false, TurnStatus::Interrupted) => "Turn interrupted",
                (false, _) => "Turn failed",
            };
            body = body
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.danger)
                        .child(title),
                )
                .child(scope.text(self, error, "", false, window, cx));
        }
        if shows_limit || detail.is_some() {
            let id = format!("details-{:?}-{:?}", scope.location(), error.text_ref);
            let state = window.use_keyed_state(id.clone(), cx, |_, _| false);
            let open = *state.read(cx);
            body = body.child(
                action(format!("toggle-{id}"), "Details", p, cx, move |_, _, cx| {
                    state.update(cx, |open, _| *open = !*open);
                    cx.notify();
                })
                .aria_expanded(open)
                .self_start()
                .child(mark(
                    if open {
                        "chevron-down"
                    } else {
                        "chevron-right"
                    },
                    12.,
                    p.muted,
                ))
                .child(caption("Details", p)),
            );
            if open && shows_limit {
                body = body.child(scope.text(self, error, "", false, window, cx));
            }
            if open && let Some(detail) = detail {
                body = body.child(
                    history_page::reader(format!("raw-{id}"), p, window, cx)
                        .max_h(px(160.))
                        .rounded(px(8.))
                        .bg(p.code)
                        .p(px(8.))
                        .text_size(px(p.code_size))
                        .font_family(
                            theme::Fonts::from_settings(&self.model.read(cx).settings)
                                .code
                                .families[0],
                        )
                        .child(detail.to_owned()),
                );
            }
        }
        Some(body)
    }
}
