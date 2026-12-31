use super::round_half_toward_zero;
use crate::{
    AtlasTile, Bounds, ContentMask, DevicePixels, DrawOrder, FontId, GlyphId, Hsla,
    MonochromeSprite, Pixels, Point, RenderGlyphParams, Result, SUBPIXEL_VARIANTS_X,
    SUBPIXEL_VARIANTS_Y, ScaledPixels, SubpixelSprite, TransformationMatrix, Window,
    scene::{LiveGlyphs, SpriteAnimationId},
};
use std::rc::Rc;

/// Glyphs painted as one flat layer that can be replaced between frames.
///
/// The window presents its last scene again with the new glyphs. No view is
/// rendered, laid out or painted, so a small animation costs only what it
/// paints itself. A cached view drawn again later replays the newest glyphs.
#[derive(Clone)]
pub struct LiveLayer(Rc<Area>);

struct Area {
    /// What the layer may cover. Its place in the drawing order follows from
    /// this and not from the glyphs of one moment, so it holds for all of them.
    bounds: Bounds<ScaledPixels>,
    opacity: f32,
}

impl LiveLayer {
    pub(crate) fn new(bounds: Bounds<ScaledPixels>, opacity: f32) -> Self {
        Self(Rc::new(Area { bounds, opacity }))
    }

    pub(crate) fn bounds(&self) -> Bounds<ScaledPixels> {
        self.0.bounds
    }

    pub(crate) fn is(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Window {
    /// Paints the glyphs `paint` paints as a layer that
    /// [`Self::repaint_live_layer`] can replace. They are clipped to `bounds`.
    ///
    /// This method should only be called as part of the paint phase of element drawing.
    pub fn paint_live_layer(
        &mut self,
        bounds: Bounds<Pixels>,
        paint: impl FnOnce(&mut GlyphPainter),
    ) -> LiveLayer {
        self.invalidator.debug_assert_paint();
        let bounds = bounds.intersect(&self.content_mask().bounds);
        let layer = LiveLayer::new(self.cover_bounds(bounds), self.element_opacity());
        let glyphs = self.next_frame.scene.begin_live_layer(&layer);
        let glyphs = self.paint_live_glyphs(&layer, glyphs, paint);
        self.next_frame.scene.end_live_layer(glyphs);
        layer
    }

    /// Replaces the glyphs of a layer in the last frame and presents that frame
    /// again. Returns false, having changed nothing, when the last frame does
    /// not show the layer or can't be shown again. Notify its view instead.
    pub fn repaint_live_layer(
        &mut self,
        layer: &LiveLayer,
        paint: impl FnOnce(&mut GlyphPainter),
    ) -> bool {
        // A pending refresh paints every view again, perhaps at another scale.
        // A window that is only dirty is fine: views that did not change replay
        // the last frame, and with it the glyphs put there now.
        if !self.invalidator.not_drawing()
            || self.refreshing
            || !self.rendered_frame.scene.shows_live_layer(layer)
        {
            return false;
        }
        if self.sprite_atlas.take_glyphs_invalidated() {
            // The tiles of all text in the last frame may be gone.
            self.glyph_cache.clear();
            self.refresh();
            return false;
        }
        let Some(glyphs) = self.rendered_frame.scene.begin_replacing_live_layer(layer) else {
            return false;
        };
        let glyphs = self.paint_live_glyphs(layer, glyphs, paint);
        self.rendered_frame.scene.end_replacing_live_layer(glyphs);
        self.needs_present.set(true);
        self.platform_window.schedule_frame();
        // Presenting again does not dirty the window, so the platform's frame
        // source must be woken explicitly.
        self.invalidator.wake_platform();
        true
    }

    fn paint_live_glyphs(
        &mut self,
        layer: &LiveLayer,
        glyphs: LiveGlyphs,
        paint: impl FnOnce(&mut GlyphPainter),
    ) -> LiveGlyphs {
        let mut painter = GlyphPainter {
            window: self,
            content_mask: ContentMask {
                bounds: layer.bounds(),
            },
            opacity: layer.0.opacity,
            tiles: [const { None }; TILES],
            dilation: None,
            glyphs,
        };
        paint(&mut painter);
        painter.glyphs
    }
}

const TILES: usize = 32;

/// Paints the glyphs of a [`LiveLayer`]. A moving picture consists of a few
/// glyphs shown thousands of times, so what was found out for one is kept.
pub struct GlyphPainter<'a> {
    window: &'a mut Window,
    content_mask: ContentMask<ScaledPixels>,
    opacity: f32,
    /// The tile last used for a glyph, by the low bits of the glyph's id.
    tiles: [Option<(RenderGlyphParams, Option<(Bounds<DevicePixels>, AtlasTile)>)>; TILES],
    /// The dilation of the last color. It follows how light a color is and
    /// not its alpha, in which most neighboring glyphs differ.
    dilation: Option<([f32; 3], u8)>,
    glyphs: LiveGlyphs,
}

impl GlyphPainter<'_> {
    /// Paints a monochrome glyph exactly as [`Window::paint_glyph`] does.
    pub fn paint_glyph(
        &mut self,
        origin: Point<Pixels>,
        font_id: FontId,
        glyph_id: GlyphId,
        font_size: Pixels,
        color: Hsla,
    ) -> Result<()> {
        let window = &mut *self.window;
        let scale_factor = window.scale_factor();
        let glyph_origin = origin.scale(scale_factor);
        let quantized_origin = Point::new(
            round_half_toward_zero(glyph_origin.x.0 * SUBPIXEL_VARIANTS_X as f32)
                / SUBPIXEL_VARIANTS_X as f32,
            round_half_toward_zero(glyph_origin.y.0 * SUBPIXEL_VARIANTS_Y as f32)
                / SUBPIXEL_VARIANTS_Y as f32,
        );
        let subpixel_rendering = window.should_use_subpixel_rendering(font_id, font_size);
        let shade = [color.h, color.s, color.l];
        let dilation = match self.dilation {
            Some((known, dilation)) if known == shade => dilation,
            _ => window.text_system().glyph_dilation_for_color(color),
        };
        self.dilation = Some((shade, dilation));
        let params = RenderGlyphParams {
            font_id,
            glyph_id,
            font_size,
            subpixel_variant: Point::new(
                (quantized_origin.x.fract() * SUBPIXEL_VARIANTS_X as f32) as u8,
                (quantized_origin.y.fract() * SUBPIXEL_VARIANTS_Y as f32) as u8,
            ),
            scale_factor,
            is_emoji: false,
            subpixel_rendering,
            dilation,
        };
        let kept = &mut self.tiles[glyph_id.0 as usize % TILES];
        let tile = match kept {
            Some((known, tile)) if *known == params => *tile,
            _ => {
                let (raster_bounds, tile) = window.glyph_cache.resolve_glyph(
                    params.clone(),
                    &window.text_system,
                    &window.sprite_atlas,
                )?;
                let tile = tile.map(|tile| (raster_bounds, tile));
                *kept = Some((params, tile));
                tile
            }
        };
        let Some((raster_bounds, tile)) = tile else {
            return Ok(());
        };
        let bounds = Bounds {
            origin: quantized_origin.map(|c| ScaledPixels(c.trunc()))
                + raster_bounds.origin.map(Into::into),
            size: tile.bounds.size.map(Into::into),
        };
        if bounds.intersect(&self.content_mask.bounds).is_empty() {
            return Ok(());
        }
        // The scene fills in the order and the layer.
        if subpixel_rendering {
            self.glyphs.subpixel.push(SubpixelSprite {
                order: DrawOrder::default(),
                pad: 0,
                bounds,
                content_mask: self.content_mask,
                color: color.opacity(self.opacity),
                tile,
                transformation: TransformationMatrix::unit(),
            });
        } else {
            self.glyphs.monochrome.push(MonochromeSprite {
                order: DrawOrder::default(),
                animation: SpriteAnimationId::NONE,
                bounds,
                content_mask: self.content_mask,
                color: color.opacity(self.opacity),
                tile,
                transformation: TransformationMatrix::unit(),
            });
        }
        Ok(())
    }
}
