//! A child for the owned-process tests (`tests/windows_owned_processes.rs`):
//! each mode behaves as one kind of provider process does. Never packaged.
//! It starts no window: its own grandchild shares its console.
use sphyrna_provider::RuntimeRegistry;
use std::{
    io::{self, BufRead, Write},
    process::{Command, Stdio},
    sync::Arc,
};

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let argument = |index: usize| arguments.get(index).map_or("", String::as_str);
    match argument(0) {
        // Write the marker (when given) as the first thing it does, then
        // answer each input line until the input ends.
        "echo" => echo(arguments.get(1)),
        // Start a grandchild that never ends, name it, then exit once the
        // input ends, leaving the grandchild behind.
        "tree" => tree(),
        "park" => park(),
        // Say it runs, then keep running after its input ends.
        "stubborn" => {
            say("ready");
            drain_input();
            park()
        }
        // Print the text unterminated, then exit with the code.
        "exit" => {
            write(argument(2));
            std::process::exit(argument(1).parse().unwrap_or(0));
        }
        // Print the line on stderr, then exit with 2.
        "fail" => {
            eprintln!("{}", argument(1));
            std::process::exit(2);
        }
        // Its working folder, as the system reports it.
        "cwd" => write(&std::env::current_dir().unwrap().to_string_lossy()),
        // The arguments after the mode, as received.
        "args" => write(&serde_json::to_string(&arguments[1..]).unwrap()),
        // Every variable whose name matches the argument without case.
        "env" => {
            let wanted = argument(1).to_uppercase();
            let found: Vec<(String, String)> = std::env::vars_os()
                .filter(|(name, _)| name.to_string_lossy().to_uppercase() == wanted)
                .map(|(name, value)| {
                    (
                        name.to_string_lossy().into_owned(),
                        value.to_string_lossy().into_owned(),
                    )
                })
                .collect();
            write(&serde_json::to_string(&found).unwrap());
        }
        // Own a job running this fixture's `tree`, report it, and hold it
        // until killed.
        "own" => own(),
        mode => {
            eprintln!("unknown fixture mode {mode:?}");
            std::process::exit(64);
        }
    }
}

fn write(text: &str) {
    let mut output = io::stdout().lock();
    output.write_all(text.as_bytes()).unwrap();
    output.flush().unwrap();
}

fn say(line: &str) {
    write(&format!("{line}\n"));
}

fn drain_input() {
    let _ = io::copy(&mut io::stdin().lock(), &mut io::sink());
}

fn park() -> ! {
    loop {
        std::thread::park();
    }
}

fn echo(marker: Option<&String>) {
    if let Some(marker) = marker {
        std::fs::write(marker, b"ran").unwrap();
    }
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        say(&format!("echo:{line}"));
    }
}

// The grandchild is left running on purpose: only the job can end it.
#[allow(clippy::zombie_processes)]
fn tree() {
    let grandchild = Command::new(std::env::current_exe().unwrap())
        .arg("park")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    say(&format!("grandchild {}", grandchild.id()));
    drain_input();
}

/// Prints each record it is given, so the test can reap it.
struct PrintedRecords;
impl RuntimeRegistry for PrintedRecords {
    fn store(&self, _: &str, token: &str) -> Result<(), String> {
        say(&format!("record {token}"));
        Ok(())
    }
    fn remove(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
}

fn own() {
    use tokio::io::AsyncBufReadExt;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let fixture = std::env::current_exe().unwrap();
        let workspace = std::env::current_dir().unwrap();
        let (job, _input, output) = sphyrna_runtime::Job::spawn(
            &fixture,
            &workspace,
            &["tree"],
            Some(Arc::new(PrintedRecords)),
            None,
        )
        .await
        .unwrap();
        let mut lines = tokio::io::BufReader::new(output).lines();
        let grandchild = lines.next_line().await.unwrap().unwrap();
        say(&format!("root {} {}", job.root.pid, job.root.unique_id));
        say(&grandchild);
        // The job, its handle and the provider's input stay open until this
        // process is killed.
        std::future::pending::<()>().await;
        drop((job, lines));
    });
}
