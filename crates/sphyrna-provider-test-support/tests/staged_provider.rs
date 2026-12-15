//! A staged provider launched as an adapter launches it: the peer sees the
//! staged variables over inherited ones, each launch is recorded, and an
//! answered launch never reaches the peer. The same test runs the shell
//! script on Unix and the peer with its sidecar on Windows.

use serde_json::Value;
use sphyrna_provider_test_support::staged_provider::{LaunchField, Rule, StagedProvider};
use std::{fs, path::PathBuf, process::Command};

/// A folder whose path has a space and a quote, removed when dropped.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let path =
            std::env::temp_dir().join(format!("sphyrna staged provider's {}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_staged_provider_gives_the_peer_its_variables_records_launches_and_answers() {
    let folder = Folder::new();
    let control = folder.0.join("control 'dir'");
    fs::create_dir(&control).unwrap();
    let home = folder.0.join("config home");
    fs::write(folder.0.join("value file"), "from file\n\n").unwrap();
    let record = folder.0.join("launch record");
    let provider = StagedProvider::new(env!("CARGO_BIN_EXE_sphyrna-scripted-claude"))
        .variable("SPHYRNA_CLAUDE_CONTROL_DIR", &control)
        .variable("CLAUDE_CONFIG_DIR", &home)
        .variable("SPHYRNA_STAGED_VALUE", "staged 'value' $HOME")
        .variable_from_file("SPHYRNA_STAGED_FILE", folder.0.join("value file"))
        .record(
            &record,
            '|',
            [
                LaunchField::Arguments,
                LaunchField::Argument(2),
                LaunchField::Phase(vec!["--resume".into(), "--safe-mode".into()]),
                LaunchField::Variable("SPHYRNA_STAGED_VALUE".into()),
                LaunchField::Variable("SPHYRNA_STAGED_FILE".into()),
                LaunchField::Variable("SPHYRNA_STAGED_UNSET".into()),
                LaunchField::VariableNames(vec!["SPHYRNA_STAGED_".into()]),
            ],
        )
        .rule(Rule::launch(&["auth", "login"]).stdout("answered").exit(0))
        .stage(&folder.0, "claude");
    let launch = |arguments: &[&str]| {
        Command::new(&provider)
            .args(arguments)
            .env("SPHYRNA_STAGED_VALUE", "inherited")
            .env("SPHYRNA_STAGED_OTHER", "kept")
            .env_remove("SPHYRNA_STAGED_UNSET")
            .output()
            .unwrap()
    };

    // The peer itself runs and sees the staged variables.
    let version = launch(&["--version"]);
    assert!(version.status.success(), "{version:?}");
    assert_eq!(
        String::from_utf8_lossy(&version.stdout),
        "2.1.311 (Claude Code)\n"
    );
    let probe: Value = serde_json::from_str(
        fs::read_to_string(control.join("version-probes.jsonl"))
            .unwrap()
            .trim(),
    )
    .unwrap();
    assert_eq!(probe["configHome"], serde_json::json!(home));

    // An answered launch is recorded and ends before the peer starts.
    let answered = launch(&["auth", "login", "--resume", "two words"]);
    assert!(answered.status.success(), "{answered:?}");
    assert_eq!(String::from_utf8_lossy(&answered.stdout), "answered\n");
    assert_eq!(
        fs::read_to_string(control.join("version-probes.jsonl"))
            .unwrap()
            .lines()
            .count(),
        1
    );

    let names = "SPHYRNA_STAGED_FILE SPHYRNA_STAGED_OTHER SPHYRNA_STAGED_VALUE ";
    assert_eq!(
        fs::read_to_string(&record).unwrap(),
        format!(
            "--version||--version|staged 'value' $HOME|from file||{names}\n\
             auth login --resume two words|login|--resume|staged 'value' $HOME|from file||{names}\n"
        )
    );
}
