use bytebite_code_contracts::{Question, QuestionAnswer, QuestionOption};
use bytebite_code_provider::protocol::ProviderEvent;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

/// The RPC id and native identities remain distinct from the engine's opaque
/// request reference. A resolution notification contains only thread and RPC id.
pub(crate) struct Request {
    pub id: Value,
    pub thread_id: String,
    pub turn_id: String,
    pub item_id: String,
    questions: Vec<NativeQuestion>,
    pub submitted: bool,
}
struct NativeQuestion {
    id: String,
    choices: HashMap<String, String>,
    other: bool,
}

fn object(value: &Value) -> Result<&Map<String, Value>, String> {
    value
        .as_object()
        .ok_or_else(|| "Codex question: expected an object".into())
}

fn nonempty<'a>(value: &'a Map<String, Value>, key: &str) -> Result<&'a str, String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| format!("Codex question: missing or empty {key}"))
}

pub(crate) fn is_nonsecret(question: &Value) -> bool {
    question
        .as_object()
        .is_some_and(|fields| matches!(fields.get("isSecret"), None | Some(Value::Bool(false))))
}

pub(crate) fn normalize(
    id: Value,
    params: &Value,
    thread_id: &str,
    turn_id: &str,
) -> Result<(String, Request, ProviderEvent), String> {
    let params = object(params)?;
    if nonempty(params, "threadId")? != thread_id || nonempty(params, "turnId")? != turn_id {
        return Err("Codex question belongs to another thread or Turn".into());
    }
    let item_id = nonempty(params, "itemId")?.to_string();
    // Default-mode request_user_input uses the same live RPC as Plan even
    // when it marks the question nonblocking for the client.
    if params.get("isBlocking").and_then(Value::as_bool).is_none() {
        return Err("Unsupported Codex question with an unverifiable blocking flag".into());
    }
    if params
        .get("autoResolutionMs")
        .is_some_and(|value| !value.is_null())
    {
        return Err("Unsupported Codex question with automatic resolution".into());
    }
    let raw_questions = params
        .get("questions")
        .and_then(Value::as_array)
        .filter(|questions| !questions.is_empty())
        .ok_or("Codex question: missing questions")?;
    let mut question_ids = HashSet::new();
    let mut native_questions = Vec::new();
    let mut questions = Vec::new();
    for raw in raw_questions {
        if !is_nonsecret(raw) {
            return Err("Unsupported Codex secret or unverifiable question".into());
        }
        let raw = object(raw)?;
        let question_id = nonempty(raw, "id")?.to_string();
        if !question_ids.insert(question_id.clone()) {
            return Err("Codex question: duplicate question id".into());
        }
        let header = nonempty(raw, "header")?.to_string();
        let prompt = nonempty(raw, "question")?.to_string();
        let other = raw
            .get("isOther")
            .map_or(Some(false), Value::as_bool)
            .ok_or("Codex question: unverifiable Other support")?;
        let raw_options = raw
            .get("options")
            .and_then(Value::as_array)
            .filter(|options| !options.is_empty())
            .ok_or("Unsupported Codex question without choices")?;
        let mut labels = HashSet::new();
        let mut choices = HashMap::new();
        let mut options = Vec::new();
        for (index, raw_option) in raw_options.iter().enumerate() {
            let raw_option = object(raw_option)?;
            let label = nonempty(raw_option, "label")?;
            if !labels.insert(label.trim().to_string()) {
                return Err("Codex question: ambiguous duplicate option label".into());
            }
            let description = raw_option
                .get("description")
                .and_then(Value::as_str)
                .ok_or("Codex question: missing option description")?;
            let option_id = format!("option-{index}");
            choices.insert(option_id.clone(), label.to_string());
            options.push(QuestionOption {
                id: option_id,
                label: label.to_string(),
                description: Some(description.to_string()),
            });
        }
        questions.push(Question {
            id: question_id.clone(),
            header: Some(header),
            prompt,
            options,
            multi_select: false,
            allow_free_text: other,
            optional: false,
        });
        native_questions.push(NativeQuestion {
            id: question_id,
            choices,
            other,
        });
    }
    let reference = serde_json::to_string(&json!({"kind":"codex-question", "threadId":thread_id, "turnId":turn_id, "itemId":item_id, "requestId":id})).map_err(|e| e.to_string())?;
    let request = Request {
        id,
        thread_id: thread_id.into(),
        turn_id: turn_id.into(),
        item_id,
        questions: native_questions,
        submitted: false,
    };
    let event = ProviderEvent::Question {
        reference: reference.clone(),
        title: "Codex question".into(),
        questions,
    };
    Ok((reference, request, event))
}

impl Request {
    pub fn answer(&self, answers: &[QuestionAnswer]) -> Result<Value, String> {
        if self.submitted || answers.len() != self.questions.len() {
            return Err("Invalid or already submitted Codex question response".into());
        }
        let mut result = Map::new();
        for answer in answers {
            let question = self
                .questions
                .iter()
                .find(|q| q.id == answer.question_id)
                .ok_or("Invalid Codex question id")?;
            let text = !answer.text.trim().is_empty();
            let value = match (answer.option_ids.as_slice(), text) {
                ([option], false) => question
                    .choices
                    .get(option)
                    .cloned()
                    .ok_or("Invalid Codex question option")?,
                ([], true) if question.other => answer.text.clone(),
                _ => return Err("Unsupported Codex question answer".into()),
            };
            if result
                .insert(question.id.clone(), json!({"answers":[value]}))
                .is_some()
            {
                return Err("Duplicate Codex question answer".into());
            }
        }
        Ok(json!({"answers":result}))
    }
}
