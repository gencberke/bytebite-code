use bytebite_code_contracts::{Question, QuestionOption};
use bytebite_code_provider::protocol::{Outcome, ProviderEvent};
use bytebite_code_provider_test_support::PeerCommand;
use std::{fs::OpenOptions, io::Write, path::PathBuf, time::Duration};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines, Stdin};

type Input = Lines<BufReader<Stdin>>;

struct Script {
    dir: Option<PathBuf>,
    interrupted: bool,
}

impl Script {
    fn journal(&self, stage: &str) {
        self.journal_value(serde_json::json!({"stage": stage}));
    }
    fn journal_value(&self, mut entry: serde_json::Value) {
        if let Some(dir) = &self.dir {
            let mut file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join("peer.jsonl"))
                .unwrap();
            entry["pid"] = serde_json::json!(std::process::id());
            file.write_all(format!("{entry}\n").as_bytes()).unwrap();
        }
    }
    async fn control(&mut self, input: &mut Input) -> bool {
        match input.next_line().await {
            Ok(Some(line)) => {
                if matches!(
                    serde_json::from_str::<PeerCommand>(&line),
                    Ok(PeerCommand::Interrupt)
                ) {
                    self.interrupted = true;
                    self.journal("interrupt");
                }
                true
            }
            _ => false,
        }
    }
    async fn gate(&mut self, name: &str, input: &mut Input, break_on_interrupt: bool) -> bool {
        self.journal(&format!("waiting:{name}"));
        let dir = self.dir.clone();
        let ready = async move {
            if let Some(dir) = &dir {
                while !dir.join(name).exists() {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            } else {
                tokio::time::sleep(Duration::from_millis(350)).await;
            }
        };
        tokio::pin!(ready);
        loop {
            tokio::select! {
                _ = &mut ready => return true,
                alive = self.control(input) => {
                    if !alive { return false; }
                    if self.interrupted && break_on_interrupt { return true; }
                }
            }
        }
    }
}

async fn emit(event: ProviderEvent) {
    let mut output = tokio::io::stdout();
    output
        .write_all(&serde_json::to_vec(&event).unwrap())
        .await
        .unwrap();
    output.write_all(b"\n").await.unwrap();
    output.flush().await.unwrap();
}

// This branch owns stdin directly so closing it is observable before the parent
// resumes its runtime. No Tokio stdin reader (including a blocking read) exists.
#[cfg(unix)]
async fn closed_input(script: &Script, scenario: &str) {
    use std::{fs::File, io::BufRead, os::fd::FromRawFd};

    // SAFETY: this isolated peer takes sole ownership of fd 0 before any stdin
    // wrapper is constructed. Dropping the reader closes the only input handle.
    let mut input = std::io::BufReader::new(unsafe { File::from_raw_fd(0) });
    let mut line = String::new();
    input.read_line(&mut line).unwrap();
    let Ok(PeerCommand::Start { .. }) = serde_json::from_str(&line) else {
        return;
    };
    script.journal("started");
    emit(ProviderEvent::Text {
        text: "The fake provider is streaming.".into(),
    })
    .await;
    script.journal("partial");
    closed_input_gate(script, "continue").await;
    emit(ProviderEvent::Text {
        text: " Completed through the real engine.".into(),
    })
    .await;
    if scenario == "closed-input-completion" {
        emit(ProviderEvent::TextCompleted {
            text: "The fake provider is streaming. Completed through the real engine.".into(),
        })
        .await;
        emit(ProviderEvent::Terminal {
            outcome: Outcome::Completed,
        })
        .await;
    } else if scenario == "closed-input-malformed" {
        let mut output = tokio::io::stdout();
        output.write_all(b"{not-json}\n").await.unwrap();
        output.flush().await.unwrap();
    }
    drop(input);
    script.journal("input-closed");
    // Keep stdout open until the parent releases exit or the adapter kills us.
    closed_input_gate(script, "exit").await;
    script.journal("finished");
}

#[cfg(unix)]
async fn closed_input_gate(script: &Script, name: &str) {
    let dir = script
        .dir
        .as_ref()
        .expect("closed-input scenarios require control gates");
    while !dir.join(name).exists() {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arg = |key: &str| {
        args.windows(2)
            .find(|pair| pair[0] == key)
            .map(|pair| pair[1].clone())
    };
    let scenario = arg("--scenario").unwrap_or_else(|| "success".into());
    let mut script = Script {
        dir: arg("--control-dir").map(PathBuf::from),
        interrupted: false,
    };
    #[cfg(unix)]
    if scenario.starts_with("closed-input-") {
        closed_input(&script, &scenario).await;
        return;
    }
    let mut input = BufReader::new(tokio::io::stdin()).lines();
    let Some(line) = input.next_line().await.unwrap() else {
        return;
    };
    let Ok(PeerCommand::Start {
        text,
        conversation_reference,
        model_selection,
    }) = serde_json::from_str(&line)
    else {
        return;
    };
    script.journal("started");
    if scenario.starts_with("queue") || scenario.starts_with("question") {
        script.journal_value(serde_json::json!({
            "stage": "input",
            "cwd": std::env::current_dir().unwrap(),
            "text": text,
            "conversation_reference": conversation_reference,
            "model_selection": model_selection,
        }));
        if scenario != "queue-unconfirmed" {
            emit(ProviderEvent::ConversationConfirmed {
                reference: conversation_reference.unwrap_or_else(|| "fake-conversation".into()),
            })
            .await;
        }
    }
    if scenario.starts_with("question") {
        let extra_id = if scenario == "question-malformed" {
            "color"
        } else {
            "extras"
        };
        emit(ProviderEvent::Question {
            reference: "question-native".into(),
            title: "Choose options".into(),
            questions: vec![
                Question {
                    id: "color".into(),
                    header: Some("Color".into()),
                    prompt: "Which color?".into(),
                    options: vec![
                        QuestionOption {
                            id: "red".into(),
                            label: "Red".into(),
                            description: None,
                        },
                        QuestionOption {
                            id: "blue".into(),
                            label: "Blue".into(),
                            description: None,
                        },
                    ],
                    multi_select: false,
                    allow_free_text: false,
                    optional: false,
                },
                Question {
                    id: extra_id.into(),
                    header: None,
                    prompt: "Extras?".into(),
                    options: vec![
                        QuestionOption {
                            id: "cat".into(),
                            label: "Cat".into(),
                            description: Some("A cat".into()),
                        },
                        QuestionOption {
                            id: "dog".into(),
                            label: "Dog".into(),
                            description: None,
                        },
                    ],
                    multi_select: true,
                    allow_free_text: true,
                    optional: true,
                },
            ],
        })
        .await;
        script.journal("question");
        while let Ok(Some(line)) = input.next_line().await {
            match serde_json::from_str::<PeerCommand>(&line) {
                Ok(PeerCommand::AnswerQuestion { reference, answers }) => {
                    script.journal_value(serde_json::json!({"stage":"answer", "reference":reference, "answers":answers}));
                    emit(ProviderEvent::ResponseSubmitted {
                        reference: reference.clone(),
                    })
                    .await;
                    if !script.gate("resolve", &mut input, true).await {
                        return;
                    }
                    if script.interrupted {
                        emit(ProviderEvent::Terminal {
                            outcome: Outcome::Interrupted,
                        })
                        .await;
                    } else {
                        emit(ProviderEvent::RequestResolved { reference }).await;
                        emit(ProviderEvent::Terminal {
                            outcome: Outcome::Completed,
                        })
                        .await;
                    }
                    script.journal("finished");
                    return;
                }
                Ok(PeerCommand::Interrupt) => {
                    script.journal("interrupt");
                    emit(ProviderEvent::Terminal {
                        outcome: Outcome::Interrupted,
                    })
                    .await;
                    script.journal("finished");
                    return;
                }
                _ => {}
            }
        }
        return;
    }
    if scenario.starts_with("queue") {
        let gate = format!("continue-{text}");
        let completion_wins = scenario == "queue-complete-on-stop";
        if !script.gate(&gate, &mut input, !completion_wins).await {
            return;
        }
        let outcome = if script.interrupted && !completion_wins {
            Outcome::Interrupted
        } else if text.starts_with("fail") {
            Outcome::Failed {
                detail: None,
                limit: None,
                message: "Scripted failure".into(),
            }
        } else {
            Outcome::Completed
        };
        emit(ProviderEvent::Terminal { outcome }).await;
        script.journal("terminal");
        if scenario == "queue-cleanup"
            && let Some(dir) = &script.dir
        {
            while !dir.join("exit").exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }
        script.journal("finished");
        return;
    }
    emit(ProviderEvent::Text {
        text: "The fake provider is streaming.".into(),
    })
    .await;
    script.journal("partial");
    if scenario == "delayed-interrupt" || scenario == "complete-on-stop" {
        while !script.interrupted {
            if !script.control(&mut input).await {
                return;
            }
        }
        if !script.gate("terminal", &mut input, false).await {
            return;
        }
        let outcome = if scenario == "complete-on-stop" {
            Outcome::Completed
        } else {
            Outcome::Interrupted
        };
        if scenario == "complete-on-stop" {
            emit(ProviderEvent::TextCompleted {
                text: "The fake provider is streaming.".into(),
            })
            .await;
        }
        emit(ProviderEvent::Terminal { outcome }).await;
        // Deliberate late output proves terminal settlement does not append it.
        emit(ProviderEvent::Text {
            text: " LATE OUTPUT MUST NOT APPEAR".into(),
        })
        .await;
    } else {
        if !script.gate("continue", &mut input, true).await {
            return;
        }
        match scenario.as_str() {
            "reported-failure" => {
                emit(ProviderEvent::Terminal {
                    outcome: Outcome::Failed {
                        detail: None,
                        limit: None,
                        message: "Fake provider reported a failure".into(),
                    },
                })
                .await
            }
            "unexpected-exit" => std::process::exit(23),
            "malformed" => {
                tokio::io::stdout()
                    .write_all(b"{not-json}\n")
                    .await
                    .unwrap();
            }
            "silent" => while script.control(&mut input).await {},
            _ if script.interrupted => {
                emit(ProviderEvent::Terminal {
                    outcome: Outcome::Interrupted,
                })
                .await
            }
            _ => {
                emit(ProviderEvent::Text {
                    text: " Completed through the real engine.".into(),
                })
                .await;
                emit(ProviderEvent::TextCompleted {
                    text: "The fake provider is streaming. Completed through the real engine."
                        .into(),
                })
                .await;
                emit(ProviderEvent::Terminal {
                    outcome: Outcome::Completed,
                })
                .await;
            }
        }
    }
    script.journal("finished");
}
