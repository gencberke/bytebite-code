//! What the file cards of one conversation show. Only a painted card is read,
//! one at a time, and a file that opens takes the turn of a card.
use bytebite_code_native::inspector::CardPreview;
use bytebite_code_native_client::workspace_access::LocalWorkspace;
use gpui::{Bounds, Context, Pixels, Styled, Task, Window, canvas};
use std::collections::VecDeque;

/// Each holds at most about a megabyte of pixels.
const KEPT: usize = 12;

/// A later Turn that leaves the same file reads it again.
#[derive(Clone, PartialEq, Eq)]
pub(in crate::desktop) struct Key {
    pub turn: String,
    pub path: String,
}

pub(in crate::desktop) struct Previews {
    engine: LocalWorkspace,
    session: String,
    /// The oldest first.
    read: VecDeque<(Key, CardPreview)>,
    reading: Option<(Key, Task<()>)>,
    held: bool,
}

impl Previews {
    pub fn new(engine: LocalWorkspace, cx: &mut Context<Self>) -> Self {
        cx.on_release(|this, cx| {
            for (_, preview) in this.read.drain(..) {
                preview.release(cx);
            }
        })
        .detach();
        Self {
            engine,
            session: String::new(),
            read: VecDeque::new(),
            reading: None,
            held: false,
        }
    }

    #[cfg(test)]
    pub fn read_from(&mut self, engine: LocalWorkspace) {
        self.engine = engine;
    }

    pub fn get(&self, key: &Key) -> Option<&CardPreview> {
        self.read
            .iter()
            .find(|(read, _)| read == key)
            .map(|(_, preview)| preview)
    }

    /// Drops everything when the conversation shows another Session or none.
    pub fn show(&mut self, session: &str, cx: &mut Context<Self>) {
        if self.session == session {
            return;
        }
        session.clone_into(&mut self.session);
        self.reading = None;
        for (_, preview) in self.read.drain(..) {
            preview.release(cx);
        }
    }

    /// The opened file needs the workers. Cards wait until it closes.
    pub fn hold(&mut self, held: bool, cx: &mut Context<Self>) {
        if self.held != held {
            self.held = held;
            self.reading = None;
            cx.notify();
        }
    }

    /// Asks for this card's preview when the card is painted in sight.
    pub fn watch(&self, key: Key, cx: &Context<Self>) -> impl gpui::IntoElement + use<> {
        let weak = cx.weak_entity();
        canvas(
            |_, _, _| (),
            move |bounds: Bounds<Pixels>, _, window: &mut Window, cx| {
                if !window.is_visible()
                    || bounds.intersect(&window.content_mask().bounds).is_empty()
                {
                    return;
                }
                window.defer(cx, move |_, cx| {
                    let _ = weak.update(cx, |this, cx| this.load(key, cx));
                });
            },
        )
        .absolute()
        .inset_0()
        .size_full()
    }

    fn load(&mut self, key: Key, cx: &mut Context<Self>) {
        if self.held || self.reading.is_some() || self.get(&key).is_some() {
            return;
        }
        let read = CardPreview::read(
            self.engine.clone(),
            self.session.clone(),
            key.path.clone(),
            cx.svg_renderer(),
        );
        let loaded = key.clone();
        let task = cx.spawn(async move |this, cx| {
            let mut preview = read.await;
            let _ = this.update(cx, |this, cx| {
                this.reading = None;
                preview.mount(cx);
                this.read.push_back((loaded, preview));
                if this.read.len() > KEPT
                    && let Some((_, old)) = this.read.pop_front()
                {
                    old.release(cx);
                }
                cx.notify();
            });
        });
        self.reading = Some((key, task));
    }
}
