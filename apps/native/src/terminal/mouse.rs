//! Encode only live pointer actions requested by the foreground terminal.
//! Shift stays local for selection and scrollback, even in a mouse-aware TUI.
use super::*;
use vt100::{MouseProtocolEncoding as Encoding, MouseProtocolMode as Mode};

#[derive(Clone, Copy)]
pub(super) enum Action {
    Down(MouseButton),
    Move(Option<MouseButton>),
    Up(MouseButton),
    Wheel(i32),
}

#[derive(Default)]
pub(super) struct Tracking {
    pressed: Option<MouseButton>,
    last: Option<(u16, u16, u8)>,
}

fn button_code(button: MouseButton) -> Option<u8> {
    match button {
        MouseButton::Left => Some(0),
        MouseButton::Middle => Some(1),
        MouseButton::Right => Some(2),
        MouseButton::Navigate(_) => None,
    }
}

impl Tracking {
    /// None means the gesture belongs to the local viewport. An empty
    /// report consumes events the current tracking mode does not request.
    fn report(
        &mut self,
        screen: &vt100::Screen,
        action: Action,
        modifiers: Modifiers,
        cell: (u16, u16),
    ) -> Option<Vec<u8>> {
        let mode = screen.mouse_protocol_mode();
        if mode == Mode::None || screen.scrollback() > 0 {
            *self = Self::default();
            return None;
        }
        if modifiers.shift && self.pressed.is_none() {
            return None;
        }
        let mut count = 1;
        let mut code = match action {
            Action::Down(button) => {
                self.pressed = Some(button);
                button_code(button)?
            }
            Action::Up(button) => {
                if self.pressed != Some(button) {
                    return None;
                }
                self.pressed = None;
                self.last = None;
                if mode == Mode::Press {
                    return Some(Vec::new());
                }
                button_code(button)?
            }
            Action::Move(pressed) => {
                if pressed != self.pressed
                    || (mode != Mode::AnyMotion
                        && !(mode == Mode::ButtonMotion && pressed.is_some()))
                {
                    return None;
                }
                32 + pressed.and_then(button_code).unwrap_or(3)
            }
            Action::Wheel(lines) => {
                if mode == Mode::Press || lines == 0 {
                    return Some(Vec::new());
                }
                count = lines.unsigned_abs().min(32) as usize;
                if lines > 0 { 64 } else { 65 }
            }
        };
        let (x, y) = cell;
        if mode != Mode::Press {
            code |= (u8::from(modifiers.alt) * 8) | (u8::from(modifiers.control) * 16);
        }
        let release = matches!(action, Action::Up(_));
        if matches!(action, Action::Move(_)) && self.last == Some((x, y, code)) {
            return Some(Vec::new());
        }
        if !release {
            self.last = Some((x, y, code | 32));
        }
        let bytes = match screen.mouse_protocol_encoding() {
            Encoding::Sgr => {
                format!("\x1b[<{code};{x};{y}{}", if release { 'm' } else { 'M' }).into_bytes()
            }
            encoding => {
                if release {
                    code = (code & !3) | 3;
                }
                let mut data = vec![27, b'[', b'M', code + 32];
                for n in [x, y] {
                    match encoding {
                        Encoding::Default if n <= 223 => data.push((n + 32) as u8),
                        Encoding::Utf8 if n <= 2015 => {
                            let mut buf = [0; 4];
                            let ch = char::from_u32(u32::from(n) + 32)?;
                            data.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                        }
                        _ => return Some(Vec::new()),
                    }
                }
                data
            }
        };
        Some(bytes.repeat(count))
    }
}

#[derive(Clone, Copy)]
pub(super) struct Grid {
    pub width: f32,
    pub height: f32,
    pub origin: Point<Pixels>,
}

impl Terminal {
    pub(super) fn pointer(
        &mut self,
        grid: Grid,
        point: Point<Pixels>,
        modifiers: Modifiers,
        action: Action,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(p) = self.pane.as_mut().filter(|p| p.interactive()) else {
            return false;
        };
        // A local Shift selection remains copyable after Shift is released.
        // Even a buttonless 1003 report clears selection in enqueue().
        if matches!(action, Action::Move(None)) && p.selection.is_some() {
            return false;
        }
        let screen = p.parser.screen();
        let (rows, cols) = screen.size();
        let x = (f32::from(point.x - grid.origin.x) / grid.width).floor();
        let y = (f32::from(point.y - grid.origin.y) / grid.height).floor();
        if !matches!(action, Action::Up(_))
            && (x < 0. || y < 0. || x >= f32::from(cols) || y >= f32::from(rows))
        {
            return false;
        }
        let cell = ((x as u16).min(cols - 1) + 1, (y as u16).min(rows - 1) + 1);
        let Some(bytes) = p.mouse.report(screen, action, modifiers, cell) else {
            return false;
        };
        let remainder = p.wheel;
        self.enqueue(&bytes, cx);
        if let Some(p) = &mut self.pane {
            p.wheel = remainder;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{Action, Tracking};
    use gpui::{Modifiers, MouseButton};

    #[test]
    fn split_vim_mouse_negotiation_and_local_override() {
        use MouseButton::Left;
        let mut p = vt100::Parser::new(24, 300, 4);
        let mut t = Tracking::default();
        let plain = Modifiers::default();
        let shift = Modifiers {
            shift: true,
            ..plain
        };
        let down = Action::Down(Left);
        assert!(t.report(p.screen(), down, plain, (1, 1)).is_none());
        p.process(b"\x1b[?1002h\x1b[?10");
        p.process(b"06h");
        assert!(t.report(p.screen(), down, shift, (1, 1)).is_none());
        assert_eq!(
            t.report(p.screen(), down, plain, (233, 2)).unwrap(),
            b"\x1b[<0;233;2M"
        );
        let drag = Action::Move(Some(Left));
        assert!(
            t.report(p.screen(), drag, plain, (233, 2))
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            t.report(p.screen(), drag, plain, (234, 3)).unwrap(),
            b"\x1b[<32;234;3M"
        );
        assert_eq!(
            t.report(p.screen(), Action::Up(Left), plain, (234, 3))
                .unwrap(),
            b"\x1b[<0;234;3m"
        );
        assert_eq!(
            t.report(p.screen(), Action::Wheel(-2), plain, (1, 1))
                .unwrap(),
            b"\x1b[<65;1;1M\x1b[<65;1;1M"
        );
        p.process(b"\x1b[?1002l\x1b[?1006l");
        assert!(t.report(p.screen(), down, plain, (1, 1)).is_none());
        p.process(b"\x1b[?1000h");
        assert_eq!(
            t.report(p.screen(), down, plain, (1, 1)).unwrap(),
            b"\x1b[M !!"
        );
        assert_eq!(
            t.report(p.screen(), Action::Up(Left), plain, (1, 1))
                .unwrap(),
            b"\x1b[M#!!"
        );
    }
}
