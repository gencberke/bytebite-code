use crate::FRAME_LIMIT;
use serde_json::Value;
use std::{io, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader},
    time::timeout,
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
