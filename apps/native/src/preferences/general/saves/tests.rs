use super::{
    Choice, Command, Detail, Form, Outcome, SESSION_VIEW_SETTING_KEY, Saves, Setting,
    SettingsSnapshot, State, Unattended, Value, json,
};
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

fn submit<T: Copy + Eq + serde::Serialize>(form: &mut Form<T>, retry: bool) -> (String, Value) {
    let expected_key = form.key;
    let mut sent = None;
    form.submit(retry, |command| {
        let Command::SaveSetting {
            command_id,
            setting,
        } = command
        else {
            panic!("expected a settings edit");
        };
        assert_eq!(setting.key, expected_key);
        sent = Some((command_id, setting.value));
        true
    });
    sent.expect("expected a submitted edit")
}

#[test]
fn an_unconfirmed_opt_in_can_be_turned_off_even_before_the_setting_event() {
    for stale in [false, true] {
        let mut saves = Saves::default();
        let form = &mut saves.unattended[Unattended::Continue as usize];
        form.edit(true);
        let (old, _) = submit(form, false);
        form.finish(&old, Outcome::Unconfirmed);
        if !stale {
            form.sync(&SettingsSnapshot {
                sequence: 4,
                settings: vec![Setting {
                    key: form.key.into(),
                    value: json!(true),
                }],
            });
        }
        let mut sent = None;
        form.choose(false, |command| {
            sent = Some(command);
            true
        });
        let Some(Command::SaveSetting {
            command_id,
            setting,
        }) = sent
        else {
            panic!("expected a correction")
        };
        assert_ne!(old, command_id);
        assert_eq!(setting.key, form.key);
        assert_eq!(setting.value, json!(false));
        form.finish(&old, Outcome::Refused("stale".into()));
        assert!(form.sending(&command_id));
    }
}

#[test]
fn acceptance_with_a_failed_read_only_retries_the_read() {
    let mut saves = Saves::default();
    let form = &mut saves.unattended[Unattended::ResumeLimited as usize];
    form.edit(true);
    let (id, _) = submit(form, false);
    form.finish(&id, Outcome::ReadFailed);
    form.submit(true, |_| panic!("an acknowledged write must not be resent"));
    assert_eq!(form.retry_read().as_deref(), Some(id.as_str()));
    form.finish(
        &id,
        Outcome::Accepted(SettingsSnapshot {
            sequence: 7,
            settings: vec![Setting {
                key: form.key.into(),
                value: json!(true),
            }],
        }),
    );
    assert!(form.committed && form.draft.is_none() && form.error().is_none());
}

#[test]
fn retry_only_resolves_the_selected_unattended_choice() {
    let mut saves = Saves::default();
    let continuation = &mut saves.unattended[Unattended::Continue as usize];
    assert_eq!(continuation.key, "general.autoContinue");
    continuation.edit(true);
    let sent = submit(continuation, false);
    continuation.finish(&sent.0, Outcome::Unconfirmed);
    assert!(!continuation.locked() && continuation.displayed());
    assert!(!continuation.committed);
    continuation.submit(false, |_| panic!("wait for explicit Retry"));

    let resume = &mut saves.unattended[Unattended::ResumeLimited as usize];
    assert_eq!(resume.key, "general.autoResumeLimited");
    resume.edit(true);
    let refused = submit(resume, false);
    resume.finish(&refused.0, Outcome::Refused("Busy".into()));
    assert!(resume.displayed() && !resume.committed);
    let retried = submit(resume, true);
    assert_ne!(refused.0, retried.0);
    assert_eq!(retried.1, json!(true));
    let snapshot = SettingsSnapshot {
        sequence: 5,
        settings: vec![Setting {
            key: resume.key.into(),
            value: retried.1,
        }],
    };
    resume.finish(&retried.0, Outcome::Accepted(snapshot.clone()));
    assert!(resume.committed && resume.error().is_none());

    let continuation = &mut saves.unattended[Unattended::Continue as usize];
    continuation.sync(&snapshot);
    assert!(continuation.error().is_some() && !continuation.committed);
    assert_eq!(submit(continuation, true), sent);
}

#[test]
fn refused_keep_running_shows_the_saved_choice_but_retries_the_requested_one() {
    let mut saves = Saves::default();
    let form = &mut saves.unattended[Unattended::KeepRunning as usize];
    assert_eq!(form.key, "general.keepRunning");
    assert!(form.displayed());
    form.edit(false);
    let first = submit(form, false);
    form.finish(&first.0, Outcome::Refused("Busy".into()));
    assert!(form.displayed());
    let retry = submit(form, true);
    assert_ne!(first.0, retry.0);
    assert_eq!(retry.1, json!(false));
    form.finish(&retry.0, Outcome::Unconfirmed);
    assert!(form.displayed());
    assert_eq!(submit(form, true), retry);
}

#[test]
fn refused_transcript_survives_unrelated_settings_and_retries_with_a_new_id() {
    let mut form = Saves::default().transcript;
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

#[test]
fn lost_receipt_replays_before_new_edits_and_a_late_read_cannot_replace_the_stream() {
    let mut form = Saves::default().transcript;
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

fn choose(form: &mut Form<&'static str>, value: &'static str) -> Command {
    let mut command = None;
    form.select(value, |sent| {
        command = Some(sent);
        true
    });
    command.expect("expected a choice")
}

#[test]
fn a_lower_permission_supersedes_full_access_even_if_its_receipt_is_lost() {
    for pending in [false, true] {
        let mut form = Choice::Permissions.form();
        form.sync(&SettingsSnapshot {
            sequence: 1,
            settings: vec![Setting {
                key: form.key.into(),
                value: json!("auto-accept-edits"),
            }],
        });
        assert_eq!(form.committed, "approval-required");
        let high = choose(&mut form, "full-access");
        let revision = form.revision;
        let correction = if pending {
            form.select("approval-required", |_| {
                panic!("wait for the previous command")
            });
            let mut next = None;
            form.finish_choice(high.id(), Outcome::Unconfirmed, |command| {
                next = Some(command);
                true
            });
            next.expect("expected a correction")
        } else {
            form.finish_choice(high.id(), Outcome::Unconfirmed, |_| {
                panic!("no automatic replay")
            });
            choose(&mut form, "approval-required")
        };
        let Command::SaveSetting {
            command_id,
            setting,
        } = correction
        else {
            panic!("expected Ask")
        };
        assert_ne!(command_id, high.id());
        assert_eq!(setting.key, "general.defaultRuntimeMode");
        assert_eq!(setting.value, json!("approval-required"));
        form.finish(&command_id, Outcome::Refused("Busy".into()));
        assert!(
            form.retry_choice(revision, "full-access", |_| panic!("stale retry"))
                .is_none()
        );
        assert_eq!(form.draft, Some("approval-required"));
        let (fresh, value) = submit(&mut form, true);
        assert_ne!(fresh, command_id);
        assert_eq!(value, json!("approval-required"));
    }
}

#[test]
fn provider_default_clears_the_key_and_refresh_never_rewrites_it() {
    let mut form = Choice::Permissions.form();
    form.sync(&SettingsSnapshot {
        sequence: 2,
        settings: vec![Setting {
            key: form.key.into(),
            value: json!("full-access"),
        }],
    });
    let Command::ClearSetting { command_id, key } = choose(&mut form, "provider") else {
        panic!("expected the provider default to clear the key")
    };
    assert_eq!(key, "general.defaultRuntimeMode");
    form.finish(&command_id, Outcome::Unconfirmed);
    assert_eq!(form.committed, "full-access");
    let mut replay = None;
    let revision = form.revision;
    assert!(
        form.retry_choice(revision, "provider", |command| {
            replay = Some(command);
            true
        })
        .is_none()
    );
    assert!(
        matches!(replay, Some(Command::ClearSetting { command_id: id, key: name }) if id == command_id && name == key)
    );
    form.finish(&command_id, Outcome::ReadFailed);
    let token = form.retry_choice(revision, "provider", |_| panic!("refresh is read-only"));
    assert_eq!(token.as_deref(), Some(command_id.as_str()));
    form.finish_choice(
        &command_id,
        Outcome::Accepted(SettingsSnapshot {
            sequence: 3,
            settings: vec![],
        }),
        |_| panic!("no further commands"),
    );
    assert_eq!(form.committed, "provider");
    assert!(form.draft.is_none() && form.error().is_none());
}

#[test]
fn an_unknown_editor_and_a_refused_replacement_survive_an_unrelated_save() {
    let mut saves = Saves::default();
    let editor = &mut saves.choices[Choice::Editor as usize];
    let mut settings = SettingsSnapshot {
        sequence: 1,
        settings: vec![Setting {
            key: "editor".into(),
            value: json!("other-editor"),
        }],
    };
    editor.sync(&settings);
    assert_eq!(editor.committed, "");
    let sent = choose(editor, "cursor");
    editor.finish(sent.id(), Outcome::Refused("Busy".into()));
    settings.sequence += 1;
    settings.settings.push(Setting {
        key: "general.fileLinkTarget".into(),
        value: json!("editor"),
    });
    editor.sync(&settings);
    assert_eq!(editor.committed, "");
    assert_eq!(editor.draft, Some("cursor"));
    assert!(editor.error().is_some());
    let mut retry = None;
    assert!(
        editor
            .retry_choice(editor.revision, "cursor", |command| {
                retry = Some(command);
                true
            })
            .is_none()
    );
    let Some(Command::SaveSetting {
        command_id,
        setting,
    }) = retry
    else {
        panic!("expected an editor retry")
    };
    assert_ne!(command_id, sent.id());
    assert_eq!(setting.key, "editor");
    assert_eq!(setting.value, json!("cursor"));
}

#[test]
fn an_old_effort_menu_cannot_restore_a_cleared_title_model() {
    let old = Some(super::Selection {
        provider_instance: "work".into(),
        model: "m".into(),
        effort: Some("low".into()),
    });
    let previous = SettingsSnapshot {
        sequence: 4,
        settings: vec![Setting {
            key: super::TITLE.into(),
            value: json!(old),
        }],
    };
    for lost in [false, true] {
        let mut saves = Saves::default();
        saves.title.sync(&previous);
        let mut sent = None;
        saves.title.replace_title(&old, None, |command| {
            sent = Some(command);
            true
        });
        let Some(Command::ClearSetting { command_id, key }) = sent else {
            panic!("clearing titles must remove the key")
        };
        assert_eq!(key, super::TITLE);
        let stale_effort = |saves: &mut Saves| {
            let mut next = old.clone().unwrap();
            next.effort = Some("high".into());
            saves
                .title
                .replace_title(&old, Some(next), |_| panic!("stale model was submitted"));
        };
        stale_effort(&mut saves);
        if lost {
            saves.title.finish(&command_id, Outcome::Unconfirmed);
            stale_effort(&mut saves);
            assert_eq!(saves.title.refresh_title(), Some(command_id.clone()));
        }
        saves.title.finish(&command_id, Outcome::ReadFailed);
        assert!(saves.title_choice().1);
        stale_effort(&mut saves);
        assert_eq!(saves.title.refresh_title(), Some(command_id.clone()));
        saves.title.finish(
            &command_id,
            Outcome::Accepted(SettingsSnapshot {
                sequence: 5,
                settings: vec![],
            }),
        );
        saves.title.sync(&previous);
        assert_eq!(saves.title_choice(), (None, false));
        stale_effort(&mut saves);
        let mut sent = None;
        saves.title.replace_title(&None, old.clone(), |command| {
            sent = Some(command);
            true
        });
        assert!(
            matches!(sent, Some(Command::SaveSetting { setting, .. }) if setting.value == json!(old))
        );
    }
}
