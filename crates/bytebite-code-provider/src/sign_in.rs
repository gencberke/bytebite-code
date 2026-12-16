//! Signing a provider instance in with the provider's own CLI (GEN-223).
use crate::RuntimeRegistry;
use std::sync::Arc;
use tokio::sync::oneshot;

/// How a check failure begins when the provider's CLI reports no signed-in account. The
/// adapters word it so; the engine's local error log and the UI's provider status read it.
const SIGNED_OUT: [&str; 2] = ["Claude Code is not signed in;", "Codex is not signed in."];

/// Whether a check failure means the provider's CLI reports it is signed out (GEN-298).
pub fn reports_signed_out(error: &str) -> bool {
    SIGNED_OUT.iter().any(|start| error.starts_with(start))
}

/// One sign-in run in the instance's configuration directory. The CLI opens the browser itself;
/// `on_url` receives a sign-in address the user can open again if the browser did not open.
pub struct SignInRequest {
    /// Pre-fills the provider's sign-in page, where the provider supports it.
    pub email: Option<String>,
    pub registry: Option<Arc<dyn RuntimeRegistry>>,
    pub on_url: Box<dyn FnMut(String) + Send>,
    /// Resolves when the user cancels; the sign-in process is then stopped.
    pub cancel: oneshot::Receiver<()>,
}
