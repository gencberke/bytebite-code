use crate::{Job, provider_path};
use async_trait::async_trait;
use bytebite_code_contracts::path_spelling;
use bytebite_code_provider::{
    RuntimeRegistry,
    compatibility::stable_release,
    maintenance::{FOUND_TTL, MISSING_TTL, ProviderInstallation},
};
use std::{
    collections::{BTreeMap, VecDeque},
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
    time::{Duration, Instant, SystemTime},
};
use tokio::{io::AsyncReadExt, sync::Mutex, task::spawn_blocking, time::timeout};

const PROBE_TIMEOUT: Duration = Duration::from_secs(10);
const UPDATE_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const PROBE_LIMIT: usize = 256 * 1024;
const OUTPUT_LIMIT: usize = 4 * 1024;

#[derive(Clone, Copy)]
pub enum Cli {
    Codex,
    Claude,
    Antigravity,
    OpenCode,
}

impl Cli {
    fn package(self) -> Option<&'static str> {
        match self {
            Self::Codex => Some("@openai/codex"),
            Self::Claude => Some("@anthropic-ai/claude-code"),
            Self::OpenCode => Some("@opencode/cli"),
            Self::Antigravity => None,
        }
    }

    fn command(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
            Self::Antigravity => "agy",
            Self::OpenCode => "opencode",
        }
    }

    fn brew_name(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude-code",
            Self::Antigravity => "antigravity-cli",
            Self::OpenCode => "opencode",
        }
    }
}

struct Command {
    executable: PathBuf,
    arguments: Vec<String>,
    environment: Vec<(&'static str, &'static str)>,
    claude_config: Option<PathBuf>,
    codex_install: Option<(PathBuf, PathBuf)>,
}

impl Command {
    fn new(executable: PathBuf, arguments: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            executable,
            environment: Vec::new(),
            codex_install: None,
            claude_config: None,
            arguments: arguments.into_iter().map(Into::into).collect(),
        }
    }

    fn with_env(mut self, environment: &[(&'static str, &'static str)]) -> Self {
        self.environment.extend_from_slice(environment);
        self
    }

    fn identity(&self) -> String {
        format!(
            "{:?}:{:?}:{:?}",
            self.executable, self.arguments, self.codex_install
        )
    }
}

/// A package manager as an owned process starts it: its executable, and the
/// arguments that come before the manager's own (on Windows, npm's entry
/// script for `node.exe`).
#[derive(Clone)]
struct Tool {
    executable: PathBuf,
    leading: Vec<String>,
}

impl Tool {
    fn direct(executable: PathBuf) -> Self {
        Self {
            executable,
            leading: Vec::new(),
        }
    }

    fn command(&self, arguments: impl IntoIterator<Item = impl Into<String>>) -> Command {
        Command::new(
            self.executable.clone(),
            self.leading
                .iter()
                .cloned()
                .chain(arguments.into_iter().map(Into::into)),
        )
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
    Native(Command, Cli),
}

impl Latest {
    fn command(&self) -> &Command {
        match self {
            Self::Brew { command, .. }
            | Self::Package(command)
            | Self::Mise(command)
            | Self::Native(command, _) => command,
        }
    }

    async fn lookup(&self, registry: Arc<dyn RuntimeRegistry>) -> Option<String> {
        let output = probe(self.command(), registry.clone()).await?;
        match self {
            Self::Brew { cask, name, .. } => {
                brew_version(&output, *cask, name, |url| async move {
                    probe(&release_command(&url), registry).await
                })
                .await
            }
            Self::Package(_) => release(&serde_json::from_slice::<String>(&output).ok()?),
            Self::Mise(_) => release(std::str::from_utf8(&output).ok()?),
            Self::Native(_, cli) => native_version(*cli, &output),
        }
    }
}

fn release(value: &str) -> Option<String> {
    let value = value.trim();
    stable_release(value)?;
    Some(value.strip_prefix('v').unwrap_or(value).to_owned())
}

fn native_version(cli: Cli, output: &[u8]) -> Option<String> {
    if matches!(cli, Cli::Claude) {
        return release(std::str::from_utf8(output).ok()?);
    }
    let manifest: serde_json::Value = serde_json::from_slice(output).ok()?;
    release(match cli {
        Cli::Codex => manifest["tag_name"].as_str()?.strip_prefix("rust-v")?,
        Cli::OpenCode if manifest["channel"] != "latest" || manifest["active"] != true => {
            return None;
        }
        _ => manifest["version"].as_str()?,
    })
}

struct Installation {
    /// The located executable this installation was resolved from.
    executable: Option<PathBuf>,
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
            executable: None,
            display,
            identity,
            latest: Some(latest),
            update: writable.then_some(update),
            limit: UPDATE_TIMEOUT,
        }
    }

    fn manual(display: String) -> Self {
        Self {
            executable: None,
            identity: display.clone(),
            display,
            latest: None,
            update: None,
            limit: UPDATE_TIMEOUT,
        }
    }
}

/// When the lookup started (monotonic and wall-clock, since macOS monotonic
/// time pauses during sleep), and what it found.
struct CachedVersion {
    started: Instant,
    started_wall: SystemTime,
    version: Option<String>,
}

impl CachedVersion {
    fn is_fresh(&self) -> bool {
        let limit = ttl(&self.version);
        self.started.elapsed() < limit
            && self
                .started_wall
                .elapsed()
                .is_ok_and(|elapsed| elapsed < limit)
    }
}

type VersionEntry = Arc<Mutex<Option<CachedVersion>>>;
type VersionCache = Mutex<BTreeMap<String, VersionEntry>>;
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

    fn executable(&self) -> Option<PathBuf> {
        self.executable.clone()
    }

    async fn latest(
        &self,
        fresh_since: Option<Instant>,
        registry: Arc<dyn RuntimeRegistry>,
    ) -> Option<String> {
        let latest = self.latest.as_ref()?;
        let key = latest.command().identity();
        // Share one in-flight lookup per command. Other installers can probe
        // independently, and cancellation releases this command's slot.
        let entry = {
            let mut cache = VERSIONS.get_or_init(VersionCache::default).lock().await;
            cache.retain(|_, entry| {
                Arc::strong_count(entry) > 1
                    || entry
                        .try_lock()
                        .is_ok_and(|value| value.as_ref().is_some_and(CachedVersion::is_fresh))
            });
            cache.entry(key).or_default().clone()
        };
        let mut cached = entry.lock().await;
        if let Some(entry) = cached.as_ref() {
            // A lookup already under way when a Refresh began is older than it;
            // one started during the Refresh answers for all of it, found or not.
            let reusable = match fresh_since {
                Some(since) => entry.started >= since,
                None => entry.is_fresh(),
            };
            if reusable {
                return entry.version.clone();
            }
        }
        let started = Instant::now();
        let started_wall = SystemTime::now();
        let version = latest.lookup(registry).await;
        *cached = Some(CachedVersion {
            started,
            started_wall,
            version: version.clone(),
        });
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
        run_installer(
            command,
            registry,
            progress,
            self.limit,
            std::future::pending(),
        )
        .await
    }
}

// Only adapter constants choose a download or package. Neither a profile path
// nor text from a check, a workspace or the renderer is a command.
async fn first_install(cli: Cli, registry: Arc<dyn RuntimeRegistry>) -> Result<Command, String> {
    let origin = match cli {
        Cli::Claude => "https://claude.ai",
        Cli::Codex => "https://chatgpt.com/codex",
        Cli::Antigravity => "https://antigravity.google/cli",
        Cli::OpenCode => {
            let bins: Vec<_> = provider_path()
                .await
                .iter()
                .flat_map(std::env::split_paths)
                .filter(|dir| dir.is_absolute())
                .collect();
            let npm = manager(&bins, "npm", None).await.ok_or("OpenCode needs npm for automatic installation. Use the install guide for other options.")?;
            let version = probe(&npm.command(["--version"]), registry)
                .await
                .and_then(|bytes| stable_release(std::str::from_utf8(&bytes).ok()?.trim()))
                .ok_or("Could not check your npm version.")?;
            let mut args = vec!["install", "-g", "--no-update-notifier"];
            if version >= [11, 16, 0] {
                args.push("--allow-scripts=@opencode/cli");
            }
            args.push("@opencode/cli@latest");
            return Ok(npm.command(args));
        }
    };
    #[cfg(windows)]
    let command = {
        let system = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .ok_or("Windows system folder is unavailable.")?;
        let script = format!(
            "$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; $script=Invoke-RestMethod -Uri '{origin}/install.ps1'; & ([scriptblock]::Create($script))"
        );
        Command::new(
            system.join(r"System32\WindowsPowerShell\v1.0\powershell.exe"),
            ["-NoProfile", "-NonInteractive", "-Command", &script],
        )
    };
    #[cfg(not(windows))]
    let command = {
        let shell = if matches!(cli, Cli::Codex) {
            "/bin/sh"
        } else {
            "/bin/bash"
        };
        let script = format!(
            r#"body=$(/usr/bin/curl -q -fsSL --proto '=https' --max-time 60 '{origin}/install.sh') && exec {shell} -c "$body""#
        );
        Command::new("/bin/sh".into(), ["-c", &script])
    };
    Ok(if matches!(cli, Cli::Codex) {
        command.with_env(&[("CODEX_NON_INTERACTIVE", "1")])
    } else {
        command
    })
}

/// A user-requested first installation shares the update lock and owned job.
/// Recheck after waiting so two accounts cannot install the same CLI twice.
pub async fn install(
    cli: Cli,
    search: &crate::ExecutableSearch,
    executable: &crate::ProviderExecutable,
    registry: Arc<dyn RuntimeRegistry>,
    mut cancel: tokio::sync::oneshot::Receiver<()>,
) -> Result<(), String> {
    let (_lock, command) = tokio::select! {
        biased;
        _ = &mut cancel => return Err("Installation cancelled.".into()),
        ready = async {
            let lock = INSTALLER.lock().await;
            match search.locate(executable).await {
                Ok(_) => Ok(None),
                Err(error) if error.failure == bytebite_code_contracts::ProviderCheckFailure::Missing => Ok(Some((lock, first_install(cli, registry.clone()).await?))),
                Err(error) => Err(error.message),
            }
        } => match ready? {
            Some(ready) => ready,
            None => return Ok(()),
        }
    };
    if let Some(warning) = run_installer(
        &command,
        registry,
        &mut |_| {},
        Duration::from_secs(300),
        async {
            let _ = cancel.await;
        },
    )
    .await?
    {
        return Err(warning);
    }
    search.resolve(executable).await.map(|_| ()).map_err(|_| format!("The installer finished but {} could not be found. Check the install guide and try again.", executable.product))
}

async fn run_installer(
    command: &Command,
    registry: Arc<dyn RuntimeRegistry>,
    progress: &mut (dyn FnMut(String) + Send),
    limit: Duration,
    cancel: impl Future<Output = ()> + Send,
) -> Result<Option<String>, String> {
    let installer = command.executable.clone();
    if !spawn_blocking(move || executable_file(&installer))
        .await
        .unwrap_or(false)
    {
        return Err("The installer is no longer executable.".into());
    }
    let args: Vec<_> = command.arguments.iter().map(String::as_str).collect();
    let mut values = command.environment.clone();
    let mut home_environment = command
        .claude_config
        .as_deref()
        .map(|dir| ("CLAUDE_CONFIG_DIR", dir));
    if let Some((home, link)) = &command.codex_install {
        if canonicalize(link).await.ok().as_ref() != Some(&command.executable) {
            return Err("The active Codex installation changed. Check again and retry.".into());
        }
        home_environment = Some(("CODEX_HOME", home.as_path()));
        let bin = link
            .parent()
            .and_then(Path::to_str)
            .ok_or("Invalid Codex install folder.")?;
        values.push(("CODEX_INSTALL_DIR", bin));
        values.push(("CODEX_RELEASE", "latest"));
    }
    let (mut job, input, mut output) = Job::spawn_installer(
        &command.executable,
        &std::env::temp_dir(),
        &args,
        registry,
        home_environment,
        &values,
    )
    .await?;
    drop(input);
    let mut tail = VecDeque::with_capacity(OUTPUT_LIMIT);
    let mut line = Vec::new();
    let read = timeout(limit, async {
        let mut chunk = [0; 4096];
        let mut stderr = None;
        let mut pending = None;
        let mut tick = tokio::time::interval(Duration::from_millis(250));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            let size = tokio::select! {
                _ = tick.tick() => {
                    let latest = job.latest_stderr_line();
                    if latest != stderr {
                        stderr = latest.clone();
                        pending = latest.or(pending);
                    }
                    if let Some(value) = pending.take() {
                        progress(value);
                    }
                    continue;
                }
                result = output.read(&mut chunk) => result.map_err(|error| error.to_string())?,
            };
            if size == 0 {
                break;
            }
            for &byte in &chunk[..size] {
                if tail.len() == OUTPUT_LIMIT {
                    tail.pop_front();
                }
                tail.push_back(byte);
                if matches!(byte, b'\n' | b'\r') {
                    pending = clean_output(&line).or(pending);
                    line.clear();
                } else if line.len() < OUTPUT_LIMIT {
                    line.push(byte);
                }
            }
        }
        if let Some(value) = clean_output(&line).or(pending) {
            progress(value);
        }
        job.version_status()
    });
    let read = tokio::select! {
        read = read => read,
        _ = cancel => {
            let cleanup = job.cleanup_async().await;
            return Err(crate::with_cleanup_error("Installation cancelled.".into(), &cleanup));
        }
    };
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

fn ttl(version: &Option<String>) -> Duration {
    if version.is_some() {
        FOUND_TTL
    } else {
        MISSING_TTL
    }
}

fn clean_output(bytes: &[u8]) -> Option<String> {
    let value = String::from_utf8_lossy(bytes);
    #[cfg(any(target_os = "macos", target_os = "linux"))]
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
    let (mut job, input, output) = Job::spawn_captured_probe(
        &command.executable,
        &std::env::temp_dir(),
        &args,
        Some(registry),
        None,
        &command.environment,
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
    resolve_with_profile(cli, executable, None, registry).await
}

pub async fn resolve_with_profile(
    cli: Cli,
    executable: &Path,
    profile: Option<&Path>,
    registry: Arc<dyn RuntimeRegistry>,
) -> Option<Arc<dyn ProviderInstallation>> {
    let real = canonicalize(executable).await.ok()?;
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
        install = brew(cli, executable, &real, registry).await;
    }
    if install.is_none() {
        let executable = executable.to_owned();
        let profile = profile.map(Path::to_owned);
        install = spawn_blocking(move || {
            native(
                cli,
                &executable,
                &real,
                &std::env::home_dir()?,
                profile.as_deref(),
            )
        })
        .await
        .ok()?;
    }
    install.map(|mut entry| {
        entry.executable = Some(executable.to_owned());
        Arc::new(entry) as Arc<dyn ProviderInstallation>
    })
}

async fn canonicalize(path: impl AsRef<Path>) -> std::io::Result<PathBuf> {
    tokio::fs::canonicalize(path)
        .await
        .map(path_spelling::plain)
}

async fn find_tool(bins: &[PathBuf], name: &'static str) -> Option<PathBuf> {
    let bins = bins.to_owned();
    spawn_blocking(move || {
        bins.iter()
            .filter(|path| path.is_absolute())
            .map(|dir| dir.join(name))
            .find(|candidate| executable_file(candidate))
    })
    .await
    .ok()?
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
    #[cfg(windows)]
    {
        // A folder's read-only attribute says nothing about who may write in
        // it, so a file is created there and deleted as its handle closes.
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x0400_0000;
        let name = format!(
            ".bytebite-code-write-check-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| since.as_nanos())
        );
        path.is_dir()
            && std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
                .open(path.join(name))
                .is_ok()
    }
    #[cfg(not(any(unix, windows)))]
    {
        path.metadata()
            .is_ok_and(|entry| entry.is_dir() && !entry.permissions().readonly())
    }
}

async fn brew(
    cli: Cli,
    selected: &Path,
    real: &Path,
    registry: Arc<dyn RuntimeRegistry>,
) -> Option<Installation> {
    let (root, cask) = real.ancestors().find_map(|path| {
        let name = path.file_name()?.to_str()?;
        let cask = match name {
            "Caskroom" => true,
            "Cellar" => false,
            _ => return None,
        };
        Some((path, cask))
    })?;
    let name = match cli {
        Cli::Claude if real.starts_with(root.join("claude-code@latest")) => "claude-code@latest",
        Cli::OpenCode if !cask && real.starts_with(root.join("opencode-v2")) => "opencode-v2",
        _ => cli.brew_name(),
    };
    let package = root.join(name);
    if !real.starts_with(&package) {
        return None;
    }
    let prefix = root.parent()?;
    let executable = prefix.join("bin/brew");
    let brew = executable.clone();
    if !spawn_blocking(move || executable_file(&brew)).await.ok()? {
        return Some(Installation::manual(brew_command(name, cask)));
    }
    const BREW_PROBE_ENV: &[(&str, &str)] = &[
        ("HOMEBREW_NO_AUTO_UPDATE", "1"),
        ("HOMEBREW_NO_ENV_HINTS", "1"),
    ];
    // Refresh Homebrew's API/tap metadata before upgrading even when the user's
    // environment disables auto-updates or the default auto-update window has
    // not elapsed since a recent brew command.
    const BREW_UPGRADE_ENV: &[(&str, &str)] = &[
        ("HOMEBREW_NO_AUTO_UPDATE", ""),
        ("HOMEBREW_API_AUTO_UPDATE_SECS", "1"),
        ("HOMEBREW_AUTO_UPDATE_SECS", "1"),
        ("HOMEBREW_NO_ENV_HINTS", "1"),
    ];
    let reported = probe(
        &Command::new(executable.clone(), ["--prefix"]).with_env(BREW_PROBE_ENV),
        registry,
    )
    .await?;
    let reported = std::str::from_utf8(&reported).ok()?.trim();
    if canonicalize(reported).await.ok()?.as_path() != prefix {
        return None;
    }
    let name = if name == "opencode-v2" {
        "anomalyco/tap/opencode-v2"
    } else {
        name
    };
    let flag = if cask { "--cask" } else { "--formula" };
    let latest = Latest::Brew {
        command: Command::new(executable.clone(), ["info", "--json=v2", flag, name])
            .with_env(BREW_PROBE_ENV),
        cask,
        name: name.into(),
    };
    let bin = npm_bin_folder(prefix);
    let selected = selected.to_owned();
    let eligible = spawn_blocking(move || {
        same_launcher(&selected, &bin.join(cli.command())) && writable(&package) && writable(&bin)
    })
    .await
    .ok()?;
    Some(Installation::managed(
        brew_command(name, cask),
        latest,
        Command::new(executable, ["upgrade", flag, name]).with_env(BREW_UPGRADE_ENV),
        // A custom alias can point straight into a version Brew will remove.
        eligible,
    ))
}

async fn brew_version<F: Future<Output = Option<Vec<u8>>>>(
    output: &[u8],
    cask: bool,
    name: &str,
    fetch: impl FnOnce(String) -> F,
) -> Option<String> {
    let json: serde_json::Value = serde_json::from_slice(output).ok()?;
    let (list, key, tap, kind) = match (cask, name.contains('/')) {
        (true, _) => ("casks", "token", "homebrew/cask", "cask"),
        (false, false) => ("formulae", "name", "homebrew/core", "formula"),
        (false, true) => ("formulae", "full_name", "homebrew/core", "formula"),
    };
    let local = json[list]
        .as_array()?
        .iter()
        .find(|entry| entry[key] == name)?;
    // This tap is not in the core API. Read only its literal version,
    // never execute a downloaded formula or use its installation URLs.
    let anomalyco_tap = (!cask && local["tap"] == "anomalyco/tap").then_some(match name {
        "anomalyco/tap/opencode-v2" => Some((
            "https://raw.githubusercontent.com/anomalyco/homebrew-tap/master/opencode-v2.rb",
            "class OpencodeV2 < Formula",
        )),
        "opencode" | "anomalyco/tap/opencode" => Some((
            "https://raw.githubusercontent.com/anomalyco/homebrew-tap/master/opencode.rb",
            "class Opencode < Formula",
        )),
        _ => None,
    });
    if let Some(Some((url, class_header))) = anomalyco_tap {
        let bytes = fetch(url.into()).await?;
        let formula = std::str::from_utf8(&bytes).ok()?;
        let mut lines = formula.lines().map(str::trim);
        lines.find(|line| *line == class_header)?;
        let mut versions =
            lines.filter_map(|line| line.strip_prefix("version \"")?.strip_suffix('"'));
        let version = versions.next()?;
        if versions.next().is_some() {
            return None;
        }
        return release(version);
    }
    // brew info can reuse metadata for days. For official packages use it
    // only to establish ownership, never to certify freshness.
    let remote: serde_json::Value;
    let entry = if local["tap"] == tap && !name.contains('/') {
        let bytes = fetch(format!("https://formulae.brew.sh/api/{kind}/{name}.json")).await?;
        remote = serde_json::from_slice(&bytes).ok()?;
        if remote[key] != name || remote["tap"] != tap || remote["disabled"] == true {
            return None;
        }
        &remote
    } else {
        local
    };
    if !cask {
        return release(entry["versions"]["stable"].as_str()?);
    }
    let version = entry["version"].as_str()?;
    // Antigravity's cask appends a numeric build ID omitted by agy --version.
    if name == "antigravity-cli"
        && let Some((version, build)) = version.split_once(',')
    {
        if build.is_empty() || !build.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        return release(version);
    }
    release(version)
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
    // mise names the tool separately from the binary passed to "which".
    let installs = data.join("installs");
    let primary = cli.command();
    let (name, installation) = match canonicalize(installs.join(primary)).await {
        Ok(path) if real.starts_with(&path) => (primary, path),
        _ => {
            let alias = match cli {
                Cli::Antigravity => "antigravity-cli",
                Cli::Claude => "claude-code",
                _ => return None,
            };
            let path = canonicalize(installs.join(alias)).await.ok()?;
            if !real.starts_with(&path) {
                return None;
            }
            (alias, path)
        }
    };
    let display = format!("mise upgrade {name}");
    let manual = || Some(Installation::manual(display.clone()));
    let Some(tool) = find_tool(bins, "mise").await else {
        return manual();
    };
    // T3 540-546: the binary mise itself resolves for the tool must be this one.
    let which = probe(
        &Command::new(tool.clone(), ["which", cli.command()]),
        registry.clone(),
    )
    .await;
    let which = which
        .as_deref()
        .and_then(|output| std::str::from_utf8(output).ok())
        .map(str::trim)
        .filter(|path| !path.is_empty());
    let Some(which) = which else { return manual() };
    if canonicalize(which).await.ok().as_deref() != Some(real) {
        return manual();
    }
    // T3 547-552
    let Some(listing) = probe(
        &Command::new(tool.clone(), ["ls", "--json", "--installed", name]),
        registry,
    )
    .await
    else {
        return manual();
    };
    let executable = executable.to_owned();
    let real = real.to_owned();
    spawn_blocking(move || {
        let manual = || Some(Installation::manual(display.clone()));
        // T3 553-563: an inactive or shadowed install is still mise's.
        let owning: Vec<_> = mise_installs(&listing, name)
            .into_iter()
            .filter(|install| {
                let path = path_spelling::canonical(&install.install_path)
                    .unwrap_or_else(|_| install.install_path.clone());
                real.starts_with(path)
            })
            .collect();
        if owning.is_empty() {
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
            path_spelling::canonical(tool_dir)
                .ok()
                .map(|dir| dir.join("latest")),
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
            Latest::Mise(
                Command::new(tool.clone(), ["latest", name])
                    .with_env(&[("MISE_FETCH_REMOTE_VERSIONS_CACHE", "0s")]),
            ),
            Command::new(tool, ["upgrade", name])
                .with_env(&[("MISE_FETCH_REMOTE_VERSIONS_CACHE", "0s")]),
            writable(&installation),
        ))
    })
    .await
    .ok()?
}

async fn package(
    cli: Cli,
    real: &Path,
    bins: &[PathBuf],
    registry: Arc<dyn RuntimeRegistry>,
) -> Option<Installation> {
    let package = cli.package()?;
    let modules = real.ancestors().find(|path| {
        path.file_name().is_some_and(|name| name == "node_modules")
            && real.starts_with(path.join(package))
    })?;
    let parent = modules.parent()?;
    let location = modules.to_string_lossy();
    // The locations below are matched as `/`-separated text.
    #[cfg(windows)]
    let location = location.replace('\\', "/");
    let target = format!("{package}@latest");
    if location.contains("/.bun/install/global/") {
        return Some(Installation::manual(format!("bun install -g {target}")));
    }
    if location.contains("/pnpm/global/") || location.contains("/.local/share/pnpm/global/") {
        let display = format!("pnpm add -g {target}");
        let Some(tool) = manager(bins, "pnpm", None).await else {
            return Some(Installation::manual(display));
        };
        let root = probe(&tool.command(["root", "-g"]), registry.clone()).await?;
        let root = std::str::from_utf8(&root).ok()?.trim();
        if canonicalize(root).await.ok().as_deref() != Some(modules) {
            return Some(Installation::manual(display));
        }
        let version = probe(&tool.command(["--version"]), registry).await?;
        let approve = stable_release(std::str::from_utf8(&version).ok()?.trim())
            .is_some_and(|release| release >= [10, 4, 0]);
        let mut args = vec!["add".into(), "-g".into()];
        if approve {
            args.push(format!("--allow-build={package}"));
        }
        args.push(target.clone());
        let modules = modules.to_owned();
        return Some(Installation::managed(
            format!("pnpm {}", args.join(" ")),
            Latest::Package(tool.command([
                "view",
                &target,
                "version",
                "--json",
                "--config.prefer-online=true",
                "--config.fetch-retries=0",
                "--config.fetch-timeout=4000",
            ])),
            tool.command(args)
                .with_env(&[("npm_config_prefer_online", "true")]),
            spawn_blocking(move || writable(&modules)).await.ok()?,
        ));
    }
    if location.contains("/yarn/global/") {
        return Some(Installation::manual(format!("yarn global add {target}")));
    }
    if location.contains("/.volta/") {
        return Some(Installation::manual(format!("volta install {target}")));
    }
    #[cfg(not(windows))]
    if parent.file_name()? != "lib" {
        return None;
    }
    #[cfg(not(windows))]
    let prefix = parent.parent()?;
    #[cfg(windows)]
    let prefix = &{
        let parent = parent.to_owned();
        spawn_blocking(move || windows_npm::prefix(cli, &parent))
            .await
            .ok()??
    };
    let prefix_arg = prefix.to_str()?;
    let mut display = format!("npm install -g --prefix {}", path_word(prefix_arg));
    let Some(tool) = manager(bins, "npm", Some(prefix)).await else {
        return Some(Installation::manual(format!("{display} {target}")));
    };
    let proof = probe(
        &tool.command(["root", "-g", "--prefix", prefix_arg, "--no-update-notifier"]),
        registry.clone(),
    )
    .await?;
    let proof = std::str::from_utf8(&proof).ok()?.trim();
    if canonicalize(proof).await.ok().as_deref() != Some(modules) {
        return None;
    }
    let version = probe(&tool.command(["--version"]), registry).await?;
    let version = stable_release(std::str::from_utf8(&version).ok()?.trim())?;
    let mut arguments = vec![
        "install".into(),
        "-g".into(),
        "--prefix".into(),
        prefix_arg.to_owned(),
    ];
    if version >= [11, 16, 0] {
        let allow = format!("--allow-scripts={package}");
        display.push_str(&format!(" {allow}"));
        arguments.push(allow);
    }
    display.push_str(&format!(" {target}"));
    arguments.push(target.clone());
    let modules = modules.to_owned();
    let bin = npm_bin_folder(prefix);
    Some(Installation::managed(
        display,
        Latest::Package(tool.command([
            "view",
            &target,
            "version",
            "--json",
            "--no-update-notifier",
            "--prefer-online",
            "--fetch-retries=0",
            "--fetch-timeout=4000",
        ])),
        tool.command(arguments).with_env(&[
            ("npm_config_prefer_online", "true"),
            ("npm_config_update_notifier", "false"),
        ]),
        spawn_blocking(move || writable(&modules) && writable(&bin))
            .await
            .ok()?,
    ))
}

/// Resolve a package manager off the async executor. npm looks in its
/// own prefix before PATH. Windows launches verified npm shims via Node.
async fn manager(bins: &[PathBuf], name: &'static str, prefix: Option<&Path>) -> Option<Tool> {
    #[cfg(windows)]
    {
        let bins = bins.to_owned();
        let prefix = prefix.map(Path::to_owned);
        spawn_blocking(move || {
            prefix
                .as_deref()
                .and_then(|dir| windows_npm::tool_in(dir, name, &bins))
                .or_else(|| windows_npm::package_tool(&bins, name))
        })
        .await
        .ok()?
    }
    #[cfg(not(windows))]
    {
        let mut search: Vec<_> = prefix.map(|dir| dir.join("bin")).into_iter().collect();
        search.extend_from_slice(bins);
        find_tool(&search, name).await.map(Tool::direct)
    }
}

/// Where npm writes the commands of a global package under `prefix`.
#[cfg(not(windows))]
fn npm_bin_folder(prefix: &Path) -> PathBuf {
    prefix.join("bin")
}

#[cfg(windows)]
fn npm_bin_folder(prefix: &Path) -> PathBuf {
    prefix.to_path_buf()
}

/// npm's global layout and how a package manager is started on Windows,
/// decided here only. No package manager is ever started through `cmd.exe`
/// or a batch file:
/// - A manager shipped as a native `<name>.exe` is started as it is.
/// - npm is a `.cmd` shim that runs `node.exe` on
///   `node_modules\npm\bin\npm-cli.js` beside it, so it is started as that
///   `node.exe` with that script. `node.exe` is the one beside the shim, else
///   the first in PATH, as the shim itself chooses (`node_script`).
/// - Any other shim (pnpm or yarn through corepack or npm, a file named
///   `npm.cmd` that does not run npm's script) is not started: its
///   installation reports a manual update.
///
/// The PATH folder that first holds `<name>.exe` or `<name>.cmd` decides, as
/// it would for the user's own shell; a later folder is not tried in its
/// place.
#[cfg(windows)]
mod windows_npm {
    use super::{Cli, Tool};
    use bytebite_code_contracts::path_spelling;
    use std::{
        io::Read,
        path::{Path, PathBuf},
    };

    const SHIM_LIMIT: u64 = 64 * 1024;
    const NPM_SCRIPT: [&str; 4] = ["node_modules", "npm", "bin", "npm-cli.js"];

    /// The npm global prefix owning `cli` whose `node_modules` lies directly
    /// in `parent`, in its plain spelling. npm puts a global package's
    /// commands beside `node_modules` as `.cmd` shims; the provider's must
    /// be there and run this package, which tells npm's layout apart from
    /// any other folder holding a `node_modules`.
    pub(super) fn prefix(cli: Cli, parent: &Path) -> Option<PathBuf> {
        let shim = parent.join(format!("{}.cmd", cli.command()));
        let package = cli.package()?.replace('/', "\\");
        let runs_package = shim_text(&shim)?
            .to_ascii_lowercase()
            .replace('/', "\\")
            .contains(&format!("\\node_modules\\{package}\\").to_ascii_lowercase());
        runs_package.then(|| path_spelling::plain(parent.to_path_buf()))
    }

    /// `name` as it is started from `folder`, if `folder` holds it.
    pub(super) fn tool_in(folder: &Path, name: &str, bins: &[PathBuf]) -> Option<Tool> {
        let executable = folder.join(format!("{name}.exe"));
        if executable.is_file() {
            return Some(Tool::direct(executable));
        }
        if name != "npm" {
            return None;
        }
        npm_shim(&folder.join("npm.cmd"), bins)
    }

    pub(super) fn package_tool(bins: &[PathBuf], name: &str) -> Option<Tool> {
        let folder = bins
            .iter()
            .filter(|path| path.is_absolute())
            .find(|folder| {
                ["exe", "cmd"]
                    .iter()
                    .any(|extension| folder.join(format!("{name}.{extension}")).is_file())
            })?;
        tool_in(folder, name, bins)
    }

    fn npm_shim(shim: &Path, bins: &[PathBuf]) -> Option<Tool> {
        let names_script = shim_text(shim)?
            .to_ascii_lowercase()
            .replace('/', "\\")
            .contains(&NPM_SCRIPT.join("\\"));
        let folder = shim.parent()?;
        let script = NPM_SCRIPT
            .iter()
            .fold(folder.to_path_buf(), |path, part| path.join(part));
        if !names_script || !script.is_file() {
            return None;
        }
        let node = crate::node_script::node_for_shim(Some(folder), bins)?;
        Some(Tool {
            executable: node,
            leading: vec![script.to_str()?.to_owned()],
        })
    }

    fn shim_text(shim: &Path) -> Option<String> {
        let mut text = String::new();
        std::fs::File::open(shim)
            .and_then(|file| file.take(SHIM_LIMIT).read_to_string(&mut text))
            .ok()?;
        Some(text)
    }
}

// Native installers own the download and installation. Only a stable
// version is read from the vendor's metadata. No URL or command in the
// response ever reaches the installer.
fn release_probe(cli: Cli, url: &str) -> Latest {
    Latest::Native(release_command(url), cli)
}

fn release_command(url: &str) -> Command {
    Command::new(
        "/usr/bin/curl".into(),
        [
            "-q",
            "--fail",
            "--silent",
            "--location",
            "--proto",
            "=https",
            "--header",
            "Cache-Control: no-cache",
            "--header",
            "Pragma: no-cache",
            "--max-time",
            "8",
            "--max-filesize",
            "262144",
            url,
        ],
    )
}

fn claude_managed_settings(os: &str) -> Option<&'static Path> {
    match os {
        "linux" => Some(Path::new("/etc/claude-code")),
        "macos" => Some(Path::new("/Library/Application Support/ClaudeCode")),
        _ => None,
    }
}

fn antigravity_manifest(os: &str, arch: &str) -> Option<String> {
    let platform = match os {
        "linux" => "linux",
        "macos" => "darwin",
        _ => return None,
    };
    let arch = match arch {
        "aarch64" => "arm64",
        "x86_64" => "amd64",
        _ => return None,
    };
    Some(format!(
        "https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests/{platform}_{arch}.json"
    ))
}

fn claude_channel(home: &Path, managed: &Path) -> &'static str {
    let mut files = vec![
        home.join("settings.json"),
        managed.join("managed-settings.json"),
    ];
    let start = files.len();
    if let Ok(entries) = managed.join("managed-settings.d").read_dir() {
        files.extend(entries.flatten().map(|entry| entry.path()).filter(|path| {
            path.extension().is_some_and(|ext| ext == "json")
                && !path.file_name().unwrap().to_string_lossy().starts_with('.')
        }));
        files[start..].sort();
    }
    files
        .into_iter()
        .rev()
        .find_map(|path| {
            if !path.is_file() || path.metadata().ok()?.len() > 1024 * 1024 {
                return None;
            }
            let settings: serde_json::Value =
                serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
            match settings["autoUpdatesChannel"].as_str()? {
                "stable" => Some("stable"),
                "latest" => Some("latest"),
                _ => None,
            }
        })
        .unwrap_or("latest")
}

// Resolve a symlinked parent without treating an alias to a fixed version
// as the moving launcher that the installer will replace.
fn same_launcher(selected: &Path, expected: &Path) -> bool {
    let parent = |path: &Path| path.parent()?.canonicalize().ok();
    selected.file_name() == expected.file_name()
        && parent(selected)
            .zip(parent(expected))
            .is_some_and(|(a, b)| a == b)
}

fn native(
    cli: Cli,
    executable: &Path,
    real: &Path,
    home: &Path,
    profile: Option<&Path>,
) -> Option<Installation> {
    let bin = home.join(".local/bin");
    let (url, args, writable_target) = match cli {
        Cli::Codex => {
            let root = real
                .ancestors()
                .find(|p| p.ends_with("packages/standalone"))?;
            let install_home = root.parent()?.parent()?;
            let display = format!("CODEX_HOME={} codex update", quote(install_home.to_str()?));
            let current = root.join("current/bin/codex");
            // A fixed path would keep launching the old version after an update.
            if !real.starts_with(root.join("releases"))
                || current.canonicalize().ok().as_deref() != Some(real)
                || executable.file_name()? != "codex"
                || !executable.is_absolute()
                || std::fs::read_link(executable).ok().as_deref() != Some(current.as_path())
            {
                return Some(Installation::manual(display));
            }
            let display = format!(
                "CODEX_HOME={} CODEX_INSTALL_DIR={} CODEX_RELEASE=latest {} update",
                quote(install_home.to_str()?),
                quote(executable.parent()?.to_str()?),
                quote(executable.to_str()?)
            );
            let mut update = Command::new(real.to_owned(), ["update"]);
            update.codex_install = Some((install_home.to_owned(), executable.to_owned()));
            return Some(Installation::managed(
                display,
                release_probe(cli, "https://releases.openai.com/codex/channels/latest"),
                update,
                writable(root)
                    && writable(&root.join("releases"))
                    && writable(executable.parent()?),
            ));
        }
        Cli::Claude => {
            let versions = home
                .join(".local/share/claude/versions")
                .canonicalize()
                .ok()?;
            if !real.starts_with(&versions) {
                return None;
            }
            if !same_launcher(executable, &bin.join("claude")) {
                return Some(Installation::manual("claude update".into()));
            }
            let configured = profile.map(Path::to_owned).or_else(|| {
                std::env::var_os("CLAUDE_CONFIG_DIR")
                    .filter(|dir| !dir.is_empty())
                    .map(PathBuf::from)
            });
            let config = home.join(configured.as_deref().unwrap_or(Path::new(".claude")));
            let config = config.canonicalize().unwrap_or(config);

            let channel = claude_channel(&config, claude_managed_settings(std::env::consts::OS)?);
            let url = format!("https://downloads.claude.ai/claude-code-releases/{channel}");
            let mut update = Command::new(real.to_owned(), ["update"]);
            let display = if configured.is_none()
                && config
                    .symlink_metadata()
                    .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
            {
                // The CLI owns first-run creation of its default directory.
                "claude update".to_owned()
            } else {
                let display = format!(
                    "CLAUDE_CONFIG_DIR={} claude update",
                    quote(config.to_str()?)
                );
                update.claude_config = Some(config);
                display
            };
            let mut install = Installation::managed(
                display,
                release_probe(cli, &url),
                update,
                writable(&versions) && writable(&bin),
            );
            // Profiles can share one binary update only on the same release channel.
            install.identity.push_str(&format!(":{channel}"));
            return Some(install);
        }
        Cli::Antigravity if same_launcher(real, &bin.join("agy")) => (
            antigravity_manifest(std::env::consts::OS, std::env::consts::ARCH)?,
            vec!["update"],
            writable(&bin),
        ),
        Cli::OpenCode if same_launcher(real, &home.join(".opencode/bin/opencode")) => (
            "https://opencode.ai/update/api/latest/cli/npm".to_owned(),
            vec!["upgrade", "--method", "curl"],
            writable(real.parent()?),
        ),
        _ => return None,
    };
    Some(Installation::managed(
        format!("{} {}", cli.command(), args.join(" ")),
        release_probe(cli, &url),
        Command::new(real.to_owned(), args),
        writable_target,
    ))
}

/// A path as one word of the command line the user would type it on.
#[cfg(not(windows))]
fn path_word(value: &str) -> String {
    quote(value)
}

/// On Windows the user's shell takes a double-quoted word; a path cannot
/// contain a double quote.
#[cfg(windows)]
fn path_word(value: &str) -> String {
    if !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"\\/-_.:@".contains(&byte))
    {
        value.into()
    } else {
        format!("\"{value}\"")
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
    fn native_updates_use_only_matching_platform_releases_and_managed_settings() {
        for (os, arch, file, managed) in [
            ("linux", "x86_64", "linux_amd64.json", "/etc/claude-code"),
            ("linux", "aarch64", "linux_arm64.json", "/etc/claude-code"),
            (
                "macos",
                "aarch64",
                "darwin_arm64.json",
                "/Library/Application Support/ClaudeCode",
            ),
            (
                "macos",
                "x86_64",
                "darwin_amd64.json",
                "/Library/Application Support/ClaudeCode",
            ),
        ] {
            assert!(
                antigravity_manifest(os, arch)
                    .unwrap()
                    .ends_with(&format!("/manifests/{file}"))
            );
            assert_eq!(claude_managed_settings(os), Some(Path::new(managed)));
        }
        assert_eq!(antigravity_manifest("linux", "other"), None);
        assert_eq!(antigravity_manifest("windows", "x86_64"), None);
        assert_eq!(claude_managed_settings("windows"), None);
    }

    #[tokio::test]
    async fn brew_answers_are_scoped_to_the_owned_package_and_release() {
        let read = async |bytes: &[u8]| {
            brew_version(bytes, true, "claude-code", |_| std::future::ready(None)).await
        };
        let unrelated = br#"{"casks":[{"token":"unrelated","version":"2.1.318"}]}"#;
        let expected = br#"{"casks":[{"token":"claude-code","version":"2.1.318"}]}"#;
        let development = br#"{"casks":[{"token":"claude-code","version":"2.1.318-beta"}]}"#;
        assert_eq!(read(unrelated).await, None);
        assert_eq!(read(development).await, None);
        assert_eq!(read(expected).await.as_deref(), Some("2.1.318"));
    }

    #[tokio::test]
    async fn stale_brew_info_cannot_hide_a_release_or_mask_a_failed_refresh() {
        let cached = br#"{"casks":[{"token":"claude-code@latest","tap":"homebrew/cask","version":"2.1.346"}]}"#;
        let current =
            br#"{"token":"claude-code@latest","tap":"homebrew/cask","version":"2.1.353"}"#;
        let other = br#"{"token":"claude-code","tap":"homebrew/cask","version":"2.1.352"}"#;
        for (response, expected) in [
            (Some(current.as_slice()), Some("2.1.353")),
            (Some(other.as_slice()), None),
            (None, None),
        ] {
            let found = brew_version(cached, true, "claude-code@latest", |url| async move {
                assert_eq!(
                    url,
                    "https://formulae.brew.sh/api/cask/claude-code@latest.json"
                );
                response.map(<[u8]>::to_vec)
            })
            .await;
            assert_eq!(found.as_deref(), expected);
        }
    }

    #[tokio::test]
    async fn brew_compares_cli_versions_and_keeps_third_party_taps_separate() {
        let cached = br#"{"casks":[{"token":"antigravity-cli","tap":"homebrew/cask"}]}"#;
        let found = brew_version(cached, true, "antigravity-cli", |_| async {
            Some(br#"{"token":"antigravity-cli","tap":"homebrew/cask","version":"1.6.1,5833254750781440"}"#.to_vec())
        }).await;
        assert_eq!(found.as_deref(), Some("1.6.1"));
        let formula = br#"{"formulae":[{"name":"opencode","tap":"homebrew/core"}]}"#;
        let found = brew_version(formula, false, "opencode", |url| async move {
            assert_eq!(url, "https://formulae.brew.sh/api/formula/opencode.json");
            Some(
                br#"{"name":"opencode","tap":"homebrew/core","versions":{"stable":"2.5.1"}}"#
                    .to_vec(),
            )
        })
        .await;
        assert_eq!(found.as_deref(), Some("2.5.1"));
        let tap = br#"{"formulae":[{"full_name":"anomalyco/tap/opencode-v2","tap":"anomalyco/tap","versions":{"stable":"2.4.1"}}]}"#;
        let found = brew_version(tap, false, "anomalyco/tap/opencode-v2", |url| async move {
            assert!(url.ends_with("/anomalyco/homebrew-tap/master/opencode-v2.rb"));
            Some(b"class OpencodeV2 < Formula\n  version \"2.6.6\"\nend".to_vec())
        })
        .await;
        assert_eq!(found.as_deref(), Some("2.6.6"));
        let tap_v1 = br#"{"formulae":[{"full_name":"anomalyco/tap/opencode","tap":"anomalyco/tap","versions":{"stable":"2.6.0"}}]}"#;
        let found = brew_version(tap_v1, false, "anomalyco/tap/opencode", |url| async move {
            assert!(url.ends_with("/anomalyco/homebrew-tap/master/opencode.rb"));
            Some(b"class Opencode < Formula\n  version \"2.7.0\"\nend".to_vec())
        })
        .await;
        assert_eq!(found.as_deref(), Some("2.7.0"));
    }

    #[test]
    fn version_cache_expires_when_wall_clock_advances_during_sleep() {
        let now = Instant::now();
        let fresh = CachedVersion {
            started: now,
            started_wall: SystemTime::now(),
            version: Some("1.2.3".into()),
        };
        assert!(fresh.is_fresh());
        let slept = CachedVersion {
            started: now,
            started_wall: SystemTime::now() - FOUND_TTL - Duration::from_secs(1),
            version: Some("1.2.3".into()),
        };
        assert!(!slept.is_fresh());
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
    #[cfg(any(target_os = "macos", target_os = "linux"))]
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
            npm_with_version("11.16.0", install).await
        }

        async fn npm_with_version(version: &str, install: &str) -> Prefix {
            let directory = tempfile::tempdir().unwrap();
            let prefix = directory.path().canonicalize().unwrap();
            let modules = prefix.join("lib/node_modules");
            let codex = modules.join("@openai/codex/bin/codex");
            script(&codex, "exit 0");
            let args = prefix.join("installer-arguments");
            script(
                &prefix.join("bin/npm"),
                &format!(
                    "case \"$1\" in\n  --version) echo {version} ;;\n  root) printf '%s\\n' '{}' ;;\n  install) printf '%s\\n' \"$@\" > '{}'; {install} ;;\n  *) exit 2 ;;\nesac",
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
        async fn homebrew_only_upgrades_through_a_moving_link() {
            let folder = tempfile::tempdir().unwrap();
            let prefix = folder.path().canonicalize().unwrap();
            let binary = prefix.join("Caskroom/claude-code@latest/2.1.330/claude");
            script(&binary, "exit 0");
            script(
                &prefix.join("bin/brew"),
                &format!(
                    r#"[ "$HOMEBREW_NO_AUTO_UPDATE" = 1 ] || exit 3
                case "$1" in
                --prefix) echo '{}' ;;
                info) echo '{{"casks":[{{"token":"claude-code@latest","version":"2.1.332"}}]}}' ;;
                *) exit 2 ;;
            esac"#,
                    prefix.display()
                ),
            );
            let link = prefix.join("bin/claude");
            std::os::unix::fs::symlink(&binary, &link).unwrap();
            let active = resolve(Cli::Claude, &link, registry(false)).await.unwrap();
            assert!(active.can_update());
            assert_eq!(
                active
                    .latest(Some(Instant::now()), registry(false))
                    .await
                    .as_deref(),
                Some("2.1.332")
            );
            let linked_prefix = prefix.join("linked-prefix");
            std::os::unix::fs::symlink(&prefix, &linked_prefix).unwrap();
            assert!(
                resolve(
                    Cli::Claude,
                    &linked_prefix.join("bin/claude"),
                    registry(false)
                )
                .await
                .unwrap()
                .can_update()
            );
            let alias = prefix.join("personal-claude");
            std::os::unix::fs::symlink(&binary, &alias).unwrap();
            assert!(
                !resolve(Cli::Claude, &alias, registry(false))
                    .await
                    .unwrap()
                    .can_update()
            );
            let pinned = resolve(Cli::Claude, &binary, registry(false))
                .await
                .unwrap();
            assert!(!pinned.can_update());
        }

        #[tokio::test]
        async fn package_manager_upgrades_bypass_stale_metadata_caches() {
            // Homebrew: probes disable auto-update, while upgrade forces fresh API/tap metadata.
            let folder = tempfile::tempdir().unwrap();
            let prefix = folder.path().canonicalize().unwrap();
            let binary = prefix.join("Caskroom/claude-code@latest/2.1.330/claude");
            let env_log = prefix.join("brew-upgrade-env");
            script(&binary, "exit 0");
            script(
                &prefix.join("bin/brew"),
                &format!(
                    r#"case "$1" in
                --prefix)
                    [ "$HOMEBREW_NO_AUTO_UPDATE" = 1 ] || exit 3
                    [ "$HOMEBREW_NO_ENV_HINTS" = 1 ] || exit 4
                    echo '{}' ;;
                info)
                    [ "$HOMEBREW_NO_AUTO_UPDATE" = 1 ] || exit 5
                    [ "$HOMEBREW_NO_ENV_HINTS" = 1 ] || exit 6
                    echo '{{"casks":[{{"token":"claude-code@latest","version":"2.1.332"}}]}}' ;;
                upgrade)
                    printf 'no_auto=%s\napi=%s\nauto=%s\nhints=%s\n' \
                        "$HOMEBREW_NO_AUTO_UPDATE" \
                        "$HOMEBREW_API_AUTO_UPDATE_SECS" \
                        "$HOMEBREW_AUTO_UPDATE_SECS" \
                        "$HOMEBREW_NO_ENV_HINTS" > '{}'
                    ;;
                *) exit 2 ;;
            esac"#,
                    prefix.display(),
                    env_log.display(),
                ),
            );
            let link = prefix.join("bin/claude");
            std::os::unix::fs::symlink(&binary, &link).unwrap();
            let brew = resolve(Cli::Claude, &link, registry(false)).await.unwrap();
            assert!(brew.can_update());
            brew.update(registry(false), &mut |_| {}).await.unwrap();
            assert_eq!(
                fs::read_to_string(&env_log).unwrap(),
                "no_auto=\napi=1\nauto=1\nhints=1\n"
            );

            // npm: global upgrade passes prefer-online and disables update notifier.
            let npm_env = prefix.join("npm-upgrade-env");
            let npm = npm_prefix(&format!(
                "printf 'online=%s\\nnotifier=%s\\n' \"$npm_config_prefer_online\" \"$npm_config_update_notifier\" > '{}'",
                npm_env.display()
            ))
            .await;
            run(&npm.installation, registry(false)).await.unwrap();
            assert_eq!(
                fs::read_to_string(&npm_env).unwrap(),
                "online=true\nnotifier=false\n"
            );

            // mise: upgrade disables the remote versions cache.
            let tool = mise_install("latest", "codex", "codex");
            let mise_env = tool.data.join("mise-upgrade-env");
            script(
                &tool.bins[0].join("mise"),
                &format!(
                    r#"case "$1" in
  which) [ "$2" = 'codex' ] || exit 1; printf '%s\n' '{}' ;;
  ls) cat '{}' ;;
  upgrade) printf 'cache=%s\n' "$MISE_FETCH_REMOTE_VERSIONS_CACHE" > '{}' ;;
  *) exit 2 ;;
esac"#,
                    tool.real.display(),
                    tool.data.parent().unwrap().join("listing.json").display(),
                    mise_env.display(),
                ),
            );
            let mise_target = resolve_mise(&tool, &tool.through_latest).await;
            run(&mise_target, registry(false)).await.unwrap();
            assert_eq!(fs::read_to_string(&mise_env).unwrap(), "cache=0s\n");
        }

        #[tokio::test]
        async fn claude_update_follows_the_profile_channel_and_environment() {
            let folder = tempfile::tempdir().unwrap();
            let home = folder.path().canonicalize().unwrap();
            let binary = home.join(".local/share/claude/versions/2.1.330");
            let link = home.join(".local/bin/claude");
            fs::create_dir_all(link.parent().unwrap()).unwrap();
            std::os::unix::fs::symlink(&binary, &link).unwrap();
            let log = home.join("received");
            script(
                &binary,
                &format!(r#"echo "$CLAUDE_CONFIG_DIR" > '{}'"#, log.display()),
            );
            let install = |name: &str, channel: &str| {
                let config = home.join(name);
                fs::create_dir_all(&config).unwrap();
                fs::write(
                    config.join("settings.json"),
                    format!(r#"{{"autoUpdatesChannel":"{channel}"}}"#),
                )
                .unwrap();
                native(Cli::Claude, &link, &binary, &home, Some(&config)).unwrap()
            };
            let stable = install("custom profile", "stable");
            let latest = install("second", "latest");
            let relative = native(
                Cli::Claude,
                &link,
                &binary,
                &home,
                Some(Path::new("custom profile")),
            )
            .unwrap();
            assert_eq!(stable.identity(), relative.identity());
            assert_eq!(stable.command(), relative.command());
            run(&stable, registry(false)).await.unwrap();
            assert_eq!(
                fs::read_to_string(log).unwrap().trim(),
                home.join("custom profile").to_str().unwrap()
            );
            assert_ne!(stable.identity(), latest.identity());
            assert_eq!(stable.identity(), install("third", "stable").identity());
            for (target, channel) in [(stable, "stable"), (latest, "latest")] {
                assert!(
                    target
                        .latest
                        .unwrap()
                        .command()
                        .arguments
                        .iter()
                        .any(|arg| arg.ends_with(&format!("/{channel}")))
                );
            }
        }

        #[tokio::test]
        async fn standalone_codex_updates_only_the_current_link_with_its_own_home() {
            let folder = tempfile::tempdir().unwrap();
            let home = folder.path().canonicalize().unwrap();
            let install = home.join("custom codex");
            let root = install.join("packages/standalone");
            let version = root.join("releases/0.172.0-aarch64-apple-darwin");
            let binary = version.join("bin/codex");
            script(
                &binary,
                r#"echo "$@" > "$CODEX_HOME/received"; echo "$CODEX_INSTALL_DIR" > "$CODEX_HOME/dir""#,
            );
            let link = home.join(".local/bin/codex");
            fs::create_dir_all(link.parent().unwrap()).unwrap();
            std::os::unix::fs::symlink(&version, root.join("current")).unwrap();
            std::os::unix::fs::symlink(root.join("current/bin/codex"), &link).unwrap();
            let active = resolve(Cli::Codex, &link, registry(false)).await.unwrap();
            assert!(active.can_update());
            active.update(registry(false), &mut |_| {}).await.unwrap();
            assert_eq!(
                fs::read_to_string(install.join("received")).unwrap(),
                "update\n"
            );
            assert_eq!(
                fs::read_to_string(install.join("dir")).unwrap().trim(),
                link.parent().unwrap().to_str().unwrap()
            );
            fs::remove_file(&link).unwrap();
            assert!(active.update(registry(false), &mut |_| {}).await.is_err());
            let pinned = resolve(Cli::Codex, &binary, registry(false)).await.unwrap();
            assert!(!pinned.can_update());
        }

        #[tokio::test]
        async fn native_installers_use_their_own_executable_and_ignore_unrelated_paths() {
            let folder = tempfile::tempdir().unwrap();
            let home = folder.path().canonicalize().unwrap();
            fs::create_dir(home.join("local")).unwrap();
            std::os::unix::fs::symlink(home.join("local"), home.join(".local")).unwrap();
            for (cli, path, expected) in [
                (Cli::Antigravity, ".local/bin/agy", "update"),
                (
                    Cli::OpenCode,
                    ".opencode/bin/opencode",
                    "upgrade --method curl",
                ),
                (
                    Cli::Claude,
                    ".local/share/claude/versions/2.1.330",
                    "update",
                ),
            ] {
                let binary = home.join(path);
                let log = home.join("args");
                script(&binary, &format!("echo \"$@\" > '{}'", log.display()));
                let link = home.join(".local/bin").join(cli.command());
                if matches!(cli, Cli::Claude) {
                    std::os::unix::fs::symlink(&binary, &link).unwrap();
                }
                let binary = binary.canonicalize().unwrap();
                let target = native(cli, &link, &binary, &home, None).unwrap();
                run(&target, registry(false)).await.unwrap();
                assert_eq!(fs::read_to_string(&log).unwrap().trim(), expected);
                assert!(
                    native(
                        cli,
                        &link,
                        &home.join("workspace/bin").join(cli.command()),
                        &home,
                        None
                    )
                    .is_none()
                );
            }
        }

        #[tokio::test]
        async fn older_npm_receives_no_unknown_flag_and_progress_flushes_the_last_line() {
            let npm = npm_with_version(
                "10.9.4",
                r#"
                i=0
                while [ "$i" -lt 5000 ]; do
                    echo "working $i"
                    i=$((i + 1))
                done
                echo finished
            "#,
            )
            .await;
            let mut progress = Vec::new();
            npm.installation
                .update(registry(false), &mut |line| progress.push(line))
                .await
                .unwrap();
            let args = fs::read_to_string(npm.prefix.join("installer-arguments")).unwrap();
            assert!(!args.contains("--allow-scripts"));
            assert!(!npm.installation.command().contains("--allow-scripts"));
            assert_eq!(progress.last().map(String::as_str), Some("finished"));
            assert!(progress.len() < 10, "{progress:?}");
        }

        #[tokio::test]
        async fn distinct_release_lookups_do_not_wait_for_each_other() {
            let folder = tempfile::tempdir().unwrap();
            let dir = folder.path().canonicalize().unwrap();
            let gate = dir.join("ready");
            let slow = dir.join("slow");
            let fast = dir.join("fast");
            script(
                &slow,
                &format!(
                    "touch '{}'; while [ -e '{}' ]; do sleep .05; done; echo 1.2.3",
                    gate.display(),
                    gate.display()
                ),
            );
            script(&fast, "echo 1.2.4");
            let installation = |path| {
                Installation::managed(
                    "mise upgrade codex".into(),
                    Latest::Mise(Command::new(path, ["latest", "codex"])),
                    Command::new("mise".into(), ["upgrade", "codex"]),
                    true,
                )
            };
            let first = installation(slow);
            let waiting = tokio::spawn(async move { first.latest(None, registry(false)).await });
            timeout(Duration::from_secs(4), async {
                while !gate.exists() {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap();
            let found = timeout(
                Duration::from_secs(4),
                installation(fast).latest(None, registry(false)),
            )
            .await;
            fs::remove_file(gate).unwrap();
            assert_eq!(waiting.await.unwrap().as_deref(), Some("1.2.3"));
            assert_eq!(found.unwrap().as_deref(), Some("1.2.4"));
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

        /// A mise data directory with one tool install and a `latest` link to it,
        /// and a scripted mise that lists it as requested.
        fn mise_install(requested: &str, name: &str, binary: &str) -> Mise {
            let directory = tempfile::tempdir().unwrap();
            let root = directory.path().canonicalize().unwrap();
            let data = root.join("mise");
            let tools = data.join("installs").join(name);
            let install = tools.join("0.5.0");
            let real = install.join("bin").join(binary);
            script(&real, "exit 0");
            std::os::unix::fs::symlink(&install, tools.join("latest")).unwrap();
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
                    r#"case "$1" in
  which) [ "$2" = '{binary}' ] || exit 1; printf '%s\n' '{}' ;;
  ls) cat '{}' ;;
  latest)
    [ "$2" = '{name}' ] || exit 1
    if [ "$MISE_FETCH_REMOTE_VERSIONS_CACHE" = 0s ]; then echo 9.9.9; else echo 0.5.0; fi ;;
  *) exit 2 ;;
esac"#,
                    real.display(),
                    listing.display(),
                ),
            );
            Mise {
                _directory: directory,
                through_latest: tools.join("latest/bin").join(binary),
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
        async fn mise_checks_the_owning_tool_when_its_binary_has_a_different_name() {
            let tool = mise_install("latest", "antigravity-cli", "agy");
            let installation = mise(
                Cli::Antigravity,
                &tool.through_latest,
                &tool.real,
                &tool.data,
                &tool.bins,
                registry(false),
            )
            .await
            .unwrap();
            assert_eq!(installation.command(), "mise upgrade antigravity-cli");
            assert_eq!(
                installation.latest(None, registry(false)).await.as_deref(),
                Some("9.9.9")
            );
        }

        #[tokio::test]
        async fn a_pinned_mise_version_is_manual_only() {
            let pinned = mise_install("0.5.0", "codex", "codex");
            let installation = resolve_mise(&pinned, &pinned.through_latest).await;
            assert!(!installation.can_update());
            assert!(installation.latest.is_none());
        }

        #[tokio::test]
        async fn an_unpinned_mise_install_updates_only_through_its_latest_link() {
            let unpinned = mise_install("latest", "codex", "codex");
            let installation = resolve_mise(&unpinned, &unpinned.through_latest).await;
            assert!(installation.can_update());
            assert_eq!(installation.command(), "mise upgrade codex");
            assert_eq!(
                installation
                    .latest(Some(Instant::now()), registry(false))
                    .await
                    .as_deref(),
                Some("9.9.9")
            );
            let fixed = resolve_mise(&unpinned, &unpinned.real).await;
            assert!(!fixed.can_update());
        }
    }

    /// npm's global layout and how its tools start on Windows; nothing here
    /// starts a process.
    #[cfg(windows)]
    mod windows {
        use super::*;
        use std::fs;

        /// The `npm.cmd` Node.js installs beside `node.exe` (npm 11).
        const NPM_SHIM: &str = ":: Created by npm, please don't edit manually.\r\n@ECHO OFF\r\n\r\nSETLOCAL\r\n\r\nSET \"NODE_EXE=%~dp0\\node.exe\"\r\nIF NOT EXIST \"%NODE_EXE%\" (\r\n  SET \"NODE_EXE=node\"\r\n)\r\n\r\nSET \"NPM_PREFIX_JS=%~dp0\\node_modules\\npm\\bin\\npm-prefix.js\"\r\nSET \"NPM_CLI_JS=%~dp0\\node_modules\\npm\\bin\\npm-cli.js\"\r\nFOR /F \"delims=\" %%F IN ('CALL \"%NODE_EXE%\" \"%NPM_PREFIX_JS%\"') DO (\r\n  SET \"NPM_PREFIX_NPM_CLI_JS=%%F\\node_modules\\npm\\bin\\npm-cli.js\"\r\n)\r\nIF EXIST \"%NPM_PREFIX_NPM_CLI_JS%\" (\r\n  SET \"NPM_CLI_JS=%NPM_PREFIX_NPM_CLI_JS%\"\r\n)\r\n\r\n\"%NODE_EXE%\" \"%NPM_CLI_JS%\" %*\r\n";
        /// The shim npm writes for Claude Code's command, from a real install.
        const CLAUDE_SHIM: &str = "@ECHO off\r\nGOTO start\r\n:find_dp0\r\nSET dp0=%~dp0\r\nEXIT /b\r\n:start\r\nSETLOCAL\r\nCALL :find_dp0\r\n\"%dp0%\\node_modules\\@anthropic-ai\\claude-code\\bin\\claude.exe\"   %*\r\n";
        /// A shim of another tool that happens to be named `npm.cmd`.
        const FOREIGN_SHIM: &str = "@ECHO off\r\n\"%~dp0\\tools\\npm-wrapper.exe\" %*\r\n";

        struct Registry;
        impl RuntimeRegistry for Registry {
            fn store(&self, _: &str, _: &str) -> Result<(), String> {
                Ok(())
            }
            fn remove(&self, _: &str) -> Result<(), String> {
                Ok(())
            }
        }

        fn file(path: &Path, text: &str) -> PathBuf {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
            path.to_path_buf()
        }

        /// A Node.js folder as its installer lays it out, with `npm.cmd`
        /// written as given.
        fn nodejs(folder: &Path, shim: &str, with_node: bool) -> PathBuf {
            file(&folder.join("npm.cmd"), shim);
            file(&folder.join("npm"), "#!/bin/sh\n");
            if with_node {
                file(&folder.join("node.exe"), "");
            }
            file(&folder.join("node_modules\\npm\\bin\\npm-cli.js"), "// npm")
        }

        #[test]
        fn npm_is_started_as_node_on_its_entry_script_never_as_its_shim() {
            let root = tempfile::tempdir().unwrap();
            let folder = root.path().join("Program Files x\\nodejs");
            let script = nodejs(&folder, NPM_SHIM, true);
            let tool =
                windows_npm::package_tool(std::slice::from_ref(&folder), "npm").expect("npm");
            assert_eq!(tool.executable, folder.join("node.exe"));
            assert_eq!(tool.leading, [script.to_str().unwrap()]);
            // Without a node.exe beside it, the shim runs the first in PATH.
            fs::remove_file(folder.join("node.exe")).unwrap();
            let other = root.path().join("other bin");
            file(&other.join("node.exe"), "");
            let tool =
                windows_npm::package_tool(&[folder.clone(), other.clone()], "npm").expect("npm");
            assert_eq!(tool.executable, other.join("node.exe"));
            assert_eq!(tool.leading, [script.to_str().unwrap()]);
            assert!(windows_npm::package_tool(std::slice::from_ref(&folder), "npm").is_none());
            // A folder holding only the extensionless shell script is passed over.
            let script_only = root.path().join("script only");
            file(&script_only.join("npm"), "#!/bin/sh\n");
            assert!(
                windows_npm::package_tool(&[script_only, folder.clone(), other], "npm")
                    .is_some_and(|tool| tool.leading == [script.to_str().unwrap()])
            );
        }

        #[test]
        fn a_shim_that_does_not_run_npm_is_never_started() {
            let root = tempfile::tempdir().unwrap();
            let foreign = root.path().join("foreign");
            nodejs(&foreign, FOREIGN_SHIM, true);
            let real = root.path().join("nodejs");
            nodejs(&real, NPM_SHIM, true);
            // The first folder holding npm decides, as for the user's shell.
            assert!(windows_npm::package_tool(&[foreign, real.clone()], "npm").is_none());
            // Another manager's shim is not started; its native executable is.
            file(&real.join("pnpm.cmd"), NPM_SHIM);
            assert!(windows_npm::package_tool(std::slice::from_ref(&real), "pnpm").is_none());
            file(&real.join("pnpm.exe"), "");
            let tool =
                windows_npm::package_tool(std::slice::from_ref(&real), "pnpm").expect("pnpm.exe");
            assert_eq!(tool.executable, real.join("pnpm.exe"));
            assert!(tool.leading.is_empty());
        }

        #[test]
        fn npms_layout_needs_the_providers_own_shim_beside_node_modules() {
            let root = tempfile::tempdir().unwrap();
            let prefix = root.path().join("npm prefix");
            file(
                &prefix.join("node_modules\\@anthropic-ai\\claude-code\\bin\\claude.exe"),
                "",
            );
            let canonical = prefix.canonicalize().unwrap();
            assert!(windows_npm::prefix(Cli::Claude, &canonical).is_none());
            file(
                &prefix.join("claude.cmd"),
                &CLAUDE_SHIM.replace("@anthropic-ai\\claude-code", "@someone\\claude"),
            );
            assert!(windows_npm::prefix(Cli::Claude, &canonical).is_none());
            file(&prefix.join("claude.cmd"), CLAUDE_SHIM);
            let found = windows_npm::prefix(Cli::Claude, &canonical).expect("npm's layout");
            // The plain spelling, which npm and the user can both take.
            assert!(!found.to_str().unwrap().starts_with(r"\\?\"), "{found:?}");
            assert_eq!(found.canonicalize().unwrap(), canonical);
            assert!(windows_npm::prefix(Cli::Codex, &canonical).is_none());
        }

        #[tokio::test]
        async fn an_install_without_a_startable_manager_is_a_truthful_manual_update() {
            let root = tempfile::tempdir().unwrap();
            let prefix = root.path().join("npm prefix");
            let real = file(
                &prefix.join("node_modules\\@anthropic-ai\\claude-code\\bin\\claude.exe"),
                "",
            );
            file(&prefix.join("claude.cmd"), CLAUDE_SHIM);
            let real = real.canonicalize().unwrap();
            let npm = package(Cli::Claude, &real, &[], Arc::new(Registry))
                .await
                .expect("npm owns it");
            let plain =
                bytebite_code_contracts::path_spelling::plain(prefix.canonicalize().unwrap());
            assert_eq!(
                npm.command(),
                format!(
                    "npm install -g --prefix \"{}\" \
                     @anthropic-ai/claude-code@latest",
                    plain.display()
                )
            );
            assert!(!npm.can_update());
            assert!(npm.latest.is_none());
            let pnpm = file(
                &root.path().join(
                    "pnpm\\global\\5\\node_modules\\@anthropic-ai\\claude-code\\bin\\claude.exe",
                ),
                "",
            )
            .canonicalize()
            .unwrap();
            let pnpm = package(Cli::Claude, &pnpm, &[], Arc::new(Registry))
                .await
                .expect("pnpm owns it");
            assert_eq!(
                pnpm.command(),
                "pnpm add -g @anthropic-ai/claude-code@latest"
            );
            assert!(!pnpm.can_update());
        }
    }

    #[test]
    fn vendor_metadata_only_accepts_stable_releases_from_the_expected_channel() {
        let read = native_version;
        assert_eq!(
            read(Cli::Codex, br#"{"tag_name":"rust-v0.177.4"}"#).as_deref(),
            Some("0.177.4")
        );
        assert!(read(Cli::Codex, br#"{"tag_name":"rust-v0.178.0-alpha.1"}"#).is_none());
        assert_eq!(
            read(Cli::Antigravity, br#"{"version":"1.5.30"}"#).as_deref(),
            Some("1.5.30")
        );
        assert_eq!(
            read(
                Cli::OpenCode,
                br#"{"channel":"latest","active":true,"version":"2.5.1"}"#
            )
            .as_deref(),
            Some("2.5.1")
        );
        assert!(
            read(
                Cli::OpenCode,
                br#"{"channel":"beta","active":true,"version":"2.5.1"}"#
            )
            .is_none()
        );
        assert_eq!(read(Cli::Claude, b"2.1.332\n").as_deref(), Some("2.1.332"));
        assert!(read(Cli::Claude, b"<html>").is_none());
    }
}
