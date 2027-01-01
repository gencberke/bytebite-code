use super::{
    MonochromeSprite, PaintNativeView, PaintedPath, PolychromeSprite, PrimitiveBatch, Quad, Scene,
    Shadow, SubpixelSprite, Underline,
};
use crate::{Bounds, DevicePixels, ScaledPixels, Size};
use std::{ops::Range, rc::Rc, slice};

/// The side of a tile, in device pixels.
pub const CHANGE_TILE: usize = 64;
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
    /// Whether the lists are those of the last frame.
    known: bool,
    shadows: Vec<Shadow>,
    quads: Vec<Quad>,
    paths: Vec<PaintedPath>,
    underlines: Vec<Underline>,
    monochrome_sprites: Vec<MonochromeSprite>,
    subpixel_sprites: Vec<SubpixelSprite>,
    polychrome_sprites: Vec<PolychromeSprite>,
    native_views: Vec<PaintNativeView>,
    surfaces: Vec<Bounds<ScaledPixels>>,
}

impl SceneChanges {
    /// Starts the next frame, which shows the finished `scene` in `target`. Put
    /// into `seed` what else all of its pixels depend on. Returns whether there
    /// was a frame to compare it with.
    pub fn follow(&mut self, scene: &Scene, target: Size<DevicePixels>, seed: u64) -> bool {
        let known = self.known && self.target == target && self.seed == seed;
        self.start(target);
        self.seed = seed;
        self.known = true;
        let mut marks = Marks {
            columns: self.columns,
            rows: self.rows,
            changed_in: &mut self.changed_in,
            frame: self.frame,
            left: 0,
        };
        if known {
            marks.left = marks.changed_in.len();
        } else {
            marks.changed_in.fill(self.frame);
        }
        follow_list(&mut self.shadows, &scene.shadows, &mut marks);
        follow_list(&mut self.quads, &scene.quads, &mut marks);
        follow_list(&mut self.paths, &scene.paths, &mut marks);
        follow_list(&mut self.underlines, &scene.underlines, &mut marks);
        follow_list(
            &mut self.monochrome_sprites,
            &scene.monochrome_sprites,
            &mut marks,
        );
        follow_list(
            &mut self.subpixel_sprites,
            &scene.subpixel_sprites,
            &mut marks,
        );
        follow_list(
            &mut self.polychrome_sprites,
            &scene.polychrome_sprites,
            &mut marks,
        );
        follow_list(&mut self.native_views, &scene.native_views, &mut marks);
        // The pixels of a surface can change in place.
        self.surfaces.iter().for_each(|shown| marks.mark(*shown));
        self.surfaces.clear();
        self.surfaces.extend(
            scene
                .surfaces
                .iter()
                .map(|surface| surface.bounds.intersect(&surface.content_mask.bounds)),
        );
        self.surfaces.iter().for_each(|shown| marks.mark(*shown));
        if !known || marks.left < marks.changed_in.len() {
            self.last_change = self.frame;
        }
        known
    }

    /// Starts a frame without a look at its scene: every tile counts as changed,
    /// and in the frame after it too.
    pub fn skip(&mut self, target: Size<DevicePixels>) {
        self.start(target);
        self.changed_in.fill(self.frame);
        self.last_change = self.frame;
        self.known = false;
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

struct Marks<'a> {
    columns: usize,
    rows: usize,
    changed_in: &'a mut [u64],
    frame: u64,
    /// The tiles that are not marked yet.
    left: usize,
}

impl Marks<'_> {
    fn mark(&mut self, shown: Bounds<ScaledPixels>) {
        if self.left == 0 {
            return;
        }
        // A pixel more on each side, for the rounding of coordinates. Casts
        // saturate, and turn what is not a number into the first tile.
        let tile = |at: f32| (at as usize) / CHANGE_TILE;
        let left = tile(shown.origin.x.0 - 1.);
        let right = (tile(shown.right().0 + 1.) + 1).min(self.columns);
        let top = tile(shown.origin.y.0 - 1.);
        let bottom = (tile(shown.bottom().0 + 1.) + 1).min(self.rows);
        if left >= right {
            return;
        }
        for row in top..bottom {
            let row = row * self.columns;
            for changed_in in &mut self.changed_in[row + left..row + right] {
                self.left -= usize::from(*changed_in != self.frame);
                *changed_in = self.frame;
            }
        }
    }
}

/// Marks what differs between the lists of two frames, and keeps the new one.
fn follow_list<T: Drawn>(old: &mut Vec<T>, new: &[T], marks: &mut Marks) {
    let mut start = 0;
    if marks.left > 0 {
        start = same_start(old, new);
        let end = same_end(&old[start..], &new[start..]);
        let changed = start..new.len() - end;
        mark_differences(&old[start..old.len() - end], &new[changed.clone()], marks);
        if old.len() == new.len() {
            old[changed.clone()].clone_from_slice(&new[changed]);
            return;
        }
    }
    old.truncate(start);
    old.extend_from_slice(&new[start..]);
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
/// others touch.
fn mark_differences<T: Drawn>(old: &[T], new: &[T], marks: &mut Marks) {
    let (mut at, mut new_at) = (0, 0);
    let mut failed = 0;
    while marks.left > 0 && (at < old.len() || new_at < new.len()) {
        let (Some(before), Some(after)) = (old.get(at), new.get(new_at)) else {
            old[at..]
                .iter()
                .chain(&new[new_at..])
                .for_each(|drawn| marks.mark(drawn.shown()));
            return;
        };
        if before.is_same(after) {
            at += 1;
            new_at += 1;
            continue;
        }
        // The lists go on alike after something was added or removed.
        let looks = failed < LOOKS || failed % LATER_LOOKS == 0;
        let ahead = looks.then(|| {
            (1..=LOOK_AHEAD).find_map(|by| {
                if new.get(new_at + by).is_some_and(|new| before.is_same(new)) {
                    Some((0, by))
                } else if old.get(at + by).is_some_and(|old| old.is_same(after)) {
                    Some((by, 0))
                } else {
                    None
                }
            })
        });
        let ahead = ahead.flatten();
        failed = if ahead.is_some() { 0 } else { failed + 1 };
        let (removed, added) = ahead.unwrap_or((1, 1));
        let removed = &old[at..at + removed];
        let added = &new[new_at..new_at + added];
        removed
            .iter()
            .chain(added)
            .for_each(|drawn| marks.mark(drawn.shown()));
        at += removed.len();
        new_at += added.len();
    }
}

/// A primitive as one of its renderers draws it.
trait Drawn: Clone {
    /// Where it can change pixels.
    fn shown(&self) -> Bounds<ScaledPixels>;
    /// Whether both give the same pixels at the same place in the sequence.
    fn is_same(&self, other: &Self) -> bool;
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

macro_rules! drawn {
    ($($kind:ty => |$item:ident| $shown:expr;)*) => {
        $(impl Drawn for $kind {
            #[inline]
            fn shown(&self) -> Bounds<ScaledPixels> {
                let $item = self;
                $shown.intersect(&$item.content_mask.bounds)
            }
            #[inline]
            fn is_same(&self, other: &Self) -> bool {
                bytes(slice::from_ref(self)) == bytes(slice::from_ref(other))
            }
            fn all_same(some: &[Self], others: &[Self]) -> bool {
                bytes(some) == bytes(others)
            }
        })*
    };
}

drawn! {
    Shadow => |shadow| shadow.bounds;
    Quad => |quad| quad.bounds;
    Underline => |underline| underline.bounds;
    MonochromeSprite => |sprite| sprite.transformation.transform_bounds(sprite.bounds);
    SubpixelSprite => |sprite| sprite.transformation.transform_bounds(sprite.bounds);
    PolychromeSprite => |sprite| sprite.bounds;
}

impl Drawn for PaintedPath {
    fn shown(&self) -> Bounds<ScaledPixels> {
        self.bounds.intersect(&self.paint.content_mask.bounds)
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
    fn shown(&self) -> Bounds<ScaledPixels> {
        self.bounds.intersect(&self.content_mask.bounds)
    }
    fn is_same(&self, other: &Self) -> bool {
        // Renderers erase what is beneath the view and draw nothing of it.
        (self.order, self.bounds, self.content_mask.bounds)
            == (other.order, other.bounds, other.content_mask.bounds)
    }
}

impl Scene {
    /// The part of a batch that touches `area`. What is left out at its start
    /// and end does not.
    pub fn touching(
        &self,
        batch: PrimitiveBatch,
        area: Bounds<ScaledPixels>,
    ) -> Option<PrimitiveBatch> {
        // As when tiles are marked, a pixel more on each side.
        let area = area.dilate(ScaledPixels(1.));
        fn part<T: Drawn>(
            list: &[T],
            range: Range<usize>,
            area: &Bounds<ScaledPixels>,
        ) -> Option<Range<usize>> {
            let touches = |drawn: &T| {
                let shown = drawn.shown();
                // Not told apart from a touch when it is not a number.
                !(shown.right() < area.origin.x
                    || shown.origin.x > area.right()
                    || shown.bottom() < area.origin.y
                    || shown.origin.y > area.bottom())
            };
            let batch = &list[range.clone()];
            let first = batch.iter().position(touches)?;
            let last = batch.iter().rposition(touches)?;
            Some(range.start + first..range.start + last + 1)
        }
        Some(match batch {
            PrimitiveBatch::Shadows(range) => {
                PrimitiveBatch::Shadows(part(&self.shadows, range, &area)?)
            }
            PrimitiveBatch::Quads(range) => PrimitiveBatch::Quads(part(&self.quads, range, &area)?),
            PrimitiveBatch::Paths(range) => {
                // The renderers count the tiles of every path of the batch.
                part(&self.paths, range.clone(), &area)?;
                PrimitiveBatch::Paths(range)
            }
            PrimitiveBatch::Underlines(range) => {
                PrimitiveBatch::Underlines(part(&self.underlines, range, &area)?)
            }
            PrimitiveBatch::MonochromeSprites { texture_id, range } => {
                PrimitiveBatch::MonochromeSprites {
                    texture_id,
                    range: part(&self.monochrome_sprites, range, &area)?,
                }
            }
            PrimitiveBatch::SubpixelSprites { texture_id, range } => {
                PrimitiveBatch::SubpixelSprites {
                    texture_id,
                    range: part(&self.subpixel_sprites, range, &area)?,
                }
            }
            PrimitiveBatch::PolychromeSprites { texture_id, range } => {
                PrimitiveBatch::PolychromeSprites {
                    texture_id,
                    range: part(&self.polychrome_sprites, range, &area)?,
                }
            }
            PrimitiveBatch::Surfaces(range) => PrimitiveBatch::Surfaces(range),
            PrimitiveBatch::NativeViews(range) => PrimitiveBatch::NativeViews(range),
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
