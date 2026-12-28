//! No local PTY or credentials. Every operation passes through the same
//! restricted client and grant as the remote Session reader.
use super::*;
use std::{
    collections::HashSet,
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

// A new panel may be mounted before the previous one's detach is acknowledged.
// Do not attach on the same route until that old writer has drained and detached.
type Identity = (Peer, String);
static CLAIMS: LazyLock<Mutex<HashSet<Identity>>> = LazyLock::new(Default::default);

pub(super) struct Claim(Identity);

impl Claim {
    pub fn take(peer: &Peer, session: &str) -> Result<Self, String> {
        let key = (peer.clone(), session.to_owned());
        if CLAIMS
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(key.clone())
        {
            Ok(Self(key))
        } else {
            Err("The previous terminal connection is still closing. Refresh and try again.".into())
        }
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        CLAIMS
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(&self.0);
    }
}

#[derive(Clone)]
pub(super) struct Route {
    pub remote: Remote,
    pub peer: Peer,
    pub session: String,
}

impl Route {
    async fn call(&self, call: Call) -> Result<Reply, String> {
        if !self.peer.permits(RemoteScope::Terminal)
            || call.scope() != RemoteScope::Terminal
            || call.session_id() != self.session
        {
            return Err("Terminal access is unavailable.".into());
        }
        self.remote.terminal(&self.peer, call).await
    }

    pub async fn list(&self) -> Result<Vec<RemoteIoActivity>, String> {
        let Reply::Terminals { items } = self
            .call(Call::TerminalList {
                session_id: self.session.clone(),
            })
            .await?
        else {
            return Err(INVALID.into());
        };
        let mut ids = HashSet::new();
        if items.len() > 8
            || items.iter().any(|item| {
                item.session_id != self.session
                    || item.kind != "terminal"
                    || item.id.is_empty()
                    || item.id.len() > 256
                    || !ids.insert(&item.id)
                    || item.label.len() > 96
                    || item.label.chars().any(char::is_control)
            })
        {
            return Err(INVALID.into());
        }
        Ok(items)
    }

    pub async fn connect(
        self,
        claim: Claim,
        existing: Option<String>,
        label: String,
    ) -> Result<Lease, String> {
        let session_id = self.session.clone();
        let call = match &existing {
            Some(id) => Call::TerminalAttach {
                session_id,
                terminal_id: id.clone(),
            },
            None => Call::TerminalOpen {
                session_id,
                label,
                cols: 80,
                rows: 24,
            },
        };
        let Reply::Terminal { terminal_id } = self.call(call).await? else {
            return Err(INVALID.into());
        };
        if terminal_id.is_empty()
            || terminal_id.len() > 256
            || existing.as_ref().is_some_and(|id| *id != terminal_id)
        {
            return Err(INVALID.into());
        }
        Ok(Lease {
            target: Arc::new(Target {
                route: self,
                id: terminal_id,
                live: AtomicBool::new(true),
                writes: Default::default(),
            }),
            claim: Some(claim),
            runtime: tokio::runtime::Handle::current(),
        })
    }
}

pub(super) struct Lease {
    pub target: Arc<Target>,
    claim: Option<Claim>,
    runtime: tokio::runtime::Handle,
}

impl Lease {
    pub fn stop_input(&self) {
        self.target.live.store(false, Ordering::Release);
    }

    pub async fn leave(mut self, close: bool) -> Result<(), String> {
        let result = self.target.release(close).await;
        if result.is_ok() {
            self.claim.take();
        }
        result
    }
}

// Covers a late Open or Attach reply, a destroyed view and a dropped GPUI task.
// A failed close must never cause an automatic second attempt at termination.
impl Drop for Lease {
    fn drop(&mut self) {
        let Some(claim) = self.claim.take() else {
            return;
        };
        self.stop_input();
        let target = self.target.clone();
        self.runtime.spawn(async move {
            let _ = target.release(false).await;
            drop(claim);
        });
    }
}

pub(super) struct Target {
    route: Route,
    id: String,
    live: AtomicBool,
    writes: tokio::sync::Mutex<()>,
}

pub(super) struct Output {
    pub offset: u64,
    pub next: u64,
    pub bytes: Vec<u8>,
    pub gap: bool,
    pub exited: bool,
}

impl Target {
    async fn ack(&self, call: Call) -> Result<(), String> {
        match self.route.call(call).await? {
            Reply::Ok {} => Ok(()),
            _ => Err(INVALID.into()),
        }
    }

    fn check(&self) -> Result<(), String> {
        self.live
            .load(Ordering::Acquire)
            .then_some(())
            .ok_or_else(|| "Shell detached.".into())
    }

    async fn release(&self, close: bool) -> Result<(), String> {
        let _guard = self.writes.lock().await;
        let session_id = self.route.session.clone();
        let terminal_id = self.id.clone();
        self.ack(if close {
            Call::TerminalClose {
                session_id,
                terminal_id,
            }
        } else {
            Call::TerminalDetach {
                session_id,
                terminal_id,
            }
        })
        .await
    }

    // Revoke queued writes before releasing the lock. A waiting resize or
    // keypress can run before the UI receives the first failed acknowledgement.
    async fn write(&self, call: Call) -> Result<(), String> {
        let _guard = self.writes.lock().await;
        self.check()?;
        let result = self.ack(call).await;
        if result.is_err() {
            self.live.store(false, Ordering::Release);
        }
        result
    }

    pub async fn input(&self, bytes: Vec<u8>) -> Result<(), String> {
        if bytes.is_empty() || bytes.len() > INPUT {
            return Err("Invalid terminal input size.".into());
        }
        self.write(Call::TerminalInput {
            session_id: self.route.session.clone(),
            terminal_id: self.id.clone(),
            data: STANDARD.encode(bytes),
        })
        .await
    }

    pub async fn resize(&self, (cols, rows): (u16, u16)) -> Result<(), String> {
        self.write(Call::TerminalResize {
            session_id: self.route.session.clone(),
            terminal_id: self.id.clone(),
            cols,
            rows,
        })
        .await
    }

    pub async fn read(&self, requested: u64, wait: bool) -> Result<Output, String> {
        self.check()?;
        let result = self.read_output(requested, wait).await;
        if !matches!(&result,Ok(output) if !output.exited) {
            self.live.store(false, Ordering::Release);
        }
        result
    }

    async fn read_output(&self, requested: u64, wait: bool) -> Result<Output, String> {
        let reply = self
            .route
            .call(Call::TerminalRead {
                session_id: self.route.session.clone(),
                terminal_id: self.id.clone(),
                offset: requested,
                wait: Some(wait),
            })
            .await?;
        let Reply::Output {
            offset,
            next_offset,
            data,
            gap,
            exited,
        } = reply
        else {
            return Err(INVALID.into());
        };
        if offset < requested || (offset != requested) != gap || data.len() > OUTPUT.div_ceil(3) * 4
        {
            return Err(INVALID.into());
        }
        let bytes = STANDARD.decode(data).map_err(|_| INVALID)?;
        if bytes.len() > OUTPUT || offset.checked_add(bytes.len() as u64) != Some(next_offset) {
            return Err(INVALID.into());
        }
        Ok(Output {
            offset,
            next: next_offset,
            bytes,
            gap,
            exited,
        })
    }
}
