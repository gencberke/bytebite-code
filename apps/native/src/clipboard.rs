//! Order copies by user intent across the app, even when reading the text
//! takes longer than a later copy. Never sample the clipboard to detect changes.
use gpui::{App, ClipboardItem, Global};
use std::sync::{Arc, Weak};

#[derive(Default)]
struct PendingCopy(Option<Arc<()>>);
impl Global for PendingCopy {}

// The app alone owns the strong reference. Workers can check the weak
// ticket between reads without holding a UI object or extending its life.
#[derive(Clone)]
pub struct CopyIntent(Weak<()>);

impl CopyIntent {
    pub fn begin(cx: &mut App) -> Self {
        let owner = cx.default_global::<PendingCopy>().0.insert(Arc::new(()));
        Self(Arc::downgrade(owner))
    }

    pub fn is_current(&self) -> bool {
        self.0.strong_count() != 0
    }

    pub fn write(self, text: String, cx: &mut App) -> bool {
        if !self.is_current() {
            return false;
        }
        write(text, cx);
        true
    }
}

pub fn cancel(cx: &mut App) {
    cx.default_global::<PendingCopy>().0 = None;
}

// The isolated desktop driver records the final payload without touching
// the system clipboard. GPUI unit tests still use their own test clipboard.
#[cfg(feature = "driver")]
pub struct CopyDigest(pub Option<String>);
#[cfg(feature = "driver")]
impl Global for CopyDigest {}

pub fn write(text: String, cx: &mut App) {
    cancel(cx);
    #[cfg(feature = "driver")]
    if cx.has_global::<CopyDigest>() {
        use sha2::{Digest, Sha256};
        cx.global_mut::<CopyDigest>().0 = Some(format!("{:x}", Sha256::digest(text.as_bytes())));
        return;
    }
    cx.write_to_clipboard(ClipboardItem::new_string(text));
}

// Focused editors can handle Copy and Cut internally. Leave dispatch alone.
pub fn watch_shortcuts(cx: &mut App) {
    cx.intercept_keystrokes(|event, _, cx| {
        let stroke = &event.keystroke;
        if ((stroke.modifiers.control || stroke.modifiers.platform)
            && matches!(stroke.key.as_str(), "c" | "x"))
            || (stroke.modifiers.control && stroke.key == "insert")
            || (stroke.modifiers.shift && stroke.key == "delete")
        {
            cancel(cx);
        }
    })
    .detach();
}

#[cfg(all(test, feature = "driver"))]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[gpui::test]
    fn newer_request_supersedes_an_unfinished_copy_immediately(cx: &mut TestAppContext) {
        let first = cx.update(CopyIntent::begin);
        let worker = first.clone();
        let second = cx.update(CopyIntent::begin);
        assert!(!worker.is_current());
        assert!(second.is_current());
        cx.update(|cx| first.write("first".into(), cx));
        assert!(cx.read_from_clipboard().is_none());
        cx.update(|cx| second.write("second".into(), cx));
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().as_deref(),
            Some("second")
        );
    }

    #[gpui::test]
    fn late_result_cannot_replace_a_newer_copy(cx: &mut TestAppContext) {
        for immediate in [false, true] {
            let first = cx.update(CopyIntent::begin);
            cx.update(|cx| {
                if immediate {
                    write("short".into(), cx);
                } else {
                    CopyIntent::begin(cx).write("long".into(), cx);
                }
                first.write("late".into(), cx);
            });
            let expected = if immediate { "short" } else { "long" };
            assert_eq!(
                cx.read_from_clipboard().unwrap().text().as_deref(),
                Some(expected)
            );
        }
    }

    #[gpui::test]
    fn cancellation_and_editor_shortcuts_discard_pending_results(cx: &mut TestAppContext) {
        cx.update(watch_shortcuts);
        let cx = cx.add_empty_window();
        for key in [
            None,
            Some("cmd-c"),
            Some("cmd-x"),
            Some("ctrl-c"),
            Some("ctrl-x"),
            Some("ctrl-insert"),
            Some("shift-delete"),
        ] {
            let copy = cx.update(|_, cx| CopyIntent::begin(cx));
            match key {
                Some(key) => cx.simulate_keystrokes(key),
                None => cx.update(|_, cx| cancel(cx)),
            }
            cx.update(|_, cx| copy.write("late".into(), cx));
            assert!(cx.cx.read_from_clipboard().is_none(), "{key:?}");
        }
    }
}
