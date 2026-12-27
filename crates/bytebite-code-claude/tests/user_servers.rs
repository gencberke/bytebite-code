//! GEN-386: Claude Code owns `.claude.json`. The app reads its user servers and
//! changes or signs in to them only through `claude mcp`.
use bytebite_code_claude::ClaudeProvider;
use bytebite_code_contracts::{
    Command, ExtensionChange, ExtensionEdit, ExtensionFile, ExtensionWriter, LocalExtension,
    ServerSignIn,
};
use bytebite_code_engine::Engine;
use bytebite_code_provider_test_support::staged_provider::{provider_path, scripted_peer};
use std::{fs, path::PathBuf, sync::Arc, time::Duration};

// Native changes use one process-wide try_lock in the engine.
static WRITES: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
const LINEAR: &str = "https://mcp.linear.app/mcp";

struct Case {
    _temp: tempfile::TempDir,
    home: PathBuf,
    engine: Engine,
}

impl Case {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = provider_path(temp.path());
        let home = root.join("Claude home");
        fs::create_dir(&home).unwrap();
        fs::write(
            home.join(".claude.json"),
            r#"{"numStartups":1,"mcpServers":{"stream":{"type":"sse","url":"https://sse.example.org/sse"},"private":{"type":"http","url":"https://example.org/mcp","headers":{"Authorization":"fixture-secret"}}},"projects":{"/work":{"mcpServers":{"local-only":{"command":"x"}}}}}"#,
        )
        .unwrap();
        let provider = ClaudeProvider::new(scripted_peer("bytebite-code-scripted-claude"))
            .with_home(home.clone());
        let engine = Engine::open(root.clone(), Arc::new(provider), root.join("store"));
        Self {
            _temp: temp,
            home,
            engine,
        }
    }

    fn file(&self) -> ExtensionFile {
        let inventory = self.engine.extension_inventory().unwrap();
        let text = serde_json::to_string(&inventory).unwrap();
        for hidden in ["fixture-secret", "example.org", "local-only"] {
            assert!(!text.contains(hidden), "{hidden} left the engine");
        }
        inventory
            .files
            .into_iter()
            .find(|file| file.writer == Some(ExtensionWriter::UserServers))
            .unwrap()
    }

    fn row(&self, label: &str) -> Option<LocalExtension> {
        self.file()
            .entries
            .into_iter()
            .find(|row| row.name.starts_with(label))
    }

    async fn apply(&self, file: &ExtensionFile, edit: ExtensionEdit) -> Result<(), String> {
        self.engine
            .apply_extension(ExtensionChange {
                proposal: None,
                id: file.id.clone(),
                revision: file.revision.clone(),
                edit,
            })
            .await
    }

    async fn add(&self, file: &ExtensionFile) -> Result<(), String> {
        let edit = ExtensionEdit::AddServer {
            name: "linear".into(),
            url: LINEAR.into(),
            enabled: true,
        };
        self.apply(file, edit).await
    }
}

#[tokio::test]
async fn user_servers_are_read_added_and_removed_through_the_harness() {
    let _writes = WRITES.lock().await;
    let case = Case::new();
    let private = case.row("private").unwrap();
    assert!(!private.plain, "headers cannot be recreated");
    assert!(
        !case.row("stream").unwrap().plain,
        "another transport cannot be recreated"
    );
    let reviewed = case.file();
    // A running Claude Code rewrites its own counters between the review and the change.
    let path = case.home.join(".claude.json");
    let text = fs::read_to_string(&path).unwrap();
    fs::write(
        &path,
        text.replace("\"numStartups\":1", "\"numStartups\":2"),
    )
    .unwrap();
    case.add(&reviewed).await.unwrap();
    let linear = case.row("linear--bb-").unwrap();
    assert!(linear.plain);
    assert_eq!(linear.service.as_deref(), Some("linear"));
    assert!(linear.endpoint.is_some());
    // The server list itself changed, so the earlier review no longer applies.
    assert!(case.add(&reviewed).await.is_err());

    let error = case.add(&case.file()).await.unwrap_err();
    assert!(error.contains("already has this server"), "{error}");

    // A project may add the server its profile already uses, under the same name.
    let project = case.home.parent().unwrap().join("ledger");
    fs::create_dir(&project).unwrap();
    let added = case.engine.dispatch(Command::AddProject {
        command_id: "ledger".into(),
        folder: project.to_string_lossy().into_owned(),
    });
    assert!(added.project_id.is_some());
    let files = case.engine.extension_inventory().unwrap().files;
    let target = files
        .iter()
        .find(|file| file.writer == Some(ExtensionWriter::ProjectServers))
        .unwrap();
    case.add(target).await.unwrap();
    assert!(
        fs::read_to_string(project.join(".mcp.json"))
            .unwrap()
            .contains(LINEAR)
    );

    // A setting the window never sees still makes an earlier review stale.
    let reviewed = case.file();
    let text = fs::read_to_string(&path).unwrap();
    fs::write(&path, text.replace("fixture-secret", "fixture-secret-2")).unwrap();
    let edit = ExtensionEdit::RemoveServer {
        name: "private".into(),
    };
    assert!(case.apply(&reviewed, edit).await.is_err());

    let edit = ExtensionEdit::RemoveServer { name: linear.name };
    case.apply(&case.file(), edit).await.unwrap();
    assert!(case.row("linear").is_none());
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("fixture-secret") && text.contains("local-only"));
}

fn running(pid: i32) -> bool {
    std::process::Command::new("/bin/kill")
        .args(["-0", &pid.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap()
        .success()
}

#[tokio::test]
async fn sign_in_gets_a_terminal_and_stops_when_abandoned() {
    let _writes = WRITES.lock().await;
    let case = Case::new();
    case.add(&case.file()).await.unwrap();
    let inventory = case.engine.extension_inventory().unwrap();
    if !bytebite_code_runtime::TERMINAL_SIGN_IN {
        assert!(inventory.sign_in.is_empty());
        return;
    }
    assert_eq!(inventory.sign_in.len(), 1);
    let request = ServerSignIn {
        instance: inventory.sign_in[0].clone(),
        id: case.file().id,
        name: case.row("linear").unwrap().name,
    };
    let pid_file = case.home.join("mcp-login.pid");
    let started = async {
        loop {
            if let Ok(pid) = fs::read_to_string(&pid_file) {
                return pid.parse::<i32>().unwrap();
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    let pid = tokio::time::timeout(Duration::from_secs(20), async {
        tokio::select! {
            pid = started => pid,
            result = case.engine.sign_in_to_server(request.clone()) => panic!("ended early: {result:?}"),
        }
    })
    .await
    .unwrap();
    // The dropped call must take the harness with it.
    let alive = || running(pid);
    for _ in 0..250 {
        if !alive() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(!alive(), "the abandoned sign-in kept running");

    fs::write(case.home.join("mcp-login-done"), "").unwrap();
    tokio::time::timeout(
        Duration::from_secs(20),
        case.engine.sign_in_to_server(request.clone()),
    )
    .await
    .unwrap()
    .unwrap();
    let missing = ServerSignIn {
        name: "private-other".into(),
        ..request.clone()
    };
    assert!(case.engine.sign_in_to_server(missing).await.is_err());

    // Quit stops a sign-in whose page still waits for it.
    fs::remove_file(case.home.join("mcp-login-done")).unwrap();
    fs::remove_file(&pid_file).unwrap();
    let engine = case.engine.clone();
    let waiting = tokio::spawn(async move { engine.sign_in_to_server(request).await });
    let pid = tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            if let Ok(pid) = fs::read_to_string(&pid_file) {
                return pid.parse::<i32>().unwrap();
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert!(!case.engine.reserve_idle_shutdown());
    case.engine.shutdown().await;
    assert!(!running(pid), "Quit left the sign-in running");
    assert!(waiting.await.unwrap().is_err());
}
