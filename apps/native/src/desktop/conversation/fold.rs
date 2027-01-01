//! A text that is too high folds to a fixed height and fades out at its foot.
//! Its layout decides whether it is too high, not its length, so a text that is
//! cut always has its control. Every drawn row is laid out anyway. Reading the
//! height from there measures nothing again, and only a wrong guess draws again.
use super::*;

/// The folded end of a text.
pub(super) struct Foot {
    pub(super) height: f32,
    /// The text is folded now.
    pub(super) shown: bool,
    /// The height of the fade and the opaque color behind the text.
    pub(super) fade: Option<(Pixels, Hsla)>,
}

impl Conversation {
    /// Whether a text is higher than its fold. Before the first layout of a
    /// text this is a guess from its length.
    pub(super) fn overflows(&self, id: &str, guess: bool) -> bool {
        self.conversation.folds.get(id).copied().unwrap_or(guess)
    }

    pub(super) fn foldable(
        &self,
        id: &str,
        overflows: bool,
        content: impl IntoElement,
        foot: Foot,
        cx: &ViewCx,
    ) -> Div {
        let (id, owner) = (id.to_owned(), cx.weak_entity());
        let limit = px(foot.height + 1.);
        div()
            .relative()
            .when(foot.shown, |el| el.max_h(px(foot.height)).overflow_hidden())
            .on_children_prepainted(move |bounds, _, cx| {
                let higher = bounds.first().is_some_and(|b| b.size.height > limit);
                if higher == overflows {
                    return;
                }
                let (id, owner) = (id.clone(), owner.clone());
                cx.defer(move |cx| {
                    let _ = owner.update(cx, |this, cx| {
                        this.conversation.folds.insert(id, higher);
                        cx.notify();
                    });
                });
            })
            .child(content)
            .when_some(
                foot.fade.filter(|_| foot.shown && overflows),
                |el, (height, color)| {
                    el.child(div().absolute().left_0().right_0().bottom_0().h(height).bg(
                        linear_gradient(
                            180.,
                            linear_color_stop(color.opacity(0.), 0.),
                            linear_color_stop(color, 1.),
                        ),
                    ))
                },
            )
    }
}
