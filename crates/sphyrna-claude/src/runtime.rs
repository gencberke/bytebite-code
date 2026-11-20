use serde_json::{Value, json};
use sphyrna_provider::RuntimeRegistry;
use sphyrna_runtime::{Input, Job, Output};
use std::{path::Path, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    time::timeout,
};

const LIMIT: usize = 8 * 1024 * 1024;
pub struct Runtime {
    pub job: Job,
    input: Option<Input>,
    output: BufReader<Output>,
    bytes: Vec<u8>,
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
            output: BufReader::new(output),
            bytes: vec![],
            transport_failed: false,
        })
    }
    pub async fn write(&mut self, value: &Value) -> Result<(), String> {
        let mut bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
        if bytes.len() > LIMIT {
            return Err("Claude request exceeds 8 MiB".into());
        }
        bytes.push(b'\n');
        timeout(
            Duration::from_secs(1),
            self.input
                .as_mut()
                .ok_or("Claude stdin closed")?
                .write_all(&bytes),
        )
        .await
        .map_err(|_| "Claude pipe write timed out".to_string())?
        .map_err(|e| {
            self.transport_failed = true;
            format!("Claude pipe write: {e}")
        })
    }
    pub async fn read(&mut self) -> Result<Value, String> {
        loop {
            let chunk = self.output.fill_buf().await.map_err(|e| {
                self.transport_failed = true;
                format!("Claude output: {e}")
            })?;
            if chunk.is_empty() {
                self.transport_failed = true;
                return Err("Claude ended without a result".into());
            }
            let n = chunk
                .iter()
                .position(|c| *c == b'\n')
                .map_or(chunk.len(), |i| i + 1);
            if self.bytes.len() + n > LIMIT {
                return Err("Claude protocol frame exceeds 8 MiB".into());
            }
            let complete = chunk[n - 1] == b'\n';
            self.bytes.extend_from_slice(&chunk[..n]);
            self.output.consume(n);
            if complete {
                return serde_json::from_slice(&std::mem::take(&mut self.bytes))
                    .map_err(|e| format!("Claude protocol: invalid JSON: {e}"));
            }
        }
    }
    pub async fn initialize(&mut self) -> Result<Value, String> {
        self.write(&json!({"type":"control_request","request_id":"sphyrna:init","request":{"subtype":"initialize"}})).await?;
        timeout(Duration::from_secs(15), async {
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
    pub fn cleanup(&mut self) -> Result<(), String> {
        self.close();
        self.job.cleanup()
    }
}
