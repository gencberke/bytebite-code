//! Editable input, selections and explicitly granted attachment handles.
use super::conversation::{Event, ViewCx};
use super::delivery::Mode;
use super::*;
use bytebite_code_contracts::{InteractionMode, StorageFault, WorkspaceChoice};
use bytebite_code_native::tooltip::Tooltip;
use gpui_component::{
    Sizable as _,
    input::{Backspace, Enter, Escape, IndentInline, MoveDown, MoveUp, OutdentInline},
};

#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod states;
mod subagent_notch;

impl Conversation {
    pub(super) fn model_name(&self, narrow: bool, cx: &App) -> String {
        let provider = self.check(cx);
        self.selection(cx)
            .map(|s| {
                let label = provider
                    .and_then(|c| c.availability.as_ref())
                    .and_then(|a| a.models.iter().find(|m| m.id == s.model))
                    .map_or(&s.model, |m| &m.label);
                if narrow {
                    label.clone()
                } else {
                    choices::model::selection_label(label, s)
                }
            })
            .unwrap_or_else(|| "Choose model".to_string())
    }

    pub(super) fn continuation_block<'a>(&self, cx: &'a App) -> Option<&'a str> {
        let row = self.summary(cx)?;
        let reason = row.continuation_unavailable_reason.as_deref()?;
        let removed = &self.services.model.read(cx).snapshot.removed_providers;
        // A new provider conversation may still be awaiting its reference.
        let confirming = row.provider_conversation_reference.is_none()
            && row.latest_turn_status.is_active()
            && !removed
                .iter()
                .any(|p| p.provider_instance == row.provider_instance);
        (!confirming).then_some(reason)
    }

    pub(super) fn composer_read_only(&self, cx: &App) -> bool {
        self.services.model.read(cx).storage_unavailable()
            || !self.editor.loaded()
            || self.continuation_block(cx).is_some()
            || self.editing_saved_comment()
            || self.editing_queue()
    }

    /// Why typing is pointless here, which the field says in place of its hint.
    fn read_only_reason(&self, cx: &App) -> Option<String> {
        let model = self.services.model.read(cx);
        if model.storage_unavailable() {
            let fault = model.snapshot.storage.as_ref().and_then(|s| s.fault);
            return Some(
                if fault == Some(StorageFault::WriteFailed) {
                    "Saving stopped. Restart ByteBite Code to send"
                } else {
                    "History is unavailable"
                }
                .into(),
            );
        }
        self.continuation_block(cx).map(str::to_owned)
    }

    /// Why no message can leave, in the main conversation or a Side chat.
    pub(super) fn refusal(&self, cx: &App) -> Option<String> {
        if !self.services.submissions.read(cx).online {
            return Some("Connecting to the engine…".into());
        }
        self.read_only_reason(cx)
    }

    /// Why Send waits, whatever the draft holds.
    fn send_reason(&self, cx: &App) -> Option<String> {
        if let Some(reason) = self.refusal(cx) {
            return Some(reason);
        }
        if self.sending.is_some() {
            return None;
        }
        if self.opening.is_some() || self.session.is_some() && self.history.is_none() {
            return Some("Loading session…".into());
        }
        self.send_block(cx)
    }

    /// An Enter that could not send says why beside the draft. Sending itself
    /// decides on its own and keeps the draft either way.
    fn hold_reason(&mut self, cx: &mut ViewCx) {
        let waits = self.has_message()
            && !self.composer_read_only(cx)
            && self.sending.is_none()
            && !self.input.read(cx).is_composing();
        let refused = !self.services.submissions.read(cx).online
            || self.send_block(cx).is_some() && self.failed_change(cx).is_none();
        let reason = (waits && refused).then(|| self.send_reason(cx)).flatten();
        if self.enter_reason().replace(reason.clone()) != reason {
            self.changed(cx);
        }
    }

    /// The line above the draft.
    pub(super) fn shown_reason(&self, cx: &App) -> Option<String> {
        if self
            .active_turn()
            .is_some_and(|turn| self.controls.armed.as_ref() == Some(&turn.id))
        {
            return Some("Press Esc again to stop".into());
        }
        if let Some(reason) = self.read_only_reason(cx) {
            // The empty field of an open Session already says it.
            return (self.has_message() || self.session.is_none()).then_some(reason);
        }
        // A reason that ended does not come back with the next one like it.
        let mut held = self.enter_reason().borrow_mut();
        if held.is_some() && (!self.has_message() || *held != self.send_reason(cx)) {
            *held = None;
        }
        held.clone()
    }

    /// Backspace at the very start takes the last Skill.
    fn take_last_skill(&mut self, cx: &mut ViewCx) -> bool {
        let input = self.input.read(cx);
        if self.draft.skills.is_empty()
            || self.composer_read_only(cx)
            || self.sending.is_some()
            || input.is_composing()
            || input.selected_range() != (0..0)
        {
            return false;
        }
        self.draft.skills.pop();
        self.persist(cx);
        self.changed(cx);
        true
    }

    /// Four spaces at the caret, or before each selected line. The field that
    /// grows with its text has no indent of its own.
    fn indent_draft(&self, window: &mut Window, cx: &mut ViewCx) {
        const INDENT: &str = "    ";
        self.input.update(cx, |input, cx| {
            let range = input.selected_range();
            if range.is_empty() {
                input.replace(INDENT, window, cx);
                return;
            }
            let text = input.value();
            let line = text[..range.start].rfind('\n').map_or(0, |at| at + 1);
            let selected = &text[line..range.end];
            // An end at column zero belongs to the line before it.
            let (body, end) = match selected.strip_suffix('\n') {
                Some(body) => (body, "\n"),
                None => (selected, ""),
            };
            let body = body.replace('\n', &format!("\n{INDENT}"));
            let indented = format!("{INDENT}{body}{end}");
            let after = range.start + INDENT.len()..line + indented.len();
            input.set_selected_range(line..range.end, cx);
            input.replace(indented, window, cx);
            input.set_selected_range(after, cx);
        });
    }

    pub(super) fn can_change_context(&self, cx: &App) -> bool {
        self.editor.loaded()
            && (!self.uncertain
                || (!self.is_side(cx) && self.receipts.independent_edit(&self.draft)))
    }

    /// The Turn a Stop is ending, before or after the engine confirms it.
    pub(super) fn stopping_turn(&self, cx: &App) -> Option<String> {
        let turn = self.active_turn()?;
        let submissions = self.services.submissions.read(cx);
        submissions.stops.stopping_turn_id(&turn.session_id, turn)
    }

    pub(super) fn follow_up_modes(&self, cx: &App) -> (Mode, Mode) {
        self.services.model.read(cx).follow_up_modes(
            self.summary(cx),
            self.active_turn(),
            self.stopping_turn(cx).is_some(),
            &self.draft,
            &self.draft_files,
        )
    }

    pub(super) fn delivery_keys(&self, cx: &App) -> edits::Shortcuts {
        let (primary, modified) = self.follow_up_modes(cx);
        self.receipts
            .shortcuts(&self.draft, self.latest_delivery_turn(), primary, modified)
    }

    pub(super) fn sync_composer_hint(&self, window: &mut Window, cx: &mut App) {
        if self.archive.is_some() {
            return;
        }
        let side = self.is_side(cx);
        let reason = self.read_only_reason(cx).filter(|_| !side);
        let hint = if side {
            if self.draft.comments.is_empty() {
                "Ask a follow-up"
            } else {
                "Ask about this quote"
            }
        } else if let Some(reason) = &reason {
            reason.as_str()
        } else if self.active_turn().is_none() {
            "Message ByteBite Code"
        } else if self.stopping_turn(cx).is_some() {
            "Queue a message, then choose Resume"
        } else if self.follow_up_modes(cx).0 == Mode::Steer {
            "Steer the current turn"
        } else {
            "Queue a message"
        };
        // set_placeholder notifies the view. Only a transition needs an update.
        if self.input.read(cx).presentation().placeholder().as_str() != hint {
            let hint = hint.to_owned();
            self.input
                .clone()
                .update(cx, |input, cx| input.set_placeholder(hint, window, cx));
        }
    }
}

fn composer_surface(cx: &App) -> Hsla {
    let p = Palette::current(cx);
    if p.dark {
        p.background.blend(p.foreground.opacity(0.04))
    } else {
        p.background
    }
}

/// The corner of the message box.
const CORNER: f32 = 16.;

/// The message box: a pane with a light rim and sheen along its top and a
/// darker rim at its foot. It holds the message alone. What applies to the
/// message stands under it, in `settings_line`.
pub(super) fn composer_frame(cx: &App) -> Div {
    let p = Palette::current(cx);
    let (sheen, rim, shade, edge) = if p.dark {
        (0.035, 0.1, 0.3, 0.09)
    } else {
        (0.55, 0.9, 0.03, 0.11)
    };
    let inset = |y: f32, color: Hsla| gpui::BoxShadow::new(px(0.), px(y), color).inset();
    let pane = div()
        .absolute()
        .inset_0()
        .rounded(px(CORNER - 1.))
        .bg(gpui::linear_gradient(
            180.,
            gpui::linear_color_stop(white().opacity(sheen), 0.),
            gpui::linear_color_stop(white().opacity(0.), 0.45),
        ))
        .shadow(vec![
            inset(1., white().opacity(rim)),
            inset(-1., black().opacity(shade)),
        ]);
    column()
        .relative()
        .w_full()
        .rounded(px(CORNER))
        .bg(composer_surface(cx).opacity(cx.global::<Appearance>().composer_opacity))
        .border_1()
        .border_color(p.foreground.opacity(edge))
        .p(px(5.))
        .child(pane)
}

/// Attach, the draft with what it carries, and the send slot on one line. Both
/// ends keep to the last line of a draft that grows.
pub(super) fn message_line(
    attach: Option<AnyElement>,
    draft: impl IntoElement,
    send: Option<AnyElement>,
) -> Div {
    row()
        .w_full()
        .items_end()
        .child(match attach {
            Some(attach) => attach,
            // The text keeps clear of the round corner.
            None => div().w(px(4.)).flex_none().into_any_element(),
        })
        .child(column().flex_1().min_w_0().child(draft))
        .children(send)
}

/// The line under the message box: how the agent works, and its model at the end.
pub(super) fn settings_line(p: Palette, cx: &App) -> Div {
    row()
        .w_full()
        .h(px(28.))
        .mt(px(6.))
        .px(px(8.))
        .gap(px(4.))
        .font_family(Theme::global(cx).font_family.clone())
        .text_size(px(p.ui_size))
        .text_color(p.foreground)
}

/// A model with its effort and options, which are quieter and give way first.
pub(super) fn model_words(name: &str, whole: &str, p: Palette) -> Div {
    let rest = whole.strip_prefix(name).unwrap_or_default().to_owned();
    row()
        .min_w_0()
        .child(div().min_w_0().truncate().child(name.to_owned()))
        .when(!rest.is_empty(), |words| {
            words.child(
                div()
                    .min_w_0()
                    .flex_shrink(1000.)
                    .truncate()
                    .whitespace_nowrap()
                    // Stronger in a translucent window, where nothing is behind it.
                    .text_color(p.muted)
                    .child(rest),
            )
        })
}

/// The room a message field takes in the composer. The small editor supplies
/// 8px horizontal and 2px vertical padding. Center the first line on the 36px
/// track that Attach and the send slot stand on.
pub(super) fn field_frame(p: Palette) -> Div {
    let reading = p.chat_size + 1.;
    let line = reading * 1.4;
    let inset = ((36. - line) / 2. - 2.).max(0.);
    div()
        .w_full()
        .py(px(inset))
        .min_h(px(36.))
        .text_size(px(reading))
}

pub(super) fn field_text(input: &Entity<TextareaState>, p: Palette, cx: &App) -> Textarea {
    let reading = p.chat_size + 1.;
    Textarea::new(input)
        .small()
        .appearance(false)
        .bordered(false)
        .text_size(px(reading))
        .font_family(cx.global::<Appearance>().conversation.clone())
        .line_height(px(reading * 1.4))
}

/// What a draft carries stands above its text, which keeps its own place.
pub(super) fn above_field(rows: Vec<AnyElement>) -> Option<Div> {
    (!rows.is_empty()).then(|| column().w_full().flex_none().pt(px(4.)).children(rows))
}

/// One part of the draft, such as a Skill or a quote.
pub(super) fn pill(p: Palette) -> Div {
    row()
        .max_w_full()
        .min_w_0()
        .rounded(px(8.))
        .bg(p.hover)
        .text_size(px((p.ui_size - 2.).max(10.)))
        .line_height(relative(4. / 3.))
}

/// The cross that takes a part out of the draft. The caret stays where it is.
pub(super) fn pill_cross<V: 'static>(
    name: String,
    label: impl Into<SharedString>,
    tip: &'static str,
    p: Palette,
    cx: &Context<V>,
    act: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
) -> Stateful<Div> {
    action(name, label, p, cx, act)
        .size(px(20.))
        .rounded(px(4.))
        .justify_center()
        .child(mark("x", 12., p.muted))
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .tooltip(move |w, cx| Tooltip::new(tip).build(w, cx))
}

/// The shadow of the card in use. Every frame of the scene behind a new
/// session draws it again, so only what the card leaves visible is drawn.
pub(super) fn lifted(in_use: bool, card: Div, p: Palette, cx: &App) -> Div {
    let card = card.when(in_use, |frame| frame.border_color(p.ring.opacity(0.7)));
    // Glass would show the shadow's part below the card's round corners.
    if !in_use || cx.global::<Appearance>().composer_opacity < 1. {
        return card;
    }
    let shadow = canvas(
        |_, _, _| (),
        move |card, _, window, _| {
            let shadows = p.lifted_shadow();
            // Farther out the cast shadow changes no color by half a step.
            let all = Bounds::new(card.origin + point(px(0.), px(12.)), card.size).dilate(px(27.));
            // Lies within the round corners.
            let hidden = card.dilate(px(-8.));
            let sides = [
                Bounds::from_corners(all.origin, point(all.right(), hidden.top())),
                Bounds::from_corners(point(all.left(), hidden.bottom()), all.bottom_right()),
                Bounds::from_corners(
                    point(all.left(), hidden.top()),
                    point(hidden.left(), hidden.bottom()),
                ),
                Bounds::from_corners(
                    point(hidden.right(), hidden.top()),
                    point(all.right(), hidden.bottom()),
                ),
            ];
            for bounds in sides {
                window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
                    window.paint_drop_shadows(card, px(CORNER).into(), &shadows)
                });
            }
        },
    )
    .absolute()
    .inset_0();
    div().relative().w_full().child(shadow).child(card)
}

/// The one filled control at the end of the composer.
pub(super) fn round_button<V: 'static>(
    name: String,
    label: &'static str,
    glyph: &'static str,
    ready: bool,
    p: Palette,
    cx: &Context<V>,
    act: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
) -> Stateful<Div> {
    let ink = if ready {
        p.accent_text
    } else {
        disabled_ink(p, cx)
    };
    action(name, label, primary(p, ready), cx, act)
        .size(px(36.))
        .rounded_full()
        .bg(p.accent)
        .justify_center()
        .child(mark(glyph, if glyph == "clock" { 16. } else { 20. }, ink))
        .when(!ready, |el| el.bg(p.accent.opacity(0.5)).tab_stop(false))
}

/// What the send slot of a message box shows.
pub(super) enum Slot {
    Ready(&'static str),
    Held(&'static str),
    /// Nothing to send. Send is as quiet as Attach until there is a draft.
    Empty,
}

/// The control at the end of the message box: Send, Stop or Save.
pub(super) fn slot_button<V: 'static>(
    name: String,
    label: &'static str,
    slot: Slot,
    p: Palette,
    cx: &Context<V>,
    act: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
) -> Stateful<Div> {
    let button = match slot {
        Slot::Ready(glyph) => round_button(name, label, glyph, true, p, cx, act),
        Slot::Held(glyph) => round_button(name, label, glyph, false, p, cx, act),
        Slot::Empty => {
            let still = Palette {
                hover: gpui::transparent_black(),
                ..p
            };
            action(name, label, still, cx, act)
                .rounded_full()
                .justify_center()
                .child(mark("arrow-up", 20., p.muted))
                .tab_stop(false)
        }
    };
    button.flex_none().size(px(32.)).m(px(2.))
}

impl Conversation {
    pub(super) fn suggestion_key(&self, key: &str, window: &mut Window, cx: &mut ViewCx) -> bool {
        if self.key == self.state(cx).active
            && self.suggestions.read(cx).is_open()
            && !self.state(cx).covered()
            && self.writing_field().focus_handle(cx).is_focused(window)
            && !self.writing_field().read(cx).is_composing()
            && self.suggestions.update(cx, |v, cx| v.key(key, window, cx))
        {
            cx.stop_propagation();
            return true;
        }
        false
    }

    pub(super) fn draft_recovery(&self, p: Palette, cx: &ViewCx) -> Div {
        let key = self.key;
        row()
            .gap(px(8.))
            .px(px(8.))
            .child(caption("Could not open the saved draft. Editing is paused.", p).flex_1())
            .child(button(
                format!("reopen-draft-{key}"),
                "Retry",
                p,
                cx,
                move |this, w, cx| this.reopen_draft(w, cx),
            ))
    }

    pub(super) fn offline_stop_hint(&self, p: Palette, cx: &App) -> Option<Div> {
        let history = self.history.as_ref()?;
        (!self.services.submissions.read(cx).online && history.latest_outside_page()).then(|| {
            caption(
                "Stop applies to a newer turn. Jump to latest to view it.",
                p,
            )
        })
    }

    /// `tray` holds the requests and the queue. The message frame partly covers it.
    pub(super) fn composer(
        &self,
        narrow: bool,
        tray: Option<AnyElement>,
        window: &Window,
        cx: &ViewCx,
    ) -> Div {
        let p = Palette::current(cx);
        #[cfg(feature = "driver")]
        self.composer_renders.set(self.composer_renders.get() + 1);
        // Each looks its Session and delivery journal up. One answer serves a frame.
        let read_only = self.composer_read_only(cx);
        let keys = self.delivery_keys(cx);
        let reason = self.shown_reason(cx).map(|reason| {
            caption(reason.clone(), p)
                .id(format!("composer-reason-{}", self.key))
                .role(Role::Status)
                .aria_label(reason)
                .px(px(8.))
                .py(px(4.))
                .into_any_element()
        });
        // A queued message takes the frame. The Session's draft waits out of
        // it with its files, and the edit's own field owns Enter.
        let editing = self.queue_edit_fields(cx);
        let edits = editing.is_some();
        let draft = match editing {
            Some(fields) => column().w_full().children(reason).child(fields),
            None => {
                let rows = [
                    self.draft_files_row(p, cx),
                    self.intake_feedback(p, cx),
                    reason,
                    self.review_row(cx),
                    self.skill_row(read_only, p, cx),
                    self.reference_row(read_only, p, cx),
                ];
                column()
                    .w_full()
                    .children(above_field(rows.into_iter().flatten().collect()))
                    .child(self.message_field(read_only, p, cx))
            }
        };
        let send = if let Some(turn) = self.active_turn() {
            Some(self.stop_button(turn, &keys, read_only, p, cx))
        } else if edits {
            self.save_edit_button(cx)
        } else {
            Some(self.send_button(&keys, read_only, p, cx))
        };
        let attach = self.attach_button(read_only, p, cx);
        let body = composer_frame(cx)
            .children(self.editor_notice(cx))
            .child(message_line(
                attach.map(IntoElement::into_any_element),
                draft,
                send.map(IntoElement::into_any_element),
            ));
        let settings = self.message_settings(narrow, p, cx);
        let outer = self
            .delivery_status(&keys, p, cx)
            .children(self.subagent_notch(p, window, cx))
            .children(tray);
        // Focus listeners run after the frame. Use the same focus as the caret now.
        let in_use = self.writing_field().focus_handle(cx).is_focused(window);
        let card = div()
            .relative()
            .w_full()
            .child(lifted(in_use, body, p, cx))
            .children(self.suggestion_menu(cx));
        let under = |card: Div| column().w_full().child(card).child(settings);
        if edits {
            return outer.child(under(card));
        }
        let card = card.when(self.controls.dropping, |card| {
            card.child(
                row()
                    .absolute()
                    .inset_0()
                    .justify_center()
                    .gap(px(8.))
                    .rounded(px(CORNER))
                    .border_1()
                    .border_dashed()
                    .border_color(p.ring)
                    .bg(p.background.opacity(0.95))
                    .text_size(px(p.ui_size))
                    .font_weight(FontWeight::MEDIUM)
                    .child(mark("file-upload", 16., p.foreground))
                    .child("Drop files to attach"),
            )
        });
        self.reference_target(outer.child(under(card)), cx)
    }

    /// The `/` and `@` menu floats over the conversation, from the card up.
    fn suggestion_menu(&self, cx: &ViewCx) -> Option<Div> {
        let state = self.state(cx);
        if state.active != self.key || state.covered() || !self.suggestions.read(cx).is_open() {
            return None;
        }
        let menu = div().w_full().child(self.suggestions.clone());
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(relative(1.))
                .pb(px(8.))
                .child(bytebite_code_native::motion::floating(
                    format!("composer-menu-{}", self.key),
                    menu,
                    false,
                    cx,
                )),
        )
    }

    fn has_message(&self) -> bool {
        !self.intake.names().is_empty()
            || !self.draft.text.trim().is_empty()
            || !self.draft.attachment_ids.is_empty()
            || !self.draft.comments.is_empty()
            || !self.draft.skills.is_empty()
    }

    pub(super) fn send_block(&self, cx: &App) -> Option<String> {
        self.intake
            .block()
            .or_else(|| self.change_block(cx))
            .map(str::to_owned)
            .or_else(|| self.setup_block(cx))
    }

    fn change_block(&self, cx: &App) -> Option<&'static str> {
        let submissions = self.services.submissions.read(cx);
        submissions.configuration.blocked(self.session.as_deref())
    }

    /// Only a model, an effort or a permission on its way keeps the draft, which
    /// ends by itself in a moment.
    fn settling(&self, cx: &App) -> bool {
        let configuration = &self.services.submissions.read(cx).configuration;
        configuration.sending(self.session.as_deref())
            && (self.session.is_some() || !configuration.moving_draft())
            && self.intake.block().is_none()
            && self.setup_block(cx).is_none()
    }

    /// The engine refuses a first message until its provider is checked. The
    /// draft waits here instead, as that refusal would outlive its cause.
    pub(super) fn setup_block(&self, cx: &App) -> Option<String> {
        if self.session.is_some()
            || self.uncertain
            || self.pending_branch.is_some()
            || self.is_side(cx)
        {
            return None;
        }
        let model = self.services.model.read(cx);
        let draft = model.snapshot.draft.as_ref()?;
        let required = model
            .check(&draft.provider_instance)
            .is_some_and(|check| check.check_required);
        let ready = !draft.checking
            && draft.error.is_none()
            && draft.availability.is_some()
            && draft.selection.is_some();
        (required && !ready).then(|| {
            let provider = provider_label(&draft.provider);
            format!("Complete {provider} setup before sending")
        })
    }

    /// A change that failed needs the user. One that runs ends by itself and
    /// speaks only where a send waits for it.
    fn failed_change(&self, cx: &App) -> Option<&'static str> {
        self.change_block(cx)
            .filter(|reason| !reason.ends_with('…'))
    }

    fn draft_files_row(&self, p: Palette, cx: &ViewCx) -> Option<AnyElement> {
        let key = self.key;
        let preparing = self.intake.names();
        if self.draft.attachment_ids.is_empty() && preparing.is_empty() {
            return None;
        }
        // The crosses stand out of their tiles, and the row cuts at its edge.
        let mut tray = row()
            .id(format!("draft-tray-{key}-{}", self.generation))
            .w_full()
            .max_h(px(184.))
            .overflow_y_scroll()
            .flex_wrap()
            .gap(px(8.))
            .px(px(8.))
            .mt(px(-2.))
            .pt(px(8.))
            .pb(px(4.));
        for (index, file) in self.draft.attachment_ids.iter().enumerate() {
            let label = self
                .draft_files
                .get(file)
                .map(|entry| entry.name.clone())
                .unwrap_or_else(|| format!("Attachment {}", index + 1));
            let detach = file.clone();
            let inspect = file.clone();
            let tile = self.draft_tile(file, label.clone(), index + 1, p, cx);
            tray = tray.child(self.composer_tile(
                file,
                label,
                tile,
                p,
                cx,
                move |this, _, cx| this.inspect_draft_file(&inspect, cx),
                move |this, w, cx| this.detach_file(&detach, w, cx),
            ));
        }
        let first = self.draft.attachment_ids.len() + 1;
        for (index, (id, name)) in preparing.iter().enumerate() {
            let tile = Self::preparing_tile(name, first + index, p, cx);
            let key = id.clone();
            let title = name.clone();
            let inspect = key.clone();
            tray = tray.child(self.composer_tile(
                id,
                name.clone(),
                tile,
                p,
                cx,
                move |_, w, cx| {
                    use gpui_component::WindowExt as _;
                    let title = title.clone();
                    let tab = cx.weak_entity();
                    let inspect = inspect.clone();
                    w.open_dialog(cx, move |dialog, _, cx| {
                        let pending = tab.upgrade().is_some_and(|tab| {
                            tab.read(cx)
                                .intake
                                .names()
                                .iter()
                                .any(|(id, _)| id == &inspect)
                        });
                        let status = if pending {
                            "Preparing attachment…"
                        } else {
                            "Preparation finished. Check the draft for details."
                        };
                        dialog.centered().title(title.clone()).child(
                            row()
                                .gap(px(8.))
                                .child(mark("clock", 16., p.muted))
                                .child(caption(status, p)),
                        )
                    });
                },
                move |this, _, cx| this.remove_preparing(&key, cx),
            ));
        }
        Some(tray.into_any_element())
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn composer_tile(
        &self,
        file: &str,
        label: String,
        tile: Div,
        p: Palette,
        cx: &ViewCx,
        inspect: impl Fn(&mut Self, &mut Window, &mut ViewCx) + 'static,
        detach: impl Fn(&mut Self, &mut Window, &mut ViewCx) + 'static,
    ) -> Div {
        let key = self.key;
        let tip = label.clone();
        div()
            .relative()
            .flex_none()
            .child(
                tile.id(format!("draft-file-{key}-{file}"))
                    .role(Role::Button)
                    .aria_label(format!("Inspect {label}"))
                    .tab_index(0)
                    .cursor_default()
                    .group("draft-file")
                    .relative()
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(px(8.))
                            .group_hover("draft-file", move |wash| wash.bg(p.hover)),
                    )
                    .focus_visible(move |tile| tile.shadow(p.focus_halo()))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        cx.stop_propagation();
                        inspect(this, w, cx)
                    }))
                    .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx)),
            )
            .child(
                div()
                    .absolute()
                    .top(px(-8.))
                    .right(px(-8.))
                    .rounded_full()
                    .border_1()
                    .border_color(p.border)
                    .bg(p.popover)
                    .child(
                        pill_cross(
                            format!("detach-{file}"),
                            format!("Remove {label}"),
                            "Remove",
                            p,
                            cx,
                            detach,
                        )
                        .size(px(18.))
                        .rounded_full(),
                    ),
            )
    }

    fn skill_row(&self, read_only: bool, p: Palette, cx: &ViewCx) -> Option<AnyElement> {
        if self.draft.skills.is_empty() {
            return None;
        }
        let key = self.key;
        let fixed = read_only || self.sending.is_some();
        let skills = self.draft.skills.iter().enumerate().map(|(index, skill)| {
            let expected = skill.clone();
            pill(p)
                .h(px(24.))
                .gap(px(4.))
                .pl(px(6.))
                .pr(px(if fixed { 6. } else { 2. }))
                .child(mark("tools-skills", 12., p.muted))
                .child(div().min_w_0().truncate().child(skill.name.clone()))
                .when(!fixed, |pill| {
                    pill.child(pill_cross(
                        format!("remove-skill-{key}-{index}"),
                        format!("Remove {}", skill.name),
                        "Remove",
                        p,
                        cx,
                        move |this, _, cx| {
                            if this.draft.skills.get(index) == Some(&expected) {
                                this.draft.skills.remove(index);
                                this.persist(cx);
                                this.changed(cx);
                            }
                        },
                    ))
                })
        });
        Some(
            row()
                .id(format!("draft-skills-{key}"))
                .role(Role::List)
                .aria_label("Skills")
                .flex_wrap()
                .gap(px(6.))
                .px(px(8.))
                .pt(px(6.))
                .children(skills)
                .into_any_element(),
        )
    }

    fn message_field(&self, read_only: bool, p: Palette, cx: &ViewCx) -> Div {
        let weak = cx.weak_entity();
        field_frame(p)
            .map(|body| {
                #[cfg(feature = "driver")]
                let body = body
                    .relative()
                    .child(acceptance::control_target(
                        self.key,
                        acceptance::Control::Archive(acceptance::ArchiveControl::Composer),
                    ))
                    .children(acceptance::render::editor(self, cx));
                body
            })
            .capture_any_mouse_down(cx.listener(|this, _, _, _| {
                this.accept_enter();
                *this.tab_leaves() = false;
            }))
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, _, _| {
                if !matches!(event.keystroke.key.as_str(), "escape" | "tab") {
                    *this.tab_leaves() = false;
                }
            }))
            .capture_key_up(cx.listener(|this, event: &gpui::KeyUpEvent, _, _| {
                if event.keystroke.key == "enter" {
                    this.enter_released();
                }
            }))
            // Bound input actions run before the raw keyboard listener.
            .capture_action(cx.listener(move |this, _: &MoveUp, w, cx| {
                *this.tab_leaves() = false;
                if this.suggestions.read(cx).is_open() {
                    this.suggestion_key("up", w, cx);
                } else if this.recall(conversation::Recall::Up, w, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(move |this, _: &MoveDown, w, cx| {
                this.suggestion_key("down", w, cx);
            }))
            // Tab indents. Escape and then Tab moves the focus on.
            .capture_action(cx.listener(move |this, _: &IndentInline, w, cx| {
                let leaves = std::mem::take(this.tab_leaves());
                if this.input.read(cx).is_composing() || this.suggestion_key("tab", w, cx) {
                    return;
                }
                cx.stop_propagation();
                if leaves || read_only {
                    w.focus_next(cx);
                } else {
                    this.indent_draft(w, cx);
                }
            }))
            .capture_action(cx.listener(move |this, _: &OutdentInline, w, cx| {
                *this.tab_leaves() = false;
                cx.stop_propagation();
                w.focus_prev(cx);
            }))
            .capture_action(cx.listener(move |this, _: &Escape, _, cx| {
                let closed = !this.suggestions.read(cx).is_open();
                *this.tab_leaves() = closed;
            }))
            .capture_action(cx.listener(move |this, _: &Backspace, _, cx| {
                *this.tab_leaves() = false;
                if this.take_last_skill(cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(move |this, action: &Enter, w, cx| {
                *this.tab_leaves() = false;
                if action.shift || this.suggestion_key("enter", w, cx) {
                    return;
                }
                this.hold_reason(cx);
            }))
            // The input already emitted PressEnter. Don't insert a second newline.
            .on_action(|_: &Enter, _, cx| cx.stop_propagation())
            .child(
                field_text(&self.input, p, cx)
                    .readonly(read_only)
                    .on_paste(move |item, w, cx| {
                        weak.update(cx, |this, cx| this.paste_attachments(item, w, cx))
                            .unwrap_or(true)
                    })
                    .aria_label("Message")
                    .when(p.dark && self.draft.text.is_empty(), |input| {
                        input.opacity(0.83)
                    }),
            )
    }

    /// An edit keeps its message's files and takes no new ones.
    fn attach_button(&self, read_only: bool, p: Palette, cx: &ViewCx) -> Option<Stateful<Div>> {
        if self.editing_queue() {
            return None;
        }
        Some(
            action(
                format!("attach-{}", self.key),
                "Attach file",
                p,
                cx,
                move |this, w, cx| this.pick_attachments(w, cx),
            )
            .flex_none()
            .size(px(36.))
            .rounded(px(10.))
            .justify_center()
            .child(mark("plus", 20., p.foreground))
            .tooltip(|w, cx| Tooltip::new("Attach file").build(w, cx))
            .when(read_only, |v| v.tab_stop(false).opacity(0.5)),
        )
    }

    /// How full the context window is, as Session details say it in words.
    fn context_mark(&self, p: Palette) -> Option<Stateful<Div>> {
        let usage = (self.control()?.latest_turn.as_ref()?.progress.as_ref()?)
            .context
            .as_ref()?;
        let (ring, words) = details::context_mark(usage, p)?;
        Some(
            row()
                .id(format!("context-{}", self.key))
                .role(Role::Label)
                .aria_label(words.clone())
                .flex_none()
                .size(px(28.))
                .justify_center()
                .child(ring)
                .tooltip(move |w, cx| Tooltip::new(words.clone()).build(w, cx)),
        )
    }

    fn message_settings(&self, narrow: bool, p: Palette, cx: &ViewCx) -> Div {
        let key = self.key;
        let selected = self.selection(cx);
        let provider = self.check(cx);
        let model_name = self.model_name(true, cx);
        let full_name = self.model_name(false, cx);
        let ended = self.continuation_block(cx).is_some();
        let permission = self.work_modes(cx).and_then(|modes| {
            let catalog = provider?.work_mode_catalog.as_ref()?;
            let mode = catalog
                .runtime_modes
                .iter()
                .find(|entry| entry.id == modes.runtime_mode)
                .or_else(|| catalog.runtime_modes.first())?;
            if modes.interaction_mode == InteractionMode::Plan {
                return Some((
                    catalog.plan_runtime_label.as_deref().unwrap_or("Plan"),
                    "hand-raised",
                    p.foreground,
                    format!(
                        "Plan is active. {} is saved for execution after Plan.",
                        mode.label
                    ),
                ));
            }
            Some((
                mode.label.as_str(),
                choices::permissions::permission_icon(mode),
                if choices::permissions::warning(mode) {
                    p.warning
                } else {
                    p.foreground
                },
                "Applies to the next message. Active and queued messages keep their permissions."
                    .to_owned(),
            ))
        });
        let provider = provider
            .map(|check| check.provider.as_str())
            .or_else(|| selected.map(|s| s.provider.as_str()))
            .unwrap_or("");
        let shown = if narrow { &model_name } else { &full_name };
        let words = model_words(&model_name, shown, p);
        settings_line(p, cx)
            .when_some(permission, |tools, (permission, glyph, ink, note)| {
                let open = self.state(cx).popover == Some(Popover::Permissions(key));
                let hint = if narrow { permission.to_owned() } else { note };
                tools.child(
                    menu_action(
                        format!("permissions-{key}"),
                        format!("Permissions: {permission}"),
                        p,
                        cx,
                        move |_, _, cx| cx.emit(Event::Toggle(Popover::Permissions(key))),
                    )
                    .px(px(6.))
                    .rounded_full()
                    .aria_expanded(open)
                    .font_weight(FontWeight::NORMAL)
                    .when(open, |el| el.bg(p.hover))
                    .text_color(ink)
                    .child(mark(glyph, 14., ink))
                    .when(!narrow, |el| {
                        el.child(div().truncate().child(permission.to_owned()))
                    })
                    .max_w(px(160.))
                    .tooltip(move |w, cx| {
                        bytebite_code_native::tooltip::Tooltip::new(hint.clone()).build(w, cx)
                    }),
                )
            })
            .child(fill())
            .child(
                menu_action(
                    format!("model-{key}"),
                    format!("Model and options, {}", provider_label(provider)),
                    p,
                    cx,
                    move |_, _, cx| cx.emit(Event::Toggle(Popover::Model(key))),
                )
                .flex_shrink(1.)
                .min_w_0()
                .px(px(8.))
                .rounded_full()
                .child(sidebar::provider_mark(
                    provider,
                    cx.global::<Appearance>().preferences.provider_colors,
                    p,
                ))
                .child(words)
                .tooltip(move |w, cx| Tooltip::new(full_name.clone()).build(w, cx)),
            )
            .children(self.context_mark(p))
            .when(ended, |tools| {
                tools.child(
                    action(
                        format!("leave-session-{key}"),
                        "New session",
                        p,
                        cx,
                        |_, w, cx| w.dispatch_action(Box::new(crate::NewSession), cx),
                    )
                    .px(px(8.))
                    .rounded_full()
                    .child(mark("compose-edit-square", 16., p.foreground))
                    .child("New session"),
                )
            })
    }

    fn stop_button(
        &self,
        turn: &TurnOverview,
        keys: &edits::Shortcuts,
        read_only: bool,
        p: Palette,
        cx: &ViewCx,
    ) -> Stateful<Div> {
        let key = self.key;
        let blocked = self.send_reason(cx);
        let disabled_ink = disabled_ink(p, cx);
        let stopping = self.stopping_turn(cx).is_some();
        let turn_id = turn.id.clone();
        let stop = action(
            format!("stop-{key}"),
            if stopping {
                "Stopping…"
            } else {
                "Stop the agent"
            },
            primary(p, !stopping),
            cx,
            move |this, _, cx| {
                if !stopping {
                    this.interrupt(&turn_id, cx);
                    cx.emit(Event::Stopped);
                }
            },
        )
        .rounded_full()
        .flex_none()
        .size(px(32.))
        .m(px(2.))
        .justify_center()
        .bg(p.accent)
        .child(if stopping {
            mark("clock", 16., disabled_ink)
        } else {
            mark("stop", 20., p.accent_text)
        })
        .when(stopping, |el| el.bg(p.accent.opacity(0.5)).tab_stop(false));
        #[cfg(feature = "driver")]
        let stop = stop.relative().child(acceptance::stop_target(key));
        if self.editing_queue() {
            return stop.when_some(self.edit_hint(cx).filter(|_| !stopping), |el, hint| {
                el.tooltip(move |w, cx| Tooltip::new(hint).build(w, cx))
            });
        }
        stop.when(!stopping && self.has_message() && !read_only, |el| {
            let hint = if let Some(reason) = blocked {
                reason
            } else {
                let verb = |action: edits::Action| match action {
                    edits::Action { checking: true, .. } => "check delivery",
                    edits::Action {
                        mode: Mode::Send, ..
                    } => "send",
                    edits::Action {
                        mode: Mode::Steer, ..
                    } => "steer",
                    edits::Action {
                        mode: Mode::Queue, ..
                    } => "queue",
                };
                let mut hint = format!("Enter to {}", verb(keys.primary));
                if let Some(alternate) = keys.alternate {
                    hint.push_str(&format!(" · {} to {}", shortcut("Enter"), verb(alternate)));
                }
                hint
            };
            el.tooltip(move |window, cx| {
                bytebite_code_native::tooltip::Tooltip::new(hint.clone()).build(window, cx)
            })
        })
    }

    fn send_button(
        &self,
        keys: &edits::Shortcuts,
        read_only: bool,
        p: Palette,
        cx: &ViewCx,
    ) -> Stateful<Div> {
        let key = self.key;
        let primary_check = keys.primary.checking;
        let blocked = self.send_block(cx);
        let reason = self.send_reason(cx);
        let able = self.services.submissions.read(cx).online
            && !read_only
            && !self.closing(cx)
            && self.has_message()
            && self.sending.is_none()
            && !self.intake.waiting()
            && (!self.intake.busy() || self.intake.preparing())
            && self.opening.is_none();
        let ready = able && blocked.is_none();
        // Dimmed for that moment, the button would flash at each choice.
        let settling = able && !ready && self.settling(cx);
        let label = if self.checking_delivery {
            "Checking…"
        } else if self.sending.is_some() {
            "Sending…"
        } else if primary_check {
            "Check earlier delivery"
        } else {
            match keys.primary.mode {
                Mode::Send => "Send",
                Mode::Steer => "Steer",
                Mode::Queue => "Queue",
            }
        };
        let glyph = if self.sending.is_some() || primary_check {
            "clock"
        } else {
            "arrow-up"
        };
        let hint = reason.or_else(|| {
            let other = match keys.alternate? {
                edits::Action { checking: true, .. } => "check delivery",
                edits::Action {
                    mode: Mode::Send, ..
                } => "send",
                edits::Action {
                    mode: Mode::Steer, ..
                } => "steer",
                edits::Action {
                    mode: Mode::Queue, ..
                } => "queue",
            };
            Some(format!("{label} · {} to {other}", shortcut("↵")))
        });
        let slot = if ready || settling {
            Slot::Ready(glyph)
        } else if self.has_message() || glyph == "clock" {
            Slot::Held(glyph)
        } else {
            Slot::Empty
        };
        slot_button(
            format!("send-{key}"),
            label,
            slot,
            p,
            cx,
            move |this, _, cx| {
                if ready {
                    cx.emit(Event::Submit);
                } else if settling {
                    this.hold_reason(cx);
                }
            },
        )
        .when_some(hint, |button, hint| {
            button.tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
        })
    }

    /// What keeps this draft from being sent, and the last delivery's state.
    fn delivery_status(&self, keys: &edits::Shortcuts, p: Palette, cx: &ViewCx) -> Div {
        let key = self.key;
        let primary_check = keys.primary.checking;
        let mut outer = column().w_full().gap(px(6.));
        if self.active_turn().is_some()
            && let Some(hint) = self.offline_stop_hint(p, cx)
        {
            outer = outer.child(hint.px(px(8.)));
        }
        if let Some(status) = self.failed_change(cx) {
            outer = outer.child(caption(status, p).px(px(8.)));
        }
        if !self.editor.loaded() {
            outer = outer.child(self.draft_recovery(p, cx));
        }
        if let Some(fault) = &self.fault
            && !self.intake.explains(fault)
        {
            outer = outer.child(
                row()
                    .gap(px(6.))
                    .px(px(8.))
                    .child(caption(fault.clone(), p).text_color(p.danger).flex_1())
                    .child(icon(
                        format!("dismiss-error-{key}"),
                        "Dismiss",
                        "x",
                        p,
                        cx,
                        move |this, _, cx| {
                            this.fault = None;
                            this.changed(cx);
                        },
                    )),
            );
        }
        if self.checking_delivery {
            outer = outer.child(caption("Checking delivery…", p).px(px(8.)));
        } else if self.uncertain && self.sending.is_none() {
            let warning = if primary_check && keys.alternate.is_some_and(|a| a.checking) {
                format!(
                    "Enter and {} check earlier deliveries without resending.",
                    shortcut("Enter")
                )
            } else if primary_check {
                "Enter checks the earlier delivery without resending. New text stays in the draft."
                    .to_owned()
            } else if keys.alternate.is_some_and(|a| a.checking) {
                format!(
                    "{} checks the earlier delivery without resending. New text stays in the draft.",
                    shortcut("Enter")
                )
            } else if self.receipts.has_files() {
                "The earlier attachment delivery is unconfirmed. Checking won’t resend it."
                    .to_owned()
            } else {
                "Check the earlier delivery without sending this draft.".to_owned()
            };
            outer = outer.child(
                row()
                    .flex_wrap()
                    .gap(px(6.))
                    .px(px(8.))
                    .child(caption(warning, p).text_color(p.warning))
                    .child(button(
                        format!("check-attachment-delivery-{key}"),
                        if self.editor.has_earlier_checks() {
                            "Check earlier deliveries"
                        } else {
                            "Check delivery"
                        },
                        p,
                        cx,
                        |this, w, cx| this.check_delivery(w, cx),
                    )),
            );
        }
        if self.intake.waiting() {
            outer = outer.child(
                row()
                    .gap(px(8.))
                    .px(px(8.))
                    .child(caption("Sending after attachments are ready…", p))
                    .child(button(
                        "cancel-attachment-send",
                        "Cancel send",
                        p,
                        cx,
                        move |s, _, cx| s.cancel_file_send(cx),
                    )),
            );
        } else if self.recalling() {
            outer = outer.child(caption("Restoring message…", p).px(px(8.)));
        } else if self.retry_preparing() {
            outer = outer.child(caption("Preparing message…", p).px(px(8.)));
        }
        outer
    }

    pub(super) fn welcome_content(&self, width: f32, window: &Window, cx: &ViewCx) -> Div {
        let key = self.key;
        let p = Palette::current(cx);
        let draft = self.services.model.read(cx).snapshot.draft.as_ref();
        let place = draft
            .and_then(|d| d.project_id.as_ref())
            .and_then(|id| {
                self.services
                    .model
                    .read(cx)
                    .snapshot
                    .projects
                    .iter()
                    .find(|proj| &proj.id == id)
            })
            .map(|pr| pr.name.clone())
            .or_else(|| {
                draft
                    .filter(|d| !d.workspace.is_empty())
                    .map(|d| folder(&d.workspace))
            })
            .or_else(|| choices::workspace::managed().then(|| "without a project".to_owned()));
        let waiting: Vec<_> = self
            .services
            .model
            .read(cx)
            .snapshot
            .sessions
            .iter()
            .filter(|s| s.pending_requests > 0)
            .collect();
        let greeting = if let Some(next) = waiting.first() {
            let label = if waiting.len() == 1 {
                "1 session needs you".into()
            } else {
                format!("{} sessions need you", waiting.len())
            };
            let session_id = next.id.clone();
            row()
                .gap(px(4.))
                .text_size(px(p.ui_size))
                .line_height(px(20.))
                .child(
                    action(
                        "waiting",
                        label.clone(),
                        within_row(p),
                        cx,
                        move |_, _, cx| cx.emit(Event::Open(session_id.clone())),
                    )
                    .h_auto()
                    .rounded(px(4.))
                    .child(underlined(
                        "waiting",
                        label,
                        false,
                        p.foreground,
                        p,
                    )),
                )
                .child(caption(shortcut("J"), p).text_color(p.chat_faint()))
                .into_any_element()
        } else {
            div()
                .text_size(px(p.ui_size))
                .line_height(px(20.))
                .text_color(p.chat_faint())
                .child("Welcome back")
                .into_any_element()
        };
        let title_font = p.ui_size + if width < 570. { 4. } else { 6. };
        let mut title = row()
            .justify_center()
            .flex_wrap()
            .text_size(px(title_font))
            .line_height(px(28.))
            .font_weight(FontWeight::MEDIUM)
            .child(if place.is_none() {
                "What should we work on?"
            } else if draft.is_none_or(|d| d.workspace.is_empty()) {
                "What should we work on "
            } else {
                "What should we work on in "
            });
        let selected = place.is_some();
        if let Some(place) = place {
            let open = self.state(cx).popover == Some(Popover::Workspace(key));
            let whole = place.clone();
            title = title.child(
                menu_action(
                    format!("headline-place-{key}"),
                    "Choose workspace",
                    within_row(p),
                    cx,
                    move |_, _, cx| cx.emit(Event::Toggle(Popover::Workspace(key))),
                )
                .max_w(px(224.))
                .rounded(px(4.))
                .tooltip(move |w, cx| Tooltip::new(whole.clone()).build(w, cx))
                .child(underlined("headline-place", place, open, p.foreground, p)),
            );
            if let Some(checkout) = draft.and_then(|d| d.checkout.as_ref()) {
                let (lead, words) = match draft.and_then(|d| d.workspace_choice.as_ref()) {
                    Some(WorkspaceChoice::NewWorktree { base }) => {
                        (" using ", format!("a new worktree from {base}"))
                    }
                    Some(WorkspaceChoice::ExistingWorktree { path }) => (" using ", folder(path)),
                    _ => (
                        " on ",
                        self.pending_branch
                            .as_ref()
                            .map_or(&checkout.label, |v| &v.branch)
                            .clone(),
                    ),
                };
                let branch = menu_action(
                    "select-branch",
                    "Workspace",
                    within_row(p),
                    cx,
                    |_, _, cx| cx.emit(Event::Branch),
                );
                #[cfg(feature = "driver")]
                let branch = branch.child(acceptance::control_target(
                    key,
                    acceptance::Control::Workspace,
                ));
                let open = self.state(cx).popover == Some(Popover::Checkout);
                let whole = words.clone();
                title = title
                    .child(
                        div()
                            .font_weight(FontWeight::NORMAL)
                            .text_color(p.chat_faint())
                            .child(lead),
                    )
                    .child(
                        branch
                            .max_w(px(288.))
                            .rounded(px(4.))
                            .text_color(p.chat_faint())
                            .font_weight(FontWeight::NORMAL)
                            .tooltip(move |w, cx| Tooltip::new(whole.clone()).build(w, cx))
                            .child(underlined(
                                "headline-checkout",
                                words,
                                open,
                                p.chat_faint(),
                                p,
                            )),
                    );
            }
            title = title.child("?");
        }
        let mut input = column().w_full().gap(px(8.));
        if !selected {
            input = input.child(
                row().justify_center().child(
                    menu_action(
                        format!("choose-workspace-{key}"),
                        "Choose folder",
                        p,
                        cx,
                        move |_, _, cx| cx.emit(Event::Toggle(Popover::Workspace(key))),
                    )
                    .px(px(9.))
                    .child("Choose folder")
                    .child(mark("chevron-down", 13., p.muted)),
                ),
            );
        }
        let narrow = width < 470.;
        input = input.child(self.composer(narrow, None, window, cx)).child(
            row()
                .justify_center()
                .children(self.import_trigger(cx))
                .child(
                    menu_action(
                        format!("environment-{key}"),
                        "Environment, This computer",
                        p,
                        cx,
                        |_, _, cx| cx.emit(Event::Environments),
                    )
                    .h(px(24.))
                    .px(px(8.))
                    .gap(px(4.))
                    .text_size(px(p.ui_size - 2.))
                    .font_weight(FontWeight::MEDIUM)
                    .when(self.state(cx).popover == Some(Popover::Environment), |el| {
                        el.bg(p.hover)
                    })
                    .child(mark("desktop", 14., p.foreground))
                    .child("This computer"),
                ),
        );
        input = input.children(self.launch_notices(cx));
        let compact = window.viewport_size().height < px(640.);
        column().size_full().items_center().justify_center().child(
            column()
                .w_full()
                .px(px(18.))
                .max_w(px(932.))
                .gap(px(if compact { 18. } else { 32. }))
                .when(!compact, |el| el.pt(px(144.)))
                .child(
                    column()
                        .items_center()
                        .gap(px(4.))
                        .child(greeting)
                        .child(title),
                )
                .child(input),
        )
    }

    fn import_trigger(&self, cx: &ViewCx) -> Option<Stateful<Div>> {
        let shown = self.controls.import.clone()?;
        let p = Palette::current(cx);
        Some(
            button(
                format!("import-session-{}", self.key),
                "Import session",
                p,
                cx,
                move |_, _, cx| cx.emit(Event::Import(shown.clone())),
            )
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .h(px(24.))
            .text_size(px(p.ui_size - 2.))
            .font_weight(FontWeight::MEDIUM),
        )
    }
}

/// A word of the headline that opens something. Its line darkens under the
/// pointer and while that is open.
fn underlined(
    group: &'static str,
    words: impl Into<SharedString>,
    open: bool,
    ink: Hsla,
    p: Palette,
) -> Div {
    div().group(group).min_w_0().child(
        div()
            .truncate()
            .border_b_1()
            .border_color(if open { ink } else { p.chat_faint() })
            .group_hover(group, move |line| line.border_color(ink))
            .child(words.into()),
    )
}

fn primary(p: Palette, enabled: bool) -> Palette {
    Palette {
        hover: p.accent.opacity(if enabled { 0.9 } else { 0.5 }),
        ..p
    }
}

fn disabled_ink(p: Palette, cx: &App) -> Hsla {
    composer_surface(cx).blend(p.accent_text.opacity(0.5))
}
