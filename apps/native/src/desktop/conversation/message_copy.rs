//! A click owns a single revision. Resident text is copied immediately. A
//! paged reply is read only on request and rechecked before clipboard access.
use super::*;
use bytebite_code_contracts::HistoryTextRef;

pub(super) fn skill_line(item: &HistoryItem) -> String {
    let mut line = String::new();
    if item.kind == ItemKind::UserMessage || steer::read(item).is_some() {
        for skill in item.skills.iter().flatten() {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push('/');
            line.push_str(&skill.name);
        }
    }
    line
}

pub(super) struct Pending {
    name: String,
    intent: crate::clipboard::CopyIntent,
    _job: sent::CopyJob,
}

impl Pending {
    pub(super) fn is_current(&self) -> bool {
        self.intent.is_current()
    }
}

#[derive(Clone)]
struct Source {
    generation: u64,
    epoch: String,
    session: String,
    turn: String,
    item: String,
    revision: HistoryTextRef,
    bytes: String,
    skills: String,
    /// The status line above the words of a steer is not part of them.
    steer: bool,
}

impl Source {
    // Expanding a preview may change its completeness, but never the
    // revision, byte count, or skills that will be copied.
    fn resolve<'a>(
        &self,
        conversation: &'a Conversation,
        window: &Window,
        cx: &'a App,
    ) -> Option<&'a HistoryTextValue> {
        let tab = conversation;
        let history = tab.history.as_ref()?;
        if !window.is_window_active()
            || !window.is_visible()
            || !conversation.can_copy_conversation(cx)
            || tab.generation != self.generation
            || tab.opening.is_some()
            || tab.session.as_ref() != Some(&self.session)
            || conversation.services.model.read(cx).snapshot.epoch != self.epoch
            || history.control.epoch != self.epoch
            || history.control.session_id != self.session
        {
            return None;
        }
        let turn = history
            .turns
            .iter()
            .find(|t| t.id == self.turn && t.session_id == self.session)?;
        history
            .items
            .get(&self.turn)
            .into_iter()
            .flatten()
            .chain(&turn.user_message)
            .chain(&turn.final_assistant_message)
            .filter(|i| {
                i.id == self.item
                    && i.turn_id == self.turn
                    && i.session_id == self.session
                    && i.text.text_ref == self.revision
                    && i.text.byte_length == self.bytes
                    && skill_line(i) == self.skills
            })
            // Header and item may keep different amounts of this revision.
            .max_by_key(|i| i.text.complete)
            .map(|i| &i.text)
    }
}

fn check_size(prefix: &str, bytes: usize) -> Result<(), String> {
    let extra = prefix.len() + usize::from(!prefix.is_empty() && bytes > 0);
    History::check_clipboard_bytes(bytes.saturating_add(extra))
}

fn words(steer: bool, text: String) -> String {
    match steer.then(|| steer::split(&text)).flatten() {
        Some(steer) => steer.words.to_owned(),
        None => text,
    }
}

fn with_skills(prefix: &str, text: String) -> Result<String, String> {
    check_size(prefix, text.len())?;
    Ok(if prefix.is_empty() {
        text
    } else if text.is_empty() {
        prefix.to_owned()
    } else {
        format!("{prefix}\n{text}")
    })
}

pub(in crate::desktop) fn copy_cancelled(notices: &Entity<Notices>, cx: &mut App) {
    notices.first("Copy cancelled. Try again.".into(), cx);
}

impl Desktop {
    pub(in crate::desktop) fn cancel_pending_copies(&mut self, cx: &mut Cx) {
        let mut interrupted = false;
        for view in self.tabs.values() {
            let mut tab = view.as_mut(cx);
            if let Some(pending) = tab.conversation.copying.take() {
                interrupted |= pending.intent.is_current();
            }
        }
        interrupted |= crate::clipboard::cancel_pending(cx);
        if interrupted {
            copy_cancelled(&self.notices, cx);
        }
    }
}
impl Conversation {
    pub(super) fn message_copy(
        &self,
        item: &HistoryItem,
        label: &'static str,
        skills: String,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Stateful<Div> {
        let key = self.key;
        let p = transcript(Palette::current(cx));

        let source = Source {
            generation: self.generation,
            epoch: self.services.model.read(cx).snapshot.epoch.clone(),
            session: item.session_id.clone(),
            turn: item.turn_id.clone(),
            item: item.id.clone(),
            revision: item.text.text_ref.clone(),
            bytes: item.text.byte_length.clone(),
            skills,
            steer: steer::read(item).is_some(),
        };
        let name = format!(
            "copy-{key}-{}-{}-{}",
            self.generation, item.id, item.text.text_ref.revision
        );
        let copying = self
            .conversation
            .copying
            .as_ref()
            .is_some_and(|pending| pending.name == name);
        // Expanding the same revision must not drop an in-flight copy.
        // Resident messages otherwise need no window state.
        let lease = (!item.text.complete || copying).then(|| {
            let mounted = window.use_keyed_state(format!("lease-{name}"), cx, |_, _| Arc::new(()));
            Arc::downgrade(mounted.read(cx))
        });

        let shown = copying.then(|| ("clock", faint(p), "Copying…".to_owned()));
        self.copy_button(name.clone(), label, shown, cx, move |this, w, cx| {
            // Even a stale button is a newer request than a read still
            // in flight in another pane. Never let that read win the race.
            let intent = crate::clipboard::CopyIntent::begin(cx);
            let Some(value) = source.resolve(this, w, cx).cloned() else {
                copy_cancelled(&this.services.notices, cx);
                return;
            };
            {
                let state = &mut this.conversation;

                state.copying = None;
                state.copied = None;
            }

            let name = name.clone();
            if value.complete {
                this.finish_message_copy(
                    name,
                    intent,
                    with_skills(&source.skills, words(source.steer, value.preview)),
                    cx,
                );
                return;
            }
            if let Ok(bytes) = value.byte_length.parse()
                && let Err(error) = check_size(&source.skills, bytes)
            {
                this.finish_message_copy(name, intent, Err(error), cx);
                return;
            }
            let Some(visible) = lease.clone().filter(|lease| lease.upgrade().is_some()) else {
                copy_cancelled(&this.services.notices, cx);
                return;
            };
            let ticket = intent.clone();
            let pending_name = name.clone();
            let pending_intent = intent.clone();
            let engine = this.workspace.clone();
            let epoch = source.epoch.clone();
            let session = source.session.clone();
            let current = source.clone();
            let mounted = visible.clone();
            let prefix = source.skills.clone();
            let steer = source.steer;
            let job = sent::CopyJob::start_with(
                &work::READS,
                w,
                cx,
                move |cancelled| {
                    History::read_tool_text(&engine, &epoch, &session, &value, None, || {
                        cancelled() || mounted.upgrade().is_none() || !ticket.is_current()
                    })
                    .and_then(|text| with_skills(&prefix, words(steer, text)))
                },
                move |this, result, w, cx| {
                    this.conversation.copying = None;
                    cx.notify();

                    if !intent.is_current() {
                        return;
                    }
                    let result =
                        if visible.upgrade().is_some() && current.resolve(this, w, cx).is_some() {
                            result
                        } else {
                            Err("Copy cancelled. Try again.".into())
                        };
                    this.finish_message_copy(name, intent, result, cx);
                },
            );
            this.conversation.copying = Some(Pending {
                name: pending_name,
                intent: pending_intent,
                _job: job,
            });
            cx.notify();
        })
    }

    /// An icon that copies. It tells for a moment how that went.
    pub(super) fn copy_icon(
        &self,
        name: String,
        label: &'static str,
        cx: &ViewCx,
        copy: impl Fn(&mut Self, &mut Window, &mut ViewCx) + 'static,
    ) -> Stateful<Div> {
        self.copy_button(name, label, None, cx, copy)
    }

    fn copy_button(
        &self,
        name: String,
        label: &'static str,
        shown: Option<(&'static str, Hsla, String)>,
        cx: &ViewCx,
        copy: impl Fn(&mut Self, &mut Window, &mut ViewCx) + 'static,
    ) -> Stateful<Div> {
        let p = transcript(Palette::current(cx));
        let result = self
            .conversation
            .copied
            .as_ref()
            .filter(|(id, ..)| id == &name)
            .map(|(_, _, result)| match result {
                Ok(()) => ("check-lg", p.success, "Copied".to_owned()),
                Err(error) => ("copy", faint(p), error.clone()),
            });
        let (glyph, color, tip) = shown
            .or(result)
            .unwrap_or_else(|| ("copy", faint(p), label.to_owned()));
        action(name, label, p, cx, copy)
            .size(px(24.))
            .justify_center()
            .child(mark(glyph, 14., color))
            .tooltip(move |w, cx| {
                bytebite_code_native::tooltip::Tooltip::new(tip.clone()).build(w, cx)
            })
    }

    pub(super) fn finish_message_copy(
        &mut self,
        name: String,
        intent: crate::clipboard::CopyIntent,
        result: Result<String, String>,
        cx: &mut ViewCx,
    ) {
        if !intent.is_current() {
            return;
        }
        let result = result.and_then(|text| intent.write(text, cx));
        if let Err(error) = &result {
            self.services.notices.first(error.clone(), cx);
        }
        self.copied(name, result, cx);
    }

    /// Shows the result on the button that was clicked.
    pub(super) fn copied(&mut self, name: String, result: Result<(), String>, cx: &mut ViewCx) {
        let at = Instant::now();
        self.conversation.copied = Some((name, at, result));

        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1200))
                .await;
            let _ = this.update(cx, |this, cx| {
                if this
                    .conversation
                    .copied
                    .as_ref()
                    .is_some_and(|(_, stamp, _)| *stamp == at)
                {
                    this.conversation.copied = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }
}
