//! Which working files earlier Turn captures of a worktree compared byte for
//! byte with their indexed blob, so the next capture reads only the others.
//!
//! Git's own index cannot answer that: it calls a file clean after a filter
//! or a line-ending conversion, and trusts an edit made within the same
//! timestamp. A file is known here only after the capture read all of it and
//! found the blob's exact bytes. It stays known while its entire metadata is
//! unchanged, including the change time, which every write sets and no
//! program can set back. An edit in the same clock tick as the recorded
//! change would escape that, so a file that changed shortly before the
//! capture started is not recorded and is read again next time.
//!
//! The record lives beside the checkpoint store, not in memory. Losing it
//! costs one full read; a damaged one or one of another repository is ignored.
//! It is a row of blocks. A capture appends a block of the files it newly
//! read, and the whole record is written again only once most of it is out of
//! date, so one edited file does not cost a large worktree megabytes.
use crate::{GitRepository, working_file::Stamp};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::{self, Write},
    os::fd::AsFd,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const FOLDER: &str = "verified-files";
const EXTENSION: &str = "v2";
/// Worktrees whose record is kept, the latest used first.
const RECORDS: usize = 48;
/// Coarser than the timestamps of every file system in [`keeps_change_time`].
const SETTLED_SECONDS: i64 = 2;
const DIGEST: usize = 32;
/// Outdated files a record may hold besides one for each current file.
const SPARE: usize = 256;

pub(crate) struct VerifiedFiles {
    record: PathBuf,
    identity: Vec<u8>,
    /// Files last changed before this second can be recorded; `None` where
    /// the file system does not keep a change time to trust.
    settled: Option<i64>,
    device: i64,
    files: HashMap<Vec<u8>, Verified>,
    /// The files in the record on disk, outdated ones included; `None` when
    /// there is no record that can be extended.
    recorded: Option<usize>,
}

struct Verified {
    stamp: Stamp,
    oid: String,
    seen: bool,
    /// Not yet in the record on disk.
    new: bool,
}

impl VerifiedFiles {
    /// Opened before the capture inspects its first file.
    pub(crate) fn open(store: &Path, repository: &GitRepository) -> Self {
        let root = repository.root().as_os_str().as_bytes();
        let mut identity = root.to_vec();
        identity.extend(format!("\0{:?}", repository.identity.binding).into_bytes());
        let name: String = Sha256::digest(root)[..16]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let device = repository.identity.root_fd.metadata();
        let settled = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .filter(|_| keeps_change_time(&repository.identity.root_fd))
            .map(|now| now.as_secs() as i64 - SETTLED_SECONDS);
        let mut result = Self {
            record: store.join(FOLDER).join(name).with_extension(EXTENSION),
            identity,
            settled: settled.filter(|_| device.is_ok()),
            device: device.map_or(0, |device| device.dev() as i64),
            files: HashMap::new(),
            recorded: None,
        };
        if result.settled.is_some()
            && let Ok(bytes) = fs::read(&result.record)
        {
            let (files, recorded) = decode(&bytes, &result.identity);
            result.files = files;
            result.recorded = recorded;
        }
        result
    }

    /// Whether the file at `path` is known to hold exactly the blob `oid`.
    pub(crate) fn holds(&mut self, path: &[u8], oid: &str, stamp: &Stamp) -> bool {
        self.files
            .get_mut(path)
            .filter(|known| known.oid == oid && known.stamp == *stamp)
            .map(|known| known.seen = true)
            .is_some()
    }

    /// The file at `path` was read in full after `stamp` was taken, and holds
    /// the bytes of `oid`. Any write since the capture began left a later
    /// change time, so an unchanged stamp later proves unchanged bytes.
    pub(crate) fn add(&mut self, path: &[u8], oid: &str, stamp: &Stamp) {
        if stamp.device() != self.device
            || self
                .settled
                .is_none_or(|settled| stamp.changed_seconds() >= settled)
        {
            return;
        }
        self.files.insert(
            path.to_vec(),
            Verified {
                stamp: stamp.clone(),
                oid: oid.to_owned(),
                seen: true,
                new: true,
            },
        );
    }

    /// Keep the record for the next capture. After an incomplete capture it
    /// also keeps files this one never reached, so a worktree too large for
    /// one capture's limits is finished by the following ones.
    pub(crate) fn save(mut self, complete: bool) {
        if complete {
            self.files.retain(|_, file| file.seen);
        }
        let new = self.files.values().filter(|file| file.new).count();
        let extended = self
            .recorded
            .is_some_and(|recorded| recorded + new <= self.files.len() * 2 + SPARE);
        // Without the record the next capture reads the files again.
        let _ = match self.recorded {
            Some(_) if extended && new > 0 => self.append(),
            Some(_) if !extended => self.write(),
            None if !self.files.is_empty() => self.write(),
            _ => Ok(()),
        };
    }

    /// In one write, so a capture of the same worktree that ends at the same
    /// time leaves whole blocks. A torn block fails its digest.
    fn append(&self) -> io::Result<()> {
        let new = self.files.iter().filter(|(_, file)| file.new);
        fs::OpenOptions::new()
            .append(true)
            .open(&self.record)?
            .write_all(&block(new, &self.identity))
    }

    fn write(&self) -> io::Result<()> {
        let folder = self.record.parent().expect("a record has a folder");
        fs::create_dir_all(folder)?;
        let mut file = tempfile::NamedTempFile::new_in(folder)?;
        file.write_all(&block(self.files.iter(), &self.identity))?;
        file.persist(&self.record)?;
        Ok(())
    }
}

/// Remove what a dead owner left half written and the least recently written
/// records beyond [`RECORDS`]. Called while the store's lease is held.
pub(crate) fn sweep(store: &Path) {
    let Ok(entries) = fs::read_dir(store.join(FOLDER)) else {
        return;
    };
    let mut records: Vec<_> = entries
        .flatten()
        .map(|entry| {
            let path = entry.path();
            let written = path
                .extension()
                .is_some_and(|extension| extension == EXTENSION)
                .then(|| entry.metadata().and_then(|file| file.modified()).ok())
                .flatten();
            (written, path)
        })
        .collect();
    records.sort_by_key(|record| std::cmp::Reverse(record.0));
    for (position, (written, path)) in records.into_iter().enumerate() {
        if written.is_none() || position >= RECORDS {
            let _ = fs::remove_file(path);
        }
    }
}

/// Whether the folder's file system records every change of a file at the
/// time it happens. Network and FAT file systems may not, so there every
/// capture reads every file.
#[cfg(target_os = "macos")]
pub(crate) fn keeps_change_time(folder: &impl AsFd) -> bool {
    rustix::fs::fstatfs(folder).is_ok_and(|system| {
        let name: Vec<u8> = system
            .f_fstypename
            .iter()
            .map(|&byte| byte as u8)
            .take_while(|byte| *byte != 0)
            .collect();
        matches!(name.as_slice(), b"apfs" | b"hfs")
    })
}

#[cfg(target_os = "linux")]
pub(crate) fn keeps_change_time(folder: &impl AsFd) -> bool {
    const EXT: u64 = 0xef53;
    const XFS: u64 = 0x5846_5342;
    const BTRFS: u64 = 0x9123_683e;
    const F2FS: u64 = 0xf2f5_2010;
    const ZFS: u64 = 0x2fc1_2fc1;
    const BCACHEFS: u64 = 0xca45_1a4e;
    const TMPFS: u64 = 0x0102_1994;
    rustix::fs::fstatfs(folder).is_ok_and(|system| {
        // The kernel's type is signed or 32 bits wide on some targets.
        matches!(
            system.f_type as u64 & 0xffff_ffff,
            EXT | XFS | BTRFS | F2FS | ZFS | BCACHEFS | TMPFS
        )
    })
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub(crate) fn keeps_change_time(_folder: &impl AsFd) -> bool {
    false
}

fn put(bytes: &mut Vec<u8>, part: &[u8]) {
    bytes.extend_from_slice(&(part.len() as u32).to_le_bytes());
    bytes.extend_from_slice(part);
}

/// The length and digest of a body, then the body: the identity and `files`.
fn block<'a>(files: impl Iterator<Item = (&'a Vec<u8>, &'a Verified)>, identity: &[u8]) -> Vec<u8> {
    const HEADER: usize = size_of::<u64>() + DIGEST;
    let mut bytes = vec![0; HEADER];
    put(&mut bytes, identity);
    for (path, file) in files {
        put(&mut bytes, path);
        put(&mut bytes, file.oid.as_bytes());
        for field in file.stamp.fields() {
            bytes.extend_from_slice(&field.to_le_bytes());
        }
    }
    let (header, body) = bytes.split_at_mut(HEADER);
    let (length, digest) = header.split_at_mut(size_of::<u64>());
    length.copy_from_slice(&(body.len() as u64).to_le_bytes());
    digest.copy_from_slice(&Sha256::digest(&*body));
    bytes
}

fn take<'a>(bytes: &mut &'a [u8]) -> Option<&'a [u8]> {
    let (length, rest) = bytes.split_first_chunk::<4>()?;
    let (part, rest) = rest.split_at_checked(u32::from_le_bytes(*length) as usize)?;
    *bytes = rest;
    Some(part)
}

/// The files of every whole block, a later one replacing an earlier one, and
/// how many the blocks hold together. After a damaged block or one of another
/// repository nothing more is read, and the record is not to be extended.
fn decode(mut bytes: &[u8], identity: &[u8]) -> (HashMap<Vec<u8>, Verified>, Option<usize>) {
    let mut files = HashMap::new();
    let mut recorded = 0;
    while !bytes.is_empty() {
        let Some(count) = decode_block(&mut bytes, identity, &mut files) else {
            return (files, None);
        };
        recorded += count;
    }
    (files, Some(recorded))
}

fn decode_block(
    bytes: &mut &[u8],
    identity: &[u8],
    files: &mut HashMap<Vec<u8>, Verified>,
) -> Option<usize> {
    let (length, rest) = bytes.split_first_chunk::<8>()?;
    let (digest, rest) = rest.split_first_chunk::<DIGEST>()?;
    let length = usize::try_from(u64::from_le_bytes(*length)).ok()?;
    let (mut body, rest) = rest.split_at_checked(length)?;
    if Sha256::digest(body).as_slice() != digest || take(&mut body)? != identity {
        return None;
    }
    *bytes = rest;
    let mut count = 0;
    while !body.is_empty() {
        let path = take(&mut body)?.to_vec();
        let oid = std::str::from_utf8(take(&mut body)?).ok()?.to_owned();
        let mut fields = [0; 8];
        for field in &mut fields {
            let (value, rest) = body.split_first_chunk::<8>()?;
            *field = i64::from_le_bytes(*value);
            body = rest;
        }
        count += 1;
        files.insert(
            path,
            Verified {
                stamp: Stamp::from_fields(fields),
                oid,
                seen: false,
                new: false,
            },
        );
    }
    Some(count)
}
