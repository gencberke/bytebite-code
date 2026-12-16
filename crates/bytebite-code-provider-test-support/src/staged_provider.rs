//! A scripted peer staged where an adapter expects a provider executable.
//!
//! A test describes what the provider sees and does at each launch: the
//! variables it is given and the rules it follows before the peer runs, such
//! as appending a record or answering some arguments on its own
//! ([`crate::staged_launch`]). [`StagedProvider::stage`] writes that down and
//! returns the path the test hands to the adapter.
//!
//! On Unix that path is a shell script that does those things and `exec`s the
//! peer. Windows starts only `.exe` files, so there it is the peer itself under
//! the provider's name, with a sidecar beside it that the peer applies at the
//! start of `main` ([`apply_sidecar`]). No shell, batch file or wrapper process
//! is involved, so the provider's process tree is the one `exec` leaves.

use crate::staged_launch::{Launch, Step, Value, text};
pub use crate::staged_launch::{LaunchField, Rule, apply_sidecar, sleep_command};
use std::{
    env,
    ffi::OsStr,
    path::{Path, PathBuf},
    process::Command,
};

/// The scripted peer `name` that Cargo built beside the running test binary,
/// next to it or one folder up (a test binary sits in `deps`).
pub fn scripted_peer(name: &str) -> PathBuf {
    let current = env::current_exe().unwrap();
    let parent = current.parent().unwrap();
    let file = format!("{name}{}", env::consts::EXE_SUFFIX);
    [parent.join(&file), parent.join("..").join(&file)]
        .into_iter()
        .find(|path| path.is_file())
        .unwrap_or_else(|| panic!("build the scripted peer {name} first"))
        .canonicalize()
        .unwrap()
}

/// `path` resolved as the runtime hands it to a provider: canonical, and in the
/// plain spelling (`C:\…`) rather than the verbatim one (`\\?\C:\…`) that
/// `canonicalize` gives on Windows. A test compares what a provider saw with it.
pub fn provider_path(path: &Path) -> PathBuf {
    let canonical = path.canonicalize().unwrap();
    let plain = canonical
        .to_str()
        .and_then(|text| text.strip_prefix(r"\\?\"))
        .filter(|drive| drive.as_bytes().get(1) == Some(&b':'))
        .map(PathBuf::from);
    plain.unwrap_or(canonical)
}

/// Where [`StagedProvider::stage`] puts a provider staged in `folder` as
/// `name`, for a test that hands the same provider to the adapter again.
pub fn staged_executable(folder: &Path, name: &str) -> PathBuf {
    folder.join(format!("{name}{}", env::consts::EXE_SUFFIX))
}

/// A command that only sleeps for `seconds`, for a peer's own descendant:
/// `/bin/sleep` on Unix. Windows has no sleep program, so there `peer`, a
/// scripted peer, sleeps instead. A test's own bystander is a
/// [`crate::liveness::Bystander`], which inherits none of the test's handles.
pub fn sleeper(peer: &Path, seconds: u64) -> Command {
    if cfg!(windows) {
        return sleep_command(peer, seconds);
    }
    let mut command = Command::new("/bin/sleep");
    command.arg(seconds.to_string());
    command
}

/// A scripted peer and what it sees and does at each launch.
#[derive(Clone, Debug)]
pub struct StagedProvider {
    peer: PathBuf,
    launch: Launch,
}

impl StagedProvider {
    pub fn new(peer: impl Into<PathBuf>) -> Self {
        Self {
            peer: peer.into(),
            launch: Launch::default(),
        }
    }

    /// Give the peer `name` set to `value`.
    pub fn variable(mut self, name: &str, value: impl AsRef<OsStr>) -> Self {
        self.launch
            .variables
            .push((name.into(), Value::Text(text(value.as_ref()))));
        self
    }

    /// Give the peer `name` set to the text `file` holds when it is launched.
    pub fn variable_from_file(mut self, name: &str, file: impl AsRef<OsStr>) -> Self {
        self.launch
            .variables
            .push((name.into(), Value::FileContents(text(file.as_ref()))));
        self
    }

    /// Append a line of `fields`, separated by `separator`, to `path` at each
    /// launch, after the variables are set.
    pub fn record(
        self,
        path: impl AsRef<OsStr>,
        separator: char,
        fields: impl IntoIterator<Item = LaunchField>,
    ) -> Self {
        self.rule(Rule::launch(&[]).record(path, separator, fields))
    }

    /// Follow `rule` at each launch, after the variables and the rules before it.
    pub fn rule(mut self, rule: Rule) -> Self {
        self.launch.rules.push(rule);
        self
    }

    /// Stage the provider in `folder` as `name` and return the path to hand
    /// to the adapter. Staging again in the same place replaces the provider.
    #[cfg(unix)]
    pub fn stage(&self, folder: &Path, name: &str) -> PathBuf {
        use std::{fs, os::unix::fs::PermissionsExt};
        let executable = staged_executable(folder, name);
        fs::write(&executable, self.script()).unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
        executable
    }

    /// Stage the provider in `folder` as `name` and return the path to hand
    /// to the adapter. Staging again in the same place replaces the provider.
    #[cfg(windows)]
    pub fn stage(&self, folder: &Path, name: &str) -> PathBuf {
        use std::fs;
        let executable = staged_executable(folder, name);
        if executable.exists() {
            fs::remove_file(&executable).unwrap();
        }
        // A link costs nothing; a copy serves a folder on another volume.
        if fs::hard_link(&self.peer, &executable).is_err() {
            fs::copy(&self.peer, &executable).unwrap();
        }
        fs::write(
            crate::staged_launch::sidecar_path(&executable),
            self.launch.to_json().to_string(),
        )
        .unwrap();
        executable
    }

    /// The shell script that does what the launch describes, then `exec`s the peer.
    #[cfg_attr(not(unix), allow(dead_code))]
    fn script(&self) -> String {
        let mut script = String::from("#!/bin/sh\n");
        for (name, value) in &self.launch.variables {
            match value {
                Value::Text(value) => script += &format!("export {name}={}\n", quote(value)),
                Value::FileContents(file) => {
                    script += &format!("export {name}=\"$(cat {})\"\n", quote(file))
                }
            }
        }
        for rule in &self.launch.rules {
            let mut body: String = rule.steps.iter().map(step_script).collect();
            if let Some(code) = rule.exit_code() {
                body += &format!("exit {code}\n");
            }
            let mut tests: Vec<String> = rule
                .arguments()
                .iter()
                .enumerate()
                .map(|(index, argument)| {
                    format!("[ \"${{{}-}}\" = {} ]", index + 1, quote(argument))
                })
                .collect();
            if let Some((path, exists)) = rule.file() {
                let negation = if exists { "" } else { "! " };
                tests.push(format!("[ {negation}-f {} ]", quote(path)));
            }
            if tests.is_empty() {
                script += &body;
            } else {
                script += &format!("if {}; then\n", tests.join(" && "));
                for line in body.lines() {
                    script += &format!("  {line}\n");
                }
                script += "fi\n";
            }
        }
        script += &format!("exec {} \"$@\"\n", quote(&text(self.peer.as_os_str())));
        script
    }
}

/// The shell lines that take `step`.
#[cfg_attr(not(unix), allow(dead_code))]
fn step_script(step: &Step) -> String {
    match step {
        Step::Record {
            path,
            separator,
            fields,
        } => {
            let mut preamble = String::new();
            let values: Vec<String> = fields
                .iter()
                .map(|field| match field {
                    LaunchField::Arguments => "\"$*\"".to_owned(),
                    LaunchField::Argument(position) => {
                        assert!((1..=9).contains(position), "a shell positional parameter");
                        format!("\"${position}\"")
                    }
                    LaunchField::Phase(flags) => {
                        preamble += &format!(
                            "phase=\"$1\"\nfor arg do\n  case \"$arg\" in {}) phase=\"$arg\";; esac\ndone\n",
                            flags.join("|")
                        );
                        "\"$phase\"".to_owned()
                    }
                    LaunchField::Variable(name) => format!("\"${{{name}-}}\""),
                    LaunchField::VariableNames(prefixes) => {
                        preamble += &format!(
                            "names=$(env | grep -E '^({})' | cut -d= -f1 | sort | tr '\\n' ' ')\n",
                            prefixes.join("|")
                        );
                        "\"$names\"".to_owned()
                    }
                    LaunchField::WorkingFolder => "\"$(/bin/pwd -P)\"".to_owned(),
                })
                .collect();
            let separator = match separator {
                '\t' => "\\t".to_owned(),
                '\n' => "\\n".to_owned(),
                other => other.to_string(),
            };
            let format = vec!["%s"; values.len()].join(&separator);
            format!(
                "{preamble}printf '{format}\\n' {} >> {}\n",
                values.join(" "),
                quote(path)
            )
        }
        Step::Stdout(line) => format!("printf '%s\\n' {}\n", quote(line)),
        Step::Stderr(line) => format!("printf '%s\\n' {} >&2\n", quote(line)),
        Step::Touch(path) => format!(": > {}\n", quote(path)),
        Step::WritePid(path) => format!("printf '%s' \"$$\" > {}\n", quote(path)),
        Step::HoldDetachedChild { pid_file, seconds } => format!(
            "/usr/bin/python3 -c 'import os,sys,time; os.setsid(); open(sys.argv[1],\"w\").write(str(os.getpid())); time.sleep({seconds})' {} &\nwait\n",
            quote(pid_file)
        ),
        Step::Sleep(seconds) => format!("sleep {seconds}\n"),
    }
}

/// The shell's single-quoted spelling of `value`.
#[cfg_attr(not(unix), allow(dead_code))]
fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}
