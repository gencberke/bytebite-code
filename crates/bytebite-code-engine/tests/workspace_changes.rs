//! A Session's workspace Changes through the engine, on every platform.
use bytebite_code_contracts::{
    Command, WorkspaceChangeKind as Kind, WorkspaceChangeLayer as Layer, WorkspaceChangesData,
};
use bytebite_code_engine::Engine;
use bytebite_code_provider_test_support::ProcessProvider;
use std::{fs, path::Path, path::PathBuf, sync::Arc};

fn git(root: &Path, args: &[&str]) {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args([
            "-c",
            "user.name=Workspace test",
            "-c",
            "user.email=workspace@example.invalid",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[tokio::test]
async fn a_sessions_workspace_changes_list_staged_unstaged_and_untracked_files() {
    let temp = tempfile::tempdir().unwrap();
    let base = bytebite_code_contracts::path_spelling::canonical(temp.path()).unwrap();
    let root = base.join("workspace");
    let control = base.join("control");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::create_dir(&control).unwrap();
    git(&root, &["init", "-q"]);
    git(&root, &["config", "core.autocrlf", "false"]);
    fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
    fs::write(root.join("staged.txt"), "before\n").unwrap();
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-qm", "baseline"]);
    fs::write(root.join("src/main.rs"), "fn main() {\n}\n").unwrap();
    fs::write(root.join("staged.txt"), "after\n").unwrap();
    git(&root, &["add", "staged.txt"]);
    fs::create_dir(root.join("src/new")).unwrap();
    fs::write(root.join("src/new/file.rs"), "// new\n").unwrap();

    let mut peer = ProcessProvider::new(PathBuf::from(
        std::env::var_os("BYTEBITE_CODE_FAKE_PROVIDER").unwrap(),
    ));
    peer.scenario = "queue".into();
    peer.control_dir = Some(control.clone());
    let engine = Engine::new(root.clone(), Arc::new(peer));
    let receipt = engine.dispatch(Command::StartSession {
        command_id: "start".into(),
        text: "Read changes".into(),
        expected_draft_revision: None,
    });
    assert!(receipt.accepted, "{receipt:?}");
    let session = receipt.session_id.unwrap();

    let snapshot = engine.read_workspace_changes(&session).unwrap();
    assert_eq!(Path::new(&snapshot.workspace), root);
    let WorkspaceChangesData::Ready { files, truncated } = snapshot.data else {
        panic!("{:?}", snapshot.data);
    };
    assert!(!truncated);
    let mut rows: Vec<_> = files
        .iter()
        .map(|file| {
            (
                file.path.as_str(),
                file.layer.clone(),
                file.change.clone(),
                file.additions,
                file.deletions,
            )
        })
        .collect();
    rows.sort_by(|left, right| left.0.cmp(right.0));
    // Workspace-relative paths are joined with `/` on every platform.
    assert_eq!(
        rows,
        [
            ("src/main.rs", Layer::Unstaged, Kind::Modified, 2, 1),
            ("src/new/file.rs", Layer::Untracked, Kind::Added, 1, 0),
            ("staged.txt", Layer::Staged, Kind::Modified, 1, 1),
        ]
    );
    assert!(files.iter().all(|file| file.patch.is_some()));

    let counts = engine.read_workspace_change_counts(&session).unwrap();
    let WorkspaceChangesData::Ready { files: counted, .. } = counts.data else {
        panic!("{:?}", counts.data);
    };
    assert_eq!(counted.len(), 3);
    assert!(counted.iter().all(|file| file.patch.is_none()));
    engine.shutdown().await;
}
