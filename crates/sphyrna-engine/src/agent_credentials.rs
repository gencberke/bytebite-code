//! Credentials for the agent endpoint (GEN-300). One credential belongs to one
//! attachment: it is issued where the attachment opens and its registration
//! lives on the attachment record, so it ends on every path that ends the
//! attachment. Only the token's SHA-256 is kept, in an index with its own
//! lock so a call never waits on the engine lock to learn who is calling.
//!
//! Lock order: the engine lock may be held while the index lock is taken
//! (issuing, and dropping a registration with its attachment), never the
//! reverse.
use base64::Engine as _;
use sha2::{Digest, Sha256};
use sphyrna_provider::{AGENT_TOKEN_PREFIX as TOKEN_PREFIX, AgentEndpointGrant, RuntimeGeneration};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

/// 32 random bytes in unpadded base64url.
const TOKEN_BODY_LEN: usize = 43;

type TokenHash = [u8; 32];

/// Who a credential speaks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CallerScope {
    pub(super) session_id: String,
    pub(super) provider_instance: String,
    pub(super) generation: RuntimeGeneration,
}

#[derive(Default)]
struct Index {
    /// The endpoint's address once the host has bound it.
    url: Option<String>,
    /// Set when Quit begins; nothing is issued or accepted afterwards.
    closed: bool,
    entries: HashMap<TokenHash, CallerScope>,
}

#[derive(Default)]
pub(super) struct CredentialIndex(Mutex<Index>);

impl CredentialIndex {
    fn lock(&self) -> MutexGuard<'_, Index> {
        // The index holds no invariant a panic could break halfway.
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(super) fn set_endpoint(&self, url: String) {
        let mut index = self.lock();
        if !index.closed {
            index.url = Some(url);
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
        let url = index.url.clone()?;
        index.entries.insert(hash, scope);
        drop(index);
        Some((
            AgentEndpointGrant {
                url,
                authorization: format!("Bearer {token}"),
            },
            CredentialRegistration {
                index: Arc::downgrade(self),
                hash,
            },
        ))
    }

    /// The scope a presented token speaks for, if it is live.
    pub(super) fn resolve(&self, token: &str) -> Option<CallerScope> {
        if !well_formed(token) {
            return None;
        }
        let hash = hash(token);
        self.lock().entries.get(&hash).cloned()
    }

    /// Quit: revoke every credential and issue no more.
    pub(super) fn close(&self) {
        let mut index = self.lock();
        index.closed = true;
        index.url = None;
        index.entries.clear();
    }

    #[cfg(test)]
    pub(super) fn live_credentials(&self) -> usize {
        self.lock().entries.len()
    }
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

    #[test]
    fn nothing_is_issued_before_the_endpoint_runs_or_after_quit() {
        let index = Arc::new(CredentialIndex::default());
        assert!(index.issue(scope("a")).is_none());
        index.set_endpoint("http://127.0.0.1:1/mcp".into());
        let (grant, _registration) = index.issue(scope("a")).unwrap();
        index.close();
        assert!(index.resolve(token(&grant)).is_none());
        assert!(index.issue(scope("b")).is_none());
        index.set_endpoint("http://127.0.0.1:2/mcp".into());
        assert!(index.issue(scope("b")).is_none());
    }

    #[test]
    fn a_token_resolves_to_its_own_scope_until_its_registration_drops() {
        let index = Arc::new(CredentialIndex::default());
        index.set_endpoint("http://127.0.0.1:1/mcp".into());
        let (first, first_registration) = index.issue(scope("a")).unwrap();
        let (second, _second_registration) = index.issue(scope("b")).unwrap();
        assert_ne!(first.authorization, second.authorization);
        assert!(token(&first).starts_with(TOKEN_PREFIX));
        assert_eq!(token(&first).len(), TOKEN_PREFIX.len() + TOKEN_BODY_LEN);
        assert_eq!(index.resolve(token(&first)).unwrap().session_id, "a");
        assert_eq!(index.resolve(token(&second)).unwrap().session_id, "b");
        drop(first_registration);
        assert!(index.resolve(token(&first)).is_none());
        assert_eq!(index.resolve(token(&second)).unwrap().session_id, "b");
        assert!(index.resolve("bbc_short").is_none());
        assert!(index.resolve("").is_none());
    }

    #[test]
    fn the_grant_hides_its_credential_from_debug_output() {
        let index = Arc::new(CredentialIndex::default());
        index.set_endpoint("http://127.0.0.1:1/mcp".into());
        let (grant, registration) = index.issue(scope("a")).unwrap();
        let printed = format!("{grant:?} {registration:?}");
        assert!(!printed.contains(token(&grant)), "{printed}");
    }
}
