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
use gpui::{CHANGE_TILE, PaintNativeView, PartArea, SceneChanges, ScenePart};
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
const MAX_SURFACES: usize = 3;
/// Up to so many tenths of a frame are drawn on their own.
const MOST_CHANGED: usize = 9;
/// How long AppKit's own transaction waits for the screen to let go of a surface.
const LONGEST_WAIT: Duration = Duration::from_millis(50);
/// How long other frames are put off for that, without waiting for it.
const LONGEST_BUSY: Duration = Duration::from_millis(250);
/// When waiting that long was in vain twice within this time, the window goes
/// back to drawables.
const WAITS_APART: Duration = Duration::from_secs(10);

mod pace;
mod shown;

use pace::Pace;
use shown::{Frame, LostWork, Shown, present_again_after_lost_work, show_when_scheduled};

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

impl Kept {
    fn has_size(&self, size: Size<DevicePixels>) -> bool {
        (self.texture.width(), self.texture.height())
            == (size.width.0 as usize, size.height.0 as usize)
    }
}

/// A frame to draw into kept pixels.
#[derive(Clone, Copy)]
pub(super) struct Part<'a> {
    changed: &'a ScenePart,
    /// What the newest surface shows already and this one does not.
    copied: &'a [PartArea],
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
    /// Since when frames are put off.
    busy_since: Option<Instant>,
    /// When no surface came back in time.
    waited_in_vain: Option<Instant>,
    /// Which colors the surfaces have.
    spaces: u64,
    /// The native views that the last frame leaves room for.
    native_views: Vec<PaintNativeView>,
    lost_work: LostWork,
    changes: SceneChanges,
    pace: Pace,
    changed: ScenePart,
    copied: Vec<PartArea>,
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
            busy_since: None,
            waited_in_vain: None,
            native_views: Vec::new(),
            lost_work: LostWork::default(),
            spaces: 0,
            changes: SceneChanges::default(),
            pace: Pace::default(),
            changed: ScenePart::default(),
            copied: Vec::new(),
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
                self.give_up_surfaces()?;
                start = Instant::now();
                continue;
            }
            std::thread::sleep(Duration::from_millis(1));
        };
        self.waited += start.elapsed();
        Ok(index)
    }

    /// Goes on with new surfaces, as no old one came back in time.
    fn give_up_surfaces(&mut self) -> Result<()> {
        let last = self.waited_in_vain.replace(Instant::now());
        anyhow::ensure!(
            last.is_none_or(|last| last.elapsed() >= WAITS_APART),
            "no surface came back from the screen"
        );
        // Something held it up once, as when the display wakes. Whatever still
        // shows the old surfaces keeps them alive.
        self.forget();
        Ok(())
    }

    /// Whether a frame drawn now would have to wait: for the work of the last
    /// one to be scheduled, as nothing shows that before, or for a surface.
    fn is_busy(&self, size: Size<DevicePixels>) -> bool {
        let is_unscheduled = |work: &Retained<ProtocolObject<dyn MTLCommandBuffer>>| {
            work.status().0 < MTLCommandBufferStatus::Scheduled.0
        };
        let waits = |shown: &Arc<Mutex<Shown>>| shown.lock().is_waiting();
        self.shown.as_ref().is_some_and(waits)
            && self.last_work.as_ref().is_some_and(is_unscheduled)
            || self.surfaces.len() == MAX_SURFACES
                && self.surfaces[0].has_size(size)
                && !(0..MAX_SURFACES).any(|index| self.is_free(index))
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

    /// Finds what to draw and what to copy, and returns whether keeping the
    /// surface's pixels is worth it.
    fn plan(
        &mut self,
        index: usize,
        scene: &Scene,
        target: Size<DevicePixels>,
        color: [u8; 4],
    ) -> bool {
        let changes = &self.changes;
        let Some(newest) = self.newest.map(|newest| self.surfaces[newest].number) else {
            return false;
        };
        let tiles = changes.tiles();
        let changed = (0..tiles)
            .filter(|tile| !changes.is_same(*tile, newest))
            .count();
        if changed * 10 > tiles * MOST_CHANGED {
            return false;
        }
        // What this one shows as it is now the newest does too, being later.
        let old = &self.surfaces[index];
        let old = old.is_drawn.then_some(old.number);
        let is_copied = |tile| {
            changes.is_same(tile, newest) && old.is_none_or(|old| !changes.is_same(tile, old))
        };
        join(
            tiles,
            changes.columns(),
            target,
            is_copied,
            &mut self.copied,
        );
        let changed = (0..tiles).map(|tile| !changes.is_same(tile, newest));
        self.changed.cut(scene, changes, changed, color);
        true
    }
}

/// Covers exactly the tiles that are `marked` with rectangles.
fn join(
    tiles: usize,
    columns: usize,
    target: Size<DevicePixels>,
    marked: impl Fn(usize) -> bool,
    areas: &mut Vec<PartArea>,
) {
    areas.clear();
    let mut tile = 0;
    while tile < tiles {
        if !marked(tile) {
            tile += 1;
            continue;
        }
        let (row, column) = (tile / columns, tile % columns);
        let end = (tile..(row + 1) * columns)
            .find(|tile| !marked(*tile))
            .unwrap_or((row + 1) * columns);
        let side =
            |tiles: usize, most: DevicePixels| ((tiles * CHANGE_TILE) as u32).min(most.0 as u32);
        let sides = [
            side(column, target.width),
            side(row, target.height),
            side(column + end - tile, target.width),
            side(row + 1, target.height),
        ];
        tile = end;
        // Most of what moves is taller than a tile.
        let above = areas.iter_mut().rev().take(columns).find(|area| {
            (area.sides[0], area.sides[2], area.sides[3]) == (sides[0], sides[2], sides[1])
        });
        match above {
            Some(area) => area.sides[3] = sides[3],
            None => areas.push(PartArea {
                sides,
                color: [0.; 4],
            }),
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
        let has_lost_work = self.has_failed_work.load(Relaxed);

        let kept = self.kept.as_mut().context("keeping frames")?;
        kept.waited = Duration::ZERO;
        // AppKit moves native views as soon as this returns. Their openings move
        // in the same transaction.
        let place = |view: &PaintNativeView| (view.id, view.bounds, view.content_mask.bounds);
        let places = kept.native_views.iter().map(place);
        let moves_native_views = !places.eq(scene.native_views.iter().map(place));
        let at_once = self.presents_with_transaction || moves_native_views;
        if moves_native_views {
            kept.native_views.clone_from(&scene.native_views);
        }
        let shown = kept.shown.get_or_insert_with(|| Shown::new(parent)).clone();
        if has_lost_work {
            // Nobody knows what the one that waits shows.
            shown.lock().waiting = None;
        } else if !at_once && kept.is_busy(size) {
            // Other windows and the keyboard go on meanwhile.
            if kept.busy_since.get_or_insert_with(Instant::now).elapsed() < LONGEST_BUSY {
                scene.present_again().store(true, Relaxed);
                return Ok(());
            }
            kept.give_up_surfaces()?;
        }
        kept.busy_since = None;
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
        present_again_after_lost_work(
            &shown,
            scene.present_again(),
            &self.has_failed_work,
            &kept.lost_work,
            &command_buffer,
        );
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
        if kept
            .surfaces
            .first()
            .is_some_and(|kept| !kept.has_size(size))
        {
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
        let compares = kept.pace.compares(scene.primitives(), Instant::now());
        let is_known = kept.changes.follow(scene, size, seed, compares);
        if let Some(newest) = kept.newest.map(|newest| &kept.surfaces[newest])
            && kept.changes.is_all_same(newest.number)
        {
            kept.drawn = drawn;
            return Ok(None);
        }
        let index = kept.next_surface(&self.device, size)?;
        let color = if self.opaque { [0, 0, 0, 255] } else { [0; 4] };
        let is_part = kept.plan(index, scene, size, color);
        if is_known && has_newest {
            kept.pace.found(!is_part, scene.primitives());
        }
        let surface = &mut kept.surfaces[index];
        let texture = surface.texture.clone();
        surface.number = kept.changes.frame();
        // Until the work is encoded, and when that fails, it shows nothing known.
        surface.is_drawn = false;
        let part = is_part.then(|| Part {
            changed: &kept.changed,
            copied: &kept.copied,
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
    pub(super) fn draw_part(
        &self,
        part: Part,
        areas: &[InstanceBinding; 2],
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
        let depth_scale = 0f32;
        // SAFETY: As in `draw_primitives_to_texture`.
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
        }
        let fill = |areas: &InstanceBinding, count| {
            // SAFETY: The rectangles match the shader's.
            unsafe {
                encoder.setVertexBuffer_offset_atIndex(Some(&areas.buffer), areas.offset, 2);
                encoder.drawPrimitives_vertexStart_vertexCount_instanceCount(
                    MTLPrimitiveType::TriangleStrip,
                    0,
                    4,
                    count,
                );
            }
        };
        if let Some(newest) = part.newest
            && !part.copied.is_empty()
        {
            encoder.setRenderPipelineState(&part.pipelines.copy);
            // SAFETY: The shader reads the texture at pixels both have.
            unsafe { encoder.setFragmentTexture_atIndex(Some(newest), 0) };
            fill(&areas[1], part.copied.len());
        }
        if !part.changed.areas.is_empty() {
            encoder.setRenderPipelineState(&part.pipelines.clear);
            fill(&areas[0], part.changed.areas.len());
        }
        let drawn = self.draw_batches(
            &part.changed.scene,
            &self.flat_pipelines,
            None,
            Some(&part.changed.areas),
            instance_bindings,
            viewport_size,
            &encoder,
            surface_textures,
        );
        encoder.endEncoding();
        drawn.map(|()| command_buffer)
    }
}

impl Part<'_> {
    /// What to draw in the rectangles.
    pub(super) fn scene(&self) -> &Scene {
        &self.changed.scene
    }

    /// The rectangles to draw in, and those to copy.
    pub(super) fn areas(&self) -> [&[PartArea]; 2] {
        [&self.changed.areas, self.copied]
    }
}

#[cfg(test)]
mod tests;
