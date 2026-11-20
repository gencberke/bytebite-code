use sphyrna_claude::ClaudeProvider;
use sphyrna_codex::CodexProvider;
use sphyrna_contracts::{ProviderDriver, ProviderProfile};
use sphyrna_provider::Provider;
use std::{path::PathBuf, sync::Arc};

pub(super) fn create(profile: &ProviderProfile) -> Arc<dyn Provider> {
    let home = PathBuf::from(&profile.config_home);
    #[cfg(not(feature = "acceptance"))]
    let executable = profile.executable_path.as_ref().map(PathBuf::from);
    // Acceptance runs use only the scripted driver selected by the host harness.
    #[cfg(feature = "acceptance")]
    let executable = {
        let key = match profile.driver {
            ProviderDriver::Codex => "SPHYRNA_CODEX_EXECUTABLE",
            ProviderDriver::Claude => "SPHYRNA_CLAUDE_EXECUTABLE",
        };
        Some(std::env::var_os(key).map(PathBuf::from).unwrap_or_default())
    };
    match profile.driver {
        ProviderDriver::Codex => {
            let provider = match executable {
                Some(path) => CodexProvider::new(path),
                None => CodexProvider::installed(sphyrna_codex::ExecutableSearch::environment()),
            };
            Arc::new(provider.with_home(home))
        }
        ProviderDriver::Claude => {
            let provider = match executable {
                Some(path) => ClaudeProvider::new(path),
                None => ClaudeProvider::installed(sphyrna_claude::ExecutableSearch::environment()),
            };
            Arc::new(provider.with_home(home))
        }
    }
}
