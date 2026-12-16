//! Acceptance-only transparent wire recorder for a line-delimited JSON
//! provider, the native twin of `tests/native/claude-proxy.py` and
//! `tests/native/antigravity-proxy.py` for platforms that start only native
//! executables. The provider behind it stays real.
//!
//! The name the recorder is copied to picks the provider it stands in front
//! of: `antigravity-proxy` records Antigravity, any other name Claude.
//! `BYTEBITE_CODE_<PROVIDER>_TARGET` names the provider, started with this
//! process's arguments; recorded messages are appended to
//! `BYTEBITE_CODE_<PROVIDER>_TRACE` as `{"direction", "message"}`, with account
//! details replaced in the trace only. Every byte is forwarded as it came, the
//! end of input is passed on, and the provider's exit code is this process's.
//!
//! Claude: each JSON line with a `type` is recorded. Antigravity: only the
//! `acp` protocol server is recorded, each JSON object line with every `_meta`
//! block redacted; its other commands run untouched.

use serde_json::{Value, json};
use std::{
    env,
    fs::OpenOptions,
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Command, Stdio, exit},
    sync::{Arc, Mutex},
    thread,
};

/// The provider the recorder stands in front of.
#[derive(Clone, Copy)]
enum Provider {
    Claude,
    Antigravity,
}

impl Provider {
    fn from_own_name() -> Self {
        let own = env::current_exe().ok();
        let stem = own
            .as_deref()
            .and_then(Path::file_stem)
            .and_then(|stem| stem.to_str())
            .unwrap_or_default();
        if stem.starts_with("antigravity") {
            Self::Antigravity
        } else {
            Self::Claude
        }
    }

    fn variable(self, suffix: &str) -> String {
        let name = match self {
            Self::Claude => "CLAUDE",
            Self::Antigravity => "ANTIGRAVITY",
        };
        format!("BYTEBITE_CODE_{name}_{suffix}")
    }

    /// The trace entry for one line, or none when the line is not recorded.
    fn recorded(self, line: &[u8]) -> Option<Value> {
        let mut message = serde_json::from_slice::<Value>(line).ok()?;
        match self {
            Self::Claude => {
                message.get("type")?;
                // The passive probe's account details stay out of the trace.
                if let Some(result) = message
                    .get_mut("response")
                    .and_then(|response| response.get_mut("response"))
                    .filter(|result| result.get("account").is_some())
                {
                    result["account"] = json!({ "redacted": true });
                }
                Some(message)
            }
            Self::Antigravity => {
                if !message.is_object() {
                    return None;
                }
                // The agent's `_meta` blocks describe the signed-in account.
                without_meta(&mut message);
                Some(message)
            }
        }
    }
}

fn without_meta(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            for (key, field) in fields.iter_mut() {
                if key == "_meta" {
                    *field = json!({ "redacted": true });
                } else {
                    without_meta(field);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(without_meta),
        _ => {}
    }
}

#[derive(Clone)]
struct Trace(Arc<Mutex<String>>);

impl Trace {
    fn record(&self, direction: &str, message: Value) {
        let path = self.0.lock().unwrap();
        let line = format!(
            "{}\n",
            json!({ "direction": direction, "message": message })
        );
        // One write per line, so the two directions never tear each other.
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&*path) {
            let _ = file.write_all(line.as_bytes());
        }
    }
}

/// Forward `source` to `destination` line by line, recording each JSON
/// message. A failed write ends the copy, as a closed pipe does.
fn copy(
    source: impl Read,
    mut destination: impl Write,
    direction: &str,
    provider: Provider,
    trace: &Trace,
) {
    let mut source = BufReader::new(source);
    let mut line = Vec::new();
    loop {
        line.clear();
        match source.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        if let Some(message) = provider.recorded(&line) {
            trace.record(direction, message);
        }
        if destination.write_all(&line).is_err() || destination.flush().is_err() {
            return;
        }
    }
}

fn exit_with(status: std::io::Result<std::process::ExitStatus>) -> ! {
    exit(status.ok().and_then(|status| status.code()).unwrap_or(1))
}

fn main() {
    let provider = Provider::from_own_name();
    let target_variable = provider.variable("TARGET");
    let target = env::var_os(&target_variable).unwrap_or_else(|| panic!("{target_variable}"));
    let arguments: Vec<String> = env::args().skip(1).collect();
    // Antigravity's `--version` and `models` run untouched.
    if matches!(provider, Provider::Antigravity)
        && arguments.first().map(String::as_str) != Some("acp")
    {
        exit_with(Command::new(target).args(&arguments).status());
    }
    let trace_variable = provider.variable("TRACE");
    let trace = Trace(Arc::new(Mutex::new(
        env::var(&trace_variable).unwrap_or_else(|_| panic!("{trace_variable}")),
    )));
    let mut child = Command::new(target)
        .args(&arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("start the provider");
    trace.record(
        "spawn",
        json!({ "pid": child.id(), "wrapperPid": std::process::id(), "args": arguments }),
    );
    let input = child.stdin.take().unwrap();
    let output = child.stdout.take().unwrap();
    let outward = trace.clone();
    // Dropping `input` when this copy ends passes the end of input on.
    thread::spawn(move || copy(std::io::stdin().lock(), input, "out", provider, &outward));
    copy(output, std::io::stdout().lock(), "in", provider, &trace);
    exit_with(child.wait());
}
