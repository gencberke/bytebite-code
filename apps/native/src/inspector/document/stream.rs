//! A live PDF has one process. The engine supplies the bytes in revision-checked
//! chunks. A bounded text layer follows each successful pixel response.
use super::{
    CHANGED, INVALID, LIMIT, LocalWorkspace, MIB, Source, pdf,
    selection::{self, Glyph},
};
use crate::render_process::{Process, Renderer, bounded};
use std::{
    io::{self, Read, Write},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    sync::{Mutex, Semaphore, SemaphorePermit},
};

const MAX_FILE: usize = 256 * MIB;
const PIXELS: usize = 4_000_000;
static SLOTS: Semaphore = Semaphore::const_new(2);

pub(super) fn serve() -> Option<()> {
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut buf = [0; 4];
    input.read_exact(&mut buf).ok()?;
    let size = u32::from_le_bytes(buf) as usize;
    if size == 0 || size > MAX_FILE {
        return None;
    }
    let mut source = vec![0; size];
    input.read_exact(&mut source).ok()?;
    let document = pdf::Document::open(source)?;
    let count = u32::try_from(document.count()).ok()?;
    if !(1..=100_000).contains(&count) {
        return None;
    }
    output.write_all(&count.to_le_bytes()).ok()?;
    output.flush().ok()?;
    while input.read_exact(&mut buf).is_ok() {
        let index = u32::from_le_bytes(buf) as usize;
        if index >= count as usize {
            return None;
        }
        if let Some(page) = document.draw(index) {
            if page.count != count as usize {
                return None;
            }
            output.write_all(&page.width.to_le_bytes()).ok()?;
            output.write_all(&page.height.to_le_bytes()).ok()?;
            output.write_all(&page.bgra).ok()?;
            let layer = selection::encode(&page.glyphs);
            output.write_all(&(layer.len() as u32).to_le_bytes()).ok()?;
            output.write_all(&layer).ok()?;
        } else {
            output.write_all(&[0; 8]).ok()?;
        }
        output.flush().ok()?;
    }
    Some(())
}

pub(super) struct Stream {
    pipe: Mutex<Option<Process>>,
    pub count: usize,
    _slot: SemaphorePermit<'static>,
}

async fn range(
    engine: &LocalWorkspace,
    source: &Source,
    offset: u64,
    len: usize,
) -> Result<Vec<u8>, String> {
    let (bytes, size) = engine
        .read_workspace_file_range(
            source.id.clone(),
            source.path.clone(),
            offset,
            len,
            Some(source.revision.clone()),
        )
        .await
        .map_err(|_| CHANGED)?;
    if size != source.size || bytes.len() != len {
        return Err(CHANGED.into());
    }
    Ok(bytes)
}

impl Stream {
    pub async fn open(engine: &LocalWorkspace, source: &Source) -> Result<Self, String> {
        let permit = SLOTS
            .try_acquire()
            .map_err(|_| "Close another document before opening this one.")?;
        let (process, count) = Self::start(engine, source).await?;
        Ok(Self {
            pipe: Mutex::new(Some(process)),
            count,
            _slot: permit,
        })
    }

    // Only an explicit Retry can restart a dead worker. Never replay a
    // cancelled request or replace a healthy stream after a page error.
    pub async fn reconnect(&self, engine: &LocalWorkspace, source: &Source) -> Result<(), String> {
        let mut slot = self.pipe.lock().await;
        if slot.is_none() {
            let (process, count) = Self::start(engine, source).await?;
            if count != self.count {
                return Err(CHANGED.into());
            }
            *slot = Some(process);
        }
        Ok(())
    }

    async fn start(engine: &LocalWorkspace, source: &Source) -> Result<(Process, usize), String> {
        if source.size == 0 || source.size > MAX_FILE as u64 {
            return Err(LIMIT.into());
        }
        let mut process = Process::launch(Renderer::Document).ok_or(INVALID)?;
        let pid = process.child.id().ok_or(INVALID)?;
        let mut changed = false;
        let count = bounded(pid, Duration::from_secs(45), async {
            let input = process.child.stdin.as_mut()?;
            input.write_u32_le(source.size as u32).await.ok()?;
            let mut offset = 0;
            while offset < source.size {
                let length = MIB.min((source.size - offset) as usize);
                let Ok(bytes) = range(engine, source, offset, length).await else {
                    changed = true;
                    return None;
                };
                input.write_all(&bytes).await.ok()?;
                offset += bytes.len() as u64;
            }
            process.child.stdout.as_mut()?.read_u32_le().await.ok()
        })
        .await
        .filter(|n| (1..=100_000).contains(n))
        .ok_or(if changed { CHANGED } else { INVALID })?;
        Ok((process, count as usize))
    }

    pub async fn draw(
        &self,
        engine: &LocalWorkspace,
        source: &Source,
        index: usize,
    ) -> Result<Frame, String> {
        if index >= self.count {
            return Err(INVALID.into());
        }
        let mut slot = self.pipe.lock().await;
        // Returning early also drops the worker. A cancelled response can
        // never become the result of the next request on this stream.
        let mut process = slot.take().ok_or(INVALID)?;
        range(engine, source, 0, 1).await?;
        let response = bounded(
            process.child.id().ok_or(INVALID)?,
            Duration::from_secs(12),
            async {
                process
                    .child
                    .stdin
                    .as_mut()?
                    .write_u32_le(index as u32)
                    .await
                    .ok()?;
                let output = process.child.stdout.as_mut()?;
                let width = output.read_u32_le().await.ok()?;
                let height = output.read_u32_le().await.ok()?;
                if width == 0 && height == 0 {
                    return Some(None);
                }
                let mut pixels = vec![0; pixel_bytes(width, height)?];
                output.read_exact(&mut pixels).await.ok()?;
                let size = output.read_u32_le().await.ok()? as usize;
                if size > selection::MAX_PACKET {
                    return None;
                }
                let mut bytes = vec![0; size];
                output.read_exact(&mut bytes).await.ok()?;
                let glyphs = selection::decode(&bytes, width, height)?;
                let image = image::RgbaImage::from_raw(width, height, pixels)?;
                Some(Some(Frame {
                    width,
                    height,
                    glyphs: glyphs.into(),
                    image: std::sync::Arc::new(gpui::RenderImage::new(vec![image::Frame::new(
                        image,
                    )])),
                }))
            },
        )
        .await
        .ok_or(INVALID)?;
        range(engine, source, 0, 1).await?;
        *slot = Some(process);
        response.ok_or_else(|| INVALID.into())
    }
}

#[derive(Clone)]
pub(in crate::inspector) struct Frame {
    pub width: u32,
    pub height: u32,
    pub image: std::sync::Arc<gpui::RenderImage>,
    pub(super) glyphs: std::sync::Arc<[Glyph]>,
}

fn pixel_bytes(width: u32, height: u32) -> Option<usize> {
    if !(1..=4096).contains(&width) || !(1..=4096).contains(&height) {
        return None;
    }
    let size = width as usize * height as usize;
    (size <= PIXELS).then_some(size * 4)
}

#[cfg(test)]
mod tests {
    use super::pixel_bytes;
    #[test]
    fn ipc_header_is_bounded_before_pixel_allocation() {
        assert_eq!(pixel_bytes(2000, 2000), Some(16_000_000));
        for (w, h) in [
            (0, 1),
            (u32::MAX, 1),
            (4097, 1),
            (2001, 2000),
            (u32::MAX, u32::MAX),
        ] {
            assert!(pixel_bytes(w, h).is_none());
        }
    }
}
