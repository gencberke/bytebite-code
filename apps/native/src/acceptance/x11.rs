//! Focus and capture only our mapped GPUI window on a verified private Xvfb.
//! No display discovery, second X connection, or desktop capture.
use anyhow::{Context, Result, bail, ensure};
use gpui::Window;
use image::RgbaImage;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use serde_json::{Value, json};
use std::{
    env, fs, io,
    os::{
        fd::AsRawFd,
        unix::{ffi::OsStrExt, fs::MetadataExt},
    },
    path::PathBuf,
};
use x11rb::{
    connection::Connection,
    protocol::xproto::{ConnectionExt, ImageFormat, ImageOrder, InputFocus, MapState},
    xcb_ffi::XCBConnection,
};

fn verify_server(connection: &XCBConnection) -> Result<libc::pid_t> {
    let requested: libc::pid_t = env::var("BYTEBITE_CODE_DRIVER_XVFB_PID")
        .context("capture requires an explicit private Xvfb PID")?
        .parse()?;
    ensure!(requested > 1, "invalid Xvfb PID");
    let mut peer = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut len = size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: the live connection owns the socket. Both output pointers refer
    // to writable stack values of the sizes required by SO_PEERCRED.
    let result = unsafe {
        libc::getsockopt(
            connection.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&raw mut peer).cast(),
            &raw mut len,
        )
    };
    if result != 0 {
        return Err(io::Error::last_os_error().into());
    }
    // SAFETY: geteuid has no preconditions.
    let uid = unsafe { libc::geteuid() };
    ensure!(
        len as usize == size_of::<libc::ucred>() && peer.pid == requested && peer.uid == uid,
        "GPUI is not connected to the requested local Xvfb"
    );
    let process = PathBuf::from(format!("/proc/{requested}"));
    ensure!(
        fs::read_link(process.join("exe"))?.file_name() == Some("Xvfb".as_ref()),
        "display server is not Xvfb"
    );

    let authority = PathBuf::from(env::var_os("XAUTHORITY").context("missing private Xauthority")?);
    let meta = authority.symlink_metadata()?;
    ensure!(
        authority.is_absolute()
            && authority
                .canonicalize()?
                .starts_with(env::temp_dir().canonicalize()?)
            && meta.is_file()
            && meta.uid() == uid
            && meta.len() > 0
            && meta.mode() & 0o077 == 0,
        "expected private temporary Xauthority"
    );
    let command = fs::read(process.join("cmdline"))?;
    let args: Vec<_> = command.split(|b| *b == 0).collect();
    ensure!(
        args.windows(2)
            .any(|a| a[0] == b"-nolisten" && a[1] == b"tcp")
            && args
                .windows(2)
                .any(|a| a[0] == b"-auth" && a[1] == authority.as_os_str().as_bytes())
            && !args.iter().any(|s| *s == b"-ac" || *s == b"-listen"),
        "Xvfb must use private -auth and -nolisten tcp"
    );
    Ok(requested)
}

fn with_window<T>(
    window: &Window,
    run: impl FnOnce(&XCBConnection, u32, libc::pid_t) -> Result<T>,
) -> Result<T> {
    let display = window
        .display_handle()
        .ok()
        .context("missing display handle")?;
    let handle = HasWindowHandle::window_handle(window)
        .ok()
        .context("missing window handle")?;
    let (RawDisplayHandle::Xcb(display), RawWindowHandle::Xcb(handle)) =
        (display.as_raw(), handle.as_raw())
    else {
        bail!("capture requires GPUI on private Xvfb")
    };
    let ptr = display.connection.context("missing GPUI XCB connection")?;
    // SAFETY: GPUI exposes its live xcb_connection_t through the borrowed
    // display handle. This wrapper is local to this synchronous window borrow
    // and never disconnects the underlying connection (should_drop = false).
    let connection = unsafe { XCBConnection::from_raw_xcb_connection(ptr.as_ptr(), false)? };
    let pid = verify_server(&connection)?;
    let xid = handle.window.get();
    let setup = connection.setup();
    ensure!(
        xid & !setup.resource_id_mask == setup.resource_id_base
            && setup.roots.iter().all(|screen| screen.root != xid),
        "not a GPUI client window"
    );
    run(&connection, xid, pid)
}

// Xvfb has no window manager to grant GPUI's activation request. Use the
// normal X focus event so editor focus and blur follow the production path.
pub(super) fn focus(window: &Window) -> Result<()> {
    with_window(window, |connection, xid, _| {
        ensure!(
            connection.get_window_attributes(xid)?.reply()?.map_state == MapState::VIEWABLE,
            "test window is not mapped"
        );
        connection
            .set_input_focus(InputFocus::PARENT, xid, x11rb::CURRENT_TIME)?
            .check()?;
        ensure!(
            connection.get_input_focus()?.reply()?.focus == xid,
            "Xvfb did not focus the test window"
        );
        Ok(())
    })
}

pub(super) fn capture(window: &Window) -> Result<(RgbaImage, Value)> {
    with_window(window, |connection, xid, pid| {
        capture_frame(window, connection, xid, pid)
    })
}

fn capture_frame(
    window: &Window,
    connection: &XCBConnection,
    xid: u32,
    pid: libc::pid_t,
) -> Result<(RgbaImage, Value)> {
    let setup = connection.setup();
    let tree = connection.query_tree(xid)?.reply()?;
    ensure!(
        tree.children.is_empty(),
        "refusing to include child windows"
    );
    let attr = connection.get_window_attributes(xid)?.reply()?;
    let geometry = connection.get_geometry(xid)?.reply()?;
    let (width, height) = (geometry.width, geometry.height);
    let size = window
        .viewport_size()
        .to_device_pixels(window.scale_factor());
    ensure!(
        attr.map_state == MapState::VIEWABLE
            && (1..=4096).contains(&width)
            && (1..=3072).contains(&height)
            && size.width.0 == i32::from(width)
            && size.height.0 == i32::from(height),
        "Xvfb window does not match the GPUI viewport"
    );
    ensure!(
        matches!(geometry.depth, 24 | 32)
            && setup.image_byte_order == ImageOrder::LSB_FIRST
            && setup
                .pixmap_formats
                .iter()
                .any(|f| f.depth == geometry.depth && f.bits_per_pixel == 32)
            && setup
                .roots
                .iter()
                .filter(|s| s.root == geometry.root)
                .flat_map(|s| &s.allowed_depths)
                .filter(|d| d.depth == geometry.depth)
                .flat_map(|d| &d.visuals)
                .any(|v| v.visual_id == attr.visual
                    && (v.red_mask, v.green_mask, v.blue_mask) == (0xff0000, 0xff00, 0xff)),
        "unsupported Xvfb visual"
    );
    let mut reply = connection
        .get_image(ImageFormat::Z_PIXMAP, xid, 0, 0, width, height, u32::MAX)?
        .reply()?;
    ensure!(
        reply.visual == attr.visual
            && reply.depth == geometry.depth
            && reply.data.len() == usize::from(width) * usize::from(height) * 4,
        "unexpected Xvfb frame"
    );
    for pixel in reply.data.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        pixel[3] = 255;
    }
    let image = RgbaImage::from_raw(width.into(), height.into(), reply.data)
        .context("invalid frame size")?;
    Ok((
        image,
        json!({"source":"xvfb","pid":pid,"window":xid,"width":width,"height":height}),
    ))
}
