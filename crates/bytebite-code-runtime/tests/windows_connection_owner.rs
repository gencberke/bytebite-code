//! Platform seam 3 on Windows: which process holds a loopback connection,
//! checked on real processes. Every process here starts without a window.
#![cfg(windows)]

use bytebite_code_provider::RootProcess;
use bytebite_code_runtime::{holds_connection, running_process};
use std::{
    io::{BufRead, BufReader},
    net::{SocketAddr, TcpListener, TcpStream},
    os::windows::process::CommandExt,
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

/// The bound on every wait for a process or a connection.
const LIMIT: Duration = Duration::from_secs(10);

fn fixture() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_bytebite-code-owned-process-fixture"));
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

/// A loopback listener standing in for the agent endpoint.
struct Endpoint {
    listener: TcpListener,
    server: SocketAddr,
}
impl Endpoint {
    fn bind() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let server = listener.local_addr().unwrap();
        Self { listener, server }
    }
    fn port(&self) -> String {
        self.server.port().to_string()
    }
    /// The next connection, within the limit: its accepted end and the
    /// client's address.
    fn accept(&self) -> (TcpStream, SocketAddr) {
        let deadline = Instant::now() + LIMIT;
        loop {
            match self.listener.accept() {
                Ok(accepted) => return accepted,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(Instant::now() < deadline, "no connection came");
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(error) => panic!("{error}"),
            }
        }
    }
}

/// A fixture process ended when the test ends, whichever way it ends.
struct Started {
    child: Child,
    input: Option<ChildStdin>,
    lines: mpsc::Receiver<String>,
}
impl Started {
    fn new(mode: &str, port: &str) -> Self {
        let mut child = fixture()
            .args([mode, port])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let output = child.stdout.take().unwrap();
        let (sender, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines() {
                let Ok(line) = line else { break };
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        Self {
            input: child.stdin.take(),
            child,
            lines,
        }
    }
    fn line(&self) -> String {
        self.lines.recv_timeout(LIMIT).expect("the fixture reports")
    }
    /// The PID of the holder a `relay` or `detach` fixture names.
    fn holder(&self) -> u32 {
        self.line()
            .strip_prefix("holder ")
            .and_then(|pid| pid.parse().ok())
            .expect("the holder's pid")
    }
    fn process(&self) -> RootProcess {
        running_process(self.child.id()).expect("the fixture runs")
    }
}
impl Drop for Started {
    fn drop(&mut self) {
        // Its input ending ends it and every holder that shares that input.
        self.input.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn this_process() -> RootProcess {
    running_process(std::process::id()).expect("this process runs")
}

/// Wait, within the limit, until `pid` no longer names a running process.
fn gone(pid: u32) {
    let deadline = Instant::now() + LIMIT;
    while running_process(pid).is_some() {
        assert!(Instant::now() < deadline, "{pid} still runs");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_running_process_is_named_by_its_pid_and_creation_time() {
    let own = this_process();
    assert_eq!(own.pid, std::process::id());
    assert_eq!(
        running_process(own.pid),
        Some(own),
        "the same identity twice"
    );
    let child = Started::new("park", "");
    let started = child.process();
    assert!(started.unique_id > own.unique_id, "a child is younger");
    drop(child);
    gone(started.pid);
    assert_eq!(running_process(started.pid), None);
}

#[test]
fn this_process_holds_its_own_connection_and_only_that_exact_one() {
    let endpoint = Endpoint::bind();
    let own = this_process();
    let stream = TcpStream::connect(endpoint.server).unwrap();
    let (_accepted, client) = endpoint.accept();
    assert_eq!(stream.local_addr().unwrap(), client);
    let started = Instant::now();
    assert!(holds_connection(own, client, endpoint.server));
    eprintln!("one lookup took {:?}", started.elapsed());
    // The same local end towards another server, or another local end
    // towards this one, is a different connection.
    let elsewhere = SocketAddr::from(([127, 0, 0, 1], endpoint.server.port().wrapping_add(1)));
    assert!(!holds_connection(own, client, elsewhere));
    let other_client = SocketAddr::from(([127, 0, 0, 1], client.port().wrapping_add(1)));
    assert!(!holds_connection(own, other_client, endpoint.server));
    // A process reusing the PID is not the named process.
    let replaced = RootProcess {
        unique_id: own.unique_id + 1,
        ..own
    };
    assert!(!holds_connection(replaced, client, endpoint.server));
    // Only IPv4 pairs are matched.
    let v6 = SocketAddr::from(([0, 0, 0, 0, 0, 0, 0, 1], client.port()));
    assert!(!holds_connection(own, v6, endpoint.server));
}

#[test]
fn a_connection_held_by_a_child_or_a_grandchild_is_the_roots() {
    let endpoint = Endpoint::bind();
    let own = this_process();

    let child = Started::new("connect", &endpoint.port());
    assert_eq!(child.line(), "connected");
    let (_from_child, client) = endpoint.accept();
    assert!(holds_connection(child.process(), client, endpoint.server));
    assert!(holds_connection(own, client, endpoint.server));

    // Behind a wrapper that does not replace itself: two levels below this
    // process, one below the wrapper.
    let relay = Started::new("relay", &endpoint.port());
    let holder = relay.holder();
    let (_from_grandchild, below) = endpoint.accept();
    let wrapper = relay.process();
    let started = Instant::now();
    assert!(holds_connection(wrapper, below, endpoint.server));
    eprintln!(
        "a lookup one level below the root took {:?}",
        started.elapsed()
    );
    assert!(holds_connection(own, below, endpoint.server));
    assert!(holds_connection(
        running_process(holder).unwrap(),
        below,
        endpoint.server
    ));
    // Not the wrapper's sibling's, nor above the holder.
    assert!(!holds_connection(child.process(), below, endpoint.server));
    assert!(!holds_connection(
        running_process(holder).unwrap(),
        client,
        endpoint.server
    ));
    // A reused wrapper PID does not lend its children.
    let replaced = RootProcess {
        unique_id: wrapper.unique_id + 1,
        ..wrapper
    };
    assert!(!holds_connection(replaced, below, endpoint.server));
}

#[test]
fn a_connection_held_outside_the_roots_tree_is_not_the_roots() {
    let endpoint = Endpoint::bind();
    let own = this_process();
    // Started through a process that exits at once, so its parent is gone.
    let mut detached = Started::new("detach", &endpoint.port());
    let holder = detached.holder();
    let (_accepted, client) = endpoint.accept();
    let deadline = Instant::now() + LIMIT;
    while detached.child.try_wait().unwrap().is_none() {
        assert!(Instant::now() < deadline, "the starter did not exit");
        std::thread::sleep(Duration::from_millis(5));
    }
    let outsider = running_process(holder).expect("the holder runs");
    assert!(holds_connection(outsider, client, endpoint.server));
    assert!(!holds_connection(own, client, endpoint.server));
    // Ended, it holds nothing any more.
    detached.input.take();
    gone(holder);
    assert!(!holds_connection(outsider, client, endpoint.server));
}

#[test]
fn a_root_that_has_exited_lends_nothing_to_what_it_started() {
    let endpoint = Endpoint::bind();
    let own = this_process();
    let mut relay = Started::new("relay", &endpoint.port());
    let holder = relay.holder();
    let (_accepted, below) = endpoint.accept();
    let wrapper = relay.process();
    assert!(holds_connection(wrapper, below, endpoint.server));
    // The wrapper alone is ended; the holder it started still holds the
    // connection.
    relay.child.kill().unwrap();
    relay.child.wait().unwrap();
    let survivor = running_process(holder).expect("the holder outlives its parent");
    assert!(holds_connection(survivor, below, endpoint.server));
    assert!(!holds_connection(wrapper, below, endpoint.server));
    assert!(!holds_connection(own, below, endpoint.server));
}
