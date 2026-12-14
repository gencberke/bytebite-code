//! Finding a provider's CLI (platform seam 4). On Windows a folder is
//! searched for `<binary>.exe`, then `<binary>.cmd`, never for the
//! extensionless shell script npm puts beside them; an npm `.cmd` shim is
//! resolved to the executable it runs, since an owned process never goes
//! through `cmd.exe`.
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
        let mut paths = match &self.path {
            Some(paths) => paths.clone(),
            None => crate::provider_path()
                .await
                .map(|path| std::env::split_paths(&path).collect())
                .unwrap_or_default(),
        };
        if let Some(home) = &self.home {
            paths.extend(executable.home_folders.iter().map(|folder| {
                folder
                    .split('/')
                    .fold(home.clone(), |path, part| path.join(part))
            }));
        }
        paths.extend(self.system.clone());
        let mut searched: Vec<PathBuf> = Vec::new();
        for path in paths.into_iter().filter(|path| searchable(path)) {
            if !searched.contains(&path) {
                searched.push(path);
            }
        }
        let product = executable.product;
        let found = searched
            .iter()
            .flat_map(|folder| candidates(folder, executable.binary))
            .find(|candidate| candidate.is_file())
            .ok_or_else(|| {
                let missing = format!(
                    "{product} is not available in PATH or supported install locations. \
                     Install {product} and retry setup."
                );
                if !executable.names_searched_folders {
                    return missing;
                }
                let searched = searched
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{missing} Searched: {searched}.")
            })?;
        launchable(found, product)
    }
}

/// Every folder is searched as given. The Windows rule below, skipping a
/// folder that is not a full path, would be right here too; it is not
/// applied because this behavior cannot be verified on macOS yet.
#[cfg(not(windows))]
fn searchable(_folder: &Path) -> bool {
    true
}

/// Only a full path is searched: an empty PATH entry (a trailing `;` is
/// common) or a relative one would search the app's working folder ahead of
/// the real install folders.
#[cfg(windows)]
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

#[cfg(not(windows))]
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

#[cfg(not(windows))]
fn launchable(found: PathBuf, product: &str) -> Result<PathBuf, String> {
    found
        .canonicalize()
        .map_err(|e| format!("{product} install path is unavailable: {e}"))
}

#[cfg(windows)]
fn launchable(found: PathBuf, product: &str) -> Result<PathBuf, String> {
    let shim = found
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("cmd"));
    let executable = if shim {
        shim_target(&found, product)?
    } else {
        found
    };
    executable
        .canonicalize()
        .map(plain_path)
        .map_err(|e| format!("{product} install path is unavailable: {e}"))
}

/// The executable an npm `.cmd` shim runs. npm writes the target as a quoted
/// path under `%dp0%`, the shim's own folder: a native executable for a
/// package that ships one (Claude Code's `bin\claude.exe`), or a JavaScript
/// file it runs through `node`, which cannot be started without that shim
/// yet.
#[cfg(windows)]
fn shim_target(shim: &Path, product: &str) -> Result<PathBuf, String> {
    use std::io::Read;
    const SHIM_LIMIT: u64 = 64 * 1024;
    let unusable = || {
        format!(
            "{product} is installed as a script shim ({}) that cannot be started yet. \
             Install {product}'s native executable and retry setup.",
            shim.display()
        )
    };
    let mut text = String::new();
    std::fs::File::open(shim)
        .and_then(|file| file.take(SHIM_LIMIT).read_to_string(&mut text))
        .map_err(|e| format!("{product} install path is unavailable: {e}"))?;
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
    if targets
        .iter()
        .any(|target| has_extension(target, &["js", "cjs", "mjs"]))
    {
        return Err(unusable());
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
    if !executable.is_file() {
        return Err(format!(
            "{product}'s shim {} runs {}, which is missing. Reinstall {product} and retry setup.",
            shim.display(),
            executable.display()
        ));
    }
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

/// `canonicalize` spells a Windows path in its verbatim form (`\\?\C:\…`),
/// which many programs cannot take as their own path. The plain spelling is
/// used when it names the same file, that is when it canonicalizes back to
/// the same verbatim path; a name Win32 would alter, such as one ending in a
/// dot or a space, keeps the verbatim form. A path longer than the classic
/// 260-character limit gets the plain spelling too, because Rust's own file
/// calls add the verbatim prefix to a long path before Win32 sees it: a
/// program without long-path support then fails to open it at its first
/// use, as it would have with that path anywhere else.
#[cfg(windows)]
pub(crate) fn plain_path(verbatim: PathBuf) -> PathBuf {
    let Some(text) = verbatim.to_str() else {
        return verbatim;
    };
    let plain = if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{share}")
    } else if let Some(drive) = text.strip_prefix(r"\\?\")
        && drive.as_bytes().get(1) == Some(&b':')
    {
        drive.to_owned()
    } else {
        return verbatim;
    };
    let plain = PathBuf::from(plain);
    if plain.canonicalize().is_ok_and(|again| again == verbatim) {
        plain
    } else {
        verbatim
    }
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
        /// The shim npm writes for a package that is a Node script.
        const SCRIPT_SHIM: &str = "@ECHO off\r\nGOTO start\r\n:find_dp0\r\nSET dp0=%~dp0\r\nEXIT /b\r\n:start\r\nSETLOCAL\r\nCALL :find_dp0\r\n\r\nIF EXIST \"%dp0%\\node.exe\" (\r\n  SET \"_prog=%dp0%\\node.exe\"\r\n) ELSE (\r\n  SET \"_prog=node\"\r\n  SET PATHEXT=%PATHEXT:;.JS;=;%\r\n)\r\n\r\nendLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & \"%_prog%\"  \"%dp0%\\node_modules\\@scope\\provider\\bin\\provider.js\" %*\r\n";

        fn search(folder: &Path) -> ExecutableSearch {
            ExecutableSearch::new(vec![folder.to_path_buf()], None, vec![])
        }

        fn verbatim(path: &Path) -> bool {
            path.as_os_str().to_string_lossy().starts_with(r"\\?\")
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

        #[tokio::test]
        async fn a_shim_that_runs_a_script_is_refused_with_a_reason() {
            let root = tempfile::tempdir().unwrap();
            std::fs::write(root.path().join("provider.cmd"), SCRIPT_SHIM).unwrap();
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

        #[test]
        fn a_name_win32_would_alter_keeps_its_verbatim_spelling() {
            let root = tempfile::tempdir().unwrap();
            let canonical = root.path().canonicalize().unwrap();
            assert!(verbatim(&canonical));
            assert!(!verbatim(&plain_path(canonical.clone())));
            // Win32 drops a trailing dot, so the plain spelling names another file.
            let dotted = PathBuf::from(format!("{}\\name.", canonical.display()));
            std::fs::write(&dotted, b"").unwrap();
            let kept = plain_path(dotted.canonicalize().unwrap());
            assert!(verbatim(&kept), "{}", kept.display());
        }
    }
}
