//! The loopback listener: bound synchronously so the address is known before
//! any attachment opens, served on the async runtime, and closed in one step
//! that drops every open connection with its in-flight call.
//!
//! A hostile local client, such as another process without a valid
//! credential, cannot keep the app's agents out: connections are capped,
//! refusals close the connection, the body is read only after the credential
//! is admitted, and when every slot is taken a new connection closes the
//! oldest one that has never presented an admitted credential. What remains:
//! holders of a live credential (the app's own agents) can still fill every
//! slot, and a flood of new connections can close an agent's connection
//! before its first request arrives, which a loopback agent sends at once.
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
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::{Semaphore, watch};
use tokio::task::{AbortHandle, JoinSet};

/// How long the accept loop waits after a failed accept, such as when the
/// process is out of file descriptors, before trying again.
const ACCEPT_RETRY: Duration = Duration::from_millis(100);

/// The endpoint's resource bounds.
#[derive(Clone, Copy, Debug)]
pub struct EndpointLimits {
    /// Open connections at once. A new client takes the slot of the oldest
    /// connection that never presented an admitted credential; while every
    /// slot holds an admitted one, further clients wait in the listen backlog
    /// until a slot frees. Each connection serves one request at a time, so
    /// this also bounds the calls in flight to the engine.
    pub connections: usize,
    /// How long a client may take to send a request's headers. It also ends
    /// a kept-alive connection that sends no next request in that time.
    pub header_read: Duration,
    /// How long an admitted client may take to send a request's body.
    pub body_read: Duration,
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
        }
    }
}

/// An open connection, in the order it was accepted.
struct OpenConnection {
    /// Set once a request on it presented a credential the handler accepts.
    admitted: Arc<AtomicBool>,
    task: AbortHandle,
}

pub struct AgentEndpoint {
    url: String,
    port: u16,
    limits: EndpointLimits,
    listener: Mutex<Option<StdListener>>,
    closed: watch::Sender<bool>,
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
        })
    }

    pub fn url(&self) -> &str {
        &self.url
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
            open.retain(|connection| !connection.task.is_finished());
            let slot = match slots.clone().try_acquire_owned() {
                Ok(slot) => slot,
                Err(_) => {
                    // A client that never presented an admitted credential
                    // gives its slot to the new one, oldest first, so such
                    // clients cannot keep the app's agents waiting.
                    if let Some(index) = open
                        .iter()
                        .position(|connection| !connection.admitted.load(Ordering::Acquire))
                    {
                        open.remove(index)
                            .expect("a listed connection")
                            .task
                            .abort();
                    }
                    tokio::select! {
                        _ = closed.changed() => continue,
                        slot = slots.clone().acquire_owned() => {
                            slot.expect("the slots are never closed")
                        }
                    }
                }
            };
            let handler = handler.clone();
            let (port, limits) = (self.port, self.limits);
            let admitted = Arc::new(AtomicBool::new(false));
            let marked = admitted.clone();
            let task = connections.spawn(async move {
                let _slot = slot;
                let service = service_fn(move |request| {
                    let handler = handler.clone();
                    let admitted = marked.clone();
                    async move {
                        Ok::<_, Infallible>(
                            answer(
                                request,
                                &*handler,
                                client,
                                port,
                                limits.body_read,
                                &admitted,
                            )
                            .await,
                        )
                    }
                });
                let _ = http1::Builder::new()
                    .timer(TokioTimer::new())
                    .header_read_timeout(limits.header_read)
                    .serve_connection(TokioIo::new(stream), service)
                    .await;
            });
            open.push_back(OpenConnection { admitted, task });
        }
        drop(listener);
        connections.shutdown().await;
        Ok(())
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
    admitted: &AtomicBool,
) -> Reply {
    let (parts, body) = request.into_parts();
    if let Some(refused) = refusal(&parts.method, parts.uri.path(), &parts.headers, port) {
        return closing(refused);
    }
    // Accepted before a byte of the body is read, let alone parsed.
    let Some(token) = bearer(&parts.headers) else {
        return closing(unauthorized());
    };
    let Some(caller) = handler.accept(token, client).await else {
        return closing(unauthorized());
    };
    admitted.store(true, Ordering::Release);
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
