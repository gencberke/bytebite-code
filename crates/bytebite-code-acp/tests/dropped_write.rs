//! A write dropped part way still reaches the agent whole, before the next
//! frame. OpenCode's wait between Turns is dropped whenever the engine takes
//! an event, also while it writes a refusal; a torn line would corrupt the
//! next Turn's first frame (GEN-302, fifth outside review). The agent here is
//! a shell that reads nothing for a moment, so a large frame fills the pipe,
//! and then copies everything it receives to a file.
// Owned provider processes are macOS-only until W2, and the agent here is a
// `/bin/sh` script; a Windows twin needs a native scripted agent.
#![cfg(target_os = "macos")]
use bytebite_code_acp::Connection;
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};

/// An agent that reads nothing for 0.6 s, then copies its input to a file.
async fn slow_reader() -> (Connection, PathBuf) {
    // Concurrent readers can start on the same clock tick. Never let
    // their shell redirects truncate or overwrite each other's frames.
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let received = std::env::temp_dir().join(format!(
        "bytebite-code-acp-dropped-write-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let script = format!("sleep 0.6; cat > '{}'", received.display());
    let connection = Connection::spawn(
        "Agent",
        Path::new("/bin/sh"),
        &std::env::temp_dir(),
        &["-c", &script],
        None,
        None,
    )
    .await
    .expect("launch");
    (connection, received)
}

/// Every frame the agent received, once it has ended.
async fn received_frames(mut connection: Connection, received: &Path) -> Vec<Value> {
    connection.close();
    // After closing stdin, wait for cat to finish copying the last pipe buffer.
    tokio::time::timeout(Duration::from_secs(5), connection.drain())
        .await
        .expect("reader did not finish");
    connection.cleanup().await.expect("cleanup");
    let text = std::fs::read_to_string(received).unwrap_or_default();
    let _ = std::fs::remove_file(received);
    text.lines()
        .map(|line| {
            serde_json::from_str(line).unwrap_or_else(|_| {
                panic!(
                    "a torn frame: {}",
                    line.chars().take(120).collect::<String>()
                )
            })
        })
        .collect()
}

#[tokio::test]
async fn a_write_dropped_part_way_reaches_the_agent_whole_before_the_next() {
    let (mut connection, received) = slow_reader().await;
    let pad = "x".repeat(4 << 20);
    let dropped = tokio::time::timeout(
        Duration::from_millis(100),
        connection.notify("first", json!({"pad": pad})),
    )
    .await;
    assert!(dropped.is_err(), "the agent took the frame before it read");
    connection
        .notify("second", json!({}))
        .await
        .expect("the next frame is written");
    let frames = received_frames(connection, &received).await;
    let methods: Vec<&str> = frames
        .iter()
        .map(|frame| frame["method"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(methods, ["first", "second"]);
    assert_eq!(
        frames[0]["params"]["pad"].as_str().map(str::len),
        Some(pad.len())
    );
}

/// A request dropped part way still reaches the agent, so its id is spent:
/// the next request must not reuse it, or the agent's reply to the dropped
/// one would answer it (GEN-302, sixth outside review).
#[tokio::test]
async fn a_request_dropped_part_way_keeps_its_id_from_the_next() {
    let (mut connection, received) = slow_reader().await;
    let pad = "x".repeat(4 << 20);
    let dropped = tokio::time::timeout(
        Duration::from_millis(100),
        connection.request("first", json!({"pad": pad})),
    )
    .await;
    assert!(dropped.is_err(), "the agent took the frame before it read");
    let next = connection
        .request("second", json!({}))
        .await
        .expect("the next request is written");
    let frames = received_frames(connection, &received).await;
    let ids: Vec<(&str, u64)> = frames
        .iter()
        .map(|frame| {
            (
                frame["method"].as_str().unwrap_or_default(),
                frame["id"].as_u64().unwrap_or_default(),
            )
        })
        .collect();
    assert_eq!(ids.len(), 2, "{ids:?}");
    assert_ne!(ids[0].1, ids[1].1, "two requests share an id: {ids:?}");
    assert_eq!(ids[1], ("second", next));
}

/// An agent's request between prompts is refused by the idle wait, which the
/// engine drops whenever it takes an event. What a dropped write left
/// unwritten goes out in the next idle wait, so the agent is never left
/// waiting on half a line (GEN-302, sixth outside review). The agent here
/// reads one line and ends.
#[tokio::test]
async fn an_idle_wait_sends_what_a_dropped_write_left() {
    let mut connection = Connection::spawn(
        "Agent",
        Path::new("/bin/sh"),
        &std::env::temp_dir(),
        &["-c", "sleep 0.6; head -n 1 > /dev/null"],
        None,
        None,
    )
    .await
    .expect("launch");
    let pad = "x".repeat(4 << 20);
    let dropped = tokio::time::timeout(
        Duration::from_millis(100),
        connection.notify("first", json!({"pad": pad})),
    )
    .await;
    assert!(dropped.is_err(), "the agent took the frame before it read");
    let ended = tokio::time::timeout(Duration::from_secs(5), connection.wait_for_exit()).await;
    connection.cleanup().await.expect("cleanup");
    assert_eq!(
        ended.as_deref(),
        Ok("Agent runtime exited"),
        "the agent never received the whole line"
    );
}

/// An agent that takes no input for a second has failed, and its last
/// stderr line is the Turn's detail, as for a broken pipe (GEN-302, sixth
/// outside review).
#[tokio::test]
async fn a_write_the_agent_never_takes_keeps_its_last_words() {
    let mut connection = Connection::spawn(
        "Agent",
        Path::new("/bin/sh"),
        &std::env::temp_dir(),
        &["-c", "echo 'agent is stuck' >&2; exec sleep 30"],
        None,
        None,
    )
    .await
    .expect("launch");
    let pad = "x".repeat(4 << 20);
    let error = connection
        .notify("first", json!({"pad": pad}))
        .await
        .expect_err("the agent read nothing");
    assert_eq!(error, "Agent pipe write timed out");
    let detail = connection.failure_detail().await;
    connection.cleanup().await.expect("cleanup");
    assert_eq!(detail.as_deref(), Some("agent is stuck"));
}
