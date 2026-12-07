//! A write dropped part way still reaches the agent whole, before the next
//! frame. OpenCode's wait between Turns is dropped whenever the engine takes
//! an event, also while it writes a refusal; a torn line would corrupt the
//! next Turn's first frame (GEN-302, fifth outside review). The agent here is
//! a shell that reads nothing for a moment, so a large frame fills the pipe,
//! and then copies everything it receives to a file.
use serde_json::{Value, json};
use sphyrna_acp::Connection;
use std::{path::Path, time::Duration};

#[tokio::test]
async fn a_write_dropped_part_way_reaches_the_agent_whole_before_the_next() {
    let received = std::env::temp_dir().join(format!(
        "sphyrna-acp-dropped-write-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let script = format!("sleep 0.6; cat > '{}'", received.display());
    let mut connection = Connection::spawn(
        "Agent",
        Path::new("/bin/sh"),
        &std::env::temp_dir(),
        &["-c", &script],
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
    connection
        .notify("second", json!({}))
        .await
        .expect("the next frame is written");
    connection.close();
    let ended = connection.wait_for_exit().await;
    connection.cleanup().await.expect("cleanup");
    let text = std::fs::read_to_string(&received).unwrap_or_default();
    let _ = std::fs::remove_file(&received);
    let frames: Vec<Value> = text
        .lines()
        .map(|line| {
            serde_json::from_str(line).unwrap_or_else(|_| {
                panic!(
                    "a torn frame: {}",
                    line.chars().take(120).collect::<String>()
                )
            })
        })
        .collect();
    let methods: Vec<&str> = frames
        .iter()
        .map(|frame| frame["method"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(methods, ["first", "second"], "{ended}");
    assert_eq!(
        frames[0]["params"]["pad"].as_str().map(str::len),
        Some(pad.len())
    );
}
