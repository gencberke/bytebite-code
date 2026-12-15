//! A running Turn's slash menu list, reported without holding up the Turn
//! (GEN-75). Marking which entries are Skills reads folders, so it runs on a
//! blocking thread; one runs at a time, and lists that arrive meanwhile wait
//! with only the latest kept, so repeated reports never pile up walks. A list
//! a newer one replaced while it was read is never sent.
use crate::protocol::ProviderEvent;
use bytebite_code_contracts::ProviderCommand;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc::UnboundedSender;

type Entries = Box<dyn FnOnce() -> Vec<ProviderCommand> + Send>;

#[derive(Default)]
struct Pending {
    latest: Option<Entries>,
    running: bool,
}

/// One Turn's reports of its provider's list.
#[derive(Clone, Default)]
pub struct CatalogReports(Arc<Mutex<Pending>>);

impl CatalogReports {
    /// Report the list `entries` computes. The event is sent once the
    /// folders are read; a newer report replaces one still waiting.
    pub fn report(
        &self,
        events: &UnboundedSender<ProviderEvent>,
        entries: impl FnOnce() -> Vec<ProviderCommand> + Send + 'static,
    ) {
        {
            let mut pending = self
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            pending.latest = Some(Box::new(entries));
            if pending.running {
                return;
            }
            pending.running = true;
        }
        let (reports, events) = (self.clone(), events.clone());
        tokio::spawn(async move {
            loop {
                let next = {
                    let mut pending = reports
                        .0
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    let next = pending.latest.take();
                    pending.running = next.is_some();
                    next
                };
                let Some(entries) = next else {
                    return;
                };
                let Ok(entries) = tokio::task::spawn_blocking(entries).await else {
                    continue;
                };
                let replaced = reports
                    .0
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .latest
                    .is_some();
                if replaced {
                    continue;
                }
                let _ = events.send(ProviderEvent::CommandsChanged {
                    entries: Some(entries),
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering::SeqCst};

    #[tokio::test]
    async fn one_walk_runs_at_a_time_and_only_the_latest_list_is_sent() {
        let (events, mut received) = tokio::sync::mpsc::unbounded_channel();
        let reports = CatalogReports::default();
        let walks = Arc::new(AtomicU32::new(0));
        let (release, gate) = std::sync::mpsc::channel::<()>();
        let gate = Arc::new(Mutex::new(gate));
        let named = |name: &str| {
            vec![ProviderCommand {
                kind: bytebite_code_contracts::ProviderCommandKind::Command,
                name: name.into(),
                description: None,
                argument_hint: None,
                source: bytebite_code_contracts::ProviderCommandSource::BuiltIn,
                plugin: None,
                skill_path: None,
                user_invocation_only: false,
            }]
        };
        for name in ["first", "second", "third"] {
            let (counted, gate, list) = (walks.clone(), gate.clone(), named(name));
            reports.report(&events, move || {
                counted.fetch_add(1, SeqCst);
                let _ = gate.lock().unwrap().recv();
                list
            });
            // The first walk is under way before the others arrive.
            while walks.load(SeqCst) == 0 {
                tokio::task::yield_now().await;
            }
        }
        release.send(()).unwrap();
        release.send(()).unwrap();
        let name = match received.recv().await.unwrap() {
            ProviderEvent::CommandsChanged {
                entries: Some(entries),
            } => entries[0].name.clone(),
            _ => unreachable!(),
        };
        assert_eq!(
            name, "third",
            "the first, read while newer lists arrived, and the second, replaced while waiting, are not sent"
        );
        assert_eq!(walks.load(SeqCst), 2);
        drop(events);
        drop(reports);
        assert!(received.recv().await.is_none(), "nothing else was sent");
    }
}
