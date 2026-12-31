//! What an adapter carries for the agent endpoint (GEN-300): the address, one
//! attachment's credential, the process allowed to present it, and the
//! scrubbing every adapter applies to provider text so the credential never
//! leaves the adapter.
use memchr::memmem::Finder;
use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, OnceLock};

/// Every agent endpoint credential starts with this, so adapters can scrub
/// one from provider text and checks can search for one by pattern.
pub const AGENT_TOKEN_PREFIX: &str = "bbc_";

/// A credential's body: 32 random bytes in unpadded base64url.
pub const AGENT_TOKEN_BODY_LEN: usize = 43;

/// The name every adapter gives the endpoint in a provider's server
/// configuration; providers name its tools after it.
pub const AGENT_SERVER: &str = "bytebite-code";

/// The endpoint's tools, as its `tools/list` names them. An adapter lets a
/// call to exactly these run without a Request in every mode (GEN-300,
/// decision 1). Where an adapter matches names (Antigravity, Claude Code in
/// Plan), a tool the endpoint adds without a name here still asks, which
/// fails safe; Claude Code's allowed-tools rule elsewhere and Codex's approval
/// mode cover every tool of the server.
pub const AGENT_TOOLS: &[&str] = &[
    "capabilities",
    "read_session",
    "wait",
    "stop_session",
    "start_session",
    "send_message",
    "delegate",
    "task_status",
    "task_cancel",
    "task_answer",
    "task_wait",
    "update_progress",
    "extensions",
];

/// Whether `name` is one of the endpoint's tools as a provider spells a
/// server's tool: `prefix`, the server, `separator`, the tool.
pub fn is_agent_tool(name: &str, prefix: &str, separator: &str) -> bool {
    name.strip_prefix(prefix)
        .and_then(|rest| rest.strip_prefix(AGENT_SERVER))
        .and_then(|rest| rest.strip_prefix(separator))
        .is_some_and(|tool| AGENT_TOOLS.contains(&tool))
}

/// What replaces a credential in provider text.
const REDACTED: &[u8] = b"bbc_[redacted]";

/// A running process, named by its PID and the kernel's unique ID for it,
/// which a later process reusing the PID does not share.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RootProcess {
    pub pid: u32,
    pub unique_id: u64,
}

/// Where the endpoint accepts a credential from: the runtime's root process,
/// once the adapter names it. Every copy shares the one value, so the engine
/// keeps a copy with the credential's hash while the adapter holds the grant.
#[derive(Clone, Debug, Default)]
pub struct CredentialOrigin(Arc<OriginState>);

#[derive(Debug, Default)]
struct OriginState {
    root: OnceLock<RootProcess>,
    withdrawn: AtomicBool,
}

impl CredentialOrigin {
    /// Name the process that will connect with the credential. Only the
    /// first call counts: an attachment's root process does not change.
    pub fn bind(&self, process: RootProcess) {
        let _ = self.0.root.set(process);
    }

    /// The provider refused the server entry that carried the credential,
    /// and the attachment goes on without it: from now on no process is
    /// accepted with it, as if it were revoked.
    pub fn withdraw(&self) {
        self.0.withdrawn.store(true, Ordering::Release);
    }

    /// The process the credential is accepted from, or `None` before the
    /// adapter names it and after the adapter withdraws it.
    pub fn root_process(&self) -> Option<RootProcess> {
        if self.0.withdrawn.load(Ordering::Acquire) {
            return None;
        }
        self.0.root.get().copied()
    }
}

/// The agent endpoint's address and one attachment's credential, handed to the
/// provider when the attachment opens. The credential is the whole identity
/// of its Session, so it never appears in debug output.
///
/// The endpoint accepts the credential only on a connection held by the
/// runtime's root process. The adapter names that process through `origin`
/// before the credential reaches the provider; until then every request
/// presenting it is refused.
#[derive(Clone)]
pub struct AgentEndpointGrant {
    pub url: String,
    /// The `Authorization` header value: `Bearer <token>`.
    pub authorization: String,
    pub origin: CredentialOrigin,
    /// What this caller's agent is told about where it runs. The endpoint
    /// gives it as its `instructions`; an adapter whose provider does not
    /// read those passes it at launch.
    pub introduction: String,
}

impl std::fmt::Debug for AgentEndpointGrant {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AgentEndpointGrant")
            .field("url", &self.url)
            .field("authorization", &"[redacted]")
            .field("origin", &self.origin)
            .finish()
    }
}

/// `text` with every agent endpoint credential replaced by `bbc_[redacted]`.
/// A credential is the prefix followed by at least a full body of base64url
/// characters, so ordinary words that start with the prefix stay.
pub fn redact_agent_credentials(text: &str) -> Cow<'_, str> {
    match redact_agent_credential_bytes(text.as_bytes()) {
        Cow::Borrowed(_) => Cow::Borrowed(text),
        // Only ASCII runs were replaced with ASCII, so the text stays UTF-8.
        Cow::Owned(bytes) => Cow::Owned(String::from_utf8(bytes).expect("redaction keeps UTF-8")),
    }
}

/// [`redact_agent_credentials`] for raw provider output, such as a protocol
/// line before it is parsed.
pub fn redact_agent_credential_bytes(bytes: &[u8]) -> Cow<'_, [u8]> {
    // Every provider frame passes here, so the searcher is built once.
    static PREFIX: LazyLock<Finder> = LazyLock::new(|| Finder::new(AGENT_TOKEN_PREFIX));
    let mut redacted: Option<Vec<u8>> = None;
    let mut copied = 0;
    let mut search = 0;
    while let Some(found) = PREFIX.find(&bytes[search..]) {
        let start = search + found;
        let body = start + AGENT_TOKEN_PREFIX.len();
        let length = bytes[body..]
            .iter()
            .take_while(|byte| byte.is_ascii_alphanumeric() || **byte == b'-' || **byte == b'_')
            .count();
        if length >= AGENT_TOKEN_BODY_LEN {
            let output = redacted.get_or_insert_with(|| Vec::with_capacity(bytes.len()));
            output.extend_from_slice(&bytes[copied..start]);
            output.extend_from_slice(REDACTED);
            copied = body + length;
            search = copied;
        } else {
            search = body;
        }
    }
    match redacted {
        Some(mut output) => {
            output.extend_from_slice(&bytes[copied..]);
            Cow::Owned(output)
        }
        None => Cow::Borrowed(bytes),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_endpoints_own_tools_count_as_its_tools() {
        for tool in [
            "capabilities",
            "read_session",
            "wait",
            "stop_session",
            "start_session",
            "send_message",
            "delegate",
            "task_status",
            "task_cancel",
            "task_answer",
            "task_wait",
            "update_progress",
            "extensions",
        ] {
            assert!(is_agent_tool(
                &format!("mcp__bytebite-code__{tool}"),
                "mcp__",
                "__"
            ));
            assert!(is_agent_tool(
                &format!("mcp_bytebite-code_{tool}"),
                "mcp_",
                "_"
            ));
        }
        for other in [
            "mcp__bytebite-code-extra__capabilities",
            "mcp__other__capabilities",
            "mcp__bytebite-code__delete_everything",
            "mcp__bytebite-code__capabilities__",
            "capabilities",
        ] {
            assert!(!is_agent_tool(other, "mcp__", "__"), "{other}");
        }
    }

    fn token() -> String {
        format!(
            "{AGENT_TOKEN_PREFIX}{}-_0",
            "A".repeat(AGENT_TOKEN_BODY_LEN - 3)
        )
    }

    #[test]
    fn credentials_are_redacted_and_other_text_is_kept() {
        let token = token();
        let text = format!("Authorization: Bearer {token}\n{{\"h\":\"{token}\"}} bbc_news ü");
        assert_eq!(
            redact_agent_credentials(&text),
            "Authorization: Bearer bbc_[redacted]\n{\"h\":\"bbc_[redacted]\"} bbc_news ü"
        );
        assert!(matches!(
            redact_agent_credentials("bbc_short and bbc_"),
            Cow::Borrowed(_)
        ));
        // One short of a full body is not a credential.
        assert!(matches!(
            redact_agent_credentials(&token[..token.len() - 1]),
            Cow::Borrowed(_)
        ));
    }

    /// The scan before `memchr`, kept as the meaning redaction must keep.
    fn redacted_bytewise(bytes: &[u8]) -> Vec<u8> {
        let prefix = AGENT_TOKEN_PREFIX.as_bytes();
        let mut output = Vec::new();
        let mut at = 0;
        while at < bytes.len() {
            let body = at + prefix.len();
            let length = bytes[at..].starts_with(prefix).then(|| {
                bytes[body..]
                    .iter()
                    .take_while(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(byte))
                    .count()
            });
            match length {
                Some(length) if length >= AGENT_TOKEN_BODY_LEN => {
                    output.extend_from_slice(REDACTED);
                    at = body + length;
                }
                Some(_) => {
                    output.extend_from_slice(prefix);
                    at = body;
                }
                None => {
                    output.push(bytes[at]);
                    at += 1;
                }
            }
        }
        output
    }

    #[test]
    fn redaction_finds_exactly_what_a_bytewise_scan_finds() {
        let token = token();
        let parts = [
            "bbc_",
            "bb",
            "c_",
            "b",
            "\u{fc}",
            "\"",
            "-_",
            "A",
            &token,
            &token[..46],
        ];
        let mut state = 0x9e37_79b9_u32;
        let mut next = |limit: usize| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as usize % limit
        };
        for _ in 0..5_000 {
            let text: String = (0..next(12)).map(|_| parts[next(parts.len())]).collect();
            assert_eq!(
                redact_agent_credential_bytes(text.as_bytes()),
                redacted_bytewise(text.as_bytes()),
                "{text}"
            );
        }
    }

    #[test]
    fn every_copy_of_a_grant_sees_its_root_process_and_debug_hides_the_credential() {
        let token = token();
        let grant = AgentEndpointGrant {
            url: "http://127.0.0.1:1/mcp".into(),
            authorization: format!("Bearer {token}"),
            origin: CredentialOrigin::default(),
            introduction: String::new(),
        };
        let copy = grant.clone();
        assert_eq!(copy.origin.root_process(), None);
        let root = RootProcess {
            pid: 7,
            unique_id: 9,
        };
        grant.origin.bind(root);
        grant.origin.bind(RootProcess {
            pid: 8,
            unique_id: 10,
        });
        assert_eq!(copy.origin.root_process(), Some(root));
        assert!(!format!("{copy:?}").contains(&token));
        // A withdrawn credential names no process for any copy.
        grant.origin.withdraw();
        assert_eq!(copy.origin.root_process(), None);
    }
}
