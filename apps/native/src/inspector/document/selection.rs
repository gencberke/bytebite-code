//! The render process sends one small, self-contained hit map per raster.
//! The desktop never interprets PDF objects or follows embedded actions.
use std::ops::Range;

pub(super) const MAX_GLYPHS: usize = 16_384;
pub(super) const MAX_TEXT: usize = 64 * 1024;
pub(super) const MAX_MAPPING: usize = 32;
const RECORD: usize = 4 * size_of::<f32>() + 1;
pub(super) const MAX_PACKET: usize = RECORD * MAX_GLYPHS + MAX_TEXT;

/// The dominant baseline direction in raster coordinates. Keep the hit map
/// the same size by sharing the mapping length byte (at most 32 bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub(super) enum Direction {
    #[default]
    Right,
    Down,
    Left,
    Up,
}

impl Direction {
    pub fn project(self, x: f32, y: f32) -> (f32, f32) {
        match self {
            Self::Right => (x, y),
            Self::Down => (y, -x),
            Self::Left => (-x, -y),
            Self::Up => (-y, x),
        }
    }
}

pub(super) struct Glyph {
    pub direction: Direction,
    pub line_start: bool,
    pub bounds: [f32; 4],
    pub text: String,
}

impl Glyph {
    /// Inline and cross-line coordinates, independent of page rotation.
    pub fn logical_bounds(&self) -> [f32; 4] {
        let [l, t, r, b] = self.bounds;
        let (x, y) = self.direction.project(l, t);
        let (u, v) = self.direction.project(r, b);
        [x.min(u), y.min(v), x.max(u), y.max(v)]
    }
}

pub(super) fn encode(glyphs: &[Glyph]) -> Vec<u8> {
    let mut data = Vec::with_capacity(glyphs.len() * (RECORD + 1));
    for g in glyphs {
        for n in g.bounds {
            data.extend(n.to_le_bytes());
        }
        // Two direction bits, one line break bit and five bits for 1..=32.
        let length = (g.text.len() as u8).saturating_sub(1);
        data.push(((g.direction as u8) << 6) | (u8::from(g.line_start) << 5) | length);
        data.extend(g.text.as_bytes());
    }
    data
}

pub(super) fn decode(mut data: &[u8], width: u32, height: u32) -> Option<Vec<Glyph>> {
    let mut glyphs = Vec::new();
    let mut remaining = MAX_TEXT;
    while !data.is_empty() {
        if glyphs.len() >= MAX_GLYPHS {
            return None;
        }
        let mut bounds = [0.; 4];
        for n in &mut bounds {
            let (bytes, rest) = data.split_first_chunk::<4>()?;
            *n = f32::from_le_bytes(*bytes);
            data = rest;
        }
        let [left, top, right, bottom] = bounds;
        if !(0. <= left
            && left < right
            && right <= width as f32
            && 0. <= top
            && top < bottom
            && bottom <= height as f32)
        {
            return None;
        }
        let (&len, rest) = data.split_first()?;
        let direction = match len >> 6 {
            0 => Direction::Right,
            1 => Direction::Down,
            2 => Direction::Left,
            _ => Direction::Up,
        };
        let line_start = len & 0x20 != 0;
        let len = usize::from(len & 0x1f) + 1;
        remaining = remaining.checked_sub(len)?;
        let (utf8, rest) = rest.split_at_checked(len)?;
        let text = std::str::from_utf8(utf8).ok()?;
        if text.contains(char::is_control) {
            return None;
        }
        glyphs.push(Glyph {
            direction,
            line_start,
            bounds,
            text: text.to_owned(),
        });
        data = rest;
    }
    Some(glyphs)
}

#[derive(Clone, Copy, Eq, Ord, PartialOrd, PartialEq)]
pub(super) struct Cursor {
    pub page: usize,
    pub index: usize,
}

pub(super) struct Selection {
    pub start: Cursor,
    pub end: Cursor,
    pub dragging: bool,
}

impl Selection {
    pub fn ordered(&self) -> (Cursor, Cursor) {
        (self.start.min(self.end), self.start.max(self.end))
    }

    pub fn range(&self, page: usize, len: usize) -> Range<usize> {
        let (start, end) = self.ordered();
        if !(start.page..=end.page).contains(&page) {
            return 0..0;
        }
        let from = if page == start.page { start.index } else { 0 };
        let to = if page == end.page { end.index } else { len };
        from.min(len)..to.min(len)
    }
}

// Use the nearest glyph edge for drags across whitespace. Only a click on
// or very near actual ink can start a new selection.
pub(super) fn boundary(glyphs: &[Glyph], x: f32, y: f32, dragging: bool) -> Option<usize> {
    let mut closest = None;
    let mut best = f32::INFINITY;
    for (i, g) in glyphs.iter().enumerate() {
        let (x, y) = g.direction.project(x, y);
        let [l, t, r, b] = g.logical_bounds();
        let dx = (l - x).max(x - r).max(0.);
        let dy = (t - y).max(y - b).max(0.);
        if !dragging && dx.max(dy) > ((b - t) * 0.35).max(1.) {
            continue;
        }
        let distance = dx * dx + 4. * dy * dy;
        if distance < best {
            best = distance;
            closest = Some(i + usize::from(x >= (l + r) * 0.5));
            if distance == 0. {
                break;
            }
        }
    }
    closest
}

pub(super) fn selected_text(glyphs: &[Glyph]) -> String {
    let mut text = String::new();
    for (i, g) in glyphs.iter().enumerate() {
        if i > 0 {
            let [left, top, right, bottom] = glyphs[i - 1].logical_bounds();
            let [l, t, r, b] = g.logical_bounds();
            let height = (bottom - top).max(b - t);
            if g.line_start
                || g.direction != glyphs[i - 1].direction
                || ((t >= bottom || top >= b)
                    && (l < left || r < right || (t - top).abs() > height * 1.5))
            {
                text.push('\n');
            } else if l - right > height * 0.35
                && !text.ends_with(char::is_whitespace)
                && !g.text.starts_with(char::is_whitespace)
            {
                text.push(' ');
            }
        }
        text.push_str(&g.text);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glyph(text: &str, x: f32, y: f32) -> Glyph {
        Glyph {
            direction: Direction::Right,
            line_start: false,
            text: text.to_string(),
            bounds: [x, y, x + 6., y + 10.],
        }
    }

    #[test]
    fn only_complete_finite_in_page_mappings_reach_the_reader() {
        let packet = encode(&[glyph("λ", 0., 0.)]);
        assert_eq!(decode(&packet, 6, 10).unwrap()[0].text, "λ");
        assert!(decode(&packet[..packet.len() - 1], 6, 10).is_none());
        assert!(decode(&packet, 5, 10).is_none());
        assert!(decode(&encode(&[glyph("a", f32::NAN, 0.)]), 10, 10).is_none());
        assert!(decode(&encode(&[glyph("\0", 0., 0.)]), 10, 10).is_none());
        assert!(
            decode(
                &encode(&[glyph(&"a".repeat(MAX_MAPPING + 1), 0., 0.)]),
                10,
                10
            )
            .is_none()
        );
    }

    #[test]
    fn reverse_drag_selects_whole_unicode_mappings_and_preserves_line_breaks() {
        let glyphs = [glyph("İ", 0., 0.), glyph("fi", 7., 0.), glyph("ş", 0., 16.)];
        let selection = Selection {
            start: Cursor {
                page: 1,
                index: boundary(&glyphs, 5., 20., false).unwrap(),
            },
            end: Cursor {
                page: 1,
                index: boundary(&glyphs, 1., 4., true).unwrap(),
            },
            dragging: false,
        };
        assert_eq!(
            selected_text(&glyphs[selection.range(1, glyphs.len())]),
            "İfi\nş"
        );
        assert!(selection.range(2, 7).is_empty());
        assert!(boundary(&glyphs, 500., 500., false).is_none());
    }
}
