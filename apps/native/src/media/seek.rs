//! A slider and its deferred work live exactly as long as their playback.
use super::*;
use gpui_component::slider::Slider;
use std::time::{Duration, Instant};

pub(super) struct SeekBar {
    slider: Entity<SliderState>,
    gesture: SeekGesture,
    trailing: Option<Task<()>>,
    /// The painted track, in device pixels.
    width: std::rc::Rc<std::cell::Cell<f32>>,
    _events: Subscription,
}

impl SeekBar {
    pub(super) fn new(owner: u64, window: &mut Window, cx: &mut Context<Media>) -> Self {
        let slider = cx.new(|_| SliderState::new().min(0.).max(1.).step(0.01));
        let events = cx.subscribe_in(
            &slider,
            window,
            move |view, _, event: &SliderEvent, window, cx| {
                if let Some(active) = view.audio.as_mut().filter(|a| a.player.id() == owner)
                    && audio::current(owner)
                {
                    active.seek_event(event, window, cx);
                }
            },
        );
        Self {
            slider,
            gesture: Default::default(),
            trailing: None,
            width: Default::default(),
            _events: events,
        }
    }
}

const SEEK_PAUSE: Duration = Duration::from_millis(150);

/// An unpainted track has no width yet, so any change counts.
fn thumb_moves(share: f32, width: f32) -> bool {
    width <= 0. || share * width >= 1.
}

#[derive(Default)]
struct SeekGesture {
    pressed: bool,
    held: Option<f32>,
    last_key: Option<Instant>,
}

impl SeekGesture {
    // GPUI commits every keyboard step, but only commits a pointer drag on release.
    fn change(&mut self, value: f32, keyboard: bool, now: Instant) -> Option<f32> {
        self.held = Some(value);
        let previous = self.last_key.take();
        if keyboard {
            self.pressed = false;
            self.last_key = Some(now);
            if previous.is_none_or(|at| now.duration_since(at) >= SEEK_PAUSE) {
                return self.held.take();
            }
        }
        None
    }

    fn finish_keys(&mut self, last: Instant) -> Option<f32> {
        if self.last_key != Some(last) || self.pressed {
            return None;
        }
        self.last_key = None;
        self.held.take()
    }

    fn release(&mut self) -> Option<f32> {
        if self.last_key.is_none() {
            self.held.take()
        } else {
            None
        }
    }
}

impl Playback {
    fn commit_seek(&mut self, seconds: f32) {
        self.position.seconds = seconds;
        self.player.seek(seconds);
    }

    fn seek_event(&mut self, event: &SliderEvent, window: &Window, cx: &mut Context<Media>) {
        let target = match event {
            SliderEvent::Change(value) => {
                self.seek.trailing = None;
                // GPUI records KeyDown, MouseDown/Move or Touch before dispatch.
                // MouseUp need not change modality, so classify Change only.
                let keyboard = window.last_input_was_keyboard();
                let now = Instant::now();
                let immediate = self.seek.gesture.change(value.start(), keyboard, now);
                if keyboard && immediate.is_none() {
                    let owner = self.player.id();
                    let timer = cx.background_executor().timer(SEEK_PAUSE);
                    self.seek.trailing = Some(cx.spawn(async move |view, cx| {
                        timer.await;
                        let _ = view.update(cx, |view, cx| {
                            if let Some(active) = view.audio.as_mut()
                                && active.player.id() == owner
                                && audio::current(owner)
                                && let Some(seconds) = active.seek.gesture.finish_keys(now)
                            {
                                active.commit_seek(seconds);
                                cx.notify();
                            }
                        });
                    }));
                }
                immediate
            }
            SliderEvent::Release(_) => self.seek.gesture.release(),
        };
        if let Some(seconds) = target {
            self.commit_seek(seconds);
        }
        cx.notify();
    }

    pub(super) fn display_seconds(&self) -> f32 {
        self.seek.gesture.held.unwrap_or(self.position.seconds)
    }

    /// Whether the clock or the thumb looks different. The worker reports far
    /// more often than either changes in a long recording.
    pub(super) fn update_position(
        &mut self,
        position: audio::Position,
        window: &mut Window,
        cx: &mut Context<Media>,
    ) -> bool {
        let clock = |playback: &Self| {
            cards::playback_time(playback.display_seconds(), playback.position.duration)
        };
        let before = clock(self);
        self.position = position;
        let mut visible = clock(self) != before;
        if let Some(length) = position.duration
            && self.seek.gesture.held.is_none()
            && !self.seek.gesture.pressed
        {
            let slider = self.seek.slider.read(cx);
            let moved = (position.seconds.min(length) - slider.value().start()).abs();
            let resized = slider.max_value() != length;
            if !resized && !visible && !thumb_moves(moved / length, self.seek.width.get()) {
                return false;
            }
            visible = true;
            self.seek.slider.update(cx, |slider, cx| {
                if resized {
                    slider.set_max(length, window, cx);
                    slider.set_step((length / 100.).min(1.), window, cx);
                }
                slider.set_value(position.seconds.min(length), window, cx);
            });
        }
        visible
    }

    pub(super) fn seek_bar(&self, cx: &Context<Media>) -> gpui::Div {
        let owner = self.player.id();
        // Pressing the thumb emits no Change until it actually moves.
        let release = move |view: &mut Media,
                            event: &gpui::MouseUpEvent,
                            window: &mut Window,
                            cx: &mut Context<Media>| {
            if event.button == gpui::MouseButton::Left
                && let Some(a) = view.audio.as_mut().filter(|a| a.player.id() == owner)
            {
                if !a.seek.gesture.pressed {
                    return;
                }
                a.seek.gesture.pressed = false;
                // If a thumb press interrupted a repeat without moving,
                // discard that preview only once the thumb is released.
                if a.seek.gesture.last_key.take().is_some() && a.seek.gesture.held.take().is_some()
                {
                    a.seek.slider.update(cx, |slider, cx| {
                        slider.set_value(a.position.seconds, window, cx)
                    });
                    cx.notify();
                }
            }
        };
        let width = self.seek.width.clone();
        let measure = gpui::canvas(
            move |bounds, window, _| {
                width.set(bounds.size.width.as_f32() * window.scale_factor());
            },
            |_, _, _, _| {},
        );
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .child(measure.absolute().size_full())
            .capture_any_mouse_down(
                cx.listener(move |view, event: &gpui::MouseDownEvent, _, _| {
                    if event.button == gpui::MouseButton::Left
                        && let Some(a) = view.audio.as_mut().filter(|a| a.player.id() == owner)
                    {
                        a.seek.gesture.pressed = true;
                        a.seek.trailing = None;
                    }
                }),
            )
            .capture_any_mouse_up(cx.listener(release))
            .on_mouse_up_out(gpui::MouseButton::Left, cx.listener(release))
            .child(Slider::new(&self.seek.slider).accessibility_label("Playback position"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_recording_moves_the_thumb_less_often_than_it_reports() {
        let tick = 0.125;
        assert!(!thumb_moves(tick / 300., 400.));
        assert!(thumb_moves(1. / 300., 400.));
        assert!(thumb_moves(tick / 5., 400.));
        assert!(thumb_moves(tick / 300., 0.));
    }

    #[test]
    fn one_keyboard_burst_seeks_at_the_edges_and_drag_takes_over() {
        let mut gesture = SeekGesture::default();
        let start = Instant::now();
        let key = |ms| start + Duration::from_millis(ms);
        assert_eq!(gesture.change(1., true, start), Some(1.));
        assert_eq!(gesture.release(), None);
        for (ms, seconds) in [(50, 2.), (100, 3.), (249, 4.)] {
            assert_eq!(gesture.change(seconds, true, key(ms)), None);
            assert_eq!(gesture.release(), None);
        }
        assert_eq!(gesture.finish_keys(key(100)), None);
        assert_eq!(gesture.finish_keys(key(249)), Some(4.));
        assert_eq!(gesture.finish_keys(key(249)), None);

        assert_eq!(gesture.change(1., true, key(400)), Some(1.));
        assert_eq!(gesture.change(2., true, key(550)), Some(2.));
        assert_eq!(gesture.change(3., true, key(600)), None);
        assert_eq!(gesture.change(4., false, key(610)), None);
        assert_eq!(gesture.finish_keys(key(600)), None);
        assert_eq!(gesture.change(5., false, key(700)), None);
        assert_eq!(gesture.release(), Some(5.));
        assert_eq!(gesture.release(), None);
    }
}
