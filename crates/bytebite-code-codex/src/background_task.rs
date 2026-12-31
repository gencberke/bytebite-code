use crate::command_output_tail::CommandOutputTail;
use bytebite_code_contracts::BackgroundTaskKind;
use bytebite_code_provider::background_task::{
    BackgroundChannel, BackgroundControl, BackgroundEvent, DescribedTask, OUTPUT_TAIL_BYTES,
};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, VecDeque},
    time::Duration,
};
use tokio::time::{Instant, sleep_until};

const POLL_INTERVAL: Duration = Duration::from_secs(2);
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_ROSTER_PAGES: usize = 64;
// With no tracked terminal, a requested scan gives up after this many
// unanswered retries instead of asking for the whole idle lifetime.
const MAX_SILENT_RETRIES: u64 = 3;

#[derive(Default)]
pub(crate) struct TaskFrames {
    pub channel: Option<BackgroundChannel>,
    pub thread: Option<String>,
    commands: HashMap<String, Terminal>,
    // Unified exec also assigns process ids to foreground calls. A roster lists
    // those while they are awaited, so neither source alone proves a task.
    pending: HashMap<String, PendingCommand>,
    in_turn: bool,
    pub active_turn: Option<String>,
    // The last Turn whose terminal frame arrived. It can precede the end of
    // `in_turn`, and a command ending after it ended after its Turn.
    completed_turn: Option<String>,
    stops: HashMap<String, (String, Instant)>,
    roster: Option<Roster>,
    poll_at: Option<Instant>,
    outbound: VecDeque<Value>,
    next_request: u64,
    membership_revision: u64,
    scan_requested: bool,
    /// The last roster handed on, and the membership it was read under. The
    /// same one again would only make the engine look every task up.
    reported: Option<(u64, Vec<DescribedTask>)>,
}

struct Terminal {
    process: String,
    turn: Option<String>,
    missing_since: Option<Instant>,
}

struct PendingCommand {
    turn: String,
    process: String,
    task: DescribedTask,
    output: CommandOutputTail<OUTPUT_TAIL_BYTES>,
    dropped: u64,
}

struct Roster {
    first_request: String,
    params: Value,
    retries: u64,
    retry_delay: Duration,
    received: Vec<(DescribedTask, String)>,
    pages: usize,
    membership_revision: u64,
}

impl Roster {
    fn accepts(&self, key: &str) -> bool {
        key == self.first_request
            || key
                .strip_prefix(&self.first_request)
                .and_then(|suffix| suffix.strip_prefix(":retry:"))
                .and_then(|attempt| attempt.parse::<u64>().ok())
                .is_some_and(|attempt| (1..=self.retries).contains(&attempt))
    }
}

impl TaskFrames {
    pub fn set_in_turn(&mut self, active: bool) {
        self.in_turn = active;
        self.membership_revision += 1;
        if !active {
            self.active_turn = None;
            self.pending.clear();
        }
    }

    fn confirm_commands(&mut self, turn: &str) {
        let Some(channel) = &self.channel else { return };
        for (id, command) in self.pending.extract_if(|_, command| command.turn == turn) {
            channel.emit(BackgroundEvent::Observed(command.task));
            let (output, _) = command.output.materialize();
            if !output.is_empty() {
                channel.emit_output(id.clone(), &output, true, command.dropped);
            }
            self.commands.insert(
                id,
                Terminal {
                    process: command.process,
                    turn: Some(command.turn),
                    missing_since: None,
                },
            );
            self.membership_revision += 1;
            self.poll_at.get_or_insert(Instant::now() + POLL_INTERVAL);
        }
    }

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
        if self
            .roster
            .as_ref()
            .is_some_and(|roster| roster.membership_revision != self.membership_revision)
        {
            // An unanswered page from an older membership cannot be reconciled;
            // start over at the first page instead of retrying it.
            self.roster = None;
        }
        if self.commands.is_empty()
            && self
                .roster
                .as_ref()
                .is_some_and(|roster| roster.retries >= MAX_SILENT_RETRIES)
        {
            self.roster = None;
            self.scan_requested = false;
        }
        if let Some(roster) = self.roster.as_mut() {
            // Every attempt reads the same page at the same membership revision.
            // Keep delayed replies eligible without storing each retry ID.
            roster.retries += 1;
            let id = format!("{}:retry:{}", roster.first_request, roster.retries);
            roster.retry_delay = (roster.retry_delay * 2).min(Duration::from_secs(60));
            self.poll_at = Some(Instant::now() + roster.retry_delay);
            return Some(
                json!({"id":id,"method":"thread/backgroundTerminals/list","params":roster.params}),
            );
        }
        if !self.scan_requested && self.commands.is_empty() {
            self.poll_at = None;
            return None;
        }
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
            first_request: request,
            params,
            retries: 0,
            retry_delay: RESPONSE_TIMEOUT,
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
            && key.starts_with("bytebite-code:task:")
        {
            if let Some((id, _)) = self.stops.remove(key) {
                if frame["result"]["terminated"] == true {
                    let awaits_output = self.commands.contains_key(&id);
                    self.reported = None;
                    channel.emit(BackgroundEvent::StopConfirmed { id, awaits_output });
                }
            } else if self
                .roster
                .as_ref()
                .is_some_and(|pending| pending.accepts(key))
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
                    if self.active_turn.as_deref() == Some(turn) && !self.commands.contains_key(id)
                    {
                        self.pending
                            .entry(id.into())
                            .or_insert_with(|| PendingCommand {
                                turn: turn.into(),
                                process: process.into(),
                                task: describe(id, item, true),
                                output: Default::default(),
                                dropped: 0,
                            });
                        self.membership_revision += 1;
                    }
                } else if matches!(item["type"].as_str(), Some("agentMessage" | "reasoning"))
                    && let Some(turn) = params["turnId"].as_str()
                {
                    self.confirm_commands(turn);
                }
            }
            Some("turn/completed") => {
                if let Some(turn) = params["turn"]["id"].as_str() {
                    self.completed_turn = Some(turn.into());
                    if params["turn"]["status"] == "completed" {
                        self.confirm_commands(turn);
                    }
                }
            }
            Some("item/commandExecution/outputDelta") => {
                if let (Some(id), Some(text)) =
                    (params["itemId"].as_str(), params["delta"].as_str())
                {
                    if self.owns_item(id, params["turnId"].as_str()) {
                        channel.emit_output(id.into(), text, false, 0);
                    } else if let Some(command) = self.pending.get_mut(id)
                        && Some(command.turn.as_str()) == params["turnId"].as_str()
                    {
                        command.dropped += u64::from(command.output.append(text));
                    }
                }
            }
            Some("item/completed") => {
                let item = &params["item"];
                if let Some(id) = item["id"].as_str()
                    && item["type"] == "commandExecution"
                    && self.pending.get(id).is_some_and(|command| {
                        Some(command.turn.as_str()) == params["turnId"].as_str()
                    })
                {
                    self.pending.remove(id);
                    self.membership_revision += 1;
                    return false;
                }
                if item["type"] == "commandExecution"
                    && let Some(status @ ("completed" | "failed" | "declined")) =
                        item["status"].as_str()
                    && let Some(id) = item["id"].as_str()
                    && self.owns_item(id, params["turnId"].as_str())
                {
                    let awaited = self.ends_in_own_turn(id);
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
                        // Only a command that outlived its Turn asks Codex to
                        // continue (T3 Code does the same). One that ends while
                        // its Turn still runs is the model's to read: it polls
                        // the process or already stopped it.
                        request_continuation: status != "declined" && !awaited,
                    });
                    channel.emit(BackgroundEvent::FinalOutputSettled { id: id.into() });
                }
            }
            _ => {}
        }
        false
    }

    fn ends_in_own_turn(&self, id: &str) -> bool {
        let Some(owner) = self
            .commands
            .get(id)
            .and_then(|command| command.turn.as_deref())
        else {
            return false;
        };
        self.in_turn
            && self.active_turn.as_deref() == Some(owner)
            && self.completed_turn.as_deref() != Some(owner)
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

    pub fn publish_origin(&mut self, origin: Option<DescribedTask>) {
        if let (Some(channel), Some(origin)) = (&self.channel, origin) {
            channel.emit(BackgroundEvent::Observed(origin));
            self.reported = None;
        }
    }

    fn request_id(&mut self) -> String {
        self.next_request += 1;
        format!("bytebite-code:task:{}", self.next_request)
    }

    fn handle_roster(&mut self, response: &Value) {
        let Some(mut roster) = self.roster.take() else {
            return;
        };
        if roster.membership_revision != self.membership_revision {
            // The pages predate a newer lifecycle notification. Keep it and
            // request a fresh roster instead of reconciling a mixed view.
            self.scan_requested = true;
            self.poll_at = Some(Instant::now() + POLL_INTERVAL);
            return;
        }
        // An error reply or an invalid payload ends the scan; asking again
        // would only repeat it.
        let Some(items) = response["data"].as_array() else {
            return self.end_scan();
        };
        for item in items {
            let (Some(id), Some(process)) = (item["itemId"].as_str(), item["processId"].as_str())
            else {
                return self.end_scan();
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
                return;
            }
            return self.end_scan();
        }
        if response
            .get("nextCursor")
            .is_some_and(|cursor| !cursor.is_null())
        {
            return self.end_scan();
        }
        let now = Instant::now();
        let mut present = std::collections::HashSet::new();
        let mut tasks = Vec::new();
        for (task, process) in roster.received {
            // During a Turn, an unknown roster entry may still be a foreground
            // call. The post-Turn scan can discover a terminal that survived.
            if self.in_turn && !self.commands.contains_key(&task.id) {
                continue;
            }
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
        // A terminal the roster leaves out is reported every time: the engine
        // ends it after its own grace, and forgets that when it is listed.
        let reported = Some((self.membership_revision, tasks.clone()));
        let unchanged = self.reported == reported
            && self
                .commands
                .values()
                .all(|command| command.missing_since.is_none());
        self.reported = reported;
        if !unchanged && let Some(channel) = &self.channel {
            channel.emit(BackgroundEvent::Roster(tasks));
        }
        self.end_scan();
    }

    /// Settles the requested scan; only tracked terminals keep polling.
    fn end_scan(&mut self) {
        self.scan_requested = false;
        self.poll_at = (!self.commands.is_empty()).then(|| Instant::now() + POLL_INTERVAL);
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

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::mpsc;

    fn frames() -> TaskFrames {
        let (_, controls) = mpsc::unbounded_channel();
        let (events, _) = mpsc::unbounded_channel();
        TaskFrames {
            channel: Some(BackgroundChannel::new(controls, events)),
            thread: Some("thread".into()),
            ..Default::default()
        }
    }

    /// A dev server left running is read every 2 s but reported once; one the
    /// roster drops is reported until it is given up, and so is its return.
    #[tokio::test(start_paused = true)]
    async fn an_unchanged_roster_is_reported_once() {
        let (_controls, controls) = mpsc::unbounded_channel();
        let (events, mut reported) = mpsc::unbounded_channel();
        let mut frames = TaskFrames {
            channel: Some(BackgroundChannel::new(controls, events)),
            thread: Some("thread".into()),
            ..Default::default()
        };
        frames.schedule_scan();
        let mut scan = |frames: &mut TaskFrames, listed: &[&str]| {
            let request = frames.poll().expect("a tracked terminal keeps its poll");
            let data: Vec<_> = listed
                .iter()
                .map(|id| json!({"itemId":id,"processId":"1","command":"pnpm dev"}))
                .collect();
            assert!(frames.observe(&json!({"id":request["id"],"result":{"data":data}})));
            std::iter::from_fn(|| reported.try_recv().ok()).count()
        };
        let sent: usize = (0..30).map(|_| scan(&mut frames, &["server"])).sum();
        assert_eq!(sent, 1, "rosters in a minute");
        assert_eq!(scan(&mut frames, &[]), 1, "missing");
        assert_eq!(scan(&mut frames, &[]), 1, "still missing");
        assert_eq!(scan(&mut frames, &["server"]), 1, "back");
        assert_eq!(scan(&mut frames, &["server"]), 0);
        // The end of a Turn is reported even when nothing changed.
        frames.set_in_turn(false);
        assert_eq!(scan(&mut frames, &["server"]), 1);
    }

    #[tokio::test]
    async fn an_unanswered_scan_with_nothing_tracked_stops_after_its_retries() {
        let mut frames = frames();
        frames.schedule_scan();
        let requests = std::iter::from_fn(|| frames.poll()).take(20).count();
        assert_eq!(requests as u64, 1 + MAX_SILENT_RETRIES);
        assert_eq!(frames.poll_at(), None);
    }

    #[tokio::test]
    async fn a_page_from_an_older_membership_is_asked_again_from_the_start() {
        let mut frames = frames();
        frames.schedule_scan();
        let first = frames.poll().unwrap();
        frames.set_in_turn(false);
        let next = frames.poll().unwrap();
        assert_ne!(next["id"], first["id"]);
        assert!(!next["id"].as_str().unwrap().contains(":retry:"), "{next}");
        assert!(next["params"].get("cursor").is_none());
    }
}
