use super::round_half_toward_zero;
use crate::{
    App, Bounds, ContentMask, DrawOrder, FontId, GlyphId, Hsla, MonochromeSprite, Pixels, Point,
    RenderGlyphParams, Result, SUBPIXEL_VARIANTS_X, SUBPIXEL_VARIANTS_Y, ScaledPixels, Size,
    SubpixelSprite, Task, TransformationMatrix, Window,
    scene::{LiveGlyphs, SpriteAnimationId},
};
use std::{
    rc::Rc,
    time::{Duration, Instant},
};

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

/// The longest time between the frames of a window that is drawn steadily, as
/// while text streams in. New glyphs of a layer wait this long for the next one.
/// Less than the time between two steps of a scene, so each is still shown.
const STEADY: Duration = Duration::from_millis(80);

/// How often the window is drawn. The system composites all of a window for
/// each frame, however small the change, so a layer shares one that comes soon.
#[derive(Default)]
pub(super) struct Pace {
    drawn: Option<Instant>,
    steady: bool,
    late: Option<Task<()>>,
}

impl Pace {
    pub(super) fn draws(&mut self, now: Instant) {
        self.steady = self.soon(now);
        self.drawn = Some(now);
    }

    pub(super) fn presented(&mut self) {
        self.late = None;
    }

    /// Whether new glyphs wait for the next frame.
    pub(super) fn holds(&self) -> bool {
        self.late.is_some()
    }

    fn soon(&self, now: Instant) -> bool {
        self.drawn
            .is_some_and(|last| now.duration_since(last) <= STEADY)
    }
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
    /// again, or the next one when it is about to come. Returns false, having changed nothing, when the last frame does
    /// not show the layer or can't be shown again. Notify its view instead.
    pub fn repaint_live_layer(
        &mut self,
        layer: &LiveLayer,
        cx: &App,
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
        if self.pace.late.is_some() {
            return true;
        }
        if self.pace.steady && self.pace.soon(cx.background_executor().now()) {
            self.pace.late = Some(self.spawn(cx, async move |cx| {
                cx.background_executor().timer(STEADY).await;
                let _ = cx.update(|window, _| window.present_soon());
            }));
        } else {
            self.present_soon();
        }
        true
    }

    fn present_soon(&mut self) {
        self.pace.late = None;
        self.needs_present.set(true);
        self.platform_window.schedule_frame();
        // Presenting again does not dirty the window, so the platform's frame
        // source must be woken explicitly.
        self.invalidator.wake_platform();
    }

    fn paint_live_glyphs(
        &mut self,
        layer: &LiveLayer,
        glyphs: LiveGlyphs,
        paint: impl FnOnce(&mut GlyphPainter),
    ) -> LiveGlyphs {
        let mut painter = GlyphPainter {
            scale_factor: self.scale_factor(),
            window: self,
            content_mask: ContentMask {
                bounds: layer.bounds(),
            },
            opacity: layer.0.opacity.clamp(0., 1.),
            looks: [const { (None, None) }; LOOKS],
            dilation: None,
            glyphs,
        };
        paint(&mut painter);
        painter.glyphs
    }
}

const LOOKS: usize = 64;

/// Paints the glyphs of a [`LiveLayer`]. A moving picture consists of a few
/// glyphs shown thousands of times, so what was found out for one is kept.
pub struct GlyphPainter<'a> {
    window: &'a mut Window,
    scale_factor: f32,
    content_mask: ContentMask<ScaledPixels>,
    opacity: f32,
    /// How a glyph looked last, by the low bits of its id.
    /// The raster is `None` for a glyph without ink.
    looks: [(Option<GlyphLook>, Option<Raster>); LOOKS],
    /// The dilation of the last color. It follows how light a color is and
    /// not its alpha, in which most neighboring glyphs differ.
    dilation: Option<([f32; 3], u8)>,
    glyphs: LiveGlyphs,
}

/// What decides how a glyph is rasterized in one layer.
#[derive(Clone, Copy, PartialEq)]
struct GlyphLook {
    font_id: FontId,
    glyph_id: GlyphId,
    font_size: Pixels,
    subpixel_variant: Point<u8>,
    dilation: u8,
}

struct Raster {
    /// From the whole pixel of a glyph's origin to its sprite.
    offset: Point<ScaledPixels>,
    size: Size<ScaledPixels>,
    /// What all sprites that show the glyph share.
    sprite: Sprite,
}

enum Sprite {
    Monochrome(MonochromeSprite),
    Subpixel(SubpixelSprite),
}

impl GlyphPainter<'_> {
    /// Paints a monochrome glyph exactly as [`Window::paint_glyph`] does.
    #[inline]
    pub fn paint_glyph(
        &mut self,
        origin: Point<Pixels>,
        font_id: FontId,
        glyph_id: GlyphId,
        font_size: Pixels,
        color: Hsla,
    ) -> Result<()> {
        let glyph_origin = origin.scale(self.scale_factor);
        let quantized_origin = Point::new(
            round_half_toward_zero(glyph_origin.x.0 * SUBPIXEL_VARIANTS_X as f32)
                / SUBPIXEL_VARIANTS_X as f32,
            round_half_toward_zero(glyph_origin.y.0 * SUBPIXEL_VARIANTS_Y as f32)
                / SUBPIXEL_VARIANTS_Y as f32,
        );
        let dilation = match self.dilation {
            Some((known, dilation)) if known == [color.h, color.s, color.l] => dilation,
            _ => self.find_dilation(color),
        };
        let glyph = GlyphLook {
            font_id,
            glyph_id,
            font_size,
            subpixel_variant: Point::new(
                (quantized_origin.x.fract() * SUBPIXEL_VARIANTS_X as f32) as u8,
                (quantized_origin.y.fract() * SUBPIXEL_VARIANTS_Y as f32) as u8,
            ),
            dilation,
        };
        let slot = glyph_id.0 as usize % LOOKS;
        if self.looks[slot].0 != Some(glyph) {
            self.looks[slot] = (Some(glyph), self.rasterize(glyph)?);
        }
        let Some(raster) = &self.looks[slot].1 else {
            return Ok(());
        };
        let bounds = Bounds {
            origin: quantized_origin.map(|c| ScaledPixels(c.trunc())) + raster.offset,
            size: raster.size,
        };
        let clip = &self.content_mask.bounds;
        if bounds.origin.x.0 >= clip.origin.x.0 + clip.size.width.0
            || bounds.origin.y.0 >= clip.origin.y.0 + clip.size.height.0
            || bounds.origin.x.0 + bounds.size.width.0 <= clip.origin.x.0
            || bounds.origin.y.0 + bounds.size.height.0 <= clip.origin.y.0
        {
            return Ok(());
        }
        let color = Hsla {
            a: color.a * self.opacity,
            ..color
        };
        match &raster.sprite {
            Sprite::Monochrome(sprite) => self.glyphs.monochrome.push(sprite, bounds, color),
            Sprite::Subpixel(sprite) => self.glyphs.subpixel.push(sprite, bounds, color),
        }
        Ok(())
    }

    #[cold]
    #[inline(never)]
    fn find_dilation(&mut self, color: Hsla) -> u8 {
        let dilation = self.window.text_system().glyph_dilation_for_color(color);
        self.dilation = Some(([color.h, color.s, color.l], dilation));
        dilation
    }

    #[cold]
    #[inline(never)]
    fn rasterize(&mut self, glyph: GlyphLook) -> Result<Option<Raster>> {
        let GlyphLook {
            font_id,
            glyph_id,
            font_size,
            subpixel_variant,
            dilation,
        } = glyph;
        let subpixel_rendering = self
            .window
            .should_use_subpixel_rendering(font_id, font_size);
        let (raster_bounds, tile) = self.window.glyph_cache.resolve_glyph(
            RenderGlyphParams {
                font_id,
                glyph_id,
                font_size,
                subpixel_variant,
                scale_factor: self.scale_factor,
                is_emoji: false,
                subpixel_rendering,
                dilation,
            },
            &self.window.text_system,
            &self.window.sprite_atlas,
        )?;
        // Where a sprite is and its color are filled in when it is shown, and
        // its order and its layer by the scene.
        let (bounds, color) = (Bounds::default(), Hsla::default());
        let content_mask = self.content_mask;
        let transformation = TransformationMatrix::unit();
        Ok(tile.map(|tile| Raster {
            offset: raster_bounds.origin.map(Into::into),
            size: tile.bounds.size.map(Into::into),
            sprite: if subpixel_rendering {
                Sprite::Subpixel(SubpixelSprite {
                    order: DrawOrder::default(),
                    pad: 0,
                    bounds,
                    content_mask,
                    color,
                    tile,
                    transformation,
                })
            } else {
                Sprite::Monochrome(MonochromeSprite {
                    order: DrawOrder::default(),
                    animation: SpriteAnimationId::NONE,
                    bounds,
                    content_mask,
                    color,
                    tile,
                    transformation,
                })
            },
        }))
    }
}
