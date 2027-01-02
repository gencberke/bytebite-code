use super::frame::{COVERED, Mark};

/// The picture of one place, as it is now and where it changed since it was last painted. From
/// one frame to the next most characters stay as they are, so only the others are painted.
#[derive(Default)]
pub(super) struct Cells {
    cols: usize,
    /// Zero where a cell is empty, and [`COVERED`] set where a figure drew.
    glyphs: Vec<u8>,
    /// Zero where a cell is empty.
    inks: Vec<f32>,
    /// How much of each color is the figures', when [`COVERED`] does not tell.
    tones: Vec<f32>,
    /// A bit for each cell, in whole words for each row.
    changed: Vec<u64>,
}

impl Cells {
    /// The other buffer must compare against the frame the window actually shows.
    /// Reuse its allocation, even on a grid with a tone per cell.
    pub(super) fn resume_from(&mut self, shown: &Self) {
        self.cols = shown.cols;
        self.glyphs.clone_from(&shown.glyphs);
        self.inks.clone_from(&shown.inks);
        self.tones.clone_from(&shown.tones);
        self.changed.clone_from(&shown.changed);
    }

    /// Fits them to a grid. Another one starts out empty.
    pub(super) fn resize(&mut self, cols: usize, rows: usize) {
        if self.cols == cols && self.glyphs.len() == cols * rows {
            return;
        }
        *self = Self {
            cols,
            glyphs: vec![0; cols * rows],
            inks: vec![0.; cols * rows],
            tones: Vec::new(),
            changed: vec![0; cols.div_ceil(64) * rows],
        };
    }

    /// Takes the cells of a row from the left. Those without a glyph or ink are empty.
    pub(super) fn put_row(&mut self, row: usize, glyphs: &[u8], inks: &[f32]) {
        const WIDE: usize = 8;
        let words = self.cols.div_ceil(64);
        let changed = &mut self.changed[row * words..][..words];
        let old_glyphs = &mut self.glyphs[row * self.cols..][..self.cols];
        let old_inks = &mut self.inks[row * self.cols..][..self.cols];
        let old = old_glyphs.chunks_mut(WIDE).zip(old_inks.chunks_mut(WIDE));
        let new = glyphs.chunks(WIDE).zip(inks.chunks(WIDE));
        for (at, ((old_glyphs, old_inks), (glyphs, inks))) in old.zip(new).enumerate() {
            // The cells of a whole chunk at once.
            let mut shown = [(0, 0.); WIDE];
            for (shown, (&glyph, &ink)) in shown.iter_mut().zip(glyphs.iter().zip(inks)) {
                let is_drawn = (glyph & !COVERED != 0) & (ink > 0.);
                *shown = if is_drawn { (glyph, ink) } else { (0, 0.) };
            }
            let olds = old_glyphs.iter_mut().zip(old_inks);
            let mut bits = 0;
            for (col, ((old_glyph, old_ink), (glyph, ink))) in olds.zip(shown).enumerate() {
                let differs = (*old_glyph != glyph) | (old_ink.to_bits() != ink.to_bits());
                bits |= u64::from(differs) << col;
                *old_glyph = glyph;
                *old_ink = ink;
            }
            changed[at / (64 / WIDE)] |= bits << (at % (64 / WIDE) * WIDE);
        }
    }

    /// Takes all visible cells, row by row from the left.
    pub(super) fn put_all(&mut self, marks: &[Mark]) {
        self.tones.resize(self.glyphs.len(), 0.);
        let mut next = 0;
        for mark in marks {
            let index = usize::from(mark.row) * self.cols + usize::from(mark.col);
            self.clear(next..index);
            self.put(index, mark.glyph, mark.ink, mark.tone);
            next = index + 1;
        }
        self.clear(next..self.glyphs.len());
    }

    fn clear(&mut self, cells: std::ops::Range<usize>) {
        for index in cells {
            if self.glyphs[index] != 0 {
                self.put(index, 0, 0., 0.);
            }
        }
    }

    fn put(&mut self, index: usize, glyph: u8, ink: f32, tone: f32) {
        let old = (self.glyphs[index], self.inks[index], self.tones[index]);
        if old != (glyph, ink, tone) {
            (self.glyphs[index], self.inks[index], self.tones[index]) = (glyph, ink, tone);
            let (row, col) = (index / self.cols, index % self.cols);
            self.changed[row * self.cols.div_ceil(64) + col / 64] |= 1 << (col % 64);
        }
    }

    /// Every visible cell, row by row from the left.
    pub(super) fn drawn(&self) -> impl Iterator<Item = Mark> {
        let rows = self.glyphs.chunks_exact(self.cols.max(1)).enumerate();
        rows.flat_map(move |(row, glyphs)| {
            let drawn = glyphs.iter().enumerate().filter(|(_, glyph)| **glyph != 0);
            drawn.map(move |(col, _)| self.mark(row, col))
        })
    }

    /// The cells that changed since [`Self::painted`], in the same sequence. Those without ink are
    /// empty now.
    pub(super) fn changed(&self) -> impl Iterator<Item = Mark> {
        let rows = self.changed.chunks_exact(self.cols.div_ceil(64).max(1));
        rows.enumerate().flat_map(move |(row, words)| {
            words.iter().enumerate().flat_map(move |(word, &changed)| {
                let mut left = changed;
                std::iter::from_fn(move || {
                    let bit = (left != 0).then(|| left.trailing_zeros() as usize)?;
                    left &= left - 1;
                    Some(self.mark(row, word * 64 + bit))
                })
            })
        })
    }

    pub(super) fn has_changes(&self) -> bool {
        self.changed.iter().any(|word| *word != 0)
    }

    pub(super) fn painted(&mut self) {
        self.changed.fill(0);
    }

    /// The number of a cell. It grows along [`Self::drawn`].
    pub(super) fn number(&self, mark: &Mark) -> u32 {
        u32::from(mark.row) * self.cols as u32 + u32::from(mark.col)
    }

    fn mark(&self, row: usize, col: usize) -> Mark {
        let index = row * self.cols + col;
        let glyph = self.glyphs[index];
        let covered = || if glyph & COVERED == 0 { 0. } else { 1. };
        Mark {
            col: col as u16,
            row: row as u16,
            glyph: glyph & !COVERED,
            ink: self.inks[index],
            tone: self.tones.get(index).copied().unwrap_or_else(covered),
        }
    }
}
