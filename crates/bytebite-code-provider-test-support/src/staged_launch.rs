//! What a staged provider does at each launch, and how a peer applies it.
//!
//! [`crate::staged_provider`] writes a [`Launch`] down: as a shell script on
//! Unix, as a sidecar beside the peer on Windows. Every scripted peer calls
//! [`apply_sidecar`] first in `main`. A peer outside this crate includes this
//! file by path, so it uses only `std` and `serde_json`.

use serde_json::Value as Json;
#[cfg(windows)]
use serde_json::json;
use std::{
    env,
    ffi::OsStr,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::Duration,
};

/// What the sidecar beside a staged peer is named after the peer's own name.
pub const SIDECAR_EXTENSION: &str = "staged.json";

/// The argument a peer is started with to be a launch's detached child.
const DETACHED_CHILD_ARGUMENT: &str = "--staged-detached-child";

/// The argument a peer is started with only to sleep.
pub const SLEEP_ARGUMENT: &str = "--staged-sleep";

/// Start `peer`, a scripted peer, only to sleep for `seconds`: Windows has no
/// `/bin/sleep`. No sidecar is applied and nothing is recorded.
pub fn sleep_command(peer: &Path, seconds: u64) -> Command {
    let mut command = Command::new(peer);
    command.args([SLEEP_ARGUMENT, &seconds.to_string()]);
    command
}

/// The variables a launch sets, then its rules in order.
#[derive(Clone, Debug, Default)]
pub struct Launch {
    pub variables: Vec<(String, Value)>,
    pub rules: Vec<Rule>,
}

/// A variable's value. A shell `export` sets it whatever the provider
/// inherited, so a staged value always replaces an inherited one.
#[derive(Clone, Debug)]
pub enum Value {
    Text(String),
    /// The file's text at launch, without its trailing newlines, as `$(cat)`
    /// gives it; empty when the file is missing.
    FileContents(String),
}

/// Steps a launch takes when its arguments begin with `arguments` and the
/// file condition holds, after the variables are set. A rule with an exit
/// ends the launch there; otherwise the next rule follows, and after the last
/// the peer runs.
#[derive(Clone, Debug, Default)]
pub struct Rule {
    arguments: Vec<String>,
    file: Option<(String, bool)>,
    pub(crate) steps: Vec<Step>,
    exit: Option<i32>,
}

/// One thing a rule does.
#[derive(Clone, Debug)]
pub enum Step {
    /// Append a line of the fields, separated, to the file.
    Record {
        path: String,
        separator: char,
        fields: Vec<LaunchField>,
    },
    /// Print a line to standard output.
    Stdout(String),
    /// Print a line to standard error.
    Stderr(String),
    /// Create the file empty.
    Touch(String),
    /// Write the provider's own process id to the file.
    WritePid(String),
    /// Start a child that leaves the provider's process group, writes its
    /// own process id to the file and sleeps; then wait for it.
    HoldDetachedChild { pid_file: String, seconds: u64 },
    /// Sleep.
    Sleep(u64),
}

/// A field of a launch record.
#[derive(Clone, Debug)]
pub enum LaunchField {
    /// Every argument, separated by spaces (`"$*"`).
    Arguments,
    /// The argument at `position`, counted from 1, or nothing (`"$1"`).
    Argument(usize),
    /// The last argument that is one of these flags, else the first argument.
    Phase(Vec<String>),
    /// The variable's value, or nothing when it is unset (`"${NAME-}"`).
    Variable(String),
    /// The sorted names of the variables starting with one of these prefixes,
    /// each followed by a space.
    VariableNames(Vec<String>),
    /// The working folder with links resolved (`/bin/pwd -P`).
    WorkingFolder,
}

impl Rule {
    /// A rule for launches whose arguments begin with `arguments`; every
    /// launch when it is empty.
    pub fn launch(arguments: &[&str]) -> Self {
        Self {
            arguments: arguments
                .iter()
                .map(|argument| (*argument).into())
                .collect(),
            ..Self::default()
        }
    }

    /// Only while `path` is a file; a relative path is read from the working folder.
    pub fn if_file(mut self, path: impl AsRef<OsStr>) -> Self {
        self.file = Some((text(path.as_ref()), true));
        self
    }

    /// Only while `path` is not a file.
    pub fn unless_file(mut self, path: impl AsRef<OsStr>) -> Self {
        self.file = Some((text(path.as_ref()), false));
        self
    }

    /// Append a line of `fields`, separated by `separator`, to `path`.
    pub fn record(
        mut self,
        path: impl AsRef<OsStr>,
        separator: char,
        fields: impl IntoIterator<Item = LaunchField>,
    ) -> Self {
        assert!(
            !matches!(separator, '%' | '\\' | '\''),
            "a separator the shell's printf would read as syntax"
        );
        self.steps.push(Step::Record {
            path: text(path.as_ref()),
            separator,
            fields: fields.into_iter().collect(),
        });
        self
    }

    pub fn stdout(mut self, line: &str) -> Self {
        self.steps.push(Step::Stdout(line.into()));
        self
    }

    pub fn stderr(mut self, line: &str) -> Self {
        self.steps.push(Step::Stderr(line.into()));
        self
    }

    pub fn touch(mut self, path: impl AsRef<OsStr>) -> Self {
        self.steps.push(Step::Touch(text(path.as_ref())));
        self
    }

    pub fn write_pid(mut self, path: impl AsRef<OsStr>) -> Self {
        self.steps.push(Step::WritePid(text(path.as_ref())));
        self
    }

    pub fn hold_detached_child(mut self, pid_file: impl AsRef<OsStr>, seconds: u64) -> Self {
        self.steps.push(Step::HoldDetachedChild {
            pid_file: text(pid_file.as_ref()),
            seconds,
        });
        self
    }

    pub fn sleep(mut self, seconds: u64) -> Self {
        self.steps.push(Step::Sleep(seconds));
        self
    }

    /// End the launch with `code` after the steps, without starting the peer.
    pub fn exit(mut self, code: i32) -> Self {
        self.exit = Some(code);
        self
    }

    pub(crate) fn arguments(&self) -> &[String] {
        &self.arguments
    }

    pub(crate) fn file(&self) -> Option<(&str, bool)> {
        self.file
            .as_ref()
            .map(|(path, exists)| (path.as_str(), *exists))
    }

    pub(crate) fn exit_code(&self) -> Option<i32> {
        self.exit
    }

    fn applies(&self, arguments: &[String]) -> bool {
        arguments.starts_with(&self.arguments)
            && self
                .file
                .as_ref()
                .is_none_or(|(path, exists)| Path::new(path).is_file() == *exists)
    }
}

impl Launch {
    #[cfg(windows)]
    pub fn to_json(&self) -> Json {
        let variables: Vec<Json> = self
            .variables
            .iter()
            .map(|(name, value)| match value {
                Value::Text(value) => json!({"name": name, "text": value}),
                Value::FileContents(file) => json!({"name": name, "file": file}),
            })
            .collect();
        let rules: Vec<Json> = self
            .rules
            .iter()
            .map(|rule| {
                json!({
                    "arguments": rule.arguments,
                    "file": rule.file.as_ref().map(|(path, exists)| json!({"path": path, "exists": exists})),
                    "steps": rule.steps.iter().map(Step::to_json).collect::<Vec<_>>(),
                    "exit": rule.exit,
                })
            })
            .collect();
        json!({"variables": variables, "rules": rules})
    }

    fn from_json(launch: &Json) -> Self {
        let variables = launch["variables"]
            .as_array()
            .unwrap()
            .iter()
            .map(|variable| {
                let value = match variable["text"].as_str() {
                    Some(value) => Value::Text(value.into()),
                    None => Value::FileContents(string(&variable["file"])),
                };
                (string(&variable["name"]), value)
            })
            .collect();
        let rules = launch["rules"]
            .as_array()
            .unwrap()
            .iter()
            .map(|rule| Rule {
                arguments: strings(&rule["arguments"]),
                file: rule["file"]
                    .as_object()
                    .map(|file| (string(&file["path"]), file["exists"].as_bool().unwrap())),
                steps: rule["steps"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(Step::from_json)
                    .collect(),
                exit: rule["exit"].as_i64().map(|code| code as i32),
            })
            .collect();
        Self { variables, rules }
    }
}

impl Step {
    #[cfg(windows)]
    fn to_json(&self) -> Json {
        match self {
            Self::Record {
                path,
                separator,
                fields,
            } => json!({"record": {
                "path": path,
                "separator": separator.to_string(),
                "fields": fields.iter().map(LaunchField::to_json).collect::<Vec<_>>(),
            }}),
            Self::Stdout(line) => json!({"stdout": line}),
            Self::Stderr(line) => json!({"stderr": line}),
            Self::Touch(path) => json!({"touch": path}),
            Self::WritePid(path) => json!({"writePid": path}),
            Self::HoldDetachedChild { pid_file, seconds } => {
                json!({"holdDetachedChild": {"pidFile": pid_file, "seconds": seconds}})
            }
            Self::Sleep(seconds) => json!({"sleep": seconds}),
        }
    }

    fn from_json(step: &Json) -> Self {
        let (kind, value) = step.as_object().unwrap().iter().next().unwrap();
        match kind.as_str() {
            "record" => Self::Record {
                path: string(&value["path"]),
                separator: string(&value["separator"]).chars().next().unwrap(),
                fields: value["fields"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(LaunchField::from_json)
                    .collect(),
            },
            "stdout" => Self::Stdout(string(value)),
            "stderr" => Self::Stderr(string(value)),
            "touch" => Self::Touch(string(value)),
            "writePid" => Self::WritePid(string(value)),
            "holdDetachedChild" => Self::HoldDetachedChild {
                pid_file: string(&value["pidFile"]),
                seconds: value["seconds"].as_u64().unwrap(),
            },
            "sleep" => Self::Sleep(value.as_u64().unwrap()),
            other => panic!("a staged launch step: {other}"),
        }
    }

    fn apply(&self, arguments: &[String]) {
        match self {
            Self::Record {
                path,
                separator,
                fields,
            } => {
                let line = fields
                    .iter()
                    .map(|field| field.value(arguments))
                    .collect::<Vec<_>>()
                    .join(&separator.to_string());
                // One write per line, as `>>` appends it.
                OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)
                    .and_then(|mut file| file.write_all(format!("{line}\n").as_bytes()))
                    .unwrap_or_else(|error| panic!("{path}: {error}"));
            }
            Self::Stdout(line) => {
                let mut output = std::io::stdout().lock();
                writeln!(output, "{line}")
                    .and_then(|()| output.flush())
                    .unwrap();
            }
            Self::Stderr(line) => eprintln!("{line}"),
            Self::Touch(path) => fs::write(path, "").unwrap(),
            Self::WritePid(path) => fs::write(path, std::process::id().to_string()).unwrap(),
            Self::HoldDetachedChild { pid_file, seconds } => {
                let mut child = Command::new(env::current_exe().unwrap());
                child
                    .args([DETACHED_CHILD_ARGUMENT, &seconds.to_string(), pid_file])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                detach(&mut child);
                child.spawn().unwrap().wait().unwrap();
            }
            Self::Sleep(seconds) => thread::sleep(Duration::from_secs(*seconds)),
        }
    }
}

/// Leave the provider's process group, as `setsid` does. On Windows the child
/// also leaves the console; it stays in the provider's Job Object.
#[cfg(unix)]
fn detach(child: &mut Command) {
    use std::os::unix::process::CommandExt;
    child.process_group(0);
}

/// Leave the provider's process group, as `setsid` does. On Windows the child
/// also leaves the console; it stays in the provider's Job Object.
#[cfg(windows)]
fn detach(child: &mut Command) {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    child.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
}

impl LaunchField {
    #[cfg(windows)]
    fn to_json(&self) -> Json {
        match self {
            Self::Arguments => json!("arguments"),
            Self::Argument(position) => json!({"argument": position}),
            Self::Phase(flags) => json!({"phase": flags}),
            Self::Variable(name) => json!({"variable": name}),
            Self::VariableNames(prefixes) => json!({"variableNames": prefixes}),
            Self::WorkingFolder => json!("workingFolder"),
        }
    }

    fn from_json(field: &Json) -> Self {
        if let Some(kind) = field.as_str() {
            return match kind {
                "arguments" => Self::Arguments,
                "workingFolder" => Self::WorkingFolder,
                other => panic!("a staged launch field: {other}"),
            };
        }
        let (kind, value) = field.as_object().unwrap().iter().next().unwrap();
        match kind.as_str() {
            "argument" => Self::Argument(value.as_u64().unwrap() as usize),
            "phase" => Self::Phase(strings(value)),
            "variable" => Self::Variable(string(value)),
            "variableNames" => Self::VariableNames(strings(value)),
            other => panic!("a staged launch field: {other}"),
        }
    }

    fn value(&self, arguments: &[String]) -> String {
        match self {
            Self::Arguments => arguments.join(" "),
            Self::Argument(position) => position
                .checked_sub(1)
                .and_then(|index| arguments.get(index))
                .cloned()
                .unwrap_or_default(),
            Self::Phase(flags) => arguments
                .iter()
                .rev()
                .find(|argument| flags.contains(argument))
                .or(arguments.first())
                .cloned()
                .unwrap_or_default(),
            Self::Variable(name) => env::var_os(name)
                .map(|value| text(&value))
                .unwrap_or_default(),
            Self::VariableNames(prefixes) => {
                let mut names: Vec<_> = env::vars_os()
                    .map(|(name, _)| text(&name))
                    .filter(|name| prefixes.iter().any(|prefix| name.starts_with(prefix)))
                    .collect();
                names.sort();
                names.into_iter().map(|name| name + " ").collect()
            }
            Self::WorkingFolder => text(env::current_dir().unwrap().as_os_str()),
        }
    }
}

/// Apply the sidecar staged beside the running peer, if there is one: set its
/// variables, then take each rule that applies, ending the process at the
/// first one that exits. A peer calls this first in `main`, before it reads a
/// variable or starts a thread.
pub fn apply_sidecar() {
    let arguments: Vec<String> = env::args().skip(1).collect();
    match arguments
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        [SLEEP_ARGUMENT, seconds] => {
            thread::sleep(Duration::from_secs(seconds.parse().unwrap()));
            std::process::exit(0);
        }
        [DETACHED_CHILD_ARGUMENT, seconds, pid_file] => {
            fs::write(pid_file, std::process::id().to_string()).unwrap();
            thread::sleep(Duration::from_secs(seconds.parse().unwrap()));
            std::process::exit(0);
        }
        _ => {}
    }
    let Ok(executable) = env::current_exe() else {
        return;
    };
    let Ok(sidecar) = fs::read(sidecar_path(&executable)) else {
        return;
    };
    let launch =
        Launch::from_json(&serde_json::from_slice(&sidecar).expect("a staged provider's sidecar"));
    for (name, value) in launch.variables {
        let value = match value {
            Value::Text(value) => value,
            Value::FileContents(file) => fs::read_to_string(file)
                .unwrap_or_default()
                .trim_end_matches('\n')
                .to_owned(),
        };
        // SAFETY: the peer calls this first in `main`, before any other thread
        // exists to read the environment.
        unsafe { env::set_var(name, value) };
    }
    for rule in launch.rules.iter().filter(|rule| rule.applies(&arguments)) {
        for step in &rule.steps {
            step.apply(&arguments);
        }
        if let Some(code) = rule.exit {
            std::process::exit(code);
        }
    }
}

/// The sidecar beside a staged peer at `executable`.
pub fn sidecar_path(executable: &Path) -> PathBuf {
    executable.with_extension(SIDECAR_EXTENSION)
}

fn string(value: &Json) -> String {
    value.as_str().unwrap().into()
}

fn strings(value: &Json) -> Vec<String> {
    value.as_array().unwrap().iter().map(string).collect()
}

pub fn text(value: &OsStr) -> String {
    value
        .to_str()
        .expect("a staged provider's values are Unicode")
        .to_owned()
}
