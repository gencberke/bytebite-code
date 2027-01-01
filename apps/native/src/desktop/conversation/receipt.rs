//! Historical requests are read-only. Keep expanded text with the mounted
//! field revision rather than putting it in the live approval controls.
use super::*;
use bytebite_code_contracts::{
    HistoryQuestionAnswer, HistoryQuestionSelection, HistoryRequest, RequestStatus,
};
use history_page::{Revision, Scope};

#[derive(Default)]
struct Detail {
    expanded: bool,
    clipped: bool,
}

impl Detail {
    fn label(&self, complete: bool) -> Option<&'static str> {
        if self.expanded {
            Some("Show less")
        } else if self.clipped || !complete {
            Some("Show full details")
        } else {
            None
        }
    }
}

fn outcome(status: RequestStatus, question: bool, submitted: bool) -> &'static str {
    match status {
        RequestStatus::Resolved => "Resolved",
        RequestStatus::Cancelled => "Cancelled",
        RequestStatus::Expired if question && submitted => "Answer sent · Delivery unconfirmed",
        RequestStatus::Expired => "No longer answerable",
        RequestStatus::Pending => "Pending",
    }
}

fn shows_answers(request: &HistoryRequest) -> bool {
    request.is_question
        && request.status != RequestStatus::Pending
        && (request.status == RequestStatus::Resolved || request.has_answers)
}

/// Whether the history holds all requests of a Turn, few enough to draw.
fn resident(h: &History, turn: &TurnOverview, requests: &[HistoryRequest]) -> bool {
    requests.len() <= 100
        && requests.len() >= h.request_count(turn)
        && (requests.iter().enumerate()).all(|(i, r)| r.position as usize == i)
}

impl Conversation {
    /// The questions of a Turn that were answered, for the places where they
    /// were asked. Requests that are read by page stay together after the work.
    pub(super) fn placed_questions<'a>(
        &self,
        h: &History,
        turn: &TurnOverview,
        requests: &'a [HistoryRequest],
    ) -> Vec<&'a HistoryRequest> {
        if !resident(h, turn, requests) {
            return Vec::new();
        }
        let asked = requests.iter().filter(|r| r.turn_id == turn.id);
        asked
            .filter(|r| r.is_question && r.status != RequestStatus::Pending)
            .collect()
    }

    /// The receipts that belong at one place. `all` counts those of the Turn.
    pub(super) fn receipts_at(
        &self,
        turn: &TurnOverview,
        questions: &[&HistoryRequest],
        all: usize,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Option<Div> {
        let sequence = self.history.as_ref()?.request_sequence(&turn.id)?;
        let scope = Scope::new(self, turn, Revision::Requests(sequence))?;
        Some(self.receipt_rows(&scope, questions, all, window, cx))
    }

    /// The receipts after the work, without the questions that have a place
    /// of their own in it.
    pub(super) fn work_receipts(
        &self,
        turn: &TurnOverview,
        requests: &[HistoryRequest],
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Option<Div> {
        let history = self.history.as_ref()?;
        if !resident(history, turn, requests) {
            return Some(self.history_receipts(turn, requests, window, cx));
        }
        let told = |r: &&HistoryRequest| !r.is_question && r.status != RequestStatus::Pending;
        let rows: Vec<_> = requests.iter().filter(told).collect();
        (!rows.is_empty()).then(|| self.receipts_at(turn, &rows, 0, window, cx))?
    }

    pub(super) fn history_receipts(
        &self,
        turn: &TurnOverview,
        requests: &[HistoryRequest],
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Div {
        let Some(history) = &self.history else {
            return div();
        };
        let Some(sequence) = history.request_sequence(&turn.id) else {
            return div();
        };
        let Some(scope) = Scope::new(self, turn, Revision::Requests(sequence)) else {
            return div();
        };
        let rows = |rows: &[HistoryRequest], w: &mut Window, cx: &mut ViewCx| {
            let rows: Vec<_> = rows.iter().collect();
            let questions = rows.iter().filter(|r| shows_answers(r)).count();
            self.receipt_rows(&scope, &rows, questions, w, cx)
        };
        // Live updates can insert sparse rows beyond the opening page. Only
        // page an incomplete collection when its Turn's work is mounted.
        if resident(history, turn, requests) {
            return rows(requests, window, cx);
        }
        scope.collection(
            self,
            &turn.id,
            "requests",
            window,
            cx,
            |engine, session, parent, target| engine.read_turn_requests(session, parent, target),
            rows,
        )
    }

    fn receipt_rows(
        &self,
        scope: &Scope,
        requests: &[&HistoryRequest],
        questions: usize,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Div {
        let mut body = column().w_full().gap(px(4.));
        let selected = (questions > 3).then(|| {
            window.use_keyed_state(format!("answers-{:?}", scope.location()), cx, |_, _| {
                None::<String>
            })
        });
        for request in requests
            .iter()
            .filter(|r| r.turn_id == scope.turn && r.status != RequestStatus::Pending)
        {
            body = body.child(self.history_receipt(scope, request, selected.as_ref(), window, cx));
        }
        body
    }

    fn history_receipt(
        &self,
        scope: &Scope,
        request: &HistoryRequest,
        selected: Option<&Entity<Option<String>>>,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Div {
        let p = transcript(Palette::current(cx));
        let mut body = column()
            .w_full()
            .border_l_1()
            .border_color(p.border)
            .pl_3()
            .gap(px(2.))
            .line_height(px(16.))
            .text_size(px(p.ui_size - 2.));
        let child = request
            .child_title
            .as_ref()
            .map(|title| format!("{title}: "))
            .unwrap_or_default();
        body =
            body.child(self.receipt_field(scope, &request.title, Some(&child), false, window, cx));
        if !request.is_question && request.subject.byte_length != "0" {
            body =
                body.child(self.receipt_field(scope, &request.subject, Some(""), true, window, cx));
        }
        if let Some(answer) = &request.selected_option_label {
            body = body.child(self.receipt_field(scope, answer, Some("→ "), false, window, cx));
        }
        if shows_answers(request) {
            body = body.child(self.receipt_children(
                scope,
                selected,
                &request.id,
                "answers",
                window,
                cx,
                |w, cx| {
                    scope.collection(
                        self,
                        &request.id,
                        "questions",
                        w,
                        cx,
                        |engine, session, parent, target| {
                            engine.read_request_questions(session, parent, target)
                        },
                        |rows, w, cx| {
                            let mut answers = column().w_full().gap(px(4.));
                            let choices = rows
                                .iter()
                                .filter(|a| !a.skipped && a.selection_count > 0)
                                .count();
                            let selected = (choices > 3).then(|| {
                                w.use_keyed_state(
                                    format!("selections-{:?}-{}", scope.location(), request.id),
                                    cx,
                                    |_, _| None::<String>,
                                )
                            });
                            for answer in rows {
                                answers = answers.child(self.receipt_answer(
                                    scope,
                                    request,
                                    answer,
                                    selected.as_ref(),
                                    w,
                                    cx,
                                ));
                                if answer.header.is_some() && !answer.prompt.complete {
                                    answers = answers.child(self.receipt_field(
                                        scope,
                                        &answer.prompt,
                                        None,
                                        false,
                                        w,
                                        cx,
                                    ));
                                }
                            }
                            answers
                        },
                    )
                },
            ));
        }
        if request.uncertain
            && !(request.is_question
                && request.status == RequestStatus::Expired
                && request.response_submitted)
        {
            body = body.child(caption("The answer may not have reached the provider.", p));
        }
        body.child(caption(
            outcome(
                request.status,
                request.is_question,
                request.response_submitted,
            ),
            p,
        ))
    }

    fn receipt_answer(
        &self,
        scope: &Scope,
        request: &HistoryRequest,
        answer: &HistoryQuestionAnswer,
        selected: Option<&Entity<Option<String>>>,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Div {
        let label = answer.header.as_ref().unwrap_or(&answer.prompt);
        let line = |rows: &[HistoryQuestionSelection], w: &mut Window, cx: &mut ViewCx| {
            let mut body = column().w_full();
            let mut words = if label.complete {
                format!("→ {}: ", label.preview)
            } else {
                body = body.child(self.receipt_field(scope, label, Some("→ "), false, w, cx));
                ": ".to_owned()
            };
            if answer.skipped {
                return body.child(format!("{words}Skipped"));
            }
            let text = answer.free_text.as_ref().filter(|v| v.byte_length != "0");
            let values = rows.iter().map(|selection| &selection.label).chain(text);
            for (i, value) in values.enumerate() {
                if i > 0 {
                    words.push_str(", ");
                }
                if value.complete {
                    words.push_str(&value.preview);
                } else {
                    body = body.child(self.receipt_field(scope, value, Some(&words), false, w, cx));
                    words.clear();
                }
            }
            body.when(!words.is_empty(), |body| {
                #[cfg(feature = "driver")]
                let body = body.when(acceptance::measuring_receipt(cx), |body| {
                    body.relative()
                        .child(acceptance::painted_text(scope.key, None, &words))
                });
                body.child(words)
            })
        };
        if answer.skipped || answer.selection_count == 0 {
            return line(&[], window, cx);
        }
        let request_id = request.id.clone();
        let hidden = selected.is_some_and(|s| s.read(cx).as_deref() != Some(answer.id.as_str()));
        let choices = self.receipt_children(
            scope,
            selected,
            &answer.id,
            "selections",
            window,
            cx,
            |w, cx| {
                scope.collection(
                    self,
                    &answer.id,
                    "selections",
                    w,
                    cx,
                    move |engine, session, parent, target| {
                        engine.read_question_selections(session, &request_id, parent, target)
                    },
                    line,
                )
            },
        );
        if hidden {
            column()
                .w_full()
                .child(self.receipt_field(scope, label, Some("→ "), false, window, cx))
                .child(choices)
        } else {
            choices
        }
    }

    // Bound nested collection reads even when a page has 100 questions per request.
    #[allow(clippy::too_many_arguments)]
    fn receipt_children(
        &self,
        scope: &Scope,
        selected: Option<&Entity<Option<String>>>,
        child: &str,
        name: &str,
        window: &mut Window,
        cx: &mut ViewCx,
        render: impl FnOnce(&mut Window, &mut ViewCx) -> Div,
    ) -> Div {
        let Some(selected) = selected.cloned() else {
            return render(window, cx);
        };
        if selected.read(cx).as_deref() == Some(child) {
            return render(window, cx);
        }
        let child = child.to_owned();
        row().child(button(
            format!("show-{:?}-{name}-{child}", scope.location()),
            format!("Show {name}"),
            transcript(Palette::current(cx)),
            cx,
            move |_, _, cx| {
                selected.update(cx, |s, _| *s = Some(child.clone()));
                cx.notify();
            },
        ))
    }

    fn receipt_field(
        &self,
        scope: &Scope,
        value: &HistoryTextValue,
        prefix: Option<&str>,
        code: bool,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Div {
        let p = transcript(Palette::current(cx));
        let id = format!(
            "receipt-{:?}-{:?}-{}",
            scope.location(),
            value.text_ref,
            value.byte_length
        );
        let state = window.use_keyed_state(id.clone(), cx, |_, _| Detail::default());
        let detail = state.read(cx);
        let expanded = detail.expanded;
        let label = detail.label(value.complete);
        let mut body = if expanded {
            scope.text(self, value, prefix.unwrap_or_default(), code, window, cx)
        } else if let Some(prefix) = prefix {
            let text = format!("{prefix}{}", value.preview);
            #[cfg(feature = "driver")]
            let probe = acceptance::measuring_receipt(cx)
                .then(|| acceptance::painted_text(scope.key, None, &text));
            let weak = state.downgrade();
            let owner = cx.weak_entity();
            let content = div()
                .relative()
                .w_full()
                .flex_none()
                .when(code, |el| {
                    el.text_color(faint(p))
                        .font_family(crate::scene::mono_font_family(cx))
                })
                .child(text)
                .when(code && value.complete, |el| {
                    el.child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, window, cx| {
                                let overflow = bounds.size.height > px(49.);
                                if weak
                                    .upgrade()
                                    .is_some_and(|state| state.read(cx).clipped != overflow)
                                {
                                    window.defer(cx, move |_, cx| {
                                        if let Some(state) = weak.upgrade() {
                                            state.update(cx, |s, _| s.clipped = overflow);
                                            let _ = owner.update(cx, |_, cx| cx.notify());
                                        }
                                    });
                                }
                            },
                        )
                        .absolute()
                        .inset_0(),
                    )
                });
            #[cfg(feature = "driver")]
            let content = content.children(probe);
            column().w_full().child(
                column()
                    .id(id.clone())
                    .w_full()
                    .when(code, |el| el.max_h(px(48.)).overflow_hidden())
                    .child(content),
            )
        } else {
            column().w_full()
        };
        if let Some(label) = label {
            let toggle = button(format!("toggle-{id}"), label, p, cx, move |_, _, cx| {
                state.update(cx, |s, _| s.expanded = !expanded);
                cx.notify();
            })
            .self_start()
            .aria_expanded(expanded);
            #[cfg(feature = "driver")]
            let toggle = toggle.when(!expanded && !value.complete, |toggle| {
                toggle.relative().child(acceptance::control_target(
                    scope.key,
                    acceptance::Control::Output(acceptance::OutputControl::Receipt),
                ))
            });
            body = body.child(toggle);
        }
        body
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn short_receipts_need_no_toggle_but_clipped_and_paged_ones_remain_accessible() {
        let mut detail = Detail::default();
        assert_eq!(detail.label(true), None);
        assert_eq!(detail.label(false), Some("Show full details"));
        detail.clipped = true;
        assert_eq!(detail.label(true), Some("Show full details"));
        detail.expanded = true;
        assert_eq!(detail.label(false), Some("Show less"));
    }

    #[::core::prelude::v1::test]
    fn only_a_submitted_question_is_reported_as_sent_after_expiry() {
        assert_eq!(
            outcome(RequestStatus::Expired, true, true),
            "Answer sent · Delivery unconfirmed"
        );
        assert_eq!(
            outcome(RequestStatus::Expired, false, true),
            "No longer answerable"
        );
        assert_eq!(
            outcome(RequestStatus::Expired, true, false),
            "No longer answerable"
        );
    }
}
