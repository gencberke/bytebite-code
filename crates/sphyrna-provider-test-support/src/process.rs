use crate::PeerCommand;
use async_trait::async_trait;
use sphyrna_provider::{
    Provider, ProviderControl, ProviderDescriptor, StartRequest, protocol::ProviderEvent,
};
use std::{path::PathBuf, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::Command,
    sync::mpsc,
    time::{self, Instant},
};

const MAX_FRAME: usize = 64 * 1024;

#[derive(Clone)]
pub struct ProcessProvider {
    pub executable: PathBuf,
    pub scenario: String,
    pub control_dir: Option<PathBuf>,
    pub idle_timeout: Duration,
    pub interrupt_timeout: Duration,
}

impl ProcessProvider {
    pub fn new(executable: PathBuf) -> Self {
        Self {
            executable,
            scenario: "success".into(),
            control_dir: None,
            idle_timeout: Duration::from_secs(30),
            interrupt_timeout: Duration::from_secs(5),
        }
    }
}

async fn frame(
    reader: &mut (impl AsyncBufReadExt + Unpin),
    bytes: &mut Vec<u8>,
) -> Result<Option<Vec<u8>>, String> {
    loop {
        let chunk = reader
            .fill_buf()
            .await
            .map_err(|e| format!("Provider output: {e}"))?;
        if chunk.is_empty() {
            return if bytes.is_empty() {
                Ok(None)
            } else {
                Err("Provider protocol: incomplete JSON line".into())
            };
        }
        let len = chunk
            .iter()
            .position(|c| *c == b'\n')
            .map_or(chunk.len(), |p| p + 1);
        if bytes.len() + len > MAX_FRAME {
            return Err("Provider protocol: frame exceeds 64 KiB".into());
        }
        let complete = chunk[len - 1] == b'\n';
        bytes.extend_from_slice(&chunk[..len]);
        reader.consume(len);
        if complete {
            return Ok(Some(std::mem::take(bytes)));
        }
    }
}

#[async_trait]
impl Provider for ProcessProvider {
    fn for_turn(&self) -> std::sync::Arc<dyn Provider> {
        std::sync::Arc::new(self.clone())
    }
    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: "Scripted fake provider".into(),
            requires_setup: false,
            runtime_mode: "Scripted peer".into(),
            capabilities: sphyrna_contracts::ProviderCapabilities {
                continuation: self.scenario.starts_with("queue")
                    || self.scenario.starts_with("question"),
                interrupt: true,
                questions: self.scenario.starts_with("question"),
                ..Default::default()
            },
        }
    }
    async fn run(
        &self,
        request: StartRequest,
        mut controls: mpsc::UnboundedReceiver<ProviderControl>,
        events: mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<(), String> {
        let mut command = Command::new(&self.executable);
        command
            .arg("--scenario")
            .arg(&self.scenario)
            .current_dir(&request.workspace)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        if let Some(dir) = &self.control_dir {
            command.arg("--control-dir").arg(dir);
        }
        let mut child = command
            .spawn()
            .map_err(|e| format!("Could not launch fake provider: {e}"))?;
        let mut input = child.stdin.take().unwrap();
        let mut output = BufReader::new(child.stdout.take().unwrap());
        let mut bytes = Vec::new();
        let mut interrupt_error = None;
        let result = async {
            let start = serde_json::to_vec(&PeerCommand::Start { text: request.text, conversation_reference: request.conversation_reference, model_selection: request.model_selection }).unwrap();
            time::timeout(Duration::from_secs(1), async {
                input.write_all(&start).await?;
                input.write_all(b"\n").await
            }).await.map_err(|_| "Provider input timed out".to_string())?
                .map_err(|e| format!("Provider input: {e}"))?;
            let mut idle = Instant::now() + self.idle_timeout;
            let mut interrupt_deadline = None;
            loop {
                let deadline = interrupt_deadline.map_or(idle, |stop: Instant| stop.min(idle));
                tokio::select! {
                    biased;
                    // Neither ready stdout nor repeated controls may starve a Stop deadline.
                    _ = time::sleep_until(deadline) => return Err(if interrupt_deadline.is_some() { format!("Provider did not settle within {:?} of Stop", self.interrupt_timeout) } else { "Provider output timed out".into() }),
                    control = controls.recv() => match control {
                        Some(ProviderControl::Interrupt) => {
                            if interrupt_deadline.is_none() {
                                let stop = Instant::now() + self.interrupt_timeout;
                                interrupt_deadline = Some(stop);
                                let write_deadline = stop.min(Instant::now() + Duration::from_secs(1));
                                interrupt_error = match time::timeout_at(write_deadline, input.write_all(b"{\"kind\":\"interrupt\"}\n")).await {
                                    Ok(Ok(())) => None,
                                    Ok(Err(error)) => Some(format!("Provider interrupt: {error}")),
                                    Err(_) => Some("Provider interrupt input timed out".into()),
                                };
                                // Closed input can race already-written final text/Completed.
                                // Keep reading stdout; only a terminal frame settles normally.
                                // EOF/protocol/deadline failures retain this control error.
                            }
                        },
                        Some(ProviderControl::Shutdown) | None => return Ok(false),
                        Some(ProviderControl::Steer { .. }) => return Err("Fake provider does not support steering".into()),
                        Some(ProviderControl::Answer { .. }) => return Err("Fake provider does not support approvals".into()),
                        Some(ProviderControl::AnswerQuestion { reference, answers, permit }) => {
                            // Claim the permit where the write begins.
                            if interrupt_deadline.is_none() && permit.try_submit() {
                                let answer = serde_json::to_vec(&PeerCommand::AnswerQuestion { reference, answers }).unwrap();
                                time::timeout(Duration::from_secs(1), async {
                                    input.write_all(&answer).await?;
                                    input.write_all(b"\n").await
                                }).await.map_err(|_| "Provider input timed out".to_string())?
                                    .map_err(|e| format!("Provider input: {e}"))?;
                            }
                        },
                    },
                    line = frame(&mut output, &mut bytes) => {
                        let Some(line) = line? else {
                            let status = time::timeout(Duration::from_secs(1), child.wait()).await
                                .map_err(|_| "Provider closed output without exiting".to_string())?
                                .map_err(|e| format!("Provider wait: {e}"))?;
                            return Err(format!("Provider exited without a terminal event ({status})"));
                        };
                        let event: ProviderEvent = serde_json::from_slice(&line).map_err(|e| format!("Provider protocol: invalid JSON event: {e}"))?;
                        let terminal = matches!(event, ProviderEvent::Terminal { .. });
                        if events.send(event).is_err() { return Ok(false); }
                        if terminal { return Ok(true); }
                        idle = Instant::now() + self.idle_timeout;
                    },

                }
            }
        }.await;
        // A terminal frame settles the Turn; it does not transfer process ownership.
        // Shutdown/errors kill immediately; a terminal peer gets a bounded graceful exit.
        drop(input);
        if matches!(result, Ok(true)) {
            let grace = if self.scenario == "queue-cleanup"
                && self
                    .control_dir
                    .as_ref()
                    .is_some_and(|dir| dir.join("hold-native-cleanup").exists())
            {
                Duration::from_secs(15)
            } else {
                Duration::from_secs(1)
            };
            if time::timeout(grace, child.wait()).await.is_err() {
                let _ = child.kill().await;
            }
        } else {
            let _ = child.kill().await;
        }
        let _ = child.wait().await;
        result.map(|_| ()).map_err(|error| match interrupt_error {
            Some(interrupt) => format!("{error}; {interrupt}"),
            None => error,
        })
    }
}
