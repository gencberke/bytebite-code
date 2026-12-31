//! One notice for the window. The caller decides which failures take precedence.
use gpui::{App, Entity};

#[derive(Default)]
pub struct Notices {
    pub text: Option<String>,
}

pub trait NoticeSink {
    fn show(&self, message: String, cx: &mut App);
    fn first(&self, message: String, cx: &mut App);
    fn clear(&self, cx: &mut App);
}

impl NoticeSink for Entity<Notices> {
    fn show(&self, message: String, cx: &mut App) {
        self.update(cx, |notice, cx| {
            notice.text = Some(message);
            cx.notify();
        });
    }

    fn first(&self, message: String, cx: &mut App) {
        if self.read(cx).text.is_none() {
            self.show(message, cx);
        }
    }

    fn clear(&self, cx: &mut App) {
        self.update(cx, |notice, cx| {
            notice.text = None;
            cx.notify();
        });
    }
}
