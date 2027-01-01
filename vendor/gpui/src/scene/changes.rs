use super::{
    MonochromeSprite, PaintNativeView, PaintSurface, PaintedPath, PolychromeSprite, PrimitiveBatch,
    Quad, Scene, Shadow, SubpixelSprite, TransformationMatrix, Underline,
};
use crate::{Bounds, DevicePixels, ScaledPixels, Size, point};
use std::{ops::Range, ptr, rc::Rc, slice};

/// The side of a tile, in device pixels.
pub const CHANGE_TILE: usize = 32;
/// How far to look for where two lists go on alike. After so many looks without
/// success, as when all of it scrolled, only some differences are worth one.
const LOOK_AHEAD: usize = 24;
const LOOKS: usize = 8;
const LATER_LOOKS: usize = 16;

/// Tells in which tiles of its target each frame differs from the ones before.
///
/// It keeps what the last frame drew. Two frames have the same pixels in a tile
/// when the same primitives touch it in the same sequence. So it pairs up equal
/// primitives of both frames without changing their sequence, and the tiles
/// that any other primitive of either frame touches have changed. Which equal
/// ones it finds decides how much is drawn again, never what is shown.
#[derive(Default)]
pub struct SceneChanges {
    columns: usize,
    rows: usize,
    /// The frame in which each tile changed last, row by row.
    changed_in: Vec<u64>,
    frame: u64,
    /// The last frame in which any tile changed.
    last_change: u64,
    target: Size<DevicePixels>,
    seed: u64,
    pub(super) shadows: Drawing<Shadow>,
    pub(super) quads: Drawing<Quad>,
    pub(super) paths: Drawing<PaintedPath>,
    pub(super) underlines: Drawing<Underline>,
    pub(super) monochrome_sprites: Drawing<MonochromeSprite>,
    pub(super) subpixel_sprites: Drawing<SubpixelSprite>,
    pub(super) polychrome_sprites: Drawing<PolychromeSprite>,
    pub(super) native_views: Drawing<PaintNativeView>,
    /// Where the surfaces are. Holding one would keep its pixels in use.
    pub(super) surfaces: Vec<Span>,
}

impl SceneChanges {
    /// Starts the next frame, which shows the finished `scene` in `target`. Put
    /// into `seed` what else all of its pixels depend on. Without `compares`,
    /// every tile counts as changed. Returns whether it was compared.
    pub fn follow(
        &mut self,
        scene: &Scene,
        target: Size<DevicePixels>,
        seed: u64,
        compares: bool,
    ) -> bool {
        let known = compares && self.frame > 0 && self.target == target && self.seed == seed;
        self.start(target);
        self.seed = seed;
        if !known {
            self.changed_in.fill(self.frame);
        }
        let mut marks = Marks {
            grid: TileGrid {
                columns: self.columns,
                rows: self.rows,
            },
            changed_in: &mut self.changed_in,
            frame: self.frame,
            is_full: !known,
        };
        self.shadows.follow(&scene.shadows, known, &mut marks);
        self.quads.follow(&scene.quads, known, &mut marks);
        self.paths.follow(&scene.paths, known, &mut marks);
        self.underlines.follow(&scene.underlines, known, &mut marks);
        self.monochrome_sprites
            .follow(&scene.monochrome_sprites, known, &mut marks);
        self.subpixel_sprites
            .follow(&scene.subpixel_sprites, known, &mut marks);
        self.polychrome_sprites
            .follow(&scene.polychrome_sprites, known, &mut marks);
        self.native_views
            .follow(&scene.native_views, known, &mut marks);
        // The pixels of a surface can change in place.
        if known {
            self.surfaces.iter().for_each(|span| marks.mark(*span));
        }
        self.surfaces.clear();
        let grid = marks.grid;
        let spans = scene.surfaces.iter();
        self.surfaces
            .extend(spans.map(|surface| grid.span(&surface.shown())));
        self.surfaces.iter().for_each(|span| marks.mark(*span));
        if self.changed_in.contains(&self.frame) {
            self.last_change = self.frame;
        }
        known
    }

    fn start(&mut self, target: Size<DevicePixels>) {
        let side = |length: DevicePixels| (i32::from(length).max(0) as usize).div_ceil(CHANGE_TILE);
        self.target = target;
        self.columns = side(target.width);
        self.rows = side(target.height);
        self.frame += 1;
        self.changed_in.resize(self.columns * self.rows, self.frame);
    }

    /// The number of the current frame. It grows with each.
    pub fn frame(&self) -> u64 {
        self.frame
    }

    /// The size of the frames' target.
    pub fn target(&self) -> Size<DevicePixels> {
        self.target
    }

    /// How many tiles are next to each other.
    pub fn columns(&self) -> usize {
        self.columns
    }

    /// How many tiles there are.
    pub fn tiles(&self) -> usize {
        self.changed_in.len()
    }

    /// Whether an earlier frame of this target shows the tile as the current one.
    pub fn is_same(&self, tile: usize, frame: u64) -> bool {
        self.changed_in[tile] <= frame
    }

    /// Whether an earlier frame shows all of the current one.
    pub fn is_all_same(&self, frame: u64) -> bool {
        self.last_change <= frame
    }
}

/// The tiles a primitive can change pixels of: some columns in some rows.
#[derive(Clone, Copy, Default)]
pub(super) struct Span {
    pub(super) left: u16,
    pub(super) top: u16,
    pub(super) right: u16,
    pub(super) bottom: u16,
}

impl Span {
    pub(super) fn is_empty(self) -> bool {
        self.left == self.right
    }

    /// Whether it has tiles, but no more than two in each direction.
    #[inline]
    pub(super) fn is_small(self) -> bool {
        self.right - self.left <= 2 && self.bottom - self.top <= 2 && !self.is_empty()
    }

    #[inline]
    pub(super) fn first(self, columns: usize) -> usize {
        usize::from(self.top) * columns + usize::from(self.left)
    }

    /// The tiles of its corners when these are all it has, as of nearly every
    /// glyph. Some can be the same.
    #[inline]
    pub(super) fn corners(self, columns: usize) -> Option<[usize; 4]> {
        if !self.is_small() {
            return None;
        }
        let tile = |row: u16, column: u16| usize::from(row) * columns + usize::from(column);
        Some([
            tile(self.top, self.left),
            tile(self.top, self.right - 1),
            tile(self.bottom - 1, self.left),
            tile(self.bottom - 1, self.right - 1),
        ])
    }

    /// The tiles of each row.
    pub(super) fn lines(self, columns: usize) -> impl Iterator<Item = Range<usize>> {
        (usize::from(self.top)..usize::from(self.bottom)).map(move |row| {
            row * columns + usize::from(self.left)..row * columns + usize::from(self.right)
        })
    }
}

#[derive(Clone, Copy)]
struct TileGrid {
    columns: usize,
    rows: usize,
}

impl TileGrid {
    #[inline]
    fn span(self, shown: &Sides) -> Span {
        // A pixel is drawn when its middle is inside, which leaves room for the
        // rounding of coordinates. Casts saturate.
        const ROOM: f32 = 1. / 64.;
        let tile = |at: f32| (at as usize) / CHANGE_TILE;
        let (left, top) = (tile(shown.left - ROOM), tile(shown.top - ROOM));
        let right = (tile(shown.right + ROOM) + 1).min(self.columns);
        let bottom = (tile(shown.bottom + ROOM) + 1).min(self.rows);
        if shown.is_empty()
            || shown.right <= 0.
            || shown.bottom <= 0.
            || left >= right
            || top >= bottom
        {
            return Span::default();
        }
        Span {
            left: left as u16,
            top: top as u16,
            right: right as u16,
            bottom: bottom as u16,
        }
    }
}

struct Marks<'a> {
    grid: TileGrid,
    changed_in: &'a mut [u64],
    frame: u64,
    /// Whether every tile is marked, as far as known.
    is_full: bool,
}

impl Marks<'_> {
    #[inline]
    fn mark(&mut self, span: Span) {
        if let Some(corners) = span.corners(self.grid.columns) {
            for tile in corners {
                self.changed_in[tile] = self.frame;
            }
            return;
        }
        for line in span.lines(self.grid.columns) {
            self.changed_in[line].fill(self.frame);
        }
    }

    fn find_full(&mut self) {
        self.is_full = self.changed_in.iter().all(|tile| *tile == self.frame);
    }
}

/// What the last frame drew of one kind, and where.
pub(super) struct Drawing<T> {
    items: Vec<T>,
    spans: Vec<Span>,
    /// Room for the spans of what changes.
    changed: Vec<Span>,
}

impl<T> Default for Drawing<T> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            spans: Vec::new(),
            changed: Vec::new(),
        }
    }
}

impl<T: Drawn> Drawing<T> {
    pub(super) fn spans(&self) -> &[Span] {
        &self.spans
    }

    /// Marks what differs from the last frame, and keeps the new one. Nothing
    /// of the last one is `known` to be of use when all of it changes.
    fn follow(&mut self, new: &[T], known: bool, marks: &mut Marks) {
        if !known {
            self.items.clear();
            self.items.extend_from_slice(new);
            // Found when the next frame needs them.
            self.spans.clear();
            return;
        }
        if self.spans.len() != self.items.len() {
            let spans = self.items.iter().map(|item| marks.grid.span(&item.shown()));
            self.spans.extend(spans);
        }
        let old = &mut self.items;
        let start = same_start(old, new);
        let end = same_end(&old[start..], &new[start..]);
        let (removed, added) = (start..old.len() - end, start..new.len() - end);
        self.changed.clear();
        mark_differences(
            &old[removed.clone()],
            &self.spans[removed.clone()],
            &new[added.clone()],
            marks,
            &mut self.changed,
        );
        if removed == added {
            old[added.clone()].clone_from_slice(&new[added.clone()]);
            self.spans[added].copy_from_slice(&self.changed);
        } else {
            old.truncate(start);
            old.extend_from_slice(&new[start..]);
            self.spans.splice(removed, self.changed.iter().copied());
        }
    }
}

fn same_start<T: Drawn>(old: &[T], new: &[T]) -> usize {
    let (old_blocks, new_blocks) = (old.chunks_exact(32), new.chunks_exact(32));
    let blocks = old_blocks.zip(new_blocks);
    let start = 32
        * blocks
            .take_while(|(old, new)| T::all_same(old, new))
            .count();
    let rest = old[start..].iter().zip(&new[start..]);
    start + rest.take_while(|(old, new)| old.is_same(new)).count()
}

fn same_end<T: Drawn>(old: &[T], new: &[T]) -> usize {
    let (old_blocks, new_blocks) = (old.rchunks_exact(32), new.rchunks_exact(32));
    let blocks = old_blocks.zip(new_blocks);
    let end = 32
        * blocks
            .take_while(|(old, new)| T::all_same(old, new))
            .count();
    let rest = old[..old.len() - end].iter().rev();
    let rest = rest.zip(new[..new.len() - end].iter().rev());
    end + rest.take_while(|(old, new)| old.is_same(new)).count()
}

/// Pairs up equal primitives, in the sequence of both lists, and marks what the
/// others touch. Adds the spans of the new ones.
fn mark_differences<T: Drawn>(
    old: &[T],
    old_spans: &[Span],
    new: &[T],
    marks: &mut Marks,
    spans: &mut Vec<Span>,
) {
    let grid = marks.grid;
    let (mut at, mut new_at) = (0, 0);
    let mut failed = 0;
    let mut steps = 0;
    while let (Some(before), Some(after)) = (old.get(at), new.get(new_at)) {
        if before.is_same(after) {
            spans.push(old_spans[at]);
            at += 1;
            new_at += 1;
            continue;
        }
        // Once all of it is known to change, the rest need not be looked at.
        steps += 1;
        if steps % 256 == 0 {
            marks.find_full();
        }
        if marks.is_full {
            break;
        }
        let (removed, added) =
            if let (Some(before), Some(after)) = (before.in_grid(), after.in_grid()) {
                step_in_grid(before, after)
            } else {
                // The lists go on alike after something was added or removed.
                let looks = failed < LOOKS || failed % LATER_LOOKS == 0;
                let ahead = looks.then(|| go_on_alike(&old[at..], &new[new_at..]));
                let ahead = ahead.flatten();
                failed = if ahead.is_some() { 0 } else { failed + 1 };
                ahead.unwrap_or((1, 1))
            };
        for span in &old_spans[at..at + removed] {
            marks.mark(*span);
        }
        for after in &new[new_at..new_at + added] {
            let span = grid.span(&after.shown());
            marks.mark(span);
            spans.push(span);
        }
        at += removed;
        new_at += added;
    }
    for span in &old_spans[at..] {
        marks.mark(*span);
    }
    for after in &new[new_at..] {
        let span = grid.span(&after.shown());
        marks.mark(span);
        spans.push(span);
    }
}

/// How many of each list to leave out for both to go on alike.
fn go_on_alike<T: Drawn>(old: &[T], new: &[T]) -> Option<(usize, usize)> {
    (1..=LOOK_AHEAD).find_map(|by| {
        if new.get(by).is_some_and(|new| old[0].is_same(new)) {
            Some((0, by))
        } else if old.get(by).is_some_and(|old| old.is_same(&new[0])) {
            Some((by, 0))
        } else {
            None
        }
    })
}

/// The same for the next of two lists that go along lines: what comes first is
/// left out, or both at one place.
fn step_in_grid(old: &Bounds<ScaledPixels>, new: &Bounds<ScaledPixels>) -> (usize, usize) {
    let (old, new) = (Sides::of(old), Sides::of(new));
    let height = (old.bottom - old.top).max(new.bottom - new.top);
    let lower = (new.top + new.bottom - old.top - old.bottom) / 2.;
    if lower > height {
        (1, 0)
    } else if lower < -height {
        (0, 1)
    } else if old.right <= new.left {
        (1, 0)
    } else if new.right <= old.left {
        (0, 1)
    } else {
        (1, 1)
    }
}

/// The edges of an area, in device pixels.
#[derive(Clone, Copy)]
pub(super) struct Sides {
    pub(super) left: f32,
    pub(super) top: f32,
    pub(super) right: f32,
    pub(super) bottom: f32,
}

impl Sides {
    #[inline]
    fn of(bounds: &Bounds<ScaledPixels>) -> Self {
        let (ScaledPixels(left), ScaledPixels(top)) = (bounds.origin.x, bounds.origin.y);
        Self {
            left,
            top,
            right: left + bounds.size.width.0,
            bottom: top + bounds.size.height.0,
        }
    }

    /// What both have in common.
    #[inline]
    fn within(&self, bounds: &Bounds<ScaledPixels>) -> Self {
        let other = Self::of(bounds);
        let more = |one: f32, other: f32| if one > other { one } else { other };
        let less = |one: f32, other: f32| if one < other { one } else { other };
        Self {
            left: more(self.left, other.left),
            top: more(self.top, other.top),
            right: less(self.right, other.right),
            bottom: less(self.bottom, other.bottom),
        }
    }

    fn bounds(&self) -> Bounds<ScaledPixels> {
        let [left, top, right, bottom] =
            [self.left, self.top, self.right, self.bottom].map(ScaledPixels);
        Bounds::from_corners(point(left, top), point(right, bottom))
    }

    #[inline]
    pub(super) fn is_empty(&self) -> bool {
        // Also when one is not a number.
        !(self.left < self.right && self.top < self.bottom)
    }
}

/// A primitive as one of its renderers draws it.
pub(super) trait Drawn: Clone {
    fn order(&self) -> u32;
    /// Where it can change pixels.
    fn shown(&self) -> Sides;
    /// The same, clipped to `area` too.
    fn clipped(&self, area: &Sides) -> Self;
    /// Whether both give the same pixels at the same place in the sequence.
    fn is_same(&self, other: &Self) -> bool;
    /// Where it is, if it belongs to a list that goes along lines, from the top
    /// down.
    fn in_grid(&self) -> Option<&Bounds<ScaledPixels>> {
        None
    }
    fn all_same(some: &[Self], others: &[Self]) -> bool {
        some.iter()
            .zip(others)
            .all(|(one, other)| one.is_same(other))
    }
}

fn bytes<T>(values: &[T]) -> &[u8] {
    // SAFETY: This is only used for the types that renderers read as bytes too,
    // for which they have no padding.
    unsafe { slice::from_raw_parts(values.as_ptr().cast::<u8>(), size_of_val(values)) }
}

/// Zero when both have the same bytes. In line and without a branch.
#[inline(always)]
fn difference<T>(one: &T, other: &T) -> u32 {
    const { assert!(size_of::<T>().is_multiple_of(4) && align_of::<T>() >= 4) };
    let [one, other] = [one, other].map(|value| ptr::from_ref(value).cast::<u32>());
    (0..size_of::<T>() / 4).fold(0, |difference, at| {
        // SAFETY: As for `bytes`, and `at` is within both.
        difference | unsafe { *one.add(at) ^ *other.add(at) }
    })
}

macro_rules! drawn {
    ($($kind:ty => |$item:ident| $shown:expr $(, $is_live:ident)?;)*) => {
        $(impl Drawn for $kind {
            #[inline]
            fn order(&self) -> u32 {
                self.order
            }
            #[inline]
            fn shown(&self) -> Sides {
                let $item = self;
                $shown.within(&$item.content_mask.bounds)
            }
            fn clipped(&self, area: &Sides) -> Self {
                let mut clipped = self.clone();
                clipped.content_mask.bounds = area.within(&self.content_mask.bounds).bounds();
                clipped
            }
            #[inline(always)]
            fn is_same(&self, other: &Self) -> bool {
                difference(self, other) == 0
            }
            $(#[inline]
            fn in_grid(&self) -> Option<&Bounds<ScaledPixels>> {
                self.$is_live().then_some(&self.bounds)
            })?
            fn all_same(some: &[Self], others: &[Self]) -> bool {
                let pairs = some.iter().zip(others);
                pairs.fold(0, |all, (one, other)| all | difference(one, other)) == 0
            }
        })*
    };
}

drawn! {
    Shadow => |shadow| Sides::of(&shadow.bounds);
    Quad => |quad| Sides::of(&quad.bounds);
    Underline => |underline| Sides::of(&underline.bounds);
    MonochromeSprite => |sprite| placed(&sprite.bounds, &sprite.transformation), is_live;
    SubpixelSprite => |sprite| placed(&sprite.bounds, &sprite.transformation), is_live;
    PolychromeSprite => |sprite| Sides::of(&sprite.bounds);
}

#[inline]
fn placed(bounds: &Bounds<ScaledPixels>, transformation: &TransformationMatrix) -> Sides {
    // Nearly every sprite stays where it is.
    if difference(transformation, &TransformationMatrix::unit()) == 0 {
        Sides::of(bounds)
    } else {
        Sides::of(&transformation.transform_bounds(*bounds))
    }
}

impl Drawn for PaintedPath {
    fn order(&self) -> u32 {
        self.order
    }
    fn clipped(&self, area: &Sides) -> Self {
        let mut clipped = self.clone();
        clipped.paint.content_mask.bounds = area.within(&self.paint.content_mask.bounds).bounds();
        clipped
    }
    fn shown(&self) -> Sides {
        Sides::of(&self.bounds).within(&self.paint.content_mask.bounds)
    }
    fn is_same(&self, other: &Self) -> bool {
        self.order == other.order
            && bytes(slice::from_ref(&self.paint)) == bytes(slice::from_ref(&other.paint))
            && (Rc::ptr_eq(&self.tiles, &other.tiles)
                || bytes(self.tiles.tiles()) == bytes(other.tiles.tiles())
                    && bytes(self.tiles.curves()) == bytes(other.tiles.curves()))
    }
}

impl Drawn for PaintNativeView {
    fn order(&self) -> u32 {
        self.order
    }
    fn clipped(&self, area: &Sides) -> Self {
        let mut clipped = self.clone();
        clipped.content_mask.bounds = area.within(&self.content_mask.bounds).bounds();
        clipped
    }
    fn shown(&self) -> Sides {
        Sides::of(&self.bounds).within(&self.content_mask.bounds)
    }
    fn is_same(&self, other: &Self) -> bool {
        // Renderers erase what is beneath the view and draw nothing of it.
        (self.order, self.bounds, self.content_mask.bounds)
            == (other.order, other.bounds, other.content_mask.bounds)
    }
}

impl Drawn for PaintSurface {
    fn order(&self) -> u32 {
        self.order
    }
    fn shown(&self) -> Sides {
        Sides::of(&self.bounds).within(&self.content_mask.bounds)
    }
    fn clipped(&self, area: &Sides) -> Self {
        let mut clipped = self.clone();
        clipped.content_mask.bounds = area.within(&self.content_mask.bounds).bounds();
        clipped
    }
    fn is_same(&self, _: &Self) -> bool {
        // Its pixels can change in place.
        false
    }
}

impl Scene {
    /// The part of a batch that touches `area`. What is left out at its start
    /// and end does not. Only for the batches that need a scissor.
    pub fn touching(
        &self,
        batch: &PrimitiveBatch,
        area: Bounds<ScaledPixels>,
    ) -> Option<PrimitiveBatch> {
        // As when tiles are marked, a pixel more on each side.
        let area = Sides::of(&area.dilate(ScaledPixels(1.)));
        fn part<T: Drawn>(list: &[T], range: &Range<usize>, area: &Sides) -> Option<Range<usize>> {
            let touches = |drawn: &T| {
                let shown = drawn.shown();
                // Not told apart from a touch when it is not a number.
                !(shown.right < area.left
                    || shown.left > area.right
                    || shown.bottom < area.top
                    || shown.top > area.bottom)
            };
            let batch = &list[range.clone()];
            let first = batch.iter().position(touches)?;
            let last = batch.iter().rposition(touches)?;
            Some(range.start + first..range.start + last + 1)
        }
        Some(match batch {
            PrimitiveBatch::Paths(range) => {
                // The renderers count the tiles of every path of the batch.
                part(&self.paths, range, &area)?;
                PrimitiveBatch::Paths(range.clone())
            }
            PrimitiveBatch::PolychromeSprites { texture_id, range } => {
                PrimitiveBatch::PolychromeSprites {
                    texture_id: *texture_id,
                    range: part(&self.polychrome_sprites, range, &area)?,
                }
            }
            PrimitiveBatch::Surfaces(range) => {
                PrimitiveBatch::Surfaces(part(&self.surfaces, range, &area)?)
            }
            _ => unreachable!("clipped by its content mask"),
        })
    }

    /// How many primitives the scene draws.
    pub fn primitives(&self) -> usize {
        self.shadows.len()
            + self.quads.len()
            + self.paths.len()
            + self.underlines.len()
            + self.monochrome_sprites.len()
            + self.subpixel_sprites.len()
            + self.polychrome_sprites.len()
            + self.surfaces.len()
            + self.native_views.len()
    }
}
