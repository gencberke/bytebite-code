//! One wall-clock wake for a Session, alive for the current application run.
//! Dropping it cancels it. The ticket lets the command it starts prove that it
//! is still the Session's current wake. Waits that must also count the time the
//! computer sleeps share the same poll.
use super::{Engine, id, now};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime};
use tokio::{task::JoinHandle, time::Instant};

/// The monotonic clock stops while the computer sleeps, so a wake reads the
/// wall clock at least this often.
const WAKE_POLL: Duration = Duration::from_secs(30);

/// How long until the next look at the wall clock. All waits look on the same
/// beat, so many of them still wake the process once.
fn next_look() -> Duration {
    static FIRST: OnceLock<Instant> = OnceLock::new();
    let past = Instant::now().saturating_duration_since(*FIRST.get_or_init(Instant::now));
    let past = Duration::from_millis((past.as_millis() % WAKE_POLL.as_millis()) as u64);
    WAKE_POLL - past
}

/// A moment whose age also counts the time the computer slept since. The
/// monotonic clock still ends a wait when the wall clock was set back.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Moment {
    pub(super) awake: Instant,
    pub(super) wall: SystemTime,
}

impl Moment {
    pub(super) fn now() -> Self {
        Self {
            awake: Instant::now(),
            wall: SystemTime::now(),
        }
    }

    pub(super) fn age(self) -> Duration {
        self.awake
            .elapsed()
            .max(self.wall.elapsed().unwrap_or_default())
    }

    pub(super) async fn until_aged(self, limit: Duration) {
        loop {
            let left = limit.saturating_sub(self.age());
            if left.is_zero() {
                return;
            }
            tokio::time::sleep(left.min(next_look())).await;
        }
    }
}

pub(super) struct Wake {
    pub(super) ticket: String,
    pub(super) at: f64,
    task: JoinHandle<()>,
}

impl Drop for Wake {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Engine {
    /// Run `due` with the wake's ticket once the wall clock reaches `at`.
    pub(super) fn wake_at(
        &self,
        at: f64,
        due: impl FnOnce(Engine, String) + Send + 'static,
    ) -> Wake {
        let ticket = id();
        let token = ticket.clone();
        let engine = Arc::downgrade(&self.0);
        let task = tokio::spawn(async move {
            loop {
                let left = at - now();
                if left <= 0.0 {
                    break;
                }
                tokio::time::sleep(next_look().min(Duration::from_millis(left.ceil() as u64)))
                    .await;
            }
            let _ = tokio::task::spawn_blocking(move || {
                if let Some(inner) = engine.upgrade() {
                    due(Self(inner), token);
                }
            })
            .await;
        });
        Wake { ticket, at, task }
    }
}
