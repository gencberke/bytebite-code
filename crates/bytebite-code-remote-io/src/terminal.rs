use super::*;
use bytebite_code_checkpoint::workspace_tree::OpenWorkspace;
use std::{
    collections::VecDeque,
    fs::File,
    io::{self, Read, Write},
    sync::mpsc::{self, SyncSender},
    thread,
};
use tokio::sync::Notify;
#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix::Process;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows::Process;

const FAILED: &str = "Cannot open supervised terminal";
const LEASE: &str = "Terminal is not attached to this connection";
const CAPACITY: usize = 1024 * 1024;
const BATCH: usize = 64 * 1024;
const INPUT: usize = 16 * 1024;
pub(super) const IDLE_WAIT: Duration = Duration::from_secs(7);

#[derive(Default)]
struct Output {
    bytes: VecDeque<u8>,
    end: u64,
    eof: bool,
}
impl Output {
    fn push(&mut self, bytes: &[u8]) {
        let discard = (self.bytes.len() + bytes.len()).saturating_sub(CAPACITY);
        self.bytes.drain(..discard);
        self.bytes.extend(bytes);
        self.end += bytes.len() as u64;
    }
    fn read(&self, requested: u64) -> Result<Reply> {
        if requested > self.end {
            return Err("Invalid terminal offset".into());
        }
        let start = self.end - self.bytes.len() as u64;
        let offset = requested.max(start);
        let bytes: Vec<u8> = self
            .bytes
            .range((offset - start) as usize..)
            .take(BATCH)
            .copied()
            .collect();
        let next_offset = offset + bytes.len() as u64;
        Ok(Reply::Output {
            offset,
            next_offset,
            data: STANDARD.encode(bytes),
            gap: offset != requested,
            exited: self.eof && next_offset == self.end,
        })
    }
}

pub(super) struct Terminal {
    /// None once the shell has exited and its job was released.
    process: Arc<Mutex<Option<Process>>>,
    output: Arc<Mutex<Output>>,
    changed: Arc<Notify>,
    input: SyncSender<(Weak<()>, Vec<u8>)>,
    lease: Arc<()>,
    #[cfg(unix)]
    submit: Arc<Mutex<()>>,
}
fn dimensions(cols: u16, rows: u16) -> Result<()> {
    if !(1..=512).contains(&cols) || !(1..=256).contains(&rows) {
        Err("Invalid terminal dimensions".into())
    } else {
        Ok(())
    }
}

// Never carry an authorization across a partial write, interruption or
// readiness wait. Discarding an old tail must leave the writer available
// for input from the next attachment.
fn write_input<W: Write>(
    writer: &mut W,
    lease: &Weak<()>,
    mut bytes: &[u8],
    #[cfg(unix)] submit: &Mutex<()>,
    #[cfg(unix)] mut wait: impl FnMut(&W) -> io::Result<()>,
) -> io::Result<()> {
    while !bytes.is_empty() {
        let result = {
            // Serialize only a single nonblocking write with detach.
            #[cfg(unix)]
            let _guard = lock(submit);
            if lease.strong_count() == 0 {
                return Ok(());
            }
            #[cfg(unix)]
            let chunk = bytes;
            // ConPTY uses a synchronous anonymous pipe. A write already
            // submitted to the kernel cannot be recalled on detach. Allow
            // at most one byte in that call and never block the host lock.
            #[cfg(windows)]
            let chunk = &bytes[..1];
            writer.write(chunk)
        };
        match result {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(n) => bytes = &bytes[n..],
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            #[cfg(unix)]
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                if let Err(e) = wait(writer)
                    && e.kind() != io::ErrorKind::Interrupted
                {
                    return Err(e);
                }
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

impl Terminal {
    fn start(r: &Request, cols: u16, rows: u16) -> Result<Self> {
        let workspace = OpenWorkspace::open(&r.workspace).map_err(|_| FAILED)?;
        r.check()?;
        let (process, mut reader, mut writer) =
            Process::start(r, cols, rows).map_err(|_| FAILED)?;
        workspace.verify().map_err(|_| FAILED)?;
        let output = Arc::new(Mutex::new(Output::default()));
        let stream = output.clone();
        let changed = Arc::new(Notify::new());
        let wake = changed.clone();
        thread::Builder::new()
            .name("terminal-output".into())
            .spawn(move || {
                let mut buf = [0; 16 * 1024];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            let mut output = lock(&stream);
                            output.push(&buf[..n]);
                            wake.notify_waiters();
                        }
                        Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                        #[cfg(unix)]
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                            if let Err(e) = unix::ready(&reader, false)
                                && e.kind() != io::ErrorKind::Interrupted
                            {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
                lock(&stream).eof = true;
                wake.notify_waiters();
            })
            .map_err(|_| FAILED)?;
        let (input, rx) = mpsc::sync_channel::<(Weak<()>, Vec<u8>)>(8);
        #[cfg(unix)]
        let submit = Arc::new(Mutex::new(()));
        #[cfg(unix)]
        let gate = submit.clone();
        // A stopped foreground process can fill its PTY input queue. Never hold
        // host state or a runtime worker in a blocking write.
        thread::Builder::new()
            .name("terminal-input".into())
            .spawn(move || {
                for (lease, bytes) in rx {
                    #[cfg(unix)]
                    let result = write_input(&mut writer, &lease, &bytes, &gate, |file| {
                        unix::ready(file, true)
                    });
                    #[cfg(windows)]
                    let result = write_input(&mut writer, &lease, &bytes);
                    if result.is_err() {
                        break;
                    }
                }
            })
            .map_err(|_| FAILED)?;
        #[cfg(unix)]
        let exit = process.root_exit();
        let process = Arc::new(Mutex::new(Some(process)));
        #[cfg(unix)]
        {
            let ended = Arc::downgrade(&process);
            tokio::spawn(async move {
                // A job left by the shell may still be printing.
                exit.wait_drained().await;
                if let Some(process) = ended.upgrade() {
                    // Releasing the job waits for the processes it ends.
                    let _ = tokio::task::spawn_blocking(move || {
                        let ended = lock(&process).take();
                        drop(ended);
                    })
                    .await;
                }
            });
        }
        Ok(Self {
            process,
            output,
            changed,
            input,
            lease: Arc::new(()),
            #[cfg(unix)]
            submit,
        })
    }
    pub(super) fn detach(&mut self) {
        #[cfg(unix)]
        let _guard = lock(&self.submit);
        self.lease = Arc::new(());
        self.changed.notify_waiters();
    }
    pub(super) fn finished(&self) -> bool {
        #[cfg(windows)]
        {
            let mut process = lock(&self.process);
            if process.as_ref().is_some_and(Process::exited) {
                *process = None
            }
        }
        lock(&self.process).is_none()
    }
}
impl Drop for Terminal {
    fn drop(&mut self) {
        self.detach();
    }
}

impl State {
    // Bind the operation at admission, before authorization or scheduling
    // can race a detach and reattach on the same connection. A Weak does
    // not keep this lease (or any queued input) valid after detach.
    pub(super) fn terminal_lease(&self, r: &Request, call: &Call) -> Weak<()> {
        let id = match call {
            Call::TerminalRead {
                terminal_id,
                wait: Some(true),
                ..
            }
            | Call::TerminalInput { terminal_id, .. }
            | Call::TerminalResize { terminal_id, .. }
            | Call::TerminalDetach { terminal_id, .. }
            | Call::TerminalClose { terminal_id, .. } => terminal_id,
            _ => return Weak::new(),
        };
        let Some(entry) = self.active.get(id) else {
            return Weak::new();
        };
        if entry.connection.as_deref() != Some(&r.connection) || !entry.owned_by(r) {
            return Weak::new();
        }
        match &entry.resource {
            Resource::Terminal(t) => Arc::downgrade(&t.lease),
            _ => Weak::new(),
        }
    }
}
impl RemoteIo {
    pub(super) async fn read_terminal(
        &self,
        r: &Request,
        id: &str,
        offset: u64,
        wait: Option<(Weak<()>, Duration)>,
    ) -> Result<Reply> {
        // Only a live attachment can long poll. A history snapshot is
        // immediate even at EOF or an exact batch boundary.
        let (changed, lease, limit) = {
            let mut state = lock(&self.state);
            let entry = state.get(r, id)?;
            let Resource::Terminal(t) = &entry.resource else {
                return Err(MISSING.into());
            };
            if wait
                .as_ref()
                .is_some_and(|(lease, _)| lease.strong_count() == 0)
            {
                return Err(LEASE.into());
            }
            if entry.connection.as_deref() == Some(&r.connection) {
                entry.touched = Instant::now();
            }
            let output = lock(&t.output);
            entry.activity.offset = output.end;
            let Some((lease, limit)) = wait else {
                return output.read(offset);
            };
            if offset != output.end || output.eof {
                return output.read(offset);
            }
            // notify_waiters covers every future created before the signal,
            // even before first poll. Output and lease are both locked here.
            (t.changed.clone().notified_owned(), lease, limit)
        };
        let _ = tokio::time::timeout(limit, changed).await;
        // Cancellation, detach (including detach + reattach on the same
        // connection), removal and expiry all invalidate this particular wait.
        let mut state = lock(&self.state);
        let entry = state.get(r, id)?;
        let Resource::Terminal(t) = &entry.resource else {
            return Err(MISSING.into());
        };
        if lease.strong_count() == 0 || entry.connection.as_deref() != Some(&r.connection) {
            return Err(LEASE.into());
        }
        let output = lock(&t.output);
        entry.activity.offset = output.end;
        output.read(offset)
    }

    pub(super) fn terminal(&self, r: &Request, call: Call, lease: Weak<()>) -> Result<Reply> {
        let mut state = lock(&self.state);
        r.check()?;
        let id = match &call {
            Call::TerminalOpen {
                label, cols, rows, ..
            } => {
                dimensions(*cols, *rows)?;
                if label.trim().is_empty()
                    || label.len() > 96
                    || label.chars().any(char::is_control)
                {
                    return Err("Invalid terminal label".into());
                }
                let terminals = state
                    .active
                    .values()
                    .filter(|e| matches!(e.resource, Resource::Terminal(_)));
                if terminals.clone().count() >= 8
                    || terminals.filter(|e| e.activity.device == r.device).count() >= 4
                {
                    return Err("Terminal quota reached".into());
                }
                drop(state);
                let shell = Terminal::start(r, *cols, *rows)?;
                let terminal_id = lock(&self.state).insert(
                    r,
                    Resource::Terminal(Box::new(shell)),
                    label.trim().into(),
                    "terminal",
                    0,
                )?;
                return Ok(Reply::Terminal { terminal_id });
            }
            Call::TerminalList { .. } => {
                let items = state
                    .active
                    .values()
                    .filter(|e| e.owned_by(r) && matches!(e.resource, Resource::Terminal(_)))
                    .map(|e| e.activity.clone())
                    .collect();
                return Ok(Reply::Terminals { items });
            }
            Call::TerminalAttach { terminal_id, .. }
            | Call::TerminalInput { terminal_id, .. }
            | Call::TerminalResize { terminal_id, .. }
            | Call::TerminalDetach { terminal_id, .. }
            | Call::TerminalClose { terminal_id, .. } => terminal_id.clone(),
            _ => return Err(MISSING.into()),
        };
        let entry = state.get(r, &id)?;
        if !matches!(entry.resource, Resource::Terminal(_)) {
            return Err(MISSING.into());
        }
        let owner = entry.connection.as_deref() == Some(&r.connection);
        if matches!(call, Call::TerminalAttach { .. }) {
            if entry.connection.is_some() && !owner {
                return Err(LEASE.into());
            }
            entry.attach(r);
            return Ok(Reply::Terminal { terminal_id: id });
        }
        if !owner || lease.strong_count() == 0 {
            return Err(LEASE.into());
        }
        entry.touched = Instant::now();
        let Resource::Terminal(t) = &mut entry.resource else {
            return Err(MISSING.into());
        };
        match call {
            Call::TerminalInput { data, .. } => {
                let bytes = decode(&data, INPUT)?;
                t.input
                    .try_send((lease, bytes))
                    .map_err(|_| "Terminal input unavailable")?;
            }
            Call::TerminalResize { cols, rows, .. } => {
                dimensions(cols, rows)?;
                if !lock(&t.process)
                    .as_ref()
                    .is_some_and(|p| p.resize(cols, rows))
                {
                    return Err("Terminal resize failed".into());
                }
            }
            Call::TerminalDetach { .. } => entry.detach(),
            Call::TerminalClose { .. } => {
                let removed = state.active.remove(&id);
                drop(state);
                drop(removed);
            }
            _ => return Err(MISSING.into()),
        }
        Ok(Reply::Ok {})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    #[test]
    fn a_partial_write_discards_the_old_tail_when_reattached_during_backpressure() {
        #[derive(Default)]
        struct Partial {
            received: Vec<u8>,
            blocked: bool,
        }
        impl Write for Partial {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                if self.received.len() == 1 && !self.blocked {
                    self.blocked = true;
                    return Err(io::ErrorKind::WouldBlock.into());
                }
                self.received.push(bytes[0]);
                Ok(1)
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }

        let gate = Mutex::new(());
        let mut owner = Arc::new(());
        let original = Arc::downgrade(&owner);
        let mut writer = Partial::default();
        write_input(&mut writer, &original, b"old command\r", &gate, |_| {
            // Detach must be able to invalidate the lease while the writer
            // waits. Simulate reattaching before the descriptor is writable.
            let _guard = gate.try_lock().expect("writer blocked detach");
            owner = Arc::new(());
            Ok(())
        })
        .unwrap();
        write_input(
            &mut writer,
            &Arc::downgrade(&owner),
            b"new\r",
            &gate,
            |_| panic!("unexpected second wait"),
        )
        .unwrap();
        assert_eq!(writer.received, b"onew\r");
    }

    #[test]
    fn output_reports_evicted_bytes_and_drains_before_exit() {
        let mut out = Output::default();
        out.push(&vec![0; CAPACITY]);
        out.push(b"end");
        out.eof = true;
        assert!(matches!(
            out.read(0).unwrap(),
            Reply::Output {
                gap: true,
                offset: 3,
                exited: false,
                ..
            }
        ));
        let Reply::Output {
            exited: true, data, ..
        } = out.read(CAPACITY as u64).unwrap()
        else {
            panic!()
        };
        assert_eq!(STANDARD.decode(data).unwrap(), b"end");
    }
}
