//! A local handoff is clipboard text only. Never interpolate the configured executable.
use super::*;
use bytebite_code_contracts::SessionControl;

#[derive(Clone, PartialEq)]
struct Export {
    panel: Uuid,
    session: String,
    instance: String,
    project: Option<String>,
    command: String,
    folder: String,
    profile: &'static str,
    home: Option<String>,
    automatic: bool,
    refresh: bool,
}

fn simple_path(path: &str) -> bool {
    use icu_properties::{
        CodePointMapData,
        props::{GeneralCategory, GeneralCategoryGroup as Group},
    };

    let categories = CodePointMapData::<GeneralCategory>::new();
    let allowed = Group::Letter.union(Group::Mark).union(Group::Number);
    path.starts_with('/')
        && path.len() > 1
        && path
            .chars()
            .all(|c| " _./@+-".contains(c) || allowed.contains(categories.get(c)))
}

fn handoff(control: &SessionControl, mac: bool, panel: Uuid) -> Option<Export> {
    let s = &control.summary;
    if s.id != control.session_id
        || s.remote_fork.is_some()
        || control.has_background_tasks == Some(true)
        || !control.pending_requests.is_empty()
        || s.pending_requests != 0
        || control
            .latest_turn
            .as_ref()
            .is_some_and(|t| t.status.is_active())
        || s.latest_turn_status.is_active()
        || !s.queue.entries.is_empty()
        || s.running_delegated_tasks.unwrap_or_default() != 0
        || s.limit
            .as_ref()
            .is_some_and(|l| l.auto_resume_at_ms.is_some())
    {
        return None;
    }
    let reference = s.provider_conversation_reference.as_deref().or_else(|| {
        s.external_origin
            .as_ref()
            .map(|o| o.conversation_id.as_str())
    })?;
    // parse_str also accepts compact IDs, braced GUIDs and URNs.
    if reference.len() != 36 || Uuid::parse_str(reference).is_err() {
        return None;
    }
    let (verb, profile) = match s.provider.as_str() {
        "Claude" => ("claude --resume", "CLAUDE_CONFIG_DIR"),
        "Codex" => ("codex resume", "CODEX_HOME"),
        _ => return None,
    };
    let folder = &s.workspace;
    let home = s
        .provider_config_home
        .as_ref()
        .and_then(|p| p.to_str())
        .filter(|p| !p.is_empty());
    let mut command = format!("{verb} {reference}");
    let automatic = home.filter(|path| mac && simple_path(path) && simple_path(folder));
    if let Some(path) = automatic {
        command = format!("(cd -P '{folder}' && test -d '{path}' && {profile}='{path}' {command})");
    }
    Some(Export {
        panel,
        session: s.id.clone(),
        instance: s.provider_instance.clone(),
        project: s.project_id.clone(),
        command,
        folder: folder.clone(),
        profile,
        home: home.map(str::to_owned),
        automatic: automatic.is_some(),
        refresh: !control.runtime_present
            && s.project_id.as_ref().is_some_and(|id| !id.is_empty())
            && home.is_some()
            && s.archive.is_none()
            && s.limit.is_none()
            && s.worktree.is_none()
            && s.fork.is_none()
            && s.delegated_by.is_none()
            && s.latest_turn_status == TurnStatus::Completed,
    })
}

enum CopyNotice {
    Copied(&'static str),
    Manual(String),
}

#[derive(Default)]
pub(super) struct Feedback {
    copied: Option<(Export, CopyNotice)>,
    copying: Option<Task<()>>,
    checking: Option<Task<()>>,
    result: Option<(Export, Result<u32, String>)>,
}

impl Desktop {
    fn export_target(&self, cx: &App) -> Option<Export> {
        let state = self.valid_details(cx)?;
        let tab = self.tab(state.key, cx)?;
        let control = tab.control()?;
        if !self.submissions.read(cx).online
            || self.state(cx).covered()
            || self.closing()
            || self.state(cx).switching_peer
            || self.model.read(cx).storage_unavailable()
            || tab.sending.is_some()
            || tab.uncertain
            || tab.opening.is_some()
            || tab.loading.behind
            || tab.archive.is_some()
            || control.epoch != state.epoch
            || &control.summary != self.summary(state.key, cx)?
            || !state.agents_idle
            || !state.tasks.ready()
            || state.tasks.failed()
            || state
                .tasks
                .headers()
                .iter()
                .any(|task| task.state.is_live())
        {
            return None;
        }
        handoff(control, cfg!(target_os = "macos"), state.panel)
    }

    fn check_messages(&mut self, target: &Export, cx: &mut Cx) {
        if !target.refresh || self.export_target(cx).as_ref() != Some(target) {
            return;
        }
        let Some(state) = self.details.as_mut() else {
            return;
        };
        if state.export.checking.is_some() {
            return;
        }
        state.export.result = None;
        let target = target.clone();
        let engine = self.host.workspace.clone();
        state.export.checking = Some(cx.spawn(async move |this, cx| {
            let session = target.session.clone();
            let result = external::update_history(
                || {
                    this.update(cx, |s, cx| s.export_target(cx).as_ref() == Some(&target))
                        .unwrap_or(false)
                },
                move |cancelled| {
                    engine.refresh_external_session_until_cancelled(&session, cancelled)
                },
                "History check unconfirmed. Check the session before trying again.",
            )
            .await;
            let _ = this.update(cx, |s, cx| {
                if let Some(state) = s.details.as_mut().filter(|v| v.panel == target.panel) {
                    state.export.checking = None;
                    state.export.result = Some((target, result));
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    fn copy_export(&mut self, expected: &Export, label: &'static str, text: &str, cx: &mut Cx) {
        if self.export_target(cx).as_ref() != Some(expected) {
            return;
        }
        let Some(state) = self.details.as_mut() else {
            return;
        };
        // GPUI writes have no result. Verify just this explicit copy. The
        // isolated driver must never read or replace the system clipboard.
        let read = if cfg!(feature = "driver") {
            Task::ready(Ok(None))
        } else {
            crate::clipboard::write(text.to_owned(), cx);
            cx.read_from_clipboard_async()
        };
        let target = expected.clone();
        let text = text.to_owned();
        state.export.copied = None;
        state.export.copying = Some(cx.spawn(async move |this, cx| {
            let outcome = match tokio::time::timeout(Duration::from_secs(2), read).await {
                Ok(Ok(Some(item))) if matches!(item.entries(), [ClipboardEntry::String(value)] if value.text() == &text) => CopyNotice::Copied(label),
                _ => CopyNotice::Manual(text),
            };
            let _ = this.update(cx, |s, cx| {
                if let Some(state) = s.details.as_mut().filter(|v| v.panel == target.panel) {
                    state.export.copied = Some((target, outcome));
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn export_state(&self, cx: &App) -> Option<(bool, bool, Option<u32>)> {
        let target = self.export_target(cx)?;
        let feedback = &self.details.as_ref()?.export;
        let manual =
            matches!(&feedback.copied, Some((last, CopyNotice::Manual(_))) if *last == target);
        let added = feedback
            .result
            .as_ref()
            .filter(|(last, _)| *last == target)
            .and_then(|(_, result)| result.as_ref().ok().copied());
        Some((target.refresh, manual, added))
    }

    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn export_command_digest(&self, cx: &App) -> Option<String> {
        use sha2::{Digest, Sha256};
        let (last, CopyNotice::Manual(text)) = self.details.as_ref()?.export.copied.as_ref()?
        else {
            return None;
        };
        (last == &self.export_target(cx)?).then(|| format!("{:x}", Sha256::digest(text.as_bytes())))
    }

    pub(super) fn detail_export(&self, state: &State, p: Palette, cx: &Cx) -> Option<Div> {
        let target = self.export_target(cx)?;
        let feedback = &state.export;
        let copy = |label: &'static str, text: &str| {
            let expected = target.clone();
            let text = text.to_owned();
            let title = format!("Copy {label}");
            action(
                format!("export-{label}"),
                title.clone(),
                p,
                cx,
                move |s, _, cx| s.copy_export(&expected, label, &text, cx),
            )
            .px(px(8.))
            .child(mark("copy", 16., p.muted))
            .child(title)
        };
        let command = copy("resume command", &target.command);
        #[cfg(feature = "driver")]
        let command = command.relative().child(acceptance::control_target(
            state.key,
            acceptance::Control::ExportCommand,
        ));
        let mut view = column()
            .flex_shrink_0()
            .child(heading("Export session", p))
            .child(command);
        if !target.automatic {
            view = view.child(copy("working folder", &target.folder));
            if let Some(home) = &target.home {
                view = view.child(copy(target.profile, home));
            }
        }
        let note = |text: String| caption(text, p).px(px(8.)).py(px(4.));
        let copied = feedback
            .copied
            .as_ref()
            .filter(|(last, _)| last == &target)
            .map(|(_, notice)| notice);
        let mut guidance = match copied {
            Some(CopyNotice::Copied(label)) => format!("Copied {label}. "),
            Some(CopyNotice::Manual(_)) => {
                "Copy could not be confirmed. Select the text below. ".to_owned()
            }
            None => String::new(),
        };
        guidance.push_str(if target.automatic {
            "Quit ByteBite, then paste the command into Terminal."
        } else {
            "Quit ByteBite, then run the command in the same folder and profile."
        });
        view = view.child(note(guidance));
        if let Some(CopyNotice::Manual(text)) = copied {
            view = view.child(div().px(px(8.)).py(px(4.)).text_size(px(12.)).child(
                gpui_base::SelectableText::new("export-manual", text.clone()).in_paint_order(),
            ));
        }
        if target.home.is_none() {
            view = view.child(
                note("Profile folder unknown. Check the original profile before resuming.".into())
                    .text_color(p.warning),
            );
        }
        if target.refresh {
            if feedback.checking.is_some() {
                view = view.child(line().text_color(p.muted).child("Checking history…"));
            } else {
                let expected = target.clone();
                let label = "Check for new messages";
                let check = action("export-check", label, p, cx, move |s, _, cx| {
                    s.check_messages(&expected, cx)
                })
                .px(px(8.))
                .child(mark("rotate-cw", 16., p.muted))
                .child(label);
                #[cfg(feature = "driver")]
                let check = check.relative().child(acceptance::control_target(
                    state.key,
                    acceptance::Control::HistoryCheck,
                ));
                view = view.child(check);
            }
            if let Some((last, result)) = &feedback.result
                && last == &target
            {
                view = view.child(match result {
                    Ok(0) => note("No new messages.".into()),
                    Ok(1) => note("Added 1 new message.".into()),
                    Ok(n) => note(format!("Added {n} new messages.")),
                    Err(error) => note(error.clone()).text_color(p.warning),
                });
            }
        }
        Some(view)
    }
}

#[cfg(test)]
mod tests {
    use super::{SessionControl, Uuid};
    fn handoff(control: &SessionControl, mac: bool) -> Option<super::Export> {
        super::handoff(control, mac, Uuid::nil())
    }
    use serde_json::json;

    const ID: &str = "ABCD0123-4567-89AB-CDEF-0123456789ab";
    fn control() -> SessionControl {
        serde_json::from_value(json!({
            "epoch":"engine","sequence":2,"sessionId":"local","runtimePresent":false,"pendingRequests":[],
            "summary":{
                "id":"local","title":"Chat","workspace":"/Users/Berk Ç/one","provider":"Codex","providerInstance":"untrusted; command",
                "projectId":"project","providerConfigHome":"/Users/Berk Ç/.codex",
                "externalOrigin":{"conversationId":ID,"revision":"rev","resumable":true},
                "createdAtMs":0,"lastActivityAtMs":1,"latestTurnStatus":"completed",
                "latestModelSelection":{"provider":"Codex","model":"test"},"pendingRequests":0
            }
        })).unwrap()
    }

    #[test]
    fn only_native_hyphenated_ids_and_fixed_verbs_can_reach_the_clipboard() {
        let mut c = control();
        assert_eq!(
            handoff(&c, false).unwrap().command,
            format!("codex resume {ID}")
        );
        c.summary.provider = "Claude".into();
        // An enclosing Unicode mark is permitted outside the Latin combining block.
        c.summary.workspace.push('\u{20dd}');
        assert_eq!(
            handoff(&c, true).unwrap().command,
            format!(
                "(cd -P '/Users/Berk Ç/one\u{20dd}' && test -d '/Users/Berk Ç/.codex' && CLAUDE_CONFIG_DIR='/Users/Berk Ç/.codex' claude --resume {ID})"
            )
        );
        for value in [
            format!("{ID}\n"),
            format!("{ID};echo hi"),
            ID.replace('-', ""),
            format!("{{{ID}}}"),
            ID.replace('A', "x"),
            String::new(),
        ] {
            c.summary.provider_conversation_reference = Some(value);
            assert!(handoff(&c, true).is_none());
        }
        c.summary.provider_conversation_reference = Some(ID.into());
        c.summary.provider = "Other".into();
        assert!(handoff(&c, false).is_none());
    }

    #[test]
    fn unsafe_folders_on_either_side_require_manual_setup() {
        for path in [
            "../profile",
            "/tmp/a'b",
            "/tmp/$HOME",
            "/tmp/\ncmd",
            "/tmp/\u{2028}",
            "/tmp/$(echo bad)",
            "/tmp/;bad",
            "/tmp/Ⓐ", // Alphabetic symbol, outside the allowed letters, marks and numbers.
            "/tmp/\\bad",
        ] {
            let mut workspace = control();
            workspace.summary.workspace = path.into();
            let mut home = control();
            home.summary.provider_config_home = Some(path.into());
            for c in [workspace, home] {
                let target = handoff(&c, true).unwrap();
                assert!(!target.automatic);
                assert_eq!(target.command, format!("codex resume {ID}"));
            }
        }
    }

    #[test]
    fn attached_clients_can_copy_but_cannot_scan_and_busy_sessions_cannot_export() {
        let mut c = control();
        assert!(handoff(&c, true).unwrap().refresh);
        c.runtime_present = true;
        assert!(!handoff(&c, true).unwrap().refresh);
        c.runtime_present = false;
        c.summary.provider_config_home = None;
        let export = handoff(&c, true).unwrap();
        assert!(!export.refresh && !export.automatic);
        for patch in [
            json!({"queue":{"paused":false,"entries":[{"id":"q","text":"later",
                 "modelSelection":{"provider":"Codex","model":"test"},"runtimeMode":"default"}]}}),
            json!({"latestTurnStatus":"working"}),
            json!({"latestTurnStatus":"stopping"}),
            json!({"remoteFork":{"bound":true,"available":true}}),
            json!({"runningDelegatedTasks":1}),
            json!({"pendingRequests":1}),
            json!({"limit":{"turnId":"turn","autoResumeAtMs":1000}}),
        ] {
            let mut summary = serde_json::to_value(&c.summary).unwrap();
            summary
                .as_object_mut()
                .unwrap()
                .extend(patch.as_object().unwrap().clone());
            let mut busy = c.clone();
            busy.summary = serde_json::from_value(summary).unwrap();
            assert!(handoff(&busy, true).is_none());
        }
        c.has_background_tasks = Some(true);
        assert!(handoff(&c, true).is_none());
    }
}
