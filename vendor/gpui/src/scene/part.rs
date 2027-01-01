use super::{
    PrimitiveBatch, PrimitiveKind, Quad, Scene, backdrop,
    changes::{CHANGE_TILE, Drawn, SceneChanges, Sides, Span},
};
use crate::{Bounds, Rgba, ScaledPixels, Size, point};

/// Some tiles of a frame, as few rectangles, and what has to be drawn to get
/// exactly their pixels: each rectangle cleared to its color, then the scene.
///
/// What reaches from these tiles into others is clipped to the rectangles by its
/// content mask, which ends between two pixels there. Images, video and paths
/// are not, as their shading can follow from their clipped shape. A renderer
/// clips them itself, see [`PrimitiveBatch::needs_scissor`].
#[derive(Default)]
pub struct ScenePart {
    /// What is drawn over the cleared rectangles.
    pub scene: Scene,
    /// The rectangles. They do not overlap.
    pub areas: Vec<PartArea>,
    columns: usize,
    rows: usize,
    /// The rectangle each tile is in, or `CLEAN`.
    area_of: Vec<u32>,
    /// How many of these are in rectangles: a tile, the one to its right and the
    /// two below them.
    around: Vec<u8>,
    tiles: Vec<Tile>,
    sides: Vec<Sides>,
    /// The lowest place of a live layer's sprites, in any tile.
    first_live: u64,
}

/// A rectangle of whole tiles.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct PartArea {
    /// Left, top, right and bottom, in device pixels.
    pub sides: [u32; 4],
    /// What the lowest quads leave there: red, green, blue and alpha, as the
    /// target holds them, from 0 to 1.
    pub color: [f32; 4],
}

impl PartArea {
    /// The rectangle as primitives are placed.
    pub fn bounds(&self) -> Bounds<ScaledPixels> {
        let [left, top, right, bottom] = self.sides.map(|side| ScaledPixels(side as f32));
        Bounds::from_corners(point(left, top), point(right, bottom))
    }
}

#[derive(Clone, Copy)]
struct Tile {
    color: [u8; 4],
    /// Quads before this one need no drawing here: they are in the color.
    first_quad: u32,
    /// The lowest place in the drawing order of anything but a quad.
    first_other: u64,
}

const CLEAN: u32 = u32::MAX;

/// Where the primitives of an order and kind come in the drawing order.
fn place(order: u32, kind: PrimitiveKind) -> u64 {
    u64::from(order) << 8 | kind as u64
}

impl PrimitiveBatch {
    /// Whether the batch of a [`ScenePart`] has to be clipped to each rectangle
    /// by the renderer.
    pub fn needs_scissor(&self) -> bool {
        matches!(
            self,
            Self::Paths(_) | Self::PolychromeSprites { .. } | Self::Surfaces(_)
        )
    }
}

impl ScenePart {
    /// Takes what `scene`, which `changes` followed last, shows in the `marked`
    /// tiles, row by row, of a target that is cleared to `color` at first.
    pub fn cut(
        &mut self,
        scene: &Scene,
        changes: &SceneChanges,
        marked: impl ExactSizeIterator<Item = bool>,
        color: [u8; 4],
    ) {
        let target = changes.target();
        let target = target.map(|side| i32::from(side).max(0) as usize);
        self.columns = changes.columns();
        self.rows = changes.tiles() / self.columns.max(1);
        assert_eq!(marked.len(), changes.tiles());
        self.area_of.clear();
        self.area_of
            .extend(marked.map(|marked| if marked { 0 } else { CLEAN }));
        self.tiles.clear();
        self.tiles.resize(
            self.area_of.len(),
            Tile {
                color,
                first_quad: u32::MAX,
                first_other: u64::MAX,
            },
        );
        self.first_live = u64::MAX;

        // Where nothing but plain quads lie at the bottom, their color is known.
        let it = changes;
        self.note(&scene.shadows, it.shadows.spans(), PrimitiveKind::Shadow);
        self.note(&scene.paths, it.paths.spans(), PrimitiveKind::Path);
        self.note(
            &scene.underlines,
            it.underlines.spans(),
            PrimitiveKind::Underline,
        );
        self.note(
            &scene.monochrome_sprites,
            it.monochrome_sprites.spans(),
            PrimitiveKind::MonochromeSprite,
        );
        self.note(
            &scene.subpixel_sprites,
            it.subpixel_sprites.spans(),
            PrimitiveKind::SubpixelSprite,
        );
        self.note(
            &scene.polychrome_sprites,
            it.polychrome_sprites.spans(),
            PrimitiveKind::PolychromeSprite,
        );
        self.note(&scene.surfaces, &it.surfaces, PrimitiveKind::Surface);
        self.note(
            &scene.native_views,
            it.native_views.spans(),
            PrimitiveKind::NativeView,
        );
        self.fold_quads(&scene.quads, it.quads.spans(), target);
        self.join(target);
        self.look_around();

        let mut out = std::mem::take(&mut self.scene);
        out.clear();
        for (index, (quad, span)) in scene.quads.iter().zip(it.quads.spans()).enumerate() {
            let index = index as u32;
            self.clip(quad, *span, &mut out.quads, |tile| {
                self.tiles[tile].first_quad <= index
            });
        }
        self.clip_all(&scene.shadows, it.shadows.spans(), &mut out.shadows);
        self.clip_all(
            &scene.underlines,
            it.underlines.spans(),
            &mut out.underlines,
        );
        self.clip_all(
            &scene.monochrome_sprites,
            it.monochrome_sprites.spans(),
            &mut out.monochrome_sprites,
        );
        self.clip_all(
            &scene.subpixel_sprites,
            it.subpixel_sprites.spans(),
            &mut out.subpixel_sprites,
        );
        self.clip_all(
            &scene.native_views,
            it.native_views.spans(),
            &mut out.native_views,
        );
        self.take(&scene.paths, it.paths.spans(), &mut out.paths);
        self.take(
            &scene.polychrome_sprites,
            it.polychrome_sprites.spans(),
            &mut out.polychrome_sprites,
        );
        self.take(&scene.surfaces, &it.surfaces, &mut out.surfaces);
        self.scene = out;
    }

    /// Remembers where a list lies lowest in each tile.
    fn note<T: Drawn>(&mut self, list: &[T], spans: &[Span], kind: PrimitiveKind) {
        for (item, span) in list.iter().zip(spans) {
            let place = place(item.order(), kind);
            if item.in_grid().is_some() {
                // There are too many of these to look at each one's tiles.
                self.first_live = self.first_live.min(place);
                continue;
            }
            if let Some(corners) = span.corners(self.columns) {
                for tile in corners {
                    let tile = &mut self.tiles[tile];
                    tile.first_other = tile.first_other.min(place);
                }
                continue;
            }
            for line in span.lines(self.columns) {
                for tile in &mut self.tiles[line] {
                    tile.first_other = tile.first_other.min(place);
                }
            }
        }
    }

    fn fold_quads(&mut self, quads: &[Quad], spans: &[Span], target: Size<usize>) {
        for (index, (quad, span)) in quads.iter().zip(spans).enumerate() {
            let shown = quad.shown();
            let plain = backdrop::plain(quad);
            // The tiles it covers whole.
            let within = |from: f32, to: f32, tile: usize, end: usize| {
                let start = tile * CHANGE_TILE;
                from <= start as f32 && to >= (start + CHANGE_TILE).min(end) as f32
            };
            for row in usize::from(span.top)..usize::from(span.bottom) {
                let covers_row = within(shown.top, shown.bottom, row, target.height);
                let columns = usize::from(span.left)..usize::from(span.right);
                let line = row * self.columns + columns.start..row * self.columns + columns.end;
                let tiles = self.area_of[line.clone()].iter().zip(&mut self.tiles[line]);
                for (column, (area, tile)) in columns.zip(tiles) {
                    if *area == CLEAN || tile.first_quad != u32::MAX {
                        continue;
                    }
                    let first = tile.first_other.min(self.first_live);
                    let folded = plain
                        .filter(|_| {
                            covers_row
                                && first > place(quad.order, PrimitiveKind::Quad)
                                && within(shown.left, shown.right, column, target.width)
                        })
                        .and_then(|plain| blend(plain, tile.color));
                    match folded {
                        Some(color) => tile.color = color,
                        None => tile.first_quad = index as u32,
                    }
                }
            }
        }
    }

    /// Joins tiles that start alike into rectangles.
    fn join(&mut self, target: Size<usize>) {
        self.areas.clear();
        self.sides.clear();
        let columns = self.columns;
        let side = |tiles: usize, most: usize| (tiles * CHANGE_TILE).min(most) as u32;
        let start = |tile: &Tile| (tile.color, tile.first_quad);
        for row in 0..self.rows {
            let mut at = row * columns;
            let end = at + columns;
            while let Some(first) = self.area_of[at..end].iter().position(|area| *area != CLEAN) {
                at += first;
                let first = start(&self.tiles[at]);
                let length = (at..end)
                    .position(|at| self.area_of[at] == CLEAN || start(&self.tiles[at]) != first)
                    .unwrap_or(end - at);
                let column = at - row * columns;
                let sides = [
                    side(column, target.width),
                    side(row, target.height),
                    side(column + length, target.width),
                    side(row + 1, target.height),
                ];
                // Onto the one above when both are equally wide.
                let above = at.checked_sub(columns).filter(|above| {
                    self.area_of[*above] != CLEAN && start(&self.tiles[*above]) == first
                });
                let above = above.map(|above| self.area_of[above]).filter(|above| {
                    let above = self.areas[*above as usize].sides;
                    (above[0], above[2]) == (sides[0], sides[2])
                });
                let index = above.unwrap_or(self.areas.len() as u32);
                match above {
                    Some(above) => self.areas[above as usize].sides[3] = sides[3],
                    None => self.areas.push(PartArea {
                        sides,
                        color: first.0.map(|level| level as f32 / 255.),
                    }),
                }
                self.area_of[at..at + length].fill(index);
                at += length;
            }
        }
        self.sides.extend(self.areas.iter().map(|area| {
            let [left, top, right, bottom] = area.sides.map(|side| side as f32);
            Sides {
                left,
                top,
                right,
                bottom,
            }
        }));
    }

    fn look_around(&mut self) {
        self.around.clear();
        let is_drawn = self.area_of.iter().map(|area| u8::from(*area != CLEAN));
        self.around.extend(is_drawn);
        // Past the last column comes the first of the next row, which only makes
        // for a second look. Each reads what the ones before it left alone.
        for next in [1, self.columns] {
            for tile in 0..self.around.len().saturating_sub(next) {
                self.around[tile] += self.around[tile + next];
            }
        }
    }

    /// Adds an item as often as it takes to draw it in the rectangles only, and
    /// there only in tiles where it `is_drawn`.
    #[inline]
    fn clip<T: Drawn>(
        &self,
        item: &T,
        span: Span,
        out: &mut Vec<T>,
        is_drawn: impl Fn(usize) -> bool,
    ) {
        let add = |area: u32, out: &mut Vec<T>| {
            let clipped = item.clipped(&self.sides[area as usize]);
            if !clipped.shown().is_empty() {
                out.push(clipped);
            }
        };
        if let Some([a, b, c, d]) = span.corners(self.columns) {
            let area = |tile: usize| {
                let area = self.area_of[tile];
                if is_drawn(tile) { area } else { CLEAN }
            };
            let areas @ [a, b, c, d] = [area(a), area(b), area(c), area(d)];
            if a & b & c & d == CLEAN {
                return;
            }
            if a != CLEAN && b != CLEAN && c != CLEAN && d != CLEAN {
                out.push(item.clone());
                return;
            }
            for (index, area) in areas.iter().enumerate() {
                if *area != CLEAN && !areas[..index].contains(area) {
                    add(*area, out);
                }
            }
            return;
        }
        let is_drawn = |tile: usize| self.area_of[tile] != CLEAN && is_drawn(tile);
        let mut tiles = span.lines(self.columns).flatten();
        if tiles.all(is_drawn) {
            if !span.is_empty() {
                out.push(item.clone());
            }
            return;
        }
        for (index, area) in self.areas.iter().enumerate() {
            let [left, top, ..] = area.sides.map(|side| side as usize / CHANGE_TILE);
            if is_drawn(top * self.columns + left) {
                add(index as u32, out);
            }
        }
    }

    fn clip_all<T: Drawn>(&self, list: &[T], spans: &[Span], out: &mut Vec<T>) {
        for (item, span) in list.iter().zip(spans) {
            if span.is_small() {
                // As nearly every glyph, of which there are thousands.
                match self.around[span.first(self.columns)] {
                    0 => continue,
                    4 => {
                        out.push(item.clone());
                        continue;
                    }
                    _ => {}
                }
            }
            self.clip(item, *span, out, |_| true);
        }
    }

    /// Adds what touches the rectangles as it is.
    fn take<T: Drawn>(&self, list: &[T], spans: &[Span], out: &mut Vec<T>) {
        for (item, span) in list.iter().zip(spans) {
            let mut tiles = span.lines(self.columns).flatten();
            if tiles.any(|tile| self.area_of[tile] != CLEAN) {
                out.push(item.clone());
            }
        }
    }
}

/// What a target holds after a plain color was drawn over what it held, or
/// `None` when a shader's arithmetic could round it to the next value.
fn blend(above: Rgba, below: [u8; 4]) -> Option<[u8; 4]> {
    let alpha = above.a;
    let mut stored = [0; 4];
    let sources = [above.r * alpha, above.g * alpha, above.b * alpha, alpha];
    for ((stored, source), below) in stored.iter_mut().zip(sources).zip(below) {
        let level = source * 255. + below as f32 * (1. - alpha);
        if (level.fract() - 0.5).abs() < 0.01 {
            return None;
        }
        *stored = level.round() as u8;
    }
    Some(stored)
}
