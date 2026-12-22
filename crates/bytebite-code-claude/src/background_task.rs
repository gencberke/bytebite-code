use bytebite_code_contracts::BackgroundTaskKind;
use bytebite_code_provider::background_task::{
    BackgroundChannel, BackgroundControl, BackgroundEvent, DescribedTask,
};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};
use tokio::time::Instant;
use uuid::Uuid;

#[derive(Default)]
pub(crate) struct TaskFrames {
    pub channel: Option<BackgroundChannel>,
    pub conversation: Option<String>,
    pending: HashMap<String, (BackgroundControl, Instant)>,
    awaiting_notification: HashSet<String>,
    wake_task: Option<String>,
    pub limited: bool,
    pub wake_init: Option<Value>,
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
        let key = format!("bytebite-code:task:{}", Uuid::new_v4());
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
            && key.starts_with("bytebite-code:task:")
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
                self.awaiting_notification
                    .extend(tasks.iter().map(|task| task.id.clone()));
                channel.emit(BackgroundEvent::Roster(tasks));
            }
            return true;
        }
        if subtype == Some("task_started") {
            if frame["is_backgrounded"] == true
                && let Some(task) = describe(frame, active)
            {
                self.awaiting_notification.insert(task.id.clone());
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
            if subtype == Some("task_notification") && self.awaiting_notification.remove(id) {
                self.wake_task = Some(id.into());
            }
            let stopped = details["status"] == "stopped" || details["status"] == "killed";
            channel.emit(BackgroundEvent::Ended {
                id: id.into(),
                exit_code: details["exit_code"]
                    .as_i64()
                    .and_then(|code| i32::try_from(code).ok()),
                stopped,
                request_continuation: false,
            });
        }
        true
    }

    pub fn take_wake(&mut self, frame: &Value) -> Option<String> {
        if self.wake_task.is_none()
            || frame["session_id"]
                .as_str()
                .is_some_and(|id| Some(id) != self.conversation.as_deref())
            || crate::prompt_result::has_prompt_echo(frame)
        {
            return None;
        }

        // Claude can send init followed by an empty success for every sibling
        // after a limit. Keep init for verification if actual work follows.
        if self.limited
            && frame["type"] == "system"
            && frame["subtype"] == "init"
            && frame["session_id"].as_str() == self.conversation.as_deref()
        {
            self.wake_init.get_or_insert_with(|| frame.clone());
            return None;
        }
        if self.limited
            && frame["type"] == "result"
            && crate::prompt_result::task_notification(frame)
        {
            if crate::prompt_result::empty_notification(frame) {
                self.clear_wake_candidate();
                return None;
            }
            return self.wake_task.take();
        }
        let starts = match frame["type"].as_str() {
            Some("system") => {
                frame["subtype"] == "init"
                    && frame["session_id"].as_str() == self.conversation.as_deref()
            }
            Some("stream_event") => {
                frame["parent_tool_use_id"].is_null() && frame["event"]["type"] == "message_start"
            }
            Some("assistant" | "user") => frame["parent_tool_use_id"].is_null(),
            // A child's request names its launch or its task; only the agent's own wakes it.
            Some("control_request") => {
                frame["parent_tool_use_id"].is_null()
                    && frame["request"]["agent_id"]
                        .as_str()
                        .is_none_or(str::is_empty)
            }
            Some("result") if crate::prompt_result::task_notification(frame) => {
                if frame["num_turns"].as_u64().unwrap_or_default() == 0 {
                    self.wake_task = None;
                    return None;
                }
                true
            }
            _ => false,
        };
        if starts { self.wake_task.take() } else { None }
    }

    /// A user init can follow the provisional init even if Claude omitted the wake result.
    pub fn accept_user_init_after_wake(
        &mut self,
        permit_user_init: bool,
        provisional: bool,
    ) -> Result<(), String> {
        if !permit_user_init && !provisional {
            return Err("Claude sent duplicate initialization".into());
        }
        if provisional {
            self.clear_wake_candidate();
        }
        Ok(())
    }

    pub fn has_wake_candidate(&self) -> bool {
        self.wake_task.is_some()
    }

    pub fn clear_wake_candidate(&mut self) {
        self.wake_init = None;
        self.wake_task = None;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn limited_tasks() -> TaskFrames {
        TaskFrames {
            conversation: Some("conversation".into()),
            wake_task: Some("child".into()),
            limited: true,
            ..TaskFrames::default()
        }
    }

    #[test]
    fn repeated_inits_after_a_limit_wait_for_actual_work() {
        let mut tasks = limited_tasks();
        let mut init = json!({"type":"system","subtype":"init","session_id":"conversation"});
        assert_eq!(tasks.take_wake(&init), None);
        init["uuid"] = json!("second");
        assert_eq!(tasks.take_wake(&init), None);
        assert!(tasks.wake_init.as_ref().unwrap()["uuid"].is_null());
        let mut result = json!({"type":"result","session_id":"conversation","subtype":"success","num_turns":0,"result":""});
        assert_eq!(tasks.take_wake(&result), None);
        assert!(tasks.has_wake_candidate());
        result["origin"] = json!({"kind":"task-notification"});
        assert_eq!(tasks.take_wake(&result), None);
        assert!(!tasks.has_wake_candidate());
        assert!(tasks.wake_init.is_none());
    }

    #[test]
    fn user_init_can_replace_a_buffered_wake_once_without_an_intervening_result() {
        let mut tasks = limited_tasks();
        let init = json!({"type":"system","subtype":"init","session_id":"conversation"});
        assert_eq!(tasks.take_wake(&init), None);
        assert_eq!(tasks.wake_init.take(), Some(init));
        let provisional = tasks.has_wake_candidate();
        tasks
            .accept_user_init_after_wake(false, provisional)
            .unwrap();
        assert!(!tasks.has_wake_candidate());
        assert!(tasks.accept_user_init_after_wake(false, false).is_err());
    }

    /// Gemini round 3: a still-running child's request is not the wake of a child that ended.
    #[test]
    fn a_childs_request_is_not_another_childs_wake() {
        let mut tasks = TaskFrames {
            conversation: Some("conversation".into()),
            wake_task: Some("task-a".into()),
            ..TaskFrames::default()
        };
        let request = |extra: Value| {
            let mut frame = json!({"type":"control_request","session_id":"conversation",
                "request_id":"r","request":{"subtype":"can_use_tool","tool_name":"Bash"}});
            for (key, value) in extra.as_object().into_iter().flatten() {
                if key == "agent_id" {
                    frame["request"][key] = value.clone();
                } else {
                    frame[key] = value.clone();
                }
            }
            frame
        };
        assert_eq!(
            tasks.take_wake(&request(json!({"parent_tool_use_id":"agent-b"}))),
            None
        );
        assert_eq!(
            tasks.take_wake(&request(json!({"agent_id":"task-b"}))),
            None
        );
        assert_eq!(
            tasks.take_wake(&request(json!({}))).as_deref(),
            Some("task-a"),
            "the agent's own request starts the wake"
        );
    }
}
