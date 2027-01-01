use std::time::{Duration, Instant};

/// After so many frames in a row that had to be drawn whole, looking for what
/// changed is given up for a while.
const WHOLE: u32 = 2;
/// So few that after such a movement the first small changes are drawn whole only
/// for a moment.
const MOST_SKIPPED: u32 = 8;
/// A picture that moves has the next frame sooner.
const STILL: Duration = Duration::from_millis(400);

/// Decides which frames are compared with the one before. That costs about the
/// same for every frame, and gains nothing while a picture over the whole
/// window moves.
#[derive(Default)]
pub(super) struct Pace {
    /// The frames drawn whole since the last one that was not.
    whole: u32,
    /// The frames still to come that are not compared.
    skipped: u32,
    /// How many primitives the last whole frame had.
    primitives: usize,
    last: Option<Instant>,
}

impl Pace {
    /// Whether to compare the next frame. It starts anew once the window was
    /// still for a moment or shows clearly more or less than while it moved.
    pub(super) fn compares(&mut self, primitives: usize, now: Instant) -> bool {
        let was_still = self
            .last
            .is_some_and(|last| now.duration_since(last) >= STILL);
        self.last = Some(now);
        if was_still || primitives.abs_diff(self.primitives) * 8 > self.primitives {
            self.whole = 0;
            self.skipped = 0;
        }
        if self.skipped == 0 {
            return true;
        }
        self.skipped -= 1;
        false
    }

    /// Takes what the comparison of a frame came to.
    pub(super) fn found(&mut self, is_whole: bool, primitives: usize) {
        self.primitives = primitives;
        if !is_whole {
            self.whole = 0;
            return;
        }
        self.whole += 1;
        if self.whole >= WHOLE {
            self.skipped = (4 << (self.whole - WHOLE).min(8)).min(MOST_SKIPPED);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs frames and returns which were compared.
    fn run(pace: &mut Pace, now: &mut Instant, frames: &[(bool, usize, u64)]) -> Vec<bool> {
        frames
            .iter()
            .map(|&(is_whole, primitives, after)| {
                *now += Duration::from_millis(after);
                let compares = pace.compares(primitives, *now);
                if compares {
                    pace.found(is_whole, primitives);
                }
                compares
            })
            .collect()
    }

    #[test]
    fn a_moving_picture_is_hardly_looked_at() {
        let (mut pace, mut now) = (Pace::default(), Instant::now());
        let compared = run(&mut pace, &mut now, &[(true, 6000, 125); 400]);
        let count = compared.iter().filter(|compares| **compares).count();
        assert!(count < 50, "{count} of 400");
        // Small changes at the same speed are seen soon, and from then on.
        let compared = run(&mut pace, &mut now, &[(false, 6000, 125); 20]);
        assert!(compared[8..].iter().all(|compares| *compares));
        run(&mut pace, &mut now, &[(true, 6000, 125); 50]);
        // A moment without a frame, or another view, ends that at once.
        assert!(run(&mut pace, &mut now, &[(false, 6000, 500)])[0]);
        run(&mut pace, &mut now, &[(true, 6000, 125); 50]);
        assert!(run(&mut pace, &mut now, &[(false, 2000, 16)])[0]);
        assert_eq!(run(&mut pace, &mut now, &[(false, 2000, 16); 9]), [true; 9]);
    }

    #[test]
    fn a_growing_reply_is_always_looked_at() {
        let (mut pace, mut now) = (Pace::default(), Instant::now());
        let frames: Vec<_> = (0..400).map(|at| (at % 4 == 3, 900 + at, 60)).collect();
        assert!(
            run(&mut pace, &mut now, &frames)
                .into_iter()
                .all(|compares| compares)
        );
    }
}
