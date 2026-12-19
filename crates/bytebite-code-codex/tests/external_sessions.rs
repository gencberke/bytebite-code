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
