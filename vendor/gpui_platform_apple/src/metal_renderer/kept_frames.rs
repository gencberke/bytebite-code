//! Frames a window keeps, so that the next one draws only what changed.
//!
//! A `CAMetalLayer` does not promise what an old drawable contains, and copying
//! a whole kept frame into a new one costs more than it saves. So the window
//! shows `IOSurface`s of its own in a layer above the empty Metal layer. Each
//! remembers which frame it shows, and [`SceneChanges`] knows in which frame
//! every tile changed last. A new frame goes to a surface that is not on the
//! screen. Tiles that the newest surface already shows are copied from there
//! and the rest is drawn.
use super::*;
use gpui::{CHANGE_TILE, SceneChanges};
use objc2::{
    class,
    encode::{Encoding, RefEncode},
    msg_send,
    runtime::AnyObject,
};
use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_core_graphics::CGMainDisplayID;
use objc2_core_video::{CVPixelBuffer, kCVPixelBufferIOSurfacePropertiesKey};
use std::{
    ffi::c_void,
    ptr::NonNull,
    time::{Duration, Instant},
};

/// Losslessly compressed BGRA, as the drawables of a Metal layer are.
const COMPRESSED_BGRA: u32 = u32::from_be_bytes(*b"&BGA");
/// More rectangles than this are joined, as each is drawn on its own.
const MAX_RECTS: usize = 4;
const MAX_SURFACES: usize = 3;
/// How long to wait for the screen to let go of a surface.
const LONGEST_WAIT: Duration = Duration::from_millis(50);
/// When waiting that long was in vain twice within this time, the window goes
/// back to drawables.
const WAITS_APART: Duration = Duration::from_secs(10);

mod pace;
mod shown;

use pace::Pace;
use shown::{Frame, Shown, show_when_scheduled};

#[repr(C)]
struct IoSurface([u8; 0]);

// SAFETY: This is how Objective-C encodes an `IOSurfaceRef`.
unsafe impl RefEncode for IoSurface {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("__IOSurface", &[]));
}

#[link(name = "IOSurface", kind = "framework")]
unsafe extern "C" {
    fn CVPixelBufferCreate(
        allocator: *const c_void,
        width: usize,
        height: usize,
        format: u32,
        attributes: *const c_void,
        buffer: *mut *mut CVPixelBuffer,
    ) -> i32;
    fn CVPixelBufferGetIOSurface(buffer: *const CVPixelBuffer) -> *mut IoSurface;
    fn IOSurfaceIsInUse(surface: *const IoSurface) -> u8;
}

struct Kept {
    /// An `IOSurface`.
    surface: Retained<AnyObject>,
    texture: Retained<ProtocolObject<dyn MTLTexture>>,
    /// The frame it was given last.
    number: u64,
    /// Whether it shows that frame, as far as known.
    is_drawn: bool,
}

/// A frame to draw into kept pixels.
#[derive(Clone, Copy)]
pub(super) struct Part<'a> {
    /// Left, top, right and bottom, in tiles.
    draw: &'a [[usize; 4]],
    copy: &'a [[usize; 4]],
    newest: Option<&'a ProtocolObject<dyn MTLTexture>>,
    pipelines: &'a Pipelines,
}

struct Pipelines {
    copy: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    clear: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
}

pub(super) struct KeptFrames {
    pipelines: Pipelines,
    shown: Option<Arc<Mutex<Shown>>>,
    surfaces: Vec<Kept>,
    newest: Option<usize>,
    /// What the newest shows: the version of its scene, and the seed.
    drawn: Option<(u64, u64)>,
    /// When no surface came back in time.
    waited_in_vain: Option<Instant>,
    /// Which colors the surfaces have.
    spaces: u64,
    changes: SceneChanges,
    pace: Pace,
    marks: Vec<bool>,
    draw: Vec<[usize; 4]>,
    copy: Vec<[usize; 4]>,
    last_work: Option<Retained<ProtocolObject<dyn MTLCommandBuffer>>>,
    /// How long the last frame held the main thread.
    waited: Duration,
    #[cfg(test)]
    refuses_surfaces: bool,
    #[cfg(test)]
    is_all_in_use: bool,
}

impl KeptFrames {
    pub(super) fn new(
        device: &ProtocolObject<dyn MTLDevice>,
        library: &ProtocolObject<dyn MTLLibrary>,
    ) -> Result<Self> {
        let pipeline = |label, fragment| {
            build_pipeline_state(
                device,
                library,
                label,
                "kept_rect_vertex",
                fragment,
                MTLPixelFormat::BGRA8Unorm,
                MTLPixelFormat::Invalid,
                false,
            )
        };
        Ok(Self {
            pipelines: Pipelines {
                copy: pipeline("kept_rect_copy", "kept_rect_copy_fragment")?,
                clear: pipeline("kept_rect_clear", "kept_rect_clear_fragment")?,
            },
            shown: None,
            surfaces: Vec::new(),
            newest: None,
            drawn: None,
            waited_in_vain: None,
            spaces: 0,
            changes: SceneChanges::default(),
            pace: Pace::default(),
            marks: Vec::new(),
            draw: Vec::new(),
            copy: Vec::new(),
            last_work: None,
            waited: Duration::ZERO,
            #[cfg(test)]
            refuses_surfaces: false,
            #[cfg(test)]
            is_all_in_use: false,
        })
    }

    /// How long the last frame held the main thread.
    #[cfg(feature = "test-support")]
    pub(super) fn waited(&self) -> Duration {
        self.waited
    }

    /// Waits until the work of the last frame is scheduled.
    fn wait_until_scheduled(&mut self) {
        let start = Instant::now();
        if let Some(work) = &self.last_work {
            work.waitUntilScheduled();
        }
        self.waited += start.elapsed();
    }

    fn forget(&mut self) {
        self.surfaces.clear();
        self.newest = None;
        self.drawn = None;
    }

    /// The surface for the next frame: the one drawn last of those that are
    /// not on the screen, as it shows most of the frame already.
    fn next_surface(
        &mut self,
        device: &ProtocolObject<dyn MTLDevice>,
        size: Size<DevicePixels>,
    ) -> Result<usize> {
        let mut start = Instant::now();
        let index = loop {
            let free = (0..self.surfaces.len())
                .filter(|&index| self.is_free(index))
                .max_by_key(|&index| self.surfaces[index].number);
            if let Some(index) = free {
                break index;
            }
            if self.surfaces.len() < MAX_SURFACES {
                #[cfg(test)]
                anyhow::ensure!(!self.refuses_surfaces, "no memory for a surface");
                let surface = new_surface(device, size)?;
                if let Some(shown) = &self.shown {
                    shown.lock().color(&surface.surface);
                }
                self.surfaces.push(surface);
                break self.surfaces.len() - 1;
            }
            if start.elapsed() >= LONGEST_WAIT {
                self.waited += start.elapsed();
                let last = self.waited_in_vain.replace(Instant::now());
                anyhow::ensure!(
                    last.is_none_or(|last| last.elapsed() >= WAITS_APART),
                    "no surface came back from the screen"
                );
                // Something held it up once, as when the display wakes. Whatever
                // still shows the old surfaces keeps them alive.
                self.forget();
                start = Instant::now();
                continue;
            }
            std::thread::sleep(Duration::from_millis(1));
        };
        self.waited += start.elapsed();
        Ok(index)
    }

    fn is_free(&self, index: usize) -> bool {
        #[cfg(test)]
        if self.is_all_in_use {
            return false;
        }
        let kept = &self.surfaces[index];
        let needs = |shown: &Arc<Mutex<Shown>>| shown.lock().needs(kept.number);
        Some(index) != self.newest
            && !self.shown.as_ref().is_some_and(needs)
            // SAFETY: The surface is alive.
            && unsafe { IOSurfaceIsInUse(ptr::from_ref(&*kept.surface).cast()) } == 0
    }

    /// Finds the rectangles to draw and to copy, and returns whether keeping
    /// the surface's pixels is worth it.
    fn plan(&mut self, index: usize) -> bool {
        self.draw.clear();
        self.copy.clear();
        let changes = &self.changes;
        let Some(newest) = self.newest.map(|newest| self.surfaces[newest].number) else {
            return false;
        };
        let (tiles, columns) = (0..changes.tiles(), changes.columns());
        self.marks.clear();
        self.marks
            .extend(tiles.clone().map(|tile| !changes.is_same(tile, newest)));
        join(&self.marks, columns, &mut self.draw);
        // What this one shows as it is now the newest does too, being later. So
        // a copied rectangle can only bring old pixels to tiles that are drawn.
        let old = &self.surfaces[index];
        let old = old.is_drawn.then_some(old.number);
        let is_old = |tile| old.is_none_or(|old| !changes.is_same(tile, old));
        self.marks.clear();
        self.marks
            .extend(tiles.map(|tile| changes.is_same(tile, newest) && is_old(tile)));
        join(&self.marks, columns, &mut self.copy);
        let area = |rects: &[[usize; 4]]| rects.iter().map(area).sum::<usize>();
        // A copied pixel costs about a third of a drawn one.
        (area(&self.draw) * 3 + area(&self.copy)) * 4 < changes.tiles() * 3 * 3
    }
}

fn area([left, top, right, bottom]: &[usize; 4]) -> usize {
    (right - left) * (bottom - top)
}

fn around(a: [usize; 4], b: [usize; 4]) -> [usize; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

/// Covers the marked tiles with a few rectangles.
fn join(marks: &[bool], columns: usize, rects: &mut Vec<[usize; 4]>) {
    for (row, marks) in marks.chunks(columns.max(1)).enumerate() {
        let mut from = 0;
        while let Some(start) = marks[from..].iter().position(|mark| *mark) {
            let left = from + start;
            let length = marks[left..].iter().position(|mark| !mark);
            from = length.map_or(columns, |length| left + length);
            let run = [left, row, from, row + 1];
            // Into the rectangle that grows least for it, when that is less
            // than a new one costs or there are enough.
            let growth = |rect: &[usize; 4]| {
                area(&around(*rect, run)).saturating_sub(area(rect) + area(&run))
            };
            let best = rects.iter_mut().min_by_key(|rect| growth(rect));
            match best {
                Some(rect) if growth(rect) <= 4 => *rect = around(*rect, run),
                _ => rects.push(run),
            }
            while rects.len() > MAX_RECTS {
                let mut best = (usize::MAX, 0, 1);
                for a in 0..rects.len() {
                    for b in a + 1..rects.len() {
                        let joined = area(&around(rects[a], rects[b]));
                        let grown = joined.saturating_sub(area(&rects[a]) + area(&rects[b]));
                        best = best.min((grown, a, b));
                    }
                }
                let other = rects.swap_remove(best.2);
                rects[best.1] = around(rects[best.1], other);
            }
        }
    }
}

fn new_surface(device: &ProtocolObject<dyn MTLDevice>, size: Size<DevicePixels>) -> Result<Kept> {
    let (width, height) = (size.width.0 as usize, size.height.0 as usize);
    let attributes = CFDictionary::from_slices(
        // SAFETY: The constant is extern, from Core Video.
        &[unsafe { kCVPixelBufferIOSurfacePropertiesKey }],
        &[&*CFDictionary::<CFString, CFNumber>::empty()],
    );
    let mut buffer = ptr::null_mut();
    // SAFETY: The attributes live through the call and the output is writable.
    let status = unsafe {
        CVPixelBufferCreate(
            ptr::null(),
            width,
            height,
            COMPRESSED_BGRA,
            ptr::from_ref(&*attributes).cast(),
            &mut buffer,
        )
    };
    let buffer = NonNull::new(buffer).with_context(|| format!("creating a surface: {status}"))?;
    // SAFETY: The create call transfers ownership of the buffer.
    let buffer = unsafe { CFRetained::from_raw(buffer) };
    // SAFETY: The buffer is alive.
    let surface = unsafe { CVPixelBufferGetIOSurface(&*buffer) };
    // A pixel buffer counts as a use of its surface, so only the surface is kept.
    // SAFETY: The surface is an Objective-C object too, and alive.
    let retained = unsafe { Retained::retain(surface.cast::<AnyObject>()) }
        .context("retrieving the surface of a buffer")?;
    let descriptor = MTLTextureDescriptor::new();
    // SAFETY: The size is that of a window's target.
    unsafe {
        descriptor.setWidth(width);
        descriptor.setHeight(height);
    }
    descriptor.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
    descriptor.setUsage(MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead);
    descriptor.setStorageMode(MTLStorageMode::Shared);
    // SAFETY: The surface has one plane of this size and format.
    let texture: Option<Retained<ProtocolObject<dyn MTLTexture>>> = unsafe {
        msg_send![device, newTextureWithDescriptor: &*descriptor, iosurface: surface, plane: 0usize]
    };
    Ok(Kept {
        texture: texture.context("creating the texture of a surface")?,
        surface: retained,
        number: 0,
        is_drawn: false,
    })
}

impl MetalRenderer {
    /// Draws the scene to a kept surface and shows that.
    pub(super) fn draw_kept(&mut self, scene: &Scene, parent: &CAMetalLayer) -> Result<()> {
        let size = parent.drawableSize();
        let size = Size {
            width: DevicePixels(size.width as i32),
            height: DevicePixels(size.height as i32),
        };
        if size.width.0 <= 0 || size.height.0 <= 0 {
            return Ok(());
        }
        let scale = parent.contentsScale();
        let opaque = self.opaque && !self.shows_native_views;
        let at_once = self.presents_with_transaction;

        let kept = self.kept.as_mut().context("keeping frames")?;
        kept.waited = Duration::ZERO;
        let shown = kept.shown.get_or_insert_with(|| Shown::new(parent)).clone();
        // At most one frame waits, so the last one is due now.
        if shown.lock().is_waiting() {
            kept.wait_until_scheduled();
            shown.lock().show_waiting(None);
        }
        let spaces = shown.lock().follow_colors();
        if kept.spaces != spaces {
            kept.spaces = spaces;
            kept.forget();
        }

        let Some((index, command_buffer)) = self.render_kept(scene, size, scale)? else {
            return Ok(());
        };
        let kept = self.kept.as_mut().context("keeping frames")?;
        let frame = Frame {
            number: kept.surfaces[index].number,
            surface: kept.surfaces[index].surface.clone(),
            scale,
            opaque,
        };
        // The window server waits for the work on a surface once that is
        // scheduled, and not before.
        if at_once || !shown.lock().is_like(&frame) {
            command_buffer.commit();
            kept.wait_until_scheduled();
            shown.lock().show(frame);
        } else {
            show_when_scheduled(&shown, frame.number, &command_buffer);
            shown.lock().wait(frame);
            command_buffer.commit();
        }
        #[cfg(feature = "test-support")]
        {
            drawable_waits::record(kept.waited);
            frame_targets::KEPT.fetch_add(1, Relaxed);
        }
        Ok(())
    }

    /// Draws the scene to a kept surface, or returns `None` when the newest one
    /// shows it already.
    pub(super) fn render_kept(
        &mut self,
        scene: &Scene,
        size: Size<DevicePixels>,
        scale: f64,
    ) -> Result<Option<(usize, Retained<ProtocolObject<dyn MTLCommandBuffer>>)>> {
        let mut kept = self.kept.take().context("keeping frames")?;
        let result = self.render_to(&mut kept, scene, size, scale);
        self.kept = Some(kept);
        result
    }

    fn render_to(
        &mut self,
        kept: &mut KeptFrames,
        scene: &Scene,
        size: Size<DevicePixels>,
        scale: f64,
    ) -> Result<Option<(usize, Retained<ProtocolObject<dyn MTLCommandBuffer>>)>> {
        // Work that failed, as when the GPU was lost, drew nothing known, and
        // later frames may have copied from it.
        if self.has_failed_work.swap(false, Relaxed) {
            kept.forget();
        }
        if kept.surfaces.first().is_some_and(|kept| {
            kept.texture.width() != size.width.0 as usize
                || kept.texture.height() != size.height.0 as usize
        }) {
            kept.forget();
        }
        // The scale changes no pixel, but what shows them.
        let seed = self.sprite_atlas.changes() << 1 | u64::from(self.opaque);
        let seed = seed ^ scale.to_bits();
        // GPUI shows the same scene again after fast input.
        let drawn = scene.version().map(|version| (version, seed));
        if drawn.is_some() && drawn == kept.drawn {
            return Ok(None);
        }
        let has_newest = kept.newest.is_some();
        let is_known = if kept.pace.compares(scene.primitives(), Instant::now()) {
            kept.changes.follow(scene, size, seed)
        } else {
            kept.changes.skip(size);
            false
        };
        if let Some(newest) = kept.newest.map(|newest| &kept.surfaces[newest])
            && kept.changes.is_all_same(newest.number)
        {
            kept.drawn = drawn;
            return Ok(None);
        }
        let index = kept.next_surface(&self.device, size)?;
        let is_part = kept.plan(index);
        if is_known && has_newest {
            kept.pace.found(!is_part, scene.primitives());
        }
        let surface = &mut kept.surfaces[index];
        let texture = surface.texture.clone();
        surface.number = kept.changes.frame();
        // Until the work is encoded, and when that fails, it shows nothing known.
        surface.is_drawn = false;
        let part = is_part.then(|| Part {
            draw: &kept.draw,
            copy: &kept.copy,
            newest: kept.newest.map(|newest| &*kept.surfaces[newest].texture),
            pipelines: &kept.pipelines,
        });
        let command_buffer = self.render_frame(scene, &texture, size, part)?;
        kept.surfaces[index].is_drawn = true;
        kept.newest = Some(index);
        kept.drawn = drawn;
        kept.last_work = Some(command_buffer.clone());
        Ok(Some((index, command_buffer)))
    }

    /// Draws the parts of a frame that its texture does not show yet.
    #[expect(clippy::too_many_arguments)]
    pub(super) fn draw_part(
        &self,
        scene: &Scene,
        part: Part,
        clear_color: MTLClearColor,
        instance_bindings: &InstanceBindings,
        texture: &ProtocolObject<dyn MTLTexture>,
        viewport_size: Size<DevicePixels>,
        surface_textures: &mut Vec<CFRetained<CVMetalTexture>>,
    ) -> Result<Retained<ProtocolObject<dyn MTLCommandBuffer>>> {
        let command_buffer = self
            .command_queue
            .commandBuffer()
            .context("creating command buffer")?;
        let descriptor = MTLRenderPassDescriptor::new();
        // SAFETY: Index zero is within the render pass's color attachment array.
        let color = unsafe { descriptor.colorAttachments().objectAtIndexedSubscript(0) };
        color.setTexture(Some(texture));
        color.setLoadAction(MTLLoadAction::Load);
        color.setStoreAction(MTLStoreAction::Store);
        let encoder = command_buffer
            .renderCommandEncoderWithDescriptor(&descriptor)
            .context("creating render command encoder")?;
        let (width, height) = (texture.width(), texture.height());
        let pixels = |[left, top, right, bottom]: [usize; 4]| {
            [
                left * CHANGE_TILE,
                top * CHANGE_TILE,
                (right * CHANGE_TILE).min(width),
                (bottom * CHANGE_TILE).min(height),
            ]
            .map(|side| side as u32)
        };
        let fill = |rects: &[[u32; 4]]| {
            // SAFETY: Metal copies the rectangles, which match the shader's.
            unsafe {
                encoder.setVertexBytes_length_atIndex(
                    NonNull::from(rects).cast(),
                    mem::size_of_val(rects),
                    2,
                );
                encoder.drawPrimitives_vertexStart_vertexCount_instanceCount(
                    MTLPrimitiveType::TriangleStrip,
                    0,
                    4,
                    rects.len(),
                );
            }
        };
        let depth_scale = 0f32;
        let MTLClearColor {
            red,
            green,
            blue,
            alpha,
        } = clear_color;
        let clear_color = [red, green, blue, alpha].map(|level| level as f32);
        // SAFETY: As in `draw_primitives_to_texture`. The color matches the
        // shader's, and no other fragment shader reads the slot.
        unsafe {
            encoder.setVertexBytes_length_atIndex(
                NonNull::from(&viewport_size).cast(),
                mem::size_of_val(&viewport_size),
                GlobalInputIndex::ViewportSize as usize,
            );
            encoder.setVertexBytes_length_atIndex(
                NonNull::from(&depth_scale).cast(),
                mem::size_of_val(&depth_scale),
                GlobalInputIndex::DepthScale as usize,
            );
            encoder.setFragmentBytes_length_atIndex(
                NonNull::from(&clear_color).cast(),
                mem::size_of_val(&clear_color),
                0,
            );
        }
        if let Some(newest) = part.newest
            && !part.copy.is_empty()
        {
            encoder.setRenderPipelineState(&part.pipelines.copy);
            // SAFETY: The shader reads the texture at pixels both have.
            unsafe { encoder.setFragmentTexture_atIndex(Some(newest), 0) };
            for rect in part.copy {
                fill(&[pixels(*rect)]);
            }
        }
        for rect in part.draw {
            let area @ [left, top, right, bottom] = pixels(*rect);
            encoder.setScissorRect(MTLScissorRect {
                x: left as usize,
                y: top as usize,
                width: (right - left) as usize,
                height: (bottom - top) as usize,
            });
            encoder.setRenderPipelineState(&part.pipelines.clear);
            fill(&[area]);
            if let Err(error) = self.draw_batches(
                scene,
                &self.flat_pipelines,
                None,
                Some(Bounds::from_corners(
                    gpui::point(ScaledPixels(left as f32), ScaledPixels(top as f32)),
                    gpui::point(ScaledPixels(right as f32), ScaledPixels(bottom as f32)),
                )),
                instance_bindings,
                viewport_size,
                &encoder,
                surface_textures,
            ) {
                encoder.endEncoding();
                return Err(error);
            }
        }
        encoder.endEncoding();
        Ok(command_buffer)
    }
}

#[cfg(test)]
mod tests;
