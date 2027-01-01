//! A parser panic, an excessive layout or a stale answer must not block the
//! engine. Run one short-lived renderer at a time with only a bounded pipe.
use super::{
    Ink, Kind, diagram, formula,
    raster::{self, Picture},
};
use crate::render_process::{Process, Renderer, bounded};
use serde::{Deserialize, Serialize};
use std::{
    io::{self, Read, Write},
    time::Duration,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const MAX_REQUEST: usize = 96 * 1024;
const MAX_BYTES: usize = 8 + 4 * raster::MAX_PIXELS;
static JOBS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

#[derive(Serialize, Deserialize)]
struct Request {
    kind: Kind,
    source: String,
    ink: Ink,
}

pub(crate) fn serve() -> Option<()> {
    let mut input = Vec::new();
    io::stdin()
        .take(MAX_REQUEST as u64 + 1)
        .read_to_end(&mut input)
        .ok()?;
    if input.len() > MAX_REQUEST {
        return None;
    }
    let request: Request = serde_json::from_slice(&input).ok()?;
    let svg = match request.kind {
        Kind::Diagram => diagram::svg(&request.source, &request.ink)?,
        Kind::Formula => formula::svg(&request.source, &request.ink)?,
    };
    let picture = raster::rasterize(&svg)?;
    let mut stdout = io::stdout().lock();
    stdout.write_all(&picture.width.to_le_bytes()).ok()?;
    stdout.write_all(&picture.height.to_le_bytes()).ok()?;
    stdout.write_all(&picture.pixels).ok()?;
    stdout.flush().ok()
}

pub(super) async fn draw(kind: Kind, source: String, ink: Ink) -> Option<Picture> {
    let _permit = JOBS.acquire().await.ok()?;
    let payload = serde_json::to_vec(&Request { kind, source, ink }).ok()?;
    if payload.len() > MAX_REQUEST {
        return None;
    }
    let process = Process::launch(Renderer::Illustration)?;
    bounded(
        process.child.id()?,
        Duration::from_secs(5),
        run(process, payload),
    )
    .await
}

async fn run(mut process: Process, payload: Vec<u8>) -> Option<Picture> {
    let child = &mut process.child;
    let mut input = child.stdin.take()?;
    input.write_all(&payload).await.ok()?;
    drop(input);
    let mut bytes = Vec::new();
    child
        .stdout
        .take()?
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .await
        .ok()?;
    if bytes.len() > MAX_BYTES || !child.wait().await.ok()?.success() {
        return None;
    }
    unpack(bytes)
}

fn unpack(mut bytes: Vec<u8>) -> Option<Picture> {
    let width = u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?);
    let height = u32::from_le_bytes(bytes.get(4..8)?.try_into().ok()?);
    if !raster::valid_dimensions(width, height)
        || bytes.len() != 8 + 4 * width as usize * height as usize
    {
        return None;
    }
    bytes.drain(..8);
    Some(Picture {
        width,
        height,
        pixels: bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn incomplete_or_oversized_render_results_are_not_images() {
        for blob in [
            vec![],
            vec![0; 8],
            vec![255; 20],
            vec![1, 0, 0, 0, 1, 0, 0, 0, 0],
        ] {
            assert!(unpack(blob).is_none());
        }
        assert!(unpack(vec![1, 0, 0, 0, 1, 0, 0, 0, 1, 2, 3, 4]).is_some());
    }
}
