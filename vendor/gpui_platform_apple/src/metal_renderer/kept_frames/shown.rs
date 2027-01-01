//! The layer that shows the kept frames of a window.
//!
//! All of this runs on the main thread. Nothing here commits a transaction: a
//! commit can draw the views of a window, which would come back here with the
//! window locked. The changes join the transaction that is open, as when AppKit
//! resizes the window, or the one that the run loop commits when it is done.
use super::*;
use objc2::runtime::NSObject;
use objc2_core_foundation::CGRect;

/// The window server takes a change of the layer at the next refresh. After so
/// many of them, one and some room, it has taken the one that replaced a frame,
/// and the use count of the surface tells whether it still shows it.
const REPLACED: f64 = 1.5;
/// So many frames in a row that the GPU gives up are tried again at once.
pub(super) const MOST_LOST: u32 = 3;

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {
    static NSWindowDidChangeScreenProfileNotification: &'static NSString;
    static kCFRunLoopCommonModes: &'static CFString;
    fn CFRunLoopGetMain() -> *const c_void;
    fn CFRunLoopPerformBlock(
        run_loop: *const c_void,
        mode: &CFString,
        block: &block2::Block<dyn Fn()>,
    );
    fn CFRunLoopWakeUp(run_loop: *const c_void);
    fn CFEqual(one: *const c_void, other: *const c_void) -> u8;
    fn CGDisplayCopyColorSpace(display: u32) -> *mut CGColorSpace;
    fn CGColorSpaceCopyPropertyList(space: *const CGColorSpace) -> *const CFType;
    fn IOSurfaceSetValue(surface: *const IoSurface, key: &CFString, value: &CFType);
    static kIOSurfaceColorSpace: &'static CFString;
}

/// A drawn frame, and what the window was like for it.
#[derive(Clone)]
pub(super) struct Frame {
    /// Grows with each frame.
    pub(super) number: u64,
    pub(super) surface: Retained<AnyObject>,
    pub(super) scale: f64,
    pub(super) opaque: bool,
}

pub(super) struct Shown {
    parent: Retained<CAMetalLayer>,
    layer: Retained<CALayer>,
    pub(super) on_layer: Option<Frame>,
    /// Drawn, but its work may not be scheduled yet.
    pub(super) waiting: Option<Frame>,
    /// Since when it waits.
    #[cfg(feature = "test-support")]
    waiting_since: Instant,
    /// The frames that were replaced lately, and when.
    replaced: Vec<(u64, Instant)>,
    /// The time between two refreshes of the window's screen.
    pub(super) refresh: Duration,
    /// The colors of the surfaces, and how often these changed.
    space: Option<Retained<CGColorSpace>>,
    spaces: u64,
    observer: Option<Retained<AnyObject>>,
}

impl Drop for Shown {
    fn drop(&mut self) {
        if let Some(observer) = &self.observer {
            // SAFETY: The observer came from this center.
            unsafe {
                let center: Retained<AnyObject> =
                    msg_send![class!(NSNotificationCenter), defaultCenter];
                let () = msg_send![&*center, removeObserver: &**observer];
            }
        }
        // What is beneath shows the window from now on.
        self.layer.removeFromSuperlayer();
    }
}

impl Shown {
    #[expect(
        clippy::arc_with_non_send_sync,
        reason = "only its address crosses threads, in a block for the main one"
    )]
    pub(super) fn new(parent: &CAMetalLayer) -> Arc<Mutex<Self>> {
        let layer = CALayer::new();
        // SAFETY: These are methods of the classes with these arguments. A null
        // object is how a layer is told not to animate a change.
        unsafe {
            let actions: Retained<AnyObject> = msg_send![class!(NSMutableDictionary), new];
            let nothing: Retained<AnyObject> = msg_send![class!(NSNull), null];
            for key in [
                "contents",
                "contentsScale",
                "bounds",
                "position",
                "opaque",
                "onOrderIn",
                "onOrderOut",
            ] {
                let key = NSString::from_str(key);
                let () = msg_send![&*actions, setObject: &*nothing, forKey: &*key];
            }
            let () = msg_send![&*layer, setActions: &*actions];
        }
        layer.setAutoresizingMask(
            objc2_quartz_core::CAAutoresizingMask::LayerWidthSizable
                | objc2_quartz_core::CAAutoresizingMask::LayerHeightSizable,
        );
        layer.setFrame(parent.bounds());
        let shown = Arc::new(Mutex::new(Self {
            parent: parent.retain(),
            layer,
            on_layer: None,
            waiting: None,
            #[cfg(feature = "test-support")]
            waiting_since: Instant::now(),
            replaced: Vec::new(),
            refresh: Duration::from_secs(1) / 60,
            space: None,
            spaces: 0,
            observer: None,
        }));
        let observed = Arc::downgrade(&shown);
        let changed = RcBlock::new(move |_: NonNull<AnyObject>| {
            if let Some(shown) = observed.upgrade()
                && let Some(mut shown) = shown.try_lock()
            {
                shown.follow_colors();
            }
        });
        // SAFETY: The center copies the block, which takes the notification.
        // AppKit posts it on the main thread.
        let observer = unsafe {
            let center: Retained<AnyObject> =
                msg_send![class!(NSNotificationCenter), defaultCenter];
            msg_send![
                &*center,
                addObserverForName: NSWindowDidChangeScreenProfileNotification,
                object: ptr::null::<NSObject>(),
                queue: ptr::null::<NSObject>(),
                usingBlock: &*changed
            ]
        };
        shown.lock().observer = Some(observer);
        shown
    }

    /// Whether the frame can replace the one on the layer in a transaction of
    /// its own: nothing else of the window changes with it.
    pub(super) fn is_like(&self, frame: &Frame) -> bool {
        let size = |frame: &Frame| -> (isize, isize) {
            // SAFETY: Both are surfaces, which have these properties.
            unsafe {
                (
                    msg_send![&*frame.surface, width],
                    msg_send![&*frame.surface, height],
                )
            }
        };
        self.on_layer.as_ref().is_some_and(|on_layer| {
            on_layer.scale == frame.scale
                && on_layer.opaque == frame.opaque
                && size(on_layer) == size(frame)
        })
    }

    /// Shows a frame whose work is scheduled, unless a later one is shown.
    pub(super) fn show(&mut self, frame: Frame) {
        if self
            .waiting
            .as_ref()
            .is_some_and(|waiting| waiting.number <= frame.number)
        {
            self.waiting = None;
        }
        if let Some(on_layer) = &self.on_layer {
            if on_layer.number >= frame.number {
                return;
            }
            let now = Instant::now();
            let protects = self.refresh.mul_f64(REPLACED);
            self.replaced
                .retain(|(_, at)| now.duration_since(*at) < protects);
            self.replaced.push((on_layer.number, now));
        } else {
            self.parent.addSublayer(&self.layer);
        }
        let bounds: CGRect = self.parent.bounds();
        if self.layer.frame() != bounds {
            self.layer.setFrame(bounds);
        }
        self.layer.setContentsScale(frame.scale);
        self.layer.setOpaque(frame.opaque);
        // SAFETY: A layer takes a surface for its contents, and retains it.
        unsafe {
            let () = msg_send![&*self.layer, setContents: &*frame.surface];
        }
        self.on_layer = Some(frame);
    }

    /// Lets the frame wait until [`Self::show_waiting`].
    pub(super) fn wait(&mut self, frame: Frame) {
        debug_assert!(self.waiting.is_none(), "one frame waits at a time");
        self.waiting = Some(frame);
        #[cfg(feature = "test-support")]
        {
            self.waiting_since = Instant::now();
        }
    }

    pub(super) fn is_waiting(&self) -> bool {
        self.waiting.is_some()
    }

    /// Shows the frame that waits, once its work is scheduled. One that was
    /// shown meanwhile does not wait any more.
    pub(super) fn show_waiting(&mut self, number: Option<u64>) {
        if let Some(frame) = self
            .waiting
            .take_if(|frame| number.is_none_or(|n| n == frame.number))
        {
            self.show(frame);
            #[cfg(feature = "test-support")]
            kept_frame_delays::record(self.waiting_since.elapsed());
        }
    }

    /// Whether the surface of a frame may still be on the screen or get there,
    /// as far as this layer knows.
    pub(super) fn needs(&self, number: u64) -> bool {
        let is = |frame: &Option<Frame>| frame.as_ref().is_some_and(|frame| frame.number == number);
        is(&self.on_layer)
            || is(&self.waiting)
            || self.replaced.iter().any(|(replaced, at)| {
                *replaced == number && at.elapsed() < self.refresh.mul_f64(REPLACED)
            })
    }

    /// Takes the colors of the screen that the window is on now, and gives them
    /// to what it shows. Returns how often they changed: surfaces from before a
    /// change have other colors.
    pub(super) fn follow_colors(&mut self) -> u64 {
        if let Some(rate) = screen(&self.parent).map(|screen| refresh_rate(&screen)) {
            self.refresh = Duration::from_secs(1) / rate;
        }
        let space = self
            .parent
            .colorspace()
            .or_else(|| screen_colors(&self.parent))
            // A window can be on no screen for a while.
            .or_else(|| self.space.clone())
            // SAFETY: The call returns an object that is ours to release.
            .or_else(|| unsafe { Retained::from_raw(CGDisplayCopyColorSpace(CGMainDisplayID())) });
        let is_same = match (&self.space, &space) {
            (Some(one), Some(other)) => {
                let (one, other) = (Retained::as_ptr(one), Retained::as_ptr(other));
                // SAFETY: Both are alive.
                one == other || unsafe { CFEqual(one.cast(), other.cast()) } != 0
            }
            (None, None) => true,
            _ => false,
        };
        if !is_same {
            self.space = space;
            self.spaces += 1;
            if let Some(frame) = &self.waiting {
                self.color(&frame.surface);
            }
            if let Some(frame) = &self.on_layer {
                self.color(&frame.surface);
                // The layer reads the colors when it is given contents.
                // SAFETY: As in `show`. No contents are allowed too.
                unsafe {
                    let () = msg_send![&*self.layer, setContents: ptr::null::<AnyObject>()];
                    let () = msg_send![&*self.layer, setContents: &*frame.surface];
                }
            }
        }
        self.spaces
    }

    /// Marks a surface as having the colors that the Metal layer would have:
    /// those of its color space, or the screen's own without one.
    pub(super) fn color(&self, surface: &AnyObject) {
        let Some(space) = &self.space else {
            return;
        };
        // SAFETY: The objects are alive, and the property list is ours to release.
        unsafe {
            let list = NonNull::new(CGColorSpaceCopyPropertyList(&**space).cast_mut());
            if let Some(list) = list.map(|list| CFRetained::from_raw(list)) {
                IOSurfaceSetValue(ptr::from_ref(surface).cast(), kIOSurfaceColorSpace, &list);
            }
        }
    }
}

/// The view that the layer belongs to, if any: AppKit makes it the delegate.
fn view(layer: &CAMetalLayer) -> Option<Retained<AnyObject>> {
    // SAFETY: Every object tells whether it has a method.
    unsafe {
        let view: Option<Retained<AnyObject>> = msg_send![layer, delegate];
        view.filter(|view| msg_send![&**view, respondsToSelector: objc2::sel!(window)])
    }
}

/// The screen that shows most of the layer's window, if any.
fn screen(layer: &CAMetalLayer) -> Option<Retained<AnyObject>> {
    // SAFETY: These are methods of a view and its window.
    unsafe {
        let window: Option<Retained<AnyObject>> = msg_send![&*view(layer)?, window];
        msg_send![&*window?, screen]
    }
}

/// How often a screen can refresh in a second.
fn refresh_rate(screen: &AnyObject) -> u32 {
    // SAFETY: This is a method of a screen.
    let rate: isize = unsafe { msg_send![screen, maximumFramesPerSecond] };
    (rate as u32).clamp(24, 240)
}

fn screen_colors(layer: &CAMetalLayer) -> Option<Retained<CGColorSpace>> {
    // SAFETY: These are methods of a screen and its colors.
    unsafe {
        let space: Option<Retained<AnyObject>> = msg_send![&*screen(layer)?, colorSpace];
        space.and_then(|space| {
            let space: *mut CGColorSpace = msg_send![&*space, CGColorSpace];
            Retained::retain(space)
        })
    }
}

/// Shows the waiting frame once the work is scheduled, without holding the main
/// thread for it. Metal tells so on a thread of its own, where a change of the
/// layer could be committed between two halves of what the main thread changes.
/// So that thread only asks the main run loop.
pub(super) fn show_when_scheduled(
    shown: &Arc<Mutex<Shown>>,
    number: u64,
    command_buffer: &ProtocolObject<dyn MTLCommandBuffer>,
) {
    let shown = Arc::downgrade(shown);
    let show: RcBlock<dyn Fn()> = RcBlock::new(move || {
        if let Some(shown) = shown.upgrade() {
            shown.lock().show_waiting(Some(number));
        }
    });
    let scheduled = RcBlock::new(move |_: NonNull<ProtocolObject<dyn MTLCommandBuffer>>| {
        on_main_run_loop(&show);
    });
    // SAFETY: Metal copies the block and calls it once.
    unsafe { command_buffer.addScheduledHandler(RcBlock::as_ptr(&scheduled)) };
}

/// How often in a row the GPU gave up the work of a frame.
#[derive(Default)]
pub(super) struct LostWork {
    in_a_row: Arc<std::sync::atomic::AtomicU32>,
    #[cfg(test)]
    pub(super) is_lost: Arc<AtomicBool>,
}

/// When the GPU gives up this frame, as when it is lost, no change of the window
/// may ever come to draw it again. So it is asked for its last scene once more,
/// but not for ever.
pub(super) fn present_again_after_lost_work(
    shown: &Arc<Mutex<Shown>>,
    present_again: &Arc<AtomicBool>,
    has_failed_work: &Arc<AtomicBool>,
    lost_work: &LostWork,
    command_buffer: &ProtocolObject<dyn MTLCommandBuffer>,
) {
    let shown = Arc::downgrade(shown);
    let draw: RcBlock<dyn Fn()> = RcBlock::new(move || {
        // As after a resize, the window is asked for a frame.
        let view = shown.upgrade().and_then(|shown| view(&shown.lock().parent));
        if let Some(view) = view {
            // SAFETY: This is a method of a view, called on the main thread.
            unsafe { msg_send![&*view, setNeedsDisplay: true] }
        }
    });
    let (present_again, has_failed_work) = (present_again.clone(), has_failed_work.clone());
    let in_a_row = lost_work.in_a_row.clone();
    #[cfg(test)]
    let is_lost = lost_work.is_lost.clone();
    let completed = RcBlock::new(
        move |command_buffer: NonNull<ProtocolObject<dyn MTLCommandBuffer>>| {
            // SAFETY: Metal passes the live command buffer.
            let has_failed =
                unsafe { command_buffer.as_ref() }.status() == MTLCommandBufferStatus::Error;
            #[cfg(test)]
            let has_failed = has_failed || is_lost.load(Relaxed);
            if !has_failed {
                in_a_row.store(0, Relaxed);
                return;
            }
            has_failed_work.store(true, Relaxed);
            if in_a_row.fetch_add(1, Relaxed) < MOST_LOST {
                present_again.store(true, Relaxed);
                on_main_run_loop(&draw);
            }
        },
    );
    // SAFETY: Metal copies the block and calls it once.
    unsafe { command_buffer.addCompletedHandler(RcBlock::as_ptr(&completed)) };
}

/// Runs the block on the main thread, in every mode a window is drawn in and
/// also within a block of the main queue.
fn on_main_run_loop(block: &RcBlock<dyn Fn()>) {
    // SAFETY: The run loop copies the block and calls it on the main thread. All
    // that the blocks here hold is a weak reference.
    unsafe {
        let main = CFRunLoopGetMain();
        CFRunLoopPerformBlock(main, kCFRunLoopCommonModes, block);
        CFRunLoopWakeUp(main);
    }
}
