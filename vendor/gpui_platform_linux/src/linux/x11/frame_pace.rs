//! Decides when the refresh timer of a window fires and when it rests.

use std::{
    cell::Cell,
    time::{Duration, Instant},
};

/// How many refreshes the timer follows after the last frame. They also pick up
/// input early after a frame, for the reason that [`LOOK_INTERVAL`] gives.
const AWAKE_REFRESHES: u8 = 3;

/// The timer also stays awake for this long. It follows the first monitor, and
/// the window can be on one that takes longer to show a frame.
const AWAKE_TIME: Duration = Duration::from_millis(50);

/// How often the resting timer looks for events. While a graphics driver waits
/// for its frame to be shown, its thread can read our events from the
/// connection too. They then sit in xcb's queue, and nothing wakes the loop.
const LOOK_INTERVAL: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RefreshTimer {
    /// The window is hidden.
    Stopped,
    /// Fires at every refresh. `quiet` of them in a row had no frame.
    Awake { quiet: u8 },
    /// Only looks for events now and then.
    Resting,
    /// Was resting when the window asked for a frame.
    Restarting,
}

/// What a window wants from its refresh timer. It is shared with GPUI, which
/// can ask for a frame while the client or the window is borrowed.
pub(crate) struct FramePace {
    wanted: Cell<bool>,
    timer: Cell<RefreshTimer>,
}

impl FramePace {
    pub(crate) fn new() -> Self {
        Self {
            wanted: Cell::new(false),
            timer: Cell::new(RefreshTimer::Stopped),
        }
    }

    /// Asks for a frame. Returns whether the caller has to have the timer
    /// started anew, as it would fire too late.
    pub(crate) fn request(&self) -> bool {
        self.wanted.set(true);
        let resting = self.timer.get() == RefreshTimer::Resting;
        if resting {
            self.timer.set(RefreshTimer::Restarting);
        }
        resting
    }

    pub(crate) fn needs_restart(&self) -> bool {
        self.timer.get() == RefreshTimer::Restarting
    }

    /// The timer was started, and its first tick draws the window.
    pub(crate) fn start(&self) {
        self.wanted.set(true);
        self.timer.set(RefreshTimer::Awake { quiet: 0 });
    }

    pub(crate) fn stop(&self) {
        self.timer.set(RefreshTimer::Stopped);
    }

    /// Returns whether this tick is for a frame.
    pub(crate) fn begin_tick(&self) -> bool {
        let wanted = self.wanted.take();
        if wanted {
            self.timer.set(RefreshTimer::Awake { quiet: 0 });
        } else if let RefreshTimer::Awake { quiet } = self.timer.get() {
            self.timer.set(RefreshTimer::Awake {
                quiet: quiet.saturating_add(1),
            });
        }
        wanted
    }

    /// Returns when the timer fires after the tick of `tick`.
    pub(crate) fn end_tick(&self, tick: Instant, now: Instant, refresh_rate: Duration) -> Instant {
        match self.timer.get() {
            RefreshTimer::Awake { quiet }
                if quiet < AWAKE_REFRESHES
                    || refresh_rate * u32::from(quiet) < AWAKE_TIME
                    || self.wanted.get() =>
            {
                let mut next = tick;
                // Take into account that some frames have been skipped
                while next < now {
                    next += refresh_rate;
                }
                next
            }
            // A look found input, and nothing was drawn in this refresh.
            RefreshTimer::Restarting => {
                self.timer.set(RefreshTimer::Awake { quiet: 0 });
                now
            }
            RefreshTimer::Awake { .. } | RefreshTimer::Resting => {
                self.timer.set(RefreshTimer::Resting);
                now + LOOK_INTERVAL
            }
            // The tick hid the window, which removed this timer.
            RefreshTimer::Stopped => now + LOOK_INTERVAL,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REFRESH: Duration = Duration::from_millis(16);
    const DRAW: Duration = Duration::from_millis(5);

    /// One tick, in which the window asks for another frame if `again`.
    fn tick(pace: &FramePace, at: Instant, again: bool) -> (bool, Instant) {
        let drew = pace.begin_tick();
        if again {
            assert!(!pace.request(), "the timer fires soon anyway");
        }
        (drew, pace.end_tick(at, at + DRAW, REFRESH))
    }

    fn rest(pace: &FramePace, mut at: Instant) -> Instant {
        for _ in 0..10 {
            let (_, next) = tick(pace, at, false);
            if next == at + DRAW + LOOK_INTERVAL {
                return next;
            }
            assert_eq!(next, at + REFRESH);
            at = next;
        }
        panic!("the timer never rests");
    }

    #[test]
    fn a_steady_animation_draws_at_every_refresh() {
        let pace = FramePace::new();
        pace.start();
        let mut at = Instant::now();
        for _ in 0..100 {
            let (drew, next) = tick(&pace, at, true);
            assert!(drew);
            assert_eq!(next, at + REFRESH);
            at = next;
        }
    }

    #[test]
    fn a_request_between_ticks_waits_for_the_next_refresh() {
        let pace = FramePace::new();
        pace.start();
        let (_, next) = tick(&pace, Instant::now(), false);
        assert!(!pace.request());
        assert!(tick(&pace, next, false).0);
    }

    #[test]
    fn the_timer_rests_without_requests_and_a_request_restarts_it_once() {
        let pace = FramePace::new();
        pace.start();
        let look = rest(&pace, Instant::now());
        let (drew, next) = tick(&pace, look, false);
        assert!(!drew);
        assert_eq!(next, look + DRAW + LOOK_INTERVAL);

        assert!(pace.request());
        assert!(pace.needs_restart());
        assert!(!pace.request(), "the loop was told already");
        pace.start();
        assert!(!pace.needs_restart());
        assert!(tick(&pace, Instant::now(), false).0);
    }

    #[test]
    fn a_fast_monitor_does_not_shorten_the_time_awake() {
        let pace = FramePace::new();
        pace.start();
        let refresh = Duration::from_millis(4);
        let start = Instant::now();
        let mut at = start;
        loop {
            pace.begin_tick();
            let next = pace.end_tick(at, at, refresh);
            if next == at + LOOK_INTERVAL {
                break;
            }
            at = next.max(at + refresh);
        }
        assert!(at - start >= AWAKE_TIME);
    }

    #[test]
    fn a_look_that_finds_input_draws_at_once() {
        let pace = FramePace::new();
        pace.start();
        let look = rest(&pace, Instant::now());
        assert!(!pace.begin_tick());
        pace.request();
        let now = look + DRAW;
        assert_eq!(pace.end_tick(look, now, REFRESH), now);
        assert!(!pace.needs_restart());
        assert!(tick(&pace, now, false).0);
    }

    #[test]
    fn a_hidden_window_wakes_nothing_and_draws_when_it_is_shown() {
        let pace = FramePace::new();
        pace.start();
        rest(&pace, Instant::now());
        // The events of a tick can hide the window.
        pace.begin_tick();
        pace.stop();
        pace.end_tick(Instant::now(), Instant::now(), REFRESH);
        assert!(!pace.request());
        assert!(!pace.needs_restart());
        pace.start();
        assert!(tick(&pace, Instant::now(), false).0);
    }
}
