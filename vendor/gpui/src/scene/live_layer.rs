use super::{
    DrawOrder, MonochromeSprite, PaintOperation, PrimitiveKind, Scene, SpriteAnimationId,
    SubpixelSprite, sort_in_place,
};
use crate::{Bounds, Hsla, LiveLayer, ScaledPixels};
use std::{mem, ops::Range};

/// A live layer in a scene. Its sprites are only in the scene's sprite lists,
/// marked with the layer's index, so replacing them there is all it takes.
pub(super) struct PlacedLiveLayer {
    pub(super) layer: LiveLayer,
    pub(super) order: DrawOrder,
    /// Where its sprites are, when it was painted in cells.
    pub(super) sprites: Option<(PrimitiveKind, Range<usize>)>,
}

/// The glyphs a live layer is being given, in the sprite lists of its scene.
pub(crate) struct LiveGlyphs {
    pub(crate) monochrome: LiveSprites<MonochromeSprite>,
    pub(crate) subpixel: LiveSprites<SubpixelSprite>,
}

impl LiveGlyphs {
    /// Glyphs for the lists of no scene and of no layer.
    fn unplaced() -> Self {
        Self {
            monochrome: LiveSprites::append(Vec::new(), 0, MonochromeSprite::UNMARKED),
            subpixel: LiveSprites::append(Vec::new(), 0, SubpixelSprite::UNMARKED),
        }
    }
}

/// A sprite list whose sprites of one layer are being replaced. A moving
/// picture has nearly as many glyphs as a moment ago, so they are written over
/// the old ones.
pub(crate) struct LiveSprites<T> {
    list: Vec<T>,
    /// The old sprites that are not replaced yet.
    old: Range<usize>,
    /// The new ones that found no place there.
    added: Vec<T>,
    /// The sprites of others that belong right behind all of them.
    rest: Vec<T>,
    order: DrawOrder,
    mark: u32,
    /// The one texture of the old and the new sprites. The list stays sorted
    /// then. Text fills several over time.
    texture: Option<u32>,
}

impl<T: LayerSprite> LiveSprites<T> {
    /// Starts adding sprites at the end of `list`.
    fn append(list: Vec<T>, order: DrawOrder, mark: u32) -> Self {
        Self {
            old: list.len()..list.len(),
            list,
            added: Vec::new(),
            rest: Vec::new(),
            order,
            mark,
            texture: None,
        }
    }

    /// Starts replacing the marked sprites of the sorted `list`.
    fn replace(list: Vec<T>, order: DrawOrder, mark: u32) -> Self {
        let of_order = of_order(&list, order);
        let sprites = &list[of_order.clone()];
        let marked = |sprite: &T| sprite.mark() == mark;
        let mut replacing = Self {
            old: of_order.end..of_order.end,
            added: Vec::new(),
            rest: Vec::new(),
            order,
            mark,
            texture: None,
            list: Vec::new(),
        };
        if let Some(first) = sprites.iter().position(marked)
            && let Some(last) = sprites.iter().rposition(marked)
        {
            replacing.old = of_order.start + first..of_order.start + last + 1;
            if sprites[first].texture() == sprites[last].texture() {
                replacing.texture = Some(sprites[first].texture());
            }
            // Others of the same order can be in between when the layer has
            // several textures, as the list is sorted by these.
            let between = sprites[first..=last].iter();
            replacing.rest = between.filter(|sprite| !marked(sprite)).copied().collect();
        }
        replacing.list = list;
        replacing
    }

    /// Adds `sprite` as it looks at `bounds` in `color`.
    #[inline]
    pub(crate) fn push(&mut self, sprite: &T, bounds: Bounds<ScaledPixels>, color: Hsla) {
        if self.texture != Some(sprite.texture()) {
            self.texture = None;
        }
        // Written in place: a picture has thousands of these, many times a second.
        if let Some(old) = self.old.next().and_then(|index| self.list.get_mut(index)) {
            *old = *sprite;
            old.place(self.order, self.mark, bounds, color);
        } else {
            self.push_new(sprite, bounds, color);
        }
    }

    #[inline(never)]
    fn push_new(&mut self, sprite: &T, bounds: Bounds<ScaledPixels>, color: Hsla) {
        let mut sprite = *sprite;
        sprite.place(self.order, self.mark, bounds, color);
        if self.old.end == self.list.len() {
            self.list.push(sprite);
            self.old = self.list.len()..self.list.len();
        } else {
            self.added.push(sprite);
        }
    }

    /// Adds the contiguous sprites of a single live layer from the last frame.
    fn push_all(&mut self, sprites: &[T]) {
        let start = self.list.len();
        self.list.extend_from_slice(sprites);
        // Replaying the layer at the same depth and index leaves its marks intact.
        if let Some(first) = sprites.first()
            && (first.order() != self.order || first.mark() != self.mark)
        {
            for sprite in &mut self.list[start..] {
                sprite.mark_as(self.order, self.mark);
            }
        }
        self.old = self.list.len()..self.list.len();
    }

    fn into_sprites(self) -> Vec<T> {
        self.list
    }

    /// Returns the list, sorted as [`Scene::finish`] sorts it. In one texture
    /// the sprites of the layer lie next to each other. Others of the
    /// same order do not overlap the layer, so whether they come before or
    /// after it shows nowhere.
    fn replaced(mut self) -> Vec<T> {
        let behind = self.added.into_iter().chain(self.rest);
        self.list.splice(self.old, behind);
        if self.texture.is_none() {
            let of_order = of_order(&self.list, self.order);
            sort_in_place(&mut self.list[of_order], &mut Vec::new(), |sprite| {
                (sprite.texture(), 0)
            });
        }
        self.list
    }
}

/// A sprite that can be marked as part of a live layer.
pub(crate) trait LayerSprite: Copy {
    const KIND: PrimitiveKind;
    const UNMARKED: u32;
    fn place(&mut self, order: DrawOrder, mark: u32, bounds: Bounds<ScaledPixels>, color: Hsla);
    fn mark_as(&mut self, order: DrawOrder, mark: u32);
    fn mark(&self) -> u32;
    fn bounds(&self) -> Bounds<ScaledPixels>;
    fn order(&self) -> DrawOrder;
    fn texture(&self) -> u32;
}

/// The mark of a live layer. Sprites carry it in a field that aligns them and
/// that renderers ignore. The high bit tells it from the ids of animations.
pub(super) fn mark(layer: usize) -> u32 {
    1 << 31 | layer as u32
}

impl MonochromeSprite {
    /// Whether it belongs to a live layer.
    #[inline]
    pub(super) fn is_live(&self) -> bool {
        self.animation.0 >> 31 != 0 && self.animation != SpriteAnimationId::NONE
    }
}

impl SubpixelSprite {
    /// Whether it belongs to a live layer.
    #[inline]
    pub(super) fn is_live(&self) -> bool {
        self.pad >> 31 != 0
    }
}

impl LayerSprite for MonochromeSprite {
    const KIND: PrimitiveKind = PrimitiveKind::MonochromeSprite;
    const UNMARKED: u32 = SpriteAnimationId::NONE.0;
    #[inline]
    fn place(&mut self, order: DrawOrder, mark: u32, bounds: Bounds<ScaledPixels>, color: Hsla) {
        self.mark_as(order, mark);
        self.bounds = bounds;
        self.color = color;
    }
    #[inline]
    fn mark_as(&mut self, order: DrawOrder, mark: u32) {
        self.order = order;
        self.animation = SpriteAnimationId(mark);
    }
    fn mark(&self) -> u32 {
        self.animation.0
    }
    fn bounds(&self) -> Bounds<ScaledPixels> {
        self.bounds
    }
    fn order(&self) -> DrawOrder {
        self.order
    }
    fn texture(&self) -> u32 {
        self.tile.texture_id.index
    }
}

impl LayerSprite for SubpixelSprite {
    const KIND: PrimitiveKind = PrimitiveKind::SubpixelSprite;
    const UNMARKED: u32 = 0;
    #[inline]
    fn place(&mut self, order: DrawOrder, mark: u32, bounds: Bounds<ScaledPixels>, color: Hsla) {
        self.mark_as(order, mark);
        self.bounds = bounds;
        self.color = color;
    }
    #[inline]
    fn mark_as(&mut self, order: DrawOrder, mark: u32) {
        self.order = order;
        self.pad = mark;
    }
    fn mark(&self) -> u32 {
        self.pad
    }
    fn bounds(&self) -> Bounds<ScaledPixels> {
        self.bounds
    }
    fn order(&self) -> DrawOrder {
        self.order
    }
    fn texture(&self) -> u32 {
        self.tile.texture_id.index
    }
}

impl Scene {
    /// Starts a live layer on top of what is painted so far.
    pub(crate) fn begin_live_layer(&mut self, layer: &LiveLayer) -> LiveGlyphs {
        if !self.layer_stack.is_empty() {
            // The layer around it orders its sprites by what was painted, so
            // these become ordinary ones, which can't be replaced.
            return LiveGlyphs::unplaced();
        }
        // Whichever kind of glyphs the layer shows, now or later.
        let order = self.primitive_bounds.insert(
            layer.bounds(),
            PrimitiveKind::SubpixelSprite,
            PrimitiveKind::MonochromeSprite.max_shared_kind(),
        );
        let index = self.live_layers.len();
        self.live_layers.push(PlacedLiveLayer {
            layer: layer.clone(),
            order,
            sprites: None,
        });
        self.paint_operations.push(PaintOperation::LiveLayer(index));
        LiveGlyphs {
            monochrome: LiveSprites::append(
                mem::take(&mut self.monochrome_sprites),
                order,
                mark(index),
            ),
            subpixel: LiveSprites::append(
                mem::take(&mut self.subpixel_sprites),
                order,
                mark(index),
            ),
        }
    }

    pub(crate) fn end_live_layer(&mut self, glyphs: LiveGlyphs) {
        if !self.layer_stack.is_empty() {
            for sprite in glyphs.monochrome.into_sprites() {
                self.insert_primitive(sprite);
            }
            for sprite in glyphs.subpixel.into_sprites() {
                self.insert_primitive(sprite);
            }
            return;
        }
        self.monochrome_sprites = glyphs.monochrome.into_sprites();
        self.subpixel_sprites = glyphs.subpixel.into_sprites();
    }

    pub(super) fn replay_live_layer(&mut self, index: usize, prev_scene: &Scene) {
        let PlacedLiveLayer {
            layer,
            order,
            sprites,
        } = &prev_scene.live_layers[index];
        let mut glyphs = self.begin_live_layer(layer);
        if let Some((kind, range)) = sprites.clone() {
            if kind == PrimitiveKind::MonochromeSprite {
                let sprites = &prev_scene.monochrome_sprites[range];
                glyphs.monochrome.push_all(sprites);
            } else {
                let sprites = &prev_scene.subpixel_sprites[range];
                glyphs.subpixel.push_all(sprites);
            }
            self.end_live_layer(glyphs);
            return;
        }
        let monochrome = marked(&prev_scene.monochrome_sprites, *order, index);
        let subpixel = marked(&prev_scene.subpixel_sprites, *order, index);
        monochrome.for_each(|sprite| glyphs.monochrome.push(&sprite, sprite.bounds, sprite.color));
        subpixel.for_each(|sprite| glyphs.subpixel.push(&sprite, sprite.bounds, sprite.color));
        self.end_live_layer(glyphs);
    }

    pub(crate) fn shows_live_layer(&self, layer: &LiveLayer) -> bool {
        self.live_layers.iter().any(|placed| placed.layer.is(layer))
    }

    /// Starts replacing the glyphs of a layer in this finished scene, or
    /// returns `None` when it does not show the layer.
    pub(crate) fn begin_replacing_live_layer(&mut self, layer: &LiveLayer) -> Option<LiveGlyphs> {
        let index = self
            .live_layers
            .iter()
            .position(|placed| placed.layer.is(layer))?;
        let order = self.live_layers[index].order;
        Some(LiveGlyphs {
            monochrome: LiveSprites::replace(
                mem::take(&mut self.monochrome_sprites),
                order,
                mark(index),
            ),
            subpixel: LiveSprites::replace(
                mem::take(&mut self.subpixel_sprites),
                order,
                mark(index),
            ),
        })
    }

    pub(crate) fn end_replacing_live_layer(&mut self, glyphs: LiveGlyphs) {
        self.monochrome_sprites = glyphs.monochrome.replaced();
        self.subpixel_sprites = glyphs.subpixel.replaced();
        self.find_live_cells();
        self.set_changed();
        self.find_animated_sprites();
    }
}

/// Where the sprites of an order are in a sorted list.
pub(super) fn of_order<T: LayerSprite>(sprites: &[T], order: DrawOrder) -> Range<usize> {
    let start = sprites.partition_point(|sprite| sprite.order() < order);
    let end = sprites.partition_point(|sprite| sprite.order() <= order);
    start..end
}

fn marked<T: LayerSprite>(
    sprites: &[T],
    order: DrawOrder,
    layer: usize,
) -> impl Iterator<Item = T> {
    sprites[of_order(sprites, order)]
        .iter()
        .filter(move |sprite| sprite.mark() == mark(layer))
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        AtlasTextureId, AtlasTextureKind, AtlasTile, ContentMask, PrimitiveBatch, Quad, TileId,
        TransformationMatrix, point, size,
    };

    fn area(x: f32, y: f32, width: f32, height: f32) -> Bounds<ScaledPixels> {
        Bounds {
            origin: point(ScaledPixels(x), ScaledPixels(y)),
            size: size(ScaledPixels(width), ScaledPixels(height)),
        }
    }

    fn quad(bounds: Bounds<ScaledPixels>) -> Quad {
        Quad {
            order: 0,
            border_style: Default::default(),
            bounds,
            content_mask: ContentMask { bounds },
            background: Default::default(),
            border_color: Default::default(),
            corner_radii: Default::default(),
            border_widths: Default::default(),
        }
    }

    fn tile(texture: u32, kind: AtlasTextureKind) -> AtlasTile {
        AtlasTile {
            texture_id: AtlasTextureId {
                index: texture,
                kind,
            },
            tile_id: TileId(texture),
            padding: 0,
            bounds: Default::default(),
        }
    }

    fn monochrome(bounds: Bounds<ScaledPixels>, texture: u32) -> MonochromeSprite {
        MonochromeSprite {
            order: 0,
            animation: SpriteAnimationId::NONE,
            tile: tile(texture, AtlasTextureKind::Monochrome),
            bounds,
            content_mask: ContentMask { bounds },
            color: Hsla::default(),
            transformation: TransformationMatrix::unit(),
        }
    }

    fn subpixel(bounds: Bounds<ScaledPixels>, texture: u32) -> SubpixelSprite {
        SubpixelSprite {
            order: 0,
            pad: 0,
            tile: tile(texture, AtlasTextureKind::Subpixel),
            bounds,
            content_mask: ContentMask { bounds },
            color: Hsla::default(),
            transformation: TransformationMatrix::unit(),
        }
    }

    /// The glyphs of a pane at `x`: how many, in how many textures.
    fn fill(glyphs: &mut LiveGlyphs, x: f32, count: usize, textures: u32) {
        for index in 0..count {
            let bounds = area(x + index as f32, 5., 3., 3.);
            let texture = index as u32 % textures;
            let color = Hsla::default();
            let sprite = monochrome(bounds, texture);
            glyphs.monochrome.push(&sprite, bounds, color);
            let sprite = subpixel(bounds, texture);
            glyphs.subpixel.push(&sprite, bounds, color);
        }
    }

    /// Two panes side by side with text beside, over and under them.
    fn scene(panes: &[LiveLayer; 2], counts: [usize; 2], textures: u32) -> Scene {
        let mut scene = Scene::default();
        scene.insert_primitive(quad(area(0., 0., 300., 50.)));
        scene.insert_primitive(monochrome(area(210., 5., 3., 3.), 0));
        for (index, pane) in panes.iter().enumerate() {
            let mut glyphs = scene.begin_live_layer(pane);
            fill(&mut glyphs, index as f32 * 100., counts[index], textures);
            scene.end_live_layer(glyphs);
        }
        scene.insert_primitive(monochrome(area(220., 5., 3., 3.), 1));
        scene.insert_primitive(subpixel(area(230., 5., 3., 3.), 1));
        scene.insert_primitive(quad(area(20., 0., 150., 20.)));
        scene.insert_primitive(monochrome(area(30., 5., 3., 3.), 0));
        scene.insert_primitive(subpixel(area(40., 5., 3., 3.), 0));
        scene.finish();
        scene
    }

    /// What is drawn, batch by batch. Glyphs of one batch keep their order
    /// within a pane; beside each other they do not overlap.
    fn drawn(scene: &Scene) -> Vec<String> {
        let pane = |bounds: &Bounds<ScaledPixels>| (bounds.origin.x.0 / 100.) as u32;
        scene
            .batches()
            .map(|batch| {
                let mut shown = match &batch {
                    PrimitiveBatch::MonochromeSprites { range, .. } => scene.monochrome_sprites
                        [range.clone()]
                    .iter()
                    .map(|sprite| (sprite.bounds, sprite.texture()))
                    .collect(),
                    PrimitiveBatch::SubpixelSprites { range, .. } => scene.subpixel_sprites
                        [range.clone()]
                    .iter()
                    .map(|sprite| (sprite.bounds, sprite.texture()))
                    .collect(),
                    _ => Vec::new(),
                };
                shown.sort_by_key(|(bounds, _)| pane(bounds));
                format!("{batch:?} {shown:?}")
            })
            .collect()
    }

    #[test]
    fn replaced_glyphs_are_drawn_as_if_painted() {
        let panes = [
            LiveLayer::new(area(0., 0., 100., 50.), 1.),
            LiveLayer::new(area(100., 0., 100., 50.), 1.),
        ];
        for textures in [1, 3] {
            for (from, to) in [([9, 7], [4, 12]), ([0, 5], [6, 0]), ([8, 8], [8, 8])] {
                let mut replaced = scene(&panes, from, textures);
                let version = replaced.version();
                for (index, pane) in panes.iter().enumerate() {
                    let mut glyphs = replaced.begin_replacing_live_layer(pane).unwrap();
                    fill(&mut glyphs, index as f32 * 100., to[index], textures);
                    replaced.end_replacing_live_layer(glyphs);
                }
                assert!(version.is_some() && version != replaced.version());
                let painted = drawn(&scene(&panes, to, textures));
                assert_eq!(drawn(&replaced), painted, "{from:?} to {to:?}");
                // A view drawn again replays them too.
                let mut replayed = Scene::default();
                replayed.replay(0..replaced.len(), &replaced);
                replayed.finish();
                assert_eq!(drawn(&replayed), painted, "{from:?} to {to:?}, replayed");
            }
        }
    }

    /// Glyphs added in one texture end up behind others of the same order. The
    /// next replacement must leave those alone.
    #[test]
    fn replacing_again_keeps_the_sprites_of_others() {
        let panes = [
            LiveLayer::new(area(0., 0., 100., 50.), 1.),
            LiveLayer::new(area(100., 0., 100., 50.), 1.),
        ];
        let mut replaced = scene(&panes, [9, 7], 2);
        for count in [30, 30, 12] {
            let mut glyphs = replaced.begin_replacing_live_layer(&panes[0]).unwrap();
            fill(&mut glyphs, 0., count, 1);
            replaced.end_replacing_live_layer(glyphs);
            let others = |scene: &Scene| {
                let monochrome = scene.monochrome_sprites.iter();
                let subpixel = scene.subpixel_sprites.iter();
                (
                    monochrome.filter(|sprite| sprite.mark() != mark(0)).count(),
                    subpixel.filter(|sprite| sprite.mark() != mark(0)).count(),
                )
            };
            assert_eq!(others(&replaced), (7 + 3, 7 + 2));
            assert_eq!(replaced.monochrome_sprites.len(), count + 7 + 3);
            assert_eq!(replaced.subpixel_sprites.len(), count + 7 + 2);
        }
    }

    #[test]
    fn a_live_layer_inside_a_layer_is_ordinary() {
        let pane = LiveLayer::new(area(0., 0., 100., 50.), 1.);
        let mut scene = Scene::default();
        scene.push_layer();
        let mut glyphs = scene.begin_live_layer(&pane);
        fill(&mut glyphs, 0., 5, 1);
        scene.end_live_layer(glyphs);
        scene.pop_layer();
        scene.finish();
        assert_eq!(scene.monochrome_sprites.len(), 5);
        assert!(!scene.shows_live_layer(&pane));
        assert!(scene.begin_replacing_live_layer(&pane).is_none());
    }
}
