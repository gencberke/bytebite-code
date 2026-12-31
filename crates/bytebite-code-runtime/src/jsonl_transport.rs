use crate::FRAME_LIMIT;
use serde_json::Value;
use std::{
    future::{Future, poll_fn},
    io,
    pin::pin,
    sync::Arc,
    task::Poll,
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader},
    sync::{OwnedSemaphorePermit, Semaphore, mpsc, oneshot},
    task::JoinHandle,
    time::timeout,
};

const WRITE_TIMEOUT: Duration = Duration::from_secs(1);
/// What `PendingLines` keeps of its buffer once everything is written.
const RETAINED_LINE_CAPACITY: usize = 64 * 1024;

/// Why reading one frame failed, for each provider to word in its own text.
pub enum JsonlReadFailure {
    Io(io::Error),
    /// The provider closed its output.
    Closed,
    /// The frame would exceed 8 MiB.
    Oversized,
}

/// Why writing one line failed, for each provider to word in its own text.
pub enum JsonlWriteFailure {
    Encode(String),
    /// The encoded message exceeds 8 MiB.
    Oversized,
    /// The provider did not accept the line within 1 second.
    TimedOut,
    Io(io::Error),
}

/// Reads a provider's stdout one newline-terminated frame at a time; a frame
/// may not exceed `FRAME_LIMIT`, newline included.
pub struct JsonlReader<R> {
    output: BufReader<R>,
    bytes: Vec<u8>,
}
impl<R: AsyncRead + Unpin> JsonlReader<R> {
    pub fn new(output: R) -> Self {
        Self {
            output: BufReader::new(output),
            bytes: vec![],
        }
    }
    /// The next complete frame, newline included, for the caller to parse.
    pub async fn read_frame(&mut self) -> Result<Vec<u8>, JsonlReadFailure> {
        loop {
            let chunk = self.output.fill_buf().await.map_err(JsonlReadFailure::Io)?;
            if chunk.is_empty() {
                return Err(JsonlReadFailure::Closed);
            }
            let length = memchr::memchr(b'\n', chunk).map_or(chunk.len(), |n| n + 1);
            if self.bytes.len() + length > FRAME_LIMIT {
                return Err(JsonlReadFailure::Oversized);
            }
            let complete = chunk[length - 1] == b'\n';
            self.bytes.extend_from_slice(&chunk[..length]);
            self.output.consume(length);
            if complete {
                return Ok(std::mem::take(&mut self.bytes));
            }
        }
    }
}

/// How much of a burst the reader takes in while the Turn commits what it
/// already handled: up to this many frames, in the space of two of the largest.
const QUEUED_FRAMES: usize = 64;
const QUEUED_BYTES: usize = 2 * FRAME_LIMIT;

/// A bounded stdout reader shared by idle, settings and active Turn handling.
/// A prompt fence sends already readable frames to the attachment. It tags a
/// partial earlier frame so the adapter can handle it without feeding a Turn.
type RoutedFrame = Result<(Vec<u8>, bool), JsonlReadFailure>;

enum ReaderCommand {
    Fence(oneshot::Sender<()>),
    UnobservedIdle(oneshot::Sender<()>),
}

/// A frame and the space it holds until it is taken.
struct Queued {
    frame: RoutedFrame,
    _space: OwnedSemaphorePermit,
}

/// The reader's end of the queue.
struct FrameQueue {
    frames: mpsc::Sender<Queued>,
    space: Arc<Semaphore>,
}

impl FrameQueue {
    /// Room for a frame of `bytes`. Dropped, it holds none. `None` once
    /// nothing reads the queue.
    async fn room(&self, bytes: usize) -> Option<(mpsc::Permit<'_, Queued>, OwnedSemaphorePermit)> {
        let bytes = bytes.min(QUEUED_BYTES) as u32;
        let space = tokio::select! {
            space = self.space.clone().acquire_many_owned(bytes) => space.ok()?,
            () = self.frames.closed() => return None,
        };
        Some((self.frames.reserve().await.ok()?, space))
    }

    /// Queue `frame`; whether another may follow it.
    async fn send(&self, frame: RoutedFrame) -> bool {
        let Some((slot, space)) = self.room(size(&frame)).await else {
            return false;
        };
        let more = frame.is_ok();
        slot.send(Queued {
            frame,
            _space: space,
        });
        more
    }
}

fn size(frame: &RoutedFrame) -> usize {
    frame.as_ref().map_or(0, |(bytes, _)| bytes.len())
}

pub struct RuntimeOutput {
    frames: mpsc::Receiver<Queued>,
    /// Why the output ended, met while queued frames were discarded.
    failed: Option<JsonlReadFailure>,
    reader_commands: mpsc::Sender<ReaderCommand>,
    reader: JoinHandle<()>,
}

impl RuntimeOutput {
    pub fn new(output: impl AsyncRead + Unpin + Send + 'static) -> Self {
        let (send, frames) = mpsc::channel(QUEUED_FRAMES);
        let send = FrameQueue {
            frames: send,
            space: Arc::new(Semaphore::new(QUEUED_BYTES)),
        };
        let (reader_commands, mut commands) = mpsc::channel(1);
        let reader = tokio::spawn(async move {
            let mut output = JsonlReader::new(output);
            let mut old_partial = false;
            let mut discard = false;
            let mut frame: Option<RoutedFrame> = None;
            loop {
                tokio::select! {
                    biased;
                    command = commands.recv() => match command {
                        Some(ReaderCommand::Fence(ack)) => {
                            discard = false;
                            if let Some(frame) = frame.take()
                                && !send.send(frame).await { break }
                            if !drain_ready(&mut output, &send).await { break }
                            old_partial = !output.bytes.is_empty();
                            let _ = ack.send(());
                        }
                        Some(ReaderCommand::UnobservedIdle(ack)) => {
                            discard = true;
                            if frame.as_ref().is_some_and(Result::is_ok) {
                                frame = None;
                            }
                            let _ = ack.send(());
                        }
                        None => break,
                    },
                    result = output.read_frame(), if frame.is_none() => {
                        if result.is_err() || !discard {
                            frame = Some(result.map(|bytes| (bytes, std::mem::take(&mut old_partial))));
                        }
                    }
                    room = send.room(frame.as_ref().map_or(0, size)), if frame.is_some() => {
                        let Some((slot, space)) = room else { break };
                        let next = frame.take().expect("a frame to send");
                        let failed = next.is_err();
                        slot.send(Queued { frame: next, _space: space });
                        if failed { break }
                    }
                }
            }
        });
        Self {
            frames,
            failed: None,
            reader_commands,
            reader,
        }
    }

    pub async fn read_routed(&mut self) -> RoutedFrame {
        if let Some(failure) = self.failed.take() {
            return Err(failure);
        }
        self.frames
            .recv()
            .await
            .map_or(Err(JsonlReadFailure::Closed), |queued| queued.frame)
    }

    fn try_read(&mut self) -> Option<RoutedFrame> {
        if let Some(failure) = self.failed.take() {
            return Some(Err(failure));
        }
        self.frames.try_recv().ok().map(|queued| queued.frame)
    }

    pub async fn read_frame(&mut self) -> Result<Vec<u8>, JsonlReadFailure> {
        self.read_routed().await.map(|(bytes, _)| bytes)
    }

    pub async fn before_prompt(
        &mut self,
        mut attachment_frame: impl FnMut(&[u8]),
    ) -> Result<(), JsonlReadFailure> {
        self.before_prompt_until(|bytes| {
            attachment_frame(bytes);
            false
        })
        .await
    }

    /// Leave the remaining frames in order when the caller finds work it must
    /// hand off before proceeding. Any partial idle frame keeps its fence tag.
    pub async fn before_prompt_until(
        &mut self,
        mut stop_at: impl FnMut(&[u8]) -> bool,
    ) -> Result<(), JsonlReadFailure> {
        let (acknowledge, acknowledged) = oneshot::channel();
        let commands = self.reader_commands.clone();
        let fence = async move {
            // An earlier fence may still be draining when a caller starts
            // another. Keep reading while waiting to send this request.
            let _ = commands.send(ReaderCommand::Fence(acknowledge)).await;
            acknowledged.await
        };
        tokio::pin!(fence);
        loop {
            tokio::select! {
                biased;
                result = &mut fence => {
                    if result.is_err() {
                        loop {
                            if stop_at(&self.read_frame().await?) { return Ok(()) }
                        }
                    }
                    while let Some(frame) = self.try_read() {
                        if stop_at(&frame?.0) { return Ok(()) }
                    }
                    return Ok(());
                }
                frame = self.read_frame() => {
                    if stop_at(&frame?) { return Ok(()) }
                },
            }
        }
    }

    /// Standalone adapter callers may leave the runtime idle without a task
    /// owner. Drain their stdout without requiring a consumer in that mode.
    pub async fn start_unobserved_idle(&mut self) {
        let (ack, received) = oneshot::channel();
        if self
            .reader_commands
            .send(ReaderCommand::UnobservedIdle(ack))
            .await
            .is_ok()
        {
            let _ = received.await;
        }
        // The reader drops what comes from here on; what it had queued goes
        // too, except the reason the output ended.
        while let Some(frame) = self.try_read() {
            if let Err(failure) = frame {
                self.failed = Some(failure);
                break;
            }
        }
    }

    pub async fn discard_until_eof(&mut self) -> Result<(), JsonlReadFailure> {
        loop {
            self.read_frame().await?;
        }
    }
}

impl Drop for RuntimeOutput {
    fn drop(&mut self) {
        self.reader.abort();
    }
}

async fn drain_ready<R: AsyncRead + Unpin>(
    output: &mut JsonlReader<R>,
    frames: &FrameQueue,
) -> bool {
    loop {
        let result = {
            let mut frame = pin!(output.read_frame());
            poll_fn(|cx| {
                Poll::Ready(match frame.as_mut().poll(cx) {
                    Poll::Ready(frame) => Some(frame),
                    Poll::Pending => None,
                })
            })
            .await
        };
        let Some(result) = result else { return true };
        if !frames.send(result.map(|bytes| (bytes, true))).await {
            return false;
        }
    }
}

/// Encode one message as a newline-terminated line of at most `FRAME_LIMIT`
/// bytes before the newline.
pub fn encode_jsonl_line(message: &Value) -> Result<Vec<u8>, JsonlWriteFailure> {
    let mut bytes =
        serde_json::to_vec(message).map_err(|e| JsonlWriteFailure::Encode(e.to_string()))?;
    if bytes.len() > FRAME_LIMIT {
        return Err(JsonlWriteFailure::Oversized);
    }
    bytes.push(b'\n');
    Ok(bytes)
}

/// Lines queued for a provider's stdin, written whole and in order. Writing
/// is cancel-safe: a write dropped part way keeps what it had not written,
/// and the next write sends that first, so no frame is torn or lost
/// (GEN-302, fifth outside review).
#[derive(Default)]
pub struct PendingLines {
    bytes: Vec<u8>,
    written: usize,
}

impl PendingLines {
    /// Queue one encoded line after whatever is still unwritten.
    pub fn push(&mut self, line: &[u8]) {
        self.bytes.drain(..self.written);
        self.written = 0;
        self.bytes.extend_from_slice(line);
    }

    pub fn is_empty(&self) -> bool {
        self.written == self.bytes.len()
    }

    /// Write everything queued within 1 second. Each single write either
    /// writes some bytes, which are then counted, or none, so dropping this
    /// at any await point loses nothing.
    pub async fn write_to<W: AsyncWrite + Unpin>(
        &mut self,
        input: &mut W,
    ) -> Result<(), JsonlWriteFailure> {
        if self.is_empty() {
            return Ok(());
        }
        timeout(WRITE_TIMEOUT, async {
            while !self.is_empty() {
                let written = input.write(&self.bytes[self.written..]).await?;
                if written == 0 {
                    return Err(io::Error::from(io::ErrorKind::WriteZero));
                }
                self.written += written;
            }
            self.bytes.clear();
            // A large frame, such as a prompt with images, would otherwise
            // keep its up to 8 MiB buffer for the life of the connection.
            self.bytes.shrink_to(RETAINED_LINE_CAPACITY);
            self.written = 0;
            Ok(())
        })
        .await
        .map_err(|_| JsonlWriteFailure::TimedOut)?
        .map_err(JsonlWriteFailure::Io)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncWriteExt;

    /// A connection idle after one large prompt holds no large buffer
    /// (GEN-302, sixth outside review).
    #[tokio::test]
    async fn written_lines_leave_no_large_buffer_behind() {
        let (mut writer, mut reader) = tokio::io::duplex(64 * 1024);
        let drained = tokio::spawn(async move {
            let mut bytes = vec![];
            tokio::io::AsyncReadExt::read_to_end(&mut reader, &mut bytes)
                .await
                .map(|_| bytes.len())
        });
        let mut lines = PendingLines::default();
        lines.push(&vec![b'x'; 4 << 20]);
        lines.write_to(&mut writer).await.ok().expect("written");
        assert!(lines.is_empty());
        assert!(
            lines.bytes.capacity() <= RETAINED_LINE_CAPACITY,
            "kept {} bytes",
            lines.bytes.capacity()
        );
        drop(writer);
        assert_eq!(drained.await.unwrap().unwrap(), 4 << 20);
    }

    #[tokio::test]
    async fn successive_partial_fences_keep_draining_in_order() {
        let (mut writer, reader) = tokio::io::duplex(128);
        writer
            .write_all(b"one\ntwo\nthree\nfour\nfive\n")
            .await
            .unwrap();
        let mut output = RuntimeOutput::new(reader);
        tokio::time::timeout(std::time::Duration::from_secs(1), async {
            for expected in [
                b"one\n".as_slice(),
                b"two\n",
                b"three\n",
                b"four\n",
                b"five\n",
            ] {
                let mut seen = false;
                let read = output
                    .before_prompt_until(|bytes| {
                        assert_eq!(bytes, expected);
                        seen = true;
                        true
                    })
                    .await;
                assert!(read.is_ok());
                assert!(seen);
            }
        })
        .await
        .expect("fences and reads must make progress together");
    }

    /// While the Turn commits, a burst queues up, so the next round takes many
    /// frames at once; the queue is bounded by bytes as well.
    #[tokio::test]
    async fn a_burst_is_taken_in_few_rounds_within_the_byte_bound() {
        let (mut writer, reader) = tokio::io::duplex(1024 * 1024);
        let mut output = RuntimeOutput::new(reader);
        for index in 0..1000 {
            writer
                .write_all(format!("{index}\n").as_bytes())
                .await
                .unwrap();
        }
        let (mut rounds, mut next) = (0, 0);
        while next < 1000 {
            let mut frame = Some(output.read_routed().await);
            rounds += 1;
            while let Some(Ok((bytes, _))) = frame {
                assert_eq!(bytes, format!("{next}\n").as_bytes());
                next += 1;
                frame = output.try_read();
            }
            // The commit, during which the reader goes on.
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        assert!(rounds <= 40, "{rounds} rounds for 1000 frames");

        const LARGE: usize = 4 << 20;
        let line = [vec![b'x'; LARGE - 1], vec![b'\n']].concat();
        let sent = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = sent.clone();
        let sending = tokio::spawn(async move {
            for _ in 0..12 {
                writer.write_all(&line).await.unwrap();
                counted.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
        });
        tokio::time::sleep(Duration::from_millis(300)).await;
        let ahead = sent.load(std::sync::atomic::Ordering::Relaxed) * LARGE;
        assert!(ahead <= QUEUED_BYTES + 2 * LARGE, "{ahead} bytes ahead");
        for _ in 0..12 {
            assert_eq!(output.read_frame().await.ok().unwrap().len(), LARGE);
        }
        sending.await.unwrap();
    }

    /// Frames queued before an unobserved idle wait never reach the next
    /// prompt, but the reason the output ended is kept.
    #[tokio::test]
    async fn an_unobserved_idle_drops_what_was_queued_and_keeps_the_failure() {
        let (mut writer, reader) = tokio::io::duplex(1024);
        let mut output = RuntimeOutput::new(reader);
        writer.write_all(b"one\ntwo\nthree\n").await.unwrap();
        tokio::time::sleep(Duration::from_millis(20)).await;
        output.start_unobserved_idle().await;
        let mut seen = 0;
        output.before_prompt(|_| seen += 1).await.ok().unwrap();
        assert_eq!(seen, 0);
        writer.write_all(b"four\n").await.unwrap();
        assert_eq!(output.read_frame().await.ok().unwrap(), b"four\n");
        drop(writer);
        tokio::time::sleep(Duration::from_millis(20)).await;
        output.start_unobserved_idle().await;
        assert!(matches!(
            output.read_frame().await,
            Err(JsonlReadFailure::Closed)
        ));
    }
}
