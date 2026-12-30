//! A local player, served only after isolation. Media bytes never enter
//! executable markup or a file URL. The checked MIME and numeric start
//! offset are the only non-base64 substitutions.
use super::{Body, HtmlFile, Inspector, LocalWorkspace, STALE};
use crate::media::{VideoPlayback, VideoPosition};
use base64::{Engine as _, engine::general_purpose::STANDARD};

const LIMIT: u64 = 32 * 1024 * 1024;
const CHUNK: u64 = 768 * 1024; // full base64 triples until the last read

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::inspector) struct Video {
    mime: &'static str,
    size: u64,
}

impl Video {
    pub(in crate::inspector) fn checked(
        path: &str,
        size: Option<u64>,
        checked: bool,
    ) -> Option<Self> {
        let size = size?;
        if !checked || !(1..=LIMIT).contains(&size) {
            return None;
        }
        let mime = match path.rsplit_once('.')?.1.to_ascii_lowercase().as_str() {
            "mp4" | "m4v" => "video/mp4",
            "mov" => "video/quicktime",
            "webm" => "video/webm",
            "ogv" => "video/ogg",
            _ => return None,
        };
        Some(Self { mime, size })
    }
}

pub(in crate::inspector) struct Bookmark {
    binding: String,
    revision: String,
    position: VideoPosition,
}

impl Inspector {
    pub fn watch_video(
        &mut self,
        target: &HtmlFile,
    ) -> Option<(VideoPlayback, async_channel::Receiver<()>, u64)> {
        if !target.is_video() || self.html_target().as_ref() != Some(target) {
            return None;
        }
        let preview = self.html.as_mut()?;
        let bookmark = &mut self.screen.video;
        if bookmark
            .as_ref()
            .is_none_or(|b| b.binding != target.binding || b.revision != target.revision)
        {
            *bookmark = Some(Bookmark {
                binding: target.binding.clone(),
                revision: target.revision.clone(),
                position: VideoPosition::default(),
            });
        }
        let position = &bookmark.as_ref()?.position;
        let (player, rx) = VideoPlayback::new(position.clone());
        preview.playback = Some(player.clone());
        Some((player, rx, position.millis()))
    }

    #[cfg(feature = "driver")]
    pub fn video_ready(&self) -> bool {
        self.html
            .as_ref()
            .and_then(|preview| preview.playback.as_ref())
            .is_some_and(VideoPlayback::ready)
    }
}

impl HtmlFile {
    pub fn is_video(&self) -> bool {
        matches!(self.body, Body::Player(_))
    }

    pub async fn read_video(&self, engine: &LocalWorkspace, millis: u64) -> Result<String, String> {
        let Body::Player(video) = self.body else {
            return Err(STALE.into());
        };
        let mut html = String::with_capacity((video.size as usize).div_ceil(3) * 4 + 4096);
        html.push_str(PLAYER);
        html.push_str(&millis.to_string());
        html.push_str(r#"</script><source type=""#);
        html.push_str(video.mime);
        html.push_str(r#"" src="data:"#);
        html.push_str(video.mime);
        html.push_str(";base64,");
        let mut start = 0;
        while start < video.size {
            let len = (video.size - start).min(CHUNK);
            let (bytes, total) = engine
                .read_workspace_file_range(
                    self.session.clone(),
                    self.path.clone(),
                    start,
                    len as usize,
                    Some(self.revision.clone()),
                )
                .await
                .map_err(|_| STALE.to_owned())?;
            if total != video.size || bytes.len() as u64 != len {
                return Err(STALE.into());
            }
            STANDARD.encode_string(bytes, &mut html);
            start += len;
        }
        html.push_str(r#""></video>"#);
        Ok(html)
    }
}

// Register listeners before adding the single media source. No autoplay,
// network fallback, or media-to-host bridge for ordinary HTML documents.
const PLAYER: &str = r#"<!doctype html><meta charset="utf-8">
<style>body{margin:0;background:#101010;color:white;font:14px system-ui}video{width:100%;height:100vh;object-fit:contain}p{position:absolute;z-index:1;text-align:center;inset:30% 1em auto}</style>
<p role="status" hidden>This system could not play the video. <button>Retry</button></p>
<video controls tabindex="0" playsinline preload="metadata" disablepictureinpicture disableremoteplayback controlslist="nodownload noremoteplayback nofullscreen" aria-label="Video preview">
<script>
const v = document.querySelector('video'), error = document.querySelector('p');
const send = name => parent.postMessage('video/' + name, '*');
let last = 0;
function time() {
    if (!v.ended && v.readyState && Number.isFinite(v.currentTime)) {
        last = performance.now();
        send('time/' + Math.round(v.currentTime * 1000));
    }
}
v.addEventListener('loadedmetadata', () => {
    if (start > 0 && start / 1000 < v.duration) v.currentTime = start / 1000;
    setTimeout(() => send('ready'), 50);
});
v.addEventListener('timeupdate', () => { if (performance.now() - last > 400) time() });
v.addEventListener('seeked', time);
v.addEventListener('play', () => send('play'));
v.addEventListener('pause', () => { send('pause'); time() });
v.addEventListener('ended', () => send('ended'));
v.addEventListener('error', () => { error.hidden = false }, true);
document.querySelector('button').onclick = () => { error.hidden = true; v.load() };
addEventListener('message', e => {
    if (e.source !== parent) return;
    if (e.data === 'pause-video') v.pause();
    if (e.data === 'focus-video') v.focus();
});
const start = "#;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_checked_bounded_videos_reach_the_player() {
        assert_eq!(
            Video::checked("a.M4V", Some(LIMIT), true).unwrap().mime,
            "video/mp4"
        );
        for (path, size, checked) in [
            ("a.mp4.html", 1, true),
            ("a.ogv", 0, true),
            ("a.webm", LIMIT + 1, true),
            ("a.mov", 1, false),
        ] {
            assert!(Video::checked(path, Some(size), checked).is_none());
        }
    }
}
