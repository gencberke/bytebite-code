//! Windows denies MoveFileEx replacement while a read guard is open, even
//! with delete sharing. ReplaceFile moves the displaced file to a private
//! backup first, preserving its ACL on the replacement.
use super::{EntryRevision, Error, OpenWorkspace, pinned_folder};
use std::{
    ffi::OsStr,
    fs::{self, File},
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle},
    path::{Component, Path, PathBuf},
    ptr::null,
};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE, FILE_SHARE_READ,
    GetFileInformationByHandle, ReplaceFileW,
};

pub struct Replacement<'a> {
    _folder: &'a OpenWorkspace,
    path: PathBuf,
    original: File,
}

pub enum ReplacementError {
    Write,
    /// Keep this displaced file in the private staging directory for recovery.
    Recovery(String),
}

fn guard(path: &Path) -> Result<File, Error> {
    let file = File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|_| Error::Changed)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: file owns the handle and info is writable for the whole call.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0
        || info.nNumberOfLinks != 1
        || file
            .metadata()
            .map_err(|_| Error::Io)?
            .permissions()
            .readonly()
    {
        return Err(Error::Changed);
    }
    Ok(file)
}

impl OpenWorkspace {
    /// Deny active or new writers until publication. Bind the guard to the
    /// reviewed file under this pinned directory, never to an ancestor path.
    pub fn guard_replacement(
        &self,
        name: &OsStr,
        revision: EntryRevision,
    ) -> Result<Replacement<'_>, Error> {
        let relative = Path::new(name);
        let mut parts = relative.components();
        if parts.next() != Some(Component::Normal(name)) || parts.next().is_some() {
            return Err(Error::Restricted);
        }
        let path = self.path.join(relative);
        let original = guard(&path)?;
        let current = self.entry(relative, false)?;
        if current.revision != revision
            || pinned_folder::identity(&original).map_err(|_| Error::Io)?
                != pinned_folder::identity(&current.file).map_err(|_| Error::Io)?
        {
            return Err(Error::Changed);
        }
        Ok(Replacement {
            _folder: self,
            path,
            original,
        })
    }
}

impl Replacement<'_> {
    /// The caller owns the pinned private staging folder, outside the
    /// workspace and on the destination volume. Close the staged writer first.
    pub fn publish(self, staged: &Path) -> Result<(), ReplacementError> {
        let expected =
            pinned_folder::identity(&self.original).map_err(|_| ReplacementError::Write)?;
        let name = format!("{}.bak", uuid::Uuid::new_v4());
        let backup = staged.parent().ok_or(ReplacementError::Write)?.join(&name);
        let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
        let (target, replacement, previous) = (wide(&self.path), wide(staged), wide(&backup));
        // SAFETY: all strings are NUL-terminated and live for this call. No
        // ignore flags: Windows must carry forward ACLs and named streams.
        let ok = unsafe {
            ReplaceFileW(
                target.as_ptr(),
                replacement.as_ptr(),
                previous.as_ptr(),
                0,
                null(),
                null(),
            ) != 0
        };
        if !ok {
            return Err(if backup.try_exists().unwrap_or(true) {
                ReplacementError::Recovery(name)
            } else {
                ReplacementError::Write
            });
        }
        // Delete sharing admits a competing rename. Never erase a different
        // writer's file or blindly replay a replacement to roll it back.
        drop(self.original);
        if guard(&backup)
            .ok()
            .and_then(|file| pinned_folder::identity(&file).ok())
            != Some(expected)
            || fs::remove_file(&backup).is_err()
        {
            return Err(ReplacementError::Recovery(name));
        }
        Ok(())
    }
}
