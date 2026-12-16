//! A filter, diff driver and fsmonitor defined in the user's global Git
//! configuration never run in a workspace Changes read on Windows. This file
//! holds one test because it points `HOME`, where Git for Windows finds the
//! global configuration, at its own folder.
#![cfg(windows)]
use bytebite_code_checkpoint::read_workspace_changes;
use bytebite_code_contracts::{
    WorkspaceChangeLayer as Layer, WorkspaceChangesData, path_spelling::canonical,
};
use std::{fs, path::Path, process::Command};

fn git(root: &Path, args: &[&str]) -> Vec<u8> {
    let result = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    result.stdout
}

#[test]
fn a_global_filter_never_runs_and_refuses_only_a_listed_path_requesting_it() {
    let home = tempfile::tempdir().unwrap();
    let home = canonical(home.path()).unwrap();
    // SAFETY: the only test of this binary sets it before it reads anything
    // or starts a thread or process.
    unsafe { std::env::set_var("HOME", &home) };
    let temp = tempfile::tempdir().unwrap();
    let root = canonical(temp.path()).unwrap();
    git(&root, &["init", "-q"]);
    for (key, value) in [
        ("user.name", "Sphyrna test"),
        ("user.email", "test@example.invalid"),
        ("core.autocrlf", "false"),
    ] {
        git(&root, &["config", key, value]);
    }
    fs::write(
        root.join(".gitattributes"),
        "*.dat filter=sentinel diff=sentinel\n",
    )
    .unwrap();
    fs::write(root.join("asset.dat"), "asset\n").unwrap();
    fs::write(root.join("plain"), "plain\n").unwrap();
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-qm", "baseline"]);

    // Only now does the global configuration name commands, each of which
    // leaves a mark when Git runs it.
    let marker = home.join("command-ran");
    let command = format!(
        "touch '{}'; cat",
        marker.to_str().unwrap().replace('\\', "/")
    );
    fs::write(
        home.join(".gitconfig"),
        format!(
            "[filter \"sentinel\"]\n\tclean = \"{command}\"\n\trequired = true\n\
             [diff \"sentinel\"]\n\ttextconv = \"{command}\"\n\tcommand = \"{command}\"\n\
             [core]\n\tfsmonitor = \"{command}\"\n"
        ),
    )
    .unwrap();

    // Written again with the same bytes: Git compares the contents of a path
    // whose attributes request the filter, and must not convert it to do so.
    fs::write(root.join("asset.dat"), "asset\n").unwrap();
    fs::write(root.join("plain"), "changed\n").unwrap();
    match read_workspace_changes(&root).unwrap() {
        WorkspaceChangesData::Ready { files, .. } => {
            assert_eq!(files.len(), 1, "{files:?}");
            assert_eq!(
                (files[0].path.as_str(), &files[0].layer),
                ("plain", &Layer::Unstaged)
            );
        }
        state => panic!("an unrequested global filter refused the read: {state:?}"),
    }
    assert!(!marker.exists(), "a configured command ran");

    // A listed path requests the filter: its contents would compare wrongly
    // without it, so the read is unavailable, still without running it.
    fs::write(root.join("asset.dat"), "edited asset\n").unwrap();
    assert!(matches!(
        read_workspace_changes(&root).unwrap(),
        WorkspaceChangesData::Unavailable { .. }
    ));
    assert!(!marker.exists(), "a configured command ran");

    // The user's own Git does run it for the same repository.
    git(&root, &["status", "--porcelain"]);
    assert!(marker.exists());
}
