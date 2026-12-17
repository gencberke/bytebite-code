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
use bytebite_code_provider::{
    AGENT_TOKEN_PREFIX as TOKEN_PREFIX, AgentEndpointGrant, CredentialOrigin, RootProcess,
    RuntimeGeneration, agent_endpoint::AGENT_TOKEN_BODY_LEN as TOKEN_BODY_LEN,
};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, MutexGuard};

pub(super) type TokenHash = [u8; 32];

/// Who a credential speaks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CallerScope {
    /// Captured at the HTTP gate, before reading a potentially delayed request body.
    pub(super) progress_turn: Option<String>,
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
    #[cfg(test)]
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
        bytebite_code_runtime::holds_connection(self.origin, client, self.server).then_some(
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

impl CredentialRegistration {
    /// A warm attachment keeps its token. Already accepted requests keep their old Turn.
    pub(super) fn bind_turn(&self, turn_id: Option<&str>) {
        if let Some(index) = self.index.upgrade()
            && let Some(entry) = index.lock().entries.get_mut(&self.hash)
        {
            entry.scope.progress_turn = turn_id.map(str::to_owned);
        }
    }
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

    /// The next connection, within a limit: a holder that never connects
    /// fails its test here, not at the test run's own limit.
    fn accept(&self) -> (std::net::TcpStream, SocketAddr) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        self.listener.set_nonblocking(true).unwrap();
        let accepted = loop {
            match self.listener.accept() {
                Ok(accepted) => break accepted,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(std::time::Instant::now() < deadline, "no connection came");
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                Err(error) => panic!("{error}"),
            }
        };
        // An accepted end can inherit the listener's mode.
        self.listener.set_nonblocking(false).unwrap();
        accepted.0.set_nonblocking(false).unwrap();
        accepted
    }

    /// The client address of a new connection this process holds open.
    pub(super) fn connect(&self) -> SocketAddr {
        let stream = std::net::TcpStream::connect(self.listener.local_addr().unwrap()).unwrap();
        let (accepted, client) = self.accept();
        self.open.lock().unwrap().push((stream, accepted));
        client
    }

    /// The client address of a connection a process outside this one's
    /// tree holds open, and that process, which ends when the returned guard
    /// drops. A process that exits at once starts it, so it has no parent in
    /// this tree (on macOS launchd adopts it).
    pub(super) fn connect_from_another_process(&self) -> (SocketAddr, OtherProcess) {
        let mut starter = connection_holder(self.listener.local_addr().unwrap().port(), true);
        // The test harness prints its own text around the holder's, on the
        // same line. The output is not read to its end, which never comes
        // while the holder runs if it inherited the starter's output, so the
        // read is bounded.
        let output = starter.stdout.take().unwrap();
        let (sender, said) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let pid = std::io::BufRead::lines(std::io::BufReader::new(output))
                .map_while(Result::ok)
                .find_map(|line| line.rsplit_once("holder ")?.1.trim().parse::<u32>().ok());
            let _ = sender.send(pid);
        });
        let pid = said
            .recv_timeout(std::time::Duration::from_secs(10))
            .ok()
            .flatten()
            .expect("the holder's pid");
        let (accepted, client) = self.accept();
        // Taken first: waiting closes a child's input, which the holder shares.
        let input = starter.stdin.take();
        starter.wait().unwrap();
        (
            client,
            OtherProcess {
                pid,
                input,
                _connection: accepted,
            },
        )
    }

    /// The client address of a connection a child of this process holds
    /// open, as a provider behind a wrapper holds its own, that child and
    /// the accepted end.
    pub(super) fn connect_from_a_child_process(
        &self,
    ) -> (SocketAddr, std::process::Child, std::net::TcpStream) {
        let child = connection_holder(self.listener.local_addr().unwrap().port(), false);
        let (accepted, client) = self.accept();
        (client, child, accepted)
    }
}

/// Set on a run of this test binary that holds a connection to this port
/// instead of testing: see `holds_a_connection_for_another_test`.
#[cfg(test)]
const HOLDER_PORT: &str = "BYTEBITE_CODE_TEST_CONNECTION_HOLDER_PORT";
/// Set with `HOLDER_PORT` on a run that starts the holder and exits at once.
#[cfg(test)]
const HOLDER_DETACHED: &str = "BYTEBITE_CODE_TEST_CONNECTION_HOLDER_DETACHED";

/// This test binary run as a connection holder: a Rust child on every
/// platform, in place of a shell and `nc`. It holds its connection until its
/// input ends; started `detached`, it starts that holder with its own input
/// and output closed, prints `holder <pid>` and exits.
#[cfg(test)]
fn connection_holder(port: u16, detached: bool) -> std::process::Child {
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    command
        .args([
            "--exact",
            "agent_credentials::tests::holds_a_connection_for_another_test",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(HOLDER_PORT, port.to_string())
        .env_remove(HOLDER_DETACHED)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    if detached {
        command
            .env(HOLDER_DETACHED, "1")
            .stdout(std::process::Stdio::piped());
    }
    command.spawn().unwrap()
}

#[cfg(test)]
pub(super) struct OtherProcess {
    pid: u32,
    /// The holder's input; closing it ends the holder.
    input: Option<std::process::ChildStdin>,
    /// The accepted end, held open until the process ends.
    _connection: std::net::TcpStream,
}

#[cfg(test)]
impl OtherProcess {
    pub(super) fn process(&self) -> bytebite_code_provider::RootProcess {
        bytebite_code_runtime::running_process(self.pid).unwrap()
    }
}

#[cfg(test)]
impl Drop for OtherProcess {
    fn drop(&mut self) {
        self.input.take();
    }
}

#[cfg(test)]
pub(super) fn this_process() -> bytebite_code_provider::RootProcess {
    bytebite_code_runtime::running_process(std::process::id()).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scope(session: &str) -> CallerScope {
        CallerScope {
            progress_turn: Some("turn".into()),
            session_id: session.into(),
            provider_instance: "default".into(),
            generation: RuntimeGeneration::next(),
        }
    }

    fn token(grant: &AgentEndpointGrant) -> &str {
        grant.authorization.strip_prefix("Bearer ").unwrap()
    }

    fn issued(
        index: &Arc<CredentialIndex>,
        session: &str,
    ) -> (AgentEndpointGrant, CredentialRegistration) {
        let (grant, registration) = index.issue(scope(session)).unwrap();
        grant.origin.bind(this_process());
        (grant, registration)
    }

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

    /// Not a test: the connection holder other tests start, as a run of
    /// this binary (`connection_holder`). Run without its port, it does
    /// nothing.
    #[test]
    #[ignore = "a peer process other tests start"]
    fn holds_a_connection_for_another_test() {
        let Some(port) = std::env::var_os(HOLDER_PORT) else {
            return;
        };
        if std::env::var_os(HOLDER_DETACHED).is_some() {
            let mut command = std::process::Command::new(std::env::current_exe().unwrap());
            command
                .args(std::env::args_os().skip(1))
                .env_remove(HOLDER_DETACHED)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());
            // Left running on purpose: it ends when the shared input does.
            #[allow(clippy::zombie_processes)]
            let holder = command.spawn().unwrap();
            println!("holder {}", holder.id());
            return;
        }
        let port: u16 = port.to_str().unwrap().parse().unwrap();
        let _connection = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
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
