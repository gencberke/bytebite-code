use crate::{Job, provider_path};
use async_trait::async_trait;
use bytebite_code_provider::{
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
    claude_config: Option<PathBuf>,
    codex_install: Option<(PathBuf, PathBuf)>,
}

impl Command {
    fn new(executable: PathBuf, arguments: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            executable,
            codex_install: None,
            claude_config: None,
            arguments: arguments.into_iter().map(Into::into).collect(),
        }
    }

    fn identity(&self) -> String {
        format!(
            "{:?}:{:?}:{:?}",
            self.executable, self.arguments, self.codex_install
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
                            .get(if *cask {
                                "token"
                            } else if name.contains('/') {
                                "full_name"
                            } else {
                                "name"
                            })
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
            Self::Mise(_) | Self::Native(_, Cli::Claude) => {
                String::from_utf8(output.to_vec()).ok()?
            }
            Self::Native(_, cli) => {
                let manifest: serde_json::Value = serde_json::from_slice(output).ok()?;
                match cli {
                    Cli::Codex => manifest["tag_name"].as_str()?.strip_prefix("rust-v")?,
                    Cli::OpenCode
                        if manifest["channel"] != "latest" || manifest["active"] != true =>
                    {
                        return None;
                    }
                    _ => manifest["version"].as_str()?,
                }
                .to_owned()
            }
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
        let mut values = Vec::new();
        let mut home_environment = command
            .claude_config
            .as_deref()
            .map(|dir| ("CLAUDE_CONFIG_DIR", dir));
        if let Some((home, link)) = &command.codex_install {
            if link.canonicalize().ok().as_ref() != Some(&command.executable) {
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
    resolve_with_profile(cli, executable, None, registry).await
}

pub async fn resolve_with_profile(
    cli: Cli,
    executable: &Path,
    profile: Option<&Path>,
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
        install = brew(cli, executable, &real, registry).await;
    }
    install
        .or_else(|| native(cli, executable, &real, &std::env::home_dir()?, profile))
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
    if !executable_file(&executable) {
        return Some(Installation::manual(brew_command(name, cask)));
    }
    let reported = probe(&Command::new(executable.clone(), ["--prefix"]), registry).await?;
    let reported = std::str::from_utf8(&reported).ok()?.trim();
    if Path::new(reported).canonicalize().ok()?.as_path() != prefix {
        return None;
    }
    let name = if name == "opencode-v2" {
        "anomalyco/tap/opencode-v2"
    } else {
        name
    };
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
        // A custom alias can point straight into a version Brew will remove.
        selected == prefix.join("bin").join(cli.command())
            && writable(&package)
            && writable(&prefix.join("bin")),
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
    let package = cli.package()?;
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

// Native installers own the download and installation. Only a stable
// version is read from the vendor's metadata. No URL or command in the
// response ever reaches the installer.
fn release_probe(cli: Cli, url: &str) -> Latest {
    Latest::Native(
        Command::new(
            "/usr/bin/curl".into(),
            [
                "-q",
                "--fail",
                "--silent",
                "--location",
                "--proto",
                "=https",
                "--max-time",
                "8",
                "--max-filesize",
                "262144",
                url,
            ],
        ),
        cli,
    )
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
            let versions = home.join(".local/share/claude/versions");
            if !real.starts_with(&versions) {
                return None;
            }
            if executable != bin.join("claude") {
                return Some(Installation::manual("claude update".into()));
            }
            let config = crate::configuration_directory(
                profile,
                "CLAUDE_CONFIG_DIR",
                ".claude",
                &std::env::temp_dir(),
            )?;
            let channel = claude_channel(
                &config,
                Path::new("/Library/Application Support/ClaudeCode"),
            );
            let url = format!("https://downloads.claude.ai/claude-code-releases/{channel}");
            let mut update = Command::new(real.to_owned(), ["update"]);
            let display = format!(
                "CLAUDE_CONFIG_DIR={} claude update",
                quote(config.to_str()?)
            );
            update.claude_config = Some(config);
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
        Cli::Antigravity if real == bin.join("agy") => {
            let arch = match std::env::consts::ARCH {
                "aarch64" => "arm64",
                "x86_64" => "amd64",
                _ => return None,
            };
            (
                format!(
                    "https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests/darwin_{arch}.json"
                ),
                vec!["update"],
                writable(&bin),
            )
        }
        Cli::OpenCode if real == home.join(".opencode/bin/opencode") => (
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
        async fn homebrew_only_upgrades_through_a_moving_link() {
            let folder = tempfile::tempdir().unwrap();
            let prefix = folder.path().canonicalize().unwrap();
            let binary = prefix.join("Caskroom/claude-code@latest/2.1.330/claude");
            script(&binary, "exit 0");
            script(
                &prefix.join("bin/brew"),
                &format!(
                    r#"case "$1" in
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
                active.latest(true, registry(false)).await.as_deref(),
                Some("2.1.332")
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
    fn vendor_metadata_only_accepts_stable_releases_from_the_expected_channel() {
        let read = |cli, bytes: &[u8]| release_probe(cli, "https://example.invalid").version(bytes);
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
