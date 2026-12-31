//! Each preference owns its draft, receipt and retry. Only committed settings
//! affect the application. A read after acceptance covers no-ops without events.
mod choices;
use super::*;
use bytebite_code_contracts::{
    SESSION_VIEW_SETTING_KEY, SessionViewPreferences as Detail, TITLE_MODEL_SETTING_KEY as TITLE,
    TitleModelSelection as Selection,
};
pub(in crate::preferences) use choices::Choice;

#[derive(Clone)]
struct Write<T> {
    id: String,
    value: T,
    revision: u64,
}

#[derive(Default)]
enum State<T> {
    #[default]
    Idle,
    Saving(Write<T>),
    Refused(String),
    Unconfirmed(Write<T>),
    ReadFailed(Write<T>),
}

struct Form<T> {
    key: &'static str,
    decode: fn(Option<&Value>) -> T,
    sequence: Option<u32>,
    committed: T,
    draft: Option<T>,
    revision: u64,
    // An older receipt or confirmation read was lost. An explicit correction
    // must be written even if it matches the last observed setting.
    needs_write: bool,
    state: State<T>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::preferences) enum Unattended {
    Continue,
    ResumeLimited,
    KeepRunning,
}

pub(super) struct Saves {
    title: Form<Option<Selection>>,
    transcript: Form<Detail>,
    choices: [Form<&'static str>; 5],
    unattended: [Form<bool>; 3],
}

impl Default for Saves {
    fn default() -> Self {
        let off = |v: Option<&Value>| v.and_then(Value::as_bool).unwrap_or(false);
        let on = |v: Option<&Value>| v.and_then(Value::as_bool).unwrap_or(true);
        Self {
            title: Form::new(TITLE, |value| {
                serde_json::from_value::<Selection>(value?.clone())
                    .ok()
                    .filter(|s| {
                        !s.provider_instance.trim().is_empty() && !s.model.trim().is_empty()
                    })
            }),
            transcript: Form::new(SESSION_VIEW_SETTING_KEY, Detail::from_setting),
            choices: Choice::ALL.map(Choice::form),
            unattended: [
                Form::new("general.autoContinue", off),
                Form::new("general.autoResumeLimited", off),
                Form::new("general.keepRunning", on),
            ],
        }
    }
}

enum Outcome {
    Accepted(SettingsSnapshot),
    ReadFailed,
    Refused(String),
    Unconfirmed,
}

impl<T: Clone + Eq + serde::Serialize> Form<T> {
    fn new(key: &'static str, decode: fn(Option<&Value>) -> T) -> Self {
        Self {
            key,
            decode,
            sequence: None,
            committed: decode(None),
            draft: None,
            revision: 0,
            needs_write: false,
            state: State::Idle,
        }
    }

    fn error(&self) -> Option<&str> {
        match &self.state {
            State::Refused(error) => Some(error),
            State::Unconfirmed(_) => Some("The last save could not be confirmed."),
            State::ReadFailed(_) => Some("Saved. Could not refresh the current value."),
            _ => None,
        }
    }

    fn sync(&mut self, snapshot: &SettingsSnapshot) {
        if self.sequence.is_some_and(|seq| seq >= snapshot.sequence) {
            return;
        }
        self.sequence = Some(snapshot.sequence);
        self.committed = (self.decode)(
            snapshot
                .settings
                .iter()
                .find(|s| s.key == self.key)
                .map(|s| &s.value),
        );
    }

    fn edit(&mut self, value: T) {
        self.revision += 1;
        self.draft = Some(value);
        if matches!(self.state, State::Refused(_)) {
            self.state = State::Idle;
        }
    }

    fn retry_read(&mut self) -> Option<String> {
        let State::ReadFailed(write) = &self.state else {
            return None;
        };
        let token = write.id.clone();
        self.state = State::Saving(write.clone());
        Some(token)
    }

    fn sending(&self, token: &str) -> bool {
        matches!(&self.state, State::Saving(write) if write.id == token)
    }

    fn submit(&mut self, retry: bool, send: impl FnOnce(Command) -> bool) {
        let Some(value) = self.draft.clone() else {
            return;
        };
        let replay = matches!(self.state, State::Unconfirmed(_));
        let write = match &self.state {
            State::Saving(_) | State::ReadFailed(_) => return,
            State::Unconfirmed(_) | State::Refused(_) if !retry => return,
            State::Unconfirmed(write) => write.clone(),
            _ if !self.needs_write && value == self.committed => {
                self.draft = None;
                self.state = State::Idle;
                return;
            }
            _ => Write {
                id: id(),
                value,
                revision: self.revision,
            },
        };
        let value = json!(write.value);
        let sent = send(
            if (self.key == choices::PERMISSIONS && value == "provider")
                || (self.key == TITLE && value.is_null())
            {
                Command::ClearSetting {
                    command_id: write.id.clone(),
                    key: self.key.into(),
                }
            } else {
                Command::SaveSetting {
                    command_id: write.id.clone(),
                    setting: Setting {
                        key: self.key.into(),
                        value,
                    },
                }
            },
        );
        self.state = if sent {
            State::Saving(write)
        } else if replay {
            // A full lane does not resolve the earlier delivery.
            State::Unconfirmed(write)
        } else {
            State::Refused("The application is busy. Your change was not sent.".into())
        };
    }

    fn finish(&mut self, token: &str, outcome: Outcome) {
        if !self.sending(token) {
            return;
        }
        let State::Saving(write) = std::mem::take(&mut self.state) else {
            return;
        };
        match outcome {
            Outcome::Accepted(snapshot) => {
                self.needs_write = false;
                self.sync(&snapshot);
                if self.revision == write.revision {
                    self.draft = None;
                }
            }
            Outcome::Refused(error) if self.revision == write.revision => {
                self.state = State::Refused(error);
            }
            Outcome::Refused(_) => {}
            Outcome::Unconfirmed => {
                self.needs_write = true;
                self.state = State::Unconfirmed(write);
            }
            Outcome::ReadFailed => {
                self.needs_write = true;
                self.state = State::ReadFailed(write);
            }
        }
    }
}

impl Form<Option<Selection>> {
    fn title_locked(&self) -> bool {
        !matches!(self.state, State::Idle | State::Refused(_))
    }

    // The effort menu replaces the entire selection. A callback from an
    // older menu must never restore a cleared model or change accounts.
    fn replace_title(
        &mut self,
        expected: &Option<Selection>,
        next: Option<Selection>,
        send: impl FnOnce(Command) -> bool,
    ) {
        if self.title_locked() || &self.committed != expected {
            return;
        }
        self.edit(next);
        self.submit(false, send);
    }

    fn refresh_title(&mut self) -> Option<String> {
        // Refresh only reads. Never replay an earlier account selection.
        let write = match &self.state {
            State::Refused(_) => Write {
                id: id(),
                value: self.draft.clone()?,
                revision: self.revision,
            },
            State::Unconfirmed(write) | State::ReadFailed(write) => write.clone(),
            _ => return None,
        };
        let token = write.id.clone();
        self.state = State::Saving(write);
        Some(token)
    }
}

impl Saves {
    pub(super) fn title_choice(&self) -> (Option<Selection>, bool) {
        (self.title.committed.clone(), self.title.title_locked())
    }
}

impl Form<bool> {
    fn locked(&self) -> bool {
        matches!(self.state, State::Saving(_))
    }

    // Unlike a multi-field Transcript edit, a switch replaces the entire
    // setting. The ordinary lane has finished dispatching the earlier write.
    // Never replay an old opt-in as a side effect of selecting Off.
    fn choose(&mut self, next: bool, send: impl FnOnce(Command) -> bool) {
        if self.locked() {
            return;
        }
        if self.draft == Some(next) && matches!(self.state, State::Unconfirmed(_)) {
            self.submit(true, send);
            return;
        }
        self.state = State::Idle;
        self.edit(next);
        self.submit(false, send);
    }

    fn displayed(&self) -> bool {
        if self.key == "general.keepRunning"
            && matches!(self.state, State::Refused(_) | State::Unconfirmed(_))
        {
            self.committed
        } else {
            self.draft.unwrap_or(self.committed)
        }
    }
}

impl Preferences {
    pub(in crate::preferences) fn sync_saves(&mut self, settings: &SettingsSnapshot) {
        let saves = &mut self.general_state.saves;
        saves.title.sync(settings);
        saves.transcript.sync(settings);
        for form in &mut saves.choices {
            form.sync(settings);
        }
        for form in &mut saves.unattended {
            form.sync(settings);
        }
    }

    pub(in crate::preferences) fn transcript_draft(&self) -> Value {
        let form = &self.general_state.saves.transcript;
        json!(form.draft.unwrap_or(form.committed))
    }

    pub(in crate::preferences) fn transcript_error(&self) -> Option<&str> {
        self.general_state.saves.transcript.error()
    }

    pub(in crate::preferences) fn transcript_retry_label(&self) -> &'static str {
        if matches!(
            self.general_state.saves.transcript.state,
            State::ReadFailed(_)
        ) {
            "Refresh"
        } else {
            "Retry save"
        }
    }

    pub(in crate::preferences) fn unattended_error(&self) -> bool {
        self.general_state
            .saves
            .unattended
            .iter()
            .any(|f| f.error().is_some())
    }

    pub(in crate::preferences) fn saving_preferences(&self) -> bool {
        let saves = &self.general_state.saves;
        matches!(saves.title.state, State::Saving(_))
            || matches!(saves.transcript.state, State::Saving(_))
            || saves
                .choices
                .iter()
                .any(|f| matches!(f.state, State::Saving(_)))
            || saves
                .unattended
                .iter()
                .any(|f| matches!(f.state, State::Saving(_)))
    }

    pub(in crate::preferences) fn unattended_switch(
        &self,
        field: Unattended,
        title: &'static str,
        detail: &str,
        cx: &Context<Self>,
    ) -> Div {
        let form = &self.general_state.saves.unattended[field as usize];
        let toggle = self
            .switch(title, title, form.displayed())
            .disabled(form.locked())
            .on_change(cx.listener(move |this, enabled: &bool, _, cx| {
                let form = &mut this.general_state.saves.unattended[field as usize];
                form.choose(*enabled, |command| {
                    this.submissions
                        .read(cx)
                        .local(Purpose::Preferences, command, None)
                });
                cx.notify();
            }));
        let row = self.row(title, detail, toggle, cx);
        #[cfg(feature = "driver")]
        let row = match field {
            Unattended::Continue => row.key_context("DriverContinue"),
            Unattended::ResumeLimited => row.key_context("DriverResume"),
            Unattended::KeepRunning => row,
        };
        row
    }

    // Keep the failed choice and direction next to its own action, outside
    // the settings scroller. No retry can submit another field.
    pub(in crate::preferences) fn unattended_feedback(
        &self,
        padding: f32,
        cx: &Context<Self>,
    ) -> Div {
        let mut footer = div().flex().flex_col().flex_shrink_0().px(px(padding));
        for (index, form) in self.general_state.saves.unattended.iter().enumerate() {
            let (Some(error), Some(target)) = (form.error(), form.draft) else {
                continue;
            };
            let revision = form.revision;
            let title = match form.key {
                "general.autoContinue" => "Continue interrupted turns",
                "general.autoResumeLimited" => "Resume after usage limits",
                _ => "Keep sessions running",
            };
            let label = if matches!(form.state, State::ReadFailed(_)) {
                "Refresh"
            } else if target {
                "Retry turning on"
            } else {
                "Retry turning off"
            };
            let retry = button(form.key, label, cx, move |this, _, cx| {
                let form = &mut this.general_state.saves.unattended[index];
                if form.revision != revision || form.error().is_none() {
                    return;
                }
                if let Some(token) = form.retry_read() {
                    this.refresh_preference(token, cx);
                } else {
                    form.submit(true, |command| {
                        this.submissions
                            .read(cx)
                            .local(Purpose::Preferences, command, None)
                    });
                    cx.notify();
                }
            });
            #[cfg(feature = "driver")]
            let retry = retry.when(form.key == "general.autoContinue", |b| {
                b.key_context("DriverRetryContinue")
            });
            footer = footer.child(
                div()
                    .flex()
                    .w_full()
                    .items_center()
                    .gap_2()
                    .py_2()
                    .child(
                        self.error(format!("{title}. {error}"), cx)
                            .min_w_0()
                            .flex_1(),
                    )
                    .child(retry),
            );
        }
        footer
    }

    #[cfg(feature = "driver")]
    pub fn unattended_evidence(&self) -> Value {
        let fields = &self.general_state.saves.unattended;
        let evidence = |field: Unattended| {
            let form = &fields[field as usize];
            json!({
                "selected": form.displayed(),
                "saved": self.value(form.key) == true,
                "error": form.error().is_some(),
                "busy": form.locked(),
            })
        };
        json!({
            "continuation": evidence(Unattended::Continue),
            "resume": evidence(Unattended::ResumeLimited),
        })
    }

    pub(in crate::preferences) fn edit_transcript(&mut self, value: Value, cx: &mut Context<Self>) {
        self.general_state
            .saves
            .transcript
            .edit(Detail::from_setting(Some(&value)));
        self.submit_transcript(false, cx);
    }

    pub(in crate::preferences) fn retry_transcript(&mut self, cx: &mut Context<Self>) {
        if let Some(token) = self.general_state.saves.transcript.retry_read() {
            self.refresh_preference(token, cx);
        } else {
            self.submit_transcript(true, cx);
        }
    }

    fn submit_transcript(&mut self, retry: bool, cx: &mut Context<Self>) {
        self.general_state
            .saves
            .transcript
            .submit(retry, |command| {
                self.submissions
                    .read(cx)
                    .local(Purpose::Preferences, command, None)
            });
        cx.notify();
    }

    pub(super) fn replace_title(
        &mut self,
        expected: &Option<Selection>,
        next: Option<Selection>,
        cx: &mut Context<Self>,
    ) {
        self.general_state
            .saves
            .title
            .replace_title(expected, next, |command| {
                self.submissions
                    .read(cx)
                    .local(Purpose::Preferences, command, None)
            });
        cx.notify();
    }

    pub(super) fn preference_receipt(
        &mut self,
        token: &str,
        result: &Result<CommandReceipt, String>,
        cx: &mut Context<Self>,
    ) -> bool {
        let saves = &self.general_state.saves;
        if !saves.title.sending(token)
            && !saves.transcript.sending(token)
            && !saves.choices.iter().any(|f| f.sending(token))
            && !saves.unattended.iter().any(|f| f.sending(token))
        {
            return false;
        }
        let outcome = match result {
            Ok(r) if r.command_id == token && r.accepted => {
                self.refresh_preference(token.to_owned(), cx);
                return true;
            }
            Ok(r) if r.command_id == token => Outcome::Refused(
                r.error
                    .clone()
                    .unwrap_or_else(|| "The change was declined.".into()),
            ),
            _ => Outcome::Unconfirmed,
        };
        self.finish_preference(token, outcome, cx);
        true
    }

    fn refresh_preference(&self, token: String, cx: &mut Context<Self>) {
        let engine = self.general_state.engine.clone();
        let read = tokio::task::spawn_blocking(move || engine.read_settings());
        cx.spawn(async move |this, cx| {
            let outcome = match read.await {
                Ok(Ok(snapshot)) => Outcome::Accepted(snapshot),
                _ => Outcome::ReadFailed,
            };
            let _ = this.update(cx, |this, cx| this.finish_preference(&token, outcome, cx));
        })
        .detach();
        cx.notify();
    }

    fn finish_preference(&mut self, token: &str, outcome: Outcome, cx: &mut Context<Self>) {
        let saves = &mut self.general_state.saves;
        if saves.title.sending(token) {
            saves.title.finish(token, outcome);
            cx.notify();
        } else if saves.transcript.sending(token) {
            saves.transcript.finish(token, outcome);
            self.submit_transcript(false, cx);
        } else if let Some(form) = saves.choices.iter_mut().find(|f| f.sending(token)) {
            form.finish_choice(token, outcome, |command| {
                self.submissions
                    .read(cx)
                    .local(Purpose::Preferences, command, None)
            });
            cx.notify();
        } else if let Some(form) = saves.unattended.iter_mut().find(|f| f.sending(token)) {
            // Only the selected switch can initiate its next write.
            form.finish(token, outcome);
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests;
