//! One local audio worker, including descriptor reads and decoder setup.
//! A new Play replaces the waiting request while the previous read drains.
use super::{Update, completion, current, release};
use async_channel::Sender;
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Mutex,
};

static WORKER: Mutex<Worker> = Mutex::new(Worker::new());

type Play = Box<dyn FnOnce(&Sender<Update>) -> Update + Send>;

struct Request {
    owner: u64,
    updates: Sender<Update>,
    play: Play,
}

impl Request {
    fn run(self) {
        let update = (self.play)(&self.updates);
        let _ = self.updates.force_send(update);
    }

    fn interrupt(self) {
        let _ = self.updates.force_send(Update::Interrupted);
    }
}

pub(super) fn submit(
    owner: u64,
    updates: Sender<Update>,
    play: impl FnOnce(&Sender<Update>) -> Result<(), &'static str> + Send + 'static,
) -> Result<(), &'static str> {
    let request = Request {
        owner,
        updates,
        play: Box::new(move |tx| {
            if !current(owner) {
                return Update::Interrupted;
            }
            // A decoder panic must not strand the pending owner or future Play.
            let result = catch_unwind(AssertUnwindSafe(|| play(tx)))
                .unwrap_or(Err("The audio player stopped."));
            completion(release(owner), result)
        }),
    };
    enqueue(&WORKER, request)
}

pub(super) fn cancel(owner: u64) {
    let pending = WORKER
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .pending
        .take_if(|request| request.owner == owner);
    if let Some(request) = pending {
        request.interrupt();
    }
}

struct Worker {
    running: bool,
    pending: Option<Request>,
}

impl Worker {
    const fn new() -> Self {
        Self {
            running: false,
            pending: None,
        }
    }
}

fn enqueue(worker: &'static Mutex<Worker>, mut request: Request) -> Result<(), &'static str> {
    let mut state = worker.lock().unwrap_or_else(|e| e.into_inner());
    if state.running {
        let previous = state.pending.replace(request);
        drop(state);
        if let Some(previous) = previous {
            previous.interrupt();
        }
        return Ok(());
    }

    std::thread::Builder::new()
        .name("workspace-audio".into())
        .spawn(move || {
            loop {
                request.run();
                // Taking the next request and retiring an idle worker must be
                // atomic with enqueue. No queue lock is held during playback.
                let mut state = worker.lock().unwrap_or_else(|e| e.into_inner());
                let Some(next) = state.pending.take() else {
                    state.running = false;
                    return;
                };
                request = next;
            }
        })
        .map_err(|_| "Could not start the audio worker.")?;
    state.running = true;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc, thread, time::Duration};

    #[test]
    fn blocked_reader_yields_only_to_the_last_play() {
        static QUEUE: Mutex<Worker> = Mutex::new(Worker::new());
        let (started, reads) = mpsc::sync_channel(3);
        let (resume, blocked) = mpsc::sync_channel(1);
        let schedule = |owner, gate: Option<mpsc::Receiver<()>>| {
            let (updates, rx) = async_channel::bounded(1);
            let started = started.clone();
            enqueue(
                &QUEUE,
                Request {
                    owner,
                    updates,
                    play: Box::new(move |_| {
                        started.send((owner, thread::current().id())).unwrap();
                        if let Some(gate) = gate {
                            let _ = gate.recv_timeout(Duration::from_secs(5));
                        }
                        Update::End
                    }),
                },
            )
            .unwrap();
            rx
        };

        let first = schedule(1, Some(blocked));
        let (id, worker) = reads.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(id, 1);
        let second = schedule(2, None);
        let latest = schedule(3, None);
        assert!(matches!(second.try_recv(), Ok(Update::Interrupted)));
        assert!(reads.try_recv().is_err());
        resume.send(()).unwrap();
        assert_eq!(
            reads.recv_timeout(Duration::from_secs(2)).unwrap(),
            (3, worker)
        );
        assert!(matches!(first.try_recv(), Ok(Update::End)));
        assert!(matches!(latest.recv_blocking(), Ok(Update::End)));
    }
}
