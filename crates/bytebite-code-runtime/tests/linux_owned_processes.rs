//! Ownership, origin and cleanup exercised without a live provider.
#![cfg(target_os = "linux")]

use bytebite_code_provider::RuntimeRegistry;
use bytebite_code_runtime::{
    Job, holds_connection,
    process_usage::{read_owned, recorded_coalition},
    running_process,
};
use std::{
    path::Path,
    process::Stdio,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    time::timeout,
};

const LIMIT: Duration = Duration::from_secs(5);
fn fixture() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_bytebite-code-owned-process-fixture"))
}

#[derive(Default)]
struct Registry {
    token: Mutex<Option<String>>,
    refuse: bool,
}
impl RuntimeRegistry for Registry {
    fn store(&self, _: &str, token: &str) -> Result<(), String> {
        *self.token.lock().unwrap() = Some(token.to_string());
        Ok(())
    }
    fn remove(&self, _: &str) -> Result<(), String> {
        self.token.lock().unwrap().take();
        Ok(())
    }
    fn authorize_start(&self, start: &mut dyn FnMut() -> Result<(), String>) -> Result<(), String> {
        assert!(self.token.lock().unwrap().is_some());
        if self.refuse {
            Err("stopped".into())
        } else {
            start()
        }
    }
}

#[tokio::test]
async fn refused_installer_never_executes() {
    let directory = tempfile::tempdir().unwrap();
    let registry = Arc::new(Registry {
        refuse: true,
        ..Registry::default()
    });
    let result = Job::spawn_installer(
        fixture(),
        directory.path(),
        &["echo", "marker"],
        registry.clone(),
        None,
        &[],
    )
    .await;
    assert_eq!(result.err().as_deref(), Some("stopped"));
    assert!(!directory.path().join("marker").exists());
    assert!(registry.token.lock().unwrap().is_none());
}

#[tokio::test]
async fn stop_reaps_a_new_session_after_its_parent_has_exited() {
    let registry = Arc::new(Registry::default());
    let (mut job, _input, stdout) = Job::spawn(
        Path::new("/bin/sh"),
        Path::new("/"),
        &[
            "-c",
            r#"/usr/bin/setsid /bin/sh -c 'echo $$; exec sleep 60' &"#,
        ],
        Some(registry.clone()),
        None,
    )
    .await
    .unwrap();
    let pid: u32 = timeout(LIMIT, BufReader::new(stdout).lines().next_line())
        .await
        .unwrap()
        .unwrap()
        .unwrap()
        .parse()
        .unwrap();
    timeout(LIMIT, async {
        while !job.root_exited() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert!(job.members().unwrap().iter().any(|p| p.pid == pid));
    let token = registry.token.lock().unwrap().clone().unwrap();
    let coalition = recorded_coalition(&token).unwrap();
    let pass = read_owned(&[coalition].into(), Some(std::process::id())).unwrap();
    assert!(
        pass.readings
            .iter()
            .any(|r| r.pid == pid && r.coalition == coalition)
    );
    assert!(
        pass.readings
            .iter()
            .any(|r| r.pid == std::process::id() && r.footprint > 0)
    );
    job.cleanup_async().await.unwrap();
    assert!(running_process(pid).is_none());
    Job::reap(&token).unwrap();
    assert!(registry.token.lock().unwrap().is_none());
}

#[tokio::test]
async fn endpoint_accepts_a_wrapper_child_and_rejects_a_foreign_client_and_stale_root() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let server = listener.local_addr().unwrap();
    let registry = Arc::new(Registry::default());
    let (mut job, _input, _output) = Job::spawn(
        fixture(),
        Path::new("/"),
        &["relay", &server.port().to_string()],
        Some(registry.clone()),
        None,
    )
    .await
    .unwrap();
    let (_accepted, client) = timeout(LIMIT, listener.accept()).await.unwrap().unwrap();
    let mut root = job.root.root_process();
    assert!(holds_connection(root, client, server));
    let foreign = tokio::net::TcpStream::connect(server).await.unwrap();
    assert!(!holds_connection(
        root,
        foreign.local_addr().unwrap(),
        server
    ));
    root.unique_id ^= 1;
    assert!(!holds_connection(root, client, server));
    let token = registry.token.lock().unwrap().clone().unwrap();
    Job::reap(&token).unwrap();
    assert!(job.root_exited());
    job.cleanup().unwrap();
}

#[tokio::test]
async fn killing_the_host_cleans_the_tree_even_without_startup_recovery() {
    let mut host = tokio::process::Command::new(fixture())
        .arg("own")
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(host.stdout.take().unwrap()).lines();
    let (root, grandchild) = timeout(LIMIT, async {
        assert!(
            lines
                .next_line()
                .await
                .unwrap()
                .unwrap()
                .starts_with("record ")
        );
        let root = lines.next_line().await.unwrap().unwrap();
        let grandchild = lines.next_line().await.unwrap().unwrap();
        let pid = |line: &str| {
            line.split_whitespace()
                .nth(1)
                .unwrap()
                .parse::<u32>()
                .unwrap()
        };
        (pid(&root), pid(&grandchild))
    })
    .await
    .unwrap();
    assert!(running_process(root).is_some() && running_process(grandchild).is_some());
    host.kill().await.unwrap();
    timeout(LIMIT, async {
        while running_process(root).is_some() || running_process(grandchild).is_some() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn dropping_a_busy_job_allows_termination_before_the_kill_sweep() {
    use bytebite_code_runtime::{ExitGrace, ProcessPolicy};
    let work = tempfile::tempdir().unwrap();
    let (job, _input, output) = Job::spawn_with_policy(
        Path::new("/bin/sh"),
        work.path(),
        &[
            "-c",
            r#"trap 'echo ended > marker; exit' TERM; echo ready; read answer"#,
        ],
        None,
        None,
        ProcessPolicy {
            exit_grace: Some(ExitGrace {
                after_input_closed: Duration::ZERO,
                after_terminate: Duration::from_secs(1),
            }),
            ..ProcessPolicy::default()
        },
    )
    .await
    .unwrap();
    let ready = timeout(LIMIT, BufReader::new(output).lines().next_line())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(ready.as_deref(), Some("ready"));
    let pid = job.root.pid;
    drop(job);
    assert_eq!(
        std::fs::read_to_string(work.path().join("marker")).unwrap(),
        "ended\n"
    );
    assert!(running_process(pid).is_none());
}

#[tokio::test]
async fn invalid_recovery_key_cannot_end_a_running_provider() {
    let registry = Arc::new(Registry::default());
    let (mut job, _input, _output) = Job::spawn(
        fixture(),
        Path::new("/"),
        &["park"],
        Some(registry.clone()),
        None,
    )
    .await
    .unwrap();
    let mut token: serde_json::Value =
        serde_json::from_str(registry.token.lock().unwrap().as_ref().unwrap()).unwrap();
    let key = &mut token["recovery_key"][0];
    *key = serde_json::json!(key.as_u64().unwrap() ^ 1);
    let invalid = token.to_string();
    assert!(
        tokio::task::spawn_blocking(move || Job::reap(&invalid))
            .await
            .unwrap()
            .is_err()
    );
    assert!(!job.root_exited());
    job.cleanup_async().await.unwrap();
}

#[tokio::test]
async fn failed_protocol_exec_reports_the_os_error_and_releases_ownership() {
    let registry = Arc::new(Registry::default());
    let work = tempfile::tempdir().unwrap();
    let error = Job::spawn(
        &work.path().join("missing"),
        work.path(),
        &[],
        Some(registry.clone()),
        None,
    )
    .await
    .err()
    .expect("a missing provider cannot start");
    assert!(
        error.contains(&std::io::Error::from_raw_os_error(libc::ENOENT).to_string()),
        "{error}"
    );
    assert!(registry.token.lock().unwrap().is_none());
}

#[tokio::test]
async fn losing_only_the_supervisor_ends_the_separate_provider_group_leader() {
    let registry = Arc::new(Registry::default());
    // Keep stdin open throughout the check: EOF cannot explain an exit.
    // Closing it during unwinding also bounds the fixture on regression.
    let (mut job, _input, _output) = Job::spawn(
        fixture(),
        Path::new("/"),
        &["echo"],
        Some(registry.clone()),
        None,
    )
    .await
    .unwrap();
    let token = registry.token.lock().unwrap().clone().unwrap();
    let mut record: serde_json::Value = serde_json::from_str(&token).unwrap();
    let supervisor: bytebite_code_runtime::Identity =
        serde_json::from_value(record["supervisor"].clone()).unwrap();
    assert_eq!(
        running_process(supervisor.pid),
        Some(supervisor.root_process())
    );
    // A stale supervisor identity must not clear a record for a live root.
    record["supervisor"]["unique_id"] = serde_json::json!(supervisor.unique_id ^ 1);
    assert!(Job::reap(&record.to_string()).is_err());
    assert!(!job.root_exited());
    // SAFETY: our Job still owns and has not waited for this direct child,
    // so its PID cannot be reused. Only the supervisor is signalled.
    unsafe {
        assert_eq!(libc::getpgid(job.root.pid as i32), job.root.pid as i32);
        assert_eq!(libc::kill(supervisor.pid as i32, libc::SIGKILL), 0);
    }
    timeout(LIMIT, async {
        while !job.root_exited() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert!(job.cleanup().is_err());
    assert!(registry.token.lock().unwrap().is_some());
    Job::reap(&token).unwrap();
}
