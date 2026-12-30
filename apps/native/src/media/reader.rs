//! A seekable decoder input with exactly one bounded, revision-pinned window.
//! No OS path or URL is ever handed to the decoder.
use super::{LocalWorkspace, request};
use bytebite_code_contracts::{WorkspaceFileContent, WorkspacePreviewFormat};
use std::{
    io::{self, Read, Seek, SeekFrom},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::runtime::Handle;

const CHUNK: usize = 256 * 1024;

pub(super) struct Reader {
    engine: LocalWorkspace,
    runtime: Handle,
    session: String,
    path: String,
    revision: String,
    size: u64,
    cursor: u64,
    from: u64,
    bytes: Vec<u8>,
    failed: Arc<AtomicBool>,
    owner: u64,
}

impl Reader {
    pub(super) fn byte_len(&self) -> u64 {
        self.size
    }

    pub fn open(
        engine: LocalWorkspace,
        runtime: Handle,
        session: String,
        path: String,
        owner: u64,
        failed: Arc<AtomicBool>,
    ) -> Result<(Self, super::audio::Recording), &'static str> {
        if !super::audio::current(owner) {
            return Err("Playback stopped.");
        }
        let descriptor = runtime.block_on(engine.read_workspace_file(request(&session, &path)));
        if descriptor.session_id != session
            || descriptor.path.is_empty()
            || !matches!(
                descriptor.content,
                WorkspaceFileContent::Preview {
                    format: WorkspacePreviewFormat::Audio
                }
            )
        {
            return Err("This recording is unavailable in this workspace.");
        }
        let Some(binding) = descriptor.workspace_binding.filter(|s| !s.is_empty()) else {
            return Err("Could not verify the workspace.");
        };
        let Some(revision) = descriptor.revision.filter(|s| !s.is_empty()) else {
            return Err("Could not verify the recording.");
        };
        let Some(size) = descriptor.size_bytes.filter(|size| *size > 0) else {
            return Err("The recording is empty.");
        };
        let recording = super::audio::Recording::new(&binding, &descriptor.path, &revision);
        Ok((
            Self {
                engine,
                runtime,
                session,
                path: descriptor.path,
                revision,
                size,
                cursor: 0,
                from: 0,
                bytes: Vec::new(),
                failed,
                owner,
            },
            recording,
        ))
    }

    fn refill(&mut self) -> io::Result<()> {
        let result = self.runtime.block_on(self.engine.read_workspace_file_range(
            self.session.clone(),
            self.path.clone(),
            self.cursor,
            CHUNK,
            Some(self.revision.clone()),
        ));
        if let Ok((bytes, size)) = result
            && size == self.size
            && bytes.len() as u64 == (self.size - self.cursor).min(CHUNK as u64)
        {
            self.from = self.cursor;
            self.bytes = bytes;
            return Ok(());
        }
        self.failed.store(true, Ordering::Release);
        Err(io::Error::other("The recording changed or is unavailable."))
    }
}

impl Read for Reader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if !super::audio::current(self.owner) || out.is_empty() || self.cursor >= self.size {
            return Ok(0);
        }
        if self.cursor < self.from || self.cursor - self.from >= self.bytes.len() as u64 {
            self.refill()?;
            if !super::audio::current(self.owner) {
                return Ok(0);
            }
        }
        let offset = (self.cursor - self.from) as usize;
        let length = (self.bytes.len() - offset).min(out.len());
        out[..length].copy_from_slice(&self.bytes[offset..offset + length]);
        self.cursor += length as u64;
        Ok(length)
    }
}

fn seek_position(pos: SeekFrom, cursor: u64, size: u64) -> io::Result<u64> {
    match pos {
        SeekFrom::Start(n) => Some(n),
        SeekFrom::Current(n) => cursor.checked_add_signed(n),
        SeekFrom::End(n) => size.checked_add_signed(n),
    }
    .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Invalid media offset."))
}

impl Seek for Reader {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.cursor = seek_position(pos, self.cursor, self.size)?;
        Ok(self.cursor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seek_never_wraps_across_the_file_boundary() {
        assert_eq!(seek_position(SeekFrom::End(-12), 25, 100).unwrap(), 88);
        assert_eq!(seek_position(SeekFrom::Current(-22), 25, 100).unwrap(), 3);
        assert!(seek_position(SeekFrom::End(-101), 25, 100).is_err());
        assert!(seek_position(SeekFrom::Current(1), u64::MAX, 100).is_err());
    }
}
