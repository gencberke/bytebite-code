//! Order copies by user intent across the app, even when reading the text
//! takes longer than a later copy. Never sample the clipboard to detect changes.
use gpui::{App, ClipboardItem, Div, Global, InteractiveElement};
use gpui_base::input;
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

    pub fn write(self, text: String, cx: &mut App) -> Result<(), String> {
        if !self.is_current() {
            return Err("Copy cancelled.".into());
        }
        // Match the beta's Windows and GTK text contract. Do not replace
        // the previous clipboard with a prefix of a binary payload.
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        if text.as_bytes().contains(&0) {
            cancel(cx);
            return Err("Cannot copy text containing a null character.".into());
        }
        write(text, cx);
        Ok(())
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

// Native menus dispatch actions without a keystroke. Cancel before the
// focused editor handles the action and writes its selection directly.
pub fn capture_editor_copies(root: Div) -> Div {
    root.capture_action(|_: &input::Copy, _, cx| cancel(cx))
        .capture_action(|_: &input::Cut, _, cx| cancel(cx))
}

// Some controls handle raw shortcuts without dispatching an editor action.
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
        cx.update(|cx| first.write("first".into(), cx)).unwrap_err();
        assert!(cx.read_from_clipboard().is_none());
        cx.update(|cx| second.write("second".into(), cx)).unwrap();
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().as_deref(),
            Some("second")
        );
    }

    #[cfg(any(target_os = "windows", target_os = "linux"))]
    #[gpui::test]
    fn null_character_never_replaces_the_previous_text(cx: &mut TestAppContext) {
        cx.update(|cx| {
            write("previous".into(), cx);
            CopyIntent::begin(cx)
                .write("partial\0suffix".into(), cx)
                .unwrap_err();
        });
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().as_deref(),
            Some("previous")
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
                    CopyIntent::begin(cx).write("long".into(), cx).unwrap();
                }
                first.write("late".into(), cx).unwrap_err();
            });
            let expected = if immediate { "short" } else { "long" };
            assert_eq!(
                cx.read_from_clipboard().unwrap().text().as_deref(),
                Some(expected)
            );
        }
    }

    #[gpui::test]
    fn editor_menu_actions_supersede_a_pending_copy(cx: &mut TestAppContext) {
        use gpui::{Entity, Window, div, prelude::*};

        struct Editor(Entity<input::TextareaState>);

        impl Render for Editor {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                capture_editor_copies(div())
                    .size_full()
                    .child(self.0.clone())
            }
        }

        cx.update(gpui_base::init);
        let (editor, cx) = cx.add_window_view(|window, cx| {
            Editor(cx.new(|cx| input::TextareaState::new(window, cx).default_value("draft")))
        });
        let input = cx.update(|window, cx| {
            let input = editor.read(cx).0.clone();
            input.update(cx, |state, cx| state.focus(window, cx));
            input
        });
        cx.run_until_parked();
        cx.dispatch_action(input::SelectAll);
        for cut in [false, true] {
            cx.cx
                .write_to_clipboard(ClipboardItem::new_string("old".into()));
            let pending = cx.update(|_, cx| CopyIntent::begin(cx));
            if cut {
                cx.dispatch_action(input::Cut);
            } else {
                cx.dispatch_action(input::Copy);
            }
            cx.update(|_, cx| pending.write("late".into(), cx))
                .unwrap_err();
            assert_eq!(
                cx.cx.read_from_clipboard().unwrap().text().as_deref(),
                Some("draft")
            );
            let value = cx.update(|_, cx| input.read(cx).value());
            assert_eq!(value, if cut { "" } else { "draft" });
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
            cx.update(|_, cx| copy.write("late".into(), cx))
                .unwrap_err();
            assert!(cx.cx.read_from_clipboard().is_none(), "{key:?}");
        }
    }
}
