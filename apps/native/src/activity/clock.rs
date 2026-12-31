//! One cancellable wakeup for all time-dependent labels in a view.
use gpui::{Context, Task};
use std::time::Duration;

/// The deadline a view sleeps until.
pub type Wake = Option<(i64, Task<()>)>;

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
    if !visible || deadline == i64::MAX {
        *current = None;
        return;
    }
    if current.as_ref().is_some_and(|(at, _)| *at == deadline) {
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
