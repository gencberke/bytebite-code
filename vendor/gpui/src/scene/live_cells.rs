use super::{
    DrawOrder, MonochromeSprite, PrimitiveKind, Scene, SubpixelSprite,
    changes::{Drawn, Span, TileGrid},
    live_layer::{LayerSprite, mark, of_order},
};
use crate::{Bounds, Hsla, LiveLayer, ScaledPixels};
use std::{mem, ops::Range};

/// The cells of a live layer whose glyphs were painted one in each, from the
/// first to the last. A moving picture changes some of them at a time. Only
/// these are painted then, and it is known which tiles of the window they touch.
///
/// The sprites themselves are in the lists of the scene that shows the layer.
#[derive(Default)]
pub(crate) struct LiveCells {
    /// Those with a sprite, in their sequence.
    glyphs: Vec<LiveGlyph>,
    /// Whether one of them may touch more than two tiles in a direction.
    has_large: bool,
    /// The kind and the texture of all of them.
    look: Option<(PrimitiveKind, u32)>,
    /// Whether they are not of one look, or not in cells.
    is_mixed: bool,
    /// The tiles the layer can touch, and the change in which each did last.
    area: Span,
    changed_in: Vec<u64>,
    change: u64,
    /// Room for the glyphs after a change.
    next: Vec<LiveGlyph>,
}

/// A cell with a sprite, and the tiles that this can change pixels of.
#[derive(Clone, Copy)]
pub(super) struct LiveGlyph {
    cell: u32,
    pub(super) span: Span,
}

impl LiveCells {
    /// Starts listing all glyphs of a layer with these bounds anew.
    pub(crate) fn start(&mut self, layer: Bounds<ScaledPixels>) {
        self.area = TileGrid::UNLIMITED.area(layer);
        self.glyphs.clear();
        self.has_large = false;
        self.look = None;
        self.is_mixed = false;
    }

    /// Adds a glyph that was painted last.
    #[inline]
    pub(crate) fn add<T: LayerSprite + Drawn>(
        &mut self,
        cell: Option<u32>,
        sprite: &T,
        bounds: Bounds<ScaledPixels>,
        layer: &Bounds<ScaledPixels>,
    ) {
        let look = Some((T::KIND, sprite.texture()));
        let follows = |cell: &u32| self.glyphs.last().is_none_or(|last| last.cell < *cell);
        match cell.filter(follows) {
            Some(cell) if !self.is_mixed && (self.look == look || self.look.is_none()) => {
                self.look = look;
                let span = TileGrid::UNLIMITED.span_within(bounds, layer, self.area);
                self.has_large |= !span.is_empty() && !span.is_small();
                self.glyphs.push(LiveGlyph { cell, span });
            }
            _ => self.is_mixed = true,
        }
    }

    /// Ends listing the glyphs of a layer. All may differ.
    pub(crate) fn finish(&mut self) {
        self.change += 1;
        self.changed_in.clear();
        self.changed_in.resize(self.area.tiles(), self.change);
    }

    #[inline]
    fn mark(&mut self, span: Span) {
        let area = self.area;
        let columns = usize::from(area.right - area.left);
        let width = usize::from(span.right - span.left);
        for row in span.top..span.bottom {
            let first = usize::from(row - area.top) * columns + usize::from(span.left - area.left);
            for tile in &mut self.changed_in[first..first + width] {
                *tile = self.change;
            }
        }
    }

    pub(super) fn area(&self) -> Span {
        self.area
    }

    pub(super) fn change(&self) -> u64 {
        self.change
    }

    /// For each row of the area, in which change its tiles did last.
    pub(super) fn changed_in(&self) -> impl Iterator<Item = &[u64]> {
        let columns = usize::from(self.area.right - self.area.left).max(1);
        self.changed_in.chunks_exact(columns)
    }

    pub(super) fn glyphs(&self) -> &[LiveGlyph] {
        &self.glyphs
    }

    pub(super) fn has_large(&self) -> bool {
        self.has_large
    }
}

/// The cells of a layer that differ from now on, for its sprites in a list.
pub(crate) struct ChangedCells<T> {
    list: Vec<T>,
    live: LiveCells,
    /// Where the sprites of the layer are in the list.
    range: Range<usize>,
    /// The first of them in a cell that is not before the last changed one.
    at: usize,
    /// The list anew, once a sprite was added or taken out, and how many of the
    /// layer's sprites were looked at for it.
    next: Vec<T>,
    copied: Option<usize>,
    layer: Bounds<ScaledPixels>,
    order: DrawOrder,
    mark: u32,
}

impl<T: LayerSprite + Drawn> ChangedCells<T> {
    /// Finds the sprite in the cell, if it has one.
    #[inline]
    fn seek(&mut self, cell: u32) -> bool {
        let before = self.live.glyphs[self.at..].iter();
        self.at += before.take_while(|glyph| glyph.cell < cell).count();
        let glyph = self.live.glyphs.get(self.at);
        glyph.is_some_and(|glyph| glyph.cell == cell)
    }

    /// Shows `sprite` at `bounds` in `color` in the cell.
    #[inline]
    pub(crate) fn put(&mut self, cell: u32, sprite: &T, bounds: Bounds<ScaledPixels>, color: Hsla) {
        if self.live.look != Some((T::KIND, sprite.texture())) {
            self.live.is_mixed = true;
            return;
        }
        let mut sprite = *sprite;
        sprite.place(self.order, self.mark, bounds, color);
        let is_replaced = self.seek(cell);
        if is_replaced {
            let old = &mut self.list[self.range.start + self.at];
            let stays = old.bounds() == bounds;
            *old = sprite;
            if stays {
                // Only its glyph or its color changed.
                self.live.mark(self.live.glyphs[self.at].span);
                return;
            }
        }
        let span = TileGrid::UNLIMITED.span_within(bounds, &self.layer, self.live.area);
        self.live.has_large |= !span.is_empty() && !span.is_small();
        self.live.mark(span);
        if is_replaced {
            let before = mem::replace(&mut self.live.glyphs[self.at].span, span);
            if before != span {
                self.live.mark(before);
            }
        } else {
            self.copy_up_to(self.at);
            self.next.push(sprite);
            self.live.next.push(LiveGlyph { cell, span });
        }
    }

    /// Shows nothing in the cell.
    #[inline]
    pub(crate) fn clear(&mut self, cell: u32) {
        if self.seek(cell) {
            self.copy_up_to(self.at);
            self.copied = Some(self.at + 1);
            self.live.mark(self.live.glyphs[self.at].span);
        }
    }

    fn copy_up_to(&mut self, at: usize) {
        let start = self.range.start;
        let copied = self.copied.unwrap_or_else(|| {
            self.next.extend_from_slice(&self.list[..start]);
            0
        });
        if copied < at {
            self.next
                .extend_from_slice(&self.list[start + copied..start + at]);
            let live = &mut self.live;
            live.next.extend_from_slice(&live.glyphs[copied..at]);
        }
        self.copied = Some(at.max(copied));
    }

    /// Returns the list as it is now, what the layer shows, and the list that
    /// is of no use any more.
    fn finish(mut self) -> (Vec<T>, LiveCells, Vec<T>) {
        if self.copied.is_some() {
            self.copy_up_to(self.live.glyphs.len());
            self.next.extend_from_slice(&self.list[self.range.end..]);
            mem::swap(&mut self.list, &mut self.next);
            mem::swap(&mut self.live.glyphs, &mut self.live.next);
            self.live.next.clear();
        }
        self.next.clear();
        (self.list, self.live, self.next)
    }
}

/// The same for whichever kind of glyphs the layer shows.
pub(crate) enum LiveChanges {
    Monochrome(ChangedCells<MonochromeSprite>),
    Subpixel(ChangedCells<SubpixelSprite>),
}

impl LiveChanges {
    #[inline]
    pub(crate) fn clear(&mut self, cell: u32) {
        match self {
            Self::Monochrome(changes) => changes.clear(cell),
            Self::Subpixel(changes) => changes.clear(cell),
        }
    }

    /// Something can't be shown in these cells. All have to be painted again.
    pub(crate) fn give_up(&mut self) {
        match self {
            Self::Monochrome(changes) => changes.live.is_mixed = true,
            Self::Subpixel(changes) => changes.live.is_mixed = true,
        }
    }
}

impl Scene {
    /// Finds the sprites of the layers painted in cells.
    pub(super) fn find_live_cells(&mut self) {
        for (index, placed) in self.live_layers.iter_mut().enumerate() {
            let live = placed.layer.cells().borrow();
            let (order, count) = (placed.order, live.glyphs.len());
            placed.sprites = live.look.filter(|_| !live.is_mixed).and_then(|(kind, _)| {
                let range = match kind {
                    PrimitiveKind::MonochromeSprite => {
                        marked_range(&self.monochrome_sprites, order, mark(index), count)
                    }
                    _ => marked_range(&self.subpixel_sprites, order, mark(index), count),
                };
                Some((kind, range?))
            });
        }
    }

    /// Starts changing single cells of a layer in this finished scene, or returns
    /// `None` when that can't be done. `spare` is a scene that shows nothing.
    pub(crate) fn begin_changing_live_cells(
        &mut self,
        layer: &LiveLayer,
        spare: &mut Scene,
    ) -> Option<LiveChanges> {
        fn changes<T>(
            lists: (&mut Vec<T>, &mut Vec<T>),
            live: LiveCells,
            range: Range<usize>,
            (layer, order, mark): (Bounds<ScaledPixels>, DrawOrder, u32),
        ) -> ChangedCells<T> {
            let mut next = mem::take(lists.1);
            next.clear();
            next.reserve(lists.0.len());
            ChangedCells {
                list: mem::take(lists.0),
                live,
                range,
                at: 0,
                next,
                copied: None,
                layer,
                order,
                mark,
            }
        }
        let index = self
            .live_layers
            .iter()
            .position(|placed| placed.layer.is(layer))?;
        let placed = &self.live_layers[index];
        let (kind, range) = placed.sprites.clone()?;
        let mut live = layer.cells().take();
        live.change += 1;
        let place = (layer.bounds(), placed.order, mark(index));
        Some(if kind == PrimitiveKind::MonochromeSprite {
            let lists = (&mut self.monochrome_sprites, &mut spare.monochrome_sprites);
            LiveChanges::Monochrome(changes(lists, live, range, place))
        } else {
            let lists = (&mut self.subpixel_sprites, &mut spare.subpixel_sprites);
            LiveChanges::Subpixel(changes(lists, live, range, place))
        })
    }

    /// Returns whether the layer shows all of the changes now. Otherwise it has
    /// to be painted anew.
    pub(crate) fn end_changing_live_cells(
        &mut self,
        layer: &LiveLayer,
        changes: LiveChanges,
        spare: &mut Scene,
    ) -> bool {
        let live;
        match changes {
            LiveChanges::Monochrome(changes) => {
                (self.monochrome_sprites, live, spare.monochrome_sprites) = changes.finish();
            }
            LiveChanges::Subpixel(changes) => {
                (self.subpixel_sprites, live, spare.subpixel_sprites) = changes.finish();
            }
        }
        let is_whole = !live.is_mixed;
        layer.cells().replace(live);
        self.find_live_cells();
        self.find_animated_sprites();
        self.set_live_changed();
        is_whole
    }
}

/// Where the `count` sprites with this mark are, when they lie next to each other.
/// Those of one texture do.
fn marked_range<T: LayerSprite>(
    list: &[T],
    order: DrawOrder,
    mark: u32,
    count: usize,
) -> Option<Range<usize>> {
    let of_order = of_order(list, order);
    let sprites = &list[of_order.clone()];
    let marked = |sprite: &T| sprite.mark() == mark;
    let (first, last) = (
        sprites.iter().position(marked)?,
        sprites.iter().rposition(marked)?,
    );
    let is_whole = last + 1 - first == count;
    debug_assert!(is_whole, "others lie between the sprites of a layer");
    is_whole.then(|| of_order.start + first..of_order.start + last + 1)
}

/// Live layers without a window, for the tests of renderers.
#[cfg(any(test, feature = "test-support"))]
impl Scene {
    /// Paints a live layer, a sprite in each of some cells.
    pub fn paint_cells(
        &mut self,
        bounds: Bounds<ScaledPixels>,
        sprites: impl IntoIterator<Item = (u32, MonochromeSprite)>,
    ) -> LiveLayer {
        let layer = LiveLayer::new(bounds, 1.);
        let mut glyphs = self.begin_live_layer(&layer);
        Self::push_cells(&layer, &mut glyphs, sprites);
        self.end_live_layer(glyphs);
        layer
    }

    /// Paints all cells of a layer anew in this finished scene, which shows it.
    pub fn repaint_cells(
        &mut self,
        layer: &LiveLayer,
        sprites: impl IntoIterator<Item = (u32, MonochromeSprite)>,
    ) {
        let glyphs = self.begin_replacing_live_layer(layer);
        let mut glyphs = glyphs.expect("the scene shows it");
        Self::push_cells(layer, &mut glyphs, sprites);
        self.end_replacing_live_layer(glyphs);
    }

    fn push_cells(
        layer: &LiveLayer,
        glyphs: &mut super::live_layer::LiveGlyphs,
        sprites: impl IntoIterator<Item = (u32, MonochromeSprite)>,
    ) {
        let bounds = layer.bounds();
        let mut cells = LiveCells::default();
        cells.start(bounds);
        for (cell, sprite) in sprites {
            glyphs.monochrome.push(&sprite, sprite.bounds, sprite.color);
            cells.add(Some(cell), &sprite, sprite.bounds, &bounds);
        }
        cells.finish();
        layer.cells().replace(cells);
    }

    /// Paints the layer as another scene shows it.
    pub fn replay_cells(&mut self, layer: &LiveLayer, shown: &Scene) {
        let index = shown.live_layers.iter().position(|at| at.layer.is(layer));
        self.replay_live_layer(index.expect("the scene shows it"), shown);
    }

    /// Changes some cells. Returns whether the scene shows all of that. `spare` is
    /// a scene that shows nothing.
    pub fn change_cells(
        &mut self,
        layer: &LiveLayer,
        spare: &mut Scene,
        sprites: impl IntoIterator<Item = (u32, Option<MonochromeSprite>)>,
    ) -> bool {
        let Some(mut changes) = self.begin_changing_live_cells(layer, spare) else {
            return false;
        };
        if let LiveChanges::Monochrome(changes) = &mut changes {
            for (cell, sprite) in sprites {
                match sprite {
                    Some(sprite) => changes.put(cell, &sprite, sprite.bounds, sprite.color),
                    None => changes.clear(cell),
                }
            }
        }
        self.end_changing_live_cells(layer, changes, spare)
    }
}
