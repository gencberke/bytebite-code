//! A scripted peer staged where an adapter expects a provider executable.
//!
//! A test describes what the provider sees and does at each launch: the
//! variables it is given, the lines it appends to a record and the arguments
//! it answers on its own. [`StagedProvider::stage`] writes that down and
//! returns the path the test hands to the adapter.
//!
//! On Unix that path is a shell script that does those things and `exec`s the
//! peer. Windows starts only `.exe` files, so there it is the peer itself under
//! the provider's name, with a sidecar beside it that the peer applies at the
//! start of `main` ([`apply_sidecar`]). No shell, batch file or wrapper process
//! is involved, so the provider's process tree is the one `exec` leaves.

use serde::{Deserialize, Serialize};
use std::{
    env,
    ffi::OsStr,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

/// What the sidecar beside a staged peer is named after the peer's own name.
const SIDECAR_EXTENSION: &str = "staged.json";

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

/// A scripted peer and what it sees and does at each launch.
#[derive(Clone, Debug)]
pub struct StagedProvider {
    peer: PathBuf,
    launch: Launch,
}

/// What the sidecar holds, applied in this order: the variables are set, the
/// records appended, and the first answer whose arguments match ends the launch.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Launch {
    variables: Vec<(String, Value)>,
    records: Vec<Record>,
    answers: Vec<Answer>,
}

/// A variable's value. A shell `export` sets it whatever the provider
/// inherited, so a staged value always replaces an inherited one.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Value {
    Text(String),
    /// The file's text at launch, without its trailing newlines, as `$(cat)`
    /// gives it; empty when the file is missing.
    FileContents(String),
}

/// One line appended to `path` at each launch: the fields, separated.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Record {
    path: String,
    separator: char,
    fields: Vec<LaunchField>,
}

/// Arguments that make the provider print `output`, if any, and exit 0
/// without starting the peer.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Answer {
    arguments: Vec<String>,
    output: Option<String>,
}

/// A field of a launch record.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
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
        mut self,
        path: impl AsRef<OsStr>,
        separator: char,
        fields: impl IntoIterator<Item = LaunchField>,
    ) -> Self {
        assert!(
            !matches!(separator, '%' | '\\' | '\''),
            "a separator the shell's printf would read as syntax"
        );
        self.launch.records.push(Record {
            path: text(path.as_ref()),
            separator,
            fields: fields.into_iter().collect(),
        });
        self
    }

    /// Answer a launch whose arguments begin with `arguments` with `output`,
    /// if any, and exit 0 without starting the peer.
    pub fn answer(mut self, arguments: &[&str], output: Option<&str>) -> Self {
        self.launch.answers.push(Answer {
            arguments: arguments
                .iter()
                .map(|argument| (*argument).into())
                .collect(),
            output: output.map(Into::into),
        });
        self
    }

    /// Stage the provider in `folder` as `name` and return the path to hand
    /// to the adapter. Staging again in the same place replaces the provider.
    #[cfg(unix)]
    pub fn stage(&self, folder: &Path, name: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let executable = folder.join(name);
        fs::write(&executable, self.script()).unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
        executable
    }

    /// Stage the provider in `folder` as `name` and return the path to hand
    /// to the adapter. Staging again in the same place replaces the provider.
    #[cfg(windows)]
    pub fn stage(&self, folder: &Path, name: &str) -> PathBuf {
        let executable = folder.join(format!("{name}.exe"));
        if executable.exists() {
            fs::remove_file(&executable).unwrap();
        }
        // A link costs nothing; a copy serves a folder on another volume.
        if fs::hard_link(&self.peer, &executable).is_err() {
            fs::copy(&self.peer, &executable).unwrap();
        }
        fs::write(
            executable.with_extension(SIDECAR_EXTENSION),
            serde_json::to_vec(&self.launch).unwrap(),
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
        for record in &self.launch.records {
            let mut values = Vec::new();
            for field in &record.fields {
                values.push(match field {
                    LaunchField::Arguments => "\"$*\"".to_owned(),
                    LaunchField::Argument(position) => {
                        assert!((1..=9).contains(position), "a shell positional parameter");
                        format!("\"${position}\"")
                    }
                    LaunchField::Phase(flags) => {
                        script += &format!(
                            "phase=\"$1\"\nfor arg do\n  case \"$arg\" in {}) phase=\"$arg\";; esac\ndone\n",
                            flags.join("|")
                        );
                        "\"$phase\"".to_owned()
                    }
                    LaunchField::Variable(name) => format!("\"${{{name}-}}\""),
                    LaunchField::VariableNames(prefixes) => {
                        script += &format!(
                            "names=$(env | grep -E '^({})' | cut -d= -f1 | sort | tr '\\n' ' ')\n",
                            prefixes.join("|")
                        );
                        "\"$names\"".to_owned()
                    }
                });
            }
            let separator = match record.separator {
                '\t' => "\\t".to_owned(),
                '\n' => "\\n".to_owned(),
                other => other.to_string(),
            };
            let format = vec!["%s"; values.len()].join(&separator);
            script += &format!(
                "printf '{format}\\n' {} >> {}\n",
                values.join(" "),
                quote(&record.path)
            );
        }
        for answer in &self.launch.answers {
            let test = answer
                .arguments
                .iter()
                .enumerate()
                .map(|(index, argument)| {
                    format!("[ \"${{{}-}}\" = {} ]", index + 1, quote(argument))
                })
                .collect::<Vec<_>>()
                .join(" && ");
            let output = answer
                .output
                .as_ref()
                .map_or_else(String::new, |output| format!("echo {}; ", quote(output)));
            script += &format!("if {test}; then {output}exit 0; fi\n");
        }
        script += &format!("exec {} \"$@\"\n", quote(&text(self.peer.as_os_str())));
        script
    }
}

/// Apply the sidecar staged beside the running peer, if there is one: set its
/// variables, append its records and, when an answer matches the arguments,
/// print it and exit. A peer calls this first in `main`, before it reads a
/// variable or starts a thread.
pub fn apply_sidecar() {
    let Ok(executable) = env::current_exe() else {
        return;
    };
    let Ok(sidecar) = fs::read(executable.with_extension(SIDECAR_EXTENSION)) else {
        return;
    };
    let launch: Launch = serde_json::from_slice(&sidecar).expect("a staged provider's sidecar");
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
    let arguments: Vec<String> = env::args().skip(1).collect();
    for record in launch.records {
        let line = record
            .fields
            .iter()
            .map(|field| field.value(&arguments))
            .collect::<Vec<_>>()
            .join(&record.separator.to_string());
        // One write per line, as `>>` appends it.
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(&record.path)
            .and_then(|mut file| file.write_all(format!("{line}\n").as_bytes()))
            .unwrap_or_else(|error| panic!("{}: {error}", record.path));
    }
    if let Some(answer) = launch
        .answers
        .iter()
        .find(|answer| arguments.starts_with(&answer.arguments))
    {
        if let Some(output) = &answer.output {
            println!("{output}");
        }
        std::process::exit(0);
    }
}

impl LaunchField {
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
        }
    }
}

/// The shell's single-quoted spelling of `value`.
#[cfg_attr(not(unix), allow(dead_code))]
fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn text(value: &OsStr) -> String {
    value
        .to_str()
        .expect("a staged provider's values are Unicode")
        .to_owned()
}
