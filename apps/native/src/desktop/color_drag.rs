//! Dragging a color in Settings, from the slider to the window and the disk.
use super::{
    test_window::{Shown, on_a_window},
    *,
};
use crate::preferences::Page;
use bytebite_code_contracts::AppearancePreferences;
use core::prelude::v1::test;
use gpui_component::slider::{SliderEvent, SliderState};

fn saved(shown: &mut Shown) -> AppearancePreferences {
    shown.read(|this, cx| theme::appearance_from_settings(&this.model.read(cx).settings))
}

fn until_saved(shown: &mut Shown, expected: &AppearancePreferences) {
    for _ in 0..100 {
        if saved(shown) == *expected {
            break;
        }
        shown.settle();
    }
    assert_eq!(&saved(shown), expected);
    shown.read(|this, cx| {
        let preview = this.preferences.read(cx).appearance_preview();
        assert!(preview.is_none(), "the settings did not take over");
        assert_eq!(&cx.global::<Appearance>().preferences, expected);
    });
}

fn drag(shown: &mut Shown, slider: &Entity<SliderState>, to: f32) {
    let slider = slider.clone();
    shown.act(move |_, window, cx| {
        slider.update(cx, |slider, cx| {
            slider.set_value(to, window, cx);
            cx.emit(SliderEvent::Change(to.into()));
        })
    });
}

#[test]
fn a_dragged_color_shows_live_and_saves_where_the_drag_ends() {
    let name = "desktop::color_drag::a_dragged_color_shows_live_and_saves_where_the_drag_ends";
    on_a_window(name, |shown| {
        shown.act(|this, window, cx| {
            this.window_state
                .update(cx, |state, _| state.settings = true);
            this.preferences
                .update(cx, |prefs, cx| prefs.select(Page::Appearance, cx));
            this.sync_surface(window, cx);
        });
        let picker =
            shown.read(|this, cx| this.preferences.read(cx).driver_accent_picker().unwrap());
        let slider = shown.read(|_, cx| picker.read(cx).sliders().lightness().clone());
        let open = |shown: &mut Shown, open| {
            let picker = picker.clone();
            shown.act(move |_, _, cx| picker.update(cx, |picker, cx| picker.set_open(open, cx)));
        };
        open(shown, true);
        let before = saved(shown);
        let mut accents = Vec::new();
        for to in [0.3, 0.5, 0.7] {
            drag(shown, &slider, to);
            accents.push(shown.read(|_, cx| Palette::current(cx).accent));
            assert_eq!(saved(shown), before, "a held slider saved");
        }
        accents.dedup();
        assert_eq!(accents.len(), 3, "the window did not follow the drag");

        let held = slider.clone();
        shown.act(move |_, _, cx| {
            held.update(cx, |_, cx| cx.emit(SliderEvent::Release(0.7.into())))
        });
        let released = shown.read(|_, cx| cx.global::<Appearance>().preferences.clone());
        assert_ne!(released, before);
        until_saved(shown, &released);

        // A popover can close under a held slider, which then reports no release.
        drag(shown, &slider, 0.4);
        let held = shown.read(|_, cx| cx.global::<Appearance>().preferences.clone());
        assert_ne!(held, released);
        open(shown, false);
        until_saved(shown, &held);
    });
}
