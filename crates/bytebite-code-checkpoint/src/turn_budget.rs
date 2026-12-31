//! Limits shared by one synchronous Turn operation and its capture plumbing.
//!
//! Every Git run is bounded by the operation's deadline, fixed before Git is
//! created. On Windows Git runs in its own job (`git_read/windows.rs`): it is
//! ended at the deadline, and ending it and collecting its output take at
//! most one second more. Unix also caps the size of each file Git writes;
//! Windows has no such per-process limit, so there the inputs bound what
//! Git can write and the merge scratch is inspected while Git runs.
use crate::{CheckpointError, Result, git_read};
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::{
    cell::{Cell, RefCell},
    fs,
    io::{self, Read, Write},
    marker::PhantomData,
    path::Path,
    process::{Command, Output},
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const READ_BYTES: usize = 64 * 1024 * 1024;
const OUTPUT_BYTES: usize = 16 * 1024 * 1024;
/// Each tracked path is met in the index, in one folder listing and when it
/// is read, which leaves a quarter for folders and untracked entries.
const VISITS: usize = 96_000;
const MAX_WORKERS: usize = 2;
static WORKERS: Mutex<Workers> = Mutex::new(Workers {
    prompts: 0,
    others: 0,
});
static WORKER_FREED: Condvar = Condvar::new();

/// The worker places taken.
struct Workers {
    /// By operations that a prompt waits for.
    prompts: usize,
    others: usize,
}

/// A deadline set before scheduling work, with a cancellation signal that can
/// be cloned and triggered by the caller while its worker is running.
#[derive(Clone, Debug)]
pub struct TurnCheckpointBudget {
    deadline: Instant,
    cancelled: Arc<AtomicBool>,
}

impl TurnCheckpointBudget {
    pub fn new(deadline: Instant) -> Self {
        Self {
            deadline,
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        // Under the lock, so a waiter that just checked the flag is woken.
        let _workers = workers();
        WORKER_FREED.notify_all();
    }

    /// Take one of the few worker places for every operation this thread runs
    /// until the result drops, waiting for one until the deadline. Operations
    /// on a thread without a place take one each.
    pub fn worker(&self) -> Result<TurnWorker> {
        self.place(false)
    }

    /// A place for an operation that holds up a prompt. It waits only for
    /// others of its kind: a prompt is not held by Turns that already ended.
    pub fn prompt_worker(&self) -> Result<TurnWorker> {
        self.place(true)
    }

    fn place(&self, prompt: bool) -> Result<TurnWorker> {
        let mut taken = workers();
        loop {
            self.check()?;
            let ahead = taken.prompts + if prompt { 0 } else { taken.others };
            if ahead < MAX_WORKERS {
                if prompt {
                    taken.prompts += 1;
                } else {
                    taken.others += 1;
                }
                HELD.set(true);
                return Ok(TurnWorker {
                    prompt,
                    _thread: PhantomData,
                });
            }
            let left = self.deadline.saturating_duration_since(Instant::now());
            taken = WORKER_FREED
                .wait_timeout(taken, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    fn check(&self) -> Result<()> {
        if self.cancelled.load(Ordering::Acquire) {
            return Err(CheckpointError::Incomplete(
                "Turn checkpoint cancelled".into(),
            ));
        }
        if Instant::now() >= self.deadline {
            return Err(CheckpointError::Incomplete(
                "Turn checkpoint timed out".into(),
            ));
        }
        Ok(())
    }
}

impl Default for TurnCheckpointBudget {
    fn default() -> Self {
        Self::new(Instant::now() + Duration::from_secs(12))
    }
}

/// A worker place, released on the thread that took it.
#[must_use]
pub struct TurnWorker {
    prompt: bool,
    _thread: PhantomData<*const ()>,
}

impl Drop for TurnWorker {
    fn drop(&mut self) {
        HELD.set(false);
        let mut taken = workers();
        if self.prompt {
            taken.prompts -= 1;
        } else {
            taken.others -= 1;
        }
        WORKER_FREED.notify_all();
    }
}

fn workers() -> MutexGuard<'static, Workers> {
    WORKERS.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Operation {
    budget: TurnCheckpointBudget,
    read_left: Cell<usize>,
    output_left: Cell<usize>,
    visits_left: Cell<usize>,
}

thread_local! {
    static CURRENT: RefCell<Option<Operation>> = const { RefCell::new(None) };
    /// This thread has a worker place.
    static HELD: Cell<bool> = const { Cell::new(false) };
}

/// What this thread's reads cost, for tests: Git processes started, and the
/// content bytes read from Git's objects and from workspace files.
#[cfg(test)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Work {
    pub processes: usize,
    pub content_bytes: usize,
}

#[cfg(test)]
thread_local! {
    pub(crate) static WORK: Cell<Work> = const { Cell::new(Work { processes: 0, content_bytes: 0 }) };
}

#[cfg(test)]
pub(crate) fn count(processes: usize, content_bytes: usize) {
    WORK.set(Work {
        processes: WORK.get().processes + processes,
        content_bytes: WORK.get().content_bytes + content_bytes,
    });
}

// The existing capture routines are synchronous. Scope the budget to this
// worker so the persistent checkpoint API keeps its existing behavior.
pub(crate) fn run<T>(budget: &TurnCheckpointBudget, work: impl FnOnce() -> Result<T>) -> Result<T> {
    budget.check()?;
    let _worker = (!HELD.get()).then(|| budget.worker()).transpose()?;
    struct Finish;
    impl Drop for Finish {
        fn drop(&mut self) {
            CURRENT.take();
        }
    }
    let _finish = Finish;
    CURRENT.replace(Some(Operation {
        budget: budget.clone(),
        read_left: Cell::new(READ_BYTES),
        output_left: Cell::new(OUTPUT_BYTES),
        visits_left: Cell::new(VISITS),
    }));
    let value = work()?;
    budget.check()?;
    Ok(value)
}

pub(crate) fn limit(resource: &str) -> CheckpointError {
    CheckpointError::Incomplete(format!("Turn checkpoint {resource} limit exceeded"))
}

pub(crate) fn active() -> bool {
    CURRENT.with(|current| current.borrow().is_some())
}

fn charge(remaining: &Cell<usize>, amount: usize, resource: &str) -> Result<()> {
    remaining.set(
        remaining
            .get()
            .checked_sub(amount)
            .ok_or_else(|| limit(resource))?,
    );
    Ok(())
}

pub(crate) fn visit() -> Result<()> {
    CURRENT.with(|current| {
        if let Some(operation) = current.borrow().as_ref() {
            operation.budget.check()?;
            charge(&operation.visits_left, 1, "traversal")?;
        }
        Ok(())
    })
}

/// Refuse at once when `bytes` of files to copy exceed what is left.
pub(crate) fn fits(bytes: u64) -> Result<()> {
    CURRENT.with(|current| {
        let current = current.borrow();
        let operation = current.as_ref().expect("bounded Git operation");
        if bytes > operation.read_left.get() as u64 {
            return Err(limit("file and index byte"));
        }
        Ok(())
    })
}

pub(crate) fn charge_object_bytes(sizes: impl IntoIterator<Item = usize>) -> Result<()> {
    CURRENT.with(|current| {
        let current = current.borrow();
        let operation = current.as_ref().expect("bounded Git operation");
        for size in sizes {
            charge(&operation.read_left, size, "merge object byte")?;
        }
        Ok(())
    })
}

/// The caller budgets the indexed blobs across the whole capture. Compare
/// at most that many working bytes plus one byte per path. Only a mismatch
/// needs a private copy and consumes the file/index budget.
pub(crate) fn changed_prefix(reader: &mut dyn Read, blob: &[u8]) -> Result<Option<Vec<u8>>> {
    CURRENT.with(|current| {
        let current = current.borrow();
        let operation = current.as_ref().expect("bounded Git operation");
        let mut matched = 0;
        let mut buffer = [0; 32 * 1024];
        loop {
            operation.budget.check()?;
            let allowed = buffer.len().min(blob.len() - matched + 1);
            let size =
                reader
                    .read(&mut buffer[..allowed])
                    .map_err(|source| CheckpointError::Io {
                        operation: "read workspace file".into(),
                        source,
                    })?;
            #[cfg(test)]
            count(0, size);
            if size == 0 && matched == blob.len() {
                return Ok(None);
            }
            if size == 0 || !blob[matched..].starts_with(&buffer[..size]) {
                charge(&operation.read_left, matched + size, "file and index byte")?;
                let mut prefix = Vec::with_capacity(matched + size);
                prefix.extend_from_slice(&blob[..matched]);
                prefix.extend_from_slice(&buffer[..size]);
                return Ok(Some(prefix));
            }
            matched += size;
        }
    })
}

pub(crate) fn copy(
    reader: &mut dyn Read,
    writer: &mut impl Write,
    description: &str,
) -> Result<()> {
    let io_error = |source| CheckpointError::Io {
        operation: description.into(),
        source,
    };
    CURRENT.with(|current| {
        let current = current.borrow();
        let Some(operation) = current.as_ref() else {
            return io::copy(reader, writer).map(|_| ()).map_err(io_error);
        };
        let mut buffer = [0; 32 * 1024];
        loop {
            operation.budget.check()?;
            let allowed = buffer.len().min(operation.read_left.get() + 1);
            let size = reader.read(&mut buffer[..allowed]).map_err(io_error)?;
            #[cfg(test)]
            count(0, size);
            if size == 0 {
                return Ok(());
            }
            charge(&operation.read_left, size, "file and index byte")?;
            writer.write_all(&buffer[..size]).map_err(io_error)?;
        }
    })
}

pub(crate) fn git(command: Command, args: &[&str], input: Option<Vec<u8>>) -> Result<Output> {
    git_with_merge_scratch(command, args, input, None)
}

pub(crate) fn git_with_merge_scratch(
    command: Command,
    args: &[&str],
    input: Option<Vec<u8>>,
    scratch: Option<&Path>,
) -> Result<Output> {
    git_with_output(command, args, input, scratch, false)
}

// The caller bounds the aggregate uncompressed blob bytes independently
// from Git's path and metadata output budget.
pub(crate) fn git_blob_batch(command: Command, input: Vec<u8>) -> Result<Output> {
    git_with_output(command, &["cat-file", "--batch"], Some(input), None, true)
}

fn git_with_output(
    mut command: Command,
    args: &[&str],
    input: Option<Vec<u8>>,
    scratch: Option<&Path>,
    blob_batch: bool,
) -> Result<Output> {
    if input
        .as_ref()
        .is_some_and(|bytes| bytes.len() > 8 * 1024 * 1024)
    {
        return Err(limit("Git input"));
    }
    CURRENT.with(|current| {
        let current = current.borrow();
        let operation = current.as_ref().expect("bounded Git operation");
        operation.budget.check()?;
        command.env("GIT_NO_LAZY_FETCH", "1").args([
            "-c",
            "core.splitIndex=false",
            "-c",
            "core.untrackedCache=false",
        ]);
        // Hashing and remerge may write scratch objects. Cap every individual
        // Git write in addition to budgeting the bytes supplied to those commands.
        // SAFETY: this uses only async-signal-safe syscalls before exec.
        #[cfg(unix)]
        unsafe {
            command.pre_exec(|| {
                let mut limit = libc::rlimit {
                    rlim_cur: 0,
                    rlim_max: 0,
                };
                if libc::getrlimit(libc::RLIMIT_FSIZE, &mut limit) != 0 {
                    return Err(io::Error::last_os_error());
                }
                limit.rlim_cur = limit.rlim_cur.min(72 * 1024 * 1024);
                if libc::setrlimit(libc::RLIMIT_FSIZE, &limit) != 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let output = git_read::execute_controlled(
            command,
            args,
            input,
            if blob_batch {
                4 * 1024 * 1024
            } else {
                operation.output_left.get().min(4 * 1024 * 1024)
            },
            operation.budget.deadline,
            || {
                if let Some(scratch) = scratch {
                    check_scratch(
                        scratch,
                        0,
                        &mut (96 * 1024 * 1024),
                        &mut 16_384,
                        &operation.budget,
                    )?;
                }
                operation.budget.check()
            },
        )?;
        #[cfg(test)]
        count(0, if blob_batch { output.stdout.len() } else { 0 });
        if output.limited {
            return Err(limit("Git output"));
        }
        charge(
            &operation.output_left,
            if blob_batch { 0 } else { output.stdout.len() } + output.stderr.len(),
            "Git output",
        )?;
        Ok(Output {
            status: output.status,
            stdout: output.stdout,
            stderr: output.stderr,
        })
    })
}

// Remerge can create an object directory of its own. Check it while Git runs,
// alongside the input-object and per-file limits.
fn check_scratch(
    directory: &Path,
    depth: usize,
    bytes_left: &mut u64,
    entries_left: &mut usize,
    budget: &TurnCheckpointBudget,
) -> Result<()> {
    if depth > 8 {
        return Err(limit("merge scratch depth"));
    }
    let ignore_missing = |source: io::Error| CheckpointError::Io {
        operation: "inspect Git merge scratch".into(),
        source,
    };
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(source) if source.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(source) => return Err(ignore_missing(source)),
    };
    for entry in entries {
        budget.check()?;
        *entries_left = entries_left
            .checked_sub(1)
            .ok_or_else(|| limit("merge scratch entry"))?;
        let entry = entry.map_err(ignore_missing)?;
        let metadata = match fs::symlink_metadata(entry.path()) {
            Ok(metadata) => metadata,
            Err(source) if source.kind() == io::ErrorKind::NotFound => continue,
            Err(source) => return Err(ignore_missing(source)),
        };
        if metadata.is_dir() {
            check_scratch(&entry.path(), depth + 1, bytes_left, entries_left, budget)?;
        } else {
            *bytes_left = bytes_left
                .checked_sub(metadata.len())
                .ok_or_else(|| limit("merge scratch byte"))?;
        }
    }
    Ok(())
}
