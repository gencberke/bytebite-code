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
}

impl Installation {
    fn managed(display: String, latest: Latest, update: Command, writable: bool) -> Self {
        let identity = update.identity();
        Self {
            display,
            identity,
            latest: Some(latest),
            update: writable.then_some(update),
        }
    }

    fn manual(display: String) -> Self {
        Self {
            identity: display.clone(),
            display,
            latest: None,
            update: None,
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
    ) -> Result<(), String> {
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
        let read = timeout(UPDATE_TIMEOUT, async {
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
        job.cleanup()?;
        let output = clean_output(tail.make_contiguous());
        match read {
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
    job.cleanup().ok()?;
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
    let mut install = mise(cli, &real, &bins);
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

fn mise(cli: Cli, real: &Path, bins: &[PathBuf]) -> Option<Installation> {
    let name = cli.command();
    let data = std::env::var_os("MISE_DATA_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|home| home.join(".local/share/mise")))?;
    let installation = data.join("installs").join(name).canonicalize().ok()?;
    if !real.starts_with(&installation) {
        return None;
    }
    let display = format!("mise upgrade {name}");
    let Some(tool) = find_tool(bins, "mise") else {
        return Some(Installation::manual(display));
    };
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
