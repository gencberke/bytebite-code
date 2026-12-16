//! A child for the Windows tests of the runtime's platform seams (owned
//! processes, connection owner, process usage, sign-in): each mode behaves as
//! one kind of provider process does. Never packaged.
//! It starts no window: its own grandchild shares its console.
use bytebite_code_provider::RuntimeRegistry;
use std::{
    io::{self, BufRead, Write},
    process::{Command, Stdio},
    sync::Arc,
};

fn main() {
    let received: Vec<String> = std::env::args().skip(1).collect();
    let first = received.first().map_or("", String::as_str);
    // Copied in as `node.exe` and given npm's entry script first, it answers
    // as npm does to what the installation detection asks.
    if first.ends_with("npm-cli.js") {
        return npm(&received[1..]);
    }
    // Copied in as `node.exe` and given any other script first, as Node is,
    // it runs the mode that follows the script.
    let arguments = &received[usize::from(first.ends_with(".js"))..];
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
        // Every argument it received, a script before the mode included.
        "argv" => write(&serde_json::to_string(&received).unwrap()),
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
        // Connect to the loopback port and hold the connection until the
        // input ends.
        "connect" => {
            let _connection =
                std::net::TcpStream::connect(("127.0.0.1", port(argument(1)))).unwrap();
            say("connected");
            drain_input();
        }
        // Start a child that connects, sharing this one's input, and stay
        // until the input ends: the connection is held one level below.
        "relay" => {
            let mut child = connector(argument(1), Stdio::piped());
            let mut line = String::new();
            io::BufReader::new(child.stdout.take().unwrap())
                .read_line(&mut line)
                .unwrap();
            say(&format!("holder {}", child.id()));
            drain_input();
            let _ = child.wait();
        }
        // Start a child that connects, sharing this one's input, name it, and
        // exit at once: the holder is left outside the starting tree.
        "detach" => detach(argument(1)),
        // Spend CPU until the input ends.
        "busy" => {
            std::thread::spawn(|| {
                drain_input();
                std::process::exit(0);
            });
            say("busy");
            let mut value = 0u64;
            loop {
                value = std::hint::black_box(value.wrapping_mul(31).wrapping_add(7));
            }
        }
        // Like a sign-in printing on both streams with Windows line ends: the
        // named variable on stdout, the working folder on stderr, then an
        // unterminated last line, and exit 0.
        "streams" => {
            write(&format!(
                "out {}\r\n",
                std::env::var(argument(1)).unwrap_or_default()
            ));
            let mut error = io::stderr().lock();
            write!(
                error,
                "err {}\r\n",
                std::env::current_dir().unwrap().display()
            )
            .unwrap();
            error.flush().unwrap();
            write("done");
        }
        // Like a sign-in that opened a browser and waits for it whatever
        // happens to its input: start a grandchild that never ends, name both,
        // print an address on stderr, and wait.
        "browser" => browser(),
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

fn port(text: &str) -> u16 {
    text.parse().expect("a port")
}

/// This fixture's `connect` to `port`, inheriting this one's input, so it
/// ends with it.
fn connector(port: &str, output: Stdio) -> std::process::Child {
    Command::new(std::env::current_exe().unwrap())
        .args(["connect", port])
        .stdout(output)
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

// The holder is left running on purpose: it ends when the input does.
#[allow(clippy::zombie_processes)]
fn detach(port: &str) {
    let holder = connector(port, Stdio::null());
    say(&format!("holder {}", holder.id()));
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

// The grandchild is left running on purpose: only the job can end it.
#[allow(clippy::zombie_processes)]
fn browser() -> ! {
    let grandchild = Command::new(std::env::current_exe().unwrap())
        .arg("park")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    say(&format!("root {}", std::process::id()));
    say(&format!("grandchild {}", grandchild.id()));
    eprint!("visit: https://example.test/sign-in\r\n");
    park()
}

/// npm's answers: `root -g --prefix <prefix>` names the prefix's
/// `node_modules`, `view` a release, and `install` records its arguments in
/// `install-arguments` beside this executable and reports success.
fn npm(arguments: &[String]) {
    match arguments.first().map(String::as_str) {
        Some("root") => {
            let prefix = arguments
                .iter()
                .skip_while(|argument| *argument != "--prefix")
                .nth(1)
                .expect("a prefix");
            say(&format!("{prefix}\\node_modules"));
        }
        Some("--version") => say("11.16.0"),
        Some("view") => say("\"9.9.9\""),
        Some("install") => {
            let record = std::env::current_exe()
                .unwrap()
                .with_file_name("install-arguments");
            std::fs::write(record, serde_json::to_string(arguments).unwrap()).unwrap();
            say("added 1 package");
        }
        _ => std::process::exit(2),
    }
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
        let (job, _input, output) = bytebite_code_runtime::Job::spawn(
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
