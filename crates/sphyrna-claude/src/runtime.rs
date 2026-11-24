use serde_json::{Value, json};
use sphyrna_provider::{ProviderControl, RuntimeRegistry, execution::FollowupSettings};
use sphyrna_runtime::{
    Input, Job, JsonlReadFailure, JsonlWriteFailure, RuntimeOutput, encode_jsonl_line,
    write_jsonl_line,
};
use std::{path::Path, sync::Arc, time::Duration};
use tokio::{sync::mpsc, time::timeout};
use uuid::Uuid;

const CONTROL_TIMEOUT: Duration = Duration::from_secs(15);

pub struct Runtime {
    pub job: Job,
    input: Option<Input>,
    output: RuntimeOutput,
    transport_failed: bool,
}
impl Runtime {
    pub async fn spawn(
        executable: &Path,
        workspace: &Path,
        args: &[&str],
        registry: Option<Arc<dyn RuntimeRegistry>>,
        home_environment: Option<(&str, &Path)>,
    ) -> Result<Self, String> {
        let (job, input, output) =
            Job::spawn(executable, workspace, args, registry, home_environment).await?;
        Ok(Self {
            job,
            input: Some(input),
            output: RuntimeOutput::new(output),
            transport_failed: false,
        })
    }
    pub async fn write(&mut self, value: &Value) -> Result<(), String> {
        let line = encode_jsonl_line(value).map_err(|failure| match failure {
            JsonlWriteFailure::Encode(error) => error,
            _ => "Claude request exceeds 8 MiB".into(),
        })?;
        let input = self.input.as_mut().ok_or("Claude stdin closed")?;
        write_jsonl_line(input, &line)
            .await
            .map_err(|failure| match failure {
                JsonlWriteFailure::Io(e) => {
                    self.transport_failed = true;
                    format!("Claude pipe write: {e}")
                }
                _ => "Claude pipe write timed out".into(),
            })
    }
    pub async fn read(&mut self) -> Result<Value, String> {
        let bytes = self
            .output
            .read_frame()
            .await
            .map_err(|failure| self.read_error(failure))?;
        serde_json::from_slice(&bytes).map_err(|e| format!("Claude protocol: invalid JSON: {e}"))
    }
    fn read_error(&mut self, failure: JsonlReadFailure) -> String {
        match failure {
            JsonlReadFailure::Io(e) => {
                self.transport_failed = true;
                format!("Claude output: {e}")
            }
            JsonlReadFailure::Closed => {
                self.transport_failed = true;
                "Claude ended without a result".into()
            }
            JsonlReadFailure::Oversized => "Claude protocol frame exceeds 8 MiB".into(),
        }
    }
    pub async fn discard_before_prompt(&mut self) -> Result<(), String> {
        self.output
            .discard_before_prompt()
            .await
            .map_err(|failure| self.read_error(failure))
    }
    pub async fn start_idle(&mut self) {
        self.output.start_idle().await;
    }
    pub async fn wait_for_exit(&mut self) -> String {
        match self.output.wait_for_exit(&self.job).await {
            JsonlReadFailure::Closed => "Claude runtime exited".into(),
            failure => self.read_error(failure),
        }
    }
    pub async fn initialize(&mut self) -> Result<Value, String> {
        self.write(&json!({"type":"control_request","request_id":"sphyrna:init","request":{"subtype":"initialize"}})).await?;
        timeout(CONTROL_TIMEOUT, async {
            for _ in 0..1024 {
                let frame = self.read().await?;
                if frame["type"] == "result" {
                    return Err(format!("Claude initialization failed: {}", frame["errors"]));
                }
                if frame["type"] == "control_response"
                    && frame["response"]["request_id"] == "sphyrna:init"
                {
                    if frame["response"]["subtype"] != "success" {
                        return Err(format!(
                            "Claude initialization failed: {}",
                            frame["response"]
                        ));
                    }
                    return frame["response"]
                        .get("response")
                        .filter(|v| v.is_object())
                        .cloned()
                        .ok_or("Claude initialization returned an invalid response".into());
                }
                if frame["type"] == "control_request" {
                    return Err(
                        "Claude sent an unsupported blocking request during initialization".into(),
                    );
                }
            }
            Err("Claude sent excessive frames during initialization".into())
        })
        .await
        .map_err(|_| "Claude initialization timed out".to_string())?
    }
    pub async fn acknowledge_setting(
        &mut self,
        setting: &str,
        requested: &str,
        request: Value,
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
    ) -> Result<FollowupSettings, String> {
        let id = Uuid::new_v4().to_string();
        self.write(&json!({"type":"control_request","request_id":id,"request":request}))
            .await?;
        let response = timeout(CONTROL_TIMEOUT, async {
            loop {
                let frame = tokio::select! {
                    biased;
                    control = controls.recv() => {
                        match control {
                            Some(ProviderControl::Interrupt | ProviderControl::Shutdown) | None => {
                                return Ok(FollowupSettings::Interrupted);
                            }
                            _ => continue,
                        }
                    }
                    result = self.read() => result?,
                };
                let response = &frame["response"];
                if frame["type"] == "control_response" && response["request_id"] == id {
                    return Ok(if response["subtype"] == "success" {
                        FollowupSettings::Ready
                    } else {
                        FollowupSettings::Rejected(format!(
                            "Claude {setting} mismatch: requested {requested}, the live change was refused"
                        ))
                    });
                }
            }
        })
        .await;
        response.unwrap_or_else(|_| {
            Ok(FollowupSettings::Rejected(format!(
                "Claude {setting} mismatch: requested {requested}, the live change timed out"
            )))
        })
    }
    pub async fn failure_detail(&mut self) -> Option<String> {
        if self.transport_failed || self.job.root_exited() {
            self.job.failure_detail().await
        } else {
            None
        }
    }
    pub fn close(&mut self) {
        self.input.take();
    }
    pub async fn drain(&mut self) {
        let _ = self.output.discard_until_eof().await;
    }
    pub async fn cleanup(&mut self) -> Result<(), String> {
        self.close();
        let cleanup = self.job.cleanup_async();
        tokio::pin!(cleanup);
        tokio::select! {
            result = &mut cleanup => result,
            _ = self.output.discard_until_eof() => cleanup.await,
        }
    }
}
