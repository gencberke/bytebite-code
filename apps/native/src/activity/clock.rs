//! One cancellable wakeup for all time-dependent labels in a view.
use gpui::{Context, Task};
use std::time::Duration;

/// The deadline a view sleeps until.
pub type Wake = Option<(i64, Task<()>)>;

/// Every age has its own phase, so each row would wake the window once a
/// minute. They change together instead, on the next whole minute.
pub fn shared_minute(deadline: i64) -> i64 {
    const MINUTE: i64 = 60_000;
    if deadline == i64::MAX {
        return deadline;
    }
    deadline
        .saturating_add(MINUTE - 1)
        .div_euclid(MINUTE)
        .saturating_mul(MINUTE)
}

/// Whether [`sync_clock`] would leave the wakeup as it is.
pub fn clock_settled(current: &Wake, visible: bool, deadline: i64) -> bool {
    let due = (visible && deadline != i64::MAX).then_some(deadline);
    current.as_ref().map(|(at, _)| *at) == due
}

/// Keep the existing task across renders while its deadline is unchanged.
/// Dropping the slot cancels the timer on hide, replacement or teardown.
pub fn sync_clock<T: 'static>(
    owner: &mut T,
    slot: fn(&mut T) -> &mut Wake,
    visible: bool,
    deadline: i64,
    cx: &mut Context<T>,
) {
    let current = slot(owner);
    if clock_settled(current, visible, deadline) {
        return;
    }
    if !visible || deadline == i64::MAX {
        *current = None;
        return;
    }
    let task = cx.spawn(async move |view, cx| {
        let delay = deadline
            .saturating_sub(chrono::Utc::now().timestamp_millis())
            .max(1);
        cx.background_executor()
            .timer(Duration::from_millis(delay as u64))
            .await;
        let _ = view.update(cx, |this, cx| {
            *slot(this) = None;
            cx.notify();
        });
    });
    *current = Some((deadline, task));
}

#[cfg(test)]
mod tests {
    use super::shared_minute;

    #[test]
    fn ages_of_different_phases_change_on_one_wake() {
        let minute = 29_000_000 * 60_000;
        assert_eq!(shared_minute(minute + 1), minute + 60_000);
        assert_eq!(shared_minute(minute + 59_999), minute + 60_000);
        // Never before a label is due, nor a minute after.
        assert_eq!(shared_minute(minute), minute);
        assert_eq!(shared_minute(i64::MAX), i64::MAX);
    }
}
