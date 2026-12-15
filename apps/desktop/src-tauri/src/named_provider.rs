use bytebite_code_claude::ClaudeProvider;
use bytebite_code_codex::CodexProvider;
use bytebite_code_contracts::{ProviderDriver, ProviderProfile};
use bytebite_code_provider::Provider;
use std::{path::PathBuf, sync::Arc};

pub(super) fn create(profile: &ProviderProfile) -> Arc<dyn Provider> {
    let home = PathBuf::from(&profile.config_home);
    let executable = crate::acceptance::scripted_executable(&profile.driver)
        .or_else(|| profile.executable_path.as_ref().map(PathBuf::from));
    match profile.driver {
        ProviderDriver::Codex => {
            let provider = match executable {
                Some(path) => CodexProvider::new(path),
                None => {
                    CodexProvider::installed(bytebite_code_codex::ExecutableSearch::environment())
                }
            };
            Arc::new(provider.with_home(home))
        }
        ProviderDriver::Claude => {
            let provider = match executable {
                Some(path) => ClaudeProvider::new(path),
                None => {
                    ClaudeProvider::installed(bytebite_code_claude::ExecutableSearch::environment())
                }
            };
            Arc::new(provider.with_home(home))
        }
    }
}
