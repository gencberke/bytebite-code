use bytebite_code_claude::ClaudeProvider;
use bytebite_code_codex::CodexProvider;
use bytebite_code_contracts::{Command, ExtensionChange, ExtensionEdit, ExtensionKind};
use bytebite_code_engine::{Engine, ProviderRegistry};
use std::{fs, sync::Arc};

#[test]
fn local_inventory_keeps_targets_separate_and_rejects_stale_edits() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let home = root.join("codex");
    let claude = root.join("claude");
    let project = root.join("ledger");
    let other = root.join("notes");
    for path in [&home, &claude, &project, &other] {
        fs::create_dir(path).unwrap()
    }
    let config = home.join("config.toml");
    let initial = "# preserve\n[plugins.'test@local']\nenabled=true\n[mcp_servers.docs]\nurl='https://example.org'\nhttp_headers={Authorization='secret'}\n";
    fs::write(&config, initial).unwrap();
    fs::write(
        claude.join("settings.json"),
        r#"{"enabledPlugins":{"test@local":false}}"#,
    )
    .unwrap();
    let skill = project.join(".agents/skills/check");
    fs::create_dir_all(&skill).unwrap();
    fs::write(skill.join("SKILL.md"), "secret instructions").unwrap();
    let personal = root.join("personal");
    fs::create_dir(&personal).unwrap();
    fs::write(
        personal.join("config.toml"),
        "[plugins.'test@local']\nenabled = false\n",
    )
    .unwrap();
    let cache = home.join("plugins/cache/local/test/local");
    let catalog = project.join(".agents/plugins");
    let available = project.join("plugins/test");
    for path in [&cache, &catalog, &available] {
        fs::create_dir_all(path).unwrap();
    }
    fs::write(
        cache.join("plugin.json"),
        r#"{"name":"test","version":"1.9.0"}"#,
    )
    .unwrap();
    fs::write(
        available.join("plugin.json"),
        r#"{"name":"test","version":"1.10.0"}"#,
    )
    .unwrap();
    fs::write(
        catalog.join("marketplace.json"),
        r#"{"name":"local","plugins":[
        {"name":"test","source":{"source":"local","path":"./plugins/test"}},
        {"name":"test","source":{"source":"local","path":"./plugins/../../plugins/test"}}
    ]}"#,
    )
    .unwrap();
    let mut registry = ProviderRegistry::new(
        "codex",
        Arc::new(CodexProvider::new(root.join("absent")).with_home(home)),
    )
    .unwrap();
    registry
        .register(
            "claude",
            Arc::new(ClaudeProvider::new(root.join("absent")).with_home(claude)),
        )
        .unwrap();
    registry
        .register(
            "personal",
            Arc::new(CodexProvider::new(root.join("absent")).with_home(personal.clone())),
        )
        .unwrap();
    let engine = Engine::open_with_registry(project.clone(), registry, root.join("store"));
    let add = |folder: &std::path::Path| {
        engine
            .dispatch(Command::AddProject {
                command_id: folder.to_string_lossy().into_owned(),
                folder: folder.to_string_lossy().into_owned(),
            })
            .project_id
            .unwrap()
    };
    let ledger = add(&project);
    add(&other);
    let start = engine.extension_inventory().unwrap();
    assert!(!serde_json::to_string(&start).unwrap().contains("secret"));
    assert_eq!(start.comparisons.len(), 1);
    let comparison = &start.comparisons[0];
    assert!(comparison.newer);
    assert_eq!(comparison.instance, "codex");
    assert_eq!(comparison.project_id.as_ref(), Some(&ledger));
    let codex = start
        .files
        .iter()
        .find(|f| f.source == "config.toml" && f.instances == ["codex"])
        .unwrap();
    assert_eq!(codex.entries.len(), 2);
    assert!(start.files.iter().any(|file| {
        file.instances == ["claude"]
            && file
                .entries
                .iter()
                .any(|e| e.name == "test@local" && e.enabled == Some(false))
    }));
    assert!(
        start
            .files
            .iter()
            .any(|file| file.project_id.as_ref() == Some(&ledger)
                && file.entries.iter().any(|e| e.name == "check"))
    );
    let change = ExtensionChange {
        id: codex.id.clone(),
        revision: codex.revision.clone(),
        edit: ExtensionEdit::SetEnabled {
            extension: ExtensionKind::Plugin,
            name: "test@local".into(),
            enabled: false,
        },
    };
    fs::write(&config, format!("{initial}# external\n")).unwrap();
    assert!(engine.change_extension(change.clone()).is_err());
    assert!(
        fs::read_to_string(&config)
            .unwrap()
            .ends_with("# external\n")
    );
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        fs::write(&config, initial).unwrap();
        assert!(engine.change_extension(change.clone()).is_err());
        let fresh = engine.extension_inventory().unwrap();
        let current = fresh
            .files
            .iter()
            .find(|file| file.id == change.id)
            .unwrap();
        engine
            .change_extension(ExtensionChange {
                revision: current.revision.clone(),
                ..change
            })
            .unwrap();
        assert!(
            fs::read_to_string(&config)
                .unwrap()
                .contains("enabled=false")
        );
        let target = start
            .files
            .iter()
            .find(|file| file.project_id.as_ref() == Some(&ledger) && file.editable)
            .unwrap();
        let request = ExtensionChange {
            id: target.id.clone(),
            revision: target.revision.clone(),
            edit: ExtensionEdit::AddServer {
                name: "docs".into(),
                url: "https://example.org/mcp".into(),
            },
        };
        assert!(engine.change_extension(request.clone()).is_err());
        assert!(!project.join(".codex").exists());
        let request = ExtensionChange {
            edit: ExtensionEdit::AddServer {
                name: "ledger-docs".into(),
                url: "https://example.org/mcp".into(),
            },
            ..request
        };
        engine.change_extension(request.clone()).unwrap();
        assert!(engine.change_extension(request).is_err());
        assert!(
            fs::read_to_string(project.join(".codex/config.toml"))
                .unwrap()
                .contains("enabled = false")
        );
        assert!(!other.join(".codex").exists());
        let other_target = start
            .files
            .iter()
            .find(|file| {
                file.project_id.is_some() && file.project_id != target.project_id && file.editable
            })
            .unwrap();
        std::os::unix::fs::symlink(&project, other.join(".codex")).unwrap();
        assert!(
            engine
                .change_extension(ExtensionChange {
                    id: other_target.id.clone(),
                    revision: other_target.revision.clone(),
                    edit: ExtensionEdit::AddServer {
                        name: "docs".into(),
                        url: "https://example.org/mcp".into()
                    }
                })
                .is_err()
        );
        assert!(!project.join("config.toml").exists());
    }
}
