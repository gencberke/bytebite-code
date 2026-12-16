//! Measurement builds only (GEN-62): the Turn's Codex app-server process start,
//! appended to the engine's event file `$BYTEBITE_CODE_MEASURE_DIR/events.jsonl` in
//! the same line format. The adapter stays free of engine dependencies, so it
//! writes the line itself. Each line is one append write, which keeps it whole
//! beside the engine's writer.

use std::{
    io::Write,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

pub(crate) fn provider_spawned(pid: u32, workspace: &Path) {
    let Some(directory) =
        std::env::var_os("BYTEBITE_CODE_MEASURE_DIR").filter(|value| !value.is_empty())
    else {
        return;
    };
    let at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs_f64() * 1000.0)
        .unwrap_or_default();
    let line = serde_json::json!({
        "at": at,
        "event": "send.provider.spawned",
        "detail": { "pid": pid, "workspace": workspace },
    });
    let Ok(mut bytes) = serde_json::to_vec(&line) else {
        return;
    };
    bytes.push(b'\n');
    let directory = Path::new(&directory);
    let _ = std::fs::create_dir_all(directory);
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(directory.join("events.jsonl"))
    {
        let _ = file.write_all(&bytes);
    }
}
