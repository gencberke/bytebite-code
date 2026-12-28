//! Built-in IDs are durable Session and runtime recovery identities.
use bytebite_code_antigravity::AntigravityProvider;
use bytebite_code_claude::ClaudeProvider;
use bytebite_code_codex::CodexProvider;
use bytebite_code_contracts::{ProviderDriver, ProviderProfile};
use bytebite_code_engine::ProviderRegistry;
use bytebite_code_opencode::OpenCodeProvider;
use bytebite_code_provider::Provider;
use bytebite_code_runtime::ExecutableSearch;
use std::{path::PathBuf, sync::Arc};

pub(super) fn installed() -> Result<ProviderRegistry, String> {
    bytebite_code_runtime::prepare_provider_path();
    let mut providers = ProviderRegistry::new(
        "default",
        Arc::new(CodexProvider::installed(ExecutableSearch::environment())),
    )?;
    providers.register(
        "claude",
        Arc::new(ClaudeProvider::installed(ExecutableSearch::environment())),
    )?;
    providers.register(
        "antigravity",
        Arc::new(AntigravityProvider::installed(
            ExecutableSearch::environment(),
        )),
    )?;
    providers.register(
        "opencode",
        Arc::new(OpenCodeProvider::installed(ExecutableSearch::environment())),
    )?;
    Ok(providers.with_named_provider_factory(named))
}

fn named(profile: &ProviderProfile) -> Arc<dyn Provider> {
    let home = PathBuf::from(&profile.config_home);
    let path = profile.executable_path.as_ref().map(PathBuf::from);
    match profile.driver {
        ProviderDriver::Codex => {
            let provider = match path {
                Some(path) => CodexProvider::new(path),
                None => CodexProvider::installed(ExecutableSearch::environment()),
            };
            Arc::new(provider.with_home(home))
        }
        ProviderDriver::Claude => {
            let provider = match path {
                Some(path) => ClaudeProvider::new(path),
                None => ClaudeProvider::installed(ExecutableSearch::environment()),
            };
            Arc::new(provider.with_home(home))
        }
    }
}
