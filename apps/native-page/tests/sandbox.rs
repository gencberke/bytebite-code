//! Run on a Linux host with bubblewrap user namespaces, Xvfb and WebKitGTK.
//! No host display or session bus is needed.
#![cfg(target_os = "linux")]

#[path = "../../native/src/preview/linux/launch.rs"]
mod launch;
#[path = "../../native/src/preview/linux/protocol.rs"]
mod protocol;

use protocol::{ESCAPE, FRAME, ISOLATED, Input, LOADED, MAX_PAGE, frame_length};
use std::{
    io::{Read, Write},
    net::TcpListener,
    path::Path,
    process::{Child, Command},
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};

const HELPER: &str = env!("CARGO_BIN_EXE_bytebite-code-native-page");

struct Renderer(Child);
impl Drop for Renderer {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Renderer {
    fn start() -> (Self, Receiver<(u8, u16, Vec<u8>)>) {
        let mut child = launch::spawn(Path::new(HELPER)).expect("bubblewrap");
        let mut output = child.stdout.take().unwrap();
        let (send, receive) = mpsc::sync_channel(2);
        std::thread::spawn(move || {
            let mut status = [0];
            while output.read_exact(&mut status).is_ok() {
                let mut width = 0;
                let mut pixels = Vec::new();
                if status[0] == FRAME {
                    let mut header = [0; 4];
                    output.read_exact(&mut header).unwrap();
                    width = u16::from_le_bytes([header[0], header[1]]);
                    let height = u16::from_le_bytes([header[2], header[3]]);
                    pixels.resize(frame_length(width, height).unwrap(), 0);
                    output.read_exact(&mut pixels).unwrap();
                }
                if send.send((status[0], width, pixels)).is_err() {
                    return;
                }
            }
        });
        assert_eq!(
            receive
                .recv_timeout(Duration::from_secs(8))
                .unwrap_or_else(|e| panic!(
                    "worker did not isolate: {e}, status {:?}",
                    child.try_wait()
                ))
                .0,
            ISOLATED
        );
        (Self(child), receive)
    }

    fn send(&mut self, command: Input) {
        let pipe = self.0.stdin.as_mut().unwrap();
        serde_json::to_writer(&mut *pipe, &command).unwrap();
        pipe.write_all(b"\n").unwrap();
    }
}

fn until(receive: &Receiver<(u8, u16, Vec<u8>)>, mut ready: impl FnMut(u8, u16, &[u8]) -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        assert!(
            Instant::now() < end,
            "renderer did not reach expected state"
        );
        let (code, width, bytes) = receive
            .recv_timeout(end.saturating_duration_since(Instant::now()))
            .unwrap();
        if ready(code, width, &bytes) {
            return;
        }
    }
}

#[test]
fn renderer_refuses_direct_execution() {
    let result = Command::new(HELPER).output().unwrap();
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
}

#[test]
fn opaque_page_is_interactive_after_isolation_and_keeps_state_on_resize() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let (mut worker, output) = Renderer::start();
    let html = r#"<!doctype html><style>body { margin:0; background:red; height:100vh }</style>
<body><script>
function denied(read) { try { return read() == null } catch(e) { return e.name === 'SecurityError' } }
const blocked = url => fetch(url, {mode:'no-cors'}).then(() => false, () => true);
Promise.all([blocked('http://$HOST/probe'),blocked('file:///etc/hostname')]).then(results => {
    if (results.every(Boolean) && denied(() => top.document) && denied(() => window.localStorage)
        && denied(() => window.sessionStorage) && window !== top && !window.ipc
        && !window.webkit?.messageHandlers?.ipc && !window.open('about:blank')) {
        document.body.style.background = 'lime';
        document.body.onclick = () => document.body.style.background = 'blue';
    }
});
</script>"#.replace("$HOST",&listener.local_addr().unwrap().to_string());
    assert!(html.len() < MAX_PAGE);
    worker.send(Input::Page(html));
    worker.send(Input::Size(320, 200));
    let mut loaded = false;
    let mut green = false;
    until(&output, |code, width, pixels| {
        loaded |= code == LOADED;
        green |= width == 320 && pixels.starts_with(&[0, 255, 0, 255]);
        loaded && green
    });
    worker.send(Input::Pointer(20, 20, Some(true)));
    worker.send(Input::Pointer(20, 20, Some(false)));
    until(&output, |_, _, pixels| {
        pixels.starts_with(&[255, 0, 0, 255])
    });
    worker.send(Input::Size(420, 240));
    until(&output, |_, width, pixels| {
        width == 420 && pixels.starts_with(&[255, 0, 0, 255])
    });
    worker.send(Input::Key {
        key: "escape".into(),
        shift: false,
    });
    until(&output, |code, _, _| code == ESCAPE);
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}
