//! The loopback listener: bound synchronously so the address is known before
//! any attachment opens, served on the async runtime, and closed in one step
//! that drops every open connection with its in-flight call.
//!
//! A hostile local client, such as another process without a valid
//! credential, cannot keep the app's agents out: connections are capped,
//! refusals close the connection, the body is read only after the credential
//! is accepted, and when every slot is taken a new connection closes the
//! oldest one that has never presented an accepted credential, once that one
//! is past a short grace and not in the middle of its first acceptance, so a
//! legitimate agent's new connection is never cut before its first request
//! is answered. Failing that, it closes the admitted connection idle the
//! longest between requests, once idle past its own grace: agents' HTTP
//! clients keep connections alive between calls, and idle ones must not
//! keep a new agent out (sixth outside review). While no slot can be freed
//! either way, the new connection waits, for at most the header read limit,
//! and further clients wait in the listen backlog. What remains: holders of
//! a live credential (the app's own agents) can still fill every slot with
//! calls in flight, and a sustained flood of new connections can keep a new
//! agent connection waiting behind it.
use crate::AgentCallHandler;
use crate::mcp_protocol::respond;
use crate::request_checks::{
    MAX_BODY_BYTES, Reply, bearer, closing, declared_length, refusal, status, unauthorized,
};
use bytes::Bytes;
use http_body_util::{BodyExt, Limited};
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use std::collections::VecDeque;
use std::convert::Infallible;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpListener as StdListener};
use std::sync::atomic::{AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, watch};
use tokio::task::{AbortHandle, JoinSet};
use tokio::time::Instant;

/// How long the accept loop waits after a failed accept, such as when the
/// process is out of file descriptors, before trying again.
const ACCEPT_RETRY: Duration = Duration::from_millis(100);

/// The endpoint's resource bounds.
#[derive(Clone, Copy, Debug)]
pub struct EndpointLimits {
    /// Open connections at once. When all are taken, a new client takes the
    /// slot of the oldest connection that never presented an accepted
    /// credential and is past `fresh_grace`; while there is none, it waits
    /// for a slot for at most `header_read` and is then closed, and further
    /// clients wait in the listen backlog. Each connection serves one request
    /// at a time, so this also bounds the calls in flight to the engine.
    pub connections: usize,
    /// How long a client may take to send a request's headers. It also ends
    /// a kept-alive connection that sends no next request in that time, and
    /// bounds how long a new client waits for a slot.
    pub header_read: Duration,
    /// How long an admitted client may take to send a request's body.
    pub body_read: Duration,
    /// How long a new connection keeps its slot before a newer client may
    /// take it, so an agent's request, which arrives at once over loopback,
    /// reaches the gate first.
    pub fresh_grace: Duration,
    /// How long an admitted connection idle between requests keeps its slot
    /// before a new client may take it. A client sends its next call on a
    /// kept-alive connection at once, so one this long idle is unused.
    pub idle_grace: Duration,
}

impl Default for EndpointLimits {
    fn default() -> Self {
        Self {
            // Each provider keeps about one connection per Session using the
            // endpoint (Claude Code and Antigravity one per process, Codex one
            // per thread) plus a short-lived GET probe. 32 covers the Claude
            // cap of five quiet runtimes and a dozen busy Sessions with room
            // to spare, while a flood holds at most 32 MiB of bodies.
            connections: 32,
            header_read: Duration::from_secs(30),
            body_read: Duration::from_secs(10),
            fresh_grace: Duration::from_millis(250),
            idle_grace: Duration::from_secs(5),
        }
    }
}

/// Where a connection stands with the gate.
const FRESH: u8 = 0;
/// Its first request's credential is at the gate.
const ACCEPTING: u8 = 1;
/// A request on it presented a credential the gate accepted, and that
/// request, or a later one, is being answered.
const ADMITTED: u8 = 2;
/// Admitted, and waiting for its next request.
const IDLE: u8 = 3;
/// Admitted and idle, and closing to free its slot.
const EVICTED: u8 = 4;

/// What the listener and a connection's requests share of it.
struct ConnectionState {
    stage: AtomicU8,
    /// Since when it is `IDLE`, in milliseconds from the listener's start.
    idle_since: AtomicU64,
}

impl ConnectionState {
    fn new() -> Self {
        Self {
            stage: AtomicU8::new(FRESH),
            idle_since: AtomicU64::new(0),
        }
    }

    /// A request arrived: an idle admitted connection is no longer idle.
    fn request_started(&self) {
        let _ = self
            .stage
            .compare_exchange(IDLE, ADMITTED, Ordering::AcqRel, Ordering::Acquire);
    }

    /// Its answer is out: an admitted connection waits for its next request.
    fn request_answered(&self, started: Instant) {
        if self.stage.load(Ordering::Acquire) == ADMITTED {
            let idle = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            self.idle_since.store(idle, Ordering::Release);
            self.stage.store(IDLE, Ordering::Release);
        }
    }
}

/// An open connection, in the order it was accepted.
struct OpenConnection {
    state: Arc<ConnectionState>,
    accepted_at: Instant,
    task: AbortHandle,
}

/// What can free a slot for a waiting client.
enum Eviction {
    /// The open connection at this index may give up its slot.
    Now(usize),
    /// None may yet; the oldest new one may at this time.
    At(Instant),
    /// None may until one closes or its first request is refused.
    Never,
}

fn eviction(
    open: &VecDeque<OpenConnection>,
    limits: &EndpointLimits,
    started: Instant,
    now: Instant,
) -> Eviction {
    let stage = |connection: &OpenConnection| connection.state.stage.load(Ordering::Acquire);
    // The oldest new one is the first to pass its grace.
    let fresh = open
        .iter()
        .enumerate()
        .find(|(_, connection)| stage(connection) == FRESH)
        .map(|(index, connection)| (index, connection.accepted_at + limits.fresh_grace));
    // Then the admitted one idle the longest.
    let idle = open
        .iter()
        .enumerate()
        .filter(|(_, connection)| stage(connection) == IDLE)
        .map(|(index, connection)| {
            let since = connection.state.idle_since.load(Ordering::Acquire);
            (
                index,
                started + Duration::from_millis(since) + limits.idle_grace,
            )
        })
        .min_by_key(|(_, due)| *due);
    match (fresh, idle) {
        (Some((index, due)), _) if due <= now => Eviction::Now(index),
        (_, Some((index, due))) if due <= now => Eviction::Now(index),
        (None, None) => Eviction::Never,
        (fresh, idle) => Eviction::At(
            fresh
                .into_iter()
                .chain(idle)
                .map(|(_, due)| due)
                .min()
                .expect("one is due later"),
        ),
    }
}

pub struct AgentEndpoint {
    url: String,
    port: u16,
    limits: EndpointLimits,
    listener: Mutex<Option<StdListener>>,
    closed: watch::Sender<bool>,
    /// How many connections the accept loop keeps for eviction.
    tracked: AtomicUsize,
}

impl AgentEndpoint {
    /// Bind `127.0.0.1` on a port the OS chooses, with the default limits.
    /// Nothing is served until [`serve`](Self::serve) runs.
    pub fn bind() -> io::Result<Self> {
        Self::bind_with(EndpointLimits::default())
    }

    pub fn bind_with(limits: EndpointLimits) -> io::Result<Self> {
        let listener = StdListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        Ok(Self {
            url: format!("http://127.0.0.1:{port}/mcp"),
            port,
            limits,
            listener: Mutex::new(Some(listener)),
            closed: watch::channel(false).0,
            tracked: AtomicUsize::new(0),
        })
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    /// How many connections the listener keeps track of: the open ones, and
    /// those that finished since the last client was accepted.
    pub fn tracked_connections(&self) -> usize {
        self.tracked.load(Ordering::Relaxed)
    }

    /// Accept and answer requests until [`close`](Self::close). Serves once;
    /// a second call, or one after close, returns at once.
    pub async fn serve<H: AgentCallHandler>(&self, handler: Arc<H>) -> io::Result<()> {
        let Some(listener) = self
            .listener
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
        else {
            return Ok(());
        };
        let listener = TcpListener::from_std(listener)?;
        let slots = Arc::new(Semaphore::new(self.limits.connections));
        let mut closed = self.closed.subscribe();
        let mut connections = JoinSet::new();
        let mut open = VecDeque::<OpenConnection>::new();
        let started = Instant::now();
        while !*closed.borrow_and_update() {
            let accepted = tokio::select! {
                _ = closed.changed() => continue,
                Some(_) = connections.join_next(), if !connections.is_empty() => continue,
                accepted = listener.accept() => accepted,
            };
            let Ok((stream, client)) = accepted else {
                tokio::select! {
                    _ = closed.changed() => {}
                    _ = tokio::time::sleep(ACCEPT_RETRY) => {}
                }
                continue;
            };
            // Finished connections leave the list as each client arrives, so
            // it never holds more than the open ones and this one.
            open.retain(|connection| !connection.task.is_finished());
            // Without a slot the client is closed unanswered; one at a time
            // waits here, the rest in the listen backlog.
            let Some(slot) = self
                .slot(&slots, &mut open, &mut connections, &mut closed, started)
                .await
            else {
                continue;
            };
            let handler = handler.clone();
            let (port, limits) = (self.port, self.limits);
            let state = Arc::new(ConnectionState::new());
            let marked = state.clone();
            let task = connections.spawn(async move {
                let _slot = slot;
                let service = service_fn(move |request| {
                    let handler = handler.clone();
                    let state = marked.clone();
                    async move {
                        state.request_started();
                        let reply = answer(
                            request,
                            &*handler,
                            client,
                            port,
                            limits.body_read,
                            &state.stage,
                        )
                        .await;
                        state.request_answered(started);
                        Ok::<_, Infallible>(reply)
                    }
                });
                // Half-close stays off: a client that closes its side while
                // its call is in flight has gone away, and the connection
                // ends with the call's future dropped. That drop is how a
                // `wait` learns its caller stopped (GEN-300).
                let _ = http1::Builder::new()
                    .timer(TokioTimer::new())
                    .half_close(false)
                    .header_read_timeout(limits.header_read)
                    .serve_connection(TokioIo::new(stream), service)
                    .await;
            });
            open.push_back(OpenConnection {
                state,
                accepted_at: Instant::now(),
                task,
            });
            self.tracked.store(open.len(), Ordering::Relaxed);
        }
        drop(listener);
        connections.shutdown().await;
        Ok(())
    }

    /// A slot for a client just accepted: a free one, or the slot of the
    /// oldest connection that may give it up, waiting up to the header read
    /// limit. `None` when that runs out or the endpoint closes.
    async fn slot(
        &self,
        slots: &Arc<Semaphore>,
        open: &mut VecDeque<OpenConnection>,
        connections: &mut JoinSet<()>,
        closed: &mut watch::Receiver<bool>,
        started: Instant,
    ) -> Option<OwnedSemaphorePermit> {
        let deadline = Instant::now() + self.limits.header_read;
        let mut evicted = false;
        loop {
            if let Ok(slot) = slots.clone().try_acquire_owned() {
                return Some(slot);
            }
            let mut wake = deadline;
            // One connection gives up its slot per waiting client; its task
            // ending returns the slot.
            if !evicted {
                open.retain(|connection| !connection.task.is_finished());
                match eviction(open, &self.limits, started, Instant::now()) {
                    Eviction::Now(index) => {
                        let connection = &open[index].state.stage;
                        // An idle one whose next request has just begun
                        // keeps its slot; the next pass looks again.
                        let stage = connection.load(Ordering::Acquire);
                        if stage == FRESH
                            || connection
                                .compare_exchange(
                                    IDLE,
                                    EVICTED,
                                    Ordering::AcqRel,
                                    Ordering::Acquire,
                                )
                                .is_ok()
                        {
                            open.remove(index)
                                .expect("a listed connection")
                                .task
                                .abort();
                            evicted = true;
                        } else {
                            continue;
                        }
                    }
                    Eviction::At(time) => wake = wake.min(time),
                    Eviction::Never => {}
                }
            }
            tokio::select! {
                _ = closed.changed() => return None,
                Some(_) = connections.join_next(), if !connections.is_empty() => {}
                slot = slots.clone().acquire_owned() => {
                    return Some(slot.expect("the slots are never closed"));
                }
                _ = tokio::time::sleep_until(wake) => {
                    if Instant::now() >= deadline {
                        return None;
                    }
                }
            }
        }
    }

    /// Stop accepting, and drop every open connection and in-flight call.
    pub fn close(&self) {
        self.closed.send_replace(true);
        // A close before serving leaves nothing listening either.
        self.listener
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();
    }
}

async fn answer<H: AgentCallHandler>(
    request: Request<Incoming>,
    handler: &H,
    client: SocketAddr,
    port: u16,
    body_read: Duration,
    stage: &AtomicU8,
) -> Reply {
    let (parts, body) = request.into_parts();
    if let Some(refused) = refusal(&parts.method, parts.uri.path(), &parts.headers, port) {
        return closing(refused);
    }
    // Accepted before a byte of the body is read, let alone parsed.
    let Some(token) = bearer(&parts.headers) else {
        return closing(unauthorized());
    };
    // A connection whose first credential is at the gate keeps its slot.
    let first = stage
        .compare_exchange(FRESH, ACCEPTING, Ordering::AcqRel, Ordering::Acquire)
        .is_ok();
    let Some(caller) = handler.accept(token, client).await else {
        if first {
            stage.store(FRESH, Ordering::Release);
        }
        return closing(unauthorized());
    };
    stage.store(ADMITTED, Ordering::Release);
    // A declared length over the limit is refused without waiting for it;
    // a chunked body is cut off by the limit as it arrives.
    if declared_length(&parts.headers).is_some_and(|length| length > MAX_BODY_BYTES as u64) {
        return closing(status(StatusCode::PAYLOAD_TOO_LARGE));
    }
    let collected = tokio::time::timeout(body_read, Limited::new(body, MAX_BODY_BYTES).collect());
    let body: Bytes = match collected.await {
        Ok(Ok(collected)) => collected.to_bytes(),
        Ok(Err(error)) if error.is::<http_body_util::LengthLimitError>() => {
            return closing(status(StatusCode::PAYLOAD_TOO_LARGE));
        }
        Ok(Err(_)) => return closing(status(StatusCode::BAD_REQUEST)),
        Err(_) => return closing(status(StatusCode::REQUEST_TIMEOUT)),
    };
    respond(handler, &caller, &body).await
}
