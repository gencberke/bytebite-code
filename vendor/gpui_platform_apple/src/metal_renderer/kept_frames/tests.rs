use super::*;
use gpui::{
    AtlasKey, AtlasTile, Corners, Edges, HitboxId, Hsla, ImageId, LiveLayer, MonochromeSprite,
    NativeViewId, PaintNativeView, PathBuilder, Pixels, PlatformAtlas as _, Point,
    PolychromeSprite, Primitive, Radians, RenderImageParams, RenderSvgParams, Shadow,
    TransformationMatrix, Underline, hsla, linear_color_stop, linear_gradient, pattern_slash, px,
};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
};

fn area(x: f32, y: f32, width: f32, height: f32) -> Bounds<ScaledPixels> {
    Bounds {
        origin: Point::new(ScaledPixels(x), ScaledPixels(y)),
        size: size(ScaledPixels(width), ScaledPixels(height)),
    }
}

fn target(width: i32, height: i32) -> Size<DevicePixels> {
    size(DevicePixels(width), DevicePixels(height))
}

/// A renderer with a layer of no window.
fn renderer(opaque: bool) -> MetalRenderer {
    MetalRenderer::new(Default::default(), !opaque, false).unwrap()
}

/// What a kept surface shows, once its frame is drawn.
fn shown(renderer: &MetalRenderer, index: usize) -> RgbaImage {
    let source = &renderer.kept.as_ref().unwrap().surfaces[index].texture;
    let descriptor = MTLTextureDescriptor::new();
    unsafe {
        descriptor.setWidth(source.width());
        descriptor.setHeight(source.height());
    }
    descriptor.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
    descriptor.setStorageMode(MTLStorageMode::Shared);
    let copy = renderer
        .device
        .newTextureWithDescriptor(&descriptor)
        .unwrap();
    let command_buffer = renderer.command_queue.commandBuffer().unwrap();
    let blit = command_buffer.blitCommandEncoder().unwrap();
    unsafe { blit.copyFromTexture_toTexture(source, &copy) };
    blit.endEncoding();
    command_buffer.commit();
    command_buffer.waitUntilCompleted();
    read_texture_to_image(&copy).unwrap()
}

/// Commits what was changed, as a run loop does.
fn flush() {
    let () = unsafe { msg_send![class!(CATransaction), flush] };
}

/// Held by what changes layers. An app does so on its main thread only. When
/// another test did meanwhile, an image composited here had holes at times,
/// though the surface was right and the next image too.
static COMPOSITOR: Mutex<()> = Mutex::new(());

struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    fn below(&mut self, count: usize) -> usize {
        (self.next() >> 33) as usize % count
    }
    fn one_in(&mut self, count: usize) -> bool {
        self.below(count) == 0
    }
    fn between(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * (self.below(1 << 20) as f32 / (1 << 20) as f32)
    }
    fn color(&mut self) -> Hsla {
        let alpha = if self.one_in(2) {
            1.
        } else {
            self.between(0., 1.)
        };
        hsla(
            self.between(0., 1.),
            self.between(0., 1.),
            self.between(0., 1.),
            alpha,
        )
    }
    /// Mostly small, sometimes over much of the target or beyond its edges.
    fn bounds(&mut self, width: f32, height: f32) -> Bounds<ScaledPixels> {
        let most = if self.one_in(5) { 1.2 } else { 0.2 };
        let mut bounds = area(
            self.between(-40., width),
            self.between(-40., height),
            self.between(0.5, width * most),
            self.between(0.5, height * most),
        );
        if self.one_in(2) {
            bounds = bounds.map(|side| ScaledPixels(side.0.round()));
        }
        bounds
    }
}

fn tile(renderer: &MetalRenderer, index: usize, filling: u64, colored: bool) -> AtlasTile {
    let dims = target(20 + index as i32 % 3 * 9, 30);
    let key = if colored {
        AtlasKey::Image(RenderImageParams {
            image_id: ImageId(index),
            frame_index: 0,
        })
    } else {
        AtlasKey::Svg(RenderSvgParams {
            path: format!("{index}").into(),
            size: dims,
        })
    };
    let bytes = dims.width.0 as usize * dims.height.0 as usize * if colored { 4 } else { 1 };
    let mut dice = Dice(filling * 977 + index as u64 + 1);
    renderer
        .sprite_atlas
        .get_or_insert_with(key, &mut || {
            let bytes = (0..bytes).map(|_| dice.next() as u8).collect::<Vec<_>>();
            Ok(Some((dims, Cow::Owned(bytes))))
        })
        .unwrap()
        .unwrap()
}

/// Starts another texture, into which the next glyphs go.
fn fill_texture(renderer: &MetalRenderer) {
    let fill = |index: usize| {
        let dims = target(200, 200);
        let key = AtlasKey::Svg(RenderSvgParams {
            path: format!("filling {index}").into(),
            size: dims,
        });
        let tile = renderer.sprite_atlas.get_or_insert_with(key, &mut || {
            Ok(Some((dims, Cow::Owned(vec![0; 200 * 200]))))
        });
        tile.unwrap().unwrap().texture_id
    };
    let first = fill(0);
    assert!((1..40).any(|index| fill(index) != first));
}

fn buffer() -> CFRetained<CVPixelBuffer> {
    let attributes = CFDictionary::from_slices(
        &[unsafe { kCVPixelBufferIOSurfacePropertiesKey }],
        &[&*CFDictionary::<CFString, CFNumber>::empty()],
    );
    let mut buffer = ptr::null_mut();
    unsafe {
        CVPixelBufferCreate(
            ptr::null(),
            16,
            16,
            kCVPixelFormatType_420YpCbCr8BiPlanarFullRange,
            ptr::from_ref(&*attributes).cast(),
            &mut buffer,
        );
        CFRetained::from_raw(NonNull::new(buffer).unwrap())
    }
}

/// Paints into a video frame, which stays the same object.
fn repaint(buffer: &CVPixelBuffer, level: u8) {
    use objc2_core_video::{
        CVPixelBufferGetBaseAddressOfPlane, CVPixelBufferGetBytesPerRowOfPlane,
        CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
    };
    unsafe {
        CVPixelBufferLockBaseAddress(buffer, CVPixelBufferLockFlags::empty());
        for plane in 0..2 {
            let bytes = CVPixelBufferGetBaseAddressOfPlane(buffer, plane).cast::<u8>();
            let length = CVPixelBufferGetBytesPerRowOfPlane(buffer, plane)
                * CVPixelBufferGetHeightOfPlane(buffer, plane);
            slice::from_raw_parts_mut(bytes, length).fill(level);
        }
        CVPixelBufferUnlockBaseAddress(buffer, CVPixelBufferLockFlags::empty());
    }
}

/// A mark as the sprites of a live layer have, which is none of the scene's.
fn live_mark() -> gpui::SpriteAnimationId {
    // SAFETY: It is an integer.
    unsafe { mem::transmute(1u32 << 31 | 99) }
}

/// Something random of any kind a scene can hold on this platform.
fn primitive(
    dice: &mut Dice,
    tiles: &[[AtlasTile; 2]],
    video: &CFRetained<CVPixelBuffer>,
    width: f32,
    height: f32,
    scale: f32,
) -> Primitive {
    let bounds = dice.bounds(width, height);
    let content_mask = ContentMask {
        bounds: if dice.one_in(3) {
            dice.bounds(width, height)
        } else {
            area(0., 0., width, height)
        },
    };
    let corner_radii = match dice.below(3) {
        0 => Corners::default(),
        1 => Corners::all(ScaledPixels(dice.between(0., 20.))),
        _ => Corners {
            top_left: ScaledPixels(dice.between(0., 30.)),
            bottom_right: ScaledPixels(dice.between(0., 9.)),
            ..Default::default()
        },
    };
    let background = match dice.below(6) {
        0 => linear_gradient(
            dice.between(0., 360.),
            linear_color_stop(dice.color(), 0.),
            linear_color_stop(dice.color(), 1.),
        ),
        1 => pattern_slash(dice.color(), 3., 5.),
        _ => dice.color().into(),
    };
    match dice.below(16) {
        0..4 => Primitive::Quad(Quad {
            border_style: if dice.one_in(3) {
                gpui::BorderStyle::Dashed
            } else {
                gpui::BorderStyle::Solid
            },
            bounds,
            content_mask,
            background,
            border_color: dice.color(),
            corner_radii,
            border_widths: if dice.one_in(2) {
                Edges::default()
            } else {
                Edges::all(ScaledPixels(dice.between(0., 6.)))
            },
            ..Default::default()
        }),
        4..6 => {
            let blur = if dice.one_in(3) {
                0.
            } else {
                dice.between(0., 30.)
            };
            let inset = dice.one_in(3);
            Primitive::Shadow(Shadow {
                order: 0,
                blur_radius: ScaledPixels(blur),
                bounds: if inset {
                    bounds
                } else {
                    bounds.dilate(ScaledPixels(3. * blur))
                },
                corner_radii,
                content_mask,
                color: dice.color(),
                shape_bounds: if inset {
                    bounds.dilate(ScaledPixels(-4.))
                } else {
                    bounds
                },
                shape_corner_radii: corner_radii,
                inset: inset.into(),
                pad: 0,
            })
        }
        6 => Primitive::Underline(Underline {
            order: 0,
            pad: 0,
            bounds: Bounds {
                origin: bounds.origin,
                size: size(bounds.size.width, ScaledPixels(9.)),
            },
            content_mask,
            color: dice.color(),
            thickness: ScaledPixels(dice.between(1., 4.)),
            wavy: dice.one_in(2).into(),
        }),
        7..12 => {
            let tile = tiles[dice.below(tiles.len())][0];
            let bounds = Bounds {
                origin: bounds.origin,
                size: tile
                    .bounds
                    .size
                    .map(|side| ScaledPixels(i32::from(side) as f32)),
            };
            let center = bounds.center();
            let transformation = if dice.one_in(3) {
                let back = Point::new(ScaledPixels(-center.x.0), ScaledPixels(-center.y.0));
                TransformationMatrix::unit()
                    .translate(center)
                    .rotate(Radians(dice.between(0., 6.)))
                    .scale(size(dice.between(0.3, 3.), 1.))
                    .translate(back)
            } else {
                TransformationMatrix::unit()
            };
            Primitive::MonochromeSprite(MonochromeSprite {
                order: 0,
                animation: if dice.one_in(3) {
                    live_mark()
                } else {
                    Default::default()
                },
                tile,
                bounds,
                content_mask,
                color: dice.color(),
                transformation,
            })
        }
        12 => Primitive::PolychromeSprite(PolychromeSprite {
            order: 0,
            pad: 0,
            tile: tiles[dice.below(tiles.len())][1],
            grayscale: dice.one_in(3).into(),
            opacity: dice.between(0.2, 1.),
            bounds,
            content_mask,
            corner_radii,
        }),
        13 => {
            let mut path = if dice.one_in(2) {
                PathBuilder::fill()
            } else {
                PathBuilder::stroke(px(3.))
            };
            let mut at = || {
                Point::new(
                    px(dice.between(0., width) / scale),
                    px(dice.between(0., height) / scale),
                )
            };
            path.move_to(at());
            path.line_to(at());
            path.curve_to(at(), at());
            path.close();
            let mask = content_mask.bounds.map(|side| Pixels::from(side.0 / scale));
            Primitive::Path(PaintedPath::new(
                path.build().unwrap(),
                scale,
                ContentMask { bounds: mask },
                background,
            ))
        }
        14 => Primitive::Surface(PaintSurface {
            order: 0,
            bounds,
            content_mask,
            image_buffer: video.clone(),
        }),
        _ => Primitive::NativeView(PaintNativeView {
            order: 0,
            id: NativeViewId::for_test(dice.next()),
            hitbox_id: HitboxId::placeholder(),
            bounds,
            content_mask,
            background: Hsla::default(),
        }),
    }
}

const IN_ONE_TEXTURE: usize = 8;

/// A moving picture of one glyph in each cell, which reach into the next ones.
struct Picture {
    bounds: Bounds<ScaledPixels>,
    at: usize,
    /// How many of the glyphs it shows. Few of them are all in one texture.
    glyphs: usize,
    cells: BTreeMap<u32, MonochromeSprite>,
    layer: Option<LiveLayer>,
}

impl Picture {
    fn new(dice: &mut Dice, width: f32, height: f32, count: usize) -> Self {
        let side = |dice: &mut Dice, most: f32| {
            let start = dice.between(-20., most * 0.6);
            (start.round(), dice.between(20., most).round())
        };
        let ((left, wide), (top, high)) = (side(dice, width), side(dice, height));
        let window = area(0., 0., width, height);
        Self {
            bounds: area(left, top, wide, high).intersect(&window),
            at: dice.below(count + 1),
            glyphs: if dice.one_in(4) { 12 } else { IN_ONE_TEXTURE },
            cells: BTreeMap::new(),
            layer: None,
        }
    }

    /// Changes some of its cells, and returns these.
    fn step(
        &mut self,
        dice: &mut Dice,
        tiles: &[[AtlasTile; 2]],
    ) -> Vec<(u32, Option<MonochromeSprite>)> {
        let changed: BTreeSet<_> = (0..dice.below(60))
            .map(|_| dice.below(400) as u32)
            .collect();
        let changes = changed.into_iter().map(|cell| {
            let place = Point::new((cell % 20) as f32 * 19., (cell / 20) as f32 * 17.);
            let tile = tiles[dice.below(self.glyphs)][0];
            let sprite = (!dice.one_in(3)).then(|| MonochromeSprite {
                order: 0,
                animation: Default::default(),
                tile,
                bounds: Bounds {
                    origin: self.bounds.origin + place.map(ScaledPixels),
                    size: tile.bounds.size.map(Into::into),
                },
                content_mask: ContentMask {
                    bounds: self.bounds,
                },
                color: dice.color(),
                transformation: TransformationMatrix::unit(),
            });
            (
                cell,
                sprite.filter(|sprite| !sprite.bounds.intersect(&self.bounds).is_empty()),
            )
        });
        let changes: Vec<_> = changes.collect();
        for (cell, sprite) in &changes {
            match sprite {
                Some(sprite) => self.cells.insert(*cell, *sprite),
                None => self.cells.remove(cell),
            };
        }
        changes
    }
}

/// Every kept frame has the pixels of the same frame drawn whole, however the
/// scene, the size, the scale and the atlas change from one to the next.
/// The glyphs of a layer are changed where they lie in the list of the scene, so
/// this has to be right whatever they were before.
#[test]
fn cells_back_in_one_texture_leave_other_glyphs_alone() {
    let renderer = renderer(true);
    let one = tile(&renderer, 0, 0, false);
    fill_texture(&renderer);
    let other = tile(&renderer, 1, 0, false);
    assert_ne!(one.texture_id, other.texture_id);
    let glyph = |x: f32, tile: AtlasTile| MonochromeSprite {
        order: 0,
        animation: Default::default(),
        bounds: area(x, 0., 4., 8.),
        content_mask: ContentMask { bounds: area(0., 0., 400., 20.) },
        color: hsla(0., 0., 1., 1.),
        tile,
        transformation: TransformationMatrix::unit(),
    };
    let cell = |index: u32, tile: AtlasTile| (index, glyph(index as f32 * 5., tile));

    // A rare glyph of the picture is in another texture than the rest. A text
    // beside the picture has the same order and glyphs in both.
    let mut scene = Scene::default();
    let picture = (0..6).map(|index| cell(index, if index == 5 { other } else { one }));
    let layer = scene.paint_cells(area(0., 0., 200., 20.), picture);
    for (x, tile) in [(300., one), (310., one), (320., other)] {
        scene.insert_primitive(glyph(x, tile));
    }
    scene.finish();
    let orders = scene.monochrome_sprites.iter().map(|sprite| sprite.order);
    assert_eq!(orders.collect::<BTreeSet<_>>().len(), 1);

    let places = |scene: &Scene| {
        let bounds = scene.monochrome_sprites.iter().map(|sprite| sprite.bounds);
        let mut places = bounds.map(|at| at.origin.x.0 as i32).collect::<Vec<_>>();
        places.sort();
        places
    };
    // Many more glyphs and none of them rare, then all in other places.
    scene.repaint_cells(&layer, (0..14).map(|index| cell(index, one)));
    let mut expected = (0..14).map(|index| index * 5).collect::<Vec<_>>();
    expected.extend([300, 310, 320]);
    assert_eq!(places(&scene), expected);
    let moved = (0..14).map(|index| (index, Some(glyph(index as f32 * 5. + 1., one))));
    assert!(scene.change_cells(&layer, &mut Scene::default(), moved));
    let mut expected = (0..14).map(|index| index * 5 + 1).collect::<Vec<_>>();
    expected.extend([300, 310, 320]);
    assert_eq!(places(&scene), expected);
}

#[test]
fn kept_frames_match_whole_ones() {
    let steps = std::env::var("KEPT_STEPS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(250);
    let (mut frames, mut parts, mut same, mut copies, mut most) = (0, 0, 0, 0, 0);
    for seed in
        std::env::var("KEPT_SEED").map_or(1..=8u64, |s| s.parse().unwrap()..=s.parse().unwrap())
    {
        let opaque = seed % 2 == 0;
        let mut dice = Dice(seed * 0x9e37_79b9);
        let mut renderer = renderer(opaque);
        let parent = renderer.layer.clone().unwrap();
        renderer.kept.as_mut().unwrap().shown = Some(Shown::new(&parent));
        let video = buffer();
        repaint(&video, 90);
        let mut filling = 0;
        let mut tiles: Vec<_> = (0..12)
            .map(|index| {
                if index == IN_ONE_TEXTURE {
                    fill_texture(&renderer);
                }
                [
                    tile(&renderer, index, 0, false),
                    tile(&renderer, index, 0, true),
                ]
            })
            .collect();
        let (mut width, mut height, mut scale) = (600, 420, 2.);
        let mut painted: Vec<Primitive> = Vec::new();
        let backdrop = hsla(0.6, 0.2, 0.2, if opaque { 1. } else { 0.8 });
        let mut pictures: Vec<Picture> = Vec::new();
        assert_ne!(tiles[0][0].texture_id, tiles[11][0].texture_id);
        assert_eq!(
            tiles[0][0].texture_id,
            tiles[IN_ONE_TEXTURE - 1][0].texture_id
        );
        let (mut last, mut spare) = (Scene::default(), Scene::default());
        let mut has_backdrop = true;
        for step in 0..steps {
            let (right, bottom, factor) = (width as f32, height as f32, scale);
            let add = |dice: &mut Dice, painted: &mut Vec<Primitive>, tiles: &[[AtlasTile; 2]]| {
                let new = primitive(dice, tiles, &video, right, bottom, factor);
                let at = dice.below(painted.len() + 1);
                painted.insert(if dice.one_in(2) { at } else { painted.len() }, new);
            };
            if step == 0 {
                (0..40).for_each(|_| add(&mut dice, &mut painted, &tiles));
            }
            if dice.one_in(40) || pictures.is_empty() && dice.one_in(8) {
                let count = painted.len();
                pictures = (0..dice.below(3))
                    .map(|_| Picture::new(&mut dice, right, bottom, count))
                    .collect();
            }
            // Often only the pictures move, at times more than once in a frame.
            let only_moves = step > 0 && !pictures.is_empty() && dice.one_in(3);
            for _ in 0..if only_moves { 0 } else { 1 + dice.below(2) } {
                match dice.below(26) {
                    0..8 => add(&mut dice, &mut painted, &tiles),
                    8..16 if !painted.is_empty() => {
                        painted.remove(dice.below(painted.len()));
                    }
                    16..19 if painted.len() > 1 => {
                        let (a, b) = (dice.below(painted.len()), dice.below(painted.len()));
                        painted.swap(a, b);
                    }
                    19 => repaint(&video, dice.next() as u8),
                    20 if dice.one_in(3) => {
                        // Another picture takes the place of an evicted one.
                        filling += 1;
                        let index = dice.below(tiles.len());
                        let old = tiles[index];
                        pictures.clear();
                        renderer.sprite_atlas.remove_where(&mut |key| match key {
                            AtlasKey::Svg(svg) => svg.path.as_ref() == index.to_string(),
                            AtlasKey::Image(image) => image.image_id == ImageId(index),
                            AtlasKey::Glyph(_) => false,
                        });
                        tiles[index] = [
                            tile(&renderer, index, filling, false),
                            tile(&renderer, index, filling, true),
                        ];
                        // Replayed sprites refer to where it was.
                        if dice.one_in(2) {
                            for primitive in &mut painted {
                                match primitive {
                                    Primitive::MonochromeSprite(s) if s.tile == old[0] => {
                                        s.tile = tiles[index][0]
                                    }
                                    Primitive::PolychromeSprite(s) if s.tile == old[1] => {
                                        s.tile = tiles[index][1]
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                    21 if dice.one_in(4) => {
                        (width, height) = (300 + dice.below(400), 200 + dice.below(300));
                        if dice.one_in(2) {
                            pictures.clear();
                        }
                    }
                    22 if dice.one_in(4) => {
                        scale = if scale == 2. { 1. } else { 2. };
                        painted.clear();
                        (0..30).for_each(|_| {
                            painted.push(primitive(
                                &mut dice,
                                &tiles,
                                &video,
                                width as f32,
                                height as f32,
                                scale,
                            ));
                        });
                    }
                    23 => {
                        // A scroll of some.
                        let by = ScaledPixels(dice.between(-30., 30.).round());
                        let from = dice.below(painted.len().max(1));
                        for primitive in painted.iter_mut().skip(from).take(12) {
                            match primitive {
                                Primitive::Quad(quad) => quad.bounds.origin.y += by,
                                Primitive::MonochromeSprite(sprite) => sprite.bounds.origin.y += by,
                                Primitive::Shadow(shadow) => {
                                    shadow.bounds.origin.y += by;
                                    shadow.shape_bounds.origin.y += by;
                                }
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                }
            }
            let _alone = COMPOSITOR.lock();
            let mut moves = Vec::new();
            for picture in &mut pictures {
                let mut is_new = picture.layer.is_none();
                for _ in 0..[1, 1, 1, 2, 0][dice.below(5)] {
                    let changes = picture.step(&mut dice, &tiles);
                    if let Some(layer) = picture.layer.as_ref().filter(|_| !is_new) {
                        is_new = !last.change_cells(layer, &mut spare, changes);
                    }
                }
                moves.push(is_new || dice.one_in(10));
            }
            if !only_moves {
                has_backdrop = !dice.one_in(20);
            }
            // As the app shows it, or with everything painted afresh.
            let mut paint = |afresh: bool| {
                let mut scene = Scene::default();
                if has_backdrop {
                    scene.insert_primitive(Quad {
                        bounds: area(0., 0., width as f32, height as f32),
                        content_mask: ContentMask {
                            bounds: area(0., 0., width as f32, height as f32),
                        },
                        background: backdrop.into(),
                        ..Default::default()
                    });
                }
                for index in 0..=painted.len() {
                    for (picture, paints) in pictures.iter_mut().zip(&moves) {
                        if picture.at.min(painted.len() / 16 * 16) / 16 * 16 != index {
                            continue;
                        }
                        let cells = picture.cells.iter().map(|(cell, sprite)| (*cell, *sprite));
                        match &picture.layer {
                            Some(layer) if !afresh && !paints => scene.replay_cells(layer, &last),
                            _ if afresh => drop(scene.paint_cells(picture.bounds, cells)),
                            _ => picture.layer = Some(scene.paint_cells(picture.bounds, cells)),
                        }
                    }
                    let Some(primitive) = painted.get(index) else {
                        break;
                    };
                    // Some are painted as one layer, which draws them by kind.
                    if index % 16 == 4 {
                        scene.push_layer();
                    }
                    scene.insert_primitive(primitive.clone());
                    if index % 16 == 9
                        || (index % 16 > 3 && index % 16 < 9 && index + 1 == painted.len())
                    {
                        scene.pop_layer();
                    }
                }
                scene.finish();
                scene
            };
            let afresh = paint(true);
            if !only_moves || moves.contains(&true) {
                last = paint(false);
            }
            let scene = &last;

            // Long enough for the frame before the last to come back first.
            if dice.one_in(6) {
                std::thread::sleep(Duration::from_millis(35));
            }
            let size = target(width as i32, height as i32);
            // Most runs look at every frame.
            if seed % 4 != 0 {
                renderer.kept.as_mut().unwrap().pace = Pace::default();
            }
            let drawn = objc2::rc::autoreleasepool(|_| {
                let drawn = renderer.render_kept(scene, size, 1.).unwrap();
                drawn.map(|(index, command_buffer)| {
                    command_buffer.commit();
                    command_buffer.waitUntilCompleted();
                    assert_eq!(command_buffer.status(), MTLCommandBufferStatus::Completed);
                    index
                })
            });
            let whole = renderer.render_scene_to_image(&afresh, size).unwrap();
            let kept = renderer.kept.as_mut().unwrap();
            frames += 1;
            match drawn {
                Some(index) => {
                    let covered = |areas: &[PartArea]| -> u32 {
                        let sides = areas.iter().map(|area| area.sides);
                        sides.map(|[l, t, r, b]| (r - l) * (b - t)).sum()
                    };
                    let drawn = covered(&kept.changed.areas);
                    parts += usize::from(drawn > 0 && drawn < (width * height) as u32 / 2);
                    copies += usize::from(!kept.copied.is_empty());
                    most = most.max(kept.surfaces.len());
                    let frame = Frame {
                        number: kept.surfaces[index].number,
                        surface: kept.surfaces[index].surface.clone(),
                        scale: 1.,
                        opaque,
                    };
                    let mut shown = kept.shown.as_ref().unwrap().lock();
                    if seed % 4 != 0 {
                        // No time for the window server, as there is none.
                        shown.refresh = Duration::ZERO;
                    }
                    shown.show(frame);
                    drop(shown);
                    flush();
                }
                None => same += 1,
            }
            let newest = kept.newest.unwrap();
            let image = shown(&renderer, newest);
            if image != whole {
                let wrong: Vec<_> = image
                    .enumerate_pixels()
                    .filter(|(x, y, pixel)| *pixel != whole.get_pixel(*x, *y))
                    .collect();
                panic!(
                    "seed {seed}, step {step}: {} pixels differ, first {:?} instead of {:?}",
                    wrong.len(),
                    wrong[0],
                    whole.get_pixel(wrong[0].0, wrong[0].1)
                );
            }
        }
    }
    println!("{frames} frames, {parts} in small parts, {copies} with copies, {same} unchanged");
    assert!(parts > frames / 5 && copies > frames / 20 && same > 0 && most == MAX_SURFACES);
}

mod composited;
mod cost;
