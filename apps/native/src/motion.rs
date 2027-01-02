//! How surfaces arrive (docs/design/STYLEGUIDE.md, Motion).
use crate::theme;
use bytebite_code_contracts::MotionPreference;
use gpui::{Animation, AnimationExt, AnyElement, App, ElementId, IntoElement, Pixels, Styled, px};
use std::time::Duration;

/// A CSS `cubic-bezier` at `x`.
fn curve([x1, y1, x2, y2]: [f32; 4], x: f32) -> f32 {
    let at = |a: f32, b: f32, t: f32| {
        let rest = 1. - t;
        3. * rest * rest * t * a + 3. * rest * t * t * b + t * t * t
    };
    let (mut low, mut high) = (0_f32, 1_f32);
    for _ in 0..16 {
        let middle = (low + high) / 2.;
        if at(x1, x2, middle) < x {
            low = middle;
        } else {
            high = middle;
        }
    }
    at(y1, y2, (low + high) / 2.)
}

/// The curve that surfaces arrive on, for a view that moves by itself.
pub fn ease_out(x: f32) -> f32 {
    curve(theme::MOTION_EASE_OUT, x)
}

fn arrive<E: IntoElement + Styled + 'static>(
    id: impl Into<ElementId>,
    surface: E,
    ms: u64,
    from: Pixels,
    motion: MotionPreference,
    cx: &App,
) -> AnyElement {
    if theme::motion_reduced(motion, cx.reduce_motion()) {
        return surface.into_any_element();
    }
    let animation =
        Animation::new(Duration::from_millis(ms)).with_easing(|x| curve(theme::MOTION_EASE_OUT, x));
    surface
        .with_animation(id, animation, move |surface, shown| {
            surface
                .relative()
                .top(from * (1. - shown))
                .opacity(shown.clamp(0., 1.))
        })
        .into_any_element()
}

/// A menu or popover, from the side that it is anchored to. `below` its
/// anchor it comes down, above it comes up.
pub fn floating<E: IntoElement + Styled + 'static>(
    id: impl Into<ElementId>,
    surface: E,
    below: bool,
    motion: MotionPreference,
    cx: &App,
) -> AnyElement {
    let from = px(if below { -4. } else { 4. });
    arrive(id, surface, theme::MOTION_BASE_MS, from, motion, cx)
}

/// A dialog in the middle of the window.
pub fn dialog<E: IntoElement + Styled + 'static>(
    id: impl Into<ElementId>,
    surface: E,
    motion: MotionPreference,
    cx: &App,
) -> AnyElement {
    arrive(id, surface, theme::MOTION_SLOW_MS, px(6.), motion, cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_start_and_end_at_rest_and_follow_css() {
        for points in [theme::MOTION_EASE, theme::MOTION_EASE_OUT] {
            assert!(curve(points, 0.).abs() < 0.001);
            assert!((curve(points, 1.) - 1.).abs() < 0.001);
        }
        // cubic-bezier(0.16, 1, 0.3, 1) is most of the way there early.
        assert!(curve(theme::MOTION_EASE_OUT, 0.3) > 0.8);
        // The settling curve passes its end once.
        assert!((1..100).any(|x| curve(theme::MOTION_EASE_SETTLE, x as f32 / 100.) > 1.01));
    }
}
