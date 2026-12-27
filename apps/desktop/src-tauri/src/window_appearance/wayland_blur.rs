//! Blurs the desktop behind the translucent window where the Wayland compositor offers
//! ext-background-effect-v1, as KWin does. GTK 3 has no call for it, so this speaks the
//! protocol on GTK's own connection, with a queue of its own. Main thread only.
use gtk::glib::translate::ToGlibPtr;
use gtk::prelude::{ObjectExt, WidgetExt};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tauri::{Manager, WebviewWindow};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum,
    backend::{Backend, ObjectId},
    delegate_noop,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_compositor::WlCompositor, wl_region::WlRegion, wl_registry::WlRegistry,
        wl_surface::WlSurface,
    },
};
use wayland_protocols::ext::background_effect::v1::client::{
    ext_background_effect_manager_v1::{self as manager, ExtBackgroundEffectManagerV1},
    ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1,
};

/// The compositor clips the region to the surface, so one size covers every window.
const EVERYWHERE: i32 = 1 << 16;

#[derive(Default)]
struct Capabilities {
    blur: bool,
}

struct Blur {
    connection: Connection,
    queue: EventQueue<Capabilities>,
    compositor: WlCompositor,
    manager: ExtBackgroundEffectManagerV1,
    effect: Option<ExtBackgroundEffectSurfaceV1>,
    wanted: bool,
}

/// The window's blur, or nothing when the desktop cannot draw one.
#[derive(Clone)]
pub struct WindowBlur(Option<Arc<Mutex<Blur>>>);

/// Whether the page may let more of the desktop through, since it arrives blurred.
#[tauri::command]
pub(crate) fn window_blurs_backdrop(blur: tauri::State<'_, WindowBlur>) -> bool {
    blur.0.is_some()
}

impl WindowBlur {
    /// Finds out what the compositor offers and keeps the blur on the window's surface, which
    /// GTK replaces each time it maps the window.
    pub fn attach(window: &WebviewWindow, wanted: bool) -> Self {
        let blur = window.gtk_window().ok().and_then(|native| {
            let blur = Arc::new(Mutex::new(Blur::connect(&native.display(), wanted)?));
            let mapped = blur.clone();
            native.connect_map(move |native| locked(&mapped).cover(native));
            if native.is_mapped() {
                locked(&blur).cover(&native);
            }
            Some(blur)
        });
        let blur = Self(blur);
        window.manage(blur.clone());
        blur
    }

    pub fn set(&self, window: &WebviewWindow, wanted: bool) {
        let Some(blur) = self.0.clone() else { return };
        let view = window.clone();
        let _ = window.run_on_main_thread(move || {
            let mut blur = locked(&blur);
            blur.wanted = wanted;
            if let Ok(native) = view.gtk_window()
                && native.is_mapped()
            {
                blur.cover(&native);
            }
        });
    }
}

fn locked(blur: &Mutex<Blur>) -> MutexGuard<'_, Blur> {
    blur.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Blur {
    // shortcut: capabilities are read once, so turning the desktop's blur off or on takes an app
    // restart to change the levels. Dispatch this queue from GLib if that proves confusing.
    fn connect(display: &gtk::gdk::Display, wanted: bool) -> Option<Self> {
        if display.type_().name() != "GdkWaylandDisplay" {
            return None;
        }
        let display: *mut gtk::gdk::ffi::GdkDisplay = display.to_glib_none().0;
        // SAFETY: the type name above proves this is GDK's Wayland display.
        let display =
            unsafe { gdk_wayland_sys::gdk_wayland_display_get_wl_display(display.cast()) };
        if display.is_null() {
            return None;
        }
        // SAFETY: GTK keeps its wl_display open for the life of the process.
        let backend = unsafe { Backend::from_foreign_display(display.cast()) };
        let connection = Connection::from_backend(backend);
        let (globals, mut queue) = registry_queue_init::<Capabilities>(&connection).ok()?;
        let handle = queue.handle();
        let manager = globals.bind(&handle, 1..=1, ()).ok()?;
        let compositor = globals.bind(&handle, 1..=1, ()).ok()?;
        let mut capabilities = Capabilities::default();
        queue.roundtrip(&mut capabilities).ok()?;
        capabilities.blur.then_some(Self {
            connection,
            queue,
            compositor,
            manager,
            effect: None,
            wanted,
        })
    }

    /// Puts the wanted state on the window's current surface. A surface takes one effect object.
    fn cover(&mut self, native: &gtk::ApplicationWindow) {
        if let Some(effect) = self.effect.take() {
            effect.destroy();
        }
        if self.wanted
            && let Some(surface) = self.surface(native)
        {
            let handle = self.queue.handle();
            let effect = self.manager.get_background_effect(&surface, &handle, ());
            let region = self.compositor.create_region(&handle, ());
            region.add(0, 0, EVERYWHERE, EVERYWHERE);
            effect.set_blur_region(Some(&region));
            region.destroy();
            self.effect = Some(effect);
        }
        let _ = self.connection.flush();
        // The change takes effect with the surface's next commit, which GTK makes when it draws.
        native.queue_draw();
    }

    fn surface(&self, native: &gtk::ApplicationWindow) -> Option<WlSurface> {
        let window = native.window()?;
        let window: *mut gtk::gdk::ffi::GdkWindow = window.to_glib_none().0;
        // SAFETY: a window on GDK's Wayland display is a GdkWaylandWindow.
        let surface = unsafe { gdk_wayland_sys::gdk_wayland_window_get_wl_surface(window.cast()) };
        if surface.is_null() {
            return None;
        }
        // SAFETY: GDK owns this live wl_surface; the proxy is used only before returning to GTK.
        let id = unsafe { ObjectId::from_ptr(WlSurface::interface(), surface.cast()) }.ok()?;
        WlSurface::from_id(&self.connection, id).ok()
    }
}

impl Dispatch<ExtBackgroundEffectManagerV1, ()> for Capabilities {
    fn event(
        state: &mut Self,
        _: &ExtBackgroundEffectManagerV1,
        event: manager::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let manager::Event::Capabilities { flags } = event {
            state.blur =
                matches!(flags, WEnum::Value(flags) if flags.contains(manager::Capability::Blur));
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Capabilities {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(Capabilities: WlCompositor);
delegate_noop!(Capabilities: WlRegion);
delegate_noop!(Capabilities: ExtBackgroundEffectSurfaceV1);
