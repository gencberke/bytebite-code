//! Whether a process a test spawned or observed can still run code.

use std::process::Command;

/// The `ps` state of `pid`, empty once the process table no longer lists it.
/// Failing liveness asserts print it so a report shows how the process stood.
pub fn process_state(pid: u32) -> String {
    let output = Command::new("/bin/ps")
        .args(["-p", &pid.to_string(), "-o", "stat="])
        .output()
        .expect("run /bin/ps");
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

/// Whether `pid` can still run code. Owned-work cleanup returns once no owned
/// process is a live member of the job's coalition. A process it killed can
/// then still be in the kernel's exit path, which `ps` marks with the `E` flag
/// (for example `?E` while a large address space is torn down) before it turns
/// into a zombie (`Z`). Neither an exiting process nor a zombie runs code
/// again, so both count as gone (GEN-177). `kill(pid, 0)` is no substitute: it
/// also succeeds for both.
pub fn process_alive(pid: u32) -> bool {
    let state = process_state(pid);
    !state.is_empty() && !state.starts_with('Z') && !state.contains('E')
}
