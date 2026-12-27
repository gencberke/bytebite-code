use bytebite_code_claude::ClaudeProvider;
use bytebite_code_codex::CodexProvider;
use bytebite_code_contracts::{Command, ExtensionChange, ExtensionEdit, ExtensionKind};
use bytebite_code_engine::{Engine, NewSkillFile, ProviderRegistry};
use std::{fs, sync::Arc};

// Native writes use one process-wide try_lock in the engine.
static EXTENSION_WRITES: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn local_inventory_keeps_targets_separate_and_rejects_stale_edits() {
    let _writes = EXTENSION_WRITES.lock().unwrap();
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
    assert!(start.markets.iter().any(|p| p.instance == "claude"));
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
        proposal: None,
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
    #[cfg(any(target_os = "macos", target_os = "linux", windows))]
    {
        fs::write(&config, initial).unwrap();
        assert!(engine.change_extension(change.clone()).is_err());
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let open = || {
                let latest = engine.extension_inventory().unwrap();
                let current = latest.files.iter().find(|f| f.id == change.id).unwrap();
                engine.change_extension(ExtensionChange {
                    revision: current.revision.clone(),
                    ..change.clone()
                })
            };
            let writer = fs::File::options()
                .write(true)
                .share_mode(7)
                .open(&config)
                .unwrap();
            assert!(open().is_err());
            drop(writer);
            assert_eq!(fs::read_to_string(&config).unwrap(), initial);
            let link = root.join("linked-config");
            fs::hard_link(&config, &link).unwrap();
            assert!(open().is_err());
            fs::remove_file(link).unwrap();
            assert_eq!(fs::read_to_string(&config).unwrap(), initial);
        }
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
            .find(|file| {
                file.project_id.as_ref() == Some(&ledger)
                    && file.writer == Some(bytebite_code_contracts::ExtensionWriter::Codex)
            })
            .unwrap();
        let request = ExtensionChange {
            proposal: None,
            id: target.id.clone(),
            revision: target.revision.clone(),
            edit: ExtensionEdit::AddServer {
                name: "docs".into(),
                url: "https://example.org/mcp".into(),
                enabled: false,
            },
        };
        assert!(engine.change_extension(request.clone()).is_err());
        assert!(!project.join(".codex").exists());
        let request = ExtensionChange {
            edit: ExtensionEdit::AddServer {
                name: "ledger-docs".into(),
                url: "https://example.org/mcp".into(),
                enabled: false,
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
                file.project_id.is_some()
                    && file.project_id != target.project_id
                    && file.writer == Some(bytebite_code_contracts::ExtensionWriter::Codex)
            })
            .unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&project, other.join(".codex")).unwrap();
        #[cfg(windows)]
        assert!(
            std::process::Command::new("cmd.exe")
                .args(["/d", "/c", "mklink", "/J"])
                .arg(other.join(".codex"))
                .arg(&project)
                .output()
                .unwrap()
                .status
                .success()
        );
        assert!(
            engine
                .change_extension(ExtensionChange {
                    proposal: None,
                    id: other_target.id.clone(),
                    revision: other_target.revision.clone(),
                    edit: ExtensionEdit::AddServer {
                        name: "docs".into(),
                        url: "https://example.org/mcp".into(),
                        enabled: false,
                    }
                })
                .is_err()
        );
        assert!(!project.join("config.toml").exists());
    }
}

#[cfg(any(target_os = "macos", target_os = "linux", windows))]
#[test]
fn claude_project_plugins_and_servers_write_only_to_the_selected_project() {
    let _writes = EXTENSION_WRITES.lock().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let home = root.join("claude");
    let project = root.join("ledger");
    let other = root.join("notes");
    fs::create_dir(&home).unwrap();
    for folder in [&project, &other] {
        fs::create_dir_all(folder.join(".claude")).unwrap();
    }
    let profile = home.join("settings.json");
    let initial_profile = r#"{"enabledPlugins":{"test@local":true}}"#;
    fs::write(&profile, initial_profile).unwrap();
    let local_path = ".claude/settings.local.json";
    let mcp_path = ".mcp.json";
    let initial_local = r#"{
  "enabledPlugins":{},
  "disabledMcpjsonServers": ["preset"],
  "env": { "TOKEN": "local-secret" }
}"#;
    let initial_mcp = r#"{
  "mcpServers": {"preset": { "type": "http", "url": "https://example.org/preset", "headers": { "Authorization": "server-secret" } }}
}"#;
    let other_local = r#"{"env":{"TOKEN":"other-secret"}}"#;
    let other_mcp = r#"{"mcpServers":{}}"#;
    fs::write(project.join(local_path), initial_local).unwrap();
    fs::write(project.join(mcp_path), initial_mcp).unwrap();
    fs::write(other.join(local_path), other_local).unwrap();
    fs::write(other.join(mcp_path), other_mcp).unwrap();

    let registry = ProviderRegistry::new(
        "claude",
        Arc::new(ClaudeProvider::new(root.join("absent")).with_home(home)),
    )
    .unwrap();
    let engine = Engine::open_with_registry(project.clone(), registry, root.join("store"));
    let add_project = |folder: &std::path::Path| {
        engine
            .dispatch(Command::AddProject {
                command_id: folder.to_string_lossy().into_owned(),
                folder: folder.to_string_lossy().into_owned(),
            })
            .project_id
            .unwrap()
    };
    let project_id = add_project(&project);
    let other_id = add_project(&other);
    let file = |source: &str, project_id: Option<&str>| {
        let inventory = engine.extension_inventory().unwrap();
        assert!(
            !serde_json::to_string(&inventory)
                .unwrap()
                .contains("-secret")
        );
        inventory
            .files
            .into_iter()
            .find(|file| file.source == source && file.project_id.as_deref() == project_id)
            .unwrap()
    };
    let change = |file: &bytebite_code_contracts::ExtensionFile, edit| {
        engine.change_extension(ExtensionChange {
            proposal: None,
            id: file.id.clone(),
            revision: file.revision.clone(),
            edit,
        })
    };
    let plugin_source = file("settings.json", None);
    let plugin = |enabled| ExtensionEdit::ProjectPlugin {
        profile: plugin_source.id.clone(),
        profile_revision: plugin_source.revision.clone(),
        name: "test@local".into(),
        enabled,
    };
    let local_file = || file(local_path, Some(&project_id));
    let mcp_file = || file(mcp_path, Some(&project_id));
    change(&local_file(), plugin(Some(false))).unwrap();
    assert_eq!(
        fs::read_to_string(project.join(local_path)).unwrap(),
        initial_local.replace("{}", r#"{"test@local":false}"#)
    );
    assert!(local_file().entries.iter().any(|entry| {
        entry.kind == ExtensionKind::Plugin
            && entry.name == "test@local"
            && entry.enabled == Some(false)
    }));
    change(&local_file(), plugin(None)).unwrap();
    assert_eq!(
        fs::read_to_string(project.join(local_path)).unwrap(),
        initial_local
    );

    change(
        &mcp_file(),
        ExtensionEdit::AddServer {
            name: "docs".into(),
            url: "https://example.org/mcp".into(),
            enabled: false,
        },
    )
    .unwrap();
    let declaration = mcp_file();
    let server = declaration
        .entries
        .iter()
        .find(|entry| entry.kind == ExtensionKind::McpServer && entry.name.starts_with("docs--bb-"))
        .unwrap();
    assert_eq!(server.enabled, None);
    let added_mcp = fs::read_to_string(project.join(mcp_path)).unwrap();
    let mcp_json: serde_json::Value = serde_json::from_str(&added_mcp).unwrap();
    assert_eq!(
        mcp_json["mcpServers"][&server.name],
        serde_json::json!({"type":"http", "url":"https://example.org/mcp"})
    );
    assert!(added_mcp.contains(r#""headers": { "Authorization": "server-secret" }"#));
    let block = |blocked| ExtensionEdit::BlockServer {
        declaration: declaration.id.clone(),
        source_revision: declaration.revision.clone(),
        name: server.name.clone(),
        blocked,
    };
    assert!(change(&file(local_path, Some(&other_id)), block(true)).is_err());
    assert_eq!(
        fs::read_to_string(other.join(local_path)).unwrap(),
        other_local
    );
    change(&local_file(), block(true)).unwrap();
    assert_eq!(
        fs::read_to_string(project.join(local_path)).unwrap(),
        initial_local.replace(r#"["preset"]"#, &format!(r#"["preset","{}"]"#, server.name))
    );
    assert!(local_file().entries.iter().any(|entry| {
        entry.kind == ExtensionKind::McpServer
            && entry.name == server.name
            && entry.enabled == Some(false)
    }));
    change(&local_file(), block(false)).unwrap();
    assert_eq!(
        fs::read_to_string(project.join(local_path)).unwrap(),
        initial_local
    );
    assert_eq!(
        fs::read_to_string(project.join(mcp_path)).unwrap(),
        added_mcp
    );
    assert_eq!(fs::read_to_string(other.join(mcp_path)).unwrap(), other_mcp);
    assert_eq!(fs::read_to_string(profile).unwrap(), initial_profile);
    assert!(!project.join(".claude/settings.json").exists());
}

#[tokio::test]
async fn a_large_skill_inventory_does_not_disable_profile_plugins() {
    use bytebite_code_contracts::{MarketplaceRequest, PluginAction, PluginChange};
    use bytebite_code_opencode::OpenCodeProvider;
    // The profile path comes from the process environment. Never change the
    // running test suite's environment or point it at a real provider home.
    const CHILD: &str = "BYTEBITE_TEST_EXTENSION_HOMES";
    let Some(home) = std::env::var_os(CHILD) else {
        let home = tempfile::tempdir().unwrap();
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "a_large_skill_inventory_does_not_disable_profile_plugins",
                "--nocapture",
            ])
            .env(CHILD, home.path())
            .env("HOME", home.path())
            .env("USERPROFILE", home.path())
            .env("XDG_CONFIG_HOME", home.path())
            .status()
            .unwrap();
        assert!(result.success());
        return;
    };
    let root = std::path::PathBuf::from(home);
    let codex = root.join("codex");
    let claude = root.join("claude");
    let profile = root.join("opencode");
    for folder in [&codex, &claude, &profile] {
        fs::create_dir(folder).unwrap();
    }
    fs::write(
        profile.join("opencode.json"),
        r#"{"plugin":["my-plugin@1.2.0"]}"#,
    )
    .unwrap();
    fs::write(
        codex.join("config.toml"),
        "[plugins.'test@local']\nenabled=true\n",
    )
    .unwrap();
    let mut registry = ProviderRegistry::new(
        "codex",
        Arc::new(CodexProvider::new(root.join("absent")).with_home(codex.clone())),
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
            "opencode",
            Arc::new(OpenCodeProvider::new(root.join("absent"))),
        )
        .unwrap();
    let engine = Engine::open_with_registry(root.clone(), registry, root.join("store"));
    for index in 0..85 {
        let folder = root.join(format!("project-{index}"));
        fs::create_dir(&folder).unwrap();
        engine
            .dispatch(Command::AddProject {
                command_id: format!("project-{index}"),
                folder: folder.to_string_lossy().into_owned(),
            })
            .project_id
            .unwrap();
    }
    let inventory = engine.extension_inventory().unwrap();
    assert!(inventory.partial);
    let market = inventory
        .markets
        .iter()
        .find(|m| m.instance == "opencode")
        .unwrap();
    let packages = || {
        engine.plugin_marketplace(MarketplaceRequest {
            instance: market.instance.clone(),
            binding: market.binding.clone(),
            change: None,
        })
    };
    let entries = packages().await.unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].selector, "my-plugin");
    assert_eq!(entries[0].actions, [PluginAction::Update]);
    let target = inventory
        .files
        .iter()
        .find(|f| f.source == "config.toml" && f.project_id.is_none())
        .unwrap();
    assert!(target.writer.is_some());
    engine
        .change_extension(ExtensionChange {
            proposal: None,
            id: target.id.clone(),
            revision: target.revision.clone(),
            edit: ExtensionEdit::SetEnabled {
                extension: ExtensionKind::Plugin,
                name: "test@local".into(),
                enabled: false,
            },
        })
        .unwrap();
    assert!(
        fs::read_to_string(codex.join("config.toml"))
            .unwrap()
            .contains("false")
    );

    // A real conflict in this same profile must still prevent updating.
    fs::write(profile.join("opencode.jsonc"), "{}").unwrap();
    let entries = packages().await.unwrap();
    assert_eq!(entries.len(), 1);
    assert!(entries[0].actions.is_empty());

    // A previously reviewed direct install must also stop if the profile
    // directory has since become a project, even without a package listing.
    fs::remove_file(profile.join("opencode.jsonc")).unwrap();
    engine
        .dispatch(Command::AddProject {
            command_id: "profile-project".into(),
            folder: profile.to_string_lossy().into_owned(),
        })
        .project_id
        .unwrap();
    let current = engine.extension_inventory().unwrap();
    assert!(current.markets.iter().all(|m| m.instance != "opencode"));
    let error = engine
        .plugin_marketplace(MarketplaceRequest {
            instance: market.instance.clone(),
            binding: market.binding.clone(),
            change: Some(PluginChange {
                selector: "other-plugin@1.0.0".into(),
                revision: None,
                action: PluginAction::Install,
            }),
        })
        .await
        .unwrap_err();
    assert!(error.contains("project or profile changed"), "{error}");
}

#[test]
fn a_profile_inside_its_project_cannot_offer_two_writable_views_of_one_config() {
    check_profile_overlap(".codex");
}

#[test]
fn project_case_rename_cannot_expose_staged_profile_settings() {
    let _writes = EXTENSION_WRITES.lock().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let root = bytebite_code_contracts::path_spelling::canonical(temp.path()).unwrap();
    let project = root.join("Ledger");
    let home = root.join("profile");
    fs::create_dir(&home).unwrap();
    let config = home.join("config.toml");
    let original = "[plugins.'shared@local']\nenabled=true\n";
    fs::write(&config, original).unwrap();
    let provider = Arc::new(CodexProvider::new(root.join("absent")).with_home(home));
    let engine = Engine::open(root.clone(), provider.clone(), project.join("store"));
    engine
        .dispatch(Command::AddProject {
            command_id: "saved".into(),
            folder: project.to_string_lossy().into_owned(),
        })
        .project_id
        .unwrap();
    drop(engine);
    let renamed = root.join("LEDGER");
    fs::rename(&project, root.join("moving")).unwrap();
    fs::rename(root.join("moving"), &renamed).unwrap();
    // On a case-sensitive volume both names can be distinct directories.
    let overlap = project.try_exists().unwrap();
    if !overlap {
        fs::create_dir(&project).unwrap();
    }
    let storage = renamed.join("store");
    let engine = Engine::open(root, provider, storage.clone());
    let view = engine.extension_inventory().unwrap();
    let file = view
        .files
        .iter()
        .find(|f| f.source == "config.toml")
        .unwrap();
    let result = engine.change_extension(ExtensionChange {
        proposal: None,
        id: file.id.clone(),
        revision: file.revision.clone(),
        edit: ExtensionEdit::SetEnabled {
            extension: ExtensionKind::Plugin,
            name: "shared@local".into(),
            enabled: false,
        },
    });
    if overlap {
        let error = result.unwrap_err();
        assert!(error.contains("outside your projects"), "{error}");
        assert!(!storage.join("extension-changes").exists());
        assert_eq!(fs::read_to_string(config).unwrap(), original);
    } else {
        result.unwrap();
        assert!(
            fs::read_to_string(config)
                .unwrap()
                .contains("enabled=false")
        );
    }
}

#[test]
fn profile_overlap_respects_platform_directory_case() {
    check_profile_overlap(".CODEX");
}

fn check_profile_overlap(folder: &str) {
    let temp = tempfile::tempdir().unwrap();
    let root = bytebite_code_contracts::path_spelling::canonical(temp.path()).unwrap();
    let project = root.join("code");
    let home = project.join(folder);
    fs::create_dir_all(&home).unwrap();
    let project_config = project.join(".codex");
    let overlap = project_config.try_exists().unwrap();
    if !overlap {
        fs::create_dir(&project_config).unwrap();
    }
    fs::write(
        home.join("config.toml"),
        "[plugins.'shared@local']\nenabled=true\n",
    )
    .unwrap();
    let provider = Arc::new(CodexProvider::new(root.join("absent")).with_home(home));
    let engine = Engine::open(project.clone(), provider, root.join("store"));
    engine
        .dispatch(Command::AddProject {
            command_id: "overlap".into(),
            folder: project.to_string_lossy().into_owned(),
        })
        .project_id
        .unwrap();
    let view = engine.extension_inventory().unwrap();
    let writable = view
        .files
        .iter()
        .filter(|file| file.source.ends_with("config.toml") && file.writer.is_some())
        .count();
    assert_eq!(writable, if overlap { 0 } else { 2 });
    if overlap {
        assert!(view.partial);
    }
}

#[test]
fn a_custom_server_reaches_another_harness_without_its_address_leaving_the_engine() {
    let _writes = EXTENSION_WRITES.lock().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let root = bytebite_code_contracts::path_spelling::canonical(temp.path()).unwrap();
    let (codex, other) = (root.join("codex"), root.join("other"));
    fs::create_dir(&codex).unwrap();
    fs::create_dir(&other).unwrap();
    let original = "[mcp_servers.docs]\nurl = \"https://docs.example.org/mcp\"\n\n# keep\n[mcp_servers.private]\nurl = \"https://private.example.org/mcp\"\nhttp_headers = { Authorization = \"fixture-secret\" }\n";
    fs::write(codex.join("config.toml"), original).unwrap();
    let provider = |home: &std::path::Path| {
        Arc::new(CodexProvider::new(root.join("absent")).with_home(home.to_owned()))
    };
    let mut registry = ProviderRegistry::new("codex", provider(&codex)).unwrap();
    registry.register("other", provider(&other)).unwrap();
    let engine = Engine::open_with_registry(root.clone(), registry, root.join("store"));
    let files = || {
        let inventory = engine.extension_inventory().unwrap();
        let text = serde_json::to_string(&inventory).unwrap();
        assert!(!text.contains("example.org") && !text.contains("fixture-secret"));
        let of = |id: &str| {
            inventory
                .files
                .iter()
                .find(|f| f.instances == [id] && f.source == "config.toml")
                .unwrap()
                .clone()
        };
        (of("codex"), of("other"))
    };
    let copy = |server: &str| {
        let (from, to) = files();
        engine.change_extension(ExtensionChange {
            proposal: None,
            id: to.id,
            revision: to.revision,
            edit: ExtensionEdit::CopyServer {
                declaration: from.id,
                source_revision: from.revision,
                server: server.into(),
                name: "docs".into(),
                enabled: true,
            },
        })
    };
    // Its header would be lost, so the harness has to add this one.
    assert!(copy("private").is_err());
    copy("docs").unwrap();
    assert!(copy("docs").is_err(), "one file needs a server once");
    let (from, to) = files();
    let source = from.entries.iter().find(|e| e.name == "docs").unwrap();
    let copied = &to.entries[0];
    assert!(source.endpoint.is_some() && copied.endpoint == source.endpoint);
    assert_eq!(copied.enabled, Some(true));

    engine
        .change_extension(ExtensionChange {
            proposal: None,
            id: from.id,
            revision: from.revision,
            edit: ExtensionEdit::RemoveServer {
                name: "docs".into(),
            },
        })
        .unwrap();
    let text = fs::read_to_string(codex.join("config.toml")).unwrap();
    assert!(!text.contains("mcp_servers.docs"));
    assert!(
        text.contains("# keep") && text.contains("fixture-secret"),
        "{text}"
    );
}

/// One Skill folder serves both harnesses through a link, and each turns it off
/// in its own way. The folder itself never changes (GEN-386).
#[test]
fn a_skill_is_linked_hidden_and_unlinked_without_touching_its_folder() {
    let _writes = EXTENSION_WRITES.lock().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let (codex, claude) = (root.join("codex"), root.join("claude"));
    let skill = claude.join("skills/review");
    fs::create_dir_all(&codex).unwrap();
    fs::create_dir_all(&skill).unwrap();
    fs::create_dir_all(root.join("ledger")).unwrap();
    fs::write(skill.join("SKILL.md"), "secret instructions").unwrap();
    let mut registry = ProviderRegistry::new(
        "codex",
        Arc::new(CodexProvider::new(root.join("absent")).with_home(codex.clone())),
    )
    .unwrap();
    registry
        .register(
            "claude",
            Arc::new(ClaudeProvider::new(root.join("absent")).with_home(claude.clone())),
        )
        .unwrap();
    let engine = Engine::open_with_registry(root.join("ledger"), registry, root.join("store"));
    let owned = |owner: &str| {
        let files = engine.extension_inventory().unwrap().files;
        files
            .into_iter()
            .find(|file| file.owners == [owner])
            .unwrap()
    };
    let config = |instance: &str, source: &str| {
        let files = engine.extension_inventory().unwrap().files;
        files
            .into_iter()
            .find(|file| file.instances == [instance] && file.source == source)
            .unwrap()
    };
    let apply = |id: &str, revision: &str, edit: ExtensionEdit| {
        engine.change_extension(ExtensionChange {
            id: id.into(),
            revision: revision.into(),
            edit,
            proposal: None,
        })
    };
    let origin = owned("claude");
    let found = origin.entries[0].skill.clone().unwrap();
    assert!(!found.linked);
    let target = owned("codex");
    assert!(target.entries.is_empty());
    let link = || ExtensionEdit::LinkSkill {
        directory: origin.id.clone(),
        name: "review".into(),
        revision: found.revision.clone(),
    };
    // A harness can be kept off before a link brings the Skill to it.
    for enabled in [Some(false), None] {
        let file = config("codex", "config.toml");
        apply(
            &file.id,
            &file.revision,
            ExtensionEdit::SkillRule {
                directory: origin.id.clone(),
                name: "review".into(),
                revision: found.revision.clone(),
                enabled,
            },
        )
        .unwrap();
        assert_eq!(
            config("codex", "config.toml").skill_rules.unwrap().len(),
            usize::from(enabled.is_some())
        );
    }
    apply(&target.id, "", link()).unwrap();
    assert!(apply(&target.id, "", link()).is_err());
    let linked = owned("codex").entries[0].skill.clone().unwrap();
    assert!(linked.linked);
    assert_eq!(linked.origin, found.origin);

    // Codex names the file, Claude Code names the Skill.
    for (instance, source, directory, skill, key) in [
        (
            "codex",
            "config.toml",
            &target.id,
            &linked,
            linked.id.clone(),
        ),
        (
            "claude",
            "settings.json",
            &origin.id,
            &found,
            "name:review".into(),
        ),
    ] {
        let rule = |enabled| {
            let file = config(instance, source);
            apply(
                &file.id,
                &file.revision,
                ExtensionEdit::SkillRule {
                    directory: directory.clone(),
                    name: "review".into(),
                    revision: skill.revision.clone(),
                    enabled,
                },
            )
        };
        rule(Some(false)).unwrap();
        assert_eq!(
            config(instance, source).skill_rules.unwrap().get(&key),
            Some(&false)
        );
        rule(None).unwrap();
        assert!(config(instance, source).skill_rules.unwrap().is_empty());
    }

    let unlink = |file: &str, revision: &str| {
        apply(
            file,
            "",
            ExtensionEdit::UnlinkSkill {
                name: "review".into(),
                revision: revision.into(),
            },
        )
    };
    assert!(unlink(&origin.id, &found.revision).is_err());
    unlink(&target.id, &linked.revision).unwrap();
    assert!(owned("codex").entries.is_empty());
    assert_eq!(
        fs::read_to_string(skill.join("SKILL.md")).unwrap(),
        "secret instructions"
    );
}

/// Added Skills start off everywhere, and a used one cannot be deleted (GEN-386).
#[tokio::test]
async fn an_added_skill_waits_in_the_library_until_a_harness_uses_it() {
    let _writes = EXTENSION_WRITES.lock().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let codex = root.join("codex");
    let chosen = root.join("notes");
    for folder in [&codex, &chosen, &root.join("ledger")] {
        fs::create_dir(folder).unwrap();
    }
    let registry = ProviderRegistry::new(
        "codex",
        Arc::new(CodexProvider::new(root.join("absent")).with_home(codex.clone())),
    )
    .unwrap();
    let engine = Engine::open_with_registry(root.join("ledger"), registry, root.join("store"));
    let file = |path: &str| NewSkillFile {
        path: path.into(),
        bytes: b"text".to_vec(),
        executable: false,
    };
    for refused in [
        vec![file("SKILL.md"), file("../escaped")],
        vec![file("SKILL.md"), file(".git/config")],
        vec![file("README.md")],
        vec![file("SKILL.md"), file("NUL.txt")],
    ] {
        assert!(engine.add_skill_files("review", &refused).is_err());
    }
    let origin = engine
        .add_skill_files("review", &[file("SKILL.md"), file("scripts/run.sh")])
        .unwrap();
    assert!(
        engine
            .add_skill_files("review", &[file("SKILL.md")])
            .is_err()
    );
    assert!(engine.add_skill_folder(&chosen).is_err());
    fs::write(chosen.join("SKILL.md"), "mine").unwrap();
    engine.add_skill_folder(&chosen).unwrap();

    let library = || {
        let files = engine.extension_inventory().unwrap().files;
        files.into_iter().find(|file| file.library).unwrap()
    };
    let start = library();
    assert!(start.instances.is_empty());
    assert_eq!(start.entries.len(), 2);
    let skill = |name: &str| {
        let entry = library().entries.into_iter().find(|e| e.name == name);
        entry.unwrap().skill.unwrap()
    };
    let review = skill("review");
    assert_eq!(review.origin, origin);
    let apply = |id: &str, edit: ExtensionEdit| {
        engine.change_extension(ExtensionChange {
            id: id.into(),
            revision: String::new(),
            edit,
            proposal: None,
        })
    };
    let home = engine.extension_inventory().unwrap().files;
    let home = home.iter().find(|file| file.owners == ["codex"]).unwrap();
    apply(
        &home.id,
        ExtensionEdit::LinkSkill {
            directory: start.id.clone(),
            name: "review".into(),
            revision: review.revision.clone(),
        },
    )
    .unwrap();
    assert!(codex.join("skills/review/scripts/run.sh").is_file());
    let linked = |name: &str| {
        let files = engine.extension_inventory().unwrap().files;
        let home = files.into_iter().find(|file| file.owners == ["codex"]);
        let entry = home.unwrap().entries.into_iter().find(|e| e.name == name);
        entry.unwrap().skill.unwrap().revision
    };
    let remove = |name: &str| ExtensionEdit::RemoveSkill {
        name: name.into(),
        revision: skill(name).revision,
    };
    assert!(apply(&start.id, remove("review")).is_err());
    // Codex still reads its folder after it is removed from the app.
    assert!(
        engine
            .dispatch(Command::RemoveProvider {
                command_id: "remove".into(),
                provider_instance: "codex".into(),
            })
            .accepted
    );
    assert!(apply(&start.id, remove("review")).is_err());
    assert!(
        engine
            .dispatch(Command::RestoreProvider {
                command_id: "restore".into(),
                provider_instance: "codex".into(),
            })
            .accepted
    );
    apply(
        &home.id,
        ExtensionEdit::UnlinkSkill {
            name: "review".into(),
            revision: linked("review"),
        },
    )
    .unwrap();
    apply(&start.id, remove("review")).unwrap();
    let notes = skill("notes");
    apply(
        &home.id,
        ExtensionEdit::LinkSkill {
            directory: start.id.clone(),
            name: "notes".into(),
            revision: notes.revision,
        },
    )
    .unwrap();
    // The chosen folder belongs to the user. Only the library's link goes, and Codex keeps it.
    apply(&start.id, remove("notes")).unwrap();
    assert!(library().entries.is_empty());
    assert!(codex.join("skills/notes/SKILL.md").is_file());
    assert_eq!(fs::read_to_string(chosen.join("SKILL.md")).unwrap(), "mine");

    // A chosen folder that moved away does not keep its name.
    engine.add_skill_folder(&chosen).unwrap();
    fs::rename(&chosen, root.join("moved")).unwrap();
    engine
        .add_skill_files("notes", &[file("SKILL.md")])
        .unwrap();
}
