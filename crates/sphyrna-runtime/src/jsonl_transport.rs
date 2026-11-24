use crate::{FRAME_LIMIT, Job};
use serde_json::Value;
use std::{
    future::{Future, poll_fn},
    io,
    pin::pin,
    task::Poll,
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader},
    sync::{mpsc, oneshot},
    task::JoinHandle,
    time::{interval, timeout},
};

const WRITE_TIMEOUT: Duration = Duration::from_secs(1);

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
            let length = chunk
                .iter()
                .position(|c| *c == b'\n')
                .map_or(chunk.len(), |n| n + 1);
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

enum FrameRouting {
    Idle,
    Protocol,
}

/// A runtime's stdout reader runs independently of its protocol and stdin.
/// Keep at most one queued frame and one in flight, with pipe backpressure.
pub struct RuntimeOutput {
    frames: mpsc::Receiver<Result<Vec<u8>, JsonlReadFailure>>,
    routing: mpsc::Sender<(FrameRouting, oneshot::Sender<()>)>,
    reader: JoinHandle<()>,
}

impl RuntimeOutput {
    pub fn new(output: impl AsyncRead + Unpin + Send + 'static) -> Self {
        let (send, frames) = mpsc::channel(1);
        let (routing, mut routes) = mpsc::channel::<(FrameRouting, oneshot::Sender<()>)>(1);
        let reader = tokio::spawn(async move {
            let mut output = JsonlReader::new(output);
            let mut idle = false;
            let mut discard_partial = false;
            let mut frame = None;
            loop {
                tokio::select! {
                    biased;
                    route = routes.recv() => {
                        let Some((route, ack)) = route else { break };
                        if matches!(frame, Some(Err(_))) {
                            // The waiting caller can take the failure from stdout.
                            continue;
                        }
                        frame = None;
                        idle = matches!(route, FrameRouting::Idle);
                        if idle {
                            let _ = ack.send(());
                        } else {
                            if !discard_ready(&mut output, ack, &send).await {
                                break;
                            }
                            discard_partial = !output.bytes.is_empty();
                        }
                    }
                    result = output.read_frame(), if frame.is_none() => {
                        if result.is_err() || (!idle && !std::mem::take(&mut discard_partial)) {
                            frame = Some(result);
                        }
                    }
                    permit = send.reserve(), if frame.is_some() => {
                        let Ok(permit) = permit else { break };
                        let next = frame.take().expect("a frame to send");
                        let failed = next.is_err();
                        permit.send(next);
                        if failed {
                            break;
                        }
                    }
                }
            }
        });
        Self {
            frames,
            routing,
            reader,
        }
    }

    pub async fn read_frame(&mut self) -> Result<Vec<u8>, JsonlReadFailure> {
        self.frames
            .recv()
            .await
            .unwrap_or(Err(JsonlReadFailure::Closed))
    }

    /// Drain stdout without delivering frames to a Turn or attachment.
    /// An EOF or frame-limit failure stays available to the runtime owner.
    pub async fn start_idle(&mut self) {
        let (ack, received) = oneshot::channel();
        if self.routing.send((FrameRouting::Idle, ack)).await.is_ok() {
            let _ = received.await;
        }
    }

    /// Consume frames already available before a prompt can produce output.
    /// The reader acknowledges after dropping its in-flight frame and any
    /// immediately readable data. A partial old frame stays subject to the
    /// frame limit and is discarded when its newline arrives.
    pub async fn discard_before_prompt(&mut self) -> Result<(), JsonlReadFailure> {
        let (acknowledge, acknowledged) = oneshot::channel();
        let _ = self
            .routing
            .send((FrameRouting::Protocol, acknowledge))
            .await;
        tokio::pin!(acknowledged);
        loop {
            tokio::select! {
                biased;
                result = &mut acknowledged => {
                    if result.is_err() {
                        return self.discard_until_eof().await;
                    }
                    // The bounded queue may still contain a frame from before
                    // the acknowledgment. No prompt has been written yet.
                    if let Ok(frame) = self.frames.try_recv() {
                        frame?;
                    }
                    return Ok(());
                }
                frame = self.read_frame() => { frame?; }
            }
        }
    }

    pub async fn discard_until_eof(&mut self) -> Result<(), JsonlReadFailure> {
        loop {
            self.read_frame().await?;
        }
    }

    /// A descendant may still hold stdout after the provider root exits.
    pub async fn wait_for_exit(&mut self, job: &Job) -> JsonlReadFailure {
        let mut monitor = interval(Duration::from_millis(200));
        loop {
            tokio::select! {
                biased;
                _ = monitor.tick() => {
                    if job.root_exited() {
                        return JsonlReadFailure::Closed;
                    }
                }
                result = self.read_frame() => {
                    if let Err(error) = result {
                        return error;
                    }
                }
            }
        }
    }
}

impl Drop for RuntimeOutput {
    fn drop(&mut self) {
        self.reader.abort();
    }
}

async fn discard_ready<R: AsyncRead + Unpin>(
    output: &mut JsonlReader<R>,
    acknowledge: oneshot::Sender<()>,
    frames: &mpsc::Sender<Result<Vec<u8>, JsonlReadFailure>>,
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
        match result {
            Some(Ok(_)) => {}
            Some(Err(error)) => {
                let _ = frames.send(Err(error)).await;
                return false;
            }
            None => {
                let _ = acknowledge.send(());
                return true;
            }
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

/// Write one encoded line to the provider's stdin within 1 second.
pub async fn write_jsonl_line<W: AsyncWrite + Unpin>(
    input: &mut W,
    line: &[u8],
) -> Result<(), JsonlWriteFailure> {
    timeout(WRITE_TIMEOUT, input.write_all(line))
        .await
        .map_err(|_| JsonlWriteFailure::TimedOut)?
        .map_err(JsonlWriteFailure::Io)
}
