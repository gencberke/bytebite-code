use serde_json::{Value, json};
use std::{fs::OpenOptions, io::Write, path::PathBuf, process::Stdio, time::Duration};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

async fn send(message: Value) {
    let mut out = tokio::io::stdout();
    out.write_all(format!("{message}\n").as_bytes())
        .await
        .unwrap();
    out.flush().await.unwrap();
    let dir = PathBuf::from(std::env::var_os("SPHYRNA_CODEX_CONTROL_DIR").unwrap());
    journal(&dir, "sent", message);
}
fn journal(dir: &std::path::Path, stage: &str, value: Value) {
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("peer.jsonl"))
        .unwrap();
    let line = format!(
        "{}\n",
        json!({"pid":std::process::id(),"stage":stage,"value":value})
    );
    f.write_all(line.as_bytes()).unwrap();
}
async fn notify(method: &str, mut params: Value) {
    if method == "item/started" {
        params["startedAtMs"] = json!(0);
    }
    if method == "item/completed" {
        params["startedAtMs"] = json!(0);
        params["completedAtMs"] = json!(1);
    }
    send(json!({"method":method,"params":params})).await;
}
fn item(id: &str, kind: &str, workspace: &std::path::Path, status: &str) -> Value {
    match kind {
        "agentMessage" => {
            json!({"id":id,"type":kind,"text":if status=="completed"{"Codex peer finished."}else{""}})
        }
        "fileChange" => {
            let mut changes = vec![
                json!({"path":workspace.join("approved.txt"),"kind":{"type":"add"},"diff":"approved\n"}),
            ];
            if id == "approval-work" {
                changes.push(json!({"path":workspace.join("updated.txt"),"kind":{"type":"update","move_path":null},"diff":"--- a/updated.txt\n+++ b/updated.txt\n@@ -1,2 +1,2 @@\n--- count\n+++ count\n keep\n@@ -8 +8 @@\n-old last\n+new last\n"}));
                changes.push(json!({"path":workspace.join("deleted.txt"),"kind":{"type":"delete"},"diff":"+++ old content\n"}));
            }
            json!({"id":id,"type":kind,"status":status,"changes":changes})
        }
        _ => {
            json!({"id":id,"type":"commandExecution","command":"Read fixture.txt and write the requested file","cwd":workspace,"status":status,"commandActions":[],"aggregatedOutput":if status=="completed"{json!("fixture was read")}else{Value::Null},"exitCode":if status=="completed"{json!(0)}else{Value::Null}})
        }
    }
}
#[tokio::main(flavor = "current_thread")]
async fn main() {
    let scenario = std::env::var("SPHYRNA_CODEX_SCENARIO").unwrap_or_else(|_| "ordinary".into());
    let dir = std::env::var_os("SPHYRNA_CODEX_CONTROL_DIR")
        .map(PathBuf::from)
        .expect("scripted peer requires control directory");
    std::fs::create_dir_all(&dir).unwrap();
    if std::env::args().any(|a| a == "--version") {
        let mut probes = OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("version-probes.jsonl"))
            .unwrap();
        writeln!(probes, "{}", json!({"pid":std::process::id()})).unwrap();
        println!(
            "codex-cli {}",
            if scenario == "untested-version" || dir.join("untested-version").exists() {
                "0.166.0"
            } else if scenario == "setup" && !dir.join("protocol-ready").exists() {
                "0.1.0"
            } else {
                "0.167.0"
            }
        );
        return;
    }
    let mut thread = String::new();
    let mut resumed = false;
    let turn = "native-turn";
    let mut workspace = std::env::current_dir().unwrap();
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut ticker = tokio::time::interval(Duration::from_millis(10));
    let mut active = false;
    let mut approval_sent = false;
    let mut answered: Option<(Value, Value)> = None;
    let mut interrupted = false;
    let mut correlated = std::collections::HashMap::<String, Value>::new();
    let mut first_resolved = false;
    let mut request_closed = false;
    let mut question_wrong_sent = false;
    let mut refusal_received = false;
    let mut second_question_sent = false;
    let mut second_answered = false;
    let mut second_resolved = false;
    let approval_kind = if scenario.contains("file") {
        "fileChange"
    } else if scenario.contains("permission") {
        "permissions"
    } else {
        "commandExecution"
    };
    let approval_id = if scenario == "question-fractional-id" {
        json!(7.5)
    } else if scenario.contains("string") {
        json!("7")
    } else {
        json!(7)
    };
    journal(&dir, "spawned", json!({"cwd": workspace}));
    loop {
        tokio::select! {
            line=lines.next_line()=>{
                let Some(line)=line.unwrap() else{return;};let message:Value=serde_json::from_str(&line).unwrap();
                journal(&dir,"received",message.clone());let id=message["id"].clone();let p=&message["params"];
                match message["method"].as_str(){
                    Some("initialize")=>{
                        if dir.join("handshake-failure").exists() {send(json!({"id":id,"error":{"code":-32603,"message":"scripted handshake failed"}})).await;}
                        else {send(json!({"id":id,"result":{"userAgent":"Scripted Codex/0.167.0","codexHome":dir,"platformFamily":std::env::consts::FAMILY,"platformOs":std::env::consts::OS}})).await;}
                    },
                    Some("initialized")=>{},
                    Some("account/read")=>send(json!({"id":id,"result":{"account":if scenario=="setup" && !dir.join("auth-ready").exists(){Value::Null}else{json!({"type":"chatgpt","email":"fixture@example.invalid","planType":"plus"})},"requiresOpenaiAuth":true}})).await,
                    Some("config/read") if scenario=="setup-hold" && !dir.join("setup-ready").exists()=>journal(&dir,"setup-held",json!({})),
                    // Setup exercises frames larger than the native transport buffer, as
                    // real installed configuration and model catalogs routinely are.
                    Some("config/read")=>send(json!({"id":id,"result":{"config":{"approval_policy":"on-request","approvals_reviewer":"user","sandbox_mode":"workspace-write"},"origins":{},"fixturePadding":if scenario=="setup"{"x".repeat(128*1024)}else{String::new()}}})).await,
                    Some("model/list")=>{
                        while dir.join("hold-models").exists() { tokio::time::sleep(Duration::from_millis(10)).await; }
                        send(json!({"id":id,"result":{"data":[{"id":"scripted-model","model":"scripted-model","displayName":"Scripted Codex model","description":if scenario=="setup"{"Fixture model catalog. ".repeat(8192)}else{"Deterministic native protocol model".into()},"hidden":false,"isDefault":true,"defaultReasoningEffort":"low","supportedReasoningEfforts":[{"reasoningEffort":"low","description":"Fixture effort"}]}],"nextCursor":null}})).await; },
                    Some("thread/start")=>{
                        if dir.join("start-failure").exists() { send(json!({"id":id,"error":{"code":-32603,"message":"scripted conversation start failed"}})).await; continue; }
                        assert_eq!(p["approvalPolicy"],"on-request");assert_eq!(p["approvalsReviewer"],"user");assert_eq!(p["sandbox"],"workspace-write");
                        workspace=PathBuf::from(p["cwd"].as_str().unwrap());
                        thread=format!("native-thread-{}",std::process::id());
                        if p["ephemeral"] == false { std::fs::write(dir.join(format!("conversation-{thread}")), workspace.to_string_lossy().as_bytes()).unwrap(); }
                        journal(&dir,"conversation-started",json!({"id":thread,"ephemeral":p["ephemeral"]}));
                        send(json!({"id":id,"result":{"thread":{"id":thread,"sessionId":thread,"cliVersion":"0.167.0","createdAt":0,"updatedAt":0,"cwd":workspace,"ephemeral":p["ephemeral"],"modelProvider":"openai","preview":"","projectId":null,"source":"appServer","status":{"type":"idle"},"turns":[]},"modelProvider":"openai","model":p["model"],"cwd":workspace,"approvalPolicy":"on-request","approvalsReviewer":"user","sandbox":{"type":"workspaceWrite","networkAccess":false,"writableRoots":[]}}})).await;
                    },
                    Some("thread/resume")=>{
                        thread=p["threadId"].as_str().unwrap().to_owned();
                        journal(&dir,"conversation-resume",json!({"id":thread,"params":p}));
                        if dir.join("resume-missing").exists() || !dir.join(format!("conversation-{thread}")).exists() {
                            send(json!({"id":id,"error":{"code":-32600,"message":format!("no rollout found for thread id {thread}")}})).await;
                            continue;
                        }
                        assert_eq!(p["approvalPolicy"],"on-request");assert_eq!(p["approvalsReviewer"],"user");assert_eq!(p["sandbox"],"workspace-write");
                        workspace=PathBuf::from(p["cwd"].as_str().unwrap());resumed=true;
                        // Resume can report conversation telemetry for an earlier Turn.
                        notify("thread/tokenUsage/updated",json!({"threadId":thread,"turnId":"completed-prior-turn","tokenUsage":{"total":{},"last":{}}})).await;
                        let network=dir.join("resume-mismatch").exists();
                        send(json!({"id":id,"result":{"thread":{"id":thread,"sessionId":thread,"cliVersion":"0.167.0","createdAt":0,"updatedAt":0,"cwd":workspace,"ephemeral":false,"modelProvider":"openai","preview":"","projectId":null,"source":"appServer","status":{"type":"idle"},"turns":[]},"modelProvider":"openai","model":p["model"],"cwd":workspace,"approvalPolicy":"on-request","approvalsReviewer":"user","sandbox":{"type":"workspaceWrite","networkAccess":network,"writableRoots":[]}}})).await;
                    },
                    Some("turn/start")=>{
                        assert_eq!(p["sandboxPolicy"]["networkAccess"],false);assert_eq!(p["threadId"],thread.as_str());
                        send(json!({"id":id,"result":{"turn":{"id":turn,"status":if scenario=="question-not-live"{"completed"}else{"inProgress"},"items":[]}}})).await;
                        active=true;journal(&dir,"turn-started",json!({"cwd":workspace,"model":p["model"]}));
                        notify("item/started",json!({"threadId":thread,"turnId":turn,"item":item("assistant","agentMessage",&workspace,"inProgress")})).await;
                        notify("item/agentMessage/delta",json!({"threadId":thread,"turnId":turn,"itemId":"assistant","delta":"Codex peer is working."})).await;
                        notify("item/started",json!({"threadId":thread,"turnId":turn,"item":item("work","commandExecution",&workspace,"inProgress")})).await;
                        if scenario == "continuation-output" {
                            notify("item/started",json!({"threadId":thread,"turnId":turn,"item":{"id":"new-kind","type":"futureActivity","summary":"fixture activity"}})).await;
                            for _ in 0..130 { notify("item/commandExecution/outputDelta",json!({"threadId":thread,"turnId":turn,"itemId":"work","delta":"x".repeat(65536)})).await; }
                            notify("item/commandExecution/outputDelta",json!({"threadId":thread,"turnId":turn,"itemId":"work","delta":"TAIL_MARKER_T8"})).await;
                        }
                        if scenario == "history-crash" {
                            let mut complete=item("assistant","agentMessage",&workspace,"completed");complete["text"]=json!("Completed before application loss.");
                            notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":complete})).await;
                            notify("item/started",json!({"threadId":thread,"turnId":turn,"item":{"id":"unfinished-message","type":"agentMessage","text":""}})).await;
                            notify("item/agentMessage/delta",json!({"threadId":thread,"turnId":turn,"itemId":"unfinished-message","delta":"UNFINISHED_SECRET_FRAGMENT_H2"})).await;
                            notify("item/commandExecution/outputDelta",json!({"threadId":thread,"turnId":turn,"itemId":"work","delta":"UNFINISHED_COMMAND_FRAGMENT_H2"})).await;
                        }

                        if scenario.starts_with("history-terminal-") {
                            let mut complete=item("assistant","agentMessage",&workspace,"completed");complete["text"]=json!("Completed before terminal snapshot.");
                            notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":complete})).await;
                            let mut complete=item("work","commandExecution",&workspace,"completed");complete["aggregatedOutput"]=json!("CONFIRMED_BEFORE_TERMINAL");
                            notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":complete})).await;
                            let mut complete=item("completed-file","fileChange",&workspace,"completed");complete["changes"][0]["diff"]=json!("confirmed before terminal\n");
                            notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":complete})).await;
                            journal(&dir,"terminal-history-ready",json!({}));
                        }
                        if scenario.starts_with("detached-") || scenario=="running" || (scenario=="continuation-detached" && resumed) {
                            let script = "import os,sys,time\nfrom pathlib import Path\nd=Path(sys.argv[1])\nwhile not (d/'detach-now').exists():time.sleep(.005)\np=os.fork()\nif p==0:\n os.setsid();p=os.fork()\n if p:os._exit(0)\n for fd in (0,1,2):os.close(fd)\n (d/'detached.pid').write_text(str(os.getpid()))\n while not (d/'after-cleanup').exists():time.sleep(.005)\n (d/'after-cleanup.txt').write_text('escaped work ran after cleanup')\n time.sleep(120);os._exit(0)\nos.waitpid(p,0)\n";
                            let mut child=std::process::Command::new("/usr/bin/python3").args(["-c",script,dir.to_str().unwrap()]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(std::fs::File::create(dir.join("detached-error.txt")).unwrap()).spawn().unwrap();
                            std::thread::spawn(move || { let _=child.wait(); });
                        }
                        if scenario=="running" || scenario=="failure" {
                            std::fs::write(workspace.join("ordinary.txt"),"ordinary\n").unwrap();
                            let mut command=std::process::Command::new("sleep");command.arg("120").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
                            #[cfg(unix)] {use std::os::unix::process::CommandExt;command.process_group(0);}
                            let mut child=command.spawn().unwrap();journal(&dir,"work-child",json!({"pid":child.id()}));
                            std::thread::spawn(move || { let _ = child.wait(); });
                        }
                    },
                    Some("turn/interrupt")=>{interrupted=true;send(json!({"id":id,"result":{}})).await;journal(&dir,"interrupt",json!({}));},
                    None if message.get("error").is_some()=>{
                        journal(&dir,"refusal",message.clone());refusal_received=true;
                    },
                    None if message.get("result").is_some()=>{
                        if scenario.starts_with("question-") {
                            if id == json!("7") && second_question_sent { assert!(!second_answered); second_answered = true; }
                            else { assert_eq!(id, approval_id); assert!(answered.is_none(),"duplicate question response"); answered=Some((id.clone(),message["result"].clone())); }
                            journal(&dir,"answer",message.clone());
                            continue;
                        }
                        if scenario=="correlation" {let key=serde_json::to_string(&id).unwrap();assert!(correlated.insert(key,message["result"].clone()).is_none(),"duplicate approval response");}
                        else {assert_eq!(id,approval_id);assert!(answered.is_none(),"duplicate approval response");answered=Some((id.clone(),message["result"].clone()));}
                        if scenario=="correlation" {journal(&dir,"answer",json!({"id":id,"result":message["result"]}));} else {journal(&dir,"answer",message["result"].clone());}
                    },
                    _=>panic!("Unexpected client message: {message}"),
                }
            },
            _=ticker.tick(),if active=>{
                if interrupted {
                    if !dir.join("interrupt-terminal").exists(){continue;}
                    if scenario=="correlation" {notify("serverRequest/resolved",json!({"threadId":thread,"requestId":"7"})).await;}
                    notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"interrupted","error":null,"items":[]}})).await;active=false;journal(&dir,"terminal",json!("interrupted"));continue;
                }
                if scenario=="history-crash" || (scenario=="continuation-detached" && resumed && dir.join("hold-resume").exists()) { continue; }
                if scenario.starts_with("history-terminal-") {
                    if !dir.join("continue").exists(){continue;}
                    let mut stale_command=item("work","commandExecution",&workspace,"inProgress");stale_command["aggregatedOutput"]=json!("UNFINISHED_TERMINAL_STALE_COMMAND");
                    let mut stale_file=item("completed-file","fileChange",&workspace,"inProgress");stale_file["changes"][0]["diff"]=json!("UNFINISHED_TERMINAL_STALE_DIFF");
                    let mut unfinished_command=item("unfinished-terminal-command","commandExecution",&workspace,"inProgress");unfinished_command["aggregatedOutput"]=json!("UNFINISHED_TERMINAL_NEW_COMMAND");
                    let mut unfinished_file=item("unfinished-terminal-file","fileChange",&workspace,"inProgress");unfinished_file["changes"][0]["diff"]=json!("UNFINISHED_TERMINAL_NEW_DIFF");
                    let mut final_message=item("terminal-final-message","agentMessage",&workspace,"completed");final_message["text"]=json!("Final terminal message.");
                    let mut confirmed_command=item("terminal-confirmed-command","commandExecution",&workspace,"completed");confirmed_command["aggregatedOutput"]=json!("CONFIRMED_TERMINAL_OUTPUT");
                    let mut confirmed_file=item("terminal-confirmed-file","fileChange",&workspace,"completed");confirmed_file["changes"][0]["diff"]=json!("confirmed terminal change\n");
                    let mut failed_command=item("terminal-failed-command","commandExecution",&workspace,"failed");failed_command["aggregatedOutput"]=json!("CONFIRMED_TERMINAL_FAILURE");
                    let declined_file=item("terminal-declined-file","fileChange",&workspace,"declined");
                    let outcome=if scenario.ends_with("interrupted"){"interrupted"}else{"completed"};
                    notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":outcome,"error":null,"items":[stale_command,stale_file,unfinished_command,unfinished_file,final_message,confirmed_command,confirmed_file,failed_command,declined_file]}})).await;
                    active=false;journal(&dir,"terminal",json!(outcome));continue;
                }
                if scenario.starts_with("question-") {
                    if !approval_sent {
                        let mut params=json!({"threadId":thread,"turnId":turn,"itemId":"question-item-one","isBlocking":true,"autoResolutionMs":null,"questions":[
                            {"id":"color","header":"Color","question":"Which color?","options":[{"label":"Amber","description":"Select amber."},{"label":"Blue","description":"Select blue."}],"isOther":true,"isSecret":false},
                            {"id":"shape","header":"Shape","question":"Which shape?","options":[{"label":"Circle","description":"Select circle."},{"label":"Square","description":"Select square."}],"isOther":true,"isSecret":false}
                        ]});
                        match scenario.as_str() {
                            "question-secret"=>{params["questions"][0]["isSecret"]=json!(true);params["questions"][0]["question"]=json!("SECRET_PROVIDER_PAYLOAD");},
                            "question-unverifiable-secret"=>{params["questions"][0].as_object_mut().unwrap().remove("isSecret");},
                            "question-nonblocking"=>params["isBlocking"]=json!(false),
                            "question-duplicate-label"=>params["questions"][0]["options"][1]["label"]=json!(" Amber "),
                            "question-duplicate-id"=>params["questions"][1]["id"]=json!("color"),
                            "question-missing-item"=>{params.as_object_mut().unwrap().remove("itemId");},
                            "question-auto"=>params["autoResolutionMs"]=json!(10),
                            "question-unknown"=>params["questions"][0]["multiSelect"]=json!(true),
                            "question-null-options"=>params["questions"][0]["options"]=Value::Null,
                            "question-request-wrong-thread"=>params["threadId"]=json!("another-thread"),
                            "question-request-wrong-turn"=>params["turnId"]=json!("another-turn"),
                            _=>{}
                        }
                        send(json!({"id":approval_id,"method":"item/tool/requestUserInput","params":params})).await;
                        approval_sent=true;journal(&dir,"question",json!({"id":approval_id}));
                    }
                    if scenario=="question-nonblocking" && refusal_received && dir.join("continue").exists() {
                        notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","items":[]}})).await;active=false;continue;
                    }
                    if scenario=="question-preclose" && !request_closed && dir.join("preclose").exists() {
                        notify("serverRequest/resolved",json!({"threadId":thread,"requestId":approval_id})).await;
                        request_closed=true;
                    }
                    if request_closed && scenario=="question-preclose" && dir.join("continue").exists() {
                        notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","items":[]}})).await;active=false;
                    }
                    if answered.is_none() {continue;}
                    if !question_wrong_sent && dir.join("wrong").exists() {
                        let params=match scenario.as_str() {
                            "question-wrong-thread"=>json!({"threadId":"another-thread","requestId":approval_id}),
                            "question-wrong-turn"=>json!({"threadId":thread,"turnId":"another-turn","requestId":approval_id}),
                            _=>json!({"threadId":thread,"requestId":if approval_id.is_string(){json!(7)}else{json!("7")}}),
                        };
                        notify("serverRequest/resolved",params).await;
                        notify("item/agentMessage/delta",json!({"threadId":thread,"turnId":turn,"itemId":"assistant","delta":" Wrong notification sent."})).await;question_wrong_sent=true;
                    }
                    if !request_closed && dir.join("resolution").exists() {
                        notify("serverRequest/resolved",json!({"threadId":thread,"requestId":approval_id})).await;request_closed=true;
                        if scenario!="question-cleanup-exit" {notify("item/agentMessage/delta",json!({"threadId":thread,"turnId":turn,"itemId":"assistant","delta":" Resolution notification sent."})).await;}
                        if scenario=="question-cleanup-exit" {std::process::exit(23);}
                    }
                    if matches!(scenario.as_str(), "question-pair" | "question-reused-id") && request_closed && !second_question_sent {
                        let second_id=if scenario=="question-reused-id"{approval_id.clone()}else{json!("7")};
                        send(json!({"id":second_id,"method":"item/tool/requestUserInput","params":{"threadId":thread,"turnId":turn,"itemId":"question-item-two","isBlocking":true,"questions":[{"id":"color","header":"Color","question":"Choose again?","options":[{"label":"Amber","description":"Select amber."},{"label":"Blue","description":"Select blue."}],"isOther":false,"isSecret":false}]}})).await;
                        second_question_sent=true;
                    }
                    if scenario=="question-pair" && second_answered && !second_resolved && dir.join("second-resolution").exists() {
                        notify("serverRequest/resolved",json!({"threadId":thread,"requestId":"7"})).await;second_resolved=true;
                    }
                    if request_closed && dir.join("continue").exists() && (scenario!="question-pair" || second_resolved) {
                        notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","items":[]}})).await;active=false;
                    }
                    continue;
                }
                let requires_approval=!scenario.starts_with("detached-") && !matches!(scenario.as_str(),"ordinary"|"setup"|"running"|"closed-input"|"continuation-detached"|"untested-version"|"continuation-output");
                if requires_approval && !approval_sent {
                    if approval_kind=="fileChange" {notify("item/started",json!({"threadId":thread,"turnId":turn,"item":item("approval-work","fileChange",&workspace,"inProgress")})).await;}
                    let mut params=json!({"threadId":thread,"turnId":turn,"itemId":if approval_kind=="fileChange"{"approval-work"}else{"work"},"startedAtMs":0,"reason":"Access requires a provider-native decision"});
                    if approval_kind=="commandExecution" {params["command"]=json!(format!("write {}",workspace.join("approved.txt").display()));params["cwd"]=json!(workspace);params["kind"]=json!("command");params["networkApprovalContext"]=json!({"host":"example.invalid","protocol":"https"});}
                    else if approval_kind=="fileChange" {params["grantRoot"]=json!(workspace.join(".codex"));}
                    else {params["cwd"]=json!(workspace);params["permissions"]=json!({"fileSystem":{"write":[workspace.join("approved.txt")]}});}
                    if scenario=="correlation" {
                        params["proposedExecpolicyAmendment"]=json!(["fixture-command","--safe"]);
                        params["proposedNetworkPolicyAmendments"]=json!([{"host":"example.invalid","action":"deny"}]);
                        send(json!({"id":7,"method":"item/commandExecution/requestApproval","params":params})).await;
                        send(json!({"id":"7","method":"item/permissions/requestApproval","params":{"threadId":thread,"turnId":turn,"itemId":"work","startedAtMs":0,"cwd":workspace,"permissions":{"fileSystem":{"write":[workspace.join("second.txt")]}},"reason":"Independent permission request"}})).await;
                    } else {send(json!({"id":approval_id,"method":format!("item/{approval_kind}/requestApproval"),"params":params})).await;}
                    approval_sent=true;journal(&dir,"approval",json!({"id":approval_id,"kind":approval_kind}));
                }
                if scenario=="resolve-without-answer" {
                    if !request_closed && dir.join("resolve-without-answer").exists() {
                        notify("serverRequest/resolved",json!({"threadId":thread,"requestId":approval_id})).await;request_closed=true;
                    }
                    if request_closed && dir.join("continue").exists() {
                        notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","items":[]}})).await;active=false;
                    }
                    continue;
                }
                                                if scenario=="correlation" {
                    if correlated.contains_key("7") && !first_resolved && dir.join("resolve-first").exists() {
                        assert_eq!(correlated["7"]["decision"]["acceptWithExecpolicyAmendment"]["execpolicy_amendment"],json!(["fixture-command","--safe"]));
                        std::fs::write(workspace.join("first.txt"),"approved").unwrap();
                        notify("serverRequest/resolved",json!({"threadId":thread,"requestId":7})).await;first_resolved=true;
                    }
                    continue;
                }
                if scenario=="failure" && dir.join("continue").exists(){std::process::exit(23);}
                if scenario=="unsupported" && dir.join("continue").exists(){send(json!({"id":"unsupported","method":"item/tool/requestUserInput","params":{"threadId":thread,"turnId":turn,"itemId":"unsupported-work","isBlocking":true,"questions":[{"id":"fixture-question","header":"Fixture","question":"Continue this fixture?","options":[{"label":"Continue","description":"Continue the fixture"}]}]}})).await;active=false;continue;}
                if requires_approval && answered.is_none(){continue;}
                if requires_approval && !dir.join("resolution").exists(){continue;}
                if !requires_approval && !dir.join("continue").exists(){continue;}
                let allowed=answered.as_ref().map(|(_,r)|r["decision"]=="accept" || r["decision"]=="acceptForSession" || r["decision"].is_object() || r["permissions"].as_object().is_some_and(|o|!o.is_empty())).unwrap_or(true);
                if requires_approval {
                    if allowed {std::fs::write(workspace.join("approved.txt"),"approved\n").unwrap();
                        if approval_kind=="fileChange" {std::fs::write(workspace.join("updated.txt"),"++ count\nkeep\nfiller 3\nfiller 4\nfiller 5\nfiller 6\nfiller 7\nnew last\n").unwrap();std::fs::remove_file(workspace.join("deleted.txt")).unwrap();}
                    }
                    notify("serverRequest/resolved",json!({"threadId":thread,"requestId":approval_id})).await;
                } else {std::fs::write(workspace.join("ordinary.txt"),"ordinary\n").unwrap();}
                if !requires_approval {
                    let mut change=item("ordinary-change","fileChange",&workspace,"completed");change["changes"][0]["path"]=json!(workspace.join("ordinary.txt"));change["changes"][0]["diff"]=json!("ordinary\n");
                    notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":change})).await;
                    let mut recovered=item("recoverable-failure","commandExecution",&workspace,"completed");recovered["exitCode"]=json!(1);recovered["command"]=json!("Initial fixture attempt");recovered["aggregatedOutput"]=json!("The provider recovered from this command failure.");
                    notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":recovered})).await;
                }
                if requires_approval && approval_kind=="fileChange" {notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":item("approval-work","fileChange",&workspace,if allowed{"completed"}else{"declined"})})).await;}
                let mut completed_work=item("work","commandExecution",&workspace,if allowed{"completed"}else{"declined"});
                if scenario=="continuation-output" {completed_work["aggregatedOutput"]=Value::Null;}
                notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":completed_work})).await;
                notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":item("assistant","agentMessage",&workspace,"completed")})).await;
                notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","error":null,"items":[]}})).await;
                active=false;journal(&dir,"terminal",json!("completed"));
                if scenario=="closed-input" {std::process::exit(0);}
            }
        }
    }
}
