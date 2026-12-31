//! A private Git configuration for workspace Changes reads.
//!
//! Status, diff and object reads run with a private common directory whose
//! config holds only the validated repository format and a positive list of
//! read settings, resolved once before reading. Global and system config are
//! off, so a filter, diff driver or include added to any live config file
//! during a refresh cannot reach a reader that is already prepared.
use crate::{
    CheckpointError, Result,
    git_read::{self, ReadOutput},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    fs::File,
    path::{Path, PathBuf},
    time::Instant,
};

#[cfg(windows)]
mod windows;

const CONFIG_BYTES: usize = 1024 * 1024;
/// The name of each private Git directory: in the temporary folder on Unix,
/// in the app's own folder there on Windows (`read_context/windows.rs`).
const PRIVATE_PREFIX: &str = "bytebite-code-git-read-";

/// Settings that shape how Git compares and prints the working tree, copied
/// from the effective configuration. None of them names a command.
const READ_SETTINGS: &[&str] = &[
    "core.attributesfile",
    "core.autocrlf",
    "core.bigfilethreshold",
    "core.checkroundtripencoding",
    "core.checkstat",
    "core.eol",
    "core.excludesfile",
    "core.filemode",
    "core.ignorecase",
    "core.precomposeunicode",
    "core.protecthfs",
    "core.protectntfs",
    "core.quotepath",
    "core.safecrlf",
    "core.symlinks",
    "core.trustctime",
    "diff.algorithm",
    "diff.context",
    "diff.dstprefix",
    "diff.indentheuristic",
    "diff.interhunkcontext",
    "diff.mnemonicprefix",
    "diff.noprefix",
    "diff.srcprefix",
    "diff.suppressblankempty",
];
/// Per-driver diff settings (`diff.<driver>.<name>`) that only describe text.
const DRIVER_SETTINGS: &[&str] = &["binary", "funcname", "xfuncname"];
/// Repository metadata a reader needs from the common directory.
const COMMON_METADATA: &[&str] = &["refs", "packed-refs", "reftable", "info"];

const FILTERS: &str = "Git clean/process filters are not supported by this read-only preview.";
const ISOLATION: &str =
    "This Git version cannot isolate the read-only preview from global configuration.";
const FORMAT: &str = "This Git repository format is not supported by this read-only preview.";

pub(crate) enum Prepared<'a> {
    Ready(ReadContext<'a>),
    Unsupported(&'static str),
}

/// The only way to run a Git command that reads the working tree or objects.
pub(crate) struct ReadContext<'a> {
    root: &'a File,
    git_dir: PathBuf,
    objects: PathBuf,
    /// Keeps a sweep from taking `common` while it is in use; dropped first.
    #[cfg(windows)]
    _held: windows::Held,
    common: tempfile::TempDir,
    /// Filter drivers with a command, defined only where the read may leave
    /// them defined while no listed path requests them.
    filters: BTreeSet<String>,
    /// Git composes the names it lists from disk before matching ignore rules.
    #[cfg(target_os = "macos")]
    pub(crate) composes_names: bool,
}

impl ReadContext<'_> {
    /// [`FILTERS`] when the attributes of one of `paths` request a filter
    /// driver that has a command. The private context defines no filter, so
    /// Git would compare such a path without its conversion.
    pub(crate) fn requested_filter<'p>(
        &self,
        paths: impl Iterator<Item = &'p str>,
        deadline: Instant,
    ) -> Result<Option<&'static str>> {
        if self.filters.is_empty() {
            return Ok(None);
        }
        let mut input = Vec::new();
        for path in paths {
            input.extend_from_slice(path.as_bytes());
            input.push(0);
        }
        if input.is_empty() {
            return Ok(None);
        }
        let output = git_read::checked(self.run(
            &["check-attr", "-z", "--stdin", "filter"],
            Some(input),
            CONFIG_BYTES,
            deadline,
        )?)?;
        // Each answer is the path, the attribute and its value.
        let fields: Vec<_> = output.split(|byte| *byte == 0).collect();
        let requested = fields
            .chunks(3)
            .filter(|answer| answer.len() == 3)
            .any(|answer| {
                std::str::from_utf8(answer[2]).is_ok_and(|value| self.filters.contains(value))
            });
        Ok(requested.then_some(FILTERS))
    }

    pub(crate) fn run(
        &self,
        args: &[&str],
        input: Option<Vec<u8>>,
        limit: usize,
        deadline: Instant,
    ) -> Result<ReadOutput> {
        git_read::execute(self.command(), args, input, limit, deadline)
    }

    pub(crate) fn status_prefix(
        &self,
        args: &[&str],
        limit: usize,
        deadline: Instant,
    ) -> Result<(Vec<u8>, bool)> {
        let output = git_read::execute_within(
            self.command(),
            args,
            None,
            git_read::OutputLimit::Prefix(limit),
            deadline,
            std::time::Duration::from_secs(5),
            || Ok(()),
        )?;
        git_read::checked_prefix(output)
    }

    fn command(&self) -> std::process::Command {
        let mut command = git_read::read_command(self.root);
        command
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            // HEAD and the index stay in the original per-worktree directory.
            .env("GIT_DIR", &self.git_dir)
            .env("GIT_COMMON_DIR", self.common.path())
            .env("GIT_OBJECT_DIRECTORY", &self.objects)
            .env("GIT_WORK_TREE", ".");
        command
    }
}

/// Resolve the read configuration once and build the private context.
/// `root` is the worktree; `git_dir` and `common_dir` are its canonical Git
/// directories, already found by discovery in the caller's ownership context.
pub(crate) fn prepare<'a>(
    root: &'a File,
    git_dir: &Path,
    common_dir: &Path,
    deadline: Instant,
) -> Result<Prepared<'a>> {
    let effective = entries(
        &git_read::checked(git_read::discover(
            root,
            &[
                "config",
                "--null",
                "--list",
                "--show-scope",
                "--show-origin",
            ],
            CONFIG_BYTES,
            deadline,
        )?)?,
        true,
    )?;
    let mut filters = BTreeSet::new();
    for Entry {
        scope, key, value, ..
    } in &effective
    {
        let Some(driver) = filter_command(key) else {
            continue;
        };
        if value.as_deref().is_none_or(str::is_empty) {
            continue;
        }
        if refused_wherever_defined(scope) {
            return Ok(Prepared::Unsupported(FILTERS));
        }
        filters.insert(driver.to_owned());
    }
    // Git reads the repository format from this file alone, without includes.
    let format = repository_entries(&effective, root, git_dir, common_dir, deadline)?;
    let Some(format) = repository_format(&format) else {
        return Ok(Prepared::Unsupported(FORMAT));
    };
    let mut settings = BTreeMap::new();
    for Entry { key, value, .. } in effective {
        if is_read_setting(&key) {
            settings.insert(key, value);
        }
    }
    private_context(
        root, git_dir, common_dir, format, settings, None, filters, deadline,
    )
}

/// File navigation uses repository-local format and ignores only. Config
/// includes, user excludes and attribute files can name arbitrary paths.
pub(crate) fn prepare_tree<'a>(
    root: &'a File,
    dirs: &crate::tree_git_directories::TreeGitDirectories,
    deadline: Instant,
) -> Result<Prepared<'a>> {
    let common = &dirs.common;
    let Some(config) = crate::working_file::read(common, Path::new("config"), CONFIG_BYTES)?
        .filter(|config| config.mode != 0o120000)
    else {
        return Ok(Prepared::Unsupported(ISOLATION));
    };
    let local = pairs(&git_read::checked(git_read::execute(
        git_read::isolated_command(common),
        &["config", "--file", "-", "--no-includes", "--null", "--list"],
        Some(config.bytes),
        CONFIG_BYTES,
        deadline,
    )?)?)?;
    let Some(format) = repository_format(&local) else {
        return Ok(Prepared::Unsupported(FORMAT));
    };
    let mut settings: BTreeMap<_, _> = local
        .into_iter()
        .filter(|(key, _)| {
            matches!(
                key.as_str(),
                "core.ignorecase" | "core.precomposeunicode" | "core.symlinks" | "core.filemode"
            )
        })
        .collect();
    settings.insert("core.excludesfile".into(), Some("/dev/null".into()));
    settings.insert("core.attributesfile".into(), Some("/dev/null".into()));
    // Copy only a bounded regular exclude file into the private context. A
    // symlink or an unavailable exclude file cannot supply external rules.
    let exclude = crate::working_file::read(common, Path::new("info/exclude"), CONFIG_BYTES)
        .ok()
        .flatten()
        .filter(|exclude| exclude.mode != 0o120000)
        .map_or_else(Vec::new, |exclude| exclude.bytes);
    private_context(
        root,
        &dirs.git_path,
        &dirs.common_path,
        format,
        settings,
        Some(exclude),
        BTreeSet::new(),
        deadline,
    )
}

#[allow(clippy::too_many_arguments)]
fn private_context<'a>(
    root: &'a File,
    git_dir: &Path,
    common_dir: &Path,
    format: Vec<(String, Value)>,
    settings: BTreeMap<String, Value>,
    exclude: Option<Vec<u8>>,
    filters: BTreeSet<String>,
    deadline: Instant,
) -> Result<Prepared<'a>> {
    #[cfg(unix)]
    let common = tempfile::Builder::new()
        .prefix(PRIVATE_PREFIX)
        .tempdir()
        .map_err(|source| io("create private Git directory", source))?;
    #[cfg(windows)]
    let (common, held) = windows::private_directory(PRIVATE_PREFIX)
        .map_err(|source| io("create private Git directory", source))?;
    #[cfg(target_os = "macos")]
    let composes_names = settings
        .get("core.precomposeunicode")
        .is_some_and(|value| value.as_deref().is_none_or(is_true));
    std::fs::write(
        common.path().join("config"),
        private_config(format, settings),
    )
    .map_err(|source| io("write private Git config", source))?;
    for name in COMMON_METADATA {
        if *name == "info" && exclude.is_some() {
            continue;
        }
        let original = common_dir.join(name);
        #[cfg(unix)]
        if original.symlink_metadata().is_ok() {
            std::os::unix::fs::symlink(&original, common.path().join(name))
                .map_err(|source| io("link Git metadata", source))?;
        }
        #[cfg(windows)]
        if !windows::link(
            common_dir,
            name,
            &common.path().join(name),
            windows::PACKED_REFS_BYTES,
        )
        .map_err(|source| io("link Git metadata", source))?
        {
            return Ok(Prepared::Unsupported(windows::PACKED_REFS));
        }
    }
    if let Some(exclude) = exclude {
        let info = common.path().join("info");
        std::fs::create_dir(&info).map_err(|source| io("create private Git info", source))?;
        std::fs::write(info.join("exclude"), exclude)
            .map_err(|source| io("write private Git exclude rules", source))?;
    }
    let context = ReadContext {
        root,
        git_dir: git_dir.to_owned(),
        objects: common_dir.join("objects"),
        #[cfg(windows)]
        _held: held,
        common,
        filters,
        #[cfg(target_os = "macos")]
        composes_names,
    };
    // Refuse rather than trust the environment: a Git that still loads a
    // global or system file would not be isolated.
    let loaded = entries(
        &git_read::checked(context.run(
            &["config", "--null", "--list", "--show-scope"],
            None,
            CONFIG_BYTES,
            deadline,
        )?)?,
        false,
    )?;
    if loaded
        .iter()
        .any(|entry| !matches!(entry.scope.as_str(), "local" | "command"))
    {
        return Ok(Prepared::Unsupported(ISOLATION));
    }
    Ok(Prepared::Ready(context))
}

/// Git's reading of a boolean setting.
#[cfg(target_os = "macos")]
fn is_true(value: &str) -> bool {
    ["true", "yes", "on"]
        .iter()
        .any(|word| value.eq_ignore_ascii_case(word))
        || value.parse::<i64>().is_ok_and(|number| number != 0)
}

fn invalid(message: &str) -> CheckpointError {
    CheckpointError::Invalid(message.into())
}

fn io(operation: &str, source: std::io::Error) -> CheckpointError {
    CheckpointError::Io {
        operation: operation.into(),
        source,
    }
}

type Value = Option<String>;
/// A config section and optional subsection.
type Section = (String, Option<String>);

fn pair(record: &[u8]) -> Result<(String, Value)> {
    let record =
        std::str::from_utf8(record).map_err(|_| invalid("Git returned non-UTF-8 config"))?;
    Ok(match record.split_once('\n') {
        Some((key, value)) => (key.to_owned(), Some(value.to_owned())),
        // A key written without `=` is an implicit boolean true.
        None => (record.to_owned(), None),
    })
}

/// Parse `git config --null --list`.
fn pairs(bytes: &[u8]) -> Result<Vec<(String, Value)>> {
    bytes
        .split(|byte| *byte == 0)
        .filter(|record| !record.is_empty())
        .map(pair)
        .collect()
}

/// One effective setting and where Git found it.
struct Entry {
    scope: String,
    /// `file:<path>` for a file, with `--show-origin`.
    origin: String,
    key: String,
    value: Value,
}

/// Parse `git config --null --list --show-scope`, `with_origin` also
/// `--show-origin`.
fn entries(bytes: &[u8], with_origin: bool) -> Result<Vec<Entry>> {
    let text = |bytes| {
        std::str::from_utf8(bytes)
            .map(str::to_owned)
            .map_err(|_| invalid("Git returned non-UTF-8 config"))
    };
    let mut records = bytes.split(|byte| *byte == 0);
    let mut result = Vec::new();
    while let Some(scope) = records.next() {
        if scope.is_empty() {
            continue;
        }
        let mut next = || {
            records
                .next()
                .ok_or_else(|| invalid("Git returned an incomplete config entry"))
        };
        let origin = if with_origin {
            text(next()?)?
        } else {
            String::new()
        };
        let (key, value) = pair(next()?)?;
        result.push(Entry {
            scope: text(scope)?,
            origin,
            key,
            value,
        });
    }
    Ok(result)
}

/// The settings the repository's own `config` file holds, without what it
/// includes. They are among the `effective` ones, unless Git spells the file
/// in a way this cannot follow; then Git is asked for the file alone.
fn repository_entries(
    effective: &[Entry],
    root: &File,
    git_dir: &Path,
    common_dir: &Path,
    deadline: Instant,
) -> Result<Vec<(String, Value)>> {
    let config = common_dir.join("config");
    // Git names the config of a `.git` folder from the worktree it runs in.
    let embedded = (git_dir == common_dir).then_some(Path::new(".git/config"));
    let origin = |entry: &&Entry| {
        entry.scope == "local"
            && entry
                .origin
                .strip_prefix("file:")
                .is_some_and(|file| Path::new(file) == config || embedded == Some(Path::new(file)))
    };
    let found: Vec<_> = effective
        .iter()
        .filter(origin)
        .map(|entry| (entry.key.clone(), entry.value.clone()))
        .collect();
    if !found.is_empty() {
        return Ok(found);
    }
    let config = config
        .to_str()
        .ok_or_else(|| invalid("Non-UTF-8 Git directory"))?;
    pairs(&git_read::checked(git_read::discover(
        root,
        &[
            "config",
            "--file",
            config,
            "--no-includes",
            "--null",
            "--list",
        ],
        CONFIG_BYTES,
        deadline,
    )?)?)
}

/// The driver of a filter conversion command key (`filter.<driver>.clean` or
/// `.process`).
fn filter_command(key: &str) -> Option<&str> {
    let rest = key.strip_prefix("filter.")?;
    if !(key.ends_with(".clean") || key.ends_with(".process")) {
        return None;
    }
    // `filter.clean` names no driver; it still counts as a command.
    Some(
        rest.strip_suffix(".clean")
            .or_else(|| rest.strip_suffix(".process"))
            .unwrap_or_default(),
    )
}

/// Whether a filter command defined in configuration `scope` makes the read
/// unavailable even when no listed path requests it.
///
/// On Windows a stock Git for Windows defines the LFS filter system-wide, so
/// a definition in system or global configuration refuses only a read that
/// lists a path requesting it. One in the repository's own configuration
/// still refuses. macOS keeps refusing every definition (an owner decision,
/// docs/plans/windows-phase.md, P6).
#[cfg(not(windows))]
fn refused_wherever_defined(_scope: &str) -> bool {
    true
}

#[cfg(windows)]
fn refused_wherever_defined(scope: &str) -> bool {
    !matches!(scope, "system" | "global")
}

fn is_read_setting(key: &str) -> bool {
    if READ_SETTINGS.contains(&key) {
        return true;
    }
    key.strip_prefix("diff.")
        .and_then(|rest| rest.rsplit_once('.'))
        .is_some_and(|(driver, name)| !driver.is_empty() && DRIVER_SETTINGS.contains(&name))
}

/// The format lines for the private config, or `None` when Git would need
/// behavior this reader cannot reproduce.
fn repository_format(config: &[(String, Value)]) -> Option<Vec<(String, Value)>> {
    let last = |name: &str| {
        config
            .iter()
            .rev()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone().unwrap_or_else(|| "true".into()))
    };
    let version = last("core.repositoryformatversion").unwrap_or_else(|| "0".into());
    let mut format = vec![
        ("core.repositoryformatversion".into(), Some(version.clone())),
        ("core.bare".into(), Some("false".into())),
    ];
    match version.as_str() {
        // Version 0 ignores extensions.
        "0" => return Some(format),
        "1" => {}
        _ => return None,
    }
    for (key, value) in config {
        let Some(extension) = key.strip_prefix("extensions.") else {
            continue;
        };
        let value = value.as_deref().unwrap_or("true").to_ascii_lowercase();
        match extension {
            "objectformat" if matches!(value.as_str(), "sha1" | "sha256") => {}
            "refstorage" if matches!(value.as_str(), "files" | "reftable") => {}
            // Resolved through the effective config; never loaded live.
            "worktreeconfig" => continue,
            // Lazy fetching is off, nothing is pruned or written, and the
            // worktree directories are routed by absolute path.
            "partialclone" | "preciousobjects" | "relativeworktrees" | "noop" | "noop-v1" => {
                continue;
            }
            _ => return None,
        }
        format.retain(|(existing, _)| existing != key);
        format.push((key.clone(), Some(value)));
    }
    Some(format)
}

fn quoted(value: &str) -> String {
    let mut result = String::from("\"");
    for character in value.chars() {
        match character {
            '\\' => result.push_str("\\\\"),
            '"' => result.push_str("\\\""),
            '\n' => result.push_str("\\n"),
            '\t' => result.push_str("\\t"),
            '\u{8}' => result.push_str("\\b"),
            _ => result.push(character),
        }
    }
    result.push('"');
    result
}

fn private_config(format: Vec<(String, Value)>, settings: BTreeMap<String, Value>) -> String {
    let mut sections: BTreeMap<Section, Vec<(String, Value)>> = BTreeMap::new();
    for (key, value) in format.into_iter().chain(settings) {
        let (section, rest) = key.split_once('.').expect("config keys have a section");
        let (subsection, name) = match rest.rsplit_once('.') {
            Some((subsection, name)) => (Some(subsection.to_owned()), name),
            None => (None, rest),
        };
        sections
            .entry((section.to_owned(), subsection))
            .or_default()
            .push((name.to_owned(), value));
    }
    let mut text = String::new();
    for ((section, subsection), values) in sections {
        match subsection {
            Some(subsection) => {
                let _ = writeln!(text, "[{section} {}]", quoted(&subsection));
            }
            None => {
                let _ = writeln!(text, "[{section}]");
            }
        }
        for (name, value) in values {
            match value {
                Some(value) => {
                    let _ = writeln!(text, "\t{name} = {}", quoted(&value));
                }
                None => {
                    let _ = writeln!(text, "\t{name}");
                }
            }
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git(root: &Path, args: &[&str]) -> Vec<u8> {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(root)
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        output.stdout
    }

    fn bytes(root: &Path) -> Vec<Vec<u8>> {
        let mut refs = git(root, &["for-each-ref"]);
        refs.extend(git(root, &["rev-parse", "HEAD"]));
        vec![
            std::fs::read(root.join(".git/index")).unwrap(),
            refs,
            std::fs::read(root.join("tracked")).unwrap(),
        ]
    }

    /// A folder handle Git can be started in.
    fn folder(path: &Path) -> File {
        #[cfg(unix)]
        return File::open(path).unwrap();
        #[cfg(windows)]
        return crate::pinned_folder::PinnedFolder::open(path)
            .unwrap()
            .into_handle();
    }

    #[test]
    fn config_changed_after_preparation_cannot_reach_readers() {
        let temp = tempfile::tempdir().unwrap();
        let root = bytebite_code_contracts::path_spelling::canonical(temp.path()).unwrap();
        git(&root, &["init", "-q"]);
        git(&root, &["config", "user.name", "ByteBite Code test"]);
        git(&root, &["config", "user.email", "test@example.invalid"]);
        std::fs::write(root.join("tracked"), "before\n").unwrap();
        std::fs::write(
            root.join(".gitattributes"),
            "tracked filter=sentinel diff=sentinel\n",
        )
        .unwrap();
        git(&root, &["add", "."]);
        git(&root, &["commit", "-qm", "baseline"]);
        std::fs::write(root.join("tracked"), "after\n").unwrap();
        let directory = folder(&root);
        let deadline = Instant::now() + std::time::Duration::from_secs(10);
        let git_dir = root.join(".git");
        let Prepared::Ready(context) = prepare(&directory, &git_dir, &git_dir, deadline).unwrap()
        else {
            panic!("an ordinary repository is supported");
        };
        let read = |args: &[&str]| {
            git_read::checked(context.run(args, None, 1 << 20, deadline).unwrap()).unwrap()
        };
        let diff = &[
            "diff",
            "--patch",
            "--no-ext-diff",
            "--no-textconv",
            "--",
            "tracked",
        ];
        let status = &["status", "--porcelain=v2", "-z", "--", "."];
        let expected = (read(diff), read(status));
        // Each live config source now defines the conversion and diff commands.
        let marker = root.join("command-ran");
        // Git runs the command in its POSIX shell, on Windows too.
        let command = format!(
            "touch '{}'; cat",
            marker.display().to_string().replace('\\', "/")
        );
        std::fs::write(
            git_dir.join("included"),
            format!("[filter \"sentinel\"]\n\tprocess = {}\n", quoted(&command)),
        )
        .unwrap();
        git(&root, &["config", "filter.sentinel.clean", &command]);
        git(&root, &["config", "filter.sentinel.required", "true"]);
        git(&root, &["config", "diff.sentinel.command", &command]);
        git(&root, &["config", "diff.sentinel.textconv", &command]);
        git(&root, &["config", "include.path", "included"]);
        git(&root, &["config", "extensions.worktreeConfig", "true"]);
        git(&root, &["config", "--worktree", "core.fsmonitor", &command]);
        let before = bytes(&root);
        assert_eq!((read(diff), read(status)), expected);
        assert!(!marker.exists());
        assert_eq!(bytes(&root), before);
        // The same change does reach a reader that uses the live config.
        let _ = git_read::discover(&directory, diff, 1 << 20, deadline);
        assert!(marker.exists());
    }

    #[test]
    fn unknown_or_future_formats_are_unsupported() {
        let config = |entries: &[(&str, &str)]| -> Vec<(String, Value)> {
            entries
                .iter()
                .map(|(key, value)| (key.to_string(), Some(value.to_string())))
                .collect()
        };
        assert!(repository_format(&config(&[("core.repositoryformatversion", "2")])).is_none());
        assert!(
            repository_format(&config(&[
                ("core.repositoryformatversion", "1"),
                ("extensions.unknown", "x"),
            ]))
            .is_none()
        );
        let format = repository_format(&config(&[
            ("core.repositoryformatversion", "1"),
            ("extensions.objectformat", "sha256"),
            ("extensions.worktreeconfig", "true"),
        ]))
        .unwrap();
        assert!(format.contains(&("extensions.objectformat".into(), Some("sha256".into()))));
        assert!(
            !format
                .iter()
                .any(|(key, _)| key == "extensions.worktreeconfig")
        );
    }
}
