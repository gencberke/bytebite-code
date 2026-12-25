//! Windows 11 offers Snap layouts for a native Maximize hit. Tauri still owns
//! the resize border and the webview still owns keyboard activation.
use std::cell::{Cell, RefCell};
use tauri::{Emitter, WebviewWindow};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{ScreenToClient, ValidateRect},
    UI::{
        HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
        Input::KeyboardAndMouse::{
            ReleaseCapture, SetCapture, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent,
        },
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

/// CSS pixels relative to the top right of the client area. Recompute the
/// physical edges during sizing, even before the webview has painted again.
#[derive(Clone, Copy, serde::Deserialize)]
pub(crate) struct Bounds {
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
}

// Only the main window installs this subclass. Both registration and input
// run on its UI thread. Never hold a borrow across a reentrant Win32 call.
thread_local! {
    static BUTTON: Cell<HWND> = const { Cell::new(std::ptr::null_mut()) };
    static TARGET: RefCell<Option<(WebviewWindow, Bounds)>> = const { RefCell::new(None) };
    static DOWN: Cell<bool> = const { Cell::new(false) };
    static STATE: Cell<Option<&'static str>> = const { Cell::new(None) };
}

#[tauri::command]
pub(crate) fn set_maximize_target(window: WebviewWindow, bounds: Bounds) -> Result<(), String> {
    if window.label() != "main" {
        return Err("Only the main window has a caption.".into());
    }
    // Reject inverted or out-of-range coordinates before doing Win32 arithmetic.
    if !(-32768.0..0.0).contains(&bounds.left)
        || !(bounds.left..=0.0).contains(&bounds.right)
        || !(0.0..32768.0).contains(&bounds.top)
        || !(bounds.top..32768.0).contains(&bounds.bottom)
    {
        return Err("Invalid caption bounds.".into());
    }
    let main = window.clone();
    window
        .run_on_main_thread(move || {
            let Ok(hwnd) = main.hwnd() else { return };
            // SAFETY: the main thread owns both windows. The child is destroyed
            // with its parent, and neither subclass stores borrowed pointers.
            unsafe {
                if BUTTON.get().is_null() {
                    // WebView2 owns input over the client area. Give just the
                    // measured button to a child that never paints over the page.
                    let child = CreateWindowExW(
                        WS_EX_TRANSPARENT,
                        windows_sys::w!("STATIC"),
                        std::ptr::null(),
                        WS_CHILD,
                        0,
                        0,
                        0,
                        0,
                        hwnd.0,
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null(),
                    );
                    if child.is_null() {
                        return;
                    }
                    if SetWindowSubclass(child, Some(caption), 0, 0) == 0
                        || SetWindowSubclass(hwnd.0, Some(frame), 0, 0) == 0
                    {
                        DestroyWindow(child);
                        return;
                    }
                    BUTTON.set(child);
                }
                TARGET.replace(Some((main, bounds)));
                position(hwnd.0);
            }
        })
        .map_err(|error| error.to_string())
}

fn position(hwnd: HWND) {
    let Some(bounds) = TARGET.with_borrow(|t| t.as_ref().map(|(_, b)| *b)) else {
        return;
    };
    let mut client = RECT::default();
    // SAFETY: called with the live parent on its UI thread.
    unsafe {
        if GetClientRect(hwnd, &mut client) == 0 || client.right == 0 {
            return;
        }
        let dpi = GetDpiForWindow(hwnd);
        let px = |value: f64| (value * f64::from(dpi) / 96.).round() as i32;
        let border = if IsZoomed(hwnd) != 0 {
            0
        } else {
            GetSystemMetricsForDpi(SM_CYFRAME, dpi)
        };
        let top = px(bounds.top).max(border);
        SetWindowPos(
            BUTTON.get(),
            HWND_TOP,
            client.right + px(bounds.left),
            top,
            px(bounds.right) - px(bounds.left),
            px(bounds.bottom) - top,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
}

unsafe extern "system" fn frame(
    hwnd: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    // SAFETY: forward to Tauri first so its resize borders keep priority.
    unsafe {
        if message == WM_NCDESTROY {
            RemoveWindowSubclass(hwnd, Some(frame), id);
        }
        let result = DefSubclassProc(hwnd, message, w, l);
        match message {
            WM_SIZE | WM_DPICHANGED => position(hwnd),
            WM_NCHITTEST if result == HTCLIENT as isize => {
                let mut p = point(l);
                if ScreenToClient(BUTTON.get(), &mut p) != 0 && hit(BUTTON.get(), p) {
                    return HTMAXBUTTON as isize;
                }
            }
            _ => {}
        }
        result
    }
}

fn point(l: LPARAM) -> POINT {
    POINT {
        x: l as i16 as i32,
        y: (l >> 16) as i16 as i32,
    }
}

fn hit(hwnd: HWND, p: POINT) -> bool {
    let mut client = RECT::default();
    // SAFETY: the button is live for the duration of this hit test.
    unsafe {
        GetClientRect(hwnd, &mut client) != 0
            && p.x >= 0
            && p.x < client.right
            && p.y >= 0
            && p.y < client.bottom
    }
}

fn paint(state: Option<&'static str>) {
    if STATE.replace(state) != state
        && let Some(window) = TARGET.with_borrow(|target| target.as_ref().map(|(w, _)| w.clone()))
    {
        let _ = window.emit("maximize-state", state);
    }
}

unsafe extern "system" fn caption(
    hwnd: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    // SAFETY: the system calls this on the HWND's thread. All pointer arguments
    // are local buffers. Messages we don't consume continue down the chain.
    unsafe {
        match message {
            WM_PAINT => {
                ValidateRect(hwnd, std::ptr::null());
                return 0;
            }
            WM_ERASEBKGND => return 1,
            WM_NCHITTEST => return HTMAXBUTTON as isize,
            WM_NCMOUSEMOVE if w == HTMAXBUTTON as usize && !DOWN.get() => {
                TrackMouseEvent(&mut TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_NONCLIENT | TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                });
                paint(Some("hover"));
            }
            WM_NCMOUSELEAVE | WM_NCMOUSEMOVE if !DOWN.get() => paint(None),
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if w == HTMAXBUTTON as usize => {
                SetCapture(hwnd);
                DOWN.set(true);
                paint(Some("pressed"));
                return 0;
            }
            WM_MOUSEMOVE if DOWN.get() => {
                paint(hit(hwnd, point(l)).then_some("pressed"));
                return 0;
            }
            WM_LBUTTONUP if DOWN.replace(false) => {
                ReleaseCapture();
                paint(None);
                if hit(hwnd, point(l)) {
                    let parent = GetParent(hwnd);
                    let action = if IsZoomed(parent) != 0 {
                        SC_RESTORE
                    } else {
                        SC_MAXIMIZE
                    };
                    PostMessageW(parent, WM_SYSCOMMAND, action as usize, 0);
                }
                return 0;
            }
            WM_CAPTURECHANGED | WM_CANCELMODE if DOWN.replace(false) => paint(None),
            WM_NCDESTROY => {
                RemoveWindowSubclass(hwnd, Some(caption), id);
                BUTTON.set(std::ptr::null_mut());
                TARGET.take();
                STATE.set(None);
                DOWN.set(false);
            }
            _ => {}
        }
        DefSubclassProc(hwnd, message, w, l)
    }
}
