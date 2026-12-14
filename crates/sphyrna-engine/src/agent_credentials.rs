//! Credentials for the agent endpoint (GEN-300). One credential belongs to one
//! attachment: it is issued where the attachment opens and its registration
//! lives on the attachment record, so it ends on every path that ends the
//! attachment. Only the token's SHA-256 is kept, in an index with its own
//! lock so a call never waits on the engine lock to learn who is calling.
//!
//! A credential is accepted only on a connection held by its runtime's root
//! process, which the adapter names on the grant before the credential
//! reaches the provider. The check reads that process's sockets once per
//! request, at the endpoint's gate, with no lock held and off the async
//! worker threads: a connection's client address can be reused by another
//! process once it closes, so a verdict is never cached by it. The answer to
//! the same request only checks that the credential is still live.
//!
//! Lock order: the engine lock may be held while the index lock is taken
//! (issuing, and dropping a registration with its attachment), never the
//! reverse.
use base64::Engine as _;
use sha2::{Digest, Sha256};
use sphyrna_provider::{
    AGENT_TOKEN_PREFIX as TOKEN_PREFIX, AgentEndpointGrant, CredentialOrigin, RootProcess,
    RuntimeGeneration, agent_endpoint::AGENT_TOKEN_BODY_LEN as TOKEN_BODY_LEN,
};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, MutexGuard};

pub(super) type TokenHash = [u8; 32];

/// Who a credential speaks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CallerScope {
    pub(super) session_id: String,
    pub(super) provider_instance: String,
    pub(super) generation: RuntimeGeneration,
}

struct Entry {
    scope: CallerScope,
    origin: CredentialOrigin,
    /// Whether a refusal for its origin has been logged; one entry tells the
    /// user, and a client retrying with it cannot push the rest out of the log.
    refusal_logged: bool,
}

/// Where the bound endpoint listens.
struct Endpoint {
    url: String,
    /// The remote end of every connection a provider opens to it.
    address: SocketAddr,
}

#[derive(Default)]
struct Index {
    endpoint: Option<Endpoint>,
    /// Set when Quit begins; nothing is issued or accepted afterwards.
    closed: bool,
    entries: HashMap<TokenHash, Entry>,
}

/// The index, and whether Quit has closed it, for calls that wait.
#[derive(Default)]
pub(super) struct CredentialIndex(Mutex<Index>, tokio::sync::watch::Sender<bool>);

impl CredentialIndex {
    fn lock(&self) -> MutexGuard<'_, Index> {
        // The index holds no invariant a panic could break halfway.
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// `url` is the endpoint's `http://127.0.0.1:<port>/mcp`; an address
    /// that does not parse leaves the endpoint unset, so nothing is issued.
    pub(super) fn set_endpoint(&self, url: String) {
        let Some(address) = listening_address(&url) else {
            return;
        };
        let mut index = self.lock();
        if !index.closed {
            index.endpoint = Some(Endpoint { url, address });
        }
    }

    /// A credential for an attachment that is opening, or `None` when the
    /// endpoint is not running.
    pub(super) fn issue(
        self: &Arc<Self>,
        scope: CallerScope,
    ) -> Option<(AgentEndpointGrant, CredentialRegistration)> {
        let token = new_token()?;
        let hash = hash(&token);
        let mut index = self.lock();
        if index.closed {
            return None;
        }
        let url = index.endpoint.as_ref()?.url.clone();
        let origin = CredentialOrigin::default();
        index.entries.insert(
            hash,
            Entry {
                scope,
                origin: origin.clone(),
                refusal_logged: false,
            },
        );
        drop(index);
        Some((
            AgentEndpointGrant {
                url,
                authorization: format!("Bearer {token}"),
                origin,
                introduction: String::new(),
            },
            CredentialRegistration {
                index: Arc::downgrade(self),
                hash,
            },
        ))
    }

    /// A presented token that is live and bound to its runtime's root
    /// process, before its connection is checked. Cheap: no system call.
    pub(super) fn candidate(&self, token: &str) -> Option<Candidate> {
        if !well_formed(token) {
            return None;
        }
        let hash = hash(token);
        let index = self.lock();
        let entry = index.entries.get(&hash)?;
        Some(Candidate {
            hash,
            scope: entry.scope.clone(),
            origin: entry.origin.root_process()?,
            server: index.endpoint.as_ref()?.address,
        })
    }

    /// Whether the credential with this hash has been neither revoked nor
    /// withdrawn by its adapter, also after the gate accepted it.
    pub(super) fn is_live(&self, hash: &TokenHash) -> bool {
        let index = self.lock();
        !index.closed
            && index
                .entries
                .get(hash)
                .is_some_and(|entry| entry.origin.root_process().is_some())
    }

    /// The scope a token presented on the connection from `client` speaks
    /// for: it is live, and its runtime's root process holds that connection.
    // Only the connection-owner tests call it; that seam is macOS-only until W2.
    #[cfg(all(test, target_os = "macos"))]
    pub(super) fn resolve(&self, token: &str, client: SocketAddr) -> Option<CallerScope> {
        self.candidate(token)?
            .accept(client)
            .map(|accepted| accepted.scope)
    }

    /// Whether this is the first refusal of the live credential with this
    /// hash for its origin, marking it so the next one is not.
    pub(super) fn first_origin_refusal(&self, hash: &TokenHash) -> bool {
        self.lock()
            .entries
            .get_mut(hash)
            .is_some_and(|entry| !std::mem::replace(&mut entry.refusal_logged, true))
    }

    /// Quit: revoke every credential and issue no more.
    pub(super) fn close(&self) {
        let mut index = self.lock();
        index.closed = true;
        index.endpoint = None;
        index.entries.clear();
        self.1.send_replace(true);
    }

    /// Whether Quit has closed the index; a call that waits ends with it.
    pub(super) fn closing(&self) -> tokio::sync::watch::Receiver<bool> {
        self.1.subscribe()
    }

    #[cfg(test)]
    pub(super) fn live_credentials(&self) -> usize {
        self.lock().entries.len()
    }
}

/// A live credential whose connection is still to be checked.
pub(super) struct Candidate {
    hash: TokenHash,
    scope: CallerScope,
    origin: RootProcess,
    server: SocketAddr,
}

impl Candidate {
    pub(super) fn hash(&self) -> TokenHash {
        self.hash
    }

    /// Accept the credential if its runtime's root process holds the
    /// connection from `client`. This reads that process's sockets, a
    /// handful of blocking system calls: never call it on an async worker.
    pub(super) fn accept(self, client: SocketAddr) -> Option<AcceptedCredential> {
        sphyrna_runtime::holds_connection(self.origin, client, self.server).then_some(
            AcceptedCredential {
                scope: self.scope,
                hash: self.hash,
            },
        )
    }
}

/// A credential the endpoint's gate accepted for one request: who it speaks
/// for, and how the answer to that request finds it still live.
pub struct AcceptedCredential {
    pub(super) scope: CallerScope,
    pub(super) hash: TokenHash,
}

/// Held by the attachment record. Dropping it revokes the credential.
pub(super) struct CredentialRegistration {
    index: std::sync::Weak<CredentialIndex>,
    hash: TokenHash,
}

impl Drop for CredentialRegistration {
    fn drop(&mut self) {
        if let Some(index) = self.index.upgrade() {
            index.lock().entries.remove(&self.hash);
        }
    }
}

impl std::fmt::Debug for CredentialRegistration {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("CredentialRegistration")
    }
}

fn new_token() -> Option<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).ok()?;
    Some(format!(
        "{TOKEN_PREFIX}{}",
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
    ))
}

fn listening_address(url: &str) -> Option<SocketAddr> {
    url.strip_prefix("http://")?.split_once('/')?.0.parse().ok()
}

fn well_formed(token: &str) -> bool {
    token.strip_prefix(TOKEN_PREFIX).is_some_and(|body| {
        body.len() == TOKEN_BODY_LEN
            && body
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    })
}

fn hash(token: &str) -> TokenHash {
    Sha256::digest(token.as_bytes()).into()
}

/// A stand-in for the endpoint's listener in tests: connections to it come
/// from this test process, which plays the runtime's root process.
#[cfg(test)]
// Off macOS only `url` is read; the listener still holds its port.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(super) struct TestEndpoint {
    listener: std::net::TcpListener,
    pub(super) url: String,
    open: Mutex<Vec<(std::net::TcpStream, std::net::TcpStream)>>,
}

#[cfg(test)]
impl TestEndpoint {
    pub(super) fn bind() -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/mcp", listener.local_addr().unwrap());
        Self {
            listener,
            url,
            open: Mutex::default(),
        }
    }

    /// The client address of a new connection this process holds open.
    // Only for the connection-owner tests, which are macOS-only until its Windows seam (W2).
    #[cfg(target_os = "macos")]
    pub(super) fn connect(&self) -> SocketAddr {
        let stream = std::net::TcpStream::connect(self.listener.local_addr().unwrap()).unwrap();
        let (accepted, client) = self.listener.accept().unwrap();
        self.open.lock().unwrap().push((stream, accepted));
        client
    }

    /// The client address of a connection a process outside this one's
    /// tree holds open, and that process, which ends when the returned guard
    /// drops. A shell that exits at once starts it, so launchd adopts it.
    // Only for tests of the connection owner, which is macOS-only until its
    // Windows seam (W2); started through `/bin/sh` and `/usr/bin/nc`.
    #[cfg(target_os = "macos")]
    pub(super) fn connect_from_another_process(&self) -> (SocketAddr, OtherProcess) {
        let port = self.listener.local_addr().unwrap().port();
        let output = std::process::Command::new("/bin/sh")
            .args([
                "-c",
                &format!("/usr/bin/nc -d 127.0.0.1 {port} >/dev/null 2>&1 & echo $!"),
            ])
            .output()
            .unwrap();
        let pid = String::from_utf8(output.stdout)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let (accepted, client) = self.listener.accept().unwrap();
        (
            client,
            OtherProcess {
                pid,
                _connection: accepted,
            },
        )
    }

    /// The client address of a connection a child of this process holds
    /// open, as a provider behind a wrapper holds its own, that child and
    /// the accepted end.
    // Only for tests of the connection owner, which is macOS-only until its
    // Windows seam (W2); started through `/bin/sh` and `/usr/bin/nc`.
    #[cfg(target_os = "macos")]
    pub(super) fn connect_from_a_child_process(
        &self,
    ) -> (SocketAddr, std::process::Child, std::net::TcpStream) {
        let port = self.listener.local_addr().unwrap().port().to_string();
        let child = std::process::Command::new("/usr/bin/nc")
            .args(["-d", "127.0.0.1", &port])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let (accepted, client) = self.listener.accept().unwrap();
        (client, child, accepted)
    }
}

#[cfg(all(test, target_os = "macos"))]
pub(super) struct OtherProcess {
    pid: u32,
    /// The accepted end, held open until the process ends.
    _connection: std::net::TcpStream,
}

#[cfg(all(test, target_os = "macos"))]
impl OtherProcess {
    pub(super) fn process(&self) -> sphyrna_provider::RootProcess {
        sphyrna_runtime::running_process(self.pid).unwrap()
    }
}

#[cfg(all(test, target_os = "macos"))]
impl Drop for OtherProcess {
    fn drop(&mut self) {
        unsafe { libc::kill(self.pid as i32, libc::SIGKILL) };
    }
}

#[cfg(test)]
pub(super) fn this_process() -> sphyrna_provider::RootProcess {
    sphyrna_runtime::running_process(std::process::id()).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scope(session: &str) -> CallerScope {
        CallerScope {
            session_id: session.into(),
            provider_instance: "default".into(),
            generation: RuntimeGeneration::next(),
        }
    }

    fn token(grant: &AgentEndpointGrant) -> &str {
        grant.authorization.strip_prefix("Bearer ").unwrap()
    }

    // Only for the connection-owner tests, which are macOS-only until its Windows seam (W2).
    #[cfg(target_os = "macos")]
    fn issued(
        index: &Arc<CredentialIndex>,
        session: &str,
    ) -> (AgentEndpointGrant, CredentialRegistration) {
        let (grant, registration) = index.issue(scope(session)).unwrap();
        grant.origin.bind(this_process());
        (grant, registration)
    }

    // Needs the connection owner, which is macOS-only until its Windows seam (W2).
    #[cfg(target_os = "macos")]
    #[test]
    fn nothing_is_issued_before_the_endpoint_runs_or_after_quit() {
        let endpoint = TestEndpoint::bind();
        let index = Arc::new(CredentialIndex::default());
        assert!(index.issue(scope("a")).is_none());
        index.set_endpoint("not an address".into());
        assert!(index.issue(scope("a")).is_none());
        index.set_endpoint(endpoint.url.clone());
        let (grant, _registration) = issued(&index, "a");
        assert!(index.resolve(token(&grant), endpoint.connect()).is_some());
        index.close();
        assert!(index.resolve(token(&grant), endpoint.connect()).is_none());
        assert!(index.issue(scope("b")).is_none());
        index.set_endpoint(endpoint.url.clone());
        assert!(index.issue(scope("b")).is_none());
    }

    // Needs the connection owner, which is macOS-only until its Windows seam (W2).
    #[cfg(target_os = "macos")]
    #[test]
    fn a_token_resolves_to_its_own_scope_until_its_registration_drops() {
        let endpoint = TestEndpoint::bind();
        let client = endpoint.connect();
        let index = Arc::new(CredentialIndex::default());
        index.set_endpoint(endpoint.url.clone());
        let (first, first_registration) = issued(&index, "a");
        let (second, _second_registration) = issued(&index, "b");
        assert_ne!(first.authorization, second.authorization);
        assert!(token(&first).starts_with(TOKEN_PREFIX));
        assert_eq!(token(&first).len(), TOKEN_PREFIX.len() + TOKEN_BODY_LEN);
        assert_eq!(
            index.resolve(token(&first), client).unwrap().session_id,
            "a"
        );
        assert_eq!(
            index.resolve(token(&second), client).unwrap().session_id,
            "b"
        );
        drop(first_registration);
        assert!(index.resolve(token(&first), client).is_none());
        assert_eq!(
            index.resolve(token(&second), client).unwrap().session_id,
            "b"
        );
        assert!(index.resolve("bbc_short", client).is_none());
        assert!(index.resolve("", client).is_none());
    }

    // Needs the connection owner, which is macOS-only until its Windows seam (W2).
    #[cfg(target_os = "macos")]
    #[test]
    fn a_token_is_accepted_only_from_its_runtime_root_process_or_below_it() {
        let endpoint = TestEndpoint::bind();
        let index = Arc::new(CredentialIndex::default());
        index.set_endpoint(endpoint.url.clone());
        let (grant, _registration) = index.issue(scope("a")).unwrap();
        let own = endpoint.connect();
        // Not yet bound to a process: refused even from the right one.
        assert!(index.resolve(token(&grant), own).is_none());
        grant.origin.bind(this_process());
        assert_eq!(index.resolve(token(&grant), own).unwrap().session_id, "a");
        // Presented on a connection another process holds: refused.
        let (foreign, other) = endpoint.connect_from_another_process();
        assert!(index.resolve(token(&grant), foreign).is_none());
        // One a process below the root holds, as behind a wrapper: accepted.
        let (below, mut child, _accepted) = endpoint.connect_from_a_child_process();
        assert_eq!(index.resolve(token(&grant), below).unwrap().session_id, "a");
        child.kill().unwrap();
        child.wait().unwrap();
        // A connection nobody holds any more.
        let (closed, gone) = endpoint.connect_from_another_process();
        drop(gone);
        assert!(index.resolve(token(&grant), closed).is_none());

        // Bound to the other process, its connection is the accepted one.
        let (theirs, _registration) = index.issue(scope("b")).unwrap();
        theirs.origin.bind(other.process());
        assert_eq!(
            index.resolve(token(&theirs), foreign).unwrap().session_id,
            "b"
        );
        assert!(index.resolve(token(&theirs), own).is_none());
        // Withdrawn by the adapter when the provider refused its entry.
        theirs.origin.withdraw();
        assert!(index.resolve(token(&theirs), foreign).is_none());
    }

    #[test]
    fn the_grant_hides_its_credential_from_debug_output() {
        let endpoint = TestEndpoint::bind();
        let index = Arc::new(CredentialIndex::default());
        index.set_endpoint(endpoint.url.clone());
        let (grant, registration) = index.issue(scope("a")).unwrap();
        let printed = format!("{grant:?} {registration:?}");
        assert!(!printed.contains(token(&grant)), "{printed}");
    }
}
