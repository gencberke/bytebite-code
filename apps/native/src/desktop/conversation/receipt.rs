//! Historical requests are read-only. Keep expanded text with the mounted
//! field revision rather than putting it in the live approval controls.
use super::*;
use bytebite_code_contracts::{HistoryRequest, RequestStatus};

#[derive(Default)]
struct Detail {
    expanded: bool,
    clipped: bool,
    text: Option<String>,
    loading: Option<Task<()>>,
    error: Option<String>,
}

impl Detail {
    fn label(&self, complete: bool) -> Option<&'static str> {
        if self.loading.is_some() {
            None
        } else if self.expanded {
            Some("Show less")
        } else if self.error.is_some() {
            Some("Retry")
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

impl Desktop {
    pub(super) fn history_receipt(
        &self,
        key: TabId,
        request: &HistoryRequest,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let p = transcript(self.palette);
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
            body.child(self.receipt_field(key, request, &request.title, &child, false, window, cx));
        if !request.is_question && request.subject.byte_length != "0" {
            body = body.child(self.receipt_field(
                key,
                request,
                &request.subject,
                "",
                true,
                window,
                cx,
            ));
        }
        if let Some(answer) = &request.selected_option_label {
            body = body.child(self.receipt_field(key, request, answer, "→ ", false, window, cx));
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

    fn receipt_field(
        &self,
        key: TabId,
        request: &HistoryRequest,
        value: &HistoryTextValue,
        prefix: &str,
        code: bool,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let tab = &self.tabs[&key];
        let p = transcript(self.palette);
        let epoch = self.model.snapshot.epoch.clone();
        let generation = tab.generation;
        let session = tab.session.clone().unwrap_or_default();
        let id = format!(
            "receipt-{key}-{generation}-{:?}",
            (
                &epoch,
                &session,
                &request.turn_id,
                &request.id,
                &value.text_ref
            )
        );
        let state = window.use_keyed_state(id.clone(), cx, |_, _| Detail::default());
        let detail = state.read(cx);
        let expanded = detail.expanded;
        let text = detail.text.as_deref().unwrap_or(&value.preview);
        let weak = state.downgrade();
        let owner = cx.weak_entity();
        let content = div()
            .relative()
            .w_full()
            .flex_none()
            .when(code, |el| {
                el.text_color(faint(p)).font_family(
                    theme::Fonts::from_settings(&self.model.settings)
                        .code
                        .families[0],
                )
            })
            .child(format!("{prefix}{text}"))
            .when(code && value.complete && !expanded, |el| {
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
        let mut body = column().w_full().child(
            column()
                .id(id.clone())
                .w_full()
                .when(expanded, |el| {
                    el.max_h(px(256.)).overflow_scroll().tab_index(0)
                })
                .when(code && !expanded, |el| el.max_h(px(48.)).overflow_hidden())
                .child(content),
        );
        if detail.loading.is_some() {
            return body.child(caption("Loading…", p));
        }
        if let Some(error) = &detail.error {
            body = body.child(caption(error.clone(), p).text_color(p.danger));
        }
        let Some(label) = detail.label(value.complete) else {
            return body;
        };
        let field = value.clone();
        body.child(
            button(
                format!("toggle-{id}"),
                label,
                p,
                cx,
                move |this, window, cx| {
                    if state.read(cx).loading.is_some()
                        || this.model.snapshot.epoch != epoch
                        || !this.tabs.get(&key).is_some_and(|t| {
                            t.generation == generation && t.session.as_ref() == Some(&session)
                        })
                    {
                        return;
                    }
                    if expanded || field.complete {
                        state.update(cx, |s, _| {
                            s.expanded = !expanded;
                            s.text = None;
                        });
                        cx.notify();
                        return;
                    }
                    let engine = this.host.engine.clone();
                    let session = session.clone();
                    let epoch = epoch.clone();
                    let value = field.clone();
                    let weak = state.downgrade();
                    let job = cx.spawn_in(window, async move |this, cx| {
                        let result = tokio::task::spawn_blocking(move || {
                            History::expand(&engine, &epoch, &session, &value)
                        })
                        .await
                        .map_err(|e| e.to_string())
                        .and_then(|value| value);
                        let _ = this.update_in(cx, |_, _, cx| {
                            if let Some(state) = weak.upgrade() {
                                state.update(cx, |s, _| {
                                    s.loading = None;
                                    match result {
                                        Ok(value) => {
                                            s.expanded = true;
                                            s.text = Some(value.preview);
                                        }
                                        Err(message) => s.error = Some(message),
                                    }
                                });
                                cx.notify();
                            }
                        });
                    });
                    state.update(cx, |s, _| {
                        s.error = None;
                        s.loading = Some(job);
                    });
                    cx.notify();
                },
            )
            .self_start()
            .aria_expanded(expanded),
        )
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
        detail.error = Some("Unavailable".into());
        assert_eq!(detail.label(false), Some("Retry"));
        detail.error = None;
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
