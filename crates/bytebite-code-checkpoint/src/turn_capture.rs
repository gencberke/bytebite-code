//! Build a Turn tree by updating the private copy of the workspace index.
#[cfg(unix)]
use crate::workspace_scan;
use crate::{
    CheckpointError, GitRepository, IgnoredFiles, Result, capture,
    git_process::{self, Location},
    path_spelling::PathSpellings,
    turn_budget, turn_checkpoint,
    verified_files::VerifiedFiles,
    working_file::Stamp,
    workspace,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};

const TRACKED_LIMIT: usize = 24_000;
const CHANGED_LIMIT: usize = 4096;
const BLOB_BATCH_BYTES: usize = 3 * 1024 * 1024;
// Bound raw comparisons independently of the 64 MiB file/index budget.
// Each batch still holds at most 3 MiB of uncompressed contents.
const TOTAL_BLOB_BYTES: usize = 128 * 1024 * 1024;
const BLOB_BATCH_ENTRIES: usize = 4096;
/// Up to this many files, together within a batch's bytes, are hashed without
/// reading their blobs first: the object id alone tells an equal file, and
/// that saves two of the few Git processes a usual capture starts.
const HASHED_ENTRIES: usize = 64;

struct Tracked<'a> {
    path: &'a [u8],
    physical: Vec<u8>,
    present: bool,
    mode: u32,
    oid: &'a str,
    /// The file's metadata before the capture read it, where it is known.
    stamp: Option<Stamp>,
}

fn invalid_index() -> CheckpointError {
    CheckpointError::Invalid("Invalid Git index entry for Turn checkpoint".into())
}

fn invalid_blob() -> CheckpointError {
    CheckpointError::Invalid("Invalid Git blob batch for Turn checkpoint".into())
}

pub(crate) fn capture(
    repository: &GitRepository,
    ignored: IgnoredFiles,
    directory: &Path,
    index: &Path,
    stages: &[u8],
    verified: &mut VerifiedFiles,
) -> Result<String> {
    repository.identity.verify()?;
    if stages.iter().filter(|byte| **byte == 0).count() > TRACKED_LIMIT {
        return Err(turn_budget::limit("tracked path"));
    }
    let mut spellings = PathSpellings::new(repository);
    let mut tracked = Vec::new();
    for record in stages
        .split(|byte| *byte == 0)
        .filter(|row| !row.is_empty())
    {
        turn_budget::visit()?;
        let split = record
            .iter()
            .position(|&byte| byte == b'\t')
            .ok_or_else(invalid_index)?;
        let header = std::str::from_utf8(&record[..split]).map_err(|_| invalid_index())?;
        let (mode, rest) = header.split_once(' ').ok_or_else(invalid_index)?;
        let (oid, stage) = rest.split_once(' ').ok_or_else(invalid_index)?;
        let mode = match mode {
            "100644" => 0o100644,
            "100755" => 0o100755,
            "120000" => 0o120000,
            _ => return Err(invalid_index()),
        };
        if stage != "0"
            || !matches!(oid.len(), 40 | 64)
            || !oid.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(invalid_index());
        }
        let path = &record[split + 1..];
        #[cfg(unix)]
        let (physical, stamp) = spellings.look(path)?;
        #[cfg(unix)]
        let present = stamp.is_some();
        #[cfg(windows)]
        let ((physical, present), stamp) = (spellings.resolve(path)?, None);
        tracked.push(Tracked {
            path,
            physical,
            present,
            mode,
            oid,
            stamp,
        });
    }
    let physical: BTreeSet<&[u8]> = tracked
        .iter()
        .map(|entry| entry.physical.as_slice())
        .collect();
    #[cfg(unix)]
    let listing = workspace_scan::untracked(repository, index, ignored, &physical, &mut spellings)?;
    // Git for Windows enters a junction as if it were a folder, so there the
    // workspace is listed through pinned handles (`path_spelling/windows.rs`).
    #[cfg(windows)]
    let listing = spellings.untracked(index, ignored, &physical)?;
    let mut untracked = BTreeSet::new();
    let mut untracked_bytes = 0u64;
    for path in listing
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
    {
        turn_budget::visit()?;
        #[cfg(unix)]
        let (path, found) = spellings.look(path)?;
        #[cfg(unix)]
        let (present, size) = (found.is_some(), found.map_or(0, |stamp| stamp.size()));
        #[cfg(windows)]
        let ((path, present), size) = (spellings.resolve(path)?, 0);
        if present && !physical.contains(path.as_slice()) {
            if untracked.insert(path) {
                untracked_bytes += size;
            }
            if untracked.len() > CHANGED_LIMIT {
                return Err(turn_budget::limit("changed path"));
            }
        }
    }
    // Every untracked file is copied, so files past the budget would only fail
    // the capture after the tracked ones were read.
    turn_budget::fits(untracked_bytes)?;

    let objects = capture::create_objects(directory)?;
    let alternates = turn_checkpoint::quote_alternates([repository
        .identity
        .common_path
        .join("objects")
        .as_os_str()]);
    let object_command = || {
        let mut command = git_process::command(repository, Location::Worktree, Some(index))?;
        command
            .env("GIT_OBJECT_DIRECTORY", &objects)
            .env("GIT_ALTERNATE_OBJECT_DIRECTORIES", &alternates);
        Ok(command)
    };
    let staging = directory.join("files");
    fs::create_dir(&staging).map_err(stage_io)?;
    let mut entries = Entries {
        #[cfg(windows)]
        repository,
        #[cfg(unix)]
        folders: spellings,
        staging,
        removals: BTreeMap::new(),
        updates: BTreeMap::new(),
        visited: 0,
        changed: 0,
        copied: BTreeMap::new(),
        verified,
    };
    let mut unverified = Vec::new();
    for entry in &tracked {
        if !entries.known(entry) {
            unverified.push(entry);
        }
    }
    let few = unverified.len() <= HASHED_ENTRIES
        && unverified
            .iter()
            .try_fold(0, |bytes, entry| {
                let size = entry.stamp.as_ref().map(size_on_disk);
                Some(bytes + size.or((!entry.present).then_some(0))?)
            })
            .is_some_and(|bytes| bytes <= BLOB_BATCH_BYTES as u64);
    let sizes = if few {
        BTreeMap::new()
    } else {
        blob_sizes(repository, &unverified)?
    };
    let mut blob_bytes_left = TOTAL_BLOB_BYTES;
    let mut batch = Vec::new();
    let mut batch_bytes = 0;
    let mut copied = Vec::new();
    for entry in unverified {
        let size = sizes.get(entry.oid).copied().filter(|_| entry.present);
        if let Some(size) =
            size.filter(|size| *size <= BLOB_BATCH_BYTES && *size <= blob_bytes_left)
        {
            if batch_bytes + size > BLOB_BATCH_BYTES || batch.len() == BLOB_BATCH_ENTRIES {
                verify_batch(repository, &mut entries, &batch)?;
                batch.clear();
                batch_bytes = 0;
            }
            batch.push((entry, size));
            batch_bytes += size;
            blob_bytes_left -= size;
        } else {
            copied.push(entry);
        }
    }
    verify_batch(repository, &mut entries, &batch)?;
    // Files with no blob to compare are copied and hashed. When they cannot
    // all fit, the comparisons above are still kept for the next capture.
    turn_budget::fits(
        copied
            .iter()
            .filter_map(|entry| entry.stamp.as_ref())
            .map(size_on_disk)
            .sum(),
    )?;
    for entry in copied {
        entries.read(&entry.physical, Some(entry), None)?;
    }
    for path in untracked {
        entries.read(&path, None, None)?;
    }
    let index_entries = entries.finish(object_command()?)?;
    if !index_entries.is_empty() {
        let args = ["update-index", "-z", "--index-info"];
        git_process::checked_turn(
            &args,
            turn_budget::git(object_command()?, &args, Some(index_entries))?,
        )?;
    }
    let args = ["write-tree"];
    let tree = git_process::checked_turn(&args, turn_budget::git(object_command()?, &args, None)?)?;
    repository.identity.verify()?;
    git_process::object_id(&tree)
}

#[cfg(unix)]
fn size_on_disk(stamp: &Stamp) -> u64 {
    stamp.size()
}

#[cfg(windows)]
fn size_on_disk(stamp: &Stamp) -> u64 {
    stamp.size
}

fn blob_sizes<'a>(
    repository: &GitRepository,
    tracked: &[&Tracked<'a>],
) -> Result<BTreeMap<&'a str, usize>> {
    let oids: BTreeSet<_> = tracked
        .iter()
        .filter(|entry| entry.present)
        .map(|entry| entry.oid)
        .collect();
    if oids.is_empty() {
        return Ok(BTreeMap::new());
    }
    let mut input = Vec::new();
    for oid in &oids {
        input.extend_from_slice(oid.as_bytes());
        input.push(b'\n');
    }
    let args = ["cat-file", "--batch-check"];
    let command = git_process::command(repository, Location::Database, None)?;
    let output = git_process::checked_turn(&args, turn_budget::git(command, &args, Some(input))?)?;
    let mut lines = output
        .strip_suffix(b"\n")
        .ok_or_else(invalid_blob)?
        .split(|byte| *byte == b'\n');
    let mut sizes = BTreeMap::new();
    for oid in oids {
        let line = lines
            .next()
            .and_then(|line| std::str::from_utf8(line).ok())
            .ok_or_else(invalid_blob)?;
        let (actual, details) = line.split_once(' ').ok_or_else(invalid_blob)?;
        if actual != oid {
            return Err(invalid_blob());
        }
        if let Some(size) = details.strip_prefix("blob ") {
            sizes.insert(oid, size.parse::<usize>().map_err(|_| invalid_blob())?);
        }
    }
    if lines.next().is_some() {
        return Err(invalid_blob());
    }
    Ok(sizes)
}

// Git's stat cache and diff-files cannot prove equality of raw working
// bytes: an index entry may have been produced using clean filters or EOL
// conversion. Compare through the confined reader before reusing its blob.
fn verify_batch(
    repository: &GitRepository,
    entries: &mut Entries<'_>,
    batch: &[(&Tracked<'_>, usize)],
) -> Result<()> {
    if batch.is_empty() {
        return Ok(());
    }
    let mut input = Vec::new();
    for (entry, _) in batch {
        input.extend_from_slice(entry.oid.as_bytes());
        input.push(b'\n');
    }
    let command = git_process::command(repository, Location::Database, None)?;
    let output = git_process::checked_turn(
        &["cat-file", "--batch"],
        turn_budget::git_blob_batch(command, input)?,
    )?;
    let mut remaining = output.as_slice();
    for &(entry, size) in batch {
        let header = format!("{} blob {size}\n", entry.oid);
        remaining = remaining
            .strip_prefix(header.as_bytes())
            .ok_or_else(invalid_blob)?;
        let (blob, rest) = remaining.split_at_checked(size).ok_or_else(invalid_blob)?;
        remaining = rest.strip_prefix(b"\n").ok_or_else(invalid_blob)?;
        entries.read(&entry.physical, Some(entry), Some(blob))?;
    }
    if !remaining.is_empty() {
        return Err(invalid_blob());
    }
    Ok(())
}

fn stage_io(source: std::io::Error) -> CheckpointError {
    CheckpointError::Io {
        operation: "stage private Turn checkpoint contents".into(),
        source,
    }
}

enum Blob {
    Indexed(String),
    /// Raw working bytes to hash. `converted` holds when they are exactly
    /// the indexed blob with every LF written as CRLF, as a `core.autocrlf`
    /// checkout writes it.
    Staged {
        path: PathBuf,
        converted: bool,
    },
}

/// Compares working bytes with an indexed blob whose every LF is read as
/// CRLF. It only decides whether a path counts toward the changed-path
/// limit; the checkpoint records the raw bytes either way.
struct ConvertedMatch<'a> {
    blob: &'a [u8],
    position: usize,
    carriage_return: bool,
    matches: bool,
}

impl<'a> ConvertedMatch<'a> {
    fn new(blob: &'a [u8]) -> Self {
        Self {
            blob,
            position: 0,
            carriage_return: false,
            matches: !blob.contains(&0) && !blob.contains(&b'\r'),
        }
    }

    fn feed(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            if !self.matches {
                return;
            }
            let Some(&expected) = self.blob.get(self.position) else {
                self.matches = false;
                return;
            };
            if expected == b'\n' && !self.carriage_return {
                self.carriage_return = byte == b'\r';
                self.matches = self.carriage_return;
                continue;
            }
            self.matches = byte == expected;
            self.position += 1;
            self.carriage_return = false;
        }
    }

    fn complete(&self) -> bool {
        self.matches && self.position == self.blob.len()
    }
}

/// A staging file that also feeds every byte it writes to a comparison.
struct ComparingWriter<'a> {
    file: File,
    converted: ConvertedMatch<'a>,
}

impl Write for ComparingWriter<'_> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let written = self.file.write(bytes)?;
        self.converted.feed(&bytes[..written]);
        Ok(written)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.file.flush()
    }
}

struct Entries<'a> {
    #[cfg(windows)]
    repository: &'a GitRepository,
    #[cfg(unix)]
    folders: PathSpellings<'a>,
    staging: PathBuf,
    removals: BTreeMap<Vec<u8>, usize>,
    updates: BTreeMap<Vec<u8>, (u32, Blob)>,
    visited: usize,
    changed: usize,
    /// Tracked files copied without a blob to compare: their object id tells.
    copied: BTreeMap<Vec<u8>, (u32, String, Stamp)>,
    verified: &'a mut VerifiedFiles,
}

impl Entries<'_> {
    /// Whether an earlier capture proved that `entry` still holds exactly its
    /// indexed blob, which leaves nothing to read.
    #[cfg(unix)]
    fn known(&mut self, entry: &Tracked<'_>) -> bool {
        let Some(stamp) = &entry.stamp else {
            return false;
        };
        let known = entry.physical == entry.path
            && stamp.git_mode() == Some(entry.mode)
            && self.verified.holds(entry.path, entry.oid, stamp);
        if known && stamp.size() == 0 {
            self.keep_empty(entry);
        }
        known
    }

    #[cfg(windows)]
    fn known(&mut self, _entry: &Tracked<'_>) -> bool {
        false
    }

    /// An intent-to-add entry uses the empty blob but write-tree omits it
    /// until the index entry is replaced.
    fn keep_empty(&mut self, entry: &Tracked<'_>) {
        self.updates.insert(
            entry.path.to_vec(),
            (entry.mode, Blob::Indexed(entry.oid.to_owned())),
        );
    }

    fn read(
        &mut self,
        path: &[u8],
        tracked: Option<&Tracked<'_>>,
        blob: Option<&[u8]>,
    ) -> Result<()> {
        turn_budget::visit()?;
        let captured = if tracked.is_some_and(|entry| !entry.present) {
            None
        } else {
            self.read_blob(path, tracked, blob)?
        };

        if let Some(entry) = tracked {
            if captured.is_none() || entry.path != path {
                self.removals.insert(entry.path.to_vec(), entry.oid.len());
            }
            if let Some((mode, Blob::Indexed(oid))) = &captured
                && entry.path == path
                && entry.mode == *mode
                && entry.oid == oid
            {
                if let Some(stamp) = &entry.stamp {
                    self.verified.add(path, oid, stamp);
                }
                if blob == Some(b"") {
                    self.keep_empty(entry);
                }
                return Ok(());
            }
            // A line-ending conversion of the indexed blob is recorded raw
            // but is not an edit, so a converting checkout does not exhaust
            // the changed-path limit. Its bytes still count toward the file
            // and index byte budget.
            let converted = matches!(
                &captured,
                Some((mode, Blob::Staged { converted: true, .. }))
                    if entry.path == path && entry.mode == *mode
            );
            if converted {
                self.updates
                    .insert(path.to_vec(), captured.expect("a converted capture"));
                return Ok(());
            }
        }
        if let Some(entry) = tracked
            && blob.is_none()
            && entry.path == path
            && let Some(stamp) = &entry.stamp
        {
            let indexed = (entry.mode, entry.oid.to_owned(), stamp.clone());
            self.copied.insert(path.to_vec(), indexed);
        }
        if captured.is_some() || tracked.is_some() {
            self.changed += 1;
            if self.changed > CHANGED_LIMIT {
                return Err(turn_budget::limit("changed path"));
            }
        }
        if let Some(captured) = captured {
            self.updates.insert(path.to_vec(), captured);
        }
        Ok(())
    }

    fn read_blob(
        &mut self,
        path: &[u8],
        tracked: Option<&Tracked<'_>>,
        blob: Option<&[u8]>,
    ) -> Result<Option<(u32, Blob)>> {
        let relative = git_process::os_string(path.to_vec())?;
        let destination = self.staging.join(self.visited.to_string());
        self.visited += 1;
        // Only a tracked path can name a file that a directory has replaced.
        // Its untracked contents are listed and read as their own paths.
        let directory = if tracked.is_some() {
            workspace::DirectoryEntry::Absent
        } else {
            workspace::DirectoryEntry::Unsupported
        };
        let relative = Path::new(&relative);
        let read = |reader: &mut dyn Read| {
            let (bytes, indexed) = if let (Some(tracked), Some(blob)) = (tracked, blob) {
                let Some(prefix) = turn_budget::changed_prefix(reader, blob)? else {
                    return Ok(Blob::Indexed(tracked.oid.to_owned()));
                };
                (prefix, blob)
            } else {
                // Matches no bytes: there is nothing to compare with.
                (Vec::new(), &[][..])
            };
            let mut file = ComparingWriter {
                file: File::create(&destination).map_err(stage_io)?,
                converted: ConvertedMatch::new(indexed),
            };
            file.write_all(&bytes).map_err(stage_io)?;
            turn_budget::copy(reader, &mut file, "read workspace file")?;
            Ok(Blob::Staged {
                converted: blob.is_some() && file.converted.complete(),
                path: destination,
            })
        };
        #[cfg(unix)]
        {
            let Some(folder) = self.folders.parent(relative)? else {
                return Ok(None);
            };
            workspace::read_child(folder, relative, directory, read)
        }
        #[cfg(windows)]
        {
            workspace::read_entry(self.repository, relative, directory, read)
        }
    }

    fn finish(self, command: std::process::Command) -> Result<Vec<u8>> {
        let mut input = Vec::new();
        for (_, blob) in self.updates.values() {
            if let Blob::Staged { path, .. } = blob {
                git_process::quote_path(path.as_os_str(), &mut input);
                input.push(b'\n');
            }
        }
        let mut entries = Vec::new();
        for (path, oid_len) in self.removals {
            capture::append_index_entry(&mut entries, &path, 0, &"0".repeat(oid_len));
        }
        let mut hashes = Vec::new();
        if !input.is_empty() {
            let args = ["hash-object", "--no-filters", "-w", "--stdin-paths"];
            hashes =
                git_process::checked_turn(&args, turn_budget::git(command, &args, Some(input))?)?;
        }
        let mut hashes = hashes.split_inclusive(|byte| *byte == b'\n');
        for (path, (mode, blob)) in self.updates {
            let oid = match blob {
                Blob::Indexed(oid) => oid,
                Blob::Staged { .. } => {
                    git_process::object_id(hashes.next().ok_or_else(invalid_blob)?)?
                }
            };
            if let Some((indexed_mode, indexed, stamp)) = self.copied.get(&path)
                && *indexed_mode == mode
                && *indexed == oid
            {
                self.verified.add(&path, &oid, stamp);
            }
            capture::append_index_entry(&mut entries, &path, mode, &oid);
        }
        if hashes.next().is_some() {
            return Err(invalid_blob());
        }
        fs::remove_dir_all(self.staging).map_err(stage_io)?;
        Ok(entries)
    }
}

#[cfg(all(test, unix))]
mod cost_tests;

#[cfg(test)]
mod tests {
    use super::ConvertedMatch;

    fn converted(blob: &[u8], working: &[u8]) -> bool {
        let mut matching = ConvertedMatch::new(blob);
        // Split reads must not change the answer.
        for chunk in working.chunks(1) {
            matching.feed(chunk);
        }
        matching.complete()
    }

    #[test]
    fn only_an_exact_crlf_conversion_of_the_blob_matches() {
        assert!(converted(b"one\ntwo\n", b"one\r\ntwo\r\n"));
        assert!(converted(b"no newline", b"no newline"));
        assert!(!converted(b"one\ntwo\n", b"one\r\ntwo\n"));
        assert!(!converted(b"one\ntwo\n", b"one\r\ntwo\r\n\r\n"));
        assert!(!converted(b"one\ntwo\n", b"one\r\ntwo\r"));
        assert!(!converted(b"one\ntwo\n", b"one\r\nTWO\r\n"));
        assert!(!converted(b"one\n", b"one\r\r\n"));
        assert!(!converted(b"one\r\n", b"one\r\r\n"));
        assert!(!converted(b"bin\0\n", b"bin\0\r\n"));
    }
}
