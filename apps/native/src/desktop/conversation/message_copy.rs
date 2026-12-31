//! A click owns a single revision. Resident text is copied immediately. A
//! paged reply is read only on request and rechecked before clipboard access.
use super::*;
use bytebite_code_contracts::HistoryTextRef;

pub(super) fn skill_line(item: &HistoryItem) -> String {
    let mut line = String::new();
    if item.kind == ItemKind::UserMessage {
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
    key: TabId,
    generation: u64,
    epoch: String,
    session: String,
    turn: String,
    item: String,
    revision: HistoryTextRef,
    bytes: String,
    skills: String,
}

impl Source {
    // Expanding a preview may change its completeness, but never the
    // revision, byte count, or skills that will be copied.
    fn resolve<'a>(
        &self,
        desktop: &Desktop,
        window: &Window,
        cx: &'a App,
    ) -> Option<&'a HistoryTextValue> {
        let tab = desktop.tab(self.key, cx)?;
        let history = tab.history.as_ref()?;
        if !window.is_window_active()
            || !window.is_visible()
            || !desktop.can_copy_conversation(self.key, cx)
            || tab.generation != self.generation
            || tab.opening.is_some()
            || tab.session.as_ref() != Some(&self.session)
            || desktop.model.read(cx).snapshot.epoch != self.epoch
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
            self.copy_cancelled(cx);
        }
    }

    pub(in crate::desktop) fn copy_cancelled(&mut self, cx: &mut Cx) {
        self.notices.first("Copy cancelled. Try again.".into(), cx);
        cx.notify();
    }

    pub(super) fn message_copy(
        &self,
        key: TabId,
        item: &HistoryItem,
        label: &'static str,
        skills: String,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Stateful<Div> {
        let p = transcript(Palette::current(cx));
        let tab = self.tabs[&key].read(cx);
        let source = Source {
            key,
            generation: tab.generation,
            epoch: self.model.read(cx).snapshot.epoch.clone(),
            session: item.session_id.clone(),
            turn: item.turn_id.clone(),
            item: item.id.clone(),
            revision: item.text.text_ref.clone(),
            bytes: item.text.byte_length.clone(),
            skills,
        };
        let name = format!(
            "copy-{key}-{}-{}-{}",
            tab.generation, item.id, item.text.text_ref.revision
        );
        let copying = tab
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
        let tab = self.tabs[&key].read(cx);
        let feedback = tab
            .conversation
            .copied
            .as_ref()
            .filter(|(id, ..)| id == &name);
        let (glyph, color, tip) = if copying {
            ("clock", faint(p), "Copying…".to_owned())
        } else if let Some((_, _, result)) = feedback {
            match result {
                Ok(()) => ("check", p.success, "Copied".to_owned()),
                Err(error) => ("circle-alert", p.danger, error.clone()),
            }
        } else {
            ("copy", faint(p), label.to_owned())
        };
        action(name.clone(), label, p, cx, move |this, w, cx| {
            // Even a stale button is a newer request than a read still
            // in flight in another pane. Never let that read win the race.
            let intent = crate::clipboard::CopyIntent::begin(cx);
            let Some(value) = source.resolve(this, w, cx).cloned() else {
                this.copy_cancelled(cx);
                return;
            };
            this.tabs[&key].update(cx, |tab, _| {
                let state = &mut tab.conversation;
                state.copying = None;
                state.copied = None;
            });

            let name = name.clone();
            if value.complete {
                this.finish_message_copy(
                    key,
                    name,
                    intent,
                    with_skills(&source.skills, value.preview),
                    cx,
                );
                return;
            }
            if let Ok(bytes) = value.byte_length.parse()
                && let Err(error) = check_size(&source.skills, bytes)
            {
                this.finish_message_copy(key, name, intent, Err(error), cx);
                return;
            }
            let Some(visible) = lease.clone().filter(|lease| lease.upgrade().is_some()) else {
                this.copy_cancelled(cx);
                return;
            };
            let ticket = intent.clone();
            let pending_name = name.clone();
            let pending_intent = intent.clone();
            let engine = this.host.workspace.clone();
            let epoch = source.epoch.clone();
            let session = source.session.clone();
            let current = source.clone();
            let mounted = visible.clone();
            let prefix = source.skills.clone();
            let job = sent::CopyJob::start_with(
                &work::READS,
                w,
                cx,
                move |cancelled| {
                    History::read_tool_text(&engine, &epoch, &session, &value, None, || {
                        cancelled() || mounted.upgrade().is_none() || !ticket.is_current()
                    })
                    .and_then(|text| with_skills(&prefix, text))
                },
                move |this, result, w, cx| {
                    if let Some(view) = this.tabs.get(&key) {
                        view.update(cx, |tab, _| {
                            tab.conversation.copying = None;
                        });
                        cx.notify();
                    }
                    if !intent.is_current() {
                        return;
                    }
                    let result =
                        if visible.upgrade().is_some() && current.resolve(this, w, cx).is_some() {
                            result
                        } else {
                            Err("Copy cancelled. Try again.".into())
                        };
                    this.finish_message_copy(key, name, intent, result, cx);
                },
            );
            this.tabs[&key].as_mut(cx).conversation.copying = Some(Pending {
                name: pending_name,
                intent: pending_intent,
                _job: job,
            });
            cx.notify();
        })
        .size(px(24.))
        .justify_center()
        .child(mark(glyph, 14., color))
        .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(tip.clone()).build(w, cx))
    }

    fn finish_message_copy(
        &mut self,
        key: TabId,
        name: String,
        intent: crate::clipboard::CopyIntent,
        result: Result<String, String>,
        cx: &mut Cx,
    ) {
        let Some(view) = self.tabs.get(&key) else {
            return;
        };
        if !intent.is_current() {
            return;
        }
        let result = result.and_then(|text| intent.write(text, cx));
        if let Err(error) = &result {
            self.notices.first(error.clone(), cx);
        }
        let at = Instant::now();
        view.update(cx, |tab, _| {
            tab.conversation.copied = Some((name, at, result));
        });
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1200))
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(tab) = this.tab(key, cx)
                    && tab
                        .conversation
                        .copied
                        .as_ref()
                        .is_some_and(|(_, stamp, _)| *stamp == at)
                {
                    this.tabs[&key].as_mut(cx).conversation.copied = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }
}
