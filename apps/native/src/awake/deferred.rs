//! Only acquisition talks to logind. Dropping a held descriptor is local.
//! The window changes the desired state immediately, even during a slow call.
use super::{KeepAwakeMode, KeepAwakeStatus, Policy, SleepAssertions, assertion_name};
use std::sync::{Arc, Mutex};

pub(super) trait Inhibitor: SleepAssertions + Clone + Send + 'static {
    /// Cancel outstanding clones and start with a fresh token.
    fn cancel(&mut self);
}

struct State<A: Inhibitor> {
    policy: Policy<A>,
    requested: Option<(KeepAwakeMode, u32)>,
    running: bool,
}

pub(super) struct Deferred<A: Inhibitor> {
    state: Arc<Mutex<State<A>>>,
    changed: async_channel::Sender<()>,
    pub(super) updates: async_channel::Receiver<()>,
}

impl<A: Inhibitor> Deferred<A> {
    pub(super) fn new(assertions: A) -> Self {
        let (changed, updates) = async_channel::bounded(1);
        Self {
            state: Arc::new(Mutex::new(State {
                policy: Policy::new(assertions),
                requested: None,
                running: false,
            })),
            changed,
            updates,
        }
    }

    pub(super) fn status(&self) -> KeepAwakeStatus {
        self.state.lock().unwrap().policy.status()
    }

    pub(super) fn ended(&self) -> bool {
        self.state.lock().unwrap().policy.ended
    }

    pub(super) fn end(&mut self) {
        let mut state = self.state.lock().unwrap();
        state.policy.end();
        if state.requested.take().is_some() {
            state.policy.assertions.cancel();
        }
        self.changed.close();
    }

    pub(super) fn follow(&mut self, mode: KeepAwakeMode, working: bool)
    where
        A::Held: Send + 'static,
    {
        let mut state = self.state.lock().unwrap();
        let Some(acquire) = state.policy.prepare(mode, working) else {
            return;
        };
        if state
            .requested
            .is_some_and(|(current, _)| current == mode && acquire)
        {
            return;
        }
        if state.requested.take().is_some() {
            state.policy.assertions.cancel();
        }
        if !acquire {
            return;
        }
        state.requested = Some((mode, state.policy.revision));
        if state.running {
            return;
        }
        state.running = true;
        drop(state);
        let shared = self.state.clone();
        let changed = self.changed.clone();
        tokio::task::spawn_blocking(move || {
            loop {
                let (request, mut backend) = {
                    let mut state = shared.lock().unwrap();
                    let Some(request) = state.requested else {
                        state.running = false;
                        return;
                    };
                    (request, state.policy.assertions.clone())
                };
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    backend.acquire(assertion_name(request.0))
                }))
                .unwrap_or_else(|_| {
                    Err("Could not inhibit idle sleep through systemd-logind.".into())
                });
                let mut state = shared.lock().unwrap();
                if state.requested == Some(request) {
                    state.requested = None;
                    state.running = false;
                    state.policy.complete(result);
                    state.policy.revision = state.policy.revision.wrapping_add(1);
                    let _ = changed.try_send(());
                    return;
                }
                drop(state);
                // Even a cancelled call may have won the race and returned an fd.
                if let Ok(held) = result {
                    backend.release(held);
                }
            }
        });
    }
}

impl<A: Inhibitor> Drop for Deferred<A> {
    fn drop(&mut self) {
        self.end();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::KeepAwakeState;
    use std::{sync::mpsc, time::Duration};

    #[derive(Debug)]
    enum Event {
        Acquire(String, mpsc::Sender<Result<(), String>>),
        Release(String),
    }

    #[derive(Clone)]
    struct Gate(async_channel::Sender<Event>);

    impl SleepAssertions for Gate {
        type Held = String;

        fn acquire(&mut self, name: &str) -> Result<String, String> {
            let (answer, wait) = mpsc::channel();
            self.0
                .try_send(Event::Acquire(name.to_owned(), answer))
                .unwrap();
            wait.recv_timeout(Duration::from_secs(3))
                .expect("UI blocked on acquisition")?;
            Ok(name.to_owned())
        }

        fn release(&mut self, held: String) {
            self.0.try_send(Event::Release(held)).unwrap();
        }
    }

    impl Inhibitor for Gate {
        fn cancel(&mut self) {} // Simulate the service replying despite cancellation.
    }

    #[tokio::test]
    async fn a_slow_inhibitor_never_owns_a_replaced_mode_or_survives_quit() {
        use KeepAwakeMode::{Agent, Off, On};
        let (tx, events) = async_channel::bounded(8);
        let mut awake = Deferred::new(Gate(tx));
        let event = || async {
            tokio::time::timeout(Duration::from_secs(3), events.recv())
                .await
                .unwrap()
                .unwrap()
        };
        awake.follow(Agent, true);
        let Event::Acquire(first, finish) = event().await else {
            panic!("missing first request")
        };
        assert_eq!(first, assertion_name(Agent));
        awake.follow(On, true);
        awake.follow(Off, false);
        awake.follow(On, false);
        assert_eq!(awake.status().state, KeepAwakeState::Inactive);
        finish.send(Ok(())).unwrap();
        assert!(matches!(event().await, Event::Release(name) if name == first));

        let Event::Acquire(second, finish) = event().await else {
            panic!("missing latest request")
        };
        assert_eq!(second, assertion_name(On));
        finish.send(Err("refused".into())).unwrap();
        tokio::time::timeout(Duration::from_secs(3), awake.updates.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(awake.status().state, KeepAwakeState::Failed);
        awake.follow(On, false);
        awake.follow(Agent, true);
        let Event::Acquire(retry, finish) = event().await else {
            panic!("missing retry")
        };
        assert_eq!(retry, assertion_name(Agent));
        finish.send(Ok(())).unwrap();
        tokio::time::timeout(Duration::from_secs(3), awake.updates.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(awake.status().state, KeepAwakeState::Held);
        awake.follow(Agent, false);
        assert!(matches!(event().await, Event::Release(name) if name == retry));
        awake.follow(On, false);
        let Event::Acquire(last, finish) = event().await else {
            panic!("missing final request")
        };
        assert_eq!(last, assertion_name(On));
        awake.end();
        assert!(awake.ended());
        finish.send(Ok(())).unwrap();
        assert!(matches!(event().await, Event::Release(name) if name == last));
        assert_eq!(awake.status().state, KeepAwakeState::Inactive);
    }
}
