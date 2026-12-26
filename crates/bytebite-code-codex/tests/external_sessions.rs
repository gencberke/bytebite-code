//! The real provider adapters read disposable native histories. No CLI exists.
use bytebite_code_claude::ClaudeProvider;
use bytebite_code_codex::CodexProvider;
use bytebite_code_contracts::{Command, path_spelling};
use bytebite_code_engine::{Engine, ProviderRegistry};
use serde_json::json;
use std::{fs, path::Path, sync::Arc};

fn write(path: &Path, data: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, data).unwrap();
}

#[tokio::test]
async fn preview_binds_project_and_profile_without_starting_or_saving_a_session() {
    let dir = tempfile::tempdir().unwrap();
    let root = path_spelling::canonical(dir.path()).unwrap();
    let workspace = root.join("project");
    let other = root.join("unrelated");
    let codex = root.join("codex");
    let claude = root.join("claude");
    fs::create_dir(&workspace).unwrap();
    fs::create_dir(&other).unwrap();
    let rollouts = codex.join("sessions/2026/12/11");
    let metadata =
        |cwd: &Path, id: &str| json!({"type":"session_meta","payload":{"cwd":cwd,"id":id}});
    let prompt = json!({"type":"event_msg","payload":{"type":"user_message","message":"Investigate rendering\nprivate second line"}});
    let data = format!(
        "{}\n{}\n{prompt}\n",
        json!({"type":"session_meta","payload":{"id":"original"}}),
        json!({"type":"turn_context","payload":{"cwd":workspace}})
    );
    let original = rollouts.join("rollout-selected.jsonl");
    write(&original, &data);
    write(&rollouts.join("rollout-copy.jsonl"), &data);
    // A broken body in a foreign project never enters the decoder.
    write(
        &rollouts.join("rollout-foreign.jsonl"),
        &format!("{}\nnot json", metadata(&other, "unrelated")),
    );
    write(
        &rollouts.join("rollout-broken.jsonl"),
        &format!("{}\nnot json", metadata(&workspace, "broken")),
    );
    let claude_id = "4f607aed-bc67-4768-86b7-b598d6ed1cd6";
    let turn = json!({"type":"user","cwd":workspace,"sessionId":claude_id,"message":{"content":"Claude request"}});
    write(
        &claude.join(format!("projects/work/{claude_id}.jsonl")),
        &format!(
            "{turn}\n{}",
            json!({"type":"custom-title","customTitle":"Preserved title"})
        ),
    );

    let open = || {
        let mut registry = ProviderRegistry::new(
            "codex",
            Arc::new(CodexProvider::new(root.join("absent-codex")).with_home(codex.clone())),
        )
        .unwrap();
        registry
            .register(
                "claude",
                Arc::new(ClaudeProvider::new(root.join("absent-claude")).with_home(claude.clone())),
            )
            .unwrap();
        Engine::open_with_registry(workspace.clone(), registry, root.join("store"))
    };
    let engine = open();
    let project = engine
        .dispatch(Command::AddProject {
            command_id: "add project".into(),
            folder: workspace.to_str().unwrap().into(),
        })
        .project_id
        .unwrap();
    let before = engine.snapshot();
    let result = engine.preview_external_sessions(&project, "codex").unwrap();
    assert_eq!(
        (result.duplicates, result.skipped, result.partial),
        (1, 1, false)
    );
    assert_eq!(result.entries.len(), 1);
    let found = &result.entries[0];
    assert_eq!(found.conversation_id, "original");
    assert_eq!(found.title, "Investigate rendering");
    assert_eq!((found.messages, found.omitted), (1, 0));
    let second = engine
        .preview_external_sessions(&project, "claude")
        .unwrap();
    assert_eq!(second.entries.len(), 1);
    assert_eq!(second.entries[0].conversation_id, claude_id);
    assert_eq!(second.entries[0].title, "Preserved title");
    assert!(
        engine
            .preview_external_sessions("missing", "codex")
            .is_err()
    );
    assert!(
        engine
            .preview_external_sessions(&project, "missing")
            .is_err()
    );
    assert_eq!(engine.snapshot().sequence, before.sequence);
    assert!(engine.snapshot().sessions.is_empty());
    assert_eq!(fs::read_to_string(&original).unwrap(), data);
    engine.shutdown().await;
    drop(engine);
    let reopened = open();
    assert!(reopened.snapshot().sessions.is_empty());
    fs::remove_file(&original).unwrap();
    let fresh = reopened
        .preview_external_sessions(&project, "codex")
        .unwrap();
    assert_eq!((fresh.entries.len(), fresh.duplicates), (1, 0));
    assert_eq!(fresh.entries[0].conversation_id, "original");
    let local = reopened
        .import_external_session(&project, "claude", &second.entries[0].revision)
        .unwrap();
    let reply = json!({"type":"assistant","sessionId":claude_id,"message":{"content":"Claude reply","stop_reason":"end_turn"}});
    let next = format!("{turn}\n{turn}\n{reply}\n");
    let source = claude.join(format!("projects/work/{claude_id}.jsonl"));
    let copy = claude.join(format!("projects/other/{claude_id}.jsonl"));
    write(&source, &next.replace("end_turn", "tool_use"));
    assert!(reopened.refresh_external_session(&local).is_err());
    assert_eq!(reopened.detail(&local).unwrap().session.items.len(), 1);
    write(&source, &next);
    write(&copy, &next);
    assert!(reopened.refresh_external_session(&local).is_err());
    fs::remove_file(copy).unwrap();
    // Other conversations in this project must not consume the full read
    // budget of an explicit refresh. Claude identifies them by file stem.
    for i in 1..=105 {
        let other = format!("00000000-0000-4000-8000-{i:012}");
        write(
            &claude.join(format!("projects/work/{other}.jsonl")),
            &next.replace(claude_id, &other),
        );
    }
    assert_eq!(reopened.refresh_external_session(&local).unwrap(), 2);
    let detail = reopened.detail(&local).unwrap().session;
    assert_eq!(detail.title, "Preserved title");
    assert_eq!(detail.items[2].text, "Claude reply");
    assert!(detail.provider_conversation_reference.is_none());
    assert!(
        !reopened.subscribe().snapshot.sessions[0]
            .external_origin
            .as_ref()
            .unwrap()
            .resumable
    );
    assert_eq!(fs::read_to_string(source).unwrap(), next);
    reopened.shutdown().await;
}

#[cfg(unix)]
#[tokio::test]
async fn redirected_named_profile_cannot_expose_another_home() {
    use bytebite_code_contracts::{ProviderDriver, ProviderProfileConfig};
    use std::os::unix::fs::symlink;

    let dir = tempfile::tempdir().unwrap();
    let root = path_spelling::canonical(dir.path()).unwrap();
    let workspace = root.join("project");
    fs::create_dir(&workspace).unwrap();
    let named = root.join("named");
    let other = root.join("other");
    fs::create_dir(&named).unwrap();
    let data = format!(
        "{}\n{}",
        json!({"type":"session_meta","payload":{"id":"foreign","cwd":workspace}}),
        json!({"type":"event_msg","payload":{"type":"user_message","message":"Other profile"}})
    );
    write(
        &other.join("sessions/2026/12/10/rollout-foreign.jsonl"),
        &data,
    );
    let missing = root.join("absent-codex");
    let registry = ProviderRegistry::new(
        "codex",
        Arc::new(CodexProvider::new(missing.clone()).with_home(root.join("builtin"))),
    )
    .unwrap()
    .with_named_provider_factory(move |profile| {
        Arc::new(CodexProvider::new(missing.clone()).with_home(profile.config_home.clone().into()))
    });
    let engine = Engine::open_with_registry(workspace.clone(), registry, root.join("store"));
    let project = engine
        .dispatch(Command::AddProject {
            command_id: "project".into(),
            folder: workspace.to_str().unwrap().into(),
        })
        .project_id
        .unwrap();
    let add = engine.dispatch(Command::AddProviderProfile {
        command_id: "profile".into(),
        config: ProviderProfileConfig {
            driver: ProviderDriver::Codex,
            display_name: "Named".into(),
            config_home: named.to_str().unwrap().into(),
            executable_path: None,
        },
    });
    assert!(add.accepted, "{add:?}");
    let instance = engine
        .subscribe()
        .snapshot
        .provider_profiles
        .remove(0)
        .provider_instance;
    assert!(
        engine
            .preview_external_sessions(&project, &instance)
            .unwrap()
            .entries
            .is_empty()
    );
    fs::rename(&named, root.join("old")).unwrap();
    symlink(&other, &named).unwrap();
    assert!(
        engine
            .preview_external_sessions(&project, &instance)
            .is_err(),
        "redirected profile accepted"
    );
    engine.shutdown().await;
}

#[tokio::test]
async fn import_persists_only_reviewed_messages_and_resumes_the_original_once() {
    use bytebite_code_contracts::TurnStatus;
    use bytebite_code_provider_test_support::staged_provider::{StagedProvider, scripted_peer};
    use tokio::time::{Duration, sleep, timeout};
    let dir = tempfile::tempdir().unwrap();
    let root = path_spelling::canonical(dir.path()).unwrap();
    let workspace = root.join("workspace");
    let control = root.join("control");
    for folder in [&workspace, &control] {
        fs::create_dir_all(folder).unwrap();
    }
    let home = root.join("codex");
    let native = "4f607aed-bc67-4768-86b7-b598d6ed1cd6";
    let source = home.join(format!("sessions/2026/12/11/rollout-{native}.jsonl"));
    let data = format!(
        "{}\n{}\n{}\n{}\n",
        json!({"type":"session_meta","payload":{"id":native,"cwd":workspace}}),
        json!({"type":"event_msg","payload":{"type":"user_message","message":"my original message"}}),
        json!({"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"original reply"}]}}),
        json!({"type":"event_msg","payload":{"type":"task_complete"}})
    );
    write(&source, &data);
    let peer = StagedProvider::new(scripted_peer("bytebite-code-scripted-codex"))
        .variable("BYTEBITE_CODE_CODEX_SCENARIO", "ordinary")
        .variable("BYTEBITE_CODE_CODEX_CONTROL_DIR", &control)
        .stage(&control, "codex");
    let open = || {
        Engine::open(
            workspace.clone(),
            Arc::new(CodexProvider::new(peer.clone()).with_home(home.clone())),
            root.join("store"),
        )
    };
    let engine = open();
    let project = engine
        .dispatch(Command::AddProject {
            command_id: "project".into(),
            folder: workspace.to_string_lossy().into(),
        })
        .project_id
        .unwrap();
    let preview = || {
        engine
            .preview_external_sessions(&project, "default")
            .unwrap()
            .entries
            .remove(0)
    };
    let stale = preview();
    write(&source, &format!("{data}\n"));
    assert!(
        engine
            .import_external_session(&project, "default", &stale.revision)
            .is_err()
    );
    assert!(engine.snapshot().sessions.is_empty());
    let entry = preview();
    assert!(entry.resumable);
    let id = engine
        .import_external_session(&project, "default", &entry.revision)
        .unwrap();
    assert_eq!(
        engine
            .import_external_session(&project, "default", &entry.revision)
            .unwrap(),
        id
    );
    assert!(!control.join("peer.jsonl").exists());
    engine.shutdown().await;
    drop(engine);
    let engine = open();
    let session = engine.detail(&id).unwrap().session;
    assert_eq!(
        session
            .items
            .iter()
            .map(|i| i.text.as_str())
            .collect::<Vec<_>>(),
        ["my original message", "original reply"]
    );
    assert_eq!(session.turns.len(), 1);
    assert!(
        engine
            .preview_external_sessions(&project, "default")
            .unwrap()
            .entries
            .is_empty()
    );
    assert_eq!(
        engine
            .import_external_session(&project, "default", &entry.revision)
            .unwrap(),
        id
    );
    let extension = format!(
        "{data}{}\n{}\n{}\n",
        json!({"type":"event_msg","payload":{"type":"user_message","message":"my original message"}}),
        json!({"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"terminal reply"}]}}),
        json!({"type":"event_msg","payload":{"type":"task_complete"}})
    );
    write(
        &source,
        &extension.replace("original reply", "changed reply"),
    );
    assert!(engine.refresh_external_session(&id).is_err());
    assert_eq!(engine.detail(&id).unwrap().session.items, session.items);
    write(&source, &extension);
    // Codex IDs come from metadata. Do not guess from a file name or
    // read 100 unrelated bodies first, even if they share this workspace.
    for i in 1..=105 {
        let other = format!("00000000-0000-4000-8000-{i:012}");
        write(
            &source.with_file_name(format!("rollout-other-{i}.jsonl")),
            &data.replace(native, &other),
        );
    }
    let duplicate = source.with_file_name("rollout-unexpected-name.jsonl");
    write(&duplicate, &extension);
    assert!(engine.refresh_external_session(&id).is_err());
    fs::remove_file(duplicate).unwrap();
    assert_eq!(engine.refresh_external_session(&id).unwrap(), 2);
    for i in 1..=105 {
        fs::remove_file(source.with_file_name(format!("rollout-other-{i}.jsonl"))).unwrap();
    }
    assert_eq!(engine.refresh_external_session(&id).unwrap(), 0);
    assert!(!control.join("peer.jsonl").exists());
    engine.shutdown().await;
    drop(engine);
    let engine = open();
    let updated = engine.detail(&id).unwrap().session;
    assert_eq!(updated.items.len(), 4);
    assert_eq!(&updated.items[..2], session.items.as_slice());
    assert_eq!(updated.items[3].text, "terminal reply");
    assert_eq!(engine.refresh_external_session(&id).unwrap(), 0);
    engine.start_provider_checks();
    timeout(Duration::from_secs(10), async {
        while engine
            .snapshot()
            .draft
            .is_none_or(|d| d.selection.is_none() || d.checking)
        {
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    let check = engine
        .subscribe()
        .snapshot
        .provider_checks
        .into_iter()
        .find(|c| c.provider_instance == "default")
        .unwrap();
    let selection = engine.snapshot().draft.unwrap().selection.unwrap();
    let model = engine.dispatch(Command::ConfigureSessionModel {
        command_id: "model".into(),
        session_id: id.clone(),
        expected_provider_instance: "default".into(),
        expected_catalog_revision: check.catalog_revision.unwrap(),
        model_selection: selection,
    });
    assert!(model.accepted, "{model:?}");
    write(&control.join(format!("conversation-{native}")), "");
    write(&control.join("resume-path"), source.to_str().unwrap());
    write(&control.join("continue"), "yes");
    let send = Command::SendMessage {
        command_id: "send".into(),
        session_id: id.clone(),
        text: "follow up".into(),
    };
    let receipt = engine.dispatch(send.clone());
    assert!(receipt.accepted, "{receipt:?}");
    assert_eq!(engine.dispatch(send), receipt);
    timeout(Duration::from_secs(10), async {
        while engine
            .detail(&id)
            .unwrap()
            .session
            .turns
            .last()
            .unwrap()
            .status
            == TurnStatus::Working
        {
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    let session = engine.detail(&id).unwrap().session;
    assert_eq!(session.turns.len(), 3);
    assert_eq!(
        session.turns[2].status,
        TurnStatus::Completed,
        "{:?}",
        session.turns[2].error
    );
    assert_eq!(
        session.provider_conversation_reference.as_deref(),
        Some(native)
    );
    let journal: Vec<serde_json::Value> = fs::read_to_string(control.join("peer.jsonl"))
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(
        journal
            .iter()
            .filter(|row| row["stage"] == "conversation-resume" && row["value"]["id"] == native)
            .count(),
        1
    );
    assert_eq!(
        journal
            .iter()
            .filter(|row| row["stage"] == "received" && row["value"]["method"] == "turn/start")
            .count(),
        1
    );
    assert!(
        !journal
            .iter()
            .any(|row| row["value"]["method"] == "thread/start")
    );
    engine.shutdown().await;
}
