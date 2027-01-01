//! Every provider's models in one list, under their providers. A provider can
//! report thousands, so only the rows in sight are laid out.
use super::providers::framed_mark;
use super::*;
use gpui_component::input::{Enter, Escape, Input, MoveDown, MoveUp};

const ROW: f32 = 28.;
const HEADING: f32 = 26.;
/// Between two providers, and above the first and below the last row.
const GAP: f32 = 4.;
const HEIGHT: f32 = 232.;
/// Room for the rows just out of sight.
pub(super) const OVERDRAW: Pixels = px(112.);

#[derive(Clone, PartialEq, Debug)]
pub(super) enum Row {
    Provider(SharedString),
    /// Why the provider has no models to choose.
    Unavailable(SharedString, String),
    Model(Target),
    ManageProviders,
}

impl Row {
    fn takes_cursor(&self) -> bool {
        matches!(self, Self::Model(_) | Self::ManageProviders)
    }
}

fn matches_model(model: &ModelInfo, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let name = format!("{} {}", model.label, model.id).to_lowercase();
    query.split_whitespace().all(|word| name.contains(word))
}

/// The rows for the providers, which come in their order.
fn rows<'a>(
    checks: impl Iterator<Item = (&'a ProviderCheck, HiddenModels)>,
    query: &str,
    manage: bool,
) -> Vec<Row> {
    let mut rows = vec![];
    // Without a provider, or with one that needs attention, Settings is next.
    let mut checks = checks.peekable();
    let mut settings = checks.peek().is_none();
    for (check, hidden) in checks {
        let instance = SharedString::from(check.provider_instance.clone());
        if let Some(reason) = unavailable(check) {
            settings = true;
            if query.is_empty() {
                rows.push(Row::Provider(instance.clone()));
                rows.push(Row::Unavailable(instance, reason.to_owned()));
            }
            continue;
        }
        let mut models = check
            .availability
            .iter()
            .flat_map(|a| &a.models)
            .filter(|model| !hidden.hides(model) && matches_model(model, query))
            .peekable();
        if models.peek().is_some() {
            rows.push(Row::Provider(instance.clone()));
        }
        rows.extend(models.map(|model| {
            Row::Model(Target {
                instance: instance.clone(),
                model: model.id.clone().into(),
            })
        }));
    }
    if manage && settings && query.is_empty() {
        rows.push(Row::ManageProviders);
    }
    rows
}

/// What decides the rows. Every change of the engine has a sequence of its own.
#[derive(Clone, PartialEq)]
pub(super) struct Source {
    epoch: String,
    sequence: u32,
    settings: u32,
    session: Option<String>,
    filters: Vec<SharedString>,
    query: String,
}

/// The next row that takes the cursor, around the ends.
fn navigate(rows: &[Row], current: usize, previous: bool) -> usize {
    let count = rows.len();
    (1..=count)
        .map(|step| {
            if previous {
                (current + count - step) % count
            } else {
                (current + step) % count
            }
        })
        .find(|&at| rows[at].takes_cursor())
        .unwrap_or(0)
}

/// Where a list opens that is to show one of its rows: from its provider's
/// heading where that fits, otherwise a few whole rows above it.
fn opening(rows: &[Row], chosen: usize) -> usize {
    let height = |rows: &[Row]| -> f32 {
        rows.iter()
            .map(|row| match row {
                Row::Provider(_) => GAP + HEADING,
                _ => ROW,
            })
            .sum()
    };
    if height(&rows[..=chosen]) <= HEIGHT {
        return 0;
    }
    let heading = rows[..chosen]
        .iter()
        .rposition(|row| matches!(row, Row::Provider(_)))
        .unwrap_or(0);
    if height(&rows[heading..=chosen]) <= HEIGHT {
        heading
    } else {
        chosen.saturating_sub(3)
    }
}

impl Picker {
    /// Brings the rows up to the present providers, filters and search.
    pub(super) fn sync_rows(&mut self, cx: &App) {
        let query = self.search.read(cx).value().trim().to_lowercase();
        let filters = self.filters(cx);
        let locked = self.locked(cx);
        let model = self.services.model.read(cx);
        let source = Source {
            epoch: model.snapshot.epoch.clone(),
            sequence: model.snapshot.sequence,
            settings: model.settings.sequence,
            session: self.conversation.read(cx).session.clone(),
            filters: filters.clone(),
            query: query.clone(),
        };
        // The pointer and the arrow keys draw the list again too.
        if self.made_from.as_ref() == Some(&source) {
            return;
        }
        self.made_from = Some(source);
        let checks = self.instances(cx).into_iter().filter(|check| {
            filters.is_empty()
                || filters
                    .iter()
                    .any(|id| id.as_ref() == check.provider_instance)
        });
        let settings = &self.services.model.read(cx).settings.settings;
        let checks = checks.map(|check| {
            let key = hidden_models_setting_key(&check.provider_instance);
            let setting = settings.iter().find(|setting| setting.key == key);
            (check, HiddenModels::read(setting))
        });
        let rows = rows(checks, &query, !locked);
        if rows == self.rows {
            self.restart = false;
            return;
        }
        let kept = self.rows.get(self.cursor).cloned();
        self.rows = rows;
        self.list.reset(self.rows.len());
        // The same choice stays under the cursor when the list around it changes.
        let kept = kept
            .filter(|_| !self.restart)
            .and_then(|row| self.rows.iter().position(|other| *other == row));
        self.restart = false;
        self.cursor = kept
            .or_else(|| self.rows.iter().position(Row::takes_cursor))
            .unwrap_or(0);
        if kept.is_some() {
            self.jump(self.cursor);
        }
    }

    /// Shows a row that the list has not measured, where it cannot tell how
    /// far away the row is.
    fn jump(&self, index: usize) {
        self.list.scroll_to(ListOffset {
            item_ix: opening(&self.rows, index),
            offset_in_item: px(0.),
        });
    }

    /// Puts the cursor on the model in use, with it in sight.
    pub(super) fn open_list(&mut self, cx: &App) {
        self.rows = vec![];
        self.made_from = None;
        self.sync_rows(cx);
        let chosen = self.check(cx).zip(self.selection(cx)).and_then(|(check, selection)| {
            self.rows.iter().position(|row| {
                matches!(row, Row::Model(target) if target.is(&check.provider_instance, &selection.model))
            })
        });
        if let Some(chosen) = chosen {
            self.cursor = chosen;
            self.jump(chosen);
        }
    }

    pub(super) fn pick_row(&mut self, index: usize, cx: &mut Cx) {
        match self.rows.get(index).cloned() {
            Some(Row::Model(target)) => self.pick_model(&target, cx),
            Some(Row::ManageProviders) => cx.emit(PickerEvent::ManageProviders),
            _ => {}
        }
    }

    fn move_cursor(&mut self, previous: bool, cx: &mut Cx) {
        if self.search.read(cx).is_composing() {
            return;
        }
        if !self.rows.is_empty() {
            let before = self.cursor;
            self.cursor = navigate(&self.rows, before, previous);
            if previous && self.cursor > before {
                // Around the start to the last row.
                self.jump(self.cursor);
            }
            // With its heading, where the first model of a provider has one.
            if self.cursor > 0 && !self.rows[self.cursor - 1].takes_cursor() {
                self.list.scroll_to_reveal_item(self.cursor - 1);
            }
            self.list.scroll_to_reveal_item(self.cursor);
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn row(&self, index: usize, p: Palette, cx: &Cx) -> AnyElement {
        let Some(shown) = self.rows.get(index) else {
            return Empty.into_any_element();
        };
        let model = self.services.model.read(cx);
        let content = match shown {
            Row::Provider(instance) => {
                let Some(check) = model.check(instance) else {
                    return Empty.into_any_element();
                };
                let gone = unavailable(check).is_some();
                row()
                    .mt(px(GAP))
                    .h(px(HEADING))
                    .pt(px(2.))
                    .px(px(8.))
                    .gap(px(8.))
                    .child(framed_mark(&check.provider, p, cx).when(gone, |el| el.opacity(0.5)))
                    .child(
                        caption(self.instance_label(check, cx), p)
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM),
                    )
                    .into_any_element()
            }
            Row::Unavailable(_, reason) => caption(reason.clone(), p)
                .line_height(px(16.))
                .py(px(4.))
                .pl(px(32.))
                .pr(px(8.))
                .into_any_element(),
            Row::ManageProviders => self
                .option(index, "Manage providers…".into(), p, cx)
                .gap(px(8.))
                .child(row().size(px(16.)).child(mark("settings-2", 16., p.muted)))
                .child("Manage providers…")
                .into_any_element(),
            Row::Model(target) => {
                let Some(check) = model.check(&target.instance) else {
                    return Empty.into_any_element();
                };
                let Some(info) = check
                    .availability
                    .as_ref()
                    .and_then(|a| target.resolve(&check.provider_instance, &a.models))
                else {
                    return Empty.into_any_element();
                };
                let used = self.check(cx).zip(self.selection(cx));
                let checked = used.is_some_and(|(check, selection)| {
                    target.is(&check.provider_instance, &selection.model)
                });
                self.option(index, info.label.clone(), p, cx)
                    .aria_selected(checked)
                    .pl(px(32.))
                    .child(fill().truncate().child(info.label.clone()))
                    .when(checked, |el| el.child(mark("check", 16., p.foreground)))
                    .into_any_element()
            }
        };
        div()
            .w_full()
            .px(px(8.))
            .when(index + 1 == self.rows.len(), |el| el.pb(px(GAP)))
            .child(content)
            .into_any_element()
    }

    fn option(&self, index: usize, label: String, p: Palette, cx: &Cx) -> Stateful<Div> {
        let target = self.rows[index].clone();
        let name = match &target {
            Row::Model(target) => format!("model-{}-{}", target.instance, target.model),
            _ => "manage-providers".into(),
        };
        // The cursor follows the pointer, so only one row is washed.
        let bare = Palette {
            hover: transparent_black(),
            ..p
        };
        action(name, label, bare, cx, move |this, _, cx| {
            // The list can have changed since this row was drawn.
            if let Some(index) = this.rows.iter().position(|row| *row == target) {
                this.pick_row(index, cx);
            }
        })
        // The arrow keys walk the rows from the search field.
        .tab_stop(false)
        .w_full()
        .px(px(8.))
        .gap(px(8.))
        .rounded(px(8.))
        .when(index == self.cursor, |el| el.bg(p.hover))
        .on_mouse_move(cx.listener(move |this, _, _, cx| {
            if this.cursor != index {
                this.cursor = index;
                cx.notify();
            }
        }))
    }

    pub(super) fn model_list(
        &self,
        escape: impl Fn(&Escape, &mut Window, &mut App) + 'static,
        p: Palette,
        cx: &Cx,
    ) -> Div {
        let filters = self.filters(cx);
        let filtered = (!filters.is_empty()).then(|| {
            let model = self.services.model.read(cx);
            row()
                .flex_shrink_0()
                .mr(px(-6.))
                .gap(px(6.))
                .children(
                    filters
                        .iter()
                        .filter_map(|id| model.check(id))
                        .map(|check| framed_mark(&check.provider, p, cx)),
                )
                .child(
                    icon(
                        "show-every-provider",
                        "Show every provider",
                        "x",
                        p,
                        cx,
                        |this, _, cx| this.clear_filters(cx),
                    )
                    .size(px(24.)),
                )
        });
        let field = row()
            .h(px(37.))
            .flex_shrink_0()
            .px(px(12.))
            .gap(px(8.))
            .border_b_1()
            .border_color(p.border)
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| this.move_cursor(true, cx)))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| this.move_cursor(false, cx)))
            .capture_action(escape)
            .on_action(|_: &Enter, _, cx| cx.stop_propagation())
            .child(mark("search", 16., p.muted))
            .child(
                fill().child(
                    Input::new(&self.search)
                        .aria_label("Search models")
                        .appearance(false)
                        .px_0()
                        .bordered(false)
                        .focus_bordered(false)
                        .w_full()
                        .text_size(px(p.ui_size))
                        .text_color(p.foreground),
                ),
            )
            .children(filtered);
        // One height while the list can be filtered, so that a filter never
        // resizes the card under the pointer.
        let fixed = self.filterable(cx);
        let rows = if self.rows.is_empty() {
            let text = if !self.search.read(cx).value().trim().is_empty() {
                "No model matches."
            } else if self.instances(cx).is_empty() {
                "No models available yet."
            } else {
                "Every model is hidden. Show some under Settings → Providers."
            };
            div()
                .py(px(24.))
                .px(px(16.))
                .text_center()
                .text_color(p.muted)
                .child(text)
                .into_any_element()
        } else {
            let picker = cx.entity();
            let list = list(self.list.clone(), move |index, _, cx| {
                picker.update(cx, |this, cx| this.row(index, p, cx))
            });
            if fixed {
                list.size_full().into_any_element()
            } else {
                list.with_sizing_behavior(ListSizingBehavior::Infer)
                    .max_h(px(HEIGHT))
                    .into_any_element()
            }
        };
        column().child(field).child(
            div()
                .id("model-list")
                .role(Role::ListBox)
                .aria_label("Models")
                .map(|el| {
                    if fixed {
                        el.h(px(HEIGHT))
                    } else {
                        el.max_h(px(HEIGHT))
                    }
                })
                .child(rows),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    use serde_json::json;

    fn check(instance: &str, models: &[&str]) -> ProviderCheck {
        let models: Vec<_> = models
            .iter()
            .map(|id| {
                json!({"id":id, "label":format!("Label {id}"), "efforts":[],
                    "defaultEffort":"", "isDefault":false})
            })
            .collect();
        super::super::tests::check(instance, json!(models))
    }

    fn model(instance: &str, model: &str) -> Row {
        Row::Model(Target {
            instance: instance.to_owned().into(),
            model: model.to_owned().into(),
        })
    }

    #[test]
    fn one_search_covers_every_account_and_the_cursor_skips_headings() {
        let checks = [
            check("home", &["vendor/v5", "small"]),
            check("work", &["vendor/v5"]),
        ];
        let shown = |hidden: HiddenModels| checks.iter().map(move |c| (c, hidden.clone()));
        let all = HiddenModels::default();
        let found = rows(shown(all.clone()), "label v5", true);
        // The same model of two accounts is two choices.
        let expected = [
            Row::Provider("home".into()),
            model("home", "vendor/v5"),
            Row::Provider("work".into()),
            model("work", "vendor/v5"),
        ];
        assert_eq!(found, expected);
        assert_eq!(navigate(&found, 1, false), 3);
        assert_eq!(navigate(&found, 3, false), 1);
        assert_eq!(navigate(&found, 1, true), 3);
        assert!(rows(shown(all), "label v6", true).is_empty());
        // A provider without a shown model leaves with its heading.
        let mut some = HiddenModels::default();
        some.models.insert("vendor/v5".into());
        let found = rows(shown(some), "", true);
        assert_eq!(
            found,
            [Row::Provider("home".into()), model("home", "small")]
        );
    }

    #[test]
    fn a_long_list_opens_with_the_chosen_model_in_sight() {
        let many: Vec<_> = (0..40).map(|n| n.to_string()).collect();
        let many: Vec<_> = many.iter().map(String::as_str).collect();
        let checks = [check("a", &["x", "y", "z"]), check("b", &many)];
        let checks = checks.iter().map(|check| (check, HiddenModels::default()));
        let rows = rows(checks, "", true);
        assert_eq!(opening(&rows, 2), 0);
        // The heading of "b" is the fifth row.
        assert_eq!(opening(&rows, 9), 4);
        assert_eq!(opening(&rows, 30), 27);
    }
}
