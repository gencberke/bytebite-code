//! Acceptance-only transparent wire recorder for a line-delimited JSON
//! provider, the native twin of `tests/native/claude-proxy.py` for platforms
//! that start only native executables. The provider behind it stays real.
//!
//! `BYTEBITE_CODE_CLAUDE_TARGET` names the provider, started with this process's
//! arguments. Each JSON line with a `type`, in either direction, is appended
//! to `BYTEBITE_CODE_CLAUDE_TRACE` as `{"direction", "message"}`; account details in
//! a response are replaced in the trace only. Every byte is forwarded as it
//! came, the end of input is passed on, and the provider's exit code is this
//! process's.

use serde_json::{Value, json};
use std::{
    env,
    fs::OpenOptions,
    io::{BufRead, BufReader, Read, Write},
    process::{Command, Stdio, exit},
    sync::{Arc, Mutex},
    thread,
};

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
fn copy(source: impl Read, mut destination: impl Write, direction: &str, trace: &Trace) {
    let mut source = BufReader::new(source);
    let mut line = Vec::new();
    loop {
        line.clear();
        match source.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        if let Ok(mut message) = serde_json::from_slice::<Value>(&line)
            && message.get("type").is_some()
        {
            // The passive probe's account details stay out of the trace.
            if let Some(result) = message
                .get_mut("response")
                .and_then(|response| response.get_mut("response"))
                .filter(|result| result.get("account").is_some())
            {
                result["account"] = json!({ "redacted": true });
            }
            trace.record(direction, message);
        }
        if destination.write_all(&line).is_err() || destination.flush().is_err() {
            return;
        }
    }
}

fn main() {
    let target = env::var_os("BYTEBITE_CODE_CLAUDE_TARGET").expect("BYTEBITE_CODE_CLAUDE_TARGET");
    let trace = Trace(Arc::new(Mutex::new(
        env::var("BYTEBITE_CODE_CLAUDE_TRACE").expect("BYTEBITE_CODE_CLAUDE_TRACE"),
    )));
    let arguments: Vec<String> = env::args().skip(1).collect();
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
    thread::spawn(move || copy(std::io::stdin().lock(), input, "out", &outward));
    copy(output, std::io::stdout().lock(), "in", &trace);
    exit(
        child
            .wait()
            .ok()
            .and_then(|status| status.code())
            .unwrap_or(1),
    );
}
