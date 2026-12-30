//! The player and decoder live only in an isolated preview. A parked tab
//! retains a time offset, never a player, decoded frame or media bytes.
use std::sync::{
    Arc, Mutex, Weak,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

#[derive(Clone, Default)]
pub struct VideoPosition(Arc<AtomicU64>);

impl VideoPosition {
    pub fn millis(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

struct State {
    position: VideoPosition,
    ready: AtomicBool,
    pause: async_channel::Sender<()>,
}

static ACTIVE: Mutex<Weak<State>> = Mutex::new(Weak::new());

pub(super) fn pause_active() {
    if let Some(player) =
        std::mem::take(&mut *ACTIVE.lock().unwrap_or_else(|e| e.into_inner())).upgrade()
    {
        let _ = player.pause.try_send(());
    }
}

#[derive(Clone)]
pub struct VideoPlayback(Arc<State>);

impl VideoPlayback {
    pub fn new(position: VideoPosition) -> (Self, async_channel::Receiver<()>) {
        let (pause, rx) = async_channel::bounded(1);
        (
            Self(Arc::new(State {
                position,
                ready: AtomicBool::new(false),
                pause,
            })),
            rx,
        )
    }

    pub fn ready(&self) -> bool {
        self.0.ready.load(Ordering::Relaxed)
    }

    /// Only a host displaying the built-in player has this receiver. The
    /// channel cannot express a command, filename, URL or script.
    pub fn report(&self, value: &str) {
        match value {
            "ready" => self.0.ready.store(true, Ordering::Relaxed),
            "play" => {
                let previous = ACTIVE
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .upgrade()
                    .filter(|p| !Arc::ptr_eq(p, &self.0));
                if let Some(previous) = previous {
                    let _ = previous.pause.try_send(());
                }
                super::audio::pause_for_video();
                *ACTIVE.lock().unwrap_or_else(|e| e.into_inner()) = Arc::downgrade(&self.0);
            }
            "pause" | "ended" => {
                if value == "ended" {
                    self.0.position.0.store(0, Ordering::Relaxed);
                }
                let mut active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
                if active.ptr_eq(&Arc::downgrade(&self.0)) {
                    *active = Weak::new();
                }
            }
            _ => {
                if let Some(time) = value.strip_prefix("time/")
                    && time.len() <= 10
                    && time.bytes().all(|b| b.is_ascii_digit())
                    && let Ok(ms) = time.parse::<u64>()
                {
                    self.0.position.0.store(ms, Ordering::Relaxed);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_parked_tab_keeps_only_its_checked_position() {
        let bookmark = VideoPosition::default();
        let (first, rx) = VideoPlayback::new(bookmark.clone());
        first.report("time/1287");
        first.report("time/-1");
        first.report("time/10000000000");
        first.report("time/123?cmd=stop");
        assert_eq!(bookmark.millis(), 1287);
        drop(first);
        assert!(rx.is_closed());
        let (next, _) = VideoPlayback::new(bookmark.clone());
        assert!(!next.ready());
        next.report("ended");
        assert_eq!(bookmark.millis(), 0);
    }
}
