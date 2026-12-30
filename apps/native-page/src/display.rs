//! The only X server visible to this process lives in the private namespace.
//! Real input events reach the web view without using a page-side bridge.
use crate::{
    page::Page,
    protocol::{FRAME, Input, MAX_HEIGHT, MAX_PAGE, MAX_WIDTH, frame_length, video},
};
use gtk::{glib, prelude::*};
use std::{
    cell::Cell,
    io::{self, BufRead, Read, Write},
    process::{Command, Stdio},
    rc::Rc,
    time::Duration,
};
use x11rb::{
    connection::Connection,
    protocol::{
        xproto::{
            BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, ConnectionExt as _, ImageFormat,
            KEY_PRESS_EVENT, KEY_RELEASE_EVENT, MOTION_NOTIFY_EVENT,
        },
        xtest::ConnectionExt as _,
    },
    rust_connection::RustConnection,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub fn signal(code: u8) {
    write_status(&[code]);
}

pub fn playback_time(ms: u64) {
    let mut status = [video::TIME; 9];
    status[1..].copy_from_slice(&ms.to_le_bytes());
    write_status(&status);
}

fn write_status(status: &[u8]) {
    let mut output = io::stdout().lock();
    if output
        .write_all(status)
        .and_then(|_| output.flush())
        .is_err()
    {
        std::process::exit(1);
    }
}

struct Display {
    server: RustConnection,
    root: u32,
    keys: Vec<(u32, u8, bool)>,
    size: Cell<Option<(u16, u16)>>,
    scheduled: Cell<bool>,
}

impl Display {
    fn connect() -> Result<Self> {
        let (server, screen) = RustConnection::connect(None)?;
        let setup = server.setup();
        let root = setup.roots[screen].root;
        let first = setup.min_keycode;
        let mapping = server
            .get_keyboard_mapping(first, setup.max_keycode - first + 1)?
            .reply()?;
        let mut keys = Vec::new();
        for (index, group) in mapping
            .keysyms
            .chunks(mapping.keysyms_per_keycode.into())
            .enumerate()
        {
            for (level, symbol) in group.iter().take(2).enumerate() {
                if *symbol != 0 {
                    keys.push((*symbol, first + index as u8, level == 1));
                }
            }
        }
        Ok(Self {
            server,
            root,
            keys,
            size: Cell::new(None),
            scheduled: Cell::new(false),
        })
    }

    fn draw(self: &Rc<Self>) {
        // No polling on a static page. Coalesce invalidations to at most 15 fps.
        if self.size.get().is_none() || self.scheduled.replace(true) {
            return;
        }
        let display = self.clone();
        glib::timeout_add_local_once(Duration::from_millis(67), move || {
            display.scheduled.set(false);
            if let Some((width, height)) = display.size.get()
                && display.capture(width, height).is_err()
            {
                std::process::exit(1);
            }
        });
    }

    fn capture(&self, width: u16, height: u16) -> Result<()> {
        let mut image = self
            .server
            .get_image(
                ImageFormat::Z_PIXMAP,
                self.root,
                0,
                0,
                width,
                height,
                u32::MAX,
            )?
            .reply()?;
        if image.depth != 24 || frame_length(width, height) != Some(image.data.len()) {
            return Err("Unexpected Xvfb format".into());
        }
        // Xvfb's little-endian 24-bit visual uses four bytes per pixel.
        for pixel in image.data.chunks_exact_mut(4) {
            pixel[3] = 255;
        }
        let mut output = io::stdout().lock();
        output.write_all(&[FRAME])?;
        output.write_all(&width.to_le_bytes())?;
        output.write_all(&height.to_le_bytes())?;
        output.write_all(&image.data)?;
        output.flush()?;
        Ok(())
    }

    fn event(&self, kind: u8, detail: u8, x: i16, y: i16) -> Result<()> {
        self.server
            .xtest_fake_input(kind, detail, 0, self.root, x, y, 0)?;
        Ok(())
    }

    fn key(&self, key: &str, shift: bool) -> Result<()> {
        let symbol = match key {
            "escape" => 0xff1b,
            "enter" => 0xff0d,
            "tab" => 0xff09,
            "space" => 32,
            "backspace" => 0xff08,
            "delete" => 0xffff,
            "left" => 0xff51,
            "up" => 0xff52,
            "right" => 0xff53,
            "down" => 0xff54,
            "home" => 0xff50,
            "end" => 0xff57,
            "pageup" => 0xff55,
            "pagedown" => 0xff56,
            _ if key.len() == 1 => u32::from(key.as_bytes()[0]),
            _ => return Ok(()),
        };
        if let Some(&(_, code, level)) = self.keys.iter().find(|(sym, _, _)| *sym == symbol) {
            let upper = level || shift;
            if upper {
                self.event(KEY_PRESS_EVENT, 50, 0, 0)?;
            }
            self.event(KEY_PRESS_EVENT, code, 0, 0)?;
            self.event(KEY_RELEASE_EVENT, code, 0, 0)?;
            if upper {
                self.event(KEY_RELEASE_EVENT, 50, 0, 0)?;
            }
        }
        Ok(())
    }

    fn input(&self, input: Input, window: &gtk::Window, page: &Page) -> Result<()> {
        match input {
            Input::Page(html) => page.show(html),
            Input::VideoChunk { content, last } => page.video_chunk(content, last),
            Input::PauseVideo => page.pause_video(),
            Input::Size(w, h) if frame_length(w, h).is_some() => {
                self.size.set(Some((w, h)));
                window.resize(w.into(), h.into());
                window.show_all();
                page.view.grab_focus();
                page.view.queue_draw();
            }
            Input::Size(_, _) => return Err("Invalid viewport".into()),
            Input::Hide => {
                self.size.set(None);
                window.hide();
            }
            Input::Pointer(x, y, down) => {
                self.event(MOTION_NOTIFY_EVENT, 0, x as i16, y as i16)?;
                if let Some(down) = down {
                    self.event(
                        if down {
                            BUTTON_PRESS_EVENT
                        } else {
                            BUTTON_RELEASE_EVENT
                        },
                        1,
                        0,
                        0,
                    )?;
                }
            }
            Input::Scroll(lines) => {
                let button = if lines > 0 { 4 } else { 5 };
                for _ in 0..lines.unsigned_abs().min(8) {
                    self.event(BUTTON_PRESS_EVENT, button, 0, 0)?;
                    self.event(BUTTON_RELEASE_EVENT, button, 0, 0)?;
                }
            }
            Input::Key { key, shift } => self.key(&key, shift)?,
        }
        self.server.flush()?;
        Ok(())
    }
}

pub fn run() -> Result<()> {
    let mut xvfb = Command::new("/usr/bin/Xvfb")
        .args([
            ":9",
            "-screen",
            "0",
            &format!("{MAX_WIDTH}x{MAX_HEIGHT}x24"),
            "-nolisten",
            "tcp",
            "-noreset",
            "-extension",
            "GLX",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()?;
    let display = (0..100)
        .find_map(|_| {
            if let Ok(display) = Display::connect() {
                return Some(Rc::new(display));
            }
            std::thread::sleep(Duration::from_millis(15));
            None
        })
        .ok_or("Private display failed")?;
    gtk::init()?;
    let page = Page::new().ok_or("WebKit isolation unavailable")?;
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_decorated(false);
    window.move_(0, 0);
    window.set_default_size(640, 360);
    window.add(&page.view);
    let paint = display.clone();
    page.view.connect_draw(move |_, _| {
        paint.draw();
        glib::Propagation::Proceed
    });
    window.show_all();

    let (send, receive) = async_channel::bounded(16);
    std::thread::spawn(move || {
        let mut input = io::stdin().lock();
        loop {
            // A JSON string may escape each UTF-8 byte as six ASCII bytes.
            let mut line = Vec::new();
            let mut bounded = input.by_ref().take((6 * MAX_PAGE + 512) as u64);
            if !matches!(bounded.read_until(b'\n', &mut line), Ok(n) if n > 0) {
                break;
            }
            let Ok(command) = serde_json::from_slice::<Input>(&line) else {
                break;
            };
            if matches!(&command, Input::VideoChunk { .. }) && line.len() >= MAX_PAGE {
                break;
            }
            if send.send_blocking(command).is_err() {
                break;
            }
        }
    });
    glib::MainContext::default().spawn_local(async move {
        while let Ok(command) = receive.recv().await {
            if display.input(command, &window, &page).is_err() {
                break;
            }
        }
        gtk::main_quit();
    });
    gtk::main();
    let _ = xvfb.kill();
    let _ = xvfb.wait();
    Ok(())
}
