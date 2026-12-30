//! One local pipe per interactive session and private store. Connecting
//! requests activation. The only response is a one-byte acknowledgement.
use async_channel::Sender;
use std::time::Duration;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::windows::named_pipe::{ClientOptions, ServerOptions},
    time::timeout,
};
use windows_sys::Win32::{
    Foundation::ERROR_PIPE_BUSY, System::RemoteDesktop::ProcessIdToSessionId,
};

const ACK: u8 = 1;
const DEADLINE: Duration = Duration::from_secs(1);

fn pipe(name: &str) -> Option<String> {
    let mut session = 0;
    // SAFETY: the output points to a writable DWORD for the duration of the call.
    let ok = unsafe { ProcessIdToSessionId(std::process::id(), &mut session) };
    (ok != 0).then(|| format!(r"\\.\pipe\{name}.{session}"))
}

pub(super) fn listen(name: String, send: Sender<()>) -> bool {
    let Some(path) = pipe(&name) else {
        return false;
    };
    let Ok(mut server) = ServerOptions::new()
        .first_pipe_instance(true)
        .max_instances(1)
        .reject_remote_clients(true)
        .create(path)
    else {
        return false;
    };
    tokio::spawn(async move {
        loop {
            tokio::select! {
                biased;
                _ = send.closed() => break,
                connected = server.connect() => if connected.is_err() { break },
            }
            if let Err(async_channel::TrySendError::Closed(())) = send.try_send(()) {
                break;
            }
            // Don't discard the acknowledgement by disconnecting before
            // the client reads it. A stalled client must not own the pipe.
            let _ = timeout(DEADLINE, async {
                if server.write_u8(ACK).await.is_ok() {
                    let _ = server.read_u8().await;
                }
            })
            .await;
            if server.disconnect().is_err() {
                break;
            }
        }
    });
    true
}

pub(super) fn request(name: &str) -> bool {
    let Some(path) = pipe(name) else { return false };
    // The caller is a startup blocking worker. Preserve Tokio's default
    // identification-only security level. The client only reads an ACK.
    tokio::runtime::Handle::current().block_on(async {
        let acknowledgement = async {
            loop {
                match ClientOptions::new().write(false).open(&path) {
                    Ok(mut client) => break client.read_u8().await,
                    Err(error)
                        if error.kind() == std::io::ErrorKind::NotFound
                            || error.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) =>
                    {
                        tokio::time::sleep(Duration::from_millis(15)).await
                    }
                    Err(error) => break Err(error),
                }
            }
        };
        matches!(timeout(DEADLINE, acknowledgement).await, Ok(Ok(ACK)))
    })
}
