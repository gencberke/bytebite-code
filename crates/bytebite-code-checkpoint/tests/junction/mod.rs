//! Junctions for Windows tests: a link to a folder that any user can make,
//! where a symbolic link needs a privilege.
use std::{
    fs::File,
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle},
    },
    path::Path,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{GENERIC_WRITE, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{
        CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, OPEN_EXISTING,
    },
    System::IO::DeviceIoControl,
};

const FSCTL_SET_REPARSE_POINT: u32 = 0x0009_00A4;
const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;

/// Make `link` a new junction to the absolute drive path `target`.
pub fn create(target: &Path, link: &Path) {
    let target = target.to_str().unwrap().replace('/', "\\");
    let substitute: Vec<u16> = format!(r"\??\{target}").encode_utf16().collect();
    let print: Vec<u16> = target.encode_utf16().collect();
    let names: Vec<u16> = [&substitute[..], &[0], &print[..], &[0]].concat();
    let mut data = Vec::new();
    data.extend_from_slice(&IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes());
    // Data length, a reserved field, then offset and length of each name.
    for field in [
        2 * (4 + names.len()),
        0,
        0,
        2 * substitute.len(),
        2 * (substitute.len() + 1),
        2 * print.len(),
    ] {
        data.extend_from_slice(&u16::try_from(field).unwrap().to_le_bytes());
    }
    data.extend(names.iter().flat_map(|unit| unit.to_le_bytes()));
    std::fs::create_dir(link).unwrap();
    let path: Vec<u16> = link.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: `path` is NUL-terminated and outlives the call.
    let handle = unsafe {
        CreateFileW(
            path.as_ptr(),
            GENERIC_WRITE,
            0,
            null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            null_mut(),
        )
    };
    assert_ne!(handle, INVALID_HANDLE_VALUE);
    // SAFETY: a new handle nothing else owns, closed when this drops.
    let folder = unsafe { File::from_raw_handle(handle) };
    let mut returned = 0;
    // SAFETY: the input buffer is readable for its length; no output buffer
    // or overlapped structure is used.
    let done = unsafe {
        DeviceIoControl(
            folder.as_raw_handle(),
            FSCTL_SET_REPARSE_POINT,
            data.as_ptr().cast(),
            data.len() as u32,
            null_mut(),
            0,
            &mut returned,
            null_mut(),
        )
    };
    assert_ne!(done, 0, "{}", std::io::Error::last_os_error());
}
