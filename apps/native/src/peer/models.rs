//! Existing-session changes require an explicit review and a single SetModel.
//! The pending choice is local to this editor and never enters a message draft.
use super::*;
use bytebite_code_contracts::{ModelSelection, RemoteModelCatalog};

#[derive(Clone, PartialEq)]
pub(super) struct Review {
    pub revision: String,
    pub selection: ModelSelection,
}

fn effective<'a>(
    next: Option<&'a ModelSelection>,
    latest: &'a ModelSelection,
) -> &'a ModelSelection {
    next.unwrap_or(latest)
}

pub(super) trait NextSelection {
    fn next_selection(&self) -> &ModelSelection;
}

impl NextSelection for SessionView {
    fn next_selection(&self) -> &ModelSelection {
        let summary = &self.control.summary;
        effective(
            summary.next_model_selection.as_ref(),
            &summary.latest_model_selection,
        )
    }
}

impl PeerView {
    pub(super) fn model_options(
        &self,
        mut list: Stateful<Div>,
        cat: &RemoteModelCatalog,
        selected: &ModelSelection,
        option: impl Fn(String, String, ModelSelection, bool) -> Button,
    ) -> Stateful<Div> {
        if let Some(m) = cat.models.iter().find(|m| m.id == selected.model)
            && !m.efforts.is_empty()
        {
            let mut efforts = div()
                .flex()
                .flex_wrap()
                .gap_1()
                .items_center()
                .child(self.note("Effort"));
            for (i, e) in std::iter::once(None)
                .chain(m.efforts.iter().cloned().map(Some))
                .enumerate()
            {
                let value = ModelSelection {
                    effort: e.clone(),
                    ..selected.clone()
                };
                efforts = efforts.child(option(
                    format!("effort-{i}"),
                    e.clone().unwrap_or_else(|| "Default".into()),
                    value,
                    e == selected.effort,
                ));
            }
            list = list.child(efforts);
        }
        list = list.child(self.note(if cat.truncated {
            "Models · Partial host catalog"
        } else {
            "Models"
        }));
        for (i, m) in cat.models.iter().enumerate() {
            let active = m.id == selected.model;
            let selection = ModelSelection {
                provider: cat.provider.clone(),
                model: m.id.clone(),
                effort: if active {
                    selected.effort.clone()
                } else {
                    None
                },
                modes: vec![],
            };
            let label = if m.label.is_empty() {
                m.id.clone()
            } else {
                m.label.clone()
            };
            list = list.child(option(format!("model-{i}"), label, selection, active));
        }
        list
    }

    pub(super) fn session_models(
        &self,
        mut panel: Div,
        view: &SessionView,
        c: &actions::Composer,
        cx: &Context<Self>,
    ) -> Div {
        if !self.peer.configure_models() || c.key.starting || c.draft.pending.is_some() {
            return panel;
        }
        let disabled = !self.can_act() || c.picking.is_some();
        let editable = view.catalogs.source().filter(|cat| {
            cat.editable
                && !cat.models.is_empty()
                && cat.revision == view.revision
                && cat.selection == *view.next_selection()
        });
        let key = c.key.clone();
        let revision = view.revision.clone();
        let Some(review) = &c.model_review else {
            if editable.is_none() {
                return panel.child(self.note(
                    "Model options unavailable. Refresh or check the provider on the host.",
                ));
            }
            return panel.child(
                Button::new("configure-model")
                    .small()
                    .ghost()
                    .label("Change model and effort")
                    .disabled(disabled)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.can_act()
                            || !this.peer.configure_models()
                            || this.draft_key().as_ref() != Some(&key)
                        {
                            return;
                        }
                        let Some(view) = this.session.as_ref().filter(|v| v.revision == revision)
                        else {
                            return;
                        };
                        if let Some(c) = this.composer.as_mut().filter(|c| {
                            c.key == key && c.draft.pending.is_none() && c.picking.is_none()
                        }) {
                            c.model_review = Some(Review {
                                revision: revision.clone(),
                                selection: view.next_selection().clone(),
                            });
                            cx.notify();
                        }
                    })),
            );
        };
        let cancel_key = key.clone();
        let cancel = Button::new("cancel-model")
            .small()
            .ghost()
            .label("Cancel")
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(c) = this.composer.as_mut().filter(|c| c.key == cancel_key) {
                    c.model_review = None;
                    cx.notify();
                }
            }));
        let Some(cat) = editable.filter(|_| review.revision == view.revision) else {
            return panel
                .child(
                    self.note("Session settings changed. Cancel and review the current options."),
                )
                .child(cancel);
        };
        let list = div()
            .id("session-model-list")
            .max_h(px(150.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1();
        let list = self.model_options(list, cat, &review.selection, |id, title, value, active| {
            let key = key.clone();
            let rev = revision.clone();
            Button::new(format!("current-{id}"))
                .small()
                .ghost()
                .label(title)
                .selected(active)
                .disabled(disabled)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.can_act()
                        || this.draft_key().as_ref() != Some(&key)
                        || this.session.as_ref().is_none_or(|v| v.revision != rev)
                    {
                        return;
                    }
                    if let Some(review) = this
                        .composer
                        .as_mut()
                        .filter(|c| c.key == key && c.draft.pending.is_none())
                        .and_then(|c| c.model_review.as_mut())
                        .filter(|r| r.revision == rev)
                    {
                        review.selection = value.clone();
                        cx.notify();
                    }
                }))
        });
        let proposed = review_label(&review.selection);
        let review = review.clone();
        let allowed = view
            .catalogs
            .allows_change(&key.session, &revision, &review.selection);
        let apply = Button::new("apply-model")
            .small()
            .primary()
            .label("Apply to next turn")
            .disabled(disabled || !allowed)
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.draft_key().as_ref() != Some(&key)
                    || !this
                        .composer
                        .as_ref()
                        .is_some_and(|c| c.key == key && c.model_review.as_ref() == Some(&review))
                {
                    return;
                }
                this.submit(
                    Call::SetModel {
                        session_id: key.session.clone(),
                        revision: revision.clone(),
                        intent_id: String::new(),
                        selection: review.selection.clone(),
                    },
                    None,
                    &revision,
                    cx,
                );
            }));
        panel = panel
            .child(list)
            .child(self.note(format!("Proposed · {} · {}", proposed, self.label)));
        panel.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(cancel)
                .child(apply),
        )
    }
}

pub(super) fn review_label(selection: &ModelSelection) -> String {
    format!(
        "{} · {} · {}",
        selection.provider,
        selection.model,
        selection.effort.as_deref().unwrap_or("Default effort")
    )
}

#[cfg(test)]
mod tests {
    use super::{ModelSelection, effective, review_label};
    #[test]
    fn missing_catalog_keeps_the_host_effort_and_prefers_next_over_latest() {
        let latest = ModelSelection {
            provider: "host".into(),
            model: "last".into(),
            effort: Some("high".into()),
            modes: vec![],
        };
        let next = ModelSelection {
            model: "next".into(),
            effort: Some("medium".into()),
            ..latest.clone()
        };
        assert_eq!(review_label(effective(None, &latest)), "host · last · high");
        assert_eq!(
            review_label(effective(Some(&next), &latest)),
            "host · next · medium"
        );
    }
}
