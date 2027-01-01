//! Collect consecutive exact-path Git diffs without one process per file.
#[cfg(test)]
use super::tests;
use super::{
    CheckpointError, Entry, FILE_BYTES, Layer, PATCH_BYTES, Patch, ReadContext, Result, blobs_fit,
    git_read, mark, needs_stamp, patch, patch_limit, tracked_diff, verify_stamp, working_file,
};
use bytebite_code_contracts::WorkspacePatchAvailability as Availability;
use std::{collections::HashMap, fs::File, path::Path, time::Instant};

// Keep each Git process within the same aggregate preview budget.
pub(super) const DIFF_BATCH: usize = 8;

pub(super) fn batchable(entry: &Entry, layer: &Layer, sizes: &HashMap<String, u64>) -> bool {
    matches!(layer, Layer::Staged | Layer::Unstaged)
        && &entry.file.layer == layer
        && entry.file.availability == Availability::Ready
        && !entry.type_changed
        && entry.base.is_none()
        && blobs_fit(entry, sizes)
        // With these names Git prints one unquoted header per path.
        && entry
            .path
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"/._- ".contains(&byte))
}

fn batch_patches<'a>(data: &'a [u8], entries: &[Entry]) -> Option<Vec<Patch<'a>>> {
    // Git writes all NUL-terminated numstat records, another NUL, then
    // the patch sections. A hunk's line prefixes cannot mimic a header.
    let separator = data.windows(2).position(|pair| pair == [0, 0])?;
    let stats = data[..separator].split(|byte| *byte == 0);
    let body = &data[separator + 2..];
    let mut starts = Vec::with_capacity(entries.len() + 1);
    let mut offset = 0;
    for line in body.split_inclusive(|byte| *byte == b'\n') {
        if line.starts_with(b"diff --git ") {
            starts.push(offset);
        }
        offset += line.len();
    }
    starts.push(body.len());
    if starts.len() != entries.len() + 1 || starts[0] != 0 || stats.clone().count() != entries.len()
    {
        return None;
    }
    entries
        .iter()
        .zip(stats)
        .zip(starts.windows(2))
        .map(|((entry, stats), bounds)| {
            let body = &body[bounds[0]..bounds[1]];
            let header = format!("diff --git a/{0} b/{0}\n", entry.path);
            let path = stats.splitn(3, |byte| *byte == b'\t').nth(2)?;
            (path == entry.path.as_bytes() && body.starts_with(header.as_bytes()))
                .then_some(Patch { stats, body })
        })
        .collect()
}

pub(super) fn read_batch(
    git: &ReadContext,
    root: &File,
    entries: &mut [Entry],
    include_patch: bool,
    remaining: usize,
    deadline: Instant,
    #[cfg(test)] test_root: &Path,
) -> Result<Option<usize>> {
    let mut stamps = Vec::with_capacity(entries.len());
    for entry in entries.iter() {
        let before = if needs_stamp(entry) {
            match working_file::diff_stamp(root, Path::new(&entry.path), FILE_BYTES) {
                Ok(Some(stamp)) => Some(stamp),
                Err(error @ CheckpointError::WorkspaceChanged(_)) => return Err(error),
                _ => return Ok(None),
            }
        } else {
            None
        };
        stamps.push(before);
    }
    let output = tracked_diff(git, entries, deadline);
    for (entry, before) in entries.iter().zip(stamps) {
        #[cfg(test)]
        tests::after_diff(&test_root.join(&entry.path));
        verify_stamp(root, entry, before)?;
    }
    // Unsupported formatting, directory/file collisions and large
    // combined output use the exact-path reader and its original bounds.
    let data = match output.and_then(git_read::checked) {
        Ok(data) => data,
        Err(error) if Instant::now() >= deadline => return Err(error),
        Err(_) => return Ok(None),
    };
    let Some(patches) = batch_patches(&data, entries) else {
        return Ok(None);
    };
    // Charge in display order, just like individual reads. A large patch
    // can be skipped while a later small one still fits.
    let mut bytes = 0;
    for (entry, fragment) in entries.iter_mut().zip(patches) {
        if bytes < remaining {
            if fragment.stats.len() + 2 + fragment.body.len() > PATCH_BYTES {
                patch_limit(entry);
                continue;
            }
            let size = patch(entry, fragment, include_patch)?;
            if size <= remaining - bytes {
                bytes += size;
                continue;
            }
        }
        mark(
            &mut entry.file,
            Availability::Large,
            "Workspace preview limit reached.",
        );
    }
    Ok(Some(bytes))
}
