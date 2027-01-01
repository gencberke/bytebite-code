//! Read-only in both the transcript and archive. Delivery controls belong
//! to the current conversation, never to a history disclosure.
use super::*;
use history_page::{Revision, Scope};
use notices::{Said, Tone, plain, toned};

pub(super) fn unsaved_message(turn: &TurnOverview, p: Palette) -> Option<Div> {
    (!turn.status.is_active() && turn.compaction.is_none() && turn.has_unfinished_message_content)
        .then(|| plain(None, "Unfinished message content was not saved.", p))
}

impl Conversation {
    /// How a Turn ended. Only the current conversation can send its message
    /// `again`.
    pub(super) fn failure_notice(
        &self,
        turn: &TurnOverview,
        again: bool,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Option<Stateful<Div>> {
        let p = transcript(Palette::current(cx));
        let id = format!("outcome-{}-{}", self.key, turn.id);
        // A usage limit has its own line, also where it offers nothing more.
        if turn.status == TurnStatus::Failed && turn.limit.is_some() {
            return Some(restart::past_limit(turn, p).id(id));
        }
        let error = turn.error.as_ref()?;
        let revision = Revision::Error(error.text_ref.clone(), error.byte_length.clone());
        let scope = Scope::new(self, turn, revision)?;
        let title = match (turn.compaction.is_some(), turn.status) {
            (true, TurnStatus::Interrupted) => "Compaction interrupted",
            (true, _) => "Compaction failed",
            (false, TurnStatus::Interrupted) => "Turn interrupted",
            (false, _) => "Turn failed",
        };
        let body = scope.text(self, error, "", false, window, cx);
        let detail = turn.failure_detail.as_deref().filter(|s| !s.is_empty());
        let details = detail.map(|detail| {
            let id = format!("details-{:?}-{:?}", scope.location(), error.text_ref);
            self.raw_details(id, detail, p, window, cx)
                .into_any_element()
        });
        let said = Said {
            body: Some(body.into_any_element()),
            actions: again
                .then(|| self.try_again(turn, cx))
                .flatten()
                .into_iter()
                .collect(),
            details,
        };
        Some(toned(id, Tone::Error, title, said, p))
    }

    /// The output of the provider behind its disclosure.
    pub(super) fn raw_details(
        &self,
        id: String,
        detail: &str,
        p: Palette,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Div {
        let (toggle, open) = details_toggle(&id, p, window, cx);
        let output = open.then(|| self.raw_output(&id, detail, p, window, cx));
        column()
            .mx(px(-4.))
            .gap(px(4.))
            .child(toggle)
            .children(output.map(|output| div().px(px(4.)).child(output)))
    }

    fn raw_output(
        &self,
        id: &str,
        detail: &str,
        p: Palette,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Stateful<Div> {
        history_page::reader(format!("raw-{id}"), p, window, cx)
            .max_h(px(160.))
            .rounded(px(12.))
            .bg(p.code)
            .px(px(12.))
            .py(px(8.))
            .text_color(p.foreground)
            .text_size(px(p.code_size))
            .font_family(crate::scene::mono_font_family(cx))
            .child(detail.to_owned())
    }
}

fn details_toggle(
    id: &str,
    p: Palette,
    window: &mut Window,
    cx: &mut ViewCx,
) -> (Stateful<Div>, bool) {
    let state = window.use_keyed_state(id.to_owned(), cx, |_, _| false);
    let open = *state.read(cx);
    let group = SharedString::from(format!("toggle-{id}"));
    // A line of the conversation answers the pointer with its text, not a wash.
    let quiet = Palette {
        hover: transparent_black(),
        ..p
    };
    let chevron = mark(
        if open {
            "chevron-down"
        } else {
            "chevron-right"
        },
        14.,
        faint(p),
    );
    let toggle = action(group.clone(), "Details", quiet, cx, move |_, _, cx| {
        state.update(cx, |open, _| *open = !*open);
        cx.notify();
    })
    .group(group.clone())
    .aria_expanded(open)
    .w_full()
    .px(px(4.))
    .text_size(px((p.ui_size - 2.).max(10.)))
    .text_color(faint(p))
    .child(
        fill()
            .group_hover(group.clone(), move |s| s.text_color(p.foreground))
            .child("Details"),
    )
    .child(
        div()
            .when(!open, |el| {
                el.opacity(0.).group_hover(group, |s| s.opacity(1.))
            })
            .child(chevron),
    );
    (toggle, open)
}
