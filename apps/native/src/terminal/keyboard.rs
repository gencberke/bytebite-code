use super::*;
use gpui_component::input::InputEvent;

const TOO_LONG: &str = "Paste up to 256 KiB including terminal delimiters.";
pub(super) const CONTEXT: &str = "RemoteTerminalGrid";

fn cursor(code: char, app: bool) -> Vec<u8> {
    vec![27, if app { b'O' } else { b'[' }, code as u8]
}

// The panel's Ctrl is a one-shot modifier, including when the next key
// produces an escape sequence. Never split a sequence into individual keys.
fn control_key(control: &mut bool, bytes: &[u8]) -> Option<u8> {
    if !std::mem::take(control) {
        return None;
    }
    match bytes {
        [byte] if byte.is_ascii() => Some(byte.to_ascii_uppercase() & 31),
        _ => None,
    }
}

fn paste_data(value: &str, bracketed: bool, pending: usize) -> Result<String, &'static str> {
    if value.len() > PENDING {
        return Err(TOO_LONG);
    }
    if value
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\r' | '\n' | '\t'))
    {
        return Err("Paste plain text without control sequences.");
    }
    let text = value.replace("\r\n", "\r").replace('\n', "\r");
    let data = if bracketed {
        format!("\x1b[200~{text}\x1b[201~")
    } else {
        text
    };
    if data.len() > PENDING {
        return Err(TOO_LONG);
    }
    if data.len() > PENDING.saturating_sub(pending) {
        return Err("Wait for the previous input before pasting.");
    }
    Ok(data)
}

impl Terminal {
    pub fn focused(&self, window: &Window) -> bool {
        self.focus.is_focused(window) && self.pane.as_ref().is_some_and(Pane::interactive)
    }

    // GPUI dispatches application shortcuts before key-down listeners. Only
    // intercept shell keys in this grid, never in the paste or name editors.
    fn before_shortcuts(stroke: &Keystroke) -> bool {
        // Ctrl+Tab belongs to the workspace. Preserve AltGr's native text event.
        if stroke.modifiers.alt || stroke.modifiers.platform {
            return false;
        }
        stroke.modifiers.control != (stroke.key == "tab")
    }

    pub(super) fn keys(cx: &mut Context<Self>) -> Subscription {
        let weak = cx.weak_entity();
        cx.intercept_keystrokes(move |event, w, cx| {
            let stroke = &event.keystroke;
            if !event.context_stack.iter().any(|key| key.contains(CONTEXT))
                || !Self::before_shortcuts(stroke)
            {
                return;
            }
            let _ = weak.update(cx, |this, cx| {
                this.handle_key(
                    &KeyDownEvent {
                        keystroke: stroke.clone(),
                        is_held: false,
                        prefer_character_input: matches!(
                            event.input_preference,
                            InputPreference::CharacterInput
                        ),
                    },
                    w,
                    cx,
                );
            });
        })
    }

    pub(super) fn panel_key(
        &mut self,
        generation: u64,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if generation != self.generation || !window.is_window_active() {
            return;
        }
        let Some(p) = self.pane.as_mut().filter(|p| p.interactive()) else {
            return;
        };
        self.focus.focus(window, cx);
        if key == "Ctrl" {
            p.control = !p.control;
            cx.notify();
            return;
        }
        let bytes = match key {
            "Ctrl+C" => vec![3],
            "Esc" => vec![27],
            "Tab" => vec![9],
            "Left" => cursor('D', p.parser.screen().application_cursor()),
            "Down" => cursor('B', p.parser.screen().application_cursor()),
            "Up" => cursor('A', p.parser.screen().application_cursor()),
            "Right" => cursor('C', p.parser.screen().application_cursor()),
            _ => return,
        };
        self.send_key(&bytes, cx);
    }

    fn send_key(&mut self, bytes: &[u8], cx: &mut Context<Self>) {
        let Some(p) = self.pane.as_mut().filter(|p| p.interactive()) else {
            return;
        };
        if p.control {
            cx.notify();
        }
        if let Some(byte) = control_key(&mut p.control, bytes) {
            self.enqueue(&[byte], cx);
        } else {
            self.enqueue(bytes, cx);
        }
    }

    pub(super) fn key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !Self::before_shortcuts(&event.keystroke) {
            self.handle_key(event, window, cx);
        }
    }

    fn handle_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !window.is_window_active() || !self.focus.is_focused(window) {
            return;
        }
        let stroke = &event.keystroke;
        let mods = stroke.modifiers;
        let key = stroke.key.as_str();
        let clipboard =
            (cfg!(target_os = "macos") && mods.platform) || (mods.control && mods.shift);
        if clipboard && key == "c" {
            self.copy(true, cx);
        } else if !self.focused(window) {
            return;
        } else if (clipboard && key == "v") || (mods.shift && key == "insert") {
            self.begin_paste(true, window, cx);
        } else if mods.platform {
            return;
        } else if mods.shift && matches!(key, "pageup" | "pagedown") {
            let rows = self
                .pane
                .as_ref()
                .map_or(1, |p| p.parser.screen().size().0 as i32);
            self.scroll(if key == "pageup" { rows } else { -rows }, cx);
        } else {
            let app = self
                .pane
                .as_ref()
                .is_some_and(|p| p.parser.screen().application_cursor());
            let Some(bytes) = encode(event, app) else {
                return;
            };
            self.send_key(&bytes, cx);
        }
        window.prevent_default();
        cx.stop_propagation();
    }

    pub(super) fn scroll(&mut self, lines: i32, cx: &mut Context<Self>) {
        if let Some(p) = &mut self.pane
            && lines != 0
        {
            let screen = p.parser.screen_mut();
            let next = screen.scrollback().saturating_add_signed(lines as isize);
            let old = screen.scrollback();
            screen.set_scrollback(next);
            if screen.scrollback() != old {
                p.selection = None;
                cx.notify();
            }
        }
    }

    pub(super) fn begin_paste(
        &mut self,
        from_clipboard: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(p) = self.pane.as_mut().filter(|p| p.interactive()) else {
            return;
        };
        self.error = None;
        let text = if from_clipboard {
            cx.read_from_clipboard()
                .and_then(|item| item.text())
                .unwrap_or_default()
        } else {
            String::new()
        };
        if text.len() > PENDING {
            self.error = Some(TOO_LONG.into());
            cx.notify();
            return;
        }
        let editor = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 5)
                .submit_on_enter(false)
                .placeholder("Paste text here")
                .default_value(text)
        });
        let mut accepted = editor.read(cx).text().clone();
        p.paste_listener = Some(cx.subscribe_in(
            &editor,
            window,
            move |this, editor, event: &InputEvent, w, cx| {
                if !matches!(event, InputEvent::Change)
                    || this.pane.as_ref().and_then(|p| p.paste.as_ref()) != Some(editor)
                {
                    return;
                }
                if editor.read(cx).text().len() > PENDING {
                    this.error = Some(TOO_LONG.into());
                    editor.update(cx, |edit, cx| edit.set_value(accepted.to_string(), w, cx));
                } else {
                    accepted = editor.read(cx).text().clone();
                }
                cx.notify();
            },
        ));
        editor.update(cx, |editor, cx| editor.focus(window, cx));
        p.control = false;
        p.paste = Some(editor);
        cx.notify();
    }

    pub(super) fn paste(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.pane.as_mut().filter(|p| p.ready && !p.confirm_close) else {
            return;
        };
        let Some(editor) = p.paste.as_ref() else {
            return;
        };
        if editor.read(cx).is_composing() || editor.read(cx).text().len() > PENDING {
            return;
        }
        let value = editor.read(cx).value();
        if value.is_empty() {
            return;
        }
        let data = match paste_data(&value, p.parser.screen().bracketed_paste(), p.pending.len()) {
            Ok(data) => data,
            Err(message) => {
                self.error = Some(message.into());
                cx.notify();
                return;
            }
        };
        p.cancel_paste();
        self.error = None;
        self.focus.focus(window, cx);
        cx.notify();
        self.enqueue(data.as_bytes(), cx);
    }
}

fn encode(event: &KeyDownEvent, app: bool) -> Option<Vec<u8>> {
    let stroke = &event.keystroke;
    let m = stroke.modifiers;
    let key = stroke.key.as_str();
    let modifier = 1 + u8::from(m.shift) + 2 * u8::from(m.alt) + 4 * u8::from(m.control);
    if let Some(code) = match key {
        "up" => Some('A'),
        "down" => Some('B'),
        "right" => Some('C'),
        "left" => Some('D'),
        "home" => Some('H'),
        "end" => Some('F'),
        "f1" => Some('P'),
        "f2" => Some('Q'),
        "f3" => Some('R'),
        "f4" => Some('S'),
        _ => None,
    } {
        return Some(if modifier > 1 {
            format!("\x1b[1;{modifier}{code}").into_bytes()
        } else {
            cursor(code, app || key.starts_with('f'))
        });
    }
    if let Some(n) = match key {
        "insert" => Some(2),
        "delete" => Some(3),
        "pageup" => Some(5),
        "pagedown" => Some(6),
        "f5" => Some(15),
        "f6" => Some(17),
        "f7" => Some(18),
        "f8" => Some(19),
        "f9" => Some(20),
        "f10" => Some(21),
        "f11" => Some(23),
        "f12" => Some(24),
        _ => None,
    } {
        return Some(
            if modifier > 1 {
                format!("\x1b[{n};{modifier}~")
            } else {
                format!("\x1b[{n}~")
            }
            .into_bytes(),
        );
    }
    let mut data = match key {
        "enter" | "return" => vec![b'\r'],
        "escape" => vec![27],
        "tab" if m.shift => b"\x1b[Z".to_vec(),
        "tab" => vec![b'\t'],
        "backspace" => vec![if m.control { 8 } else { 127 }],
        _ if m.control && !event.prefer_character_input => {
            let b = match key {
                "space" | "@" | "2" => 0,
                "?" | "8" => 127,
                "3" => 27,
                "4" => 28,
                "5" => 29,
                "6" => 30,
                "7" | "-" => 31,
                _ if key.len() == 1
                    && (b'@'..=b'_').contains(&key.as_bytes()[0].to_ascii_uppercase()) =>
                {
                    key.as_bytes()[0] & 31
                }
                _ => return None,
            };
            vec![b]
        }
        "space" => vec![b' '],
        _ => {
            let text = stroke
                .key_char
                .as_deref()
                .or_else(|| (key.chars().count() == 1).then_some(key))?;
            if text.chars().any(char::is_control) {
                return None;
            }
            text.as_bytes().to_vec()
        }
    };
    if m.alt
        && !event.prefer_character_input
        && !(cfg!(target_os = "macos") && stroke.key_char.is_some())
    {
        data.insert(0, 27);
    }
    Some(data)
}

#[cfg(test)]
mod tests {
    use super::{PENDING, control_key, cursor, paste_data};

    #[test]
    fn control_is_consumed_by_exactly_one_key_and_preserves_arrow_sequences() {
        let mut control = true;
        assert_eq!(control_key(&mut control, b"c"), Some(3));
        assert_eq!(control_key(&mut control, b"c"), None);
        control = true;
        assert_eq!(control_key(&mut control, &cursor('A', true)), None);
        assert_eq!(control_key(&mut control, b"d"), None);
        assert_eq!(cursor('A', true), b"\x1bOA");
        assert_eq!(cursor('D', false), b"\x1b[D");
    }

    #[test]
    fn paste_preserves_multibyte_text_and_reserves_the_entire_frame() {
        let paste = paste_data("ç\r\n文\n", true, 0).unwrap();
        assert_eq!(paste, "\x1b[200~ç\r文\r\x1b[201~");
        assert!(paste_data("ç\r\n文\n", true, PENDING - paste.len()).is_ok());
        assert!(paste_data("ç\r\n文\n", true, PENDING - paste.len() + 1).is_err());
        assert!(paste_data("a\x1b[201~\n", true, 0).is_err());
        assert!(paste_data(&"x".repeat(PENDING), true, 0).is_err());
        assert!(paste_data(&"x".repeat(PENDING), false, 0).is_ok());
    }
}
