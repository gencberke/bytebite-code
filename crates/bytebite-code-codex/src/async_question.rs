//! Codex sends async questions as completed agent messages. There is no
//! server RPC to answer. A reply is user input to this exact live Turn.
use crate::{shared_host::WritePermit, steering, turn_connection::TurnConnection};
use bytebite_code_contracts::{Question, QuestionAnswer, QuestionOption};
use bytebite_code_provider::{ResponsePermit, protocol::ProviderEvent};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};
use tokio::{sync::mpsc::UnboundedSender, time::Instant};

const PREFIX: &str = "bytebite-code:question:";

#[derive(Default)]
pub(crate) struct AsyncQuestions {
    // Keep item identities through terminal replay, even after resolution.
    items: HashSet<String>,
    started: HashSet<String>,
    pending: HashMap<String, Pending>,
}

struct Pending {
    questions: Vec<Question>,
    rpc: String,
    deadline: Option<Instant>,
}

fn parse(item: &Value) -> Option<Vec<Question>> {
    let raw = item["questions"].as_array().filter(|q| !q.is_empty())?;
    raw.iter()
        .enumerate()
        .map(|(i, q)| {
            if !crate::question::is_nonsecret(q) {
                return None;
            }
            let prompt = q["title"].as_str().filter(|s| !s.trim().is_empty())?;
            let options = match &q["options"] {
                Value::Null => vec![],
                Value::Array(labels) => labels
                    .iter()
                    .enumerate()
                    .map(|(j, label)| {
                        Some(QuestionOption {
                            id: format!("option-{j}"),
                            label: label.as_str().filter(|s| !s.trim().is_empty())?.into(),
                            description: None,
                        })
                    })
                    .collect::<Option<Vec<_>>>()?,
                _ => return None,
            };
            Some(Question {
                id: format!("question-{i}"),
                header: None,
                prompt: prompt.into(),
                options,
                multi_select: false,
                allow_free_text: true,
                optional: false,
            })
        })
        .collect()
}

impl AsyncQuestions {
    pub fn contains(&self, item_id: &str) -> bool {
        self.items.contains(item_id)
    }

    pub fn observe(
        &mut self,
        method: &str,
        params: &Value,
        can_ask: bool,
        events: &UnboundedSender<ProviderEvent>,
    ) -> bool {
        if method == "item/agentMessage/delta" {
            return params["itemId"]
                .as_str()
                .is_some_and(|id| self.started.contains(id) || self.contains(id));
        }
        if !matches!(method, "item/started" | "item/completed") {
            return false;
        }
        let item = &params["item"];
        let Some(id) = item["id"].as_str().filter(|s| !s.trim().is_empty()) else {
            return false;
        };
        if self.contains(id) {
            return true;
        }
        if method == "item/completed" {
            self.started.remove(id);
        }
        if !can_ask || item["type"] != "agentMessage" || item["delivery"] != "async" {
            return false;
        }
        // The completed item contains the full text as well as the questions.
        // Hold off rendering deltas so we can display either the card or the
        // ordinary message if it turns out not to be a supported question.
        if method == "item/started" {
            self.started.insert(id.into());
            return true;
        }
        let Some(questions) = parse(item) else {
            return false;
        };
        let reference = json!({"kind":"codex-async-question","threadId":params["threadId"],
            "turnId":params["turnId"],"itemId":id})
        .to_string();
        let rpc = format!(
            "{PREFIX}{}:{}",
            params["turnId"].as_str().unwrap(),
            self.items.len()
        );
        self.items.insert(id.into());
        self.pending.insert(
            reference.clone(),
            Pending {
                questions: questions.clone(),
                rpc,
                deadline: None,
            },
        );
        let _ = events.send(ProviderEvent::Question {
            reference,
            title: "Codex question".into(),
            questions,
        });
        true
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.pending.values().filter_map(|p| p.deadline).min()
    }

    pub fn expire(&mut self, events: &UnboundedSender<ProviderEvent>) {
        let now = Instant::now();
        self.pending.retain(|reference, p| {
            if p.deadline.is_some_and(|d| d <= now) {
                let _ = events.send(ProviderEvent::RequestExpired {
                    reference: reference.clone(),
                });
                return false;
            }
            true
        });
    }

    pub fn handle_response(
        &mut self,
        message: &Value,
        turn: &str,
        events: &UnboundedSender<ProviderEvent>,
    ) -> bool {
        let Some(id) = message["id"]
            .as_str()
            .filter(|id| id.starts_with(PREFIX) && message.get("method").is_none())
        else {
            return false;
        };
        if let Some(reference) = self
            .pending
            .iter()
            .find(|(_, p)| p.rpc == id && p.deadline.is_some())
            .map(|(r, _)| r.clone())
        {
            self.pending.remove(&reference);
            let _ = events.send(
                if message.get("error").is_none() && message["result"]["turnId"] == turn {
                    ProviderEvent::RequestResolved { reference }
                } else {
                    ProviderEvent::RequestExpired { reference }
                },
            );
        }
        true
    }

    pub async fn answer(
        &mut self,
        runtime: &mut TurnConnection,
        events: &UnboundedSender<ProviderEvent>,
        target: (&str, &str),
        reference: String,
        answers: &[QuestionAnswer],
        permit: ResponsePermit,
    ) -> Result<(), String> {
        let Some(p) = self
            .pending
            .get_mut(&reference)
            .filter(|p| p.deadline.is_none())
        else {
            return Ok(());
        };
        let mut lines = vec![];
        for q in &p.questions {
            let a = answers
                .iter()
                .find(|a| a.question_id == q.id)
                .ok_or("Missing question answer")?;
            let value = match a.option_ids.as_slice() {
                [option] if a.text.trim().is_empty() => {
                    &q.options
                        .iter()
                        .find(|o| &o.id == option)
                        .ok_or("Unknown question option")?
                        .label
                }
                [] if !a.text.trim().is_empty() => &a.text,
                _ => return Err("Invalid question answer".into()),
            };
            lines.push(format!("{}\n{}", q.prompt, value));
        }
        let request = json!({"id":p.rpc,"method":"turn/steer","params":{
            "threadId":target.0,"expectedTurnId":target.1,"input":steering::steer_input(&lines.join("\n\n"), &[])
        }});
        // The shared host appends @ and a u64 to this request id.
        let reserve = if runtime.shared() { 21 } else { 0 };
        if serde_json::to_vec(&request).map_or(true, |bytes| {
            bytes.len() + reserve > bytebite_code_runtime::FRAME_LIMIT
        }) {
            self.pending.remove(&reference);
            let _ = events.send(ProviderEvent::RequestExpired { reference });
            return Ok(());
        }
        if runtime
            .write_guarded(&request, Some(WritePermit::Answer(permit)))
            .await?
        {
            p.deadline = Some(Instant::now() + Duration::from_secs(5));
            let _ = events.send(ProviderEvent::ResponseSubmitted { reference });
        }
        Ok(())
    }
}
