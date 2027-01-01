//! The scene behind New session, while dialogs and menus open over it.
use super::{
    test_window::{Shown, on_a_window},
    *,
};
use core::prelude::v1::test;
use gpui_component::WindowExt;

fn moving(shown: &mut Shown) -> bool {
    shown.read(|this, cx| this.scene.read(cx).measurements()["moving"] == true)
}

#[test]
fn the_scene_rests_behind_a_dialog_and_goes_on_after_it() {
    let name = "desktop::scene_rest::the_scene_rests_behind_a_dialog_and_goes_on_after_it";
    on_a_window(name, |shown| {
        assert!(moving(shown));
        shown.act(|this, window, cx| this.toggle(Popover::Shortcuts, window, cx));
        assert!(!moving(shown), "behind the shortcuts");
        shown.act(|this, window, cx| this.dismiss_menu(window, cx));
        assert!(moving(shown), "after the shortcuts");

        // Dialogs of the component library, such as an enlarged table.
        shown.act(|_, window, cx| {
            window.open_dialog(cx, |dialog, _, _| dialog.title("A table"));
        });
        assert!(!moving(shown), "behind a dialog");
        shown.act(|_, window, cx| window.close_dialog(cx));
        assert!(moving(shown), "after a dialog");

        shown.act(|this, window, cx| this.toggle(Popover::Resources, window, cx));
        assert!(moving(shown), "behind a menu");
    });
}
