use serde_json::{Value, json};
use sphyrna_contracts::BackgroundTaskKind;
use sphyrna_provider::background_task::{
    BackgroundChannel, BackgroundControl, BackgroundEvent, DescribedTask,
};
use std::{collections::HashMap, time::Duration};
use tokio::time::Instant;
use uuid::Uuid;

#[derive(Default)]
pub(crate) struct TaskFrames {
    pub channel: Option<BackgroundChannel>,
    pub conversation: Option<String>,
    pending: HashMap<String, (BackgroundControl, Instant)>,
}

impl TaskFrames {
    pub fn retire(&self) -> bool {
        if let Some(channel) = &self.channel {
            channel.emit(BackgroundEvent::RetireAfterTasks);
            true
        } else {
            false
        }
    }

    pub fn request(&mut self, control: BackgroundControl) -> Value {
        let now = Instant::now();
        self.pending
            .retain(|_, (_, at)| now.duration_since(*at) < Duration::from_secs(15));
        let key = format!("sphyrna:task:{}", Uuid::new_v4());
        let (subtype, id) = match &control {
            BackgroundControl::Stop(id) => ("stop_task", id),
            BackgroundControl::ReadOutput(id) => ("get_task_output", id),
            BackgroundControl::ReadFinalOutput(id) => {
                self.pending.retain(|_, (control, _)| {
                    !matches!(control, BackgroundControl::ReadOutput(older) if older == id)
                });
                ("get_task_output", id)
            }
        };
        let request = json!({"type":"control_request","request_id":key,"request":{"subtype":subtype,"task_id":id}});
        self.pending.insert(key, (control, now));
        request
    }

    pub fn observe(&mut self, frame: &Value, active: bool) -> bool {
        let Some(channel) = &self.channel else {
            return false;
        };
        if frame["type"] == "control_response"
            && let Some(key) = frame["response"]["request_id"].as_str()
            && key.starts_with("sphyrna:task:")
        {
            let response = &frame["response"];
            if let Some((command, _)) = self.pending.remove(key) {
                let success = response["subtype"] == "success";
                match command {
                    BackgroundControl::Stop(id) => {
                        if success {
                            channel.emit(BackgroundEvent::StopConfirmed {
                                id,
                                awaits_output: false,
                            });
                        }
                    }
                    BackgroundControl::ReadOutput(ref id)
                    | BackgroundControl::ReadFinalOutput(ref id) => {
                        let payload = &response["response"];
                        if success && let Some(output) = payload["output"].as_str() {
                            let provider_dropped = payload["total_bytes"]
                                .as_u64()
                                .unwrap_or(output.len() as u64)
                                .saturating_sub(output.len() as u64);
                            channel.emit_output(id.clone(), output, true, provider_dropped);
                        }
                        if matches!(command, BackgroundControl::ReadFinalOutput(_)) {
                            channel.emit(BackgroundEvent::FinalOutputSettled { id: id.clone() });
                        }
                    }
                }
            }
            return true;
        }
        if frame["type"] != "system" {
            return false;
        }
        let subtype = frame["subtype"].as_str();
        if !matches!(
            subtype,
            Some(
                "task_started" | "task_updated" | "task_notification" | "background_tasks_changed"
            )
        ) {
            return false;
        }
        if self
            .conversation
            .as_deref()
            .is_none_or(|reference| frame["session_id"].as_str() != Some(reference))
        {
            return true;
        }
        if subtype == Some("background_tasks_changed") {
            if let Some(roster) = frame["tasks"].as_array()
                && let Some(tasks) = roster
                    .iter()
                    .map(|task| describe(task, false))
                    .collect::<Option<Vec<_>>>()
            {
                channel.emit(BackgroundEvent::Roster(tasks));
            }
            return true;
        }
        if subtype == Some("task_started") {
            if frame["is_backgrounded"] == true
                && let Some(task) = describe(frame, active)
            {
                channel.emit(BackgroundEvent::Observed(task));
            }
            return true;
        }
        let Some(id) = frame["task_id"].as_str() else {
            return true;
        };
        let details = if subtype == Some("task_updated") {
            &frame["patch"]
        } else {
            frame
        };
        if matches!(
            details["status"].as_str(),
            Some("completed" | "failed" | "stopped" | "killed")
        ) {
            let stopped = details["status"] == "stopped" || details["status"] == "killed";
            channel.emit(BackgroundEvent::Ended {
                id: id.into(),
                exit_code: details["exit_code"]
                    .as_i64()
                    .and_then(|code| i32::try_from(code).ok()),
                stopped,
            });
        }
        true
    }
}

fn describe(frame: &Value, active: bool) -> Option<DescribedTask> {
    let kind = match frame["task_type"].as_str() {
        Some("local_bash" | "remote_bash") => BackgroundTaskKind::Command,
        Some("local_agent" | "remote_agent" | "in_process_agent" | "in_process_teammate") => {
            BackgroundTaskKind::Agent
        }
        _ => BackgroundTaskKind::Other,
    };
    Some(DescribedTask {
        id: frame["task_id"].as_str()?.into(),
        item_reference: active
            .then(|| frame["tool_use_id"].as_str().map(str::to_owned))
            .flatten(),
        label: frame["description"]
            .as_str()
            .unwrap_or("Background task")
            .into(),
        kind,
        output_while_running: true,
    })
}
