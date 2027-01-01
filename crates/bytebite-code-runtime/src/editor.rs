use bytebite_code_contracts::{
    EditorOpenRequest, EditorOpenResult, EditorPreference, path_spelling,
};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

pub struct EditorLaunch {
    executable: PathBuf,
    args: Vec<OsString>,
    editor_name: &'static str,
    result: EditorOpenResult,
}

struct EditorLocations {
    /// The system's text-open command; absent where the platform has none yet.
    system_open: Option<PathBuf>,
    /// Where editors install: Applications folders on macOS, program folders on Windows.
    applications: Vec<PathBuf>,
    search_path: Vec<PathBuf>,
    current_directory: Option<PathBuf>,
}

/// The editors the app knows, and where each platform keeps them.
struct KnownEditor {
    name: &'static str,
    /// macOS: the app bundle and the launchers inside it.
    #[cfg_attr(windows, allow(dead_code))]
    bundle: &'static str,
    #[cfg_attr(windows, allow(dead_code))]
    bundle_commands: &'static [&'static str],
    /// The launcher on PATH: `code`, or on Windows `code.cmd`.
    command: &'static str,
    /// Windows: the install folder and the editor's own executable in it.
    #[cfg_attr(not(windows), allow(dead_code))]
    install_folder: &'static str,
    #[cfg_attr(not(windows), allow(dead_code))]
    executable: &'static str,
}

const VSCODE: KnownEditor = KnownEditor {
    name: "VS Code",
    bundle: "Visual Studio Code.app",
    bundle_commands: &["code"],
    command: "code",
    install_folder: "Microsoft VS Code",
    executable: "Code.exe",
};

const CURSOR: KnownEditor = KnownEditor {
    name: "Cursor",
    bundle: "Cursor.app",
    bundle_commands: &["cursor", "code"],
    command: "cursor",
    install_folder: "cursor",
    executable: "Cursor.exe",
};

/// Prepare a launch on a blocking worker. The host supplies the workspace and
/// committed editor preference read together for the requested Session.
/// `search_path` is the login shell's PATH that provider discovery found (GEN-128): an app
/// started from Finder or the Dock inherits a PATH without the user's command-line tools.
pub fn prepare(
    workspace: &Path,
    preference: EditorPreference,
    request: &EditorOpenRequest,
    search_path: Option<OsString>,
) -> Result<EditorLaunch, String> {
    let locations = EditorLocations::of_this_system(search_path)?;
    locations.prepare(workspace, preference, request)
}

/// The PATH entries and the folder the app runs in, as the search compares them.
fn search_locations(search_path: Option<OsString>) -> (Vec<PathBuf>, Option<PathBuf>) {
    let search_path = search_path
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    let current_directory = std::env::current_dir()
        .ok()
        .and_then(|directory| path_spelling::canonical(directory).ok());
    (search_path, current_directory)
}

impl EditorLocations {
    #[cfg(target_os = "macos")]
    fn of_this_system(search_path: Option<OsString>) -> Result<Self, String> {
        let applications = std::env::var_os("HOME")
            .filter(|home| Path::new(home).is_absolute())
            .and_then(|home| path_spelling::canonical(home).ok())
            .map(|home| home.join("Applications"))
            .into_iter()
            .chain([PathBuf::from("/Applications")])
            .collect();
        let (search_path, current_directory) = search_locations(search_path);
        Ok(Self {
            system_open: Some(PathBuf::from("/usr/bin/open")),
            applications,
            search_path,
            current_directory,
        })
    }

    /// A user install lies under the profile's `Programs` folder, a machine install under
    /// Program Files.
    #[cfg(windows)]
    fn of_this_system(search_path: Option<OsString>) -> Result<Self, String> {
        let program_folder = |variable: &str, below: &str| {
            std::env::var_os(variable)
                .filter(|folder| Path::new(folder).is_absolute())
                .and_then(|folder| path_spelling::canonical(Path::new(&folder).join(below)).ok())
        };
        let applications = [
            program_folder("LOCALAPPDATA", "Programs"),
            program_folder("ProgramFiles", ""),
        ]
        .into_iter()
        .flatten()
        .collect();
        let (search_path, current_directory) = search_locations(search_path);
        Ok(Self {
            system_open: system_notepad(),
            applications,
            search_path,
            current_directory,
        })
    }

    #[cfg(target_os = "linux")]
    fn of_this_system(search_path: Option<OsString>) -> Result<Self, String> {
        use gio::{AppInfo, DesktopAppInfo, prelude::Cast};
        // Resolve the registered plain-text editor independently of the target file.
        // Opening the target via its own MIME association could execute it.
        let system_open = AppInfo::default_for_type("text/plain", false)
            .and_then(|app| app.downcast::<DesktopAppInfo>().ok())
            .and_then(|app| app.filename())
            .filter(|path| path.is_absolute());
        let (search_path, current_directory) = search_locations(search_path);
        Ok(Self {
            system_open,
            applications: Vec::new(),
            search_path,
            current_directory,
        })
    }

    #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
    fn of_this_system(search_path: Option<OsString>) -> Result<Self, String> {
        let _ = search_locations(search_path);
        Err("Opening file links in an editor is not available on this platform yet.".into())
    }
}

// A file association can execute the file. Always send it as a document to
// the OS text editor, located independently of the workspace and PATH.
#[cfg(windows)]
fn system_notepad() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let mut directory = [0u16; 32768];
    // SAFETY: the buffer has the advertised capacity in UTF-16 units.
    let n = unsafe {
        windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(
            directory.as_mut_ptr(),
            directory.len() as u32,
        )
    } as usize;
    if n == 0 || n >= directory.len() {
        return None;
    }
    executable_file(&PathBuf::from(OsString::from_wide(&directory[..n])).join("notepad.exe"))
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
            let Some(system_open) = &self.system_open else {
                return Err(
                    "The system text editor is unavailable. Choose VS Code or Cursor in Settings."
                        .into(),
                );
            };
            if request.line.is_some() {
                let platform = if cfg!(windows) {
                    "Windows"
                } else if cfg!(target_os = "linux") {
                    "Linux"
                } else {
                    "macOS"
                };
                result.notice = Some(format!(
                    "The system text editor was asked to open the file. {platform} cannot pass it a line or column from this link."
                ));
            }
            return Ok(EditorLaunch {
                #[cfg(target_os = "linux")]
                executable: "/usr/bin/gio".into(),
                #[cfg(target_os = "linux")]
                args: vec![
                    "launch".into(),
                    system_open.clone().into_os_string(),
                    path.into_os_string(),
                ],
                #[cfg(not(target_os = "linux"))]
                executable: system_open.clone(),
                #[cfg(windows)]
                args: vec![path.into_os_string()],
                #[cfg(not(any(windows, target_os = "linux")))]
                args: vec!["-t".into(), "--".into(), path.into_os_string()],
                editor_name: "the system text editor",
                result,
            });
        }

        let editor = match preference {
            EditorPreference::Vscode => &VSCODE,
            EditorPreference::Cursor => &CURSOR,
            EditorPreference::System => unreachable!("system text editor handled above"),
        };
        let (editor_name, command) = (editor.name, editor.command);
        let executable = self.find_editor(workspace, editor).ok_or_else(|| {
            format!(
                "{editor_name} was not found. Install it or add {command} to your PATH, then retry."
            )
        })?;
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
            Some(line) if !colon_in_path(path_text) => {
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

    fn find_editor(&self, workspace: &Path, editor: &KnownEditor) -> Option<PathBuf> {
        let installed = self
            .applications
            .iter()
            .find_map(|applications| installed_editor(applications, editor));
        installed.or_else(|| {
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
                    path_editor(&entry, editor).filter(|candidate| {
                        !candidate.starts_with(workspace)
                            && candidate.parent() != self.current_directory.as_deref()
                    })
                })
        })
    }
}

/// The editor inside its own install, never a file a link redirects elsewhere.
#[cfg(not(windows))]
fn installed_editor(applications: &Path, editor: &KnownEditor) -> Option<PathBuf> {
    let bundle = applications.join(editor.bundle);
    editor.bundle_commands.iter().find_map(|name| {
        executable_file(&bundle.join("Contents/Resources/app/bin").join(name))
            .filter(|candidate| candidate.starts_with(&bundle))
    })
}

#[cfg(windows)]
fn installed_editor(applications: &Path, editor: &KnownEditor) -> Option<PathBuf> {
    let folder = applications.join(editor.install_folder);
    executable_file(&folder.join(editor.executable)).filter(|candidate| {
        candidate.starts_with(&folder) && is_editor_executable(candidate, editor)
    })
}

#[cfg(not(windows))]
fn path_editor(entry: &Path, editor: &KnownEditor) -> Option<PathBuf> {
    executable_file(&entry.join(editor.command))
}

/// The editor's own executable in a PATH entry, or the one its `.cmd` launcher runs. The
/// launcher itself is never run: a batch file goes through the command interpreter.
#[cfg(windows)]
fn path_editor(entry: &Path, editor: &KnownEditor) -> Option<PathBuf> {
    executable_file(&entry.join(editor.executable))
        .or_else(|| launcher_target(&entry.join(format!("{}.cmd", editor.command))))
        .filter(|candidate| is_editor_executable(candidate, editor))
}

#[cfg(windows)]
fn is_editor_executable(path: &Path, editor: &KnownEditor) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case(editor.executable))
}

/// The executable a VS Code style launcher starts: its line `"%~dp0..\Code.exe" ...` names it
/// relative to the launcher's folder. Read as text; anything else names nothing.
#[cfg(windows)]
fn launcher_target(launcher: &Path) -> Option<PathBuf> {
    use std::io::Read;
    const LIMIT: u64 = 64 * 1024;
    let launcher = executable_file(launcher)?;
    let mut text = String::new();
    std::fs::File::open(&launcher)
        .ok()?
        .take(LIMIT)
        .read_to_string(&mut text)
        .ok()?;
    let folder = launcher.parent()?;
    text.lines().find_map(|line| {
        let quoted = line
            .trim_start()
            .trim_start_matches('@')
            .strip_prefix('"')?;
        let relative = quoted[..quoted.find('"')?].strip_prefix("%~dp0")?;
        // A rooted remainder would leave the launcher's folder when joined.
        if relative.contains('%')
            || Path::new(relative).has_root()
            || !relative
                .rsplit('.')
                .next()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
        {
            return None;
        }
        executable_file(&folder.join(relative))
    })
}

/// The editors read `path:line:column` from the right, so a colon in the path could be read as
/// a position. A Windows drive's colon (`C:\`) cannot.
fn colon_in_path(path: &str) -> bool {
    let after_drive = match path.as_bytes() {
        [drive, b':', b'\\', ..] if drive.is_ascii_alphabetic() => &path[2..],
        _ => path,
    };
    after_drive.contains(':')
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
            return Err("The session workspace is unavailable. A relative file link needs its workspace folder.".into());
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
    #[cfg(not(windows))]
    pub async fn run(self) -> Result<EditorOpenResult, String> {
        use std::{process::Stdio, time::Duration};
        use tokio::{process::Command, time::timeout};
        let name = self.editor_name;
        let mut command = Command::new(&self.executable);
        #[cfg(target_os = "linux")]
        if let Some(name) = bytebite_code_runtime::app_only_variable() {
            command.env_remove(name);
        }
        let status = timeout(
            Duration::from_secs(10),
            command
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

    /// The editor's own executable, started apart from the app: it outlives it, has no console
    /// and holds none of the app's handles. A first instance is the editor itself, so nothing
    /// waits for it to end.
    #[cfg(windows)]
    pub async fn run(self) -> Result<EditorOpenResult, String> {
        detached_start::start(&self.executable, &self.args)
            .map_err(|error| format!("Could not launch {}: {error}", self.editor_name))?;
        Ok(self.result)
    }
}

/// `CreateProcessW` with no inherited handles. The standard library's process start passes
/// every inheritable handle, among them the pipe ends of a provider being started at that moment,
/// which a long-lived editor would then hold open.
#[cfg(windows)]
mod detached_start {
    use std::{
        ffi::{OsStr, OsString},
        io,
        os::windows::{
            ffi::OsStrExt,
            io::{FromRawHandle, OwnedHandle},
        },
        path::Path,
    };
    use windows_sys::Win32::{
        Foundation::{CloseHandle, ERROR_ACCESS_DENIED},
        System::Threading::{
            CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP, CREATE_UNICODE_ENVIRONMENT,
            CreateProcessW, DETACHED_PROCESS, PROCESS_INFORMATION, STARTUPINFOW,
        },
    };

    /// What the editor's own launcher clears or must not see: Electron would run as Node, or
    /// hand the request to the window of the terminal the app was started from.
    const WITHHELD: [&str; 3] = ["ELECTRON_RUN_AS_NODE", "VSCODE_IPC_HOOK_CLI", "VSCODE_DEV"];

    /// Starts `executable` in its own folder; returns the process for a test to watch.
    pub(super) fn start(executable: &Path, args: &[OsString]) -> io::Result<OwnedHandle> {
        let application = wide(executable.as_os_str());
        let mut command_line = command_line(executable.as_os_str(), args);
        let environment = environment_block(std::env::vars_os());
        let folder = executable.parent().map(|folder| wide(folder.as_os_str()));
        let startup = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            ..Default::default()
        };
        let base = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_UNICODE_ENVIRONMENT;
        // Out of any job the app runs in, so it outlives the app; a job that forbids that keeps it.
        let mut result = create(
            &application,
            &mut command_line,
            &environment,
            folder.as_deref(),
            &startup,
            base | CREATE_BREAKAWAY_FROM_JOB,
        );
        if matches!(&result, Err(error) if error.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32))
        {
            result = create(
                &application,
                &mut command_line,
                &environment,
                folder.as_deref(),
                &startup,
                base,
            );
        }
        let information = result?;
        // SAFETY: both handles were just returned to this process and are closed or owned once.
        unsafe {
            CloseHandle(information.hThread);
            Ok(OwnedHandle::from_raw_handle(information.hProcess))
        }
    }

    fn create(
        application: &[u16],
        command_line: &mut [u16],
        environment: &[u16],
        folder: Option<&[u16]>,
        startup: &STARTUPINFOW,
        flags: u32,
    ) -> io::Result<PROCESS_INFORMATION> {
        let mut information = PROCESS_INFORMATION::default();
        // SAFETY: every string is NUL-terminated and outlives the call; the command line is
        // writable as the call requires; `bInheritHandles` is FALSE.
        let created = unsafe {
            CreateProcessW(
                application.as_ptr(),
                command_line.as_mut_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                0,
                flags,
                environment.as_ptr().cast(),
                folder.map_or(std::ptr::null(), <[u16]>::as_ptr),
                startup,
                &mut information,
            )
        };
        if created == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(information)
    }

    fn wide(text: &OsStr) -> Vec<u16> {
        text.encode_wide().chain([0]).collect()
    }

    /// Each argument quoted as the C runtime's parser reads it back.
    pub(super) fn command_line(executable: &OsStr, args: &[OsString]) -> Vec<u16> {
        let mut line = Vec::new();
        for (index, arg) in std::iter::once(executable)
            .chain(args.iter().map(OsString::as_os_str))
            .enumerate()
        {
            if index > 0 {
                line.push(u16::from(b' '));
            }
            quote(arg, &mut line);
        }
        line.push(0);
        line
    }

    fn quote(arg: &OsStr, line: &mut Vec<u16>) {
        let units: Vec<u16> = arg.encode_wide().collect();
        let plain = !units.is_empty()
            && !units.iter().any(|&unit| {
                unit == u16::from(b' ') || unit == u16::from(b'\t') || unit == u16::from(b'"')
            });
        if plain {
            line.extend(units);
            return;
        }
        line.push(u16::from(b'"'));
        let mut backslashes = 0;
        for unit in units {
            if unit == u16::from(b'\\') {
                backslashes += 1;
                continue;
            }
            // Backslashes before a quote are doubled, and the quote escaped.
            let doubled = if unit == u16::from(b'"') {
                backslashes * 2 + 1
            } else {
                backslashes
            };
            line.extend(std::iter::repeat_n(u16::from(b'\\'), doubled));
            backslashes = 0;
            line.push(unit);
        }
        // Before the closing quote, too.
        line.extend(std::iter::repeat_n(u16::from(b'\\'), backslashes * 2));
        line.push(u16::from(b'"'));
    }

    /// The app's environment without `WITHHELD`, sorted by name as Windows keeps it.
    pub(super) fn environment_block(
        variables: impl Iterator<Item = (OsString, OsString)>,
    ) -> Vec<u16> {
        let mut kept: Vec<(OsString, OsString)> = variables
            .filter(|(name, _)| {
                !WITHHELD.iter().any(|withheld| {
                    name.to_str()
                        .is_some_and(|name| name.eq_ignore_ascii_case(withheld))
                })
            })
            .collect();
        kept.sort_by_key(|(name, _)| name.to_string_lossy().to_uppercase());
        let mut block = Vec::new();
        for (name, value) in kept {
            block.extend(name.encode_wide());
            block.push(u16::from(b'='));
            block.extend(value.encode_wide());
            block.push(0);
        }
        if block.is_empty() {
            block.push(0);
        }
        block.push(0);
        block
    }
}

#[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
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
                system_open: Some(root.join("system/open")),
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

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn system_sends_an_executable_to_the_text_handler_as_a_document() {
        let mut fixture = Fixture::new();
        let editor = fixture.launcher("system/editor", 0);
        let desktop = fixture.root.join("system/Test Editor.desktop");
        fs::write(
            &desktop,
            format!(
                "[Desktop Entry]\nType=Application\nName=Test Editor\nExec=\"{}\" %f\n",
                editor.display()
            ),
        )
        .unwrap();
        fixture.locations.system_open = Some(desktop);
        let target = fixture.launcher("workspace/run 'this'.sh", 19);
        let result = fixture
            .prepare(EditorPreference::System, "run 'this'.sh", Some(3), None)
            .unwrap()
            .run()
            .await
            .unwrap();
        assert!(!result.position_forwarded);
        assert!(result.notice.unwrap().contains("Linux"));
        let expected = format!("{}\0", target.display()).into_bytes();
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            while fs::read(fixture.root.join("system/argv")).ok().as_ref() != Some(&expected) {
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("the editor did not receive the file");
        assert!(!fixture.workspace.join("argv").exists());
    }

    #[cfg(target_os = "macos")]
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

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;
    use std::{
        fs,
        os::windows::io::AsRawHandle,
        sync::atomic::{AtomicU32, Ordering},
        time::{Duration, Instant},
    };

    /// VS Code's `resources/win32/bin/code.cmd`, as its installer writes it for `Code.exe`.
    const VSCODE_LAUNCHER: &str = "@echo off\r\nsetlocal\r\nset VSCODE_DEV=\r\nset ELECTRON_RUN_AS_NODE=1\r\n\"%~dp0..\\Code.exe\" \"%~dp0..\\resources\\app\\out\\cli.js\" %*\r\nIF %ERRORLEVEL% NEQ 0 EXIT /b %ERRORLEVEL%\r\nendlocal\r\n";

    struct Fixture {
        root: PathBuf,
        workspace: PathBuf,
        locations: EditorLocations,
    }

    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let root = path_spelling::canonical(std::env::temp_dir())
                .unwrap()
                .join(format!(
                    "bytebite-code-editor-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
            fs::create_dir(&root).unwrap();
            let workspace = root.join("workspace");
            fs::create_dir(&workspace).unwrap();
            let locations = EditorLocations {
                system_open: None,
                applications: vec![root.join("Programs")],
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

        /// A file at `relative` with `text`; an editor executable is never run by these tests.
        fn file(&self, relative: &str, text: &str) -> PathBuf {
            let path = self.root.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, text).unwrap();
            path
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

    fn args(launch: &EditorLaunch) -> Vec<String> {
        launch
            .args
            .iter()
            .map(|arg| arg.to_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn installed_editors_open_with_their_own_executable_and_a_position_after_a_drive() {
        let fixture = Fixture::new();
        let code = fixture.file("Programs/Microsoft VS Code/Code.exe", "");
        let cursor = fixture.file("Programs/cursor/Cursor.exe", "");
        fixture.file("workspace/quoted 'file' $(nothing).rs", "text");
        let file = fixture.workspace.join("quoted 'file' $(nothing).rs");

        let launch = fixture
            .prepare(
                EditorPreference::Vscode,
                "quoted 'file' $(nothing).rs",
                Some(17),
                Some(3),
            )
            .unwrap();
        assert_eq!(launch.executable, code);
        assert_eq!(
            args(&launch),
            ["--goto".into(), format!("{}:17:3", file.display())]
        );
        assert!(
            launch.result.position_forwarded,
            "a drive's colon is not a position"
        );

        let launch = fixture
            .prepare(
                EditorPreference::Cursor,
                file.to_str().unwrap(),
                Some(25),
                None,
            )
            .unwrap();
        assert_eq!(launch.executable, cursor);
        assert_eq!(
            args(&launch),
            [
                "--classic".into(),
                "--goto".into(),
                format!("{}:25", file.display())
            ]
        );
    }

    #[test]
    fn a_launcher_naming_a_rooted_path_names_nothing() {
        let fixture = Fixture::new();
        // The drive root's own Code.exe would be meant if the rooted remainder were joined.
        let rooted = fixture.file("bin/code.cmd", "@\"%~dp0\\..\\Code.exe\" %*\r\n");
        fixture.file("Code.exe", "");
        assert_eq!(launcher_target(&rooted), None);
        let beside = fixture.file("bin/cursor.cmd", "@\"%~dp0..\\Code.exe\" %*\r\n");
        assert!(launcher_target(&beside).is_some());
    }

    #[test]
    fn a_launcher_on_path_resolves_to_the_editor_it_starts_and_untrusted_ones_are_passed_over() {
        let mut fixture = Fixture::new();
        fixture.file("workspace/existing.txt", "text");
        // Before the trusted entry: the app's folder and the workspace, each with a launcher.
        fixture.file("cwd/code.cmd", VSCODE_LAUNCHER);
        fixture.file("cwd/Code.exe", "");
        fixture.file("workspace/bin/code.cmd", VSCODE_LAUNCHER);
        fixture.file("workspace/Code.exe", "");
        // A trusted entry whose launcher points into the workspace names nothing.
        fixture.file("bin/code.cmd", "@\"%~dp0..\\workspace\\Code.exe\" %*\r\n");
        let error = fixture
            .prepare(EditorPreference::Vscode, "existing.txt", None, None)
            .err()
            .unwrap();
        assert!(error.contains("VS Code was not found"), "{error}");

        // VS Code installed elsewhere, its bin folder on PATH after the rest.
        let code = fixture.file("VS Code/Code.exe", "");
        fixture.file("VS Code/bin/code.cmd", VSCODE_LAUNCHER);
        let bin = fixture.root.join("VS Code/bin");
        fixture.locations.search_path.push(bin);
        let launch = fixture
            .prepare(EditorPreference::Vscode, "existing.txt", Some(4), None)
            .unwrap();
        assert_eq!(
            launch.executable, code,
            "the editor, never the batch launcher"
        );

        // A `cursor.cmd` that starts something else (an npm shim) is not Cursor.
        fixture.file(
            "bin/cursor.cmd",
            "@\"%~dp0\\node.exe\" \"%~dp0\\cursor.js\" %*\r\n",
        );
        fixture.file("bin/node.exe", "");
        let error = fixture
            .prepare(EditorPreference::Cursor, "existing.txt", None, None)
            .err()
            .unwrap();
        assert!(error.contains("Cursor was not found"), "{error}");
    }

    #[test]
    fn system_opens_scripts_with_notepad_as_one_absolute_document_argument() {
        let fixture = Fixture::new();
        fixture.file("workspace/run me & exit.cmd", "exit 1");
        let target = fixture.workspace.join("run me & exit.cmd");
        fixture.file("workspace/notepad.exe", "not the editor");
        let launch =
            EditorLocations::of_this_system(Some(fixture.workspace.clone().into_os_string()))
                .unwrap()
                .prepare(
                    &fixture.workspace,
                    EditorPreference::System,
                    &EditorOpenRequest {
                        session_id: "saved-session".into(),
                        path: "run me & exit.cmd".into(),
                        line: Some(3),
                        column: None,
                    },
                )
                .unwrap();
        assert_eq!(launch.executable.file_name().unwrap(), "notepad.exe");
        assert!(!launch.executable.starts_with(&fixture.workspace));
        assert_eq!(launch.args, [target.into_os_string()]);
        assert!(!launch.result.position_forwarded);
        assert!(launch.result.notice.unwrap().contains("Windows"));
    }

    #[test]
    fn each_argument_reaches_the_editor_as_it_was_given() {
        use windows_sys::Win32::{Foundation::LocalFree, UI::Shell::CommandLineToArgvW};
        let given: Vec<OsString> = [
            "--goto",
            r"C:\a folder\file.rs:3:1",
            r#"quote " inside"#,
            r"trailing\",
            r"spaced trailing\ ",
            "",
            r"back\\slashes",
        ]
        .map(OsString::from)
        .to_vec();
        let line =
            detached_start::command_line(r"C:\Program Files\Editor\Code.exe".as_ref(), &given);
        let mut count = 0;
        // SAFETY: `line` is NUL-terminated; the returned array is freed once below.
        let parsed = unsafe {
            let argv = CommandLineToArgvW(line.as_ptr(), &mut count);
            assert!(!argv.is_null());
            let parsed: Vec<String> = (0..count as usize)
                .map(|index| {
                    let arg = *argv.add(index);
                    let length = (0..).take_while(|&at| *arg.add(at) != 0).count();
                    String::from_utf16(std::slice::from_raw_parts(arg, length)).unwrap()
                })
                .collect();
            LocalFree(argv.cast());
            parsed
        };
        let mut expected = vec![r"C:\Program Files\Editor\Code.exe".to_owned()];
        expected.extend(given.iter().map(|arg| arg.to_str().unwrap().to_owned()));
        assert_eq!(parsed, expected);
    }

    #[test]
    fn the_editor_never_sees_electron_node_mode_or_another_editor_window() {
        let block = detached_start::environment_block(
            [
                ("Path", r"C:\Windows"),
                ("electron_run_as_node", "1"),
                ("VSCODE_IPC_HOOK_CLI", r"\\.\pipe\x"),
                ("VSCODE_DEV", "1"),
                ("APPDATA", r"C:\Users\u\AppData\Roaming"),
            ]
            .into_iter()
            .map(|(name, value)| (OsString::from(name), OsString::from(value))),
        );
        let text = String::from_utf16(&block).unwrap();
        assert_eq!(
            text,
            "APPDATA=C:\\Users\\u\\AppData\\Roaming\0Path=C:\\Windows\0\0"
        );
    }

    /// The start passes no handle: an inheritable pipe end the app holds is not kept open by the
    /// started program, so its reader sees the end as soon as the app closes it.
    #[test]
    fn a_started_program_holds_none_of_the_apps_inheritable_handles() {
        use windows_sys::Win32::{
            Foundation::{CloseHandle, ERROR_BROKEN_PIPE, HANDLE, WAIT_TIMEOUT},
            Security::SECURITY_ATTRIBUTES,
            Storage::FileSystem::ReadFile,
            System::{
                Pipes::CreatePipe,
                Threading::{TerminateProcess, WaitForSingleObject},
            },
        };
        let system = std::env::var_os("SystemRoot").expect("SystemRoot is set");
        // A long-lived program without a window that every Windows has.
        let ping = PathBuf::from(system).join(r"System32\PING.EXE");
        let inheritable = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: std::ptr::null_mut(),
            bInheritHandle: 1,
        };
        let (mut read, mut write): (HANDLE, HANDLE) = (std::ptr::null_mut(), std::ptr::null_mut());
        // SAFETY: both out-pointers are valid; the handles are closed below.
        assert_ne!(
            unsafe { CreatePipe(&mut read, &mut write, &inheritable, 0) },
            0
        );
        let started = detached_start::start(&ping, &["-n".into(), "10".into(), "127.0.0.1".into()]);
        // SAFETY: `write` is this test's own pipe end.
        unsafe { CloseHandle(write) };
        let process = started.expect("ping starts");
        let began = Instant::now();
        let mut byte = 0u8;
        let mut count = 0;
        // SAFETY: `read` is this test's own pipe end; one byte fits.
        let ended = unsafe { ReadFile(read, &mut byte, 1, &mut count, std::ptr::null_mut()) };
        let error = std::io::Error::last_os_error().raw_os_error();
        // SAFETY: the process handle is owned by `process`; it is ended and waited for here.
        let still_running = unsafe {
            let still_running = WaitForSingleObject(process.as_raw_handle(), 0) == WAIT_TIMEOUT;
            TerminateProcess(process.as_raw_handle(), 1);
            WaitForSingleObject(process.as_raw_handle(), 5_000);
            CloseHandle(read);
            still_running
        };
        assert_eq!(ended, 0, "nothing was written");
        assert_eq!(error, Some(ERROR_BROKEN_PIPE as i32));
        assert!(still_running, "the pipe ended while the program still ran");
        assert!(began.elapsed() < Duration::from_secs(5));
    }
}
