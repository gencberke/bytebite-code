use serde_json::{Value, json};
use sphyrna_contracts::BackgroundTaskKind;
use sphyrna_provider::background_task::{
    BackgroundChannel, BackgroundControl, BackgroundEvent, DescribedTask,
};
use std::{
    collections::{HashMap, VecDeque},
    time::Duration,
};
use tokio::time::{Instant, sleep_until};

const POLL_INTERVAL: Duration = Duration::from_secs(2);
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_ROSTER_PAGES: usize = 64;

#[derive(Default)]
pub(crate) struct TaskFrames {
    pub channel: Option<BackgroundChannel>,
    pub thread: Option<String>,
    commands: HashMap<String, Terminal>,
    stops: HashMap<String, (String, Instant)>,
    roster: Option<Roster>,
    poll_at: Option<Instant>,
    outbound: VecDeque<Value>,
    next_request: u64,
    membership_revision: u64,
    scan_requested: bool,
}

struct Terminal {
    process: String,
    turn: Option<String>,
    missing_since: Option<Instant>,
}

struct Roster {
    request: String,
    received: Vec<(DescribedTask, String)>,
    pages: usize,
    membership_revision: u64,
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

    pub fn has_tasks(&self) -> bool {
        self.commands
            .values()
            .any(|terminal| terminal.missing_since.is_none())
    }

    pub fn schedule_scan(&mut self) {
        if self.channel.is_some() {
            self.scan_requested = true;
            self.poll_at.get_or_insert(Instant::now());
        }
    }

    pub fn stop(&mut self, control: BackgroundControl) -> Option<Value> {
        let BackgroundControl::Stop(id) = control else {
            return None;
        };
        let key = self.request_id();
        let thread = self.thread.as_deref()?;
        let terminal = self
            .commands
            .get(&id)
            .filter(|terminal| terminal.missing_since.is_none())?;
        let now = Instant::now();
        self.stops
            .retain(|_, (_, at)| now.duration_since(*at) < RESPONSE_TIMEOUT * 2);
        let request = json!({"id":key,"method":"thread/backgroundTerminals/terminate","params":{
            "threadId":thread,"processId":terminal.process
        }});
        self.stops.insert(key, (id, now));
        Some(request)
    }

    pub fn pop_outbound(&mut self) -> Option<Value> {
        self.outbound.pop_front()
    }

    pub fn poll_at(&self) -> Option<Instant> {
        self.poll_at
    }

    pub fn poll(&mut self) -> Option<Value> {
        if self.roster.take().is_some() {
            self.poll_at = (self.scan_requested || !self.commands.is_empty())
                .then(|| Instant::now() + POLL_INTERVAL);
            return None;
        }
        if !self.scan_requested && self.commands.is_empty() {
            self.poll_at = None;
            return None;
        }
        self.scan_requested = false;
        self.roster_page(None, Vec::new(), 1, self.membership_revision)
    }

    fn roster_page(
        &mut self,
        cursor: Option<&str>,
        received: Vec<(DescribedTask, String)>,
        pages: usize,
        membership_revision: u64,
    ) -> Option<Value> {
        let request = self.request_id();
        let thread = self.thread.as_deref()?;
        let mut params = json!({"threadId":thread});
        if let Some(cursor) = cursor {
            params["cursor"] = json!(cursor);
        }
        let message =
            json!({"id":request,"method":"thread/backgroundTerminals/list","params":params});
        self.roster = Some(Roster {
            request,
            received,
            pages,
            membership_revision,
        });
        self.poll_at = Some(Instant::now() + RESPONSE_TIMEOUT);
        Some(message)
    }

    /// Returns true for attachment RPC replies. Item frames also reach the Turn
    /// when they pass its independent thread and Turn checks.
    pub fn observe(&mut self, frame: &Value) -> bool {
        let Some(channel) = &self.channel else {
            return false;
        };
        if frame.get("method").is_none()
            && let Some(key) = frame["id"].as_str()
            && key.starts_with("sphyrna:task:")
        {
            if let Some((id, _)) = self.stops.remove(key) {
                if frame["result"]["terminated"] == true {
                    let awaits_output = self.commands.contains_key(&id);
                    channel.emit(BackgroundEvent::StopConfirmed { id, awaits_output });
                }
            } else if self
                .roster
                .as_ref()
                .is_some_and(|pending| pending.request == key)
            {
                self.handle_roster(&frame["result"]);
            }
            return true;
        }
        let params = &frame["params"];
        if self
            .thread
            .as_deref()
            .is_none_or(|thread| params["threadId"].as_str() != Some(thread))
            || frame.get("id").is_some()
        {
            return false;
        }
        match frame["method"].as_str() {
            Some("item/started") => {
                let item = &params["item"];
                if item["type"] == "commandExecution"
                    && item["source"] == "unifiedExecStartup"
                    && item["status"] == "inProgress"
                    && let (Some(id), Some(process), Some(turn)) = (
                        item["id"].as_str(),
                        item["processId"].as_str(),
                        params["turnId"].as_str(),
                    )
                {
                    self.membership_revision += 1;
                    self.commands.insert(
                        id.into(),
                        Terminal {
                            process: process.into(),
                            turn: Some(turn.into()),
                            missing_since: None,
                        },
                    );
                    channel.emit(BackgroundEvent::Observed(describe(id, item, false)));
                    self.poll_at.get_or_insert(Instant::now() + POLL_INTERVAL);
                }
            }
            Some("item/commandExecution/outputDelta") => {
                if let (Some(id), Some(text)) =
                    (params["itemId"].as_str(), params["delta"].as_str())
                    && self.owns_item(id, params["turnId"].as_str())
                {
                    channel.emit_output(id.into(), text, false, 0);
                }
            }
            Some("item/completed") => {
                let item = &params["item"];
                if item["type"] == "commandExecution"
                    && let Some(status @ ("completed" | "failed" | "declined")) =
                        item["status"].as_str()
                    && let Some(id) = item["id"].as_str()
                    && self.owns_item(id, params["turnId"].as_str())
                {
                    self.commands.remove(id);
                    self.membership_revision += 1;
                    if let Some(text) = item["aggregatedOutput"].as_str() {
                        channel.emit_output(id.into(), text, true, 0);
                    }
                    channel.emit(BackgroundEvent::Ended {
                        id: id.into(),
                        exit_code: item["exitCode"]
                            .as_i64()
                            .and_then(|code| i32::try_from(code).ok()),
                        stopped: status == "declined",
                        request_continuation: status != "declined",
                    });
                    channel.emit(BackgroundEvent::FinalOutputSettled { id: id.into() });
                }
            }
            _ => {}
        }
        false
    }

    fn owns_item(&self, id: &str, turn: Option<&str>) -> bool {
        self.commands.get(id).is_some_and(|command| {
            turn.is_some()
                && command
                    .turn
                    .as_deref()
                    .is_none_or(|owner| Some(owner) == turn)
        })
    }

    pub fn link_origin(&self, frame: &Value, turn: &str) -> Option<DescribedTask> {
        let params = &frame["params"];
        let item = &params["item"];
        let id = item["id"].as_str()?;
        if frame["method"] == "item/started"
            && self.thread.as_deref() == params["threadId"].as_str()
            && params["turnId"].as_str() == Some(turn)
            && self.owns_item(id, Some(turn))
        {
            return Some(describe(id, item, true));
        }
        None
    }

    pub fn publish_origin(&self, origin: Option<DescribedTask>) {
        if let (Some(channel), Some(origin)) = (&self.channel, origin) {
            channel.emit(BackgroundEvent::Observed(origin));
        }
    }

    fn request_id(&mut self) -> String {
        self.next_request += 1;
        format!("sphyrna:task:{}", self.next_request)
    }

    fn handle_roster(&mut self, response: &Value) {
        let Some(mut roster) = self.roster.take() else {
            return;
        };
        self.poll_at = Some(Instant::now() + POLL_INTERVAL);
        if roster.membership_revision != self.membership_revision {
            // The pages predate a newer lifecycle notification. Keep it and
            // request a fresh roster instead of reconciling a mixed view.
            self.scan_requested = true;
            return;
        }
        let Some(items) = response["data"].as_array() else {
            return;
        };
        for item in items {
            let (Some(id), Some(process)) = (item["itemId"].as_str(), item["processId"].as_str())
            else {
                return;
            };
            roster
                .received
                .push((describe(id, item, false), process.into()));
        }
        if let Some(cursor) = response["nextCursor"].as_str() {
            if roster.pages < MAX_ROSTER_PAGES
                && let Some(request) = self.roster_page(
                    Some(cursor),
                    roster.received,
                    roster.pages + 1,
                    roster.membership_revision,
                )
            {
                self.outbound.push_back(request);
            }
            return;
        }
        if response
            .get("nextCursor")
            .is_some_and(|cursor| !cursor.is_null())
        {
            return;
        }
        let now = Instant::now();
        let mut present = std::collections::HashSet::new();
        let mut tasks = Vec::new();
        for (task, process) in roster.received {
            present.insert(task.id.clone());
            let command = self
                .commands
                .entry(task.id.clone())
                .or_insert_with(|| Terminal {
                    process: process.clone(),
                    turn: None,
                    missing_since: None,
                });
            command.process = process;
            command.missing_since = None;
            tasks.push(task);
        }
        self.commands.retain(|id, command| {
            if present.contains(id) {
                return true;
            }
            let since = command.missing_since.get_or_insert(now);
            now.duration_since(*since) <= POLL_INTERVAL * 2
        });
        if let Some(channel) = &self.channel {
            channel.emit(BackgroundEvent::Roster(tasks));
        }
    }
}

fn describe(id: &str, item: &Value, origin: bool) -> DescribedTask {
    DescribedTask {
        id: id.into(),
        item_reference: origin.then(|| id.to_owned()),
        kind: BackgroundTaskKind::Command,
        label: item["command"]
            .as_str()
            .unwrap_or("Background command")
            .into(),
        output_while_running: false,
    }
}

pub(crate) async fn when(at: Option<Instant>) {
    if let Some(at) = at {
        sleep_until(at).await;
    } else {
        std::future::pending().await
    }
}
