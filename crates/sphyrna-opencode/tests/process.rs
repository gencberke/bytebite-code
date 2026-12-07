#![cfg(target_os = "macos")]
//! The OpenCode adapter's checks against the scripted peer, through real
//! owned processes.
use sphyrna_contracts::ProviderCompatibility;
use sphyrna_opencode::{ExecutableSearch, OpenCodeProvider};
use sphyrna_provider::Provider;
use std::{os::unix::fs::PermissionsExt, path::PathBuf};

struct Fixture {
    root: tempfile::TempDir,
    provider: OpenCodeProvider,
}

impl Fixture {
    fn new(scenario: &str) -> Self {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("workspace")).unwrap();
        let peer = std::env::var("SPHYRNA_TEST_OPENCODE").unwrap_or_else(|_| {
            let executable = std::env::current_exe().unwrap();
            let parent = executable.parent().unwrap();
            [
                parent.join("sphyrna-scripted-opencode"),
                parent.join("../sphyrna-scripted-opencode"),
            ]
            .into_iter()
            .find(|path| path.is_file())
            .expect("build the scripted OpenCode peer first")
            .canonicalize()
            .unwrap()
            .to_string_lossy()
            .into_owned()
        });
        let quote = |text: &str| format!("'{}'", text.replace('\'', "'\\''"));
        let executable = root.path().join("opencode");
        let script = format!(
            "#!/bin/sh\n\
             export SPHYRNA_OPENCODE_SCENARIO={}\n\
             printf '%s\\n' \"$*\" >> {}\n\
             exec {} \"$@\"\n",
            quote(scenario),
            quote(root.path().join("launches").to_str().unwrap()),
            quote(&peer)
        );
        std::fs::write(&executable, script).unwrap();
        std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o755)).unwrap();
        Self {
            provider: OpenCodeProvider::new(executable),
            root,
        }
    }

    fn workspace(&self) -> PathBuf {
        self.root.path().join("workspace")
    }

    /// The arguments of every launch, in order.
    fn launches(&self) -> Vec<String> {
        std::fs::read_to_string(self.root.path().join("launches"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

#[tokio::test]
async fn checks_read_the_version_and_models_without_a_conversation() {
    let fixture = Fixture::new("text");
    let availability = fixture
        .provider
        .inspect(fixture.workspace(), None)
        .await
        .unwrap();
    assert_eq!(availability.version, "2.4.2");
    assert_eq!(availability.compatibility, ProviderCompatibility::Supported);
    assert_eq!(
        availability
            .models
            .iter()
            .map(|model| (model.id.as_str(), model.efforts.len(), model.is_default))
            .collect::<Vec<_>>(),
        [
            ("opencode/deepseek-v4.1-flash-free", 0, true),
            ("opencode/big-pickle", 0, false),
            ("opencode-go/kimi-k3", 0, false),
        ]
    );
    // No `acp` process, so no conversation and no login, and no plain
    // `models`, which would leave OpenCode's background service running.
    assert_eq!(fixture.launches(), ["--version", "--standalone models"]);

    let failing = Fixture::new("no-models");
    let error = failing
        .provider
        .inspect(failing.workspace(), None)
        .await
        .unwrap_err();
    assert_eq!(error, "OpenCode did not list its models.");
}

#[tokio::test]
async fn an_older_version_warns_and_still_lists_its_models() {
    let fixture = Fixture::new("old-version");
    let availability = fixture
        .provider
        .inspect(fixture.workspace(), None)
        .await
        .unwrap();
    assert_eq!(availability.version, "2.3.0");
    assert_eq!(
        availability.compatibility,
        ProviderCompatibility::Unsupported {
            message:
                "OpenCode 2.3.0 is outside the supported range. Install OpenCode 2.4.2 or newer."
                    .into()
        }
    );
    assert_eq!(availability.models.len(), 3);
}

#[tokio::test]
async fn a_missing_executable_names_the_folders_searched() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let on_path = root.path().join("bin");
    let system = root.path().join("system");
    let provider = OpenCodeProvider::installed(ExecutableSearch::new(
        vec![on_path.clone()],
        Some(home.clone()),
        vec![system.clone()],
    ));
    let error = provider
        .inspect(root.path().into(), None)
        .await
        .unwrap_err();
    assert_eq!(
        error,
        format!(
            "OpenCode is not available in PATH or supported install locations. \
             Install OpenCode and retry setup. Searched: {}, {}, {}.",
            on_path.display(),
            home.join(".opencode/bin").display(),
            system.display()
        )
    );

    // An executable found in OpenCode's own install folder is used.
    std::fs::create_dir_all(home.join(".opencode/bin")).unwrap();
    let fixture = Fixture::new("text");
    std::os::unix::fs::symlink(
        fixture.root.path().join("opencode"),
        home.join(".opencode/bin/opencode"),
    )
    .unwrap();
    let availability = provider.inspect(root.path().into(), None).await.unwrap();
    assert_eq!(availability.version, "2.4.2");

    let configured = OpenCodeProvider::new(root.path().join("missing/opencode"));
    assert_eq!(
        configured
            .inspect(root.path().into(), None)
            .await
            .unwrap_err(),
        format!(
            "OpenCode is not available at {}. Install OpenCode or correct the executable path and retry setup.",
            root.path().join("missing/opencode").display()
        )
    );
}
