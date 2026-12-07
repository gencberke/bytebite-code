use crate::{Job, provider_path};
use async_trait::async_trait;
use sphyrna_provider::{
    RuntimeRegistry,
    compatibility::stable_release,
    maintenance::{FOUND_TTL, MISSING_TTL, ProviderInstallation},
};
use std::{
    collections::{BTreeMap, VecDeque},
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};
use tokio::{io::AsyncReadExt, sync::Mutex, time::timeout};

const PROBE_TIMEOUT: Duration = Duration::from_secs(10);
const UPDATE_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const PROBE_LIMIT: usize = 256 * 1024;
const OUTPUT_LIMIT: usize = 4 * 1024;

#[derive(Clone, Copy)]
pub enum Cli {
    Codex,
    Claude,
}

impl Cli {
    fn package(self) -> &'static str {
        match self {
            Self::Codex => "@openai/codex",
            Self::Claude => "@anthropic-ai/claude-code",
        }
    }

    fn command(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
        }
    }

    fn brew_name(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude-code",
        }
    }
}

struct Command {
    executable: PathBuf,
    arguments: Vec<String>,
}

impl Command {
    fn new(executable: PathBuf, arguments: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            executable,
            arguments: arguments.into_iter().map(Into::into).collect(),
        }
    }

    fn identity(&self) -> String {
        format!("{:?}:{:?}", self.executable, self.arguments)
    }
}

enum Latest {
    Brew {
        command: Command,
        cask: bool,
        name: String,
    },
    Package(Command),
    Mise(Command),
}

impl Latest {
    fn command(&self) -> &Command {
        match self {
            Self::Brew { command, .. } | Self::Package(command) | Self::Mise(command) => command,
        }
    }

    fn version(&self, output: &[u8]) -> Option<String> {
        let value = match self {
            Self::Brew { cask, name, .. } => {
                let json: serde_json::Value = serde_json::from_slice(output).ok()?;
                let entry = json
                    .get(if *cask { "casks" } else { "formulae" })?
                    .as_array()?
                    .iter()
                    .find(|entry| {
                        entry
                            .get(if *cask { "token" } else { "name" })
                            .and_then(|v| v.as_str())
                            == Some(name.as_str())
                    })?;
                if *cask {
                    entry.get("version")?
                } else {
                    entry.get("versions")?.get("stable")?
                }
                .as_str()?
                .to_owned()
            }
            Self::Package(_) => serde_json::from_slice::<String>(output).ok()?,
            Self::Mise(_) => String::from_utf8(output.to_vec()).ok()?,
        };
        let value = value.trim().strip_prefix('v').unwrap_or(value.trim());
        stable_release(value)?;
        Some(value.to_owned())
    }
}

struct Installation {
    display: String,
    identity: String,
    latest: Option<Latest>,
    update: Option<Command>,
    limit: Duration,
}

impl Installation {
    fn managed(display: String, latest: Latest, update: Command, writable: bool) -> Self {
        let identity = update.identity();
        Self {
            display,
            identity,
            latest: Some(latest),
            update: writable.then_some(update),
            limit: UPDATE_TIMEOUT,
        }
    }

    fn manual(display: String) -> Self {
        Self {
            identity: display.clone(),
            display,
            latest: None,
            update: None,
            limit: UPDATE_TIMEOUT,
        }
    }
}

type VersionCache = Mutex<BTreeMap<String, (Instant, Option<String>)>>;
static VERSIONS: OnceLock<VersionCache> = OnceLock::new();
// Package managers can share a prefix or a metadata database. Keep one installer
// transaction in flight even when multiple provider kinds have eligible actions.
static INSTALLER: Mutex<()> = Mutex::const_new(());

#[async_trait]
impl ProviderInstallation for Installation {
    fn identity(&self) -> String {
        self.identity.clone()
    }

    fn command(&self) -> String {
        self.display.clone()
    }

    fn can_update(&self) -> bool {
        self.update.is_some()
    }

    async fn latest(&self, fresh: bool, registry: Arc<dyn RuntimeRegistry>) -> Option<String> {
        let latest = self.latest.as_ref()?;
        let key = latest.command().identity();
        let mut cache = VERSIONS.get_or_init(VersionCache::default).lock().await;
        cache.retain(|_, (checked, version)| checked.elapsed() < ttl(version));
        if !fresh && let Some((_, version)) = cache.get(&key) {
            return version.clone();
        }
        let version = match probe(latest.command(), registry).await {
            Some(output) => latest.version(&output),
            None => None,
        };
        cache.insert(key, (Instant::now(), version.clone()));
        version
    }

    async fn update(
        &self,
        registry: Arc<dyn RuntimeRegistry>,
        progress: &mut (dyn FnMut(String) + Send),
    ) -> Result<Option<String>, String> {
        let command = self
            .update
            .as_ref()
            .ok_or("This installer requires a manual update.")?;
        let _installer = INSTALLER.lock().await;
        if !executable_file(&command.executable) {
            return Err("The installer is no longer executable.".into());
        }
        let args: Vec<_> = command.arguments.iter().map(String::as_str).collect();
        let (mut job, input, mut output) =
            Job::spawn_installer(&command.executable, &std::env::temp_dir(), &args, registry)
                .await?;
        drop(input);
        let mut tail = VecDeque::with_capacity(OUTPUT_LIMIT);
        let mut line = Vec::new();
        let read = timeout(self.limit, async {
            let mut chunk = [0; 4096];
            let mut stderr = None;
            let mut tick = tokio::time::interval(Duration::from_millis(250));
            loop {
                let size = tokio::select! {
                    _ = tick.tick() => {
                        let latest = job.latest_stderr_line();
                        if latest != stderr && let Some(value) = latest.as_ref() {
                            progress(value.clone());
                        }
                        stderr = latest;
                        continue;
                    }
                    result = output.read(&mut chunk) => result.map_err(|error| error.to_string())?,
                };
                if size == 0 {
                    break;
                }
                let mut latest_line = None;
                for &byte in &chunk[..size] {
                    if tail.len() == OUTPUT_LIMIT {
                        tail.pop_front();
                    }
                    tail.push_back(byte);
                    if matches!(byte, b'\n' | b'\r') {
                        latest_line = clean_output(&line).or(latest_line);
                        line.clear();
                    } else if line.len() < OUTPUT_LIMIT {
                        line.push(byte);
                    }
                }
                if let Some(value) = latest_line {
                    progress(value);
                }
            }
            if let Some(value) = clean_output(&line) {
                progress(value);
            }
            job.version_status()
        })
        .await;
        let stderr = job.failure_detail().await;
        let output = clean_output(tail.make_contiguous());
        // The installer's own result decides the outcome; cleanup only adds to it.
        let result = match read {
            Ok(Ok(status)) if status.success => Ok(()),
            Ok(Ok(status)) => Err(stderr
                .or(output)
                .or(status.error)
                .unwrap_or_else(|| "The installer exited unsuccessfully.".into())),
            Ok(Err(error)) => Err(stderr.or(output).unwrap_or(error)),
            Err(_) => Err(stderr.or(output).map_or_else(
                || "The installer timed out.".into(),
                |output| format!("The installer timed out. {output}"),
            )),
        };
        let cleanup = job
            .cleanup_async()
            .await
            .map_err(|error| format!("The installer's processes were not cleaned up: {error}"));
        match result {
            Ok(()) => Ok(cleanup.err()),
            Err(error) => Err(crate::with_cleanup_error(error, &cleanup)),
        }
    }
}

fn ttl(version: &Option<String>) -> Duration {
    if version.is_some() {
        FOUND_TTL
    } else {
        MISSING_TTL
    }
}

fn clean_output(bytes: &[u8]) -> Option<String> {
    let value = String::from_utf8_lossy(bytes);
    #[cfg(target_os = "macos")]
    let value = crate::stderr_tail::terminal_text(&value);
    let value: String = value
        .trim_start_matches('�')
        .chars()
        .filter(|ch| !ch.is_control() || matches!(ch, '\n' | '\t'))
        .collect();
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

async fn probe(command: &Command, registry: Arc<dyn RuntimeRegistry>) -> Option<Vec<u8>> {
    let args: Vec<_> = command.arguments.iter().map(String::as_str).collect();
    let (mut job, input, output) = Job::spawn_probe(
        &command.executable,
        &std::env::temp_dir(),
        &args,
        Some(registry),
        None,
        crate::ProcessPolicy::default(),
    )
    .await
    .ok()?;
    drop(input);
    let result = timeout(PROBE_TIMEOUT, async {
        let mut bytes = Vec::new();
        output
            .take((PROBE_LIMIT + 1) as u64)
            .read_to_end(&mut bytes)
            .await
            .ok()?;
        (bytes.len() <= PROBE_LIMIT && job.version_status().ok()?.success).then_some(bytes)
    })
    .await
    .ok()
    .flatten();
    job.cleanup_async().await.ok()?;
    result
}

/// Resolve from the active executable itself. A name in PATH by itself does
/// not prove that a package manager owns this provider.
pub async fn resolve(
    cli: Cli,
    executable: &Path,
    registry: Arc<dyn RuntimeRegistry>,
) -> Option<Arc<dyn ProviderInstallation>> {
    let real = executable.canonicalize().ok()?;
    let path = provider_path().await;
    let bins: Vec<_> = path
        .as_ref()
        .map(|value| std::env::split_paths(value).collect())
        .unwrap_or_default();
    let mut install = match mise_data() {
        Some(data) => mise(cli, executable, &real, &data, &bins, registry.clone()).await,
        None => None,
    };
    if install.is_none() {
        install = package(cli, &real, &bins, registry.clone()).await;
    }
    if install.is_none() {
        install = brew(cli, &real, registry).await;
    }
    install
        .or_else(|| native(cli, &real))
        .map(|entry| Arc::new(entry) as Arc<dyn ProviderInstallation>)
}

fn find_tool(bins: &[PathBuf], name: &str) -> Option<PathBuf> {
    bins.iter()
        .filter(|path| path.is_absolute())
        .map(|dir| dir.join(name))
        .find(|candidate| executable_file(candidate))
}

#[cfg(unix)]
fn effective_access(path: &Path, mode: libc::c_int) -> bool {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: path supplies a NUL-terminated buffer for the duration of the call.
    unsafe { libc::faccessat(libc::AT_FDCWD, path.as_ptr(), mode, libc::AT_EACCESS) == 0 }
}

fn executable_file(path: &Path) -> bool {
    #[cfg(unix)]
    if !effective_access(path, libc::X_OK) {
        return false;
    }
    path.is_file()
}

fn writable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        path.is_dir() && effective_access(path, libc::W_OK | libc::X_OK)
    }
    #[cfg(not(unix))]
    {
        path.metadata()
            .is_ok_and(|entry| entry.is_dir() && !entry.permissions().readonly())
    }
}

async fn brew(cli: Cli, real: &Path, registry: Arc<dyn RuntimeRegistry>) -> Option<Installation> {
    let (root, cask) = real.ancestors().find_map(|path| {
        let name = path.file_name()?.to_str()?;
        let cask = match name {
            "Caskroom" => true,
            "Cellar" => false,
            _ => return None,
        };
        Some((path, cask))
    })?;
    let name = cli.brew_name();
    let package = root.join(name);
    if !real.starts_with(&package) {
        return None;
    }
    let prefix = root.parent()?;
    let executable = prefix.join("bin/brew");
    if !executable_file(&executable) {
        return Some(Installation::manual(brew_command(name, cask)));
    }
    let reported = probe(&Command::new(executable.clone(), ["--prefix"]), registry).await?;
    let reported = std::str::from_utf8(&reported).ok()?.trim();
    if Path::new(reported).canonicalize().ok()?.as_path() != prefix {
        return None;
    }
    let flag = if cask { "--cask" } else { "--formula" };
    let latest = Latest::Brew {
        command: Command::new(executable.clone(), ["info", "--json=v2", flag, name]),
        cask,
        name: name.into(),
    };
    Some(Installation::managed(
        brew_command(name, cask),
        latest,
        Command::new(executable, ["upgrade", flag, name]),
        writable(&package) && writable(&prefix.join("bin")),
    ))
}

fn brew_command(name: &str, cask: bool) -> String {
    format!("brew upgrade {}{name}", if cask { "--cask " } else { "" })
}

fn mise_data() -> Option<PathBuf> {
    std::env::var_os("MISE_DATA_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|home| home.join(".local/share/mise")))
}

/// One entry of `mise ls --json --installed <tool>`.
#[derive(serde::Deserialize)]
struct MiseInstall {
    install_path: PathBuf,
    requested_version: Option<String>,
    active: Option<bool>,
}

/// The installs listed for `tool`, refusing a listing of any other tool's
/// (T3 Code `maintenanceResolver.ts` 492-503).
fn mise_installs(listing: &[u8], tool: &str) -> Vec<MiseInstall> {
    if let Ok(installs) = serde_json::from_slice::<Vec<MiseInstall>>(listing) {
        return installs;
    }
    serde_json::from_slice::<BTreeMap<String, Vec<MiseInstall>>>(listing)
        .ok()
        .filter(|by_tool| by_tool.keys().all(|name| name == tool))
        .and_then(|mut by_tool| by_tool.remove(tool))
        .unwrap_or_default()
}

/// A path under mise's installs belongs to mise. Like T3 Code
/// (`maintenanceResolver.ts` 505-600), mise is asked which install owns the
/// executable, and only an active `latest` install run through the `latest`
/// link that `mise upgrade` moves gets the update action. A pinned version, or
/// a fixed version's path that the upgrade would leave running the old binary,
/// stays manual-only.
async fn mise(
    cli: Cli,
    executable: &Path,
    real: &Path,
    data: &Path,
    bins: &[PathBuf],
    registry: Arc<dyn RuntimeRegistry>,
) -> Option<Installation> {
    let name = cli.command();
    let installation = data.join("installs").join(name).canonicalize().ok()?;
    if !real.starts_with(&installation) {
        return None;
    }
    let display = format!("mise upgrade {name}");
    let manual = || Some(Installation::manual(display.clone()));
    let Some(tool) = find_tool(bins, "mise") else {
        return manual();
    };
    // T3 540-546: the binary mise itself resolves for the tool must be this one.
    let which = probe(
        &Command::new(tool.clone(), ["which", name]),
        registry.clone(),
    )
    .await;
    let runs_binary = which
        .as_deref()
        .and_then(|output| std::str::from_utf8(output).ok())
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .and_then(|path| Path::new(path).canonicalize().ok())
        .is_some_and(|resolved| resolved == real);
    // T3 547-552
    let Some(listing) = probe(
        &Command::new(tool.clone(), ["ls", "--json", "--installed", name]),
        registry,
    )
    .await
    else {
        return manual();
    };
    // T3 553-563: an inactive or shadowed install is still mise's.
    let owning: Vec<_> = mise_installs(&listing, name)
        .into_iter()
        .filter(|install| {
            let path = install
                .install_path
                .canonicalize()
                .unwrap_or_else(|_| install.install_path.clone());
            real.starts_with(path)
        })
        .collect();
    if owning.is_empty() || !runs_binary {
        return manual();
    }
    // T3 564-567: a pinned or inactive install keeps its version; no update action.
    let Some(install) = owning.iter().find(|install| {
        install.active == Some(true) && install.requested_version.as_deref() == Some("latest")
    }) else {
        return manual();
    };
    // T3 568-577: a fixed version's path keeps running the binary the upgrade prunes.
    let tool_dir = install.install_path.parent()?;
    let latest_dirs = [
        Some(tool_dir.join("latest")),
        tool_dir.canonicalize().ok().map(|dir| dir.join("latest")),
    ];
    if !latest_dirs
        .iter()
        .flatten()
        .any(|dir| executable.starts_with(dir))
    {
        return manual();
    }
    Some(Installation::managed(
        display,
        Latest::Mise(Command::new(tool.clone(), ["latest", name])),
        Command::new(tool, ["upgrade", name]),
        writable(&installation),
    ))
}

async fn package(
    cli: Cli,
    real: &Path,
    bins: &[PathBuf],
    registry: Arc<dyn RuntimeRegistry>,
) -> Option<Installation> {
    let package = cli.package();
    let modules = real.ancestors().find(|path| {
        path.file_name().is_some_and(|name| name == "node_modules")
            && real.starts_with(path.join(package))
    })?;
    let parent = modules.parent()?;
    let location = modules.to_string_lossy();
    let target = format!("{package}@latest");
    if location.contains("/.bun/install/global/") {
        return Some(Installation::manual(format!("bun install -g {target}")));
    }
    if location.contains("/pnpm/global/") || location.contains("/.local/share/pnpm/global/") {
        let display = format!("pnpm add -g {target}");
        let Some(tool) = find_tool(bins, "pnpm") else {
            return Some(Installation::manual(display));
        };
        let root = probe(
            &Command::new(tool.clone(), ["root", "-g"]),
            registry.clone(),
        )
        .await?;
        let root = std::str::from_utf8(&root).ok()?.trim();
        if Path::new(root).canonicalize().ok().as_deref() != Some(modules) {
            return Some(Installation::manual(display));
        }
        let version = probe(&Command::new(tool.clone(), ["--version"]), registry).await?;
        let approve = stable_release(std::str::from_utf8(&version).ok()?.trim())
            .is_some_and(|release| release >= [10, 4, 0]);
        let mut args = vec!["add".into(), "-g".into()];
        if approve {
            args.push(format!("--allow-build={package}"));
        }
        args.push(target.clone());
        return Some(Installation::managed(
            format!("pnpm {}", args.join(" ")),
            Latest::Package(Command::new(
                tool.clone(),
                ["view", &target, "version", "--json"],
            )),
            Command::new(tool, args),
            writable(modules),
        ));
    }
    if location.contains("/yarn/global/") {
        return Some(Installation::manual(format!("yarn global add {target}")));
    }
    if location.contains("/.volta/") {
        return Some(Installation::manual(format!("volta install {target}")));
    }
    if parent.file_name()? != "lib" {
        return None;
    }
    let prefix = parent.parent()?;
    let prefix_arg = prefix.to_str()?;
    let display = format!(
        "npm install -g --prefix {} --allow-scripts={package} {target}",
        quote(prefix_arg)
    );
    let prefix_tool = prefix.join("bin/npm");
    let Some(tool) = executable_file(&prefix_tool)
        .then_some(prefix_tool)
        .or_else(|| find_tool(bins, "npm"))
    else {
        return Some(Installation::manual(display));
    };
    let proof = probe(
        &Command::new(tool.clone(), ["root", "-g", "--prefix", prefix_arg]),
        registry,
    )
    .await?;
    let proof = std::str::from_utf8(&proof).ok()?.trim();
    if Path::new(proof).canonicalize().ok().as_deref() != Some(modules) {
        return None;
    }
    Some(Installation::managed(
        display,
        Latest::Package(Command::new(
            tool.clone(),
            [
                "view",
                &target,
                "version",
                "--json",
                "--fetch-retries=0",
                "--fetch-timeout=4000",
            ],
        )),
        Command::new(
            tool,
            [
                "install",
                "-g",
                "--prefix",
                prefix_arg,
                &format!("--allow-scripts={package}"),
                &target,
            ],
        ),
        writable(modules) && writable(&prefix.join("bin")),
    ))
}

fn native(cli: Cli, real: &Path) -> Option<Installation> {
    match cli {
        Cli::Codex => {
            let (home, _) = real.to_str()?.split_once("/packages/standalone/")?;
            let home = if home.is_empty() { "/" } else { home };
            Some(Installation::manual(format!(
                "CODEX_HOME={} codex update",
                quote(home)
            )))
        }
        Cli::Claude if real.to_str()?.contains("/.local/share/claude/") => {
            Some(Installation::manual("claude update".into()))
        }
        Cli::Claude => None,
    }
}

fn quote(value: &str) -> String {
    if value
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"/-_.:".contains(&byte))
    {
        value.into()
    } else {
        format!("'{}'", value.replace('\'', "'\\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brew_answers_are_scoped_to_the_owned_package_and_release() {
        let latest = Latest::Brew {
            command: Command::new(PathBuf::from("/bin/brew"), ["info"]),
            cask: true,
            name: "claude-code".into(),
        };
        let unrelated = br#"{"casks":[{"token":"unrelated","version":"2.1.318"}]}"#;
        let expected = br#"{"casks":[{"token":"claude-code","version":"2.1.318"}]}"#;
        let development = br#"{"casks":[{"token":"claude-code","version":"2.1.318-beta"}]}"#;
        assert_eq!(latest.version(unrelated), None);
        assert_eq!(latest.version(development), None);
        assert_eq!(latest.version(expected).as_deref(), Some("2.1.318"));
    }

    #[cfg(unix)]
    #[test]
    fn updater_permissions_use_effective_access() {
        use std::{fs, os::unix::fs::PermissionsExt};
        let directory = tempfile::tempdir().unwrap();
        let installer = directory.path().join("installer");
        fs::write(&installer, []).unwrap();
        fs::set_permissions(&installer, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(!executable_file(&installer));
        fs::set_permissions(&installer, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(executable_file(&installer));
        assert!(!executable_file(directory.path()));
        assert!(writable(directory.path()));
        fs::set_permissions(directory.path(), fs::Permissions::from_mode(0o500)).unwrap();
        // SAFETY: geteuid requires no arguments that can violate memory safety.
        if unsafe { libc::geteuid() } != 0 {
            assert!(!writable(directory.path()));
        }
        fs::set_permissions(directory.path(), fs::Permissions::from_mode(0o700)).unwrap();
    }

    /// Installer and mise cases drive owned jobs with scripted package managers
    /// in a temporary prefix; no real brew, npm or mise runs.
    #[cfg(target_os = "macos")]
    mod scripted {
        use super::*;
        use std::{fs, os::unix::fs::PermissionsExt, sync::Mutex as StdMutex};

        const REMOVAL_FAILURE: &str = "simulated record removal failure";

        #[derive(Default)]
        struct Registry {
            fail_remove: bool,
            removed: StdMutex<Vec<String>>,
        }

        impl RuntimeRegistry for Registry {
            fn store(&self, _: &str, _: &str) -> Result<(), String> {
                Ok(())
            }
            fn remove(&self, id: &str) -> Result<(), String> {
                self.removed.lock().unwrap().push(id.into());
                if self.fail_remove {
                    Err(REMOVAL_FAILURE.into())
                } else {
                    Ok(())
                }
            }
        }

        fn registry(fail_remove: bool) -> Arc<Registry> {
            Arc::new(Registry {
                fail_remove,
                ..Default::default()
            })
        }

        fn script(path: &Path, body: &str) {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        }

        struct Prefix {
            _directory: tempfile::TempDir,
            prefix: PathBuf,
            installation: Installation,
        }

        /// An npm global prefix owning Codex, whose npm runs `install` as given.
        async fn npm_prefix(install: &str) -> Prefix {
            let directory = tempfile::tempdir().unwrap();
            let prefix = directory.path().canonicalize().unwrap();
            let modules = prefix.join("lib/node_modules");
            let codex = modules.join("@openai/codex/bin/codex");
            script(&codex, "exit 0");
            let args = prefix.join("installer-arguments");
            script(
                &prefix.join("bin/npm"),
                &format!(
                    "case \"$1\" in\n  root) printf '%s\\n' '{}' ;;\n  install) printf '%s\\n' \"$@\" > '{}'; {install} ;;\n  *) exit 2 ;;\nesac",
                    modules.display(),
                    args.display(),
                ),
            );
            let installation = package(Cli::Codex, &codex, &[], registry(false))
                .await
                .expect("npm owns the scripted prefix");
            assert!(installation.can_update());
            Prefix {
                _directory: directory,
                prefix,
                installation,
            }
        }

        async fn run(
            installation: &Installation,
            registry: Arc<Registry>,
        ) -> Result<Option<String>, String> {
            installation.update(registry, &mut |_| {}).await
        }

        #[tokio::test]
        async fn npm_update_runs_host_arguments_in_its_own_prefix() {
            let npm = npm_prefix("echo 'added 1 package'").await;
            assert_eq!(run(&npm.installation, registry(false)).await, Ok(None));
            let prefix = npm.prefix.to_str().unwrap();
            assert_eq!(
                fs::read_to_string(npm.prefix.join("installer-arguments")).unwrap(),
                format!(
                    "install\n-g\n--prefix\n{prefix}\n--allow-scripts=@openai/codex\n@openai/codex@latest\n"
                )
            );
        }

        #[tokio::test]
        async fn a_successful_installer_stays_successful_when_cleanup_fails() {
            let npm = npm_prefix("echo 'added 1 package'").await;
            let note = run(&npm.installation, registry(true))
                .await
                .expect("the installer's own success is reported")
                .expect("the cleanup failure is added");
            assert!(note.contains(REMOVAL_FAILURE), "{note}");
        }

        #[tokio::test]
        async fn a_failed_installer_keeps_its_output_when_cleanup_fails() {
            let npm =
                npm_prefix("echo 'npm ERR! code E404' >&2; echo 'npm ERR! 404 Not Found'; exit 1")
                    .await;
            let error = run(&npm.installation, registry(true)).await.unwrap_err();
            assert!(error.contains("E404"), "{error}");
            assert!(error.contains(REMOVAL_FAILURE), "{error}");
        }

        #[tokio::test]
        async fn a_timed_out_installer_is_stopped_and_keeps_its_output() {
            let mut npm =
                npm_prefix("echo 'Fetching packages'; echo $$ > \"$0.pid\"; exec sleep 30").await;
            npm.installation.limit = Duration::from_millis(1500);
            let error = run(&npm.installation, registry(true)).await.unwrap_err();
            assert!(error.starts_with("The installer timed out."), "{error}");
            assert!(error.contains("Fetching packages"), "{error}");
            assert!(error.contains(REMOVAL_FAILURE), "{error}");
            let pid: i32 = fs::read_to_string(npm.prefix.join("bin/npm.pid"))
                .unwrap()
                .trim()
                .parse()
                .unwrap();
            // SAFETY: signal 0 only checks that the process exists.
            assert_ne!(unsafe { libc::kill(pid, 0) }, 0, "the installer still runs");
        }

        struct Mise {
            _directory: tempfile::TempDir,
            data: PathBuf,
            bins: Vec<PathBuf>,
            real: PathBuf,
            through_latest: PathBuf,
        }

        /// A mise data directory with one Codex install and a `latest` link to it,
        /// and a scripted mise that lists it as requested.
        fn mise_install(requested: &str) -> Mise {
            let directory = tempfile::tempdir().unwrap();
            let root = directory.path().canonicalize().unwrap();
            let data = root.join("mise");
            let install = data.join("installs/codex/0.5.0");
            let real = install.join("bin/codex");
            script(&real, "exit 0");
            std::os::unix::fs::symlink(&install, data.join("installs/codex/latest")).unwrap();
            let listing = root.join("listing.json");
            fs::write(
                &listing,
                serde_json::json!([{
                    "install_path": install,
                    "requested_version": requested,
                    "active": true,
                }])
                .to_string(),
            )
            .unwrap();
            let bin = root.join("bin");
            script(
                &bin.join("mise"),
                &format!(
                    "case \"$1\" in\n  which) printf '%s\\n' '{}' ;;\n  ls) cat '{}' ;;\n  latest) echo 9.9.9 ;;\n  *) exit 2 ;;\nesac",
                    real.display(),
                    listing.display(),
                ),
            );
            Mise {
                _directory: directory,
                through_latest: data.join("installs/codex/latest/bin/codex"),
                data,
                bins: vec![bin],
                real,
            }
        }

        async fn resolve_mise(mise_install: &Mise, executable: &Path) -> Installation {
            mise(
                Cli::Codex,
                executable,
                &mise_install.real,
                &mise_install.data,
                &mise_install.bins,
                registry(false),
            )
            .await
            .expect("mise owns its installs")
        }

        #[tokio::test]
        async fn a_pinned_mise_version_is_manual_only() {
            let pinned = mise_install("0.5.0");
            let installation = resolve_mise(&pinned, &pinned.through_latest).await;
            assert!(!installation.can_update());
            assert!(installation.latest.is_none());
        }

        #[tokio::test]
        async fn an_unpinned_mise_install_updates_only_through_its_latest_link() {
            let unpinned = mise_install("latest");
            let installation = resolve_mise(&unpinned, &unpinned.through_latest).await;
            assert!(installation.can_update());
            assert_eq!(installation.command(), "mise upgrade codex");
            assert_eq!(
                installation.latest(true, registry(false)).await.as_deref(),
                Some("9.9.9")
            );
            let fixed = resolve_mise(&unpinned, &unpinned.real).await;
            assert!(!fixed.can_update());
        }
    }

    #[test]
    fn native_command_uses_the_installing_home_and_contains_no_unproven_release() {
        let codex = native(
            Cli::Codex,
            Path::new("/tmp/codex home/packages/standalone/0.167.0/codex"),
        )
        .unwrap();
        assert_eq!(codex.command(), "CODEX_HOME='/tmp/codex home' codex update");
        assert!(!codex.can_update());
        assert!(codex.latest.is_none());
        let claude = native(
            Cli::Claude,
            Path::new("/Users/test/.local/share/claude/versions/2.1.311"),
        )
        .unwrap();
        assert_eq!(claude.command(), "claude update");
        assert!(!claude.can_update());
        assert!(native(Cli::Codex, Path::new("/workspace/codex")).is_none());
    }
}
