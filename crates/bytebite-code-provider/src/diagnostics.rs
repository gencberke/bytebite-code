//! Only these closed categories can cross the provider diagnostic boundary.
//! In particular an error, method, id or message from the wire is never a field.
use serde::Serialize;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LimitWindowKind {
    Session,
    Weekly,
    Monthly,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LimitSource {
    Check,
    Open,
    Manual,
    Interval,
    Stream,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Event {
    Activity {
        operation: Operation,
        phase: Phase,
    },
    #[serde(rename_all = "camelCase")]
    LimitReading {
        source: LimitSource,
        kind: LimitWindowKind,
        scoped: bool,
        used_percent_tenths: u16,
        resets_at_s: Option<i64>,
    },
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

/// Auxiliary work shares the transport's process-local sequence allocator,
/// but has its own stream. No account, conversation or process IDs.
pub fn next_connection() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Operation {
    Title,
    DashboardRecap,
    DashboardAsk,
    DashboardDraft,
    LimitsCheck,
    LimitsOpen,
    LimitsManual,
    LimitsInterval,
    LimitResume,
    RestartResume,
    NativeChild,
    NativeChildReopened,
    DelegatedTurn,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    Started,
    Attempted,
    Succeeded,
    Failed,
    Cancelled,
    Reused,
    Joined,
    Observed,
    Admitted,
}

pub struct Activity {
    sink: Sink,
    agent: Agent,
    operation: Operation,
    connection: u64,
    sequence: AtomicU64,
    pending: AtomicBool,
}

impl Activity {
    pub fn new(sink: Sink, agent: Agent, operation: Operation) -> Self {
        Self {
            sink,
            agent,
            operation,
            connection: next_connection(),
            sequence: AtomicU64::new(0),
            pending: AtomicBool::new(false),
        }
    }

    /// The caller emits phases in order. A title adapter can mark the
    /// attempt after its isolated preflight, before launching the command.
    pub fn record(&self, phase: Phase) {
        self.pending.store(
            matches!(phase, Phase::Started | Phase::Attempted),
            Ordering::Relaxed,
        );
        (self.sink)(Record {
            agent: self.agent,
            connection: self.connection,
            sequence: self.sequence.fetch_add(1, Ordering::Relaxed) + 1,
            event: Event::Activity {
                operation: self.operation,
                phase,
            },
        });
    }
}

impl Drop for Activity {
    fn drop(&mut self) {
        if self.pending.load(Ordering::Relaxed) {
            self.record(Phase::Cancelled);
        }
    }
}
