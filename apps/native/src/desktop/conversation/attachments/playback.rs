//! An animated picture shows each frame for that frame's own time. A view of
//! its own keeps a frame change from drawing the window more often than that.
use super::*;

pub(super) struct Playback {
    image: Arc<RenderImage>,
    frame: usize,
    next: Option<(Instant, Task<()>)>,
}

impl Playback {
    pub(super) fn new(image: Arc<RenderImage>) -> Self {
        Self {
            image,
            frame: 0,
            next: None,
        }
    }

    fn schedule(&mut self, due: Instant, window: &Window, cx: &mut Context<Self>) {
        let wait = due.saturating_duration_since(cx.background_executor().now());
        let task = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update_in(cx, |this, window, cx| this.advance(window, cx));
        });
        self.next = Some((due, task));
    }

    fn plays(window: &Window, cx: &App) -> bool {
        window.is_window_active() && window.is_visible() && !cx.reduce_motion()
    }

    fn advance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((due, _)) = self.next.take() else {
            return;
        };
        // The frame that restores the window starts it again.
        if !Self::plays(window, cx) {
            return;
        }
        self.frame = (self.frame + 1) % self.image.frame_count();
        let delay = Duration::from(self.image.delay(self.frame));
        // Count from the planned time, so late timers do not add up. After a
        // longer stall go on from now instead of racing through the frames.
        let now = cx.background_executor().now();
        let next = Some(due + delay).filter(|next| *next > now);
        self.schedule(next.unwrap_or(now + delay), window, cx);
        cx.notify();
    }
}

impl Render for Playback {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !Self::plays(window, cx) {
            self.next = None;
        } else if self.next.is_none() {
            let delay = Duration::from(self.image.delay(self.frame));
            let now = cx.background_executor().now();
            self.schedule(now + delay, window, cx);
        }
        let (image, frame) = (self.image.clone(), self.frame);
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let fitted = ObjectFit::Contain.get_bounds(bounds, image.size(frame));
                let _ = window.paint_image(bounds, fitted, Corners::default(), image, frame, false);
            },
        )
        .size_full()
    }
}

#[cfg(all(test, feature = "driver"))]
mod tests {
    use super::*;
    // `gpui::test` expands to this one, not to the glob import of itself.
    use ::core::prelude::v1::test;
    use gpui::TestAppContext;

    #[gpui::test]
    fn frames_keep_their_own_times_and_draw_nothing_between_them(cx: &mut TestAppContext) {
        let frame = |ms| {
            image::Frame::from_parts(
                image::RgbaImage::new(2, 2),
                0,
                0,
                image::Delay::from_saturating_duration(Duration::from_millis(ms)),
            )
        };
        let image = Arc::new(RenderImage::new(vec![frame(100), frame(300)]));
        let (view, cx) = cx.add_window_view(|_, _| Playback::new(image));
        let draws = std::rc::Rc::new(std::cell::Cell::new(0));
        let count = draws.clone();
        let _count = cx.update(|_, cx| cx.observe(&view, move |_, _| count.set(count.get() + 1)));
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        let mut shown = Vec::new();
        for _ in 0..16 {
            shown.push(view.read_with(cx, |view, _| view.frame));
            cx.executor().advance_clock(Duration::from_millis(50));
            cx.run_until_parked();
        }
        assert_eq!(shown, [0, 0, 1, 1, 1, 1, 1, 1, 0, 0, 1, 1, 1, 1, 1, 1]);
        assert_eq!(draws.get(), 4);

        cx.update(|_, cx| cx.set_reduce_motion(true));
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_secs(2));
        cx.run_until_parked();
        assert_eq!(draws.get(), 4);
    }
}
