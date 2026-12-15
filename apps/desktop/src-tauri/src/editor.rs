use sphyrna_contracts::{EditorOpenRequest, EditorOpenResult, EditorPreference, path_spelling};
use sphyrna_engine::Engine;
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{process::Command, time::timeout};

pub(crate) struct EditorLaunch {
    executable: PathBuf,
    args: Vec<OsString>,
    editor_name: &'static str,
    result: EditorOpenResult,
}

struct EditorLocations {
    system_open: PathBuf,
    applications: Vec<PathBuf>,
    search_path: Vec<PathBuf>,
    current_directory: Option<PathBuf>,
}

/// `search_path` is the login shell's PATH that provider discovery found (GEN-128): an app
/// started from Finder or the Dock inherits a PATH without the user's command-line tools.
pub(crate) fn prepare(
    engine: &Engine,
    request: &EditorOpenRequest,
    search_path: Option<OsString>,
) -> Result<EditorLaunch, String> {
    if !cfg!(target_os = "macos") {
        return Err("Opening file links in an editor is currently supported on macOS.".into());
    }
    let applications = std::env::var_os("HOME")
        .filter(|home| Path::new(home).is_absolute())
        .and_then(|home| path_spelling::canonical(home).ok())
        .map(|home| home.join("Applications"))
        .into_iter()
        .chain([PathBuf::from("/Applications")])
        .collect();
    let search_path = search_path
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    let current_directory = std::env::current_dir()
        .ok()
        .and_then(|directory| path_spelling::canonical(directory).ok());
    let (workspace, preference) = engine.editor_context(&request.session_id)?;
    EditorLocations {
        system_open: PathBuf::from("/usr/bin/open"),
        applications,
        search_path,
        current_directory,
    }
    .prepare(&workspace, preference, request)
}

impl EditorLocations {
    fn prepare(
        &self,
        workspace: &Path,
        preference: EditorPreference,
        request: &EditorOpenRequest,
    ) -> Result<EditorLaunch, String> {
        if request.line == Some(0)
            || request.column == Some(0)
            || (request.line.is_none() && request.column.is_some())
        {
            return Err("Use a positive line number and, optionally, a positive column.".into());
        }
        let path = resolve_file(workspace, &request.path)?;
        let mut result = EditorOpenResult {
            position_forwarded: false,
            notice: None,
        };

        if preference == EditorPreference::System {
            if request.line.is_some() {
                result.notice = Some("The system text editor was asked to open the file. macOS cannot pass it a line or column from this link.".into());
            }
            return Ok(EditorLaunch {
                executable: self.system_open.clone(),
                args: vec!["-t".into(), "--".into(), path.into_os_string()],
                editor_name: "the system text editor",
                result,
            });
        }

        let (editor_name, bundle, command, commands) = match preference {
            EditorPreference::Vscode => {
                ("VS Code", "Visual Studio Code.app", "code", &["code"][..])
            }
            EditorPreference::Cursor => ("Cursor", "Cursor.app", "cursor", &["cursor", "code"][..]),
            EditorPreference::System => unreachable!("system text editor handled above"),
        };
        let executable = self
            .find_editor(workspace, bundle, command, commands)
            .ok_or_else(|| format!("{editor_name} was not found. Install it or add {command} to your PATH, then retry."))?;
        if path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("code-workspace"))
        {
            return Err(format!(
                "{editor_name} treats this file as a workspace. Choose System in Settings to open it as text."
            ));
        }
        let path_text = path.to_str().ok_or_else(|| {
            format!("{editor_name} cannot open this file because its path is not valid UTF-8.")
        })?;
        if path_text.ends_with([' ', '\t']) {
            return Err(format!(
                "{editor_name} cannot reliably open a file path ending in a space or tab. Choose System in Settings to open it as text."
            ));
        }
        let mut args = Vec::new();
        if preference == EditorPreference::Cursor {
            args.push("--classic".into());
        }
        match request.line {
            Some(line) if !path_text.contains(':') => {
                args.push("--goto".into());
                let mut target = format!("{path_text}:{line}");
                if let Some(column) = request.column {
                    target.push_str(&format!(":{column}"));
                }
                args.push(target.into());
                result.position_forwarded = true;
            }
            Some(_) => {
                result.notice = Some(format!(
                    "{editor_name} was asked to open the file. Its line and column syntax cannot safely address this path because it contains a colon."
                ));
                args.push(path.into_os_string());
            }
            None => args.push(path.into_os_string()),
        }
        Ok(EditorLaunch {
            executable,
            args,
            editor_name,
            result,
        })
    }

    fn find_editor(
        &self,
        workspace: &Path,
        bundle: &str,
        command: &str,
        bundle_commands: &[&str],
    ) -> Option<PathBuf> {
        let installed_bundle = self.applications.iter().find_map(|applications| {
            let bundle = applications.join(bundle);
            bundle_commands.iter().find_map(|name| {
                executable_file(&bundle.join("Contents/Resources/app/bin").join(name))
                    .filter(|candidate| candidate.starts_with(&bundle))
            })
        });
        installed_bundle.or_else(|| {
            let canonical_workspace = path_spelling::canonical(workspace).ok();
            let workspace = canonical_workspace.as_deref().unwrap_or(workspace);
            self.search_path
                .iter()
                .filter(|entry| entry.is_absolute())
                .filter_map(|entry| path_spelling::canonical(entry).ok())
                .find_map(|entry| {
                    if self.current_directory.as_ref() == Some(&entry)
                        || entry.starts_with(workspace)
                    {
                        return None;
                    }
                    executable_file(&entry.join(command)).filter(|candidate| {
                        !candidate.starts_with(workspace)
                            && candidate.parent() != self.current_directory.as_deref()
                    })
                })
        })
    }
}

fn executable_file(path: &Path) -> Option<PathBuf> {
    let path = path_spelling::canonical(path).ok()?;
    let metadata = path.metadata().ok()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o111 == 0 {
            return None;
        }
    }
    metadata.is_file().then_some(path)
}

fn resolve_file(workspace: &Path, path: &str) -> Result<PathBuf, String> {
    if path.is_empty() {
        return Err("The file reference has no path.".into());
    }
    let path = Path::new(path);
    let requested = if path.is_absolute() {
        path.to_owned()
    } else {
        if !workspace.is_absolute()
            || !path_spelling::canonical(workspace)
                .is_ok_and(|resolved| resolved == workspace && resolved.is_dir())
        {
            return Err("The Session workspace is unavailable. A relative file link needs its workspace folder.".into());
        }
        workspace.join(path)
    };
    let resolved = path_spelling::canonical(&requested)
        .map_err(|error| format!("Could not find or access the referenced file: {error}"))?;
    if !resolved.is_file() {
        return Err("The reference must name an existing regular file.".into());
    }
    Ok(resolved)
}

impl EditorLaunch {
    pub(crate) async fn run(self) -> Result<EditorOpenResult, String> {
        let name = self.editor_name;
        let status = timeout(
            Duration::from_secs(10),
            Command::new(&self.executable)
                .args(&self.args)
                // A trusted CLI can itself be a script. Its helper tools must not
                // resolve through the workspace, caller's directory or a relative PATH entry.
                .current_dir("/")
                .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
                .env_remove("ELECTRON_RUN_AS_NODE")
                .env_remove("VSCODE_IPC_HOOK_CLI")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .kill_on_drop(true)
                .status(),
        )
        .await
        .map_err(|_| format!("{name} did not respond to the request to open the file."))?
        .map_err(|error| format!("Could not launch {name}: {error}"))?;
        if !status.success() {
            return Err(format!("{name} could not open the file ({status})."));
        }
        Ok(self.result)
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::{
        fs,
        os::unix::fs::{PermissionsExt, symlink},
        sync::atomic::{AtomicU32, Ordering},
    };

    struct Fixture {
        root: PathBuf,
        workspace: PathBuf,
        locations: EditorLocations,
    }

    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
                "bytebite-code-editor-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&root).unwrap();
            let workspace = root.join("workspace");
            fs::create_dir(&workspace).unwrap();
            let locations = EditorLocations {
                system_open: root.join("system/open"),
                applications: vec![root.join("Applications")],
                search_path: vec![
                    PathBuf::from("relative"),
                    root.join("cwd"),
                    workspace.join("bin"),
                    root.join("bin"),
                ],
                current_directory: Some(root.join("cwd")),
            };
            Self {
                root,
                workspace,
                locations,
            }
        }

        fn launcher(&self, relative: &str, status: u8) -> PathBuf {
            let path = self.root.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(
                &path,
                format!(
                    r#"#!/bin/sh
[ -z "$VSCODE_IPC_HOOK_CLI" ] && [ -z "$ELECTRON_RUN_AS_NODE" ] || exit 95
printf '%s\0' "$@" > "${{0%/*}}/argv"
exit {status}
"#
                ),
            )
            .unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
            path
        }

        fn args(&self, launch: &Path) -> Vec<String> {
            let output = fs::read(launch.parent().unwrap().join("argv")).unwrap();
            output
                .strip_suffix(&[0])
                .unwrap()
                .split(|byte| *byte == 0)
                .map(|arg| String::from_utf8(arg.to_vec()).unwrap())
                .collect()
        }

        fn prepare(
            &self,
            editor: EditorPreference,
            path: &str,
            line: Option<u32>,
            column: Option<u32>,
        ) -> Result<EditorLaunch, String> {
            self.locations.prepare(
                &self.workspace,
                editor,
                &EditorOpenRequest {
                    session_id: "saved-session".into(),
                    path: path.into(),
                    line,
                    column,
                },
            )
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[tokio::test]
    async fn selected_editor_receives_exact_argv_from_a_bundle_or_absolute_path() {
        let fixture = Fixture::new();
        let code = fixture.launcher(
            "Applications/Visual Studio Code.app/Contents/Resources/app/bin/code",
            0,
        );
        let cursor = fixture.launcher("bin/cursor", 0);
        fixture.launcher("cwd/cursor", 23);
        let untrusted = fixture.launcher("workspace/bin/cursor", 24);
        symlink(untrusted, fixture.root.join("bin/code")).unwrap();

        let name = "quoted 'file' $(nothing).rs";
        let file = fixture.workspace.join(name);
        fs::write(&file, "text").unwrap();
        let launch = fixture
            .prepare(EditorPreference::Vscode, name, Some(17), Some(3))
            .unwrap();
        let result = launch.run().await.unwrap();
        assert!(result.position_forwarded);
        assert_eq!(result.notice, None);
        assert_eq!(
            fixture.args(&code),
            ["--goto".into(), format!("{}:17:3", file.display())]
        );

        let launch = fixture
            .prepare(
                EditorPreference::Cursor,
                file.to_str().unwrap(),
                Some(25),
                None,
            )
            .unwrap();
        assert!(launch.run().await.unwrap().position_forwarded);
        assert_eq!(
            fixture.args(&cursor),
            [
                "--classic".into(),
                "--goto".into(),
                format!("{}:25", file.display())
            ]
        );
        assert!(!fixture.root.join("cwd/argv").exists());
        assert!(!fixture.workspace.join("bin/argv").exists());
    }

    #[tokio::test]
    async fn system_opens_a_script_as_text_and_unrepresentable_positions_are_explained() {
        let fixture = Fixture::new();
        let system = fixture.launcher("system/open", 0);
        let cursor = fixture.launcher("bin/cursor", 0);
        let target = fixture.launcher("workspace/run this.command", 19);

        let result = fixture
            .prepare(EditorPreference::System, "run this.command", Some(3), None)
            .unwrap()
            .run()
            .await
            .unwrap();
        assert_eq!(
            fixture.args(&system),
            ["-t", "--", target.to_str().unwrap()]
        );
        assert!(!fixture.workspace.join("argv").exists());
        assert!(!result.position_forwarded);
        assert!(
            result
                .notice
                .unwrap()
                .contains("macOS cannot pass it a line or column")
        );

        let file = fixture.workspace.join("file:12");
        fs::write(&file, "text").unwrap();
        let result = fixture
            .prepare(EditorPreference::Cursor, "file:12", Some(7), Some(2))
            .unwrap()
            .run()
            .await
            .unwrap();
        assert_eq!(fixture.args(&cursor), ["--classic", file.to_str().unwrap()]);
        assert!(!result.position_forwarded);
        assert!(result.notice.unwrap().contains("contains a colon"));
    }

    #[tokio::test]
    async fn missing_targets_unavailable_editors_and_launcher_failures_are_explicit() {
        let fixture = Fixture::new();
        let path = fixture.workspace.join("existing.txt");
        fs::write(&path, "text").unwrap();
        fs::create_dir(fixture.workspace.join("Example.app")).unwrap();

        let error =
            |editor, path, line, column| fixture.prepare(editor, path, line, column).err().unwrap();
        assert!(error(EditorPreference::System, "missing", None, None).contains("referenced file"));
        assert!(
            error(EditorPreference::System, "Example.app", None, None).contains("regular file")
        );
        assert!(
            error(EditorPreference::System, "existing.txt", None, Some(1))
                .contains("positive line")
        );

        fixture.launcher("cwd/code", 19);
        let redirected = fixture.launcher("workspace/bin/code", 20);
        fs::create_dir(fixture.root.join("bin")).unwrap();
        symlink(redirected, fixture.root.join("bin/code")).unwrap();
        assert!(
            error(EditorPreference::Vscode, "existing.txt", None, None)
                .contains("VS Code was not found")
        );
        assert!(!fixture.root.join("system/argv").exists());

        let cursor = fixture.launcher("bin/cursor", 17);
        let launch = fixture
            .prepare(EditorPreference::Cursor, "existing.txt", None, None)
            .unwrap();
        assert!(launch.run().await.unwrap_err().contains("17"));
        let launch = fixture
            .prepare(EditorPreference::Cursor, "existing.txt", None, None)
            .unwrap();
        fs::remove_file(cursor).unwrap();
        assert!(
            launch
                .run()
                .await
                .unwrap_err()
                .contains("Could not launch Cursor")
        );
    }
}
