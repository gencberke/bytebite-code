use super::{PrimitiveKind, Quad, Scene};
use crate::{Bounds, Corners, DevicePixels, Edges, Rgba, ScaledPixels, Size, TransformationMatrix};
use smallvec::SmallVec;

/// The color most of a frame ends up in, which a renderer can clear its target
/// to. A tile that a frame leaves cleared costs a tiled GPU almost nothing,
/// while every quad over the whole window is shaded pixel by pixel.
#[derive(Clone, Debug, PartialEq)]
pub struct Backdrop {
    /// Red, green, blue and alpha, as an 8-bit target holds them.
    pub color: [u8; 4],
    /// The quads that would only paint this color over itself, in ascending
    /// order. A frame that is cleared to the color looks the same without them.
    pub quads: SmallVec<[usize; 4]>,
}

/// Smaller quads are not worth looking for what lies beneath them.
const MIN_PART_OF_TARGET: f32 = 1. / 32.;

impl Scene {
    /// Finds the backdrop of a finished scene, or `None` when the scene does
    /// not begin with a plain quad over the whole target. A translucent quad
    /// counts only on a `transparent` target, which it blends with nothing.
    pub fn backdrop(&self, target: Size<DevicePixels>, transparent: bool) -> Option<Backdrop> {
        let first = self.quads.first()?;
        let color = plain_color(first)?;
        let opaque = color[3] == u8::MAX;
        if !opaque && !transparent {
            return None;
        }
        let shown = first.bounds.intersect(&first.content_mask.bounds);
        let target = target.map(|side| i32::from(side) as f32);
        if shown.origin.x.0 > 0.
            || shown.origin.y.0 > 0.
            || shown.right().0 < target.width
            || shown.bottom().0 < target.height
            || self.is_drawn_beneath(0, &[])
        {
            return None;
        }
        let mut quads = SmallVec::from_slice(&[0]);
        let enough = target.width * target.height * MIN_PART_OF_TARGET;
        for (index, quad) in self.quads.iter().enumerate().skip(1) {
            let shown = quad.bounds.intersect(&quad.content_mask.bounds).size;
            if opaque
                && shown.width.0 * shown.height.0 >= enough
                && plain_color(quad) == Some(color)
                && !self.is_drawn_beneath(index, &quads)
            {
                quads.push(index);
            }
        }
        Some(Backdrop { color, quads })
    }

    /// Whether anything but the quads at `except` is drawn before a quad and
    /// touches it.
    fn is_drawn_beneath(&self, index: usize, except: &[usize]) -> bool {
        let quad = &self.quads[index];
        let shown = quad.bounds.intersect(&quad.content_mask.bounds);
        let touches = |bounds: &Bounds<ScaledPixels>, mask: &Bounds<ScaledPixels>| {
            !bounds.intersect(mask).intersect(&shown).is_empty()
        };
        let unit = TransformationMatrix::unit();
        // The lists are sorted by order, and a frame draws the kinds of one
        // order one after the other.
        macro_rules! beneath {
            ($list:expr, $kind:ident, |$item:ident| $touches:expr) => {
                $list
                    .iter()
                    .take_while(|$item| {
                        ($item.order, PrimitiveKind::$kind) < (quad.order, PrimitiveKind::Quad)
                    })
                    .any(|$item| $touches)
            };
        }
        self.quads[..index].iter().enumerate().any(|(at, before)| {
            !except.contains(&at) && touches(&before.bounds, &before.content_mask.bounds)
        }) || beneath!(self.shadows, Shadow, |s| touches(
            &s.bounds,
            &s.content_mask.bounds
        )) || beneath!(self.paths, Path, |p| touches(
            &p.bounds,
            &p.paint.content_mask.bounds
        )) || beneath!(self.underlines, Underline, |u| touches(
            &u.bounds,
            &u.content_mask.bounds
        )) || beneath!(self.monochrome_sprites, MonochromeSprite, |s| {
            s.transformation != unit || touches(&s.bounds, &s.content_mask.bounds)
        }) || beneath!(self.subpixel_sprites, SubpixelSprite, |s| {
            s.transformation != unit || touches(&s.bounds, &s.content_mask.bounds)
        }) || beneath!(self.polychrome_sprites, PolychromeSprite, |s| touches(
            &s.bounds,
            &s.content_mask.bounds
        )) || beneath!(self.surfaces, Surface, |s| touches(
            &s.bounds,
            &s.content_mask.bounds
        )) || beneath!(self.native_views, NativeView, |v| touches(
            &v.bounds,
            &v.content_mask.bounds
        ))
    }
}

/// The color of a quad that is a plain rectangle.
pub(super) fn plain(quad: &Quad) -> Option<Rgba> {
    let Corners {
        top_left,
        top_right,
        bottom_right,
        bottom_left,
    } = quad.corner_radii;
    let Edges {
        top,
        right,
        bottom,
        left,
    } = quad.border_widths;
    let shape = [
        top_left,
        top_right,
        bottom_right,
        bottom_left,
        top,
        right,
        bottom,
        left,
    ];
    if shape.iter().any(|length| length.0 != 0.) {
        return None;
    }
    Some(quad.background.as_solid()?.into())
}

/// What such a quad leaves in a cleared target, or `None` when a channel lies so
/// close between two of the target's values that a shader's arithmetic could
/// round it to the other one.
fn plain_color(quad: &Quad) -> Option<[u8; 4]> {
    let Rgba { r, g, b, a } = plain(quad)?;
    let mut stored = [0; 4];
    for (stored, channel) in stored.iter_mut().zip([r * a, g * a, b * a, a]) {
        let level = channel * 255.;
        if (level.fract() - 0.5).abs() < 0.01 {
            return None;
        }
        *stored = level.round() as u8;
    }
    // Only an alpha of one covers what is beneath the quad completely.
    (a >= 1. || stored[3] < u8::MAX).then_some(stored)
}
