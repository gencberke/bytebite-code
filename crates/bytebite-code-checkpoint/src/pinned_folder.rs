//! A folder held open so that the path it was opened by keeps naming it, and
//! what lies inside reached one name at a time (platform seam 8, "Pinned
//! workspace access", on Windows).
//!
//! [`PinnedFolder::open`] walks from the volume root one name at a time and
//! refuses any reparse point on the way, so a junction, symbolic link or mount
//! point in the path is never followed. Every folder of the walk is opened
//! without delete sharing: while the result lives nobody can rename, move,
//! delete or replace it or a folder above it, so its path names it.
//!
//! The pin does not reach inside. A folder inside can still be swapped for a
//! junction, and a relative open follows a junction in a middle component, so
//! [`open_entry`] opens exactly one name relative to an open folder and never
//! follows a reparse point; a caller walks one name at a time and checks the
//! identity of what it read again. Entries inside are opened with delete
//! sharing, so the entry itself can be saved, renamed or deleted during a
//! read and the caller's second look sees the change. But while an entry's
//! handle is open, no folder above it can be renamed or deleted: a caller
//! keeps an entry open only for the moment it reads it, never across a Git
//! command, and verifies by opening it again.
//!
//! Hold a pin for one operation only: while it lives the user cannot rename or
//! delete the folder or any parent.
use std::{
    ffi::{OsStr, OsString},
    fs::File,
    io::{self, Read},
    mem::{offset_of, size_of},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        io::{AsRawHandle, FromRawHandle},
    },
    path::{Component, Path, PathBuf, Prefix},
    ptr::{null, null_mut},
};
use windows_sys::{
    Wdk::{
        Foundation::OBJECT_ATTRIBUTES,
        Storage::FileSystem::{
            FILE_OPEN, FILE_OPEN_REPARSE_POINT, FILE_SYNCHRONOUS_IO_NONALERT, NtCreateFile,
        },
    },
    Win32::{
        Foundation::{
            ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_FILES, HANDLE, INVALID_HANDLE_VALUE, NTSTATUS,
            OBJ_CASE_INSENSITIVE, RtlNtStatusToDosError, STATUS_OBJECT_NAME_INVALID,
            STATUS_OBJECT_NAME_NOT_FOUND, STATUS_OBJECT_PATH_NOT_FOUND, UNICODE_STRING,
        },
        Storage::FileSystem::{
            CreateFileW, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
            FILE_ATTRIBUTE_TAG_INFO, FILE_BASIC_INFO, FILE_FLAG_BACKUP_SEMANTICS,
            FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_BOTH_DIR_INFO, FILE_ID_INFO,
            FILE_NAME_NORMALIZED, FILE_READ_ATTRIBUTES, FILE_READ_DATA, FILE_SHARE_DELETE,
            FILE_SHARE_READ, FILE_SHARE_WRITE, FileAttributeTagInfo, FileBasicInfo,
            FileIdBothDirectoryInfo, FileIdBothDirectoryRestartInfo, FileIdInfo, FileStandardInfo,
            GetDriveTypeW, GetFileInformationByHandleEx, GetFinalPathNameByHandleW, OPEN_EXISTING,
            SYNCHRONIZE, VOLUME_NAME_DOS,
        },
        System::{
            IO::{DeviceIoControl, IO_STATUS_BLOCK},
            Ioctl::FSCTL_GET_REPARSE_POINT,
        },
    },
};

/// Shared with every other opener except one that would rename, move or
/// delete: the folder and, while it is open, every folder above it stay put.
const PIN: u32 = FILE_SHARE_READ | FILE_SHARE_WRITE;
/// An entry inside the pinned folder blocks no writer, renamer or deleter.
const SHARE_ALL: u32 = PIN | FILE_SHARE_DELETE;
/// Read or list. Data access is what makes a handle count against another
/// opener's sharing; an attributes-only handle would pin nothing.
const READ: u32 = FILE_READ_DATA | FILE_READ_ATTRIBUTES | SYNCHRONIZE;
/// Look without taking part in sharing: never refused for being in use.
const LOOK: u32 = FILE_READ_ATTRIBUTES | SYNCHRONIZE;

/// The volume and the file on it: the same for one file or folder across
/// renames and different for any other. Opaque, since the numbers mean
/// nothing outside a comparison.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FileIdentity {
    volume: u64,
    file: [u8; 16],
}

impl FileIdentity {
    /// The identity as two numbers, for a record that compares it whole.
    pub(crate) fn numbers(self) -> [i128; 2] {
        [self.volume.into(), i128::from_le_bytes(self.file)]
    }
}

/// What an entry is, read without following it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EntryKind {
    Directory,
    File,
    /// A junction, symbolic link or mount point: it names another place.
    Link,
    /// Any other reparse point, such as a cloud placeholder or a socket.
    Other,
}

impl EntryKind {
    fn of(attributes: u32, reparse_tag: u32) -> Self {
        // The name-surrogate bit marks a tag whose data names another file.
        const NAME_SURROGATE: u32 = 0x2000_0000;
        if attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            if reparse_tag & NAME_SURROGATE != 0 {
                Self::Link
            } else {
                Self::Other
            }
        } else if attributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
            Self::Directory
        } else {
            Self::File
        }
    }
}

/// Why one name inside a folder could not be opened or read.
#[derive(Debug)]
pub(crate) enum OpenError {
    /// Nothing has this name.
    Missing,
    /// Not one plain name: empty, `.`, `..`, a path or a stream name.
    Refused,
    /// It is a link or another reparse point; the kind says which.
    Reparse(EntryKind),
    /// A folder where a file was asked for.
    IsDirectory,
    /// It changed while it was read.
    Changed,
    Io(io::Error),
}

impl From<io::Error> for OpenError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// The no-follow metadata of an open entry. A write, a rename over it or a
/// replacement changes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Stamp {
    pub identity: FileIdentity,
    pub size: u64,
    pub last_write: i64,
    pub change: i64,
    pub attributes: u32,
}

/// One child of a folder as its listing gives it, without opening it.
#[derive(Clone, Debug)]
pub(crate) struct FolderEntry {
    /// The name as it is spelled on disk.
    pub name: OsString,
    pub kind: EntryKind,
    pub size: u64,
    pub last_write: i64,
    pub change: i64,
    pub attributes: u32,
}

impl FolderEntry {
    /// Whether it is or names a folder: a plain folder, or a junction or
    /// another reparse point that Git for Windows would take for one.
    pub(crate) fn names_folder(&self) -> bool {
        self.attributes & FILE_ATTRIBUTE_DIRECTORY != 0
    }
}

/// A folder held open without delete sharing; see the module documentation.
#[derive(Debug)]
pub(crate) struct PinnedFolder(File);

impl PinnedFolder {
    /// Pin the folder at the absolute drive path `path`, walking from its
    /// volume root and refusing a reparse point at every step. A share path
    /// is refused: what pins a folder there was not measured.
    pub(crate) fn open(path: &Path) -> io::Result<Self> {
        let mut parts = path.components();
        let letter = match (parts.next(), parts.next()) {
            (Some(Component::Prefix(prefix)), Some(Component::RootDir)) => match prefix.kind() {
                Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => letter,
                _ => {
                    return Err(refused(
                        "A folder on a share or device path cannot be pinned",
                    ));
                }
            },
            _ => return Err(refused("A folder is pinned by its absolute drive path")),
        };
        let mut folder = volume_root(letter)?;
        for part in parts {
            let Component::Normal(name) = part else {
                return Err(refused("A pinned path names each folder plainly"));
            };
            folder = match open_relative(&folder, name, READ, PIN) {
                Ok((child, EntryKind::Directory)) => child,
                Ok((_, kind)) => {
                    return Err(refused(&format!(
                        "{} is not a plain folder ({kind:?})",
                        name.display()
                    )));
                }
                Err(OpenError::Io(error)) => return Err(error),
                Err(error) => return Err(io::Error::other(format!("{error:?}"))),
            };
        }
        Ok(Self(folder))
    }

    pub(crate) fn handle(&self) -> &File {
        &self.0
    }

    /// The handle, still pinning the folder for as long as it lives.
    pub(crate) fn into_handle(self) -> File {
        self.0
    }
}

fn refused(reason: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, reason)
}

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

/// The root folder of drive `letter`, which is never a reparse point. A
/// letter mapped to a share is refused like a share path.
fn volume_root(letter: u8) -> io::Result<File> {
    /// `DRIVE_REMOTE` of `GetDriveTypeW`.
    const REMOTE: u32 = 4;
    let drive = wide(OsStr::new(&format!(r"{}:\", char::from(letter))));
    // SAFETY: `drive` is NUL-terminated and outlives the call.
    if unsafe { GetDriveTypeW(drive.as_ptr()) } == REMOTE {
        return Err(refused(
            "A folder on a share or device path cannot be pinned",
        ));
    }
    let path = wide(OsStr::new(&format!(r"\\?\{}:\", char::from(letter))));
    // SAFETY: `path` is NUL-terminated and outlives the call; no security
    // attributes or template are passed, so the handle is not inheritable.
    let handle = unsafe {
        CreateFileW(
            path.as_ptr(),
            READ,
            SHARE_ALL,
            null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a new handle that nothing else owns.
    let root = unsafe { File::from_raw_handle(handle) };
    match kind(&root)? {
        EntryKind::Directory => Ok(root),
        kind => Err(refused(&format!(
            "The volume root is not a folder ({kind:?})"
        ))),
    }
}

/// `name` as one plain name inside a folder: not empty, `.` or `..`, and
/// without a separator, a stream colon or NUL, each of which the system
/// would read as more than a name.
fn plain_name(name: &OsStr) -> Result<Vec<u16>, OpenError> {
    let units: Vec<u16> = name.encode_wide().collect();
    let dot = u16::from(b'.');
    if units.is_empty()
        || units == [dot]
        || units == [dot, dot]
        || units
            .iter()
            .any(|unit| matches!(*unit, 0 | 0x2f | 0x3a | 0x5c))
    {
        return Err(OpenError::Refused);
    }
    Ok(units)
}

/// Open the one name `name` relative to `parent` without following it.
fn open_relative(
    parent: &File,
    name: &OsStr,
    access: u32,
    share: u32,
) -> Result<(File, EntryKind), OpenError> {
    let units = plain_name(name)?;
    let length = u16::try_from(units.len() * 2).map_err(|_| OpenError::Refused)?;
    let object_name = UNICODE_STRING {
        Length: length,
        MaximumLength: length,
        Buffer: units.as_ptr().cast_mut(),
    };
    let attributes = OBJECT_ATTRIBUTES {
        Length: size_of::<OBJECT_ATTRIBUTES>() as u32,
        RootDirectory: parent.as_raw_handle(),
        ObjectName: &object_name,
        // As Win32 opens names: without letter case.
        Attributes: OBJ_CASE_INSENSITIVE,
        SecurityDescriptor: null(),
        SecurityQualityOfService: null(),
    };
    let mut handle: HANDLE = null_mut();
    let mut status_block = IO_STATUS_BLOCK::default();
    // SAFETY: every pointer names a live, initialized value that outlives the
    // call; `units` backs `object_name`; `parent` is an open folder handle.
    let status: NTSTATUS = unsafe {
        NtCreateFile(
            &mut handle,
            access,
            &attributes,
            &mut status_block,
            null(),
            0,
            share,
            FILE_OPEN,
            FILE_OPEN_REPARSE_POINT | FILE_SYNCHRONOUS_IO_NONALERT,
            null(),
            0,
        )
    };
    if status < 0 {
        return Err(match status {
            STATUS_OBJECT_NAME_NOT_FOUND | STATUS_OBJECT_PATH_NOT_FOUND
            // A name no file can have, such as one with `*` or `?`.
            | STATUS_OBJECT_NAME_INVALID => OpenError::Missing,
            // SAFETY: a pure conversion of a status code.
            _ => OpenError::Io(io::Error::from_raw_os_error(unsafe {
                RtlNtStatusToDosError(status)
            } as i32)),
        });
    }
    // SAFETY: on success the handle is new and owned by nothing else.
    let file = unsafe { File::from_raw_handle(handle) };
    let kind = kind(&file)?;
    Ok((file, kind))
}

/// Open `name` inside `folder` for reading or listing, without following it
/// and without blocking anyone who writes, renames or deletes it.
pub(crate) fn open_entry(folder: &File, name: &OsStr) -> Result<(File, EntryKind), OpenError> {
    open_relative(folder, name, READ, SHARE_ALL)
}

/// Check DELETE access without deleting or following the entry. If another
/// opener denies delete sharing, Git could otherwise remove half a tree.
pub(crate) fn check_delete_access(folder: &File, name: &OsStr) -> Result<EntryKind, OpenError> {
    use windows_sys::Win32::Storage::FileSystem::DELETE;
    open_relative(folder, name, DELETE | LOOK, SHARE_ALL).map(|(_, kind)| kind)
}

/// Open the folder at `path` without following its last name; earlier names
/// are resolved as the system does. `exclusive` shares it with nobody, so the
/// open fails while anyone else has it open; otherwise it is shared with
/// every opener except one that would rename or delete it. Anything but a
/// plain folder is refused.
pub(crate) fn open_folder_at(path: &Path, exclusive: bool) -> io::Result<File> {
    let wide_path = wide(path.as_os_str());
    // SAFETY: `wide_path` is NUL-terminated and outlives the call; the
    // handle is not inheritable.
    let handle = unsafe {
        CreateFileW(
            wide_path.as_ptr(),
            READ,
            if exclusive { 0 } else { PIN },
            null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a new handle that nothing else owns.
    let folder = unsafe { File::from_raw_handle(handle) };
    match kind(&folder)? {
        EntryKind::Directory => Ok(folder),
        kind => Err(refused(&format!(
            "{} is not a plain folder ({kind:?})",
            path.display()
        ))),
    }
}

/// Whether `folder` holds an entry spelled `name` in any letter case.
pub(crate) fn has_entry(folder: &File, name: &OsStr) -> Result<bool, OpenError> {
    match open_relative(folder, name, LOOK, SHARE_ALL) {
        Ok(_) => Ok(true),
        Err(OpenError::Missing) => Ok(false),
        Err(error) => Err(error),
    }
}

/// The kind of the open entry `handle`.
pub(crate) fn kind(handle: &File) -> io::Result<EntryKind> {
    let mut tag = FILE_ATTRIBUTE_TAG_INFO::default();
    // SAFETY: `tag` is the layout this class writes, with its size.
    query(handle, FileAttributeTagInfo, &mut tag)?;
    Ok(EntryKind::of(tag.FileAttributes, tag.ReparseTag))
}

pub(crate) fn identity(handle: &File) -> io::Result<FileIdentity> {
    let mut id = FILE_ID_INFO::default();
    // SAFETY: `id` is the layout this class writes, with its size.
    query(handle, FileIdInfo, &mut id)?;
    Ok(FileIdentity {
        volume: id.VolumeSerialNumber,
        file: id.FileId.Identifier,
    })
}

/// FILE_STANDARD_INFO with its two BOOLEANs read as bytes.
#[repr(C)]
#[derive(Default)]
struct StandardInfo {
    allocation_size: i64,
    end_of_file: i64,
    links: u32,
    delete_pending: u8,
    directory: u8,
}

pub(crate) fn stamp(handle: &File) -> io::Result<Stamp> {
    let mut basic = FILE_BASIC_INFO::default();
    let mut standard = StandardInfo::default();
    // SAFETY: each value is the layout its class writes, with its size.
    query(handle, FileBasicInfo, &mut basic)?;
    query(handle, FileStandardInfo, &mut standard)?;
    Ok(Stamp {
        identity: identity(handle)?,
        size: u64::try_from(standard.end_of_file).unwrap_or_default(),
        last_write: basic.LastWriteTime,
        change: basic.ChangeTime,
        attributes: basic.FileAttributes,
    })
}

/// Fill `value` with the information `class` describes. Callers pair each
/// class with the structure it writes.
fn query<T>(handle: &File, class: i32, value: &mut T) -> io::Result<()> {
    // SAFETY: `value` is writable for its whole size, which is passed.
    let done = unsafe {
        GetFileInformationByHandleEx(
            handle.as_raw_handle(),
            class,
            (value as *mut T).cast(),
            size_of::<T>() as u32,
        )
    };
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// The whole regular file `name` inside `folder`, or `None` when it is
/// larger than `limit` bytes. Fails when it changed while read.
pub(crate) fn read_file(
    folder: &File,
    name: &OsStr,
    limit: usize,
) -> Result<Option<Vec<u8>>, OpenError> {
    let (mut file, kind) = open_entry(folder, name)?;
    match kind {
        EntryKind::File => {}
        EntryKind::Directory => return Err(OpenError::IsDirectory),
        kind => return Err(OpenError::Reparse(kind)),
    }
    let before = stamp(&file)?;
    if before.size > limit as u64 {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    (&mut file).take(limit as u64 + 1).read_to_end(&mut bytes)?;
    if stamp(&file)? != before || bytes.len() as u64 != before.size {
        return Err(OpenError::Changed);
    }
    Ok(Some(bytes))
}

/// What the open link `handle` names, read from the link itself without
/// following it: a junction's or symbolic link's target as written, with
/// every `\` as `/`, as Git records a link's target.
pub(crate) fn link_target(handle: &File) -> io::Result<Vec<u8>> {
    const MOUNT_POINT: u32 = 0xA000_0003;
    const SYMLINK: u32 = 0xA000_000C;
    /// A link the Windows Subsystem for Linux made: a version, then UTF-8.
    const LX_SYMLINK: u32 = 0xA000_001D;
    /// MAXIMUM_REPARSE_DATA_BUFFER_SIZE.
    const LARGEST: usize = 16 * 1024;
    let mut buffer = vec![0u8; LARGEST];
    let mut returned = 0;
    // SAFETY: the output buffer is writable for the length passed; there is
    // no input buffer or overlapped structure.
    let done = unsafe {
        DeviceIoControl(
            handle.as_raw_handle(),
            FSCTL_GET_REPARSE_POINT,
            null(),
            0,
            buffer.as_mut_ptr().cast(),
            LARGEST as u32,
            &mut returned,
            null_mut(),
        )
    };
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    buffer.truncate(returned as usize);
    let malformed = || io::Error::new(io::ErrorKind::InvalidData, "malformed link data");
    let field = |at: usize| -> io::Result<usize> {
        let bytes = buffer.get(at..at + 2).ok_or_else(malformed)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]).into())
    };
    let tag = u32::from_le_bytes(buffer.get(..4).ok_or_else(malformed)?.try_into().unwrap());
    // The header is eight bytes; a link's data then names where its two
    // names lie after its fixed fields.
    let names = match tag {
        MOUNT_POINT => 16,
        SYMLINK => 20,
        LX_SYMLINK => return buffer.get(12..).map(<[u8]>::to_vec).ok_or_else(malformed),
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                format!("a link of reparse tag {tag:#x} is not read"),
            ));
        }
    };
    let name = |offset: usize, length: usize| -> io::Result<String> {
        let start = names + offset;
        let bytes = buffer.get(start..start + length).ok_or_else(malformed)?;
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|unit| u16::from_le_bytes(*unit))
            .collect();
        String::from_utf16(&units).map_err(|_| malformed())
    };
    let substitute = name(field(8)?, field(10)?)?;
    let print = name(field(12)?, field(14)?)?;
    let target = if print.is_empty() {
        substitute
            .strip_prefix(r"\??\")
            .unwrap_or(&substitute)
            .to_owned()
    } else {
        print
    };
    Ok(target.replace('\\', "/").into_bytes())
}

/// The path of the open folder `folder`, in the plain spelling when that
/// names it. Only a pinned folder's path keeps naming it after this returns.
pub(crate) fn path_of(folder: &File) -> io::Result<PathBuf> {
    let mut buffer = vec![0u16; 512];
    loop {
        // SAFETY: the buffer is writable for the length passed.
        let length = unsafe {
            GetFinalPathNameByHandleW(
                folder.as_raw_handle(),
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                FILE_NAME_NORMALIZED | VOLUME_NAME_DOS,
            )
        } as usize;
        if length == 0 {
            return Err(io::Error::last_os_error());
        }
        // Too small: the length needed, with its NUL, came back instead.
        if length >= buffer.len() {
            buffer.resize(length, 0);
            continue;
        }
        buffer.truncate(length);
        return Ok(bytebite_code_contracts::path_spelling::plain(
            PathBuf::from(OsString::from_wide(&buffer)),
        ));
    }
}

/// The kind and identity of the entry at `path`, without following its
/// last name. Earlier names of the path are resolved as the system does.
pub(crate) fn status(path: &Path) -> io::Result<(EntryKind, FileIdentity)> {
    let path = wide(path.as_os_str());
    // SAFETY: `path` is NUL-terminated and outlives the call; the handle is
    // not inheritable.
    let handle = unsafe {
        CreateFileW(
            path.as_ptr(),
            LOOK,
            SHARE_ALL,
            null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a new handle that nothing else owns.
    let file = unsafe { File::from_raw_handle(handle) };
    Ok((kind(&file)?, identity(&file)?))
}

/// The children of `folder` in the order the file system lists them,
/// without `.` and `..`.
pub(crate) fn entries(folder: &File) -> FolderEntries<'_> {
    FolderEntries {
        folder,
        buffer: vec![0; 64 * 1024 / size_of::<u64>()],
        next: None,
        started: false,
        ended: false,
    }
}

pub(crate) struct FolderEntries<'a> {
    folder: &'a File,
    /// Eight-byte aligned, as the records in it are.
    buffer: Vec<u64>,
    /// Where the next record of the current batch starts.
    next: Option<usize>,
    started: bool,
    ended: bool,
}

impl FolderEntries<'_> {
    fn bytes(&self) -> &[u8] {
        // SAFETY: the bytes of an initialized `u64` buffer, borrowed with it.
        unsafe {
            std::slice::from_raw_parts(
                self.buffer.as_ptr().cast::<u8>(),
                self.buffer.len() * size_of::<u64>(),
            )
        }
    }

    /// Ask for the next batch; `false` at the end of the listing.
    fn fetch(&mut self) -> io::Result<bool> {
        let class = if self.started {
            FileIdBothDirectoryInfo
        } else {
            FileIdBothDirectoryRestartInfo
        };
        self.started = true;
        let size = (self.buffer.len() * size_of::<u64>()) as u32;
        // SAFETY: the buffer is writable for `size` bytes and aligned for the
        // records this class writes.
        let done = unsafe {
            GetFileInformationByHandleEx(
                self.folder.as_raw_handle(),
                class,
                self.buffer.as_mut_ptr().cast(),
                size,
            )
        };
        if done == 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() == Some(ERROR_NO_MORE_FILES as i32) {
                return Ok(false);
            }
            // FAT and exFAT list no `.` or `..` in a volume's root folder, so
            // an empty one answers its first query with "not found".
            if class == FileIdBothDirectoryRestartInfo
                && error.raw_os_error() == Some(ERROR_FILE_NOT_FOUND as i32)
            {
                return Ok(false);
            }
            return Err(error);
        }
        self.next = Some(0);
        Ok(true)
    }

    /// The record at `offset` and where the following one starts.
    fn record(&self, offset: usize) -> io::Result<(FolderEntry, Option<usize>)> {
        let bytes = self.bytes();
        let malformed = || io::Error::new(io::ErrorKind::InvalidData, "malformed folder listing");
        let read_u32 = |field: usize| -> io::Result<u32> {
            let at = offset + field;
            let value = bytes.get(at..at + 4).ok_or_else(malformed)?;
            Ok(u32::from_le_bytes(value.try_into().unwrap()))
        };
        let read_i64 = |field: usize| -> io::Result<i64> {
            let at = offset + field;
            let value = bytes.get(at..at + 8).ok_or_else(malformed)?;
            Ok(i64::from_le_bytes(value.try_into().unwrap()))
        };
        let following = read_u32(offset_of!(FILE_ID_BOTH_DIR_INFO, NextEntryOffset))? as usize;
        let name_length = read_u32(offset_of!(FILE_ID_BOTH_DIR_INFO, FileNameLength))? as usize;
        let name_start = offset + offset_of!(FILE_ID_BOTH_DIR_INFO, FileName);
        let name = bytes
            .get(name_start..name_start + name_length)
            .filter(|name| name.len() % 2 == 0)
            .ok_or_else(malformed)?;
        let name: Vec<u16> = name
            .as_chunks::<2>()
            .0
            .iter()
            .map(|unit| u16::from_le_bytes(*unit))
            .collect();
        let attributes = read_u32(offset_of!(FILE_ID_BOTH_DIR_INFO, FileAttributes))?;
        // A reparse point's listing record carries its tag in this field.
        let tag = read_u32(offset_of!(FILE_ID_BOTH_DIR_INFO, EaSize))?;
        let entry = FolderEntry {
            name: OsString::from_wide(&name),
            kind: EntryKind::of(attributes, tag),
            size: u64::try_from(read_i64(offset_of!(FILE_ID_BOTH_DIR_INFO, EndOfFile))?)
                .unwrap_or_default(),
            last_write: read_i64(offset_of!(FILE_ID_BOTH_DIR_INFO, LastWriteTime))?,
            change: read_i64(offset_of!(FILE_ID_BOTH_DIR_INFO, ChangeTime))?,
            attributes,
        };
        Ok((entry, (following != 0).then_some(offset + following)))
    }
}

impl Iterator for FolderEntries<'_> {
    type Item = io::Result<FolderEntry>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if self.ended {
                return None;
            }
            let Some(offset) = self.next else {
                match self.fetch() {
                    Ok(true) => continue,
                    Ok(false) => {
                        self.ended = true;
                        return None;
                    }
                    Err(error) => {
                        self.ended = true;
                        return Some(Err(error));
                    }
                }
            };
            match self.record(offset) {
                Ok((entry, following)) => {
                    self.next = following;
                    if entry.name == "." || entry.name == ".." {
                        continue;
                    }
                    return Some(Ok(entry));
                }
                Err(error) => {
                    self.ended = true;
                    return Some(Err(error));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder_junction;
    use std::fs;

    /// A temporary folder in its canonical spelling, removed with its
    /// junctions first.
    struct Sandbox {
        root: PathBuf,
        junctions: Vec<PathBuf>,
        _temp: tempfile::TempDir,
    }

    impl Sandbox {
        fn new() -> Self {
            let temp = tempfile::tempdir().unwrap();
            Self {
                root: bytebite_code_contracts::path_spelling::canonical(temp.path()).unwrap(),
                junctions: Vec::new(),
                _temp: temp,
            }
        }

        fn junction(&mut self, link: &Path, target: &Path) {
            folder_junction::create(link, target).unwrap();
            self.junctions.push(link.to_owned());
        }
    }

    impl Drop for Sandbox {
        fn drop(&mut self) {
            for link in self.junctions.iter().rev() {
                let _ = fs::remove_dir(link);
            }
        }
    }

    fn names(folder: &File) -> Vec<(String, EntryKind)> {
        let mut names: Vec<_> = entries(folder)
            .map(|entry| {
                let entry = entry.unwrap();
                (entry.name.into_string().unwrap(), entry.kind)
            })
            .collect();
        names.sort_by(|left, right| left.0.cmp(&right.0));
        names
    }

    #[test]
    fn a_pinned_folder_and_its_parent_cannot_be_renamed_until_released() {
        let sandbox = Sandbox::new();
        let parent = sandbox.root.join("parent");
        let folder = parent.join("folder");
        fs::create_dir_all(&folder).unwrap();
        let pinned = PinnedFolder::open(&folder).unwrap();
        for path in [&folder, &parent] {
            let error = fs::rename(path, sandbox.root.join("moved")).unwrap_err();
            assert!(
                matches!(error.raw_os_error(), Some(5 | 32)),
                "{} moved while pinned: {error}",
                path.display()
            );
        }
        assert!(fs::remove_dir(&folder).is_err());
        drop(pinned);
        fs::rename(&parent, sandbox.root.join("moved")).unwrap();
    }

    #[test]
    fn a_pinned_folder_keeps_its_identity_and_lists_its_children() {
        let sandbox = Sandbox::new();
        fs::create_dir(sandbox.root.join("inner")).unwrap();
        fs::write(sandbox.root.join("Main.rs"), "fn main() {}\n").unwrap();
        let pinned = PinnedFolder::open(&sandbox.root).unwrap();
        let again = PinnedFolder::open(&sandbox.root).unwrap();
        assert_eq!(
            identity(pinned.handle()).unwrap(),
            identity(again.handle()).unwrap()
        );
        let listed: Vec<_> = entries(pinned.handle()).map(Result::unwrap).collect();
        let file = listed.iter().find(|entry| entry.name == "Main.rs").unwrap();
        assert_eq!((file.kind, file.size), (EntryKind::File, 13));
        assert!(file.last_write > 0 && file.change > 0);
        assert_eq!(
            names(pinned.handle()),
            [
                ("Main.rs".into(), EntryKind::File),
                ("inner".into(), EntryKind::Directory)
            ]
        );
        assert_eq!(
            path_of(pinned.handle()).unwrap(),
            sandbox.root,
            "the plain spelling of the pinned folder"
        );
    }

    #[test]
    fn a_lookup_ignores_letter_case_and_the_listing_keeps_the_spelling_on_disk() {
        let sandbox = Sandbox::new();
        fs::write(sandbox.root.join("Main.rs"), "body").unwrap();
        let pinned = PinnedFolder::open(&sandbox.root).unwrap();
        let (exact, _) = open_entry(pinned.handle(), OsStr::new("Main.rs")).unwrap();
        let (other, kind) = open_entry(pinned.handle(), OsStr::new("MAIN.RS")).unwrap();
        assert_eq!(kind, EntryKind::File);
        assert_eq!(identity(&exact).unwrap(), identity(&other).unwrap());
        assert!(has_entry(pinned.handle(), OsStr::new("main.rs")).unwrap());
        assert_eq!(names(pinned.handle())[0].0, "Main.rs");
        // A differently spelled path still pins the same folder.
        let upper = PathBuf::from(sandbox.root.to_str().unwrap().to_uppercase());
        assert_eq!(
            identity(PinnedFolder::open(&upper).unwrap().handle()).unwrap(),
            identity(pinned.handle()).unwrap()
        );
    }

    #[test]
    fn a_name_that_is_more_than_one_plain_name_is_refused() {
        let sandbox = Sandbox::new();
        fs::create_dir(sandbox.root.join("inner")).unwrap();
        fs::write(sandbox.root.join("file"), "body").unwrap();
        let inner = PinnedFolder::open(&sandbox.root.join("inner")).unwrap();
        let outside = sandbox.root.to_str().unwrap().to_owned();
        for name in [
            "",
            ".",
            "..",
            r"..\file",
            "../file",
            r"\file",
            "C:",
            r"C:\Windows",
            outside.as_str(),
            "file:stream",
            "file::$DATA",
            "na\0me",
        ] {
            assert!(
                matches!(
                    open_entry(inner.handle(), OsStr::new(name)),
                    Err(OpenError::Refused)
                ),
                "{name:?}"
            );
        }
        assert!(matches!(
            open_entry(inner.handle(), OsStr::new("*")),
            Err(OpenError::Missing)
        ));
        for path in [r"relative\folder", r"C:relative", r"\\server\share\folder"] {
            assert!(PinnedFolder::open(Path::new(path)).is_err(), "{path}");
        }
        assert!(PinnedFolder::open(&sandbox.root.join("inner").join("..")).is_err());
    }

    #[test]
    fn a_junction_inside_is_listed_as_a_link_and_never_traversed() {
        let mut sandbox = Sandbox::new();
        let outside = sandbox.root.join("outside");
        let workspace = sandbox.root.join("workspace");
        fs::create_dir_all(&outside).unwrap();
        fs::create_dir_all(workspace.join("inner")).unwrap();
        fs::write(outside.join("secret"), "outside").unwrap();
        sandbox.junction(&workspace.join("escape"), &outside);
        sandbox.junction(&workspace.join("internal"), &workspace.join("inner"));
        let pinned = PinnedFolder::open(&workspace).unwrap();
        assert_eq!(
            names(pinned.handle()),
            [
                ("escape".into(), EntryKind::Link),
                ("inner".into(), EntryKind::Directory),
                ("internal".into(), EntryKind::Link),
            ]
        );
        let (link, kind) = open_entry(pinned.handle(), OsStr::new("escape")).unwrap();
        assert_eq!(kind, EntryKind::Link);
        // The link itself is open, not its target: nothing of `outside` shows.
        assert!(names(&link).is_empty());
        assert!(matches!(
            read_file(pinned.handle(), OsStr::new("escape"), 1024),
            Err(OpenError::Reparse(EntryKind::Link))
        ));
        // A path through a junction is not pinned, and one ending at one either.
        assert!(PinnedFolder::open(&workspace.join("escape")).is_err());
        assert!(PinnedFolder::open(&workspace.join("internal")).is_err());
        assert!(PinnedFolder::open(&workspace.join("escape").join("..")).is_err());
    }

    #[test]
    fn a_folder_swapped_for_a_junction_between_two_reads_is_detected() {
        let mut sandbox = Sandbox::new();
        let workspace = sandbox.root.join("workspace");
        let outside = sandbox.root.join("outside");
        fs::create_dir_all(workspace.join("inner")).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(workspace.join("inner").join("file"), "inside").unwrap();
        fs::write(outside.join("file"), "outside").unwrap();
        let pinned = PinnedFolder::open(&workspace).unwrap();
        let (inner, kind) = open_entry(pinned.handle(), OsStr::new("inner")).unwrap();
        assert_eq!(kind, EntryKind::Directory);
        let before = identity(&inner).unwrap();
        assert_eq!(
            read_file(&inner, OsStr::new("file"), 1024)
                .unwrap()
                .unwrap(),
            b"inside"
        );
        drop(inner);
        // The pin on the workspace does not keep a folder inside in place.
        fs::rename(workspace.join("inner"), workspace.join("moved")).unwrap();
        sandbox.junction(&workspace.join("inner"), &outside);
        match open_entry(pinned.handle(), OsStr::new("inner")) {
            Ok((swapped, kind)) => {
                assert_eq!(kind, EntryKind::Link);
                assert_ne!(identity(&swapped).unwrap(), before);
                assert!(names(&swapped).is_empty());
            }
            Err(error) => panic!("the swapped name should open as a link: {error:?}"),
        }
        assert!(PinnedFolder::open(&workspace.join("inner")).is_err());
    }

    #[test]
    fn an_entry_held_open_blocks_renaming_the_folders_above_it_until_closed() {
        let sandbox = Sandbox::new();
        fs::create_dir_all(sandbox.root.join("outer").join("inner")).unwrap();
        let pinned = PinnedFolder::open(&sandbox.root).unwrap();
        let (outer, _) = open_entry(pinned.handle(), OsStr::new("outer")).unwrap();
        let (inner, _) = open_entry(&outer, OsStr::new("inner")).unwrap();
        drop(outer);
        let outer = sandbox.root.join("outer");
        let error = fs::rename(&outer, sandbox.root.join("moved")).unwrap_err();
        assert!(matches!(error.raw_os_error(), Some(5 | 32)), "{error}");
        // The entry itself can be renamed under its open handle.
        fs::rename(outer.join("inner"), outer.join("renamed")).unwrap();
        drop(inner);
        fs::rename(&outer, sandbox.root.join("moved")).unwrap();
    }

    #[test]
    fn a_file_read_is_bounded_and_refuses_folders() {
        let sandbox = Sandbox::new();
        fs::write(sandbox.root.join("small"), "12345").unwrap();
        fs::create_dir(sandbox.root.join("folder")).unwrap();
        let pinned = PinnedFolder::open(&sandbox.root).unwrap();
        assert_eq!(
            read_file(pinned.handle(), OsStr::new("small"), 5)
                .unwrap()
                .unwrap(),
            b"12345"
        );
        assert_eq!(
            read_file(pinned.handle(), OsStr::new("small"), 4).unwrap(),
            None
        );
        assert!(matches!(
            read_file(pinned.handle(), OsStr::new("folder"), 5),
            Err(OpenError::IsDirectory)
        ));
        assert!(matches!(
            read_file(pinned.handle(), OsStr::new("absent"), 5),
            Err(OpenError::Missing)
        ));
    }

    #[test]
    fn a_path_longer_than_the_classic_limit_is_pinned_and_read() {
        let sandbox = Sandbox::new();
        let mut deep = sandbox.root.clone();
        while deep.as_os_str().len() < 300 {
            deep.push("a-rather-long-folder-name-for-the-limit");
        }
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join("file"), "deep").unwrap();
        assert!(deep.as_os_str().len() > 260);
        let pinned = PinnedFolder::open(&deep).unwrap();
        assert_eq!(names(pinned.handle()), [("file".into(), EntryKind::File)]);
        assert_eq!(
            read_file(pinned.handle(), OsStr::new("file"), 64)
                .unwrap()
                .unwrap(),
            b"deep"
        );
        assert_eq!(path_of(pinned.handle()).unwrap(), deep);
    }

    #[test]
    fn reserved_and_trailing_names_are_ordinary_names_inside_a_folder() {
        let sandbox = Sandbox::new();
        // Created through the verbatim spelling, which Win32 does not alter.
        let verbatim = PathBuf::from(format!(r"\\?\{}", sandbox.root.display()));
        for name in ["CON", "NUL", "trailing.", "space "] {
            fs::write(verbatim.join(name), name).unwrap();
        }
        let pinned = PinnedFolder::open(&sandbox.root).unwrap();
        let listed: Vec<_> = names(pinned.handle())
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert_eq!(listed, ["CON", "NUL", "space ", "trailing."]);
        for name in ["CON", "NUL", "trailing.", "space "] {
            assert_eq!(
                read_file(pinned.handle(), OsStr::new(name), 64)
                    .unwrap()
                    .unwrap(),
                name.as_bytes(),
                "{name:?}"
            );
        }
        // Win32 would strip these; a name inside a folder is taken literally.
        for name in ["trailing", "space", "con.txt"] {
            assert!(
                matches!(
                    open_entry(pinned.handle(), OsStr::new(name)),
                    Err(OpenError::Missing)
                ),
                "{name:?}"
            );
        }
    }

    #[test]
    fn a_stamp_changes_with_a_write_and_a_replacement() {
        let sandbox = Sandbox::new();
        let path = sandbox.root.join("file");
        fs::write(&path, "first").unwrap();
        // Two same-size writes can fall within one Windows clock tick.
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(2))
            .unwrap();
        let pinned = PinnedFolder::open(&sandbox.root).unwrap();
        let read = || {
            let (file, _) = open_entry(pinned.handle(), OsStr::new("file")).unwrap();
            stamp(&file).unwrap()
        };
        let first = read();
        assert_eq!(first, read());
        fs::write(&path, "other").unwrap();
        let written = read();
        assert_ne!(written, first);
        assert_eq!(written.identity, first.identity);
        fs::write(sandbox.root.join("replacement"), "other").unwrap();
        fs::rename(sandbox.root.join("replacement"), &path).unwrap();
        assert_ne!(read().identity, first.identity);
    }
}
