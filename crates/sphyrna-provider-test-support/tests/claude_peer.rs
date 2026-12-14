//! Exercises the external scripted peer over real pipes. These tests establish
//! fixture behavior only; no Claude adapter or installed CLI is involved.

use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    process::{ExitStatus, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
    time::{sleep, timeout},
};

const WAIT: Duration = Duration::from_secs(5);
static NEXT_DIRECTORY: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    root: PathBuf,
    control: PathBuf,
    workspace: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let id = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("sphyrna-claude-peer-{}-{id}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let control = root.join("control");
        let workspace = root.join("workspace");
        fs::create_dir(&control).unwrap();
        fs::create_dir(&workspace).unwrap();
        Self {
            root,
            control,
            workspace,
        }
    }

    fn gate(&self, name: &str) {
        fs::write(self.control.join(name), "release").unwrap();
    }

    async fn wait_for(&self, name: &str) {
        let path = self.control.join(name);
        timeout(WAIT, async {
            while !path.exists() {
                sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("peer did not record {name}"));
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

struct Peer {
    child: Child,
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
}

impl Peer {
    fn spawn(fixture: &Fixture, scenario: &str, extra_args: &[&str]) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_sphyrna-scripted-claude"));
        command
            .args([
                "-p",
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--verbose",
                "--include-partial-messages",
                "--model",
                "scripted-model",
                "--permission-mode",
                "manual",
            ])
            .args(extra_args)
            .env("SPHYRNA_CLAUDE_SCENARIO", scenario)
            .env("SPHYRNA_CLAUDE_CONTROL_DIR", &fixture.control)
            .current_dir(&fixture.workspace)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        let mut child = command.spawn().unwrap();
        let input = child.stdin.take();
        let output = BufReader::new(child.stdout.take().unwrap());
        Self {
            child,
            input,
            output,
        }
    }

    async fn write(&mut self, value: Value) {
        self.raw_write(&format!("{value}\n")).await;
    }

    async fn raw_write(&mut self, value: &str) {
        timeout(
            WAIT,
            self.input.as_mut().unwrap().write_all(value.as_bytes()),
        )
        .await
        .expect("peer input timed out")
        .expect("peer input closed");
    }

    async fn raw_line(&mut self) -> Option<String> {
        let mut line = String::new();
        let count = timeout(WAIT, self.output.read_line(&mut line))
            .await
            .expect("peer output timed out")
            .expect("peer output failed");
        (count != 0).then_some(line)
    }

    async fn line(&mut self) -> Value {
        let line = self
            .raw_line()
            .await
            .expect("peer exited before expected frame");
        serde_json::from_str(&line).expect("peer returned invalid JSON")
    }

    async fn initialize(&mut self) {
        self.write(json!({"type":"control_request", "request_id":"host-init",
            "request":{"subtype":"initialize"}}))
            .await;
        let frame = self.line().await;
        assert_eq!(frame["type"], "control_response");
        assert_eq!(frame["response"]["request_id"], "host-init");
        assert_eq!(frame["response"]["subtype"], "success");
        assert_eq!(
            frame["response"]["response"]["models"][0]["value"],
            "scripted-model"
        );
    }

    async fn user(&mut self) {
        self.write(json!({"type":"user", "message":{"role":"user",
            "content":"work"}, "parent_tool_use_id":null}))
            .await;
    }

    async fn start(&mut self) -> Value {
        self.initialize().await;
        self.user().await;
        let init = self.line().await;
        assert_eq!(init["type"], "system");
        assert_eq!(init["subtype"], "init");
        init
    }

    async fn through_result(&mut self) -> Vec<Value> {
        let mut frames = Vec::new();
        loop {
            let frame = self.line().await;
            let terminal = frame["type"] == "result";
            frames.push(frame);
            if terminal {
                return frames;
            }
        }
    }

    async fn finish(mut self) -> ExitStatus {
        drop(self.input.take());
        timeout(WAIT, self.child.wait())
            .await
            .expect("peer did not exit")
            .expect("peer wait failed")
    }
}

fn response(id: &str, decision: Value) -> Value {
    json!({"type":"control_response", "response":{"subtype":"success",
        "request_id":id, "response":decision}})
}

async fn tool_request(peer: &mut Peer) -> Value {
    let tool = peer.line().await;
    assert_eq!(tool["type"], "assistant");
    let request = peer.line().await;
    assert_eq!(request["type"], "control_request");
    assert_eq!(request["request"]["subtype"], "can_use_tool");
    assert_eq!(
        request["request"]["tool_use_id"],
        tool["message"]["content"][0]["id"]
    );
    request
}

#[tokio::test]
async fn text_frames_supply_one_authoritative_message_for_the_streamed_text() {
    let fixture = Fixture::new();
    let mut peer = Peer::spawn(&fixture, "text", &[]);
    let init = peer.start().await;
    assert_eq!(init["model"], "scripted-model");
    assert_eq!(init["permissionMode"], "default");
    // Compared as canonical paths, as the adapter compares them: Windows
    // spells a canonical path with a `\\?\` prefix that a working folder lacks.
    assert_eq!(
        fs::canonicalize(init["cwd"].as_str().unwrap()).unwrap(),
        fs::canonicalize(&fixture.workspace).unwrap()
    );
    let frames = peer.through_result().await;
    let deltas: String = frames
        .iter()
        .filter(|frame| frame["type"] == "stream_event")
        .filter_map(|frame| frame["event"]["delta"]["text"].as_str())
        .collect();
    let complete: Vec<_> = frames
        .iter()
        .filter(|frame| frame["type"] == "assistant")
        .collect();
    assert_eq!(deltas, "Hello, world.");
    assert_eq!(complete.len(), 1);
    assert_eq!(complete[0]["message"]["content"][0]["text"], deltas);
    assert_eq!(complete[0]["session_id"], init["session_id"]);
    assert_eq!(
        frames
            .iter()
            .find(|frame| frame["event"]["type"] == "message_start")
            .unwrap()["event"]["message"]["id"],
        complete[0]["message"]["id"]
    );
    assert_eq!(frames.last().unwrap()["result"], deltas);
    assert_eq!(frames.last().unwrap()["subtype"], "success");
    assert!(frames.last().unwrap()["modelUsage"]["scripted-model"].is_object());
    assert!(peer.finish().await.success());
}

#[tokio::test]
async fn approval_respects_native_request_correlation_and_the_decision() {
    for allow in [false, true] {
        let fixture = Fixture::new();
        let mut peer = Peer::spawn(&fixture, "approval", &[]);
        assert_eq!(peer.start().await["tools"][0], "Write");
        let request = tool_request(&mut peer).await;
        let input = request["request"]["input"].clone();
        let id = request["request_id"].as_str().unwrap();
        // A different request id must not be able to authorize this tool.
        peer.write(response(
            "other-request",
            json!({"behavior":"allow", "updatedInput":input}),
        ))
        .await;
        let decision = if allow {
            json!({"behavior":"allow", "updatedInput":input})
        } else {
            json!({"behavior":"deny", "message":"No"})
        };
        peer.write(response(id, decision)).await;
        let frames = peer.through_result().await;
        assert_eq!(
            frames[0]["message"]["content"][0]["tool_use_id"],
            request["request"]["tool_use_id"]
        );
        let file = fixture.workspace.join("approved.txt");
        if allow {
            assert_eq!(fs::read_to_string(file).unwrap(), "approved\n");
        } else {
            assert!(!file.exists());
        }
        assert!(peer.finish().await.success());
    }
}

#[tokio::test]
async fn approval_never_overwrites_an_existing_workspace_file() {
    let fixture = Fixture::new();
    let file = fixture.workspace.join("approved.txt");
    fs::write(&file, "existing content").unwrap();
    let mut peer = Peer::spawn(&fixture, "approval", &[]);
    assert_eq!(peer.start().await["tools"][0], "Write");
    let request = tool_request(&mut peer).await;
    peer.write(response(
        request["request_id"].as_str().unwrap(),
        json!({"behavior":"allow", "updatedInput":request["request"]["input"]}),
    ))
    .await;
    assert!(!peer.finish().await.success());
    assert_eq!(fs::read_to_string(file).unwrap(), "existing content");
}

#[tokio::test]
async fn prompting_scenarios_reject_flags_that_disable_the_request() {
    let fixture = Fixture::new();
    for (scenario, args) in [
        ("approval", vec!["--permission-prompts", "none"]),
        ("approval", vec!["--tools", ""]),
        ("question", vec!["--permission-mode", "dontAsk"]),
    ] {
        let mut peer = Peer::spawn(&fixture, scenario, &args);
        peer.initialize().await;
        peer.user().await;
        assert!(!peer.finish().await.success());
        assert!(!fixture.workspace.join("approved.txt").exists());
    }
}

#[tokio::test]
async fn withdrawn_approval_ignores_an_answer_arriving_after_cancellation() {
    let fixture = Fixture::new();
    let mut peer = Peer::spawn(&fixture, "approval-cancel", &[]);
    assert_eq!(peer.start().await["tools"][0], "Write");
    let request = tool_request(&mut peer).await;
    fixture.gate("withdraw");
    let cancel = peer.line().await;
    assert_eq!(cancel["type"], "control_cancel_request");
    assert_eq!(cancel["request_id"], request["request_id"]);
    peer.write(response(
        request["request_id"].as_str().unwrap(),
        json!({"behavior":"allow", "updatedInput":request["request"]["input"]}),
    ))
    .await;
    fixture.wait_for("late-answer-received").await;
    fixture.gate("complete");
    assert_eq!(peer.line().await["result"], "Request withdrawn");
    assert!(!fixture.workspace.join("approved.txt").exists());
    assert!(peer.finish().await.success());
}

#[tokio::test]
async fn question_answers_keep_original_questions_and_multiple_choices() {
    let fixture = Fixture::new();
    let mut peer = Peer::spawn(&fixture, "question", &[]);
    assert_eq!(peer.start().await["tools"][0], "AskUserQuestion");
    let request = tool_request(&mut peer).await;
    assert_eq!(request["request"]["tool_name"], "AskUserQuestion");
    let answers = json!({"Choose a format":"Other text", "Which sections?":["Header","Findings"]});
    peer.write(response(
        request["request_id"].as_str().unwrap(),
        json!({"behavior":"allow", "updatedInput":{
            "questions":request["request"]["input"]["questions"], "answers":answers}}),
    ))
    .await;
    let frames = peer.through_result().await;
    let reported: Value = serde_json::from_str(
        frames[0]["message"]["content"][0]["content"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(reported, answers);
    assert!(peer.finish().await.success());
}

#[tokio::test]
async fn interrupt_receipt_precedes_terminal_and_deliberately_late_output() {
    let fixture = Fixture::new();
    let mut peer = Peer::spawn(&fixture, "interrupt", &[]);
    peer.start().await;
    assert_eq!(peer.line().await["event"]["type"], "message_start");
    assert_eq!(peer.line().await["event"]["type"], "content_block_start");
    assert_eq!(peer.line().await["event"]["delta"]["text"], "Hello, ");
    peer.write(json!({"type":"control_request", "request_id":"stop-1",
        "request":{"subtype":"interrupt"}}))
        .await;
    let receipt = peer.line().await;
    assert_eq!(receipt["response"]["request_id"], "stop-1");
    assert_eq!(receipt["response"]["subtype"], "success");
    fixture.gate("terminal");
    let terminal = peer.line().await;
    assert_eq!(terminal["type"], "result");
    assert_eq!(terminal["stop_reason"], "interrupted");
    let late = peer.line().await;
    assert_eq!(late["event"]["delta"]["text"], "late output");
    assert!(peer.finish().await.success());
}

#[tokio::test]
async fn resume_requires_the_saved_identity_and_never_falls_back_to_fresh() {
    let fixture = Fixture::new();
    let mut first = Peer::spawn(&fixture, "resume", &[]);
    let reference = first.start().await["session_id"]
        .as_str()
        .unwrap()
        .to_owned();
    first.through_result().await;
    assert!(first.finish().await.success());
    let mut resumed = Peer::spawn(&fixture, "resume", &["--resume", &reference]);
    assert_eq!(resumed.start().await["session_id"], reference);
    resumed.through_result().await;
    assert!(resumed.finish().await.success());

    let missing = "33333333-3333-4333-8333-333333333333";
    let mut absent = Peer::spawn(&fixture, "resume", &["--resume", missing]);
    absent.initialize().await;
    absent.user().await;
    let failure = absent.line().await;
    assert_eq!(failure["type"], "result");
    assert_eq!(failure["is_error"], true);
    assert!(!absent.finish().await.success());
    assert_eq!(
        fs::read_to_string(fixture.control.join("session")).unwrap(),
        reference
    );
}

#[tokio::test]
async fn missing_terminal_and_malformed_frames_remain_visible_to_the_client() {
    let fixture = Fixture::new();
    let mut missing = Peer::spawn(&fixture, "missing-terminal", &[]);
    missing.start().await;
    for _ in 0..3 {
        assert_eq!(missing.line().await["type"], "stream_event");
    }
    assert!(missing.raw_line().await.is_none());
    assert!(missing.finish().await.success());

    let mut broken = Peer::spawn(&fixture, "malformed-output", &[]);
    broken.start().await;
    assert!(serde_json::from_str::<Value>(&broken.raw_line().await.unwrap()).is_err());
    assert!(broken.finish().await.success());

    let mut invalid = Peer::spawn(&fixture, "text", &[]);
    invalid.initialize().await;
    invalid.raw_write("not-json\n").await;
    assert!(!invalid.finish().await.success());

    let mut incomplete = Peer::spawn(&fixture, "text", &[]);
    incomplete.initialize().await;
    incomplete.raw_write("{} ").await;
    assert!(!incomplete.finish().await.success());
}

#[tokio::test]
async fn startup_checks_report_selected_mode_catalog_and_auth() {
    let fixture = Fixture::new();
    let mut peer = Peer::spawn(
        &fixture,
        "text",
        &[
            "--permission-mode",
            "acceptEdits",
            "--model",
            "haiku",
            "--effort",
            "high",
            "--session-id",
            "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
        ],
    );
    peer.write(
        json!({"type":"control_request", "request_id":"init", "request":{"subtype":"initialize"}}),
    )
    .await;
    let reply = peer.line().await;
    assert_eq!(
        reply["response"]["response"]["current_permission_mode"],
        "acceptEdits"
    );
    assert_eq!(
        reply["response"]["response"]["models"][0]["resolvedModel"],
        "claude-haiku-5-5"
    );
    assert!(
        reply["response"]["response"]["models"][0]["supportedEffortLevels"]
            .as_array()
            .unwrap()
            .contains(&json!("high"))
    );
    peer.user().await;
    let init = peer.line().await;
    assert_eq!(init["session_id"], "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa");
    assert_eq!(init["model"], "claude-haiku-5-5");
    peer.through_result().await;
    assert!(peer.finish().await.success());
    for (scenario, expected) in [("text", true), ("bad-auth", false)] {
        let output = Command::new(env!("CARGO_BIN_EXE_sphyrna-scripted-claude"))
            .args(["auth", "status", "--json"])
            .env("SPHYRNA_CLAUDE_SCENARIO", scenario)
            .current_dir(&fixture.workspace)
            .output()
            .await
            .unwrap();
        assert_eq!(output.status.success(), expected);
        assert_eq!(
            serde_json::from_slice::<Value>(&output.stdout).unwrap()["loggedIn"],
            expected
        );
    }
}

#[tokio::test]
async fn startup_failure_fixtures_do_not_consume_a_user_message() {
    for scenario in ["initialize-error", "catalog-failure", "mode-mismatch"] {
        let fixture = Fixture::new();
        let mut peer = Peer::spawn(&fixture, scenario, &[]);
        peer.write(json!({"type":"control_request", "request_id":"init", "request":{"subtype":"initialize"}})).await;
        let reply = peer.line().await;
        if scenario == "mode-mismatch" {
            assert_eq!(
                reply["response"]["response"]["current_permission_mode"],
                "plan"
            );
        } else {
            assert_eq!(reply["response"]["subtype"], "error");
        }
        assert!(!fixture.control.join("user-received").exists());
        assert!(peer.finish().await.success());
    }
}

#[tokio::test]
async fn mismatches_and_fragmented_or_oversized_frames_are_observable() {
    for scenario in ["cwd-mismatch", "model-mismatch", "session-mismatch"] {
        let fixture = Fixture::new();
        let mut peer = Peer::spawn(&fixture, scenario, &[]);
        let init = peer.start().await;
        match scenario {
            "cwd-mismatch" => assert_ne!(init["cwd"], fixture.workspace.to_string_lossy().as_ref()),
            "model-mismatch" => assert_eq!(init["model"], "unexpected-model"),
            _ => assert_ne!(init["session_id"], "11111111-1111-4111-8111-111111111111"),
        }
        assert!(fixture.control.join("user-received").exists());
        assert!(peer.finish().await.success());
    }
    let fixture = Fixture::new();
    let mut peer = Peer::spawn(&fixture, "fragmented-output", &[]);
    peer.start().await;
    assert_eq!(peer.line().await["status"], "requesting");
    assert_eq!(
        peer.through_result().await.last().unwrap()["result"],
        "Hello, world."
    );
    assert!(peer.finish().await.success());
    let mut peer = Peer::spawn(&fixture, "oversized-output", &[]);
    peer.start().await;
    assert_eq!(
        peer.line().await["data"].as_str().unwrap().len(),
        8 * 1024 * 1024 + 1
    );
    assert!(peer.finish().await.success());
}

#[tokio::test]
async fn tool_error_and_interrupt_without_terminal_are_controllable() {
    let fixture = Fixture::new();
    let mut peer = Peer::spawn(&fixture, "tool-error", &[]);
    peer.start().await;
    let tool = peer.line().await;
    assert_eq!(tool["message"]["content"][0]["type"], "tool_use");
    let frames = peer.through_result().await;
    assert_eq!(frames[0]["type"], "user");
    assert_eq!(
        frames[0]["message"]["content"][0]["tool_use_id"],
        tool["message"]["content"][0]["id"]
    );
    assert_eq!(frames[0]["message"]["content"][0]["is_error"], true);
    assert!(!fixture.workspace.join("approved.txt").exists());
    assert!(peer.finish().await.success());
    let mut peer = Peer::spawn(&fixture, "interrupt-no-terminal", &[]);
    peer.start().await;
    for _ in 0..3 {
        peer.line().await;
    }
    peer.write(
        json!({"type":"control_request", "request_id":"stop", "request":{"subtype":"interrupt"}}),
    )
    .await;
    assert_eq!(peer.line().await["response"]["request_id"], "stop");
    fixture.gate("terminal");
    assert!(
        timeout(Duration::from_millis(100), peer.raw_line())
            .await
            .is_err()
    );
    assert!(peer.finish().await.success());
}

// The peer's descendant is `/bin/sleep` and liveness is read with `/bin/kill -0`;
// a Windows twin needs a Rust child and a liveness helper without `kill`.
#[cfg(unix)]
#[tokio::test]
async fn descendant_is_recorded_and_reaped_on_normal_peer_exit() {
    let fixture = Fixture::new();
    let mut peer = Peer::spawn(&fixture, "descendant", &[]);
    peer.start().await;
    fixture.wait_for("descendant-pid").await;
    let pid = fs::read_to_string(fixture.control.join("descendant-pid")).unwrap();
    assert!(
        Command::new("/bin/kill")
            .args(["-0", &pid])
            .stderr(Stdio::null())
            .status()
            .await
            .unwrap()
            .success()
    );
    assert!(peer.finish().await.success());
    assert!(
        !Command::new("/bin/kill")
            .args(["-0", &pid])
            .stderr(Stdio::null())
            .status()
            .await
            .unwrap()
            .success()
    );
}
