//! The player and decoder live only in an isolated preview. A parked tab
//! retains a time offset, never a player, decoded frame or media bytes.
use std::sync::{
    Arc, Mutex, Weak,
    atomic::{AtomicBool, Ordering},
};

#[derive(Default)]
struct Bookmark {
    millis: u64,
    player: Weak<State>,
}

#[derive(Clone, Default)]
pub struct VideoPosition(Arc<Mutex<Bookmark>>);

impl VideoPosition {
    pub fn millis(&self) -> u64 {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).millis
    }
}

struct State {
    position: VideoPosition,
    ready: AtomicBool,
    pause: async_channel::Sender<()>,
}

static ACTIVE: Mutex<Weak<State>> = Mutex::new(Weak::new());

// Both kinds of player take ACTIVE before publishing audio ownership. A
// competing Play cannot slip between pausing the old owner and claiming it.
pub(super) fn claim_audio() -> impl Drop {
    let mut active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(player) = std::mem::take(&mut *active).upgrade() {
        let _ = player.pause.try_send(());
    }
    active
}

#[derive(Clone)]
pub struct VideoPlayback(Arc<State>);

impl VideoPlayback {
    pub fn new(position: VideoPosition) -> (Self, async_channel::Receiver<()>) {
        let (pause, rx) = async_channel::bounded(1);
        let player = Arc::new(State {
            position,
            ready: AtomicBool::new(false),
            pause,
        });
        let mut bookmark = player.position.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(old) = bookmark.player.upgrade() {
            let _ = old.pause.try_send(());
        }
        bookmark.player = Arc::downgrade(&player);
        drop(bookmark);
        (Self(player), rx)
    }

    pub fn ready(&self) -> bool {
        self.0.ready.load(Ordering::Relaxed)
    }

    /// Only a host displaying the built-in player has this receiver. The
    /// channel cannot express a command, filename, URL or script.
    pub fn report(&self, value: &str) {
        // The platform may deliver a final event after a tab has reopened.
        let mut bookmark = self.0.position.0.lock().unwrap_or_else(|e| e.into_inner());
        let source = Arc::downgrade(&self.0);
        if !bookmark.player.ptr_eq(&source) {
            return;
        }
        match value {
            "ready" => self.0.ready.store(true, Ordering::Relaxed),
            "play" => {
                let mut active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(previous) = active.upgrade().filter(|p| !Arc::ptr_eq(p, &self.0)) {
                    let _ = previous.pause.try_send(());
                }
                super::audio::pause_for_video();
                *active = source;
            }
            "pause" | "ended" => {
                if value == "ended" {
                    bookmark.millis = 0;
                }
                let mut active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
                if active.ptr_eq(&source) {
                    *active = Weak::new();
                }
            }
            _ => {
                if let Some(time) = value.strip_prefix("time/")
                    && time.len() <= 10
                    && time.bytes().all(|b| b.is_ascii_digit())
                    && let Ok(ms) = time.parse::<u64>()
                {
                    bookmark.millis = ms;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_player_cannot_rewind_the_reopened_tab() {
        let bookmark = VideoPosition::default();
        let (first, pause) = VideoPlayback::new(bookmark.clone());
        first.report("time/1234");
        let (second, _rx) = VideoPlayback::new(bookmark.clone());
        assert_eq!(bookmark.millis(), 1234);
        assert!(pause.try_recv().is_ok());
        second.report("time/5678");
        first.report("time/9876");
        first.report("ended");
        assert_eq!(bookmark.millis(), 5678);
    }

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
