//! Only these closed categories can cross the provider diagnostic boundary.
//! In particular an error, method, id or message from the wire is never a field.
use serde::Serialize;
use std::sync::Arc;

pub type Sink = Arc<dyn Fn(Record) + Send + Sync>;

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Agent {
    Codex,
    Claude,
    Antigravity,
    OpenCode,
    OtherAcp,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Frame {
    Initialize,
    Start,
    Resume,
    Prompt,
    Cancel,
    Request,
    Notification,
    Reply,
    Refusal,
    Retrying,
    Completed,
    Interrupted,
    Failed,
    Unknown,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Event {
    Opened,
    LaunchFailed,
    TransportFailed,
    Queued(Frame),
    Written(Frame),
    Received(Frame),
    InvalidFrame,
    OversizedInput,
    OversizedOutput,
    EncodeFailed,
    WriteTimedOut,
    WriteFailed,
    ReadFailed,
    OutputClosed,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub agent: Agent,
    /// Process-local, independent of any provider or application identifier.
    pub connection: u64,
    pub sequence: u64,
    pub event: Event,
}
