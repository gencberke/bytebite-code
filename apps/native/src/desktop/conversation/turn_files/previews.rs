//! What the file cards of one conversation show. Only a painted card is read,
//! one at a time, and a file that opens takes the turn of a card.
use bytebite_code_native::inspector::CardPreview;
use bytebite_code_native_client::workspace_access::LocalWorkspace;
use gpui::{App, Bounds, Context, Entity, Pixels, Styled, Task, Window, canvas};
use std::{cell::RefCell, collections::VecDeque, rc::Rc};

/// Each holds at most about a megabyte of pixels.
pub(super) const LIMIT: usize = 12;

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
    reading: Option<Task<()>>,
    /// Cards painted together, including those from other Turns.
    visible: Rc<RefCell<Vec<Key>>>,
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
            visible: Rc::default(),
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
        self.visible.borrow_mut().clear();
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

    /// Decide once after paint, when the other cards in view are known.
    pub fn watch(
        view: &Entity<Self>,
        key: Key,
        cx: &App,
    ) -> Option<impl gpui::IntoElement + use<>> {
        let this = view.read(cx);
        // Until the cache fills there is no need to protect a loaded card
        // from eviction, so it needs no paint hook.
        if this.held
            || this.reading.is_some()
            || (this.read.len() < LIMIT && this.get(&key).is_some())
        {
            return None;
        }
        let weak = view.downgrade();
        let visible = this.visible.clone();
        Some(
            canvas(
                |_, _, _| (),
                move |bounds: Bounds<Pixels>, _, window: &mut Window, cx| {
                    let clipped = bounds.intersect(&window.content_mask().bounds);
                    if !window.is_visible() || clipped.is_empty() {
                        return;
                    }
                    let mut cards = visible.borrow_mut();
                    if cards.is_empty() {
                        let frame = visible.clone();
                        window.defer(cx, move |_, cx| {
                            let mut cards = frame.borrow_mut();
                            let _ = weak.update(cx, |this, cx| this.load(&cards, cx));
                            cards.clear();
                        });
                    }
                    cards.push(key);
                },
            )
            .absolute()
            .inset_0()
            .size_full(),
        )
    }

    fn load(&mut self, visible: &[Key], cx: &mut Context<Self>) {
        if self.held || self.reading.is_some() {
            return;
        }
        let Some(key) = visible.iter().find(|key| self.get(key).is_none()) else {
            return;
        };
        // Several Turns can share the viewport. Replacing a card still in
        // sight would request it again on the next frame.
        let evict = if self.read.len() == LIMIT {
            let Some(slot) = self.read.iter().position(|(old, _)| !visible.contains(old)) else {
                return;
            };
            Some(slot)
        } else {
            None
        };
        let read = CardPreview::read(
            self.engine.clone(),
            self.session.clone(),
            key.path.clone(),
            cx.svg_renderer(),
        );
        let loaded = key.clone();
        self.reading = Some(cx.spawn(async move |this, cx| {
            let mut preview = read.await;
            let _ = this.update(cx, |this, cx| {
                this.reading = None;
                if let Some((_, old)) = evict.and_then(|slot| this.read.remove(slot)) {
                    old.release(cx);
                }
                preview.mount(cx);
                this.read.push_back((loaded, preview));
                cx.notify();
            });
        }));
    }
}
