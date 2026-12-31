use bytebite_code_provider::ProviderControl;
use tokio::sync::mpsc;

/// Resolves when the Turn is stopped (`true`) or its controls end.
pub async fn stopped(controls: &mut mpsc::UnboundedReceiver<ProviderControl>) -> bool {
    loop {
        match controls.recv().await {
            Some(ProviderControl::Interrupt) => return true,
            Some(ProviderControl::Shutdown) | None => return false,
            Some(_) => {}
        }
    }
}
