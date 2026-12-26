//! Finding a provider's CLI (platform seam 4). On Windows a folder is
//! searched for `<binary>.exe`, then `<binary>.cmd`, never for the
//! extensionless shell script npm puts beside them; an npm `.cmd` shim is
//! resolved to what it runs, since an owned process never goes through
//! `cmd.exe`: a native executable, or a Node script, which the owned process
//! start runs with `node.exe` as the shim would (`node_script`). The script
//! is then the provider's executable, as on macOS, where npm's link to it
//! resolves to the same script.
#[cfg(windows)]
use bytebite_code_contracts::path_spelling;
use bytebite_code_provider::InspectionError;
use std::path::{Path, PathBuf};

/// One provider CLI as the executable search looks for it.
pub struct ProviderExecutable {
    /// File name of the CLI inside each searched folder, without extension.
    pub binary: &'static str,
    /// Product name used in setup messages.
    pub product: &'static str,
    /// Folders under the home folder this provider installs into, in search
    /// order, `/`-separated.
    pub home_folders: &'static [&'static str],
    /// Whether a failed search names every folder it looked in.
    pub names_searched_folders: bool,
}

/// Where to look for a provider CLI: PATH (or the login shell's provider PATH),
/// then the provider's home folders, then system folders.
#[derive(Clone)]
pub struct ExecutableSearch {
    path: Option<Vec<PathBuf>>,
    home: Option<PathBuf>,
    system: Vec<PathBuf>,
}
impl ExecutableSearch {
    pub fn environment() -> Self {
        Self {
            path: None,
            home: environment_home(),
            system: system_folders(),
        }
    }
    pub fn new(path: Vec<PathBuf>, home: Option<PathBuf>, system: Vec<PathBuf>) -> Self {
        Self {
            path: Some(path),
            home,
            system,
        }
    }
    /// The first existing `executable.binary` in search order, as a path
    /// the provider can be started from.
    pub async fn resolve(&self, executable: &ProviderExecutable) -> Result<PathBuf, String> {
        self.resolve_for_check(executable)
            .await
            .map_err(|error| error.message)
    }

    pub async fn resolve_for_check(
        &self,
        executable: &ProviderExecutable,
    ) -> Result<PathBuf, InspectionError> {
        let selected = self.locate(executable).await?;
        #[cfg(windows)]
        return Ok(selected);
        #[cfg(not(windows))]
        tokio::fs::canonicalize(selected).await.map_err(|e| {
            InspectionError::from(format!(
                "{} install path is unavailable: {e}",
                executable.product
            ))
        })
    }

    /// Keep the selected Unix link for installer ownership checks. On Windows
    /// both maintenance and launch need the program named by the npm shim.
    pub async fn locate(
        &self,
        executable: &ProviderExecutable,
    ) -> Result<PathBuf, InspectionError> {
        let mut paths = match &self.path {
            Some(paths) => paths.clone(),
            None => crate::provider_path()
                .await
                .map(|path| std::env::split_paths(&path).collect())
                .unwrap_or_default(),
        };
        #[cfg(windows)]
        let path = paths.clone();
        if let Some(home) = &self.home {
            paths.extend(executable.home_folders.iter().map(|folder| {
                folder
                    .split('/')
                    .fold(home.clone(), |path, part| path.join(part))
            }));
        }
        #[cfg(windows)]
        if self.path.is_none() {
            // PowerShell installers use the Windows profile even when a shell set HOME.
            if let Some(profile) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
                paths.extend(executable.home_folders.iter().map(|dir| profile.join(dir)));
            }
            if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
                match executable.binary {
                    "agy" => paths.push(local.join(r"agy\bin")),
                    "codex" => paths.push(local.join(r"Programs\OpenAI\Codex\bin")),
                    _ => {}
                }
                paths.push(local.join(r"Microsoft\WinGet\Links"));
            }
        }
        paths.extend(self.system.clone());
        let mut searched: Vec<PathBuf> = Vec::new();
        for path in paths.into_iter().filter(|path| searchable(path)) {
            if !searched.contains(&path) {
                searched.push(path);
            }
        }
        let product = executable.product;
        let binary = executable.binary;
        let names_searched_folders = executable.names_searched_folders;
        tokio::task::spawn_blocking(move || {
            let mut files = searched
                .iter()
                .flat_map(|folder| candidates(folder, binary))
                .filter(|candidate| candidate.is_file());
            #[cfg(not(windows))]
            if let Some(found) = files.next() {
                return Ok(found);
            }
            #[cfg(windows)]
            {
                let mut first_error = None;
                for candidate in &mut files {
                    match launchable(candidate, product, &path) {
                        Ok(found) => return Ok(found),
                        // A stale npm shim must not hide a working native install later in the search.
                        Err(error) => {
                            first_error.get_or_insert(error);
                        }
                    }
                }
                if let Some(error) = first_error {
                    return Err(error);
                }
            }

            let missing = format!(
                "{product} is not available in PATH or supported install locations. \
                     Install {product} and retry setup."
            );
            if !names_searched_folders {
                return Err(InspectionError::missing(missing));
            }
            let searched = searched
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(", ");
            Err(InspectionError::missing(format!(
                "{missing} Searched: {searched}."
            )))
        })
        .await
        .map_err(|error| format!("{product} install search failed: {error}"))?
    }
}

/// Every folder is searched as given. The Windows rule below, skipping a
/// folder that is not a full path, would be right here too; it is not
/// applied because this behavior cannot be verified on macOS yet.
#[cfg(not(any(windows, target_os = "linux")))]
fn searchable(_folder: &Path) -> bool {
    true
}

/// Only a full path is searched: an empty PATH entry (a trailing `;` is
/// common) or a relative one would search the app's working folder ahead of
/// the real install folders.
#[cfg(any(windows, target_os = "linux"))]
fn searchable(folder: &Path) -> bool {
    folder.is_absolute()
}

#[cfg(not(windows))]
fn environment_home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

#[cfg(windows)]
fn environment_home() -> Option<PathBuf> {
    home_folder(std::env::var_os("HOME"), std::env::var_os("USERPROFILE"))
}

/// `HOME` when it is set, as some Windows shells do, else the profile folder.
#[cfg(windows)]
fn home_folder(
    home: Option<std::ffi::OsString>,
    profile: Option<std::ffi::OsString>,
) -> Option<PathBuf> {
    home.filter(|home| !home.is_empty())
        .or(profile.filter(|profile| !profile.is_empty()))
        .map(PathBuf::from)
}

#[cfg(target_os = "linux")]
fn system_folders() -> Vec<PathBuf> {
    ["/usr/local/bin", "/usr/bin", "/bin", "/snap/bin"]
        .map(PathBuf::from)
        .into()
}

#[cfg(not(any(windows, target_os = "linux")))]
fn system_folders() -> Vec<PathBuf> {
    vec!["/opt/homebrew/bin".into(), "/usr/local/bin".into()]
}

/// Where npm installs global packages for this user.
#[cfg(windows)]
fn system_folders() -> Vec<PathBuf> {
    std::env::var_os("APPDATA")
        .filter(|folder| !folder.is_empty())
        .map(|folder| PathBuf::from(folder).join("npm"))
        .into_iter()
        .collect()
}

#[cfg(not(windows))]
fn candidates(folder: &Path, binary: &str) -> Vec<PathBuf> {
    vec![folder.join(binary)]
}

#[cfg(windows)]
fn candidates(folder: &Path, binary: &str) -> Vec<PathBuf> {
    vec![
        folder.join(format!("{binary}.exe")),
        folder.join(format!("{binary}.cmd")),
    ]
}

#[cfg(windows)]
fn launchable(found: PathBuf, product: &str, path: &[PathBuf]) -> Result<PathBuf, InspectionError> {
    let shim = found
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("cmd"));
    let executable = if shim {
        shim_target(&found, product, path)?
    } else {
        found
    };
    path_spelling::canonical(executable).map_err(|e| {
        let message = format!("{product} install path is unavailable: {e}");
        if e.kind() == std::io::ErrorKind::NotFound {
            InspectionError::missing(message)
        } else {
            InspectionError::from(message)
        }
    })
}

/// What an npm `.cmd` shim runs. npm writes the target as a quoted path
/// under `%dp0%`, the shim's own folder: a native executable for a package
/// that ships one (Claude Code's `bin\claude.exe`), or, for a package whose
/// command is a Node script (Codex's `bin\codex.js`), that script, which the
/// shim runs with `%dp0%\node.exe` when it exists, else `node` from PATH.
/// The script is returned only when that `node.exe` exists now, so a missing
/// Node.js is reported here rather than when the provider starts.
#[cfg(windows)]
fn shim_target(shim: &Path, product: &str, path: &[PathBuf]) -> Result<PathBuf, InspectionError> {
    use std::io::Read;
    const SHIM_LIMIT: u64 = 64 * 1024;
    let unusable = || {
        InspectionError::from(format!(
            "{product} is installed as a script shim ({}) that cannot be started yet. \
             Install {product}'s native executable and retry setup.",
            shim.display()
        ))
    };
    let mut text = String::new();
    std::fs::File::open(shim)
        .and_then(|file| file.take(SHIM_LIMIT).read_to_string(&mut text))
        .map_err(|e| {
            let message = format!("{product} install path is unavailable: {e}");
            if e.kind() == std::io::ErrorKind::NotFound {
                InspectionError::missing(message)
            } else {
                InspectionError::from(message)
            }
        })?;
    let folder = shim.parent().ok_or_else(unusable)?;
    // Every other piece between quotes is quoted text.
    let targets: Vec<PathBuf> = text
        .split('"')
        .skip(1)
        .step_by(2)
        .filter_map(|quoted| shim_path(folder, quoted))
        .collect();
    let has_extension = |path: &Path, extensions: &[&str]| {
        path.extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                extensions
                    .iter()
                    .any(|wanted| extension.eq_ignore_ascii_case(wanted))
            })
    };
    let missing = |target: &Path| {
        InspectionError::missing(format!(
            "{product}'s shim {} runs {}, which is missing. Reinstall {product} and retry setup.",
            shim.display(),
            target.display()
        ))
    };
    let require_file = |target: &Path| match std::fs::metadata(target) {
        Ok(meta) if meta.is_file() => Ok(()),
        Ok(_) => Err(unusable()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(missing(target)),
        Err(e) => Err(InspectionError::from(format!(
            "{product} install path is unavailable: {e}"
        ))),
    };
    let mut scripts = targets
        .iter()
        .filter(|target| crate::node_script::is_script(target));
    if let Some(script) = scripts.next() {
        // npm's shim for a Node script names the `node.exe` it prefers,
        // `%dp0%\node.exe`, and that one script.
        if scripts.any(|other| other != script) || !targets.contains(&folder.join("node.exe")) {
            return Err(unusable());
        }
        require_file(script)?;
        // The `node.exe` the owned process start will choose for it.
        if crate::node_script::node_for_script(script, path).is_none() {
            return Err(InspectionError::from(format!(
                "{product} is installed as a Node script ({}) and Node.js was not found \
                 beside its shim or in PATH. Install Node.js and retry setup.",
                script.display()
            )));
        }
        return Ok(script.clone());
    }
    let executable = targets
        .into_iter()
        .find(|target| {
            has_extension(target, &["exe"])
                && !target
                    .file_name()
                    .is_some_and(|name| name.eq_ignore_ascii_case("node.exe"))
        })
        .ok_or_else(unusable)?;
    require_file(&executable)?;
    Ok(executable)
}

/// A quoted `%dp0%\…` path of a shim, inside the shim's folder.
#[cfg(windows)]
fn shim_path(folder: &Path, quoted: &str) -> Option<PathBuf> {
    let rest = quoted
        .strip_prefix("%dp0%")
        .or_else(|| quoted.strip_prefix("%~dp0"))?;
    let mut path = folder.to_path_buf();
    for part in rest.split(['\\', '/']).filter(|part| !part.is_empty()) {
        if matches!(part, "." | "..") || part.contains(['%', ':', '*', '?', '<', '>', '|']) {
            return None;
        }
        path.push(part);
    }
    (path != folder).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLI: ProviderExecutable = ProviderExecutable {
        binary: "provider",
        product: "Provider",
        home_folders: &[".local/bin"],
        names_searched_folders: true,
    };

    /// Install the CLI in `folder` under the name the search looks for.
    fn install(folder: &Path) -> PathBuf {
        std::fs::create_dir_all(folder).unwrap();
        let name = if cfg!(windows) {
            "provider.exe"
        } else {
            "provider"
        };
        let path = folder.join(name);
        std::fs::write(&path, b"").unwrap();
        path
    }

    fn same_file(left: &Path, right: &Path) -> bool {
        left.canonicalize().unwrap() == right.canonicalize().unwrap()
    }

    #[tokio::test]
    async fn path_comes_before_home_folders_and_home_folders_before_system_folders() {
        let root = tempfile::tempdir().unwrap();
        let (path, home, system) = (
            root.path().join("path"),
            root.path().join("home"),
            root.path().join("system"),
        );
        let in_system = install(&system);
        let in_home = install(&home.join(".local").join("bin"));
        let search = |path: Vec<PathBuf>| {
            ExecutableSearch::new(path, Some(home.clone()), vec![system.clone()])
        };
        let found = search(vec![path.clone()]).resolve(&CLI).await.unwrap();
        assert!(same_file(&found, &in_home), "{}", found.display());
        let in_path = install(&path);
        let found = search(vec![path.clone()]).resolve(&CLI).await.unwrap();
        assert!(same_file(&found, &in_path));
        std::fs::remove_dir_all(home.join(".local")).unwrap();
        std::fs::remove_dir_all(&path).unwrap();
        let found = search(vec![path]).resolve(&CLI).await.unwrap();
        assert!(same_file(&found, &in_system));
    }

    #[tokio::test]
    async fn a_missing_cli_names_every_folder_searched() {
        let root = tempfile::tempdir().unwrap();
        let error = ExecutableSearch::new(vec![root.path().join("a")], None, vec![])
            .resolve(&CLI)
            .await
            .unwrap_err();
        assert!(error.starts_with("Provider is not available"), "{error}");
        assert!(error.contains(&root.path().join("a").display().to_string()));
    }

    #[cfg(windows)]
    mod windows {
        use super::*;

        /// The shim npm writes for Claude Code, from a real install.
        const NATIVE_SHIM: &str = "@ECHO off\r\nGOTO start\r\n:find_dp0\r\nSET dp0=%~dp0\r\nEXIT /b\r\n:start\r\nSETLOCAL\r\nCALL :find_dp0\r\n\"%dp0%\\node_modules\\@anthropic-ai\\claude-code\\bin\\claude.exe\"   %*\r\n";
        /// The shim npm writes for Codex, a Node script, from a real install
        /// (Codex 0.177.4).
        const SCRIPT_SHIM: &str = "@ECHO off\r\nGOTO start\r\n:find_dp0\r\nSET dp0=%~dp0\r\nEXIT /b\r\n:start\r\nSETLOCAL\r\nCALL :find_dp0\r\n\r\nIF EXIST \"%dp0%\\node.exe\" (\r\n  SET \"_prog=%dp0%\\node.exe\"\r\n) ELSE (\r\n  SET \"_prog=node\"\r\n  SET PATHEXT=%PATHEXT:;.JS;=;%\r\n)\r\n\r\nendLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & \"%_prog%\"  \"%dp0%\\node_modules\\@openai\\codex\\bin\\codex.js\" %*\r\n";

        fn search(folder: &Path) -> ExecutableSearch {
            ExecutableSearch::new(vec![folder.to_path_buf()], None, vec![])
        }

        fn verbatim(path: &Path) -> bool {
            path.as_os_str().to_string_lossy().starts_with(r"\\?\")
        }

        #[tokio::test]
        async fn a_stale_npm_shim_does_not_hide_a_working_native_install() {
            let root = tempfile::tempdir().unwrap();
            std::fs::write(root.path().join("provider.cmd"), NATIVE_SHIM).unwrap();
            let bin = root.path().join("native");
            let native = install(&bin);
            let search = ExecutableSearch::new(vec![root.path().to_owned()], None, vec![bin]);
            assert!(same_file(&search.resolve(&CLI).await.unwrap(), &native));
        }

        #[tokio::test]
        async fn an_executable_comes_before_a_shim_and_a_shell_script_is_never_taken() {
            let root = tempfile::tempdir().unwrap();
            std::fs::write(root.path().join("provider"), b"#!/bin/sh\n").unwrap();
            assert!(search(root.path()).resolve(&CLI).await.is_err());
            std::fs::write(root.path().join("provider.cmd"), SCRIPT_SHIM).unwrap();
            let executable = install(root.path());
            let found = search(root.path()).resolve(&CLI).await.unwrap();
            assert!(same_file(&found, &executable));
            assert!(!verbatim(&found), "{}", found.display());
        }

        #[tokio::test]
        async fn an_npm_shim_resolves_to_the_executable_it_runs() {
            let root = tempfile::tempdir().unwrap();
            std::fs::write(root.path().join("provider.cmd"), NATIVE_SHIM).unwrap();
            let missing = search(root.path()).resolve(&CLI).await.unwrap_err();
            assert!(missing.contains("which is missing"), "{missing}");
            let bin = root
                .path()
                .join("node_modules")
                .join("@anthropic-ai")
                .join("claude-code")
                .join("bin");
            std::fs::create_dir_all(&bin).unwrap();
            std::fs::write(bin.join("claude.exe"), b"").unwrap();
            let found = search(root.path()).resolve(&CLI).await.unwrap();
            assert!(same_file(&found, &bin.join("claude.exe")));
            assert!(!verbatim(&found), "{}", found.display());
        }

        /// A Node script's shim resolves to the script once both it and
        /// `node.exe` exist; the owned process start runs it with that Node.
        #[tokio::test]
        async fn a_node_script_shim_resolves_to_its_script_when_node_is_found() {
            let root = tempfile::tempdir().unwrap();
            let prefix = root.path().join("npm");
            let nodejs = root.path().join("nodejs");
            std::fs::create_dir_all(&prefix).unwrap();
            std::fs::create_dir_all(&nodejs).unwrap();
            std::fs::write(prefix.join("provider.cmd"), SCRIPT_SHIM).unwrap();
            let search =
                || ExecutableSearch::new(vec![prefix.clone(), nodejs.clone()], None, vec![]);
            let script = prefix.join("node_modules\\@openai\\codex\\bin\\codex.js");
            let missing = search().resolve(&CLI).await.unwrap_err();
            assert!(
                missing.contains("which is missing") && missing.contains("codex.js"),
                "{missing}"
            );
            std::fs::create_dir_all(script.parent().unwrap()).unwrap();
            std::fs::write(&script, b"#!/usr/bin/env node\n").unwrap();
            let no_node = search().resolve(&CLI).await.unwrap_err();
            assert!(
                no_node.starts_with("Provider is installed as a Node script (")
                    && no_node.contains("Node.js was not found"),
                "{no_node}"
            );
            // Node from PATH, as the shim runs `node` without one beside it.
            std::fs::write(nodejs.join("node.exe"), b"").unwrap();
            let found = search().resolve(&CLI).await.unwrap();
            assert!(same_file(&found, &script), "{}", found.display());
            assert!(!verbatim(&found), "{}", found.display());
            // Node beside the shim, and none in PATH.
            std::fs::remove_file(nodejs.join("node.exe")).unwrap();
            std::fs::write(prefix.join("node.exe"), b"").unwrap();
            let found = search().resolve(&CLI).await.unwrap();
            assert!(same_file(&found, &script), "{}", found.display());
        }

        #[tokio::test]
        async fn a_shim_that_runs_neither_is_refused_with_a_reason() {
            let root = tempfile::tempdir().unwrap();
            let script = root
                .path()
                .join("node_modules\\@openai\\codex\\bin\\codex.js");
            std::fs::create_dir_all(script.parent().unwrap()).unwrap();
            std::fs::write(&script, b"").unwrap();
            std::fs::write(root.path().join("node.exe"), b"").unwrap();
            // A script run by something other than npm's own choice of Node.
            std::fs::write(
                root.path().join("provider.cmd"),
                "@echo off\r\n\"%dp0%\\tools\\runner.exe\" \"%dp0%\\node_modules\\@openai\\codex\\bin\\codex.js\" %*\r\n",
            )
            .unwrap();
            let error = search(root.path()).resolve(&CLI).await.unwrap_err();
            assert!(error.contains("script shim"), "{error}");
            std::fs::write(
                root.path().join("provider.cmd"),
                "@echo off\r\nexit /b 1\r\n",
            )
            .unwrap();
            let error = search(root.path()).resolve(&CLI).await.unwrap_err();
            assert!(error.contains("script shim"), "{error}");
        }

        #[tokio::test]
        async fn an_empty_or_relative_path_entry_is_never_searched() {
            // A folder reachable by a relative name from the working folder,
            // holding a CLI that must not be found that way.
            let working = std::env::current_dir().unwrap();
            let planted = tempfile::tempdir_in(&working).unwrap();
            install(planted.path());
            let relative = PathBuf::from(planted.path().file_name().unwrap());
            assert!(relative.join("provider.exe").is_file());
            let installed = tempfile::tempdir().unwrap();
            let real = install(installed.path());
            let found = ExecutableSearch::new(
                vec![PathBuf::new(), relative.clone()],
                None,
                vec![installed.path().to_path_buf()],
            )
            .resolve(&CLI)
            .await
            .unwrap();
            assert!(same_file(&found, &real), "{}", found.display());
            let error = ExecutableSearch::new(vec![PathBuf::new(), relative.clone()], None, vec![])
                .resolve(&CLI)
                .await
                .unwrap_err();
            assert!(error.contains("Searched: ."), "{error}");
        }

        #[test]
        fn home_falls_back_to_the_profile_folder() {
            let profile: Option<std::ffi::OsString> = Some("C:\\Users\\someone".into());
            assert_eq!(
                home_folder(None, profile.clone()),
                Some(PathBuf::from("C:\\Users\\someone"))
            );
            assert_eq!(
                home_folder(Some("".into()), profile.clone()),
                Some(PathBuf::from("C:\\Users\\someone"))
            );
            assert_eq!(
                home_folder(Some("D:\\home".into()), profile),
                Some(PathBuf::from("D:\\home"))
            );
            assert_eq!(home_folder(None, None), None);
        }
    }
}
