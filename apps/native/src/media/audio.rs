//! Decode on a dedicated thread, including after a seek. The audio callback
//! consumes only short, already decoded sample buffers, never workspace I/O.
mod bookmark;
mod worker;
use super::{LocalWorkspace, reader::Reader};
use bookmark::Bookmark;
pub(super) use bookmark::{Bookmarks, PausedClocks, Recording};
use rodio::{Decoder, OutputStreamBuilder, Sink, Source, buffer::SamplesBuffer};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

static NEXT: AtomicU64 = AtomicU64::new(1);
static OWNER: AtomicU64 = AtomicU64::new(0);
static VOLUME: AtomicU32 = AtomicU32::new(100);
// Held only while publishing or replacing a sink, never during file/device I/O.
static OUTPUT: Mutex<Option<(u64, Arc<Sink>)>> = Mutex::new(None);
const DEVICE: &str = "No audio output is available.";
const DECODE: &str = "Unsupported audio codec or damaged recording.";
const STALE: &str = "The recording changed or is unavailable.";

pub(super) fn current(owner: u64) -> bool {
    OWNER.load(Ordering::Acquire) == owner
}
pub(super) fn volume() -> u32 {
    VOLUME.load(Ordering::Relaxed)
}
pub(super) fn set_volume(value: u32) {
    VOLUME.store(value.min(100), Ordering::Relaxed);
    if let Some((_, sink)) = OUTPUT.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        sink.set_volume(volume() as f32 / 100.);
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Position {
    pub seconds: f32,
    pub duration: Option<f32>,
}

pub(super) enum Update {
    Playing {
        position: Position,
        recording: Arc<Recording>,
        seek_id: u64,
    },
    End,
    Interrupted,
    Error(&'static str),
}

fn completion(owned: bool, result: Result<(), &'static str>) -> Update {
    match result {
        _ if !owned => Update::Interrupted,
        Err(error) => Update::Error(error),
        Ok(()) => Update::End,
    }
}

pub(super) struct Player {
    owner: u64,
    paused: Arc<AtomicBool>,
    seek: async_channel::Sender<(u64, Duration)>,
    seek_id: u64,
}

fn release(id: u64) -> bool {
    let mut output = OUTPUT.lock().unwrap_or_else(|e| e.into_inner());
    if output.as_ref().is_some_and(|(owner, _)| *owner == id)
        && let Some((_, sink)) = output.take()
    {
        sink.stop();
    }
    let released = OWNER
        .compare_exchange(id, 0, Ordering::AcqRel, Ordering::Acquire)
        .is_ok();
    drop(output);
    if released {
        worker::cancel(id);
    }
    released
}

pub(super) fn pause_for_video() {
    release(OWNER.load(Ordering::Acquire));
}

impl Drop for Player {
    fn drop(&mut self) {
        release(self.owner);
    }
}

impl Player {
    pub fn start(
        engine: LocalWorkspace,
        session: String,
        path: String,
        expected: Option<Recording>,
        bookmarks: Bookmarks,
    ) -> Result<(Self, async_channel::Receiver<Update>), &'static str> {
        let runtime = tokio::runtime::Handle::current();
        let (tx, rx) = async_channel::bounded(1);
        let (seek, requests) = async_channel::bounded(1);
        let paused = Arc::new(AtomicBool::new(false));
        // Publish and enqueue in the same order as video/audio claims.
        let _handoff = super::video::claim_audio();
        let owner = NEXT.fetch_add(1, Ordering::Relaxed);
        {
            let mut output = OUTPUT.lock().unwrap_or_else(|e| e.into_inner());
            OWNER.store(owner, Ordering::Release);
            if let Some((_, previous)) = output.take() {
                previous.stop();
            }
        }
        let player = Self {
            owner,
            paused: paused.clone(),
            seek,
            seek_id: 0,
        };
        worker::submit(owner, tx, move |tx| {
            let failed = Arc::new(AtomicBool::new(false));
            Reader::open(
                engine,
                runtime,
                session.clone(),
                path.clone(),
                owner,
                failed.clone(),
            )
            .and_then(|(reader, recording)| {
                if expected.as_ref().is_some_and(|key| key != &recording) {
                    return Err("The recording changed. Refresh the preview before playing.");
                }
                stream(
                    reader,
                    owner,
                    &paused,
                    requests,
                    tx,
                    &failed,
                    (
                        &bookmarks,
                        Arc::new(Bookmark {
                            recording: Arc::new(recording),
                            session,
                            link: path,
                        }),
                    ),
                )
            })
        })?;
        drop(_handoff);
        Ok((player, rx))
    }

    pub fn id(&self) -> u64 {
        self.owner
    }

    pub fn paused(&self) -> bool {
        self.paused.load(Ordering::Acquire)
    }

    pub fn toggle(&self) {
        let pause = !self.paused.fetch_xor(true, Ordering::AcqRel);
        if let Some((id, sink)) = OUTPUT.lock().unwrap_or_else(|e| e.into_inner()).as_ref()
            && *id == self.owner
        {
            if pause {
                sink.pause();
            } else {
                sink.play();
            }
        }
    }

    pub fn seek(&mut self, seconds: f32) {
        if let Ok(position) = Duration::try_from_secs_f32(seconds) {
            // One in flight and at most one replacement, even during a slow read.
            self.seek_id += 1;
            let _ = self.seek.force_send((self.seek_id, position));
        }
    }

    // A position already published before a seek can arrive after its release.
    pub fn accepts(&self, seek_id: u64) -> bool {
        seek_id == self.seek_id
    }
}

fn decoder<R: std::io::Read + std::io::Seek + Send + Sync + 'static>(
    input: R,
    byte_len: u64,
    failed: &AtomicBool,
) -> Result<Decoder<R>, &'static str> {
    let result = Decoder::builder()
        .with_data(input)
        .with_byte_len(byte_len)
        .build();
    if failed.load(Ordering::Acquire) {
        return Err(STALE);
    }
    result.map_err(|_| DECODE)
}

fn stream(
    reader: Reader,
    owner: u64,
    paused: &AtomicBool,
    requests: async_channel::Receiver<(u64, Duration)>,
    updates: &async_channel::Sender<Update>,
    failed: &AtomicBool,
    bookmark: (&Bookmarks, Arc<Bookmark>),
) -> Result<(), &'static str> {
    if !current(owner) {
        return Ok(());
    }
    let byte_len = reader.byte_len();
    let mut decoder = decoder(reader, byte_len, failed)?;
    let (bookmarks, target) = bookmark;
    let recording = &target.recording;
    // Serialize progress with device handoff. A retired worker must never
    // clear the successor's position, even if its stopped sink looks empty.
    let remember = |time| {
        let _output = OUTPUT.lock().unwrap_or_else(|e| e.into_inner());
        if current(owner) {
            bookmarks.save(&target, time);
        }
    };
    let channels = decoder.channels();
    let rate = decoder.sample_rate();
    if !(1..=8).contains(&channels) || !(1_000..=192_000).contains(&rate) {
        return Err(DECODE);
    }
    let duration = decoder
        .total_duration()
        .map(|d| d.as_secs_f32())
        .filter(|s| s.is_finite() && *s > 0.);
    if !current(owner) {
        return Ok(());
    }
    let mut stream = OutputStreamBuilder::open_default_stream().map_err(|_| DEVICE)?;
    stream.log_on_drop(false);
    let new_sink = || -> Result<Arc<Sink>, &'static str> {
        let sink = Arc::new(Sink::connect_new(stream.mixer()));
        let mut output = OUTPUT.lock().unwrap_or_else(|e| e.into_inner());
        if !current(owner) {
            return Err("Playback stopped.");
        }
        sink.set_volume(volume() as f32 / 100.);
        if paused.load(Ordering::Acquire) {
            sink.pause();
        }
        *output = Some((owner, sink.clone()));
        Ok(sink)
    };
    let mut sink = new_sink()?;
    let mut frames = 0u64;
    let mut base = 0.;
    let mut seek_id = 0;
    let resume = bookmarks.resume(recording);
    let mut initial = (!resume.is_zero() && duration.is_none_or(|end| resume.as_secs_f32() < end))
        .then_some((0, resume));
    let mut eof = false;
    let mut last = None;
    let mut next_update = Instant::now();
    let chunk_frames = rate as usize / 25;
    let count = chunk_frames * channels as usize;
    while current(owner) {
        if let Some((id, position)) = requests.try_recv().ok().or(initial.take()) {
            seek_id = id;
            sink.stop();
            let seek = decoder.try_seek(position);
            // A lost range can also surface as a codec seek error. Preserve
            // the last verified position if the reader couldn't reach it.
            if failed.load(Ordering::Acquire) {
                return Err(STALE);
            }
            if seek.is_err() {
                remember(Duration::ZERO);
                return Err("Cannot seek in this recording. Retry to play from the start.");
            }
            sink = new_sink()?;
            base = position.as_secs_f32();
            frames = 0;
            eof = false;
            last = None;
            next_update = Instant::now();
        }
        if failed.load(Ordering::Acquire) {
            return Err(STALE);
        }
        let buffered = sink.len();
        if eof && buffered == 0 {
            return if frames == 0 && base == 0. {
                Err(DECODE)
            } else {
                remember(Duration::ZERO);
                Ok(())
            };
        }
        if Instant::now() >= next_update {
            let played = frames.saturating_sub((buffered * chunk_frames) as u64);
            if last != Some(played) {
                let seconds = base + played as f32 / rate as f32;
                if let Ok(time) = Duration::try_from_secs_f32(seconds) {
                    remember(time);
                }
                let _ = updates.force_send(Update::Playing {
                    position: Position { seconds, duration },
                    recording: recording.clone(),
                    seek_id,
                });
                last = Some(played);
            }
            next_update = Instant::now() + Duration::from_millis(125);
        }
        if paused.load(Ordering::Acquire) || eof || buffered >= 6 {
            std::thread::sleep(Duration::from_millis(if paused.load(Ordering::Relaxed) {
                60
            } else {
                15
            }));
            continue;
        }
        let samples = decoder.by_ref().take(count).collect::<Vec<_>>();
        if failed.load(Ordering::Acquire) {
            return Err(STALE);
        }
        if !current(owner) {
            break;
        }
        eof = samples.len() < count;
        if !samples.is_empty() {
            frames += (samples.len() / channels as usize) as u64;
            // Rodio resumes a stopped sink on append. Serialize this last
            // ownership check with release() so a stopped clip stays stopped.
            let _output = OUTPUT.lock().unwrap_or_else(|e| e.into_inner());
            if !current(owner) {
                break;
            }
            sink.append(SamplesBuffer::new(channels, rate, samples));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_duration_and_seek_match_the_pcm_timeline() {
        // Unsigned mono silence at 8 kHz. Exercise the workspace decoder without an audio device.
        for millis in [11000_u32, 11500] {
            let samples = millis * 8;
            let mut wav = Vec::from(*b"RIFF");
            wav.extend((36 + samples).to_le_bytes());
            wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
            wav.extend(8000_u32.to_le_bytes());
            wav.extend(8000_u32.to_le_bytes());
            wav.extend(b"\x01\0\x08\0data");
            wav.extend(samples.to_le_bytes());
            wav.resize(44 + samples as usize, 128);
            let len = wav.len() as u64;
            let mut source =
                decoder(std::io::Cursor::new(wav), len, &AtomicBool::new(false)).unwrap();
            let end = Duration::from_millis(millis.into());
            assert_eq!(source.total_duration(), Some(end));
            source.try_seek(end - Duration::from_millis(250)).unwrap();
            assert_eq!(source.count(), 2000);
        }
    }

    #[test]
    fn opening_a_lost_recording_is_distinct_from_an_unsupported_codec() {
        let open = |failed| {
            let input = std::io::Cursor::new([0_u8; 128]);
            decoder(input, 128, &AtomicBool::new(failed)).err()
        };
        assert_eq!(open(false), Some(DECODE));
        assert_eq!(open(true), Some(STALE));
    }

    #[test]
    fn retired_audio_worker_cannot_report_eof_or_a_late_error() {
        assert!(matches!(completion(false, Ok(())), Update::Interrupted));
        assert!(matches!(completion(false, Err(STALE)), Update::Interrupted));
        assert!(matches!(completion(true, Ok(())), Update::End));
        assert!(matches!(
            completion(true, Err(DECODE)),
            Update::Error(DECODE)
        ));
    }
}
