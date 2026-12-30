//! The Transcript form edits one typed setting. Only the engine stream updates
//! the conversation. A read after acceptance also covers a no-op with no event.
use super::*;
use bytebite_code_contracts::{SESSION_VIEW_SETTING_KEY, SessionViewPreferences as Detail};

#[derive(Clone)]
struct Write {
    id: String,
    value: Detail,
    revision: u64,
}

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Saving(Write),
    Refused(String),
    Unconfirmed(Write),
}

#[derive(Default)]
pub(super) struct Transcript {
    sequence: Option<u32>,
    committed: Detail,
    draft: Option<Detail>,
    revision: u64,
    state: State,
}

enum Outcome {
    Accepted(SettingsSnapshot),
    Refused(String),
    Unconfirmed,
}

impl Transcript {
    fn sync(&mut self, snapshot: &SettingsSnapshot) {
        if self.sequence.is_some_and(|seq| seq >= snapshot.sequence) {
            return;
        }
        self.sequence = Some(snapshot.sequence);
        self.committed = Detail::from_setting(
            snapshot
                .settings
                .iter()
                .find(|s| s.key == SESSION_VIEW_SETTING_KEY)
                .map(|s| &s.value),
        );
    }

    fn edit(&mut self, value: Detail) {
        self.revision += 1;
        self.draft = Some(value);
        if matches!(self.state, State::Refused(_)) {
            self.state = State::Idle;
        }
    }

    fn sending(&self, token: &str) -> bool {
        matches!(&self.state, State::Saving(write) if write.id == token)
    }

    fn submit(&mut self, retry: bool, send: impl FnOnce(Command) -> bool) {
        let Some(value) = self.draft else { return };
        let replay = matches!(self.state, State::Unconfirmed(_));
        let write = match &self.state {
            State::Saving(_) => return,
            State::Unconfirmed(_) | State::Refused(_) if !retry => return,
            State::Unconfirmed(write) => write.clone(),
            _ if value == self.committed => {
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
        let sent = send(Command::SaveSetting {
            command_id: write.id.clone(),
            setting: Setting {
                key: SESSION_VIEW_SETTING_KEY.into(),
                value: json!(write.value),
            },
        });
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
                self.sync(&snapshot);
                if self.revision == write.revision {
                    self.draft = None;
                }
            }
            Outcome::Refused(error) if self.revision == write.revision => {
                self.state = State::Refused(error);
            }
            Outcome::Refused(_) => {}
            Outcome::Unconfirmed => self.state = State::Unconfirmed(write),
        }
    }
}

impl Preferences {
    pub(in crate::preferences) fn sync_transcript(&mut self, settings: &SettingsSnapshot) {
        self.general_state.transcript.sync(settings);
    }

    pub(in crate::preferences) fn transcript_draft(&self) -> Value {
        let form = &self.general_state.transcript;
        json!(form.draft.unwrap_or(form.committed))
    }

    pub(in crate::preferences) fn transcript_error(&self) -> Option<&str> {
        match &self.general_state.transcript.state {
            State::Refused(error) => Some(error),
            State::Unconfirmed(_) => Some("The last save could not be confirmed."),
            _ => None,
        }
    }

    pub(in crate::preferences) fn saving_transcript(&self) -> bool {
        matches!(self.general_state.transcript.state, State::Saving(_))
    }

    pub(in crate::preferences) fn edit_transcript(&mut self, value: Value, cx: &mut Context<Self>) {
        self.general_state
            .transcript
            .edit(Detail::from_setting(Some(&value)));
        self.submit_transcript(false, cx);
    }

    pub(in crate::preferences) fn retry_transcript(&mut self, cx: &mut Context<Self>) {
        self.submit_transcript(true, cx);
    }

    fn submit_transcript(&mut self, retry: bool, cx: &mut Context<Self>) {
        self.general_state
            .transcript
            .submit(retry, |command| self.dispatch.send(command));
        cx.notify();
    }

    pub(super) fn transcript_receipt(
        &mut self,
        token: &str,
        result: &Result<CommandReceipt, String>,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.general_state.transcript.sending(token) {
            return false;
        }
        let outcome = match result {
            Ok(r) if r.command_id == token && r.accepted => {
                let engine = self.general_state.engine.clone();
                let token = token.to_owned();
                let read = tokio::task::spawn_blocking(move || engine.read_settings());
                cx.spawn(async move |this, cx| {
                    let outcome = match read.await {
                        Ok(Ok(snapshot)) => Outcome::Accepted(snapshot),
                        _ => Outcome::Unconfirmed,
                    };
                    let _ = this.update(cx, |this, cx| {
                        this.general_state.transcript.finish(&token, outcome);
                        this.submit_transcript(false, cx);
                    });
                })
                .detach();
                return true;
            }
            Ok(r) if r.command_id == token => Outcome::Refused(
                r.error
                    .clone()
                    .unwrap_or_else(|| "The change was declined.".into()),
            ),
            _ => Outcome::Unconfirmed,
        };
        self.general_state.transcript.finish(token, outcome);
        self.submit_transcript(false, cx);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::{ReasoningDetail, ToolDetail};

    fn snapshot(sequence: u32, value: Detail) -> SettingsSnapshot {
        SettingsSnapshot {
            sequence,
            settings: vec![Setting {
                key: SESSION_VIEW_SETTING_KEY.into(),
                value: json!(value),
            }],
        }
    }

    fn submit(form: &mut Transcript, retry: bool) -> (String, Value) {
        let mut sent = None;
        form.submit(retry, |command| {
            let Command::SaveSetting {
                command_id,
                setting,
            } = command
            else {
                panic!("expected a settings edit");
            };
            assert_eq!(setting.key, SESSION_VIEW_SETTING_KEY);
            sent = Some((command_id, setting.value));
            true
        });
        sent.expect("expected a submitted edit")
    }

    #[::core::prelude::v1::test]
    fn refused_transcript_survives_unrelated_settings_and_retries_with_a_new_id() {
        let mut form = Transcript::default();
        let edited = Detail {
            reasoning: ReasoningDetail::Hidden,
            ..Detail::default()
        };
        form.edit(edited);
        let (first, value) = submit(&mut form, false);
        form.finish(&first, Outcome::Refused("Busy".into()));
        form.sync(&SettingsSnapshot {
            sequence: 5,
            settings: vec![Setting {
                key: "editor".into(),
                value: json!("cursor"),
            }],
        });
        assert_eq!(form.draft, Some(edited));
        assert_eq!(form.committed, Detail::default());
        form.submit(false, |_| panic!("a refusal needs a new edit or Retry"));
        let (second, retried) = submit(&mut form, true);
        assert_ne!(second, first);
        assert_eq!(retried, value);
        form.finish(&second, Outcome::Refused("Busy".into()));
        form.edit(Detail::default());
        form.submit(false, |_| {
            panic!("reverting must clear the error without writing")
        });
        assert!(matches!(form.state, State::Idle));
        assert_eq!(form.draft, None);
    }

    #[::core::prelude::v1::test]
    fn lost_receipt_replays_before_new_edits_and_a_late_read_cannot_replace_the_stream() {
        let mut form = Transcript::default();
        let first = Detail {
            reasoning: ReasoningDetail::Open,
            ..Detail::default()
        };
        form.edit(first);
        let sent = submit(&mut form, false);
        let mut second = form.draft.unwrap();
        second.tool_calls = ToolDetail::Open;
        form.edit(second);
        form.submit(false, |_| panic!("only one in-flight command"));
        form.finish(&sent.0, Outcome::Unconfirmed);
        form.submit(false, |_| panic!("wait for Retry"));
        form.submit(true, |_| false);
        assert_eq!(submit(&mut form, true), sent);
        form.finish(&sent.0, Outcome::Accepted(snapshot(6, first)));
        let (token, value) = submit(&mut form, false);
        assert_ne!(token, sent.0);
        assert_eq!(value, json!(second));
        form.sync(&snapshot(8, Detail::default()));
        form.finish(&token, Outcome::Accepted(snapshot(7, second)));
        assert_eq!(form.committed, Detail::default());
        assert_eq!(form.draft, None);
    }
}
