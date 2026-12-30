//! Private pipes between the GPUI card and its disposable renderer.
//! Only the host sends structured requests. The worker can return status
//! bytes, a playback time or a bounded BGRA frame, never a path, command,
//! script or URL.
use serde::{Deserialize, Serialize};

pub const MAX_WIDTH: u16 = 1600;
pub const MAX_HEIGHT: u16 = 1000;
pub const MAX_PAGE: usize = 1024 * 1024;
pub const ISOLATED: u8 = 1;
pub const LOADED: u8 = 2;
pub const ESCAPE: u8 = 3;
pub const FRAME: u8 = 4;

// The sandbox integration test includes this file for its HTML client only.
#[cfg_attr(test, allow(dead_code))]
pub mod video {
    // 32 MiB of media encoded as base64, plus the fixed player markup.
    pub const MAX_DOCUMENT: usize = (32 * 1024 * 1024usize).div_ceil(3) * 4 + 64 * 1024;
    // Even six-byte JSON escapes keep a chunk below one MiB on the wire.
    pub const CHUNK: usize = 128 * 1024;
    pub const READY: u8 = 5;
    pub const PLAY: u8 = 6;
    pub const PAUSE: u8 = 7;
    pub const ENDED: u8 = 8;
    pub const TIME: u8 = 9;
}

#[derive(Serialize, Deserialize)]
pub enum Input {
    Page(String),
    VideoChunk { content: String, last: bool },
    PauseVideo,
    Size(u16, u16),
    Hide,
    Pointer(u16, u16, Option<bool>),
    Scroll(i8),
    Key { key: String, shift: bool },
}

pub fn frame_length(width: u16, height: u16) -> Option<usize> {
    if !(1..=MAX_WIDTH).contains(&width) || !(1..=MAX_HEIGHT).contains(&height) {
        return None;
    }
    Some(usize::from(width) * usize::from(height) * 4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_empty_and_unbounded_frame_allocations() {
        assert_eq!(frame_length(1600, 1000), Some(6_400_000));
        assert_eq!(frame_length(0, 480), None);
        assert_eq!(frame_length(1, 1001), None);
        assert_eq!(frame_length(u16::MAX, u16::MAX), None);
    }
}
