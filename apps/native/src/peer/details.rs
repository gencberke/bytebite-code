//! What the host reports about an open Session. Its background tasks and Side
//! chat do not travel to paired computers, so they are not listed here.
use super::*;

impl PeerView {
    pub(super) fn details_button(&self, cx: &Context<Self>) -> Option<Button> {
        if self.project_start.is_some() || self.session.is_none() {
            return None;
        }
        Some(
            Button::new("remote-details")
                .tab_index(0)
                .small()
                .ghost()
                .label("Session details")
                .selected(self.details)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.details = !this.details;
                    cx.notify();
                })),
        )
    }

    pub(super) fn details_panel(&self) -> Option<Div> {
        if !self.details || self.project_start.is_some() {
            return None;
        }
        let control = &self.session.as_ref()?.control;
        let summary = &control.summary;
        let checkout = control.checkout.as_ref();
        let workspace = summary.workspace.trim_end_matches(['/', '\\']);
        let folder = workspace.rsplit(['/', '\\']).next().unwrap_or(workspace);
        let branch = checkout.map(|c| c.label.trim()).filter(|b| !b.is_empty());
        let place = match branch {
            Some(branch) => format!("{folder} · {branch}"),
            None => folder.to_owned(),
        };
        let usage = control
            .latest_turn
            .as_ref()
            .and_then(|turn| turn.progress.as_ref())
            .and_then(|progress| progress.context);
        let (context, full) = match usage {
            None => ("Context not reported yet".into(), false),
            Some(usage) => context_label(usage.used_tokens, usage.max_tokens),
        };
        let p = self.palette;
        let mut model = div()
            .flex()
            .flex_col()
            .child(models::review_label(&summary.latest_model_selection));
        model = model.child(
            div()
                .text_color(if full { p.warning } else { p.muted })
                .child(context),
        );
        let section = |label: &'static str, content: Div| {
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(self.note(label).font_weight(FontWeight::MEDIUM))
                .child(content)
        };
        let mut panel = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap_2()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(p.border);
        if !place.is_empty() {
            panel = panel.child(section("Workspace", div().child(place)));
        }
        Some(
            panel
                .child(section("Environment", div().child(self.label.clone())))
                .child(section("Model", model)),
        )
    }
}

fn context_label(used: u32, limit: Option<u32>) -> (String, bool) {
    match limit.filter(|limit| *limit > 0) {
        Some(limit) => {
            let share = (f64::from(used) / f64::from(limit)).min(1.);
            let share_label = format!("{:.0}% context · {used} of {limit}", share * 100.);
            (share_label, share >= 0.9)
        }
        None => (format!("{used} tokens, window size not reported"), false),
    }
}
