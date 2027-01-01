//! Decides when the vsync thread asks the windows for a frame and when it sleeps.

use std::{
    cell::Cell,
    mem,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use gpui::FrameRequestSource;
use parking_lot::{Condvar, Mutex};

/// How many refreshes the thread follows after the last frame. A window draws
/// and asks for its next frame while the thread already waits for the next
/// refresh, so a steady animation would stop and start without them.
const AWAKE_REFRESHES: u8 = 3;

/// How often the sleeping thread looks for what Windows sends no message
/// about: a lost device, and a window that was cloaked or uncloaked.
const LOOK_INTERVAL: Duration = Duration::from_millis(250);

/// Wakes the vsync thread. All windows share it.
#[derive(Default)]
pub(crate) struct FrameClock {
    state: Mutex<ClockState>,
    changed: Condvar,
}

#[derive(Default)]
struct ClockState {
    woken: bool,
    stopped: bool,
}

impl FrameClock {
    fn wake(&self) {
        let mut state = self.state.lock();
        if !mem::replace(&mut state.woken, true) {
            self.changed.notify_one();
        }
    }

    /// Ends the thread. It isn't joined, as it can be sending the caller's
    /// thread a message.
    pub(crate) fn stop(&self) {
        self.state.lock().stopped = true;
        self.changed.notify_one();
    }
}

/// The vsync thread's side of a [`FrameClock`].
pub(crate) struct FrameTicker {
    clock: Arc<FrameClock>,
    refreshes_left: u8,
}

impl FrameTicker {
    pub(crate) fn new(clock: Arc<FrameClock>) -> Self {
        Self {
            clock,
            refreshes_left: 0,
        }
    }

    /// Waits until it's time to go through the windows, and returns `None` when
    /// the thread has to end. The first frame after a pause is due at once, as
    /// nothing else was drawn in that refresh.
    pub(crate) fn next(
        &mut self,
        wait_for_vsync: impl Fn() -> FrameRequestSource,
    ) -> Option<FrameRequestSource> {
        while self.refreshes_left > 0 {
            self.refreshes_left -= 1;
            let source = wait_for_vsync();
            let mut state = self.clock.state.lock();
            if state.stopped {
                return None;
            }
            if mem::take(&mut state.woken) {
                self.refreshes_left = AWAKE_REFRESHES;
                return Some(source);
            }
        }

        let mut state = self.clock.state.lock();
        self.clock.changed.wait_while_for(
            &mut state,
            |state| !state.woken && !state.stopped,
            LOOK_INTERVAL,
        );
        if state.stopped {
            return None;
        }
        if mem::take(&mut state.woken) {
            self.refreshes_left = AWAKE_REFRESHES;
        }
        Some(FrameRequestSource::LocalSchedule)
    }
}

/// Whether one window wants a frame. Shared with the vsync thread.
pub(crate) struct WindowFrames {
    clock: Arc<FrameClock>,
    wanted: AtomicBool,
    /// Whether the window was presentable when the vsync thread last looked.
    presentable: AtomicBool,
}

impl WindowFrames {
    pub(crate) fn new(clock: Arc<FrameClock>) -> Self {
        Self {
            clock,
            wanted: AtomicBool::new(false),
            presentable: AtomicBool::new(false),
        }
    }

    /// Asks for a frame. A window that can't be seen keeps the request until it
    /// can, without waking the thread. `is_presentable` is only asked when the
    /// last look found it hidden, which it may no longer be.
    pub(crate) fn request(&self, is_presentable: impl FnOnce() -> bool) {
        self.wanted.store(true, Ordering::Release);
        if self.presentable.load(Ordering::Acquire) || is_presentable() {
            self.clock.wake();
        }
    }

    /// Records what the vsync thread saw and returns whether it changed.
    pub(crate) fn set_presentable(&self, presentable: bool) -> bool {
        self.presentable.swap(presentable, Ordering::AcqRel) != presentable
    }

    /// Takes the request of a presentable window.
    pub(crate) fn take_request(&self) -> bool {
        self.presentable.load(Ordering::Acquire) && self.wanted.swap(false, Ordering::AcqRel)
    }
}

/// Whether Direct Manipulation needs an update at every refresh. It reports the
/// fingers on the touchpad and the inertia after them only from its updates.
#[derive(Default)]
pub(crate) struct Gesture {
    touching: Cell<bool>,
    moving: Cell<bool>,
}

impl Gesture {
    pub(crate) fn set_touching(&self, touching: bool) {
        self.touching.set(touching);
    }

    /// Call after each update. One more follows the last movement, because the
    /// end of a gesture resets the viewport, which takes another update.
    pub(crate) fn needs_update(&self, moving: bool) -> bool {
        let moving = moving || self.touching.get();
        self.moving.replace(moving) || moving
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, sync::mpsc, thread, time::Instant};

    const VSYNC: FrameRequestSource = FrameRequestSource::NativeCallback;
    const AT_ONCE: FrameRequestSource = FrameRequestSource::LocalSchedule;

    fn visible_window(clock: &Arc<FrameClock>) -> WindowFrames {
        let window = WindowFrames::new(clock.clone());
        window.set_presentable(true);
        window
    }

    #[test]
    fn a_request_wakes_the_sleeping_thread_at_once() {
        let clock = Arc::new(FrameClock::default());
        let window = Arc::new(visible_window(&clock));
        let (ticks, tick) = mpsc::channel();
        let thread = thread::spawn({
            let (window, clock) = (window.clone(), clock.clone());
            move || {
                let mut ticker = FrameTicker::new(clock);
                while ticker.next(|| VSYNC).is_some() {
                    if window.take_request() {
                        ticks.send(Instant::now()).unwrap();
                    }
                }
            }
        });
        // Let the thread fall asleep first.
        thread::sleep(Duration::from_millis(20));
        let asked = Instant::now();
        window.request(|| false);
        let ticked = tick.recv().unwrap();
        assert!(ticked - asked < LOOK_INTERVAL / 2);

        let asked = Instant::now();
        clock.stop();
        thread.join().unwrap();
        assert!(asked.elapsed() < LOOK_INTERVAL / 2);
    }

    #[test]
    fn a_request_during_a_tick_gets_the_next_refresh() {
        let clock = Arc::new(FrameClock::default());
        let window = visible_window(&clock);
        let mut ticker = FrameTicker::new(clock);
        window.request(|| true);
        assert_eq!(ticker.next(|| VSYNC), Some(AT_ONCE));
        for _ in 0..10 {
            assert!(window.take_request());
            // The window asks while it draws.
            window.request(|| true);
            assert_eq!(ticker.next(|| VSYNC), Some(VSYNC));
        }
        // Here it is done drawing only one refresh later.
        assert!(window.take_request());
        let refreshes = Cell::new(0);
        let source = ticker.next(|| {
            refreshes.set(refreshes.get() + 1);
            if refreshes.get() == 2 {
                window.request(|| true);
            }
            VSYNC
        });
        assert_eq!((source, refreshes.get()), (Some(VSYNC), 2));
        assert!(window.take_request());
    }

    #[test]
    fn without_requests_only_the_slow_look_is_left() {
        let clock = Arc::new(FrameClock::default());
        let window = visible_window(&clock);
        let mut ticker = FrameTicker::new(clock);
        window.request(|| true);
        ticker.next(|| VSYNC);
        window.take_request();

        let refreshes = Cell::new(0);
        let started = Instant::now();
        for _ in 0..2 {
            ticker.next(|| {
                refreshes.set(refreshes.get() + 1);
                VSYNC
            });
            assert!(!window.take_request());
        }
        assert!(refreshes.get() < 10);
        assert!(started.elapsed() >= LOOK_INTERVAL * 2);
    }

    #[test]
    fn a_hidden_window_keeps_its_request_until_it_is_seen() {
        let clock = Arc::new(FrameClock::default());
        let window = WindowFrames::new(clock.clone());
        let mut ticker = FrameTicker::new(clock);
        let started = Instant::now();
        window.request(|| false);
        ticker.next(|| VSYNC);
        assert!(started.elapsed() >= LOOK_INTERVAL);
        assert!(!window.take_request());

        // Another desktop was chosen and the window asks before the next look.
        let started = Instant::now();
        window.request(|| true);
        ticker.next(|| VSYNC);
        assert!(started.elapsed() < LOOK_INTERVAL / 2);
        assert!(window.set_presentable(true));
        assert!(window.take_request());
    }

    #[test]
    fn a_gesture_ticks_at_every_refresh_until_its_inertia_ends() {
        let clock = Arc::new(FrameClock::default());
        let window = visible_window(&clock);
        let mut ticker = FrameTicker::new(clock);
        let gesture = Gesture::default();
        gesture.set_touching(true);
        window.request(|| true);
        ticker.next(|| VSYNC);
        // A finger rests, moves and lifts, and inertia goes on for a while.
        for refresh in 0..60 {
            gesture.set_touching(refresh < 40);
            assert!(window.take_request());
            assert!(gesture.needs_update(refresh > 20));
            window.request(|| true);
            assert_eq!(ticker.next(|| VSYNC), Some(VSYNC));
        }
        assert!(gesture.needs_update(false));
        assert!(!gesture.needs_update(false));
    }

    #[test]
    fn a_stop_ends_a_thread_that_follows_the_display() {
        let clock = Arc::new(FrameClock::default());
        let window = visible_window(&clock);
        let mut ticker = FrameTicker::new(clock.clone());
        window.request(|| true);
        ticker.next(|| VSYNC);
        window.request(|| true);
        clock.stop();
        assert_eq!(ticker.next(|| VSYNC), None);
    }
}
