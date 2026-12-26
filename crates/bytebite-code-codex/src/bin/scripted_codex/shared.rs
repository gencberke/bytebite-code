//! Scripted conversations that interleave frames on one app-server connection.
use super::{background_item, journal, notify, send};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::{Path, PathBuf},
};
use tokio::io::{AsyncBufReadExt, BufReader};

pub(super) fn sandbox(mode: &Value) -> Value {
    match mode.as_str() {
        Some("read-only") => json!({"type":"readOnly","networkAccess":false}),
        Some("danger-full-access") => json!({"type":"dangerFullAccess"}),
        _ => json!({"type":"workspaceWrite","networkAccess":false,"writableRoots":[]}),
    }
}

#[derive(Default)]
struct Conversation {
    workspace: PathBuf,
    settings: Value,
    turns: usize,
    active: Option<Active>,
    tasks: BTreeSet<String>,
    task_turn: String,
    unsubscribed: bool,
    granted: bool,
}

struct Active {
    id: String,
    request: Option<u64>,
    response: Option<Value>,
    interrupted: bool,
    prompt: String,
}

impl Conversation {
    async fn terminal(&mut self, dir: &Path, thread: &str, status: &str) {
        let active = self.active.take().expect("active Turn");
        notify(
            "turn/completed",
            json!({"threadId":thread,"turn":{"id":active.id,"status":status,"items":[]}}),
        )
        .await;
        journal(
            dir,
            "terminal",
            json!({"threadId":thread,"turnId":active.id,"status":status}),
        );
    }
}

pub(super) async fn serve(dir: &Path, scenario: &str) {
    let mut input = BufReader::new(tokio::io::stdin()).lines();
    let mut ticker = tokio::time::interval(std::time::Duration::from_millis(10));
    let mut conversations: BTreeMap<String, Conversation> = BTreeMap::new();
    let mut requests = HashMap::new();
    let mut next_thread = 0;
    let mut next_request = 0;
    let background = scenario == "multiplexed-background";
    journal(
        dir,
        "spawned",
        json!({"cwd":std::env::current_dir().unwrap()}),
    );
    loop {
        tokio::select! {
            line = input.next_line() => {
                let Some(line) = line.unwrap() else { return };
                let frame: Value = serde_json::from_str(&line).unwrap();
                journal(dir, "received", frame.clone());
                let id = &frame["id"];
                let params = &frame["params"];
                let thread = params["threadId"].as_str().unwrap_or("");
                match frame["method"].as_str() {
                    Some("initialize") => send(json!({"id":id,"result":{"userAgent":"Scripted Codex/0.167.0"}})).await,
                    Some("initialized") => {}
                    Some("account/read") => send(json!({"id":id,"result":{"account":{"type":"chatgpt","email":"fixture@example.invalid","planType":"plus"}}})).await,
                    Some("account/rateLimits/read") => send(json!({"id":id,"result":{}})).await,
                    Some("config/read") => send(json!({"id":id,"result":{"config":{
                        "sandbox_mode":"workspace-write","approval_policy":"on-request","approvals_reviewer":"user"
                    },"layers":[]}})).await,
                    Some("model/list") => send(json!({"id":id,"result":{"data":[{
                        "id":"scripted-model","model":"scripted-model","displayName":"Scripted Codex model",
                        "hidden":false,"isDefault":true,"defaultReasoningEffort":"low",
                        "supportedReasoningEfforts":[{"reasoningEffort":"low","description":"Fixture effort"}]
                    }],"nextCursor":null}})).await,
                    Some("thread/start" | "thread/resume") if params.get("cwd").is_some() => {
                        let is_new = frame["method"] == "thread/start";
                        let thread = if is_new {
                            next_thread += 1;
                            format!("shared-{}-{next_thread}", std::process::id())
                        } else {
                            thread.to_owned()
                        };
                        assert_eq!(params["config"]["thread_unload_delay_secs"], 0);
                        let workspace = PathBuf::from(params["cwd"].as_str().unwrap());
                        let file = dir.join(format!("conversation-{thread}"));
                        let turns = if is_new { 0 } else {
                            std::fs::read_to_string(&file).unwrap().parse::<usize>().unwrap()
                        };
                        assert!(!conversations.contains_key(&thread), "resume before unload");
                        std::fs::write(&file, turns.to_string()).unwrap();
                        conversations.insert(thread.clone(), Conversation {
                            workspace: workspace.clone(), turns, ..Conversation::default()
                        });
                        if is_new {
                            journal(dir, "conversation-started", json!({"id":thread,"ephemeral":false}));
                        } else {
                            journal(dir, "conversation-resume", json!({"id":thread,"params":params}));
                        }
                        send(json!({"id":id,"result":{
                            "thread":{"id":thread,"ephemeral":false},
                            "cwd":workspace,"model":params["model"],"sandbox":sandbox(&params["sandbox"]),
                            "approvalPolicy":params["approvalPolicy"],"approvalsReviewer":params["approvalsReviewer"]
                        }})).await;
                    }
                    Some("thread/resume") => {
                        let mut result = conversations[thread].settings.clone();
                        result["thread"] = json!({"id":thread});
                        result["reasoningEffort"] = result["effort"].take();
                        result["sandbox"] = result["sandboxPolicy"].take();
                        send(json!({"id":id,"result":result})).await;
                    }
                    Some("thread/turns/list") => send(json!({"id":id,"result":{"data":[],"nextCursor":null}})).await,
                    Some("thread/settings/update") => {
                        let session = conversations.get_mut(thread).unwrap();
                        session.settings = params.clone();
                        send(json!({"id":id,"result":{}})).await;
                        notify("thread/settings/updated", json!({"threadId":thread,"threadSettings":params})).await;
                    }
                    Some("turn/start") => {
                        let session = conversations.get_mut(thread).unwrap();
                        assert!(session.active.is_none());
                        assert!(!session.unsubscribed);
                        assert!(!session.granted, "prompt inherited a retired grant");
                        let prompt = params["input"][0]["text"].as_str().unwrap();
                        session.turns += 1;
                        std::fs::write(dir.join(format!("conversation-{thread}")), session.turns.to_string()).unwrap();
                        // Both conversations deliberately use the same Turn and Item
                        // IDs to prove that the enclosing thread is always required.
                        let turn = format!("turn-{}", session.turns);
                        let request = (!background).then(|| {
                            next_request += 1;
                            requests.insert(next_request, thread.to_owned());
                            next_request
                        });
                        session.active = Some(Active {
                            id: turn.clone(), request, response: None,
                            interrupted: false, prompt: prompt.into(),
                        });
                        if background && prompt.starts_with("A background task") {
                            // The terminal frame may be queued before the RPC
                            // reply identifies this new native Turn.
                            session.terminal(dir, thread, "completed").await;
                        }
                        send(json!({"id":id,"result":{"turn":{"id":turn,"status":"inProgress"}}})).await;
                        notify("turn/started", json!({"threadId":thread,"turn":{"id":turn,"status":"inProgress"}})).await;
                        journal(dir, "turn-started", json!({"threadId":thread,"turnId":turn,"cwd":session.workspace,"model":params["model"],"prompt":prompt}));
                        if let Some(request) = request {
                            send(json!({"id":request,"method":"item/commandExecution/requestApproval","params":{
                                "threadId":thread,"turnId":turn,"itemId":"work",
                                "command":"write approved.txt","cwd":session.workspace,"kind":"command","reason":"Fixture approval"
                            }})).await;
                            journal(dir, "approval", json!({"threadId":thread,"id":request}));
                        } else if session.turns == 1 {
                            session.task_turn = turn.clone();
                            for task in ["job-1", "job-2"] {
                                session.tasks.insert(task.into());
                                background_item(thread, &turn, &session.workspace, task, "inProgress").await;
                            }
                            notify("item/started", json!({"threadId":thread,"turnId":turn,
                                "item":{"type":"agentMessage","id":"assistant","text":""}
                            })).await;
                        }
                    }
                    Some("turn/interrupt") => {
                        let Some(active) = conversations.get_mut(thread).and_then(|conversation| conversation.active.as_mut()) else {
                            send(json!({"id":id,"error":{"code":-32600,"message":"No active Turn"}})).await;
                            continue;
                        };
                        assert_eq!(params["turnId"], active.id);
                        active.interrupted = true;
                        send(json!({"id":id,"result":{}})).await;
                        journal(dir, "interrupt", json!({"threadId":thread,"turnId":active.id}));
                    }
                    Some("turn/steer") => {
                        let active = conversations[thread].active.as_ref().unwrap();
                        assert_eq!(params["expectedTurnId"], active.id);
                        send(json!({"id":id,"result":{"turnId":active.id}})).await;
                    }
                    Some("thread/backgroundTerminals/list") => {
                        let data = conversations[thread].tasks.iter().map(|task| json!({
                            "processId":task,"itemId":task,"command":format!("fixture background command {task}")
                        })).collect::<Vec<_>>();
                        send(json!({"id":id,"result":{"data":data,"nextCursor":null}})).await;
                    }
                    Some("thread/backgroundTerminals/terminate") => {
                        if dir.join(format!("hold-stop-{thread}")).exists() { continue; }
                        let conversation = conversations.get_mut(thread).unwrap();
                        let task = params["processId"].as_str().unwrap();
                        let terminated = conversation.tasks.remove(task);
                        send(json!({"id":id,"result":{"terminated":terminated}})).await;
                        if terminated {
                            background_item(thread, &conversation.task_turn, &conversation.workspace, task, "failed").await;
                        }
                    }
                    Some("thread/backgroundTerminals/clean") => {
                        if dir.join(format!("fail-clean-{thread}")).exists() {
                            send(json!({"id":id,"error":{"code":-32603,"message":"scripted terminal cleanup failure"}})).await;
                            continue;
                        }
                        conversations.get_mut(thread).unwrap().tasks.clear();
                        send(json!({"id":id,"result":{}})).await;
                    }
                    Some("thread/unsubscribe") => {
                        let status = if let Some(conversation) = conversations.get_mut(thread) {
                            conversation.unsubscribed = true;
                            "unsubscribed"
                        } else {
                            "notLoaded"
                        };
                        send(json!({"id":id,"result":{"status":status}})).await;
                    }
                    None => {
                        let Some(thread) = id.as_u64().and_then(|id| requests.remove(&id)) else { continue };
                        let conversation = conversations.get_mut(&thread).unwrap();
                        let active = conversation.active.as_mut().unwrap();
                        let result = &frame["result"];
                        if result["decision"] == "acceptForSession" { conversation.granted = true; }
                        if matches!(result["decision"].as_str(), Some("accept" | "acceptForSession")) {
                            std::fs::write(conversation.workspace.join("approved.txt"), "approved\n").unwrap();
                        }
                        active.response = Some(result.clone());
                        journal(dir, "answer", json!({"threadId":thread,"turnId":active.id,"id":id,"result":result}));
                    }
                    _ => panic!("Unexpected multiplexed RPC: {frame}"),
                }
            }
            _ = ticker.tick() => {
                if dir.join("exit-shared-host").exists() { std::process::exit(23); }
                let mut closed = Vec::new();
                for (thread, conversation) in &mut conversations {
                    if dir.join(format!("finish-task-{thread}")).exists()
                        && conversation.tasks.remove("job-1")
                    {
                        background_item(thread, &conversation.task_turn, &conversation.workspace, "job-1", "completed").await;
                    }
                    if let Some(active) = &conversation.active {
                        if active.interrupted && (background || dir.join("interrupt-terminal").exists()) {
                            if let Some(request) = active.request {
                                requests.remove(&request);
                            }
                            conversation.terminal(dir, thread, "interrupted").await;
                        } else if background && (dir.join(format!("complete-{thread}")).exists()
                            || active.prompt.starts_with("A background task"))
                        {
                            if active.id == conversation.task_turn && conversation.tasks.len() == 1 {
                                notify("item/completed", json!({"threadId":thread,"turnId":active.id,
                                    "item":{"type":"agentMessage","id":"assistant","text":"One command finished. The other is still running."}
                                })).await;
                            }
                            conversation.terminal(dir, thread, "completed").await;
                        } else if active.response.is_some()
                            && (dir.join("resolution").exists() || dir.join(format!("resolve-{thread}")).exists())
                        {
                            notify("serverRequest/resolved", json!({"threadId":thread,"requestId":active.request})).await;
                            conversation.terminal(dir, thread, "completed").await;
                        }
                    }
                    if conversation.unsubscribed && conversation.active.is_none()
                        && !dir.join(format!("hold-unload-{thread}")).exists()
                    {
                        closed.push(thread.clone());
                    }
                }
                for thread in closed {
                    conversations.remove(&thread);
                    notify("thread/closed", json!({"threadId":thread})).await;
                    journal(dir, "unloaded", json!({"threadId":thread}));
                }
            }
        }
    }
}
