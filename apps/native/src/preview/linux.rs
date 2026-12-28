//! A Linux card uses a disposable, isolated GTK worker. Both Wayland and
//! X11 receive ordinary GPUI images and input, never a foreign window.
mod launch;
mod protocol;

use async_channel::Sender;
use gpui::{
    AnyElement, App, Bounds, FocusHandle, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, Point, RenderImage, Styled, Window, canvas, div, px,
};
use image::{Frame, RgbaImage};
use protocol::{
    ESCAPE, FRAME, ISOLATED, Input, LOADED, MAX_HEIGHT, MAX_PAGE, MAX_WIDTH, frame_length,
};
use std::{
    cell::{Cell, RefCell},
    io::{self, Read, Write},
    process::Child,
    rc::Rc,
    sync::Arc,
};

const UNAVAILABLE: &str = "The isolated page renderer is unavailable.";
#[derive(Clone, Copy, PartialEq)]
enum State {
    Starting,
    Isolated,
    Offered,
    Loaded,
    Failed,
}

struct Card {
    failure: Option<Sender<()>>,
    state: Cell<State>,
    input: Sender<Input>,
    bounds: Cell<Option<Bounds<Pixels>>>,
    size: Cell<Option<(u16, u16)>>,
    pressed: Cell<bool>,
    scroll: Cell<f32>,
    focus: FocusHandle,
    frame: RefCell<Option<Arc<RenderImage>>>,
}

pub(crate) struct PageHost {
    child: Option<Child>,
    card: Rc<Card>,
}

impl PageHost {
    pub(crate) fn new(
        window: &mut Window,
        cx: &mut App,
        failure: Option<Sender<()>>,
        on_escape: impl Fn() + 'static,
    ) -> Result<Self, String> {
        let helper = std::env::current_exe()
            .map_err(|_| UNAVAILABLE)?
            .with_file_name("bytebite-code-native-page");
        let mut child = launch::spawn(&helper).map_err(|_| UNAVAILABLE)?;
        let mut stdin = io::BufWriter::new(child.stdin.take().expect("piped page input"));
        let mut stdout = child.stdout.take().expect("piped page output");
        let (input, requests) = async_channel::bounded::<Input>(32);
        let (send, receive) = async_channel::bounded(1);
        let card = Rc::new(Card {
            failure,
            state: Cell::new(State::Starting),
            input,
            bounds: Cell::new(None),
            size: Cell::new(None),
            pressed: Cell::new(false),
            scroll: Cell::new(0.),
            focus: cx.focus_handle(),
            frame: RefCell::new(None),
        });
        let host = Self {
            child: Some(child),
            card,
        };
        std::thread::Builder::new()
            .name("page input".into())
            .spawn(move || {
                while let Ok(command) = requests.recv_blocking() {
                    if serde_json::to_writer(&mut stdin, &command).is_err()
                        || stdin.write_all(b"\n").and_then(|_| stdin.flush()).is_err()
                    {
                        break;
                    }
                }
            })
            .map_err(|_| UNAVAILABLE)?;
        std::thread::Builder::new()
            .name("page frames".into())
            .spawn(move || {
                while let Ok(event) = read_event(&mut stdout) {
                    if send.send_blocking(event).is_err() {
                        break;
                    }
                }
            })
            .map_err(|_| UNAVAILABLE)?;
        let card = Rc::downgrade(&host.card);
        window
            .spawn(cx, async move |cx| {
                while let Ok(event) = receive.recv().await {
                    let Some(card) = card.upgrade() else { return };
                    match (card.state.get(), event) {
                        (State::Starting, Event::Isolated) => card.state.set(State::Isolated),
                        (State::Offered, Event::Loaded) => card.state.set(State::Loaded),
                        (State::Loaded, Event::Escape) => on_escape(),
                        (State::Offered | State::Loaded, Event::Frame(image)) => {
                            if card.size.get().is_none() {
                                continue;
                            }
                            let old = card.frame.replace(Some(image));
                            if cx
                                .update(|window, _| {
                                    if let Some(old) = old {
                                        let _ = window.drop_image(old);
                                    }
                                    window.refresh();
                                })
                                .is_err()
                            {
                                return;
                            }
                        }
                        _ => break,
                    }
                }
                if let Some(card) = card.upgrade() {
                    card.fail();
                    let _ = cx.update(|window, _| window.refresh());
                }
            })
            .detach();
        Ok(host)
    }

    pub(crate) fn isolated(&self) -> Result<bool, String> {
        match self.card.state.get() {
            State::Starting => Ok(false),
            State::Failed => Err(UNAVAILABLE.into()),
            _ => Ok(true),
        }
    }

    pub(crate) fn show(&mut self, page: String) -> Result<(), String> {
        if self.card.state.get() != State::Isolated || page.len() > MAX_PAGE {
            return Err(UNAVAILABLE.into());
        }
        self.card
            .input
            .try_send(Input::Page(page))
            .map_err(|_| UNAVAILABLE)?;
        self.card.state.set(State::Offered);
        Ok(())
    }

    pub(crate) fn loaded(&self) -> Result<bool, String> {
        match self.card.state.get() {
            State::Failed => Err(UNAVAILABLE.into()),
            State::Loaded => Ok(true),
            _ => Ok(false),
        }
    }

    pub(crate) fn hide(&self) {
        self.card.hide();
    }

    #[cfg(feature = "driver")]
    pub(crate) fn observe_child(&self) -> Box<dyn Fn() -> Option<bool>> {
        let weak = Rc::downgrade(&self.card);
        Box::new(move || {
            let card = weak.upgrade()?;
            Some(card.bounds.get().is_some() && card.frame.borrow().is_some())
        })
    }

    // Escape belongs to the document until its key handler has run. The
    // sandbox reports an unconsumed Escape over the stamped control channel.
    pub(crate) fn receives_keys(&self, window: &Window) -> bool {
        self.card.focus.is_focused(window)
    }

    pub(crate) fn element(&self) -> AnyElement {
        let down = self.card.clone();
        let up = down.clone();
        let outside = down.clone();
        let motion = down.clone();
        let scroll = down.clone();
        let key = down.clone();
        let paint = down.clone();
        div()
            .size_full()
            .track_focus(&self.card.focus)
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                down.focus.focus(window, cx);
                down.pressed.set(true);
                down.pointer(event.position, Some(true));
                cx.stop_propagation();
            })
            .on_mouse_move(move |event, _, _| motion.pointer(event.position, None))
            .on_mouse_up(MouseButton::Left, move |event, _, cx| {
                up.release(event.position);
                cx.stop_propagation();
            })
            .on_mouse_up_out(MouseButton::Left, move |event, _, _| {
                outside.release(event.position)
            })
            .on_scroll(move |event, _, cx| {
                let pixels = scroll.scroll.get() + f32::from(event.delta.pixel_delta(px(40.)).y);
                let lines = (pixels / 40.).trunc() as i8;
                scroll.scroll.set(pixels % 40.);
                if lines != 0 {
                    scroll.pointer(event.position, None);
                    scroll.send(Input::Scroll(lines));
                }
                cx.stop_propagation();
            })
            .on_key_down(move |event, _, cx| {
                let stroke = &event.keystroke;
                let modifiers = stroke.modifiers;
                if modifiers.control || modifiers.alt || modifiers.platform || modifiers.function {
                    return;
                }
                key.send(Input::Key {
                    key: stroke
                        .key_char
                        .clone()
                        .unwrap_or_else(|| stroke.key.clone()),
                    shift: modifiers.shift,
                });
                cx.stop_propagation();
            })
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| paint.draw(bounds, window),
                )
                .size_full(),
            )
            .into_any_element()
    }
}

impl Drop for PageHost {
    fn drop(&mut self) {
        self.card.input.close();
        self.card.frame.take();
        if let Some(mut child) = self.child.take() {
            // The namespace's init and all descendants die with bubblewrap.
            // Never wait for a slow or non-yielding document on the UI thread.
            let _ = child.kill();
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
    }
}

impl Card {
    fn fail(&self) {
        if self.state.replace(State::Failed) != State::Failed
            && let Some(sender) = &self.failure
        {
            let _ = sender.try_send(());
        }
    }

    fn send(&self, input: Input) {
        if self.input.try_send(input).is_err() {
            self.fail();
        }
    }

    fn hide(&self) {
        if self.size.take().is_some() {
            self.bounds.set(None);
            self.pressed.set(false);
            self.send(Input::Hide);
        }
    }

    fn draw(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        if !matches!(self.state.get(), State::Offered | State::Loaded)
            || bounds.intersect(&window.content_mask().bounds).is_empty()
        {
            self.hide();
            return;
        }
        let w = f32::from(bounds.size.width);
        let h = f32::from(bounds.size.height);
        let scale = 1f32
            .min(f32::from(MAX_WIDTH) / w)
            .min(f32::from(MAX_HEIGHT) / h);
        let size = (
            (w * scale).round().max(1.) as u16,
            (h * scale).round().max(1.) as u16,
        );
        self.bounds.set(Some(bounds));
        if self.size.replace(Some(size)) != Some(size) {
            self.send(Input::Size(size.0, size.1));
        }
        if let Some(image) = self.frame.borrow().clone() {
            let _ = window.paint_image(bounds, bounds, Default::default(), image, 0, false);
        }
    }

    fn release(&self, point: Point<Pixels>) {
        if self.pressed.replace(false) {
            self.pointer(point, Some(false));
        }
    }

    fn pointer(&self, point: Point<Pixels>, down: Option<bool>) {
        let (Some(bounds), Some((width, height))) = (self.bounds.get(), self.size.get()) else {
            return;
        };
        // Reserve space in the bounded queue for button releases and resizes.
        if down.is_none() && self.input.len() >= 4 {
            return;
        }
        let offset = point - bounds.origin;
        let coordinate = |v: Pixels, length: Pixels, pixels: u16| {
            ((f32::from(v) / f32::from(length) * f32::from(pixels)) as u16).min(pixels - 1)
        };
        self.send(Input::Pointer(
            coordinate(offset.x, bounds.size.width, width),
            coordinate(offset.y, bounds.size.height, height),
            down,
        ));
    }
}

enum Event {
    Isolated,
    Loaded,
    Escape,
    Frame(Arc<RenderImage>),
}

fn read_event(input: &mut impl Read) -> io::Result<Event> {
    let mut code = [0];
    input.read_exact(&mut code)?;
    match code[0] {
        ISOLATED => Ok(Event::Isolated),
        LOADED => Ok(Event::Loaded),
        ESCAPE => Ok(Event::Escape),
        FRAME => {
            let mut header = [0; 4];
            input.read_exact(&mut header)?;
            let width = u16::from_le_bytes([header[0], header[1]]);
            let height = u16::from_le_bytes([header[2], header[3]]);
            let length = frame_length(width, height).ok_or(io::ErrorKind::InvalidData)?;
            let mut bytes = vec![0; length];
            input.read_exact(&mut bytes)?;
            let buffer = RgbaImage::from_raw(width.into(), height.into(), bytes)
                .ok_or(io::ErrorKind::InvalidData)?;
            Ok(Event::Frame(Arc::new(RenderImage::new(vec![Frame::new(
                buffer,
            )]))))
        }
        _ => Err(io::ErrorKind::InvalidData.into()),
    }
}
