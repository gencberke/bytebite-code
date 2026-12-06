//! The loopback listener: bound synchronously so the address is known before
//! any attachment opens, served on the async runtime, and closed in one step
//! that drops every open connection with its in-flight call.
use crate::AgentCallHandler;
use crate::mcp_protocol::respond;
use crate::request_checks::{MAX_BODY_BYTES, Reply, bearer, refusal, status, unauthorized};
use bytes::Bytes;
use http_body_util::{BodyExt, Limited};
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use std::convert::Infallible;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpListener as StdListener};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::task::JoinSet;

/// How long a client may take to send a request's headers.
const HEADER_READ_LIMIT: Duration = Duration::from_secs(10);

pub struct AgentEndpoint {
    url: String,
    port: u16,
    listener: Mutex<Option<StdListener>>,
    closed: watch::Sender<bool>,
}

impl AgentEndpoint {
    /// Bind `127.0.0.1` on a port the OS chooses. Nothing is served until
    /// [`serve`](Self::serve) runs.
    pub fn bind() -> io::Result<Self> {
        let listener = StdListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        Ok(Self {
            url: format!("http://127.0.0.1:{port}/mcp"),
            port,
            listener: Mutex::new(Some(listener)),
            closed: watch::channel(false).0,
        })
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    /// Accept and answer requests until [`close`](Self::close). Serves once;
    /// a second call, or one after close, returns at once.
    pub async fn serve(&self, handler: Arc<dyn AgentCallHandler>) -> io::Result<()> {
        let Some(listener) = self
            .listener
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
        else {
            return Ok(());
        };
        let listener = TcpListener::from_std(listener)?;
        let mut closed = self.closed.subscribe();
        let mut connections = JoinSet::new();
        loop {
            if *closed.borrow_and_update() {
                break;
            }
            tokio::select! {
                _ = closed.changed() => {}
                accepted = listener.accept() => {
                    let Ok((stream, client)) = accepted else { continue };
                    let handler = handler.clone();
                    let port = self.port;
                    connections.spawn(async move {
                        let service = service_fn(move |request| {
                            let handler = handler.clone();
                            async move {
                                Ok::<_, Infallible>(answer(request, &*handler, client, port).await)
                            }
                        });
                        let _ = http1::Builder::new()
                            .timer(TokioTimer::new())
                            .header_read_timeout(HEADER_READ_LIMIT)
                            .serve_connection(TokioIo::new(stream), service)
                            .await;
                    });
                }
                // Reap finished connections so the set does not grow.
                Some(_) = connections.join_next(), if !connections.is_empty() => {}
            }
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

async fn answer(
    request: Request<Incoming>,
    handler: &dyn AgentCallHandler,
    client: SocketAddr,
    port: u16,
) -> Reply {
    let (parts, body) = request.into_parts();
    if let Some(refused) = refusal(&parts.method, parts.uri.path(), &parts.headers, port) {
        return refused;
    }
    let Some(token) = bearer(&parts.headers) else {
        return unauthorized();
    };
    let body: Bytes = match Limited::new(body, MAX_BODY_BYTES).collect().await {
        Ok(collected) => collected.to_bytes(),
        Err(error) if error.is::<http_body_util::LengthLimitError>() => {
            return status(StatusCode::PAYLOAD_TOO_LARGE);
        }
        Err(_) => return status(StatusCode::BAD_REQUEST),
    };
    respond(handler, token, client, &body).await
}
