//! Host-only resources. The caller authenticates and authorizes every call,
//! including resumed calls. Never take device or connection IDs from the wire.
mod files;
mod terminal;
#[cfg(test)]
mod tests;

use base64::{Engine, engine::general_purpose::STANDARD};
use bytebite_code_contracts::{
    RemoteIoActivity as Activity, RemoteIoCall as Call, RemoteIoReply as Reply, RemoteScope,
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};
use uuid::Uuid;

type Result<T> = std::result::Result<T, String>;
const EXPIRE: Duration = Duration::from_secs(15 * 60);
/// How long an attached terminal may go unused before it is detached.
const DETACH: Duration = Duration::from_secs(90);
/// The monotonic clock can stop while the computer sleeps, so a wait for an
/// expiry looks at the wall clock at least this often.
const CLOCK_CHECK: Duration = Duration::from_secs(30);
const STALE: &str = "Remote operation ended";
const MISSING: &str = "Resource unavailable";

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn decode(data: &str, limit: usize) -> Result<Vec<u8>> {
    let error = "Invalid binary chunk";
    if data.is_empty() || data.len() > limit.div_ceil(3) * 4 {
        return Err(error.into());
    }
    STANDARD
        .decode(data)
        .ok()
        .filter(|v| v.len() <= limit)
        .ok_or_else(|| error.into())
}

/// A moment whose age also counts the time the computer slept since. The
/// monotonic clock still ages it when the wall clock was set back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Moment {
    awake: Instant,
    wall: SystemTime,
}
impl Moment {
    fn now() -> Self {
        Self {
            awake: Instant::now(),
            wall: SystemTime::now(),
        }
    }
    fn age(self) -> Duration {
        self.awake
            .elapsed()
            .max(self.wall.elapsed().unwrap_or_default())
    }
}

#[derive(Clone)]
pub struct RemoteIo {
    state: Arc<Mutex<State>>,
    // Bound concurrent scans and memory. Terminal traffic has its own workers.
    files: Arc<tokio::sync::Semaphore>,
    publication: Arc<Mutex<()>>,
    opens: Arc<tokio::sync::Semaphore>,
}

#[derive(Default)]
struct State {
    closed: bool,
    active: HashMap<String, Entry>,
    pending: Vec<Weak<Request>>,
    transfer_slots: Vec<Weak<files::TransferSlot>>,
}
struct Request {
    // Keeps the Session leased under the engine's close/archive gate. Dropping
    // it never takes the engine lock while holding the resource lock.
    reservation: Arc<()>,
    device: String,
    connection: String,
    session: String,
    workspace: PathBuf,
    cancelled: AtomicBool,
}
impl Request {
    fn check(&self) -> Result<()> {
        if self.cancelled.load(Ordering::Acquire) {
            Err(STALE.into())
        } else {
            Ok(())
        }
    }
}
// Dropping an RPC future does not cancel spawn_blocking. Fence its worker
// before it can register a resource or publish a staged upload.
struct Admission(Arc<Request>);
impl Drop for Admission {
    fn drop(&mut self) {
        self.0.cancelled.store(true, Ordering::Release);
    }
}

struct Entry {
    _reservation: Arc<()>,
    activity: Activity,
    workspace: PathBuf,
    connection: Option<String>,
    touched: Moment,
    resource: Resource,
}
enum Resource {
    Terminal(Box<terminal::Terminal>),
    Transfer(Arc<Mutex<files::Transfer>>),
}
impl Entry {
    fn owned_by(&self, r: &Request) -> bool {
        self.activity.device == r.device
            && self.activity.session_id == r.session
            && self.workspace == r.workspace
    }
    fn attach(&mut self, r: &Request) {
        self.touched = Moment::now();
        self.connection = Some(r.connection.clone());
        self.activity.attached = true;
    }
    fn detach(&mut self) {
        if let Resource::Terminal(t) = &mut self.resource {
            t.detach()
        }
        self.touched = Moment::now();
        self.connection = None;
        self.activity.attached = false;
    }
    /// An attached terminal is detached when unused, never ended at once.
    fn detaches(&self) -> bool {
        self.connection.is_some()
            && matches!(&self.resource, Resource::Terminal(t) if !t.finished())
    }
    /// How long it may still go unused before it is detached or ended.
    fn left(&self) -> Duration {
        let unused = if self.detaches() { DETACH } else { EXPIRE };
        unused.saturating_sub(self.touched.age())
    }
}
impl State {
    /// Takes out what went unused too long, to be dropped without the lock.
    #[must_use]
    fn take_expired(&mut self) -> Vec<(String, Entry)> {
        self.active
            .extract_if(|_, e| !e.detaches() && e.left().is_zero())
            .collect()
    }
    fn insert(
        &mut self,
        r: &Request,
        resource: Resource,
        label: String,
        kind: &str,
        size: u64,
    ) -> Result<String> {
        r.check()?;
        let id = Uuid::new_v4().to_string();
        self.active.insert(
            id.clone(),
            Entry {
                _reservation: r.reservation.clone(),
                activity: Activity {
                    device: r.device.clone(),
                    session_id: r.session.clone(),
                    id: id.clone(),
                    label,
                    kind: kind.into(),
                    attached: true,
                    offset: 0,
                    size,
                },
                workspace: r.workspace.clone(),
                connection: Some(r.connection.clone()),
                touched: Moment::now(),
                resource,
            },
        );
        Ok(id)
    }
    fn get(&mut self, r: &Request, id: &str) -> Result<&mut Entry> {
        r.check()?;
        self.active
            .get_mut(id)
            .filter(|e| e.owned_by(r))
            .ok_or_else(|| MISSING.into())
    }
    fn cancel(&mut self, matches: impl Fn(&Request) -> bool) {
        self.pending.retain(|p| {
            let Some(p) = p.upgrade() else { return false };
            if matches(&p) {
                p.cancelled.store(true, Ordering::Release);
            }
            // Revoked workers still own reservations and may be completing
            // an admitted syscall. Count them until the worker actually exits.
            true
        })
    }
}

impl Default for RemoteIo {
    fn default() -> Self {
        Self::new()
    }
}
impl RemoteIo {
    pub fn new() -> Self {
        Self {
            state: Default::default(),
            publication: Default::default(),
            files: Arc::new(tokio::sync::Semaphore::new(2)),
            opens: Arc::new(tokio::sync::Semaphore::new(1)),
        }
    }
    pub async fn call(
        &self,
        device: &str,
        connection: &str,
        workspace: &Path,
        call: Call,
    ) -> Result<Reply> {
        self.call_if(device, connection, workspace, Arc::new(()), call, || true)
            .await
    }

    /// Recheck the caller's current binding after registration. A concurrent
    /// revocation either wins this check or cancels the registered request.
    /// Never acquire the caller's authorization lock under the resource lock.
    pub async fn call_if(
        &self,
        device: &str,
        connection: &str,
        workspace: &Path,
        reservation: Arc<()>,
        call: Call,
        authorized: impl FnOnce() -> bool,
    ) -> Result<Reply> {
        if device.is_empty()
            || connection.is_empty()
            || call.session_id().is_empty()
            || !workspace.is_absolute()
        {
            return Err(MISSING.into());
        }
        let request = Arc::new(Request {
            reservation,
            device: device.into(),
            connection: connection.into(),
            session: call.session_id().into(),
            workspace: workspace.into(),
            cancelled: AtomicBool::new(false),
        });
        // The upkeep pass may not have run since the computer woke.
        let expired = lock(&self.state).take_expired();
        drop(expired);
        let lease = {
            let mut state = lock(&self.state);
            if state.closed {
                return Err(STALE.into());
            }
            state.pending.retain(|p| p.strong_count() > 0);
            if state.pending.len() >= 64 {
                return Err("Too many remote operations".into());
            }
            state.pending.push(Arc::downgrade(&request));
            state.terminal_lease(&request, &call)
        };
        let _admission = Admission(request.clone());
        if !authorized() {
            return Err(STALE.into());
        }
        if let Call::TerminalRead {
            terminal_id,
            offset,
            wait,
            ..
        } = call
        {
            let result = self
                .read_terminal(
                    &request,
                    &terminal_id,
                    offset,
                    wait.unwrap_or(false)
                        .then_some((lease, terminal::IDLE_WAIT)),
                )
                .await;
            request.check()?;
            return result;
        }
        let semaphore = match call.scope() {
            RemoteScope::Terminal if matches!(call, Call::TerminalOpen { .. }) => Some(&self.opens),
            RemoteScope::Terminal => None,
            _ if matches!(call, Call::TransferCancel { .. }) => None,
            _ => Some(&self.files),
        };
        let permit = if let Some(s) = semaphore {
            Some(s.clone().acquire_owned().await.map_err(|_| STALE)?)
        } else {
            None
        };
        let io = self.clone();
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            request.check()?;
            let result = if call.scope() == RemoteScope::Terminal {
                io.terminal(&request, call, lease)
            } else {
                io.file(&request, call)
            };
            request.check()?;
            result
        })
        .await
        .map_err(|_| "Remote worker failed".to_string())?
    }
    pub fn disconnect(&self, connection: &str) {
        let mut state = lock(&self.state);
        state.cancel(|p| p.connection == connection);
        for e in state
            .active
            .values_mut()
            .filter(|e| e.connection.as_deref() == Some(connection))
        {
            e.detach()
        }
    }
    pub fn revoke(&self, device: &str) {
        let mut state = lock(&self.state);
        state.cancel(|p| p.device == device);
        let removed: Vec<_> = state
            .active
            .extract_if(|_, e| e.activity.device == device)
            .collect();
        drop(state);
        drop(removed);
    }
    /// A partition invalidates every input lease, but keeps already started
    /// work detached for the normal reconnect window. Repeating this must
    /// never renew an existing detached resource's expiry.
    pub fn disconnect_all(&self) {
        let mut state = lock(&self.state);
        state.cancel(|_| true);
        for entry in state.active.values_mut().filter(|e| e.connection.is_some()) {
            entry.detach();
        }
    }

    pub fn revoke_all(&self) {
        let mut state = lock(&self.state);
        state.cancel(|_| true);
        let removed = std::mem::take(&mut state.active);
        drop(state);
        drop(removed);
    }
    pub fn shutdown(&self) {
        let mut state = lock(&self.state);
        state.closed = true;
        state.cancel(|_| true);
        let removed = std::mem::take(&mut state.active);
        drop(state);
        drop(removed);
        self.files.close();
        self.opens.close();
    }
    pub fn stop(&self, id: &str) -> bool {
        let removed = lock(&self.state).active.remove(id);
        removed.is_some()
    }
    pub fn activity(&self) -> Vec<Activity> {
        let mut items: Vec<_> = lock(&self.state)
            .active
            .values()
            .map(|e| e.activity.clone())
            .collect();
        items.sort_by(|a, b| a.id.cmp(&b.id));
        items
    }
    pub fn has_live_work(&self) -> bool {
        let state = lock(&self.state);
        !state.active.is_empty() || state.pending.iter().any(|p| p.strong_count() > 0)
    }
    pub fn expire(&self) {
        let mut state = lock(&self.state);
        for entry in state.active.values_mut() {
            if entry.detaches() && entry.left().is_zero() {
                entry.detach();
            }
        }
        let expired = state.take_expired();
        drop(state);
        drop(expired);
    }
    /// The time until [`Self::expire`] should look again, or None while
    /// nothing is open.
    pub fn next_expiry(&self) -> Option<Duration> {
        lock(&self.state)
            .active
            .values()
            .map(Entry::left)
            .min()
            .map(|left| left.min(CLOCK_CHECK))
    }
}
