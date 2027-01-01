//! What Core Animation makes of the layers, without a window or a screen.
use super::*;
use objc2_core_foundation::{CGPoint, CGRect};

#[link(name = "QuartzCore", kind = "framework")]
unsafe extern "C" {
    static kCARendererColorSpace: &'static NSString;
    static kCARendererMetalCommandQueue: &'static NSString;
}
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    static kCGColorSpaceSRGB: &'static CFString;
}

fn colors(name: &CFString) -> Retained<CGColorSpace> {
    CGColorSpace::with_name(Some(name)).unwrap().into()
}

/// The renderer's layer as a window of this many points and this scale has it.
fn resize(renderer: &mut MetalRenderer, width: i32, height: i32, scale: i32) {
    let layer = renderer.layer.clone().unwrap();
    layer.setContentsScale(scale as f64);
    layer.setBounds(CGRect::new(
        CGPoint::ZERO,
        CGSize::new(width as f64, height as f64),
    ));
    renderer.update_drawable_size(target(width * scale, height * scale));
}

/// The pixels of the renderer's layer, as composited on nothing.
fn composite(renderer: &MetalRenderer) -> RgbaImage {
    // A compositor that is gone uses no surfaces.
    let image = objc2::rc::autoreleasepool(|_| composite_once(renderer));
    flush();
    image
}

/// The window server waits for the work on a surface. This process does not.
fn finish_work(renderer: &MetalRenderer) {
    let last = renderer.command_queue.commandBuffer().unwrap();
    last.commit();
    last.waitUntilCompleted();
}

fn composite_once(renderer: &MetalRenderer) -> RgbaImage {
    finish_work(renderer);
    let layer = renderer.layer.clone().unwrap();
    let scale = layer.contentsScale();
    let size = layer.bounds().size;
    let (width, height) = (size.width * scale, size.height * scale);
    let descriptor = MTLTextureDescriptor::new();
    unsafe {
        descriptor.setWidth(width as usize);
        descriptor.setHeight(height as usize);
    }
    descriptor.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
    descriptor.setUsage(MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead);
    descriptor.setStorageMode(MTLStorageMode::Shared);
    let texture = renderer
        .device
        .newTextureWithDescriptor(&descriptor)
        .unwrap();
    let bounds = CGRect::new(CGPoint::ZERO, CGSize::new(width, height));
    unsafe {
        let root = CALayer::new();
        root.setBounds(bounds);
        root.setPosition(CGPoint::new(width / 2., height / 2.));
        let options: Retained<AnyObject> = msg_send![class!(NSMutableDictionary), new];
        let space = colors(kCGColorSpaceSRGB);
        let space: &AnyObject = &*Retained::as_ptr(&space).cast::<AnyObject>();
        let () = msg_send![&*options, setObject: space, forKey: kCARendererColorSpace];
        let () = msg_send![&*options, setObject: &*renderer.command_queue, forKey: kCARendererMetalCommandQueue];
        layer.removeFromSuperlayer();
        layer.setPosition(CGPoint::new(width / 2., height / 2.));
        let number: Retained<AnyObject> = msg_send![class!(NSNumber), numberWithDouble: scale];
        let () = msg_send![&*layer, setValue: &*number, forKeyPath: &*NSString::from_str("transform.scale")];
        root.addSublayer(&layer);
        let compositor: Retained<AnyObject> =
            msg_send![class!(CARenderer), rendererWithMTLTexture: &*texture, options: &*options];
        let () = msg_send![&*compositor, setLayer: &*root];
        let () = msg_send![&*compositor, setBounds: bounds];
        flush();
        let () = msg_send![&*compositor, beginFrameAtTime: 1f64, timeStamp: ptr::null::<objc2_core_video::CVTimeStamp>()];
        let () = msg_send![&*compositor, addUpdateRect: bounds];
        let () = msg_send![&*compositor, render];
        let () = msg_send![&*compositor, endFrame];
        finish_work(renderer);
        layer.removeFromSuperlayer();
        flush();
    }
    // Core Animation counts rows from the bottom.
    image::imageops::flip_vertical(&read_texture_to_image(&texture).unwrap())
}

/// Four different corners and a mark at `at`, over the whole target.
fn scene(width: f32, height: f32, at: f32, alpha: f32) -> Scene {
    let mut scene = Scene::default();
    let full = area(0., 0., width, height);
    let mut quad = |bounds, color: Hsla| {
        scene.insert_primitive(Quad {
            bounds,
            content_mask: ContentMask { bounds: full },
            background: color.into(),
            ..Default::default()
        })
    };
    quad(full, hsla(0.6, 0.3, 0.3, alpha));
    quad(area(0., 0., 40., 30.), hsla(0.1, 0.9, 0.5, 1.));
    quad(area(width - 40., 0., 40., 30.), hsla(0.3, 0.9, 0.5, 1.));
    quad(area(0., height - 30., 40., 30.), hsla(0.5, 0.9, 0.5, 1.));
    quad(
        area(width - 50., height - 50., 40., 30.),
        hsla(0.8, 0.9, 0.5, 1.),
    );
    quad(area(at, 90., 21., 33.), hsla(0., 0., 1., 1.));
    scene.finish();
    scene
}

impl MetalRenderer {
    fn shown(&self) -> Arc<Mutex<Shown>> {
        self.kept.as_ref().unwrap().shown.clone().unwrap()
    }

    /// Shows a frame that waits, as the main run loop would.
    pub(super) fn run_loop(&self) {
        let kept = self.kept.as_ref().unwrap();
        kept.last_work.as_ref().unwrap().waitUntilScheduled();
        let number = kept.surfaces[kept.newest.unwrap()].number;
        self.shown().lock().show_waiting(Some(number));
        flush();
    }

    fn whole(&mut self, scene: &Scene) -> RgbaImage {
        let size = self.layer.as_ref().unwrap().drawableSize();
        let size = target(size.width as i32, size.height as i32);
        self.render_scene_to_image(scene, size).unwrap()
    }
}

fn assert_same(image: &RgbaImage, whole: &RgbaImage, what: &str) {
    assert_eq!(image.dimensions(), whole.dimensions(), "{what}");
    let wrong = image
        .enumerate_pixels()
        .find(|(x, y, pixel)| *pixel != whole.get_pixel(*x, *y));
    assert!(wrong.is_none(), "{what}: {wrong:?}");
}

/// Kept frames look like drawables do today: upright, in place, not stretched
/// and with the same alpha, at either scale and through every resize.
#[test]
fn kept_frames_look_like_drawables() {
    let _alone = COMPOSITOR.lock();
    for opaque in [true, false] {
        for scale in [1, 2] {
            let mut new = renderer(opaque);
            let sizes = [
                (300, 200),
                (300, 200),
                (341, 207),
                (340, 260),
                (250, 170),
                (250, 170),
                (290, 170),
                (290, 210),
            ];
            for (step, (width, height)) in sizes.into_iter().enumerate() {
                let alpha = if opaque { 1. } else { 0.5 };
                let (right, bottom) = ((width * scale) as f32, (height * scale) as f32);
                let scene = scene(right, bottom, 60. + 9. * step as f32, alpha);
                // AppKit asks for a frame within its transaction while it
                // resizes. Otherwise frames wait for the run loop.
                new.set_presents_with_transaction(step == 2 || step == 3);
                // A Metal layer can hand out a drawable of its last size, so
                // each is a new one.
                let mut old = renderer(opaque);
                old.kept = None;
                old.set_presents_with_transaction(true);
                for renderer in [&mut old, &mut new] {
                    resize(renderer, width, height, scale);
                    objc2::rc::autoreleasepool(|_| renderer.draw(&scene));
                }
                let what = format!("opaque {opaque}, scale {scale}, step {step}");
                let waits = step == 1 || step == 5;
                assert_eq!(new.shown().lock().is_waiting(), waits, "{what}");
                if waits {
                    new.run_loop();
                }
                let image = composite(&new);
                let whole = new.whole(&scene);
                if opaque {
                    assert_same(&image, &whole, &what);
                }
                assert_same(&image, &composite(&old), &what);
            }
        }
    }
}

/// GPUI can put off the frame for a new size, as in Low Power Mode. Until it
/// comes the old one fills the window, as the last drawable does.
#[test]
fn a_resize_without_a_frame_looks_like_a_drawable() {
    let _alone = COMPOSITOR.lock();
    for opaque in [true, false] {
        for (width, height, scale) in [(360, 260, 1), (240, 150, 1), (300, 200, 2)] {
            let (mut old, mut new) = (renderer(opaque), renderer(opaque));
            old.kept = None;
            old.set_presents_with_transaction(true);
            let scene = scene(300., 200., 100., if opaque { 1. } else { 0.5 });
            let images = [&mut old, &mut new].map(|renderer| {
                resize(renderer, 300, 200, 1);
                objc2::rc::autoreleasepool(|_| renderer.draw(&scene));
                resize(renderer, width, height, scale);
                composite(renderer)
            });
            let corner = images[1].get_pixel(images[1].width() - 1, images[1].height() - 1);
            assert_ne!(corner.0[3], 0, "nothing in the corner");
            let what = format!("opaque {opaque}, {width} by {height}, scale {scale}");
            assert_same(&images[1], &images[0], &what);
        }
    }
}

/// GPUI shows the same scene again after fast input. That costs no comparison,
/// also while a moving picture is not compared.
#[test]
fn the_same_scene_again_is_not_looked_at() {
    let _alone = COMPOSITOR.lock();
    let mut renderer = renderer(true);
    resize(&mut renderer, 300, 200, 1);
    renderer.set_presents_with_transaction(true);
    for step in 0..12 {
        let moving = scene(300., 200., 60., 1. - step as f32 / 100.);
        renderer.draw(&moving);
        let frame = |renderer: &MetalRenderer| renderer.kept.as_ref().unwrap().changes.frame();
        let drawn = frame(&renderer);
        renderer.draw(&moving);
        assert_eq!(frame(&renderer), drawn, "step {step}");
        // What the scene does not say still counts.
        if step == 11 {
            renderer.update_transparency(true);
            renderer.draw(&moving);
            assert_ne!(frame(&renderer), drawn);
            renderer.has_failed_work.store(true, Relaxed);
            let drawn = frame(&renderer);
            renderer.draw(&moving);
            assert_ne!(frame(&renderer), drawn);
        }
    }
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFRunLoopDefaultMode: &'static CFString;
    fn CFRunLoopRunInMode(mode: &CFString, seconds: f64, return_after_one: u8) -> i32;
    fn pthread_main_np() -> i32;
}

/// A frame appears through Metal's scheduled handler and the main run loop. The
/// test harness keeps the main thread to itself, so another process of this
/// program has the run loop, before the harness starts there.
#[test]
fn the_main_run_loop_shows_a_scheduled_frame() {
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .env(ON_MAIN_THREAD, "1")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr).into_owned()
        + &String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{said}");
    assert_eq!(said, "the run loop showed both\n");
}

const ON_MAIN_THREAD: &str = "KEPT_FRAMES_ON_MAIN_THREAD";

#[used]
#[unsafe(link_section = "__DATA,__mod_init_func")]
static BEFORE_MAIN: extern "C" fn() = {
    extern "C" fn before_main() {
        if std::env::var_os(ON_MAIN_THREAD).is_some() {
            // A panic here ends the process with an error.
            show_scheduled_frames();
            println!("the run loop showed both");
            std::process::exit(0);
        }
    }
    before_main
};

fn show_scheduled_frames() {
    assert_ne!(unsafe { pthread_main_np() }, 0);
    let mut renderer = renderer(true);
    resize(&mut renderer, 300, 200, 1);
    let frames = [60., 80., 100.].map(|at| scene(300., 200., at, 1.));
    renderer.draw(&frames[0]);
    let before = kept_frame_delays::totals();
    for (step, frame) in frames[1..].iter().enumerate() {
        renderer.draw(frame);
        assert!(renderer.shown().lock().is_waiting(), "step {step}");
        let last = Instant::now() + Duration::from_secs(5);
        while renderer.shown().lock().is_waiting() && Instant::now() < last {
            unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.01, 1) };
        }
        assert!(!renderer.shown().lock().is_waiting(), "step {step} waits");
        assert_same(
            &composite(&renderer),
            &renderer.whole(frame),
            "on the layer",
        );
    }
    let delays = kept_frame_delays::totals();
    assert_eq!(delays.frames, before.frames + 2);
    assert!(delays.median > Duration::ZERO && delays.longest >= delays.median / 2);
}

/// Frames that come before the run loop does are shown in their sequence, and a
/// late one never replaces a later one.
#[test]
fn frames_are_shown_in_their_sequence() {
    let _alone = COMPOSITOR.lock();
    let mut renderer = renderer(true);
    resize(&mut renderer, 300, 200, 1);
    let frames = [60., 80., 100., 120., 140.].map(|at| scene(300., 200., at, 1.));
    renderer.draw(&frames[0]);
    assert_same(
        &composite(&renderer),
        &renderer.whole(&frames[0]),
        "the first at once",
    );
    renderer.draw(&frames[1]);
    assert_same(
        &composite(&renderer),
        &renderer.whole(&frames[0]),
        "the second waits",
    );
    let late = renderer.shown().lock().waiting.clone().unwrap();
    // The second is shown before the third is drawn.
    renderer.draw(&frames[2]);
    assert_same(
        &composite(&renderer),
        &renderer.whole(&frames[1]),
        "the third waits",
    );
    // AppKit wants one at once, such as when it shows a hidden window.
    renderer.set_presents_with_transaction(true);
    renderer.draw(&frames[3]);
    renderer.set_presents_with_transaction(false);
    assert_same(
        &composite(&renderer),
        &renderer.whole(&frames[3]),
        "the fourth at once",
    );
    // The run loop gets to the second and the third now.
    renderer.shown().lock().show_waiting(Some(late.number));
    renderer.shown().lock().show(late);
    assert_same(
        &composite(&renderer),
        &renderer.whole(&frames[3]),
        "a late one",
    );
    // The same once more needs no frame.
    let shown = renderer.shown().lock().on_layer.as_ref().unwrap().number;
    renderer.draw(&frames[3]);
    assert!(!renderer.shown().lock().is_waiting());
    assert_eq!(
        renderer.shown().lock().on_layer.as_ref().unwrap().number,
        shown
    );
}

/// A surface is not drawn in while it may be on the screen.
#[test]
fn surfaces_on_the_screen_are_left_alone() {
    let _alone = COMPOSITOR.lock();
    let mut renderer = renderer(true);
    resize(&mut renderer, 300, 200, 1);
    let (mut last, mut before) = (None, None);
    for step in 0..40 {
        renderer.draw(&scene(300., 200., 60. + step as f32, 1.));
        let kept = renderer.kept.as_ref().unwrap();
        let newest = Retained::as_ptr(&kept.surfaces[kept.newest.unwrap()].surface);
        assert!(
            Some(newest) != last && Some(newest) != before,
            "step {step}"
        );
        assert!(kept.surfaces.len() <= MAX_SURFACES);
        (before, last) = (last, Some(newest));
        if step > 0 {
            renderer.run_loop();
        }
        std::thread::sleep(Duration::from_millis(4));
    }
}

/// The window moves to a screen with other colors, or its profile changes.
#[test]
fn colors_follow_the_screen() {
    let _alone = COMPOSITOR.lock();
    let mut renderer = renderer(true);
    resize(&mut renderer, 300, 200, 1);
    let frames = [60., 80.].map(|at| scene(300., 200., at, 1.));
    let layer = renderer.layer.clone().unwrap();
    let srgb = colors(unsafe { kCGColorSpaceSRGB });
    layer.setColorspace(Some(&srgb));
    renderer.draw(&frames[0]);
    let narrow = composite(&renderer);
    assert_same(
        &narrow,
        &renderer.whole(&frames[0]),
        "in the screen's colors",
    );

    // A window on no screen keeps the last colors, not those of the main one.
    layer.setColorspace(None);
    renderer.shown().lock().follow_colors();
    assert_same(&composite(&renderer), &narrow, "on no screen");

    // As the notification does, without a new frame.
    let wide = colors(unsafe { kCGColorSpaceDisplayP3 });
    layer.setColorspace(Some(&wide));
    renderer.shown().lock().follow_colors();
    let recolored = composite(&renderer);
    assert_ne!(recolored, narrow);
    // And a frame drawn for it has the same colors.
    let old_surfaces = renderer.kept.as_ref().unwrap().spaces;
    renderer.set_presents_with_transaction(true);
    renderer.draw(&frames[0]);
    assert_ne!(renderer.kept.as_ref().unwrap().spaces, old_surfaces);
    assert_same(
        &composite(&renderer),
        &recolored,
        "drawn for the new colors",
    );

    let mut old = super::renderer(true);
    old.kept = None;
    old.set_presents_with_transaction(true);
    resize(&mut old, 300, 200, 1);
    old.layer.clone().unwrap().setColorspace(Some(&wide));
    for frame in &frames {
        renderer.draw(frame);
        objc2::rc::autoreleasepool(|_| old.draw(frame));
        assert_same(&composite(&renderer), &composite(&old), "like a drawable");
    }

    // A frame that waits when the colors change gets the new ones.
    layer.setColorspace(Some(&srgb));
    renderer.draw(&frames[0]);
    renderer.set_presents_with_transaction(false);
    renderer.draw(&frames[1]);
    assert!(renderer.shown().lock().is_waiting());
    layer.setColorspace(Some(&wide));
    renderer.shown().lock().follow_colors();
    renderer.run_loop();
    assert_same(&composite(&renderer), &composite(&old), "that waited");
}

/// The GPU gives up a frame: nothing of what it may have drawn is used again.
#[test]
fn the_frame_after_failed_work_is_right() {
    let _alone = COMPOSITOR.lock();
    let mut renderer = renderer(true);
    resize(&mut renderer, 300, 200, 1);
    renderer.set_presents_with_transaction(true);
    for step in 0..4 {
        renderer.draw(&scene(300., 200., 60. + step as f32, 1.));
    }
    // What failed work leaves behind, in every surface.
    let noise = scene(300., 200., 10., 0.3);
    for index in 0..renderer.kept.as_ref().unwrap().surfaces.len() {
        let texture = renderer.kept.as_ref().unwrap().surfaces[index]
            .texture
            .clone();
        let work = renderer
            .render_frame(&noise, &texture, target(300, 200), None)
            .unwrap();
        work.commit();
        work.waitUntilCompleted();
    }
    renderer.has_failed_work.store(true, Relaxed);
    let next = scene(300., 200., 90., 1.);
    renderer.draw(&next);
    assert_same(
        &composite(&renderer),
        &renderer.whole(&next),
        "the next frame",
    );
    assert!(renderer.kept.is_some());
}

/// Without a surface to draw in, the window goes on with drawables. The last
/// kept frame stays until the first of them is there. When surfaces only did
/// not come back in time, it tries new ones first.
#[test]
fn drawables_take_over_without_a_gap() {
    let _alone = COMPOSITOR.lock();
    for busy in [false, true] {
        let mut renderer = renderer(true);
        resize(&mut renderer, 300, 200, 1);
        let frames = [60., 80., 100., 120.].map(|at| scene(300., 200., at, 1.));
        renderer.draw(&frames[0]);
        let kept = renderer.kept.as_mut().unwrap();
        kept.refuses_surfaces = !busy;
        kept.is_all_in_use = busy;
        if busy {
            let size = target(300, 200);
            for _ in 1..MAX_SURFACES {
                let surface = new_surface(&renderer.device, size).unwrap();
                renderer.kept.as_mut().unwrap().surfaces.push(surface);
            }
        }
        let start = Instant::now();
        if busy {
            renderer.set_presents_with_transaction(true);
            renderer.draw(&frames[2]);
            let what = "in a new surface";
            assert_same(&composite(&renderer), &renderer.whole(&frames[2]), what);
            assert_eq!(renderer.kept.as_ref().unwrap().surfaces.len(), 1);
            for _ in 1..MAX_SURFACES {
                let surface = new_surface(&renderer.device, target(300, 200)).unwrap();
                renderer.kept.as_mut().unwrap().surfaces.push(surface);
            }
            renderer.set_presents_with_transaction(false);
        }
        renderer.draw(&frames[1]);
        assert!(start.elapsed() < Duration::from_millis(400));
        assert!(renderer.kept.is_none() && renderer.retired.is_none());
        assert_same(
            &composite(&renderer),
            &renderer.whole(&frames[1]),
            "the same frame",
        );
        renderer.set_presents_with_transaction(true);
        for frame in &frames[2..] {
            renderer.draw(frame);
            assert_same(
                &composite(&renderer),
                &renderer.whole(frame),
                "a later frame",
            );
        }
    }
}
