//! Requests an ACP agent waits on: approvals, choice questions and forms, the
//! answers that go back under the agent's own ids and keys, and the cards the
//! user sees. Shared by the ACP adapters; what differs is in `RequestWording`.
use crate::{
    FormElicitation, FormFieldKind, PermissionRequest, elicitation_accepted, elicitation_cancelled,
    permission_cancelled, permission_selected, tool_item,
};
use bytebite_code_contracts::{
    ApprovalOption, ApprovalOptionKind, Question, QuestionAnswer, QuestionOption,
};
use bytebite_code_provider::protocol::ProviderEvent;
use serde_json::{Map, Value, json};

/// The id of the one question a choice request is shown as.
pub const CHOICE_QUESTION_ID: &str = "question-0";
const CHOICE_LABEL_CHARS: usize = 512;

/// How one agent names its requests.
pub struct RequestWording {
    /// The agent's name in card titles and errors, such as "Antigravity".
    pub agent: &'static str,
    /// The suffix of the text field that takes an answer in the user's own
    /// words to a choice field: `q1_other` for Antigravity, `q0_custom` for
    /// OpenCode (observed).
    pub own_words_suffix: &'static str,
    /// OpenCode 2.5 places the question in description and a short header in title.
    pub description_is_prompt: bool,
}

/// A request from the agent waiting for the user. `native_id` is the JSON-RPC
/// id exactly as the agent sent it; the response echoes it.
pub struct Pending {
    pub native_id: Value,
    /// The tool call the request belongs to; empty where it names none.
    pub tool_call_id: String,
    /// The child session that asked, where the adapter follows children by
    /// session.
    pub child: Option<String>,
    agent: &'static str,
    kind: Kind,
}

/// One question of a form and where its answer goes.
struct FormQuestion {
    key: String,
    /// The native values, by the position of the choice shown.
    choices: Vec<String>,
    multi_select: bool,
    /// The field that takes an answer in the user's own words.
    text_key: Option<String>,
}

enum Kind {
    /// The native option ids for allowing once and for denying, where offered.
    Approval {
        allow: Option<String>,
        deny: Option<String>,
    },
    /// The native option ids, by the position of the choice shown.
    Question {
        choices: Vec<String>,
    },
    Form {
        questions: Vec<FormQuestion>,
    },
}

/// The app's id for a request: the native id as JSON text, so the string "1"
/// and the number 1 stay apart.
pub fn reference(native_id: &Value) -> String {
    format!("permission:{native_id}")
}

/// A label or prompt cut to the length a card shows.
pub fn choice_label(text: &str) -> String {
    match text.char_indices().nth(CHOICE_LABEL_CHARS) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

/// The single-use answers an approval card offers for the agent's
/// allow-once and reject-once options. An allow-always option would save a
/// permission rule; it is never offered or chosen.
fn approval_options(allow: Option<&str>, deny: Option<&str>) -> Vec<ApprovalOption> {
    let mut options = vec![];
    if allow.is_some() {
        options.push(ApprovalOption {
            id: "allow".into(),
            label: "Allow once".into(),
            detail: "Allow this action once.".into(),
            kind: Some(ApprovalOptionKind::AllowOnce),
        });
    }
    if deny.is_some() {
        options.push(ApprovalOption {
            id: "deny".into(),
            label: "Decline".into(),
            detail: "Do not allow this action.".into(),
            kind: Some(ApprovalOptionKind::Deny),
        });
    }
    options
}

/// An approval's title and what it is about. Commands and edits ask as every
/// provider's do; another call on a file keeps the agent's own title, and one
/// without a file has that title as its subject.
fn approval_text(tool: &Value, is_command: bool) -> (String, String) {
    let own = tool["title"].as_str().map(str::trim).unwrap_or("");
    let named = if own.is_empty() { "Tool" } else { own };
    let path = tool_item::path(tool);
    let subject = tool_item::command(tool)
        .or(path.clone())
        .unwrap_or_else(|| named.into());
    let title = if is_command {
        "Run this command?"
    } else if tool["kind"] == "edit" {
        "Allow edit?"
    } else if path.is_some() && !own.is_empty() {
        own
    } else {
        "Allow this tool?"
    };
    (title.into(), subject)
}

/// What a permission request becomes.
pub enum Normalized {
    /// Shown to the user as an approval or a question.
    Ask(Pending, Box<ProviderEvent>),
    /// Answered at once with this native allow-once option.
    Allow(String),
}

/// A permission request as an approval card, or with `allow_at_once` its
/// allow-once option. A request without that option is still shown.
pub fn approval(
    native_id: &Value,
    request: &PermissionRequest,
    allow_at_once: bool,
    is_command: bool,
    wording: &RequestWording,
) -> Result<Normalized, String> {
    let option = |kind: &str| {
        request
            .options
            .iter()
            .find(|option| option.kind == kind)
            .map(|option| option.id.clone())
    };
    let (allow, deny) = (option("allow_once"), option("reject_once"));
    if allow_at_once && let Some(allow) = allow {
        return Ok(Normalized::Allow(allow));
    }
    let options = approval_options(allow.as_deref(), deny.as_deref());
    if options.is_empty() {
        return Err(format!(
            "{} asked for a permission with no single-use answer",
            wording.agent
        ));
    }
    let (title, subject) = approval_text(&request.tool_call, is_command);
    let event = ProviderEvent::Approval {
        reference: reference(native_id),
        item_reference: request.tool_call_id.clone(),
        title,
        subject,
        is_command,
        reason: String::new(),
        scope: String::new(),
        details: String::new(),
        options,
    };
    let pending = Pending {
        native_id: native_id.clone(),
        tool_call_id: request.tool_call_id.clone(),
        child: None,
        agent: wording.agent,
        kind: Kind::Approval { allow, deny },
    };
    Ok(Normalized::Ask(pending, Box::new(event)))
}

/// A form as a question card. `None` when it holds a field the card cannot
/// show; the caller declines it and the agent asks in the chat instead.
pub fn form(
    native_id: &Value,
    form: &FormElicitation,
    wording: &RequestWording,
) -> Option<(Pending, ProviderEvent)> {
    let kind_of = |key: &str| {
        form.fields
            .iter()
            .find(|field| field.key == key)
            .map(|field| &field.kind)
    };
    let has_choices =
        |kind: &FormFieldKind| matches!(kind, FormFieldKind::Choice(_) | FormFieldKind::Choices(_));
    let suffix = wording.own_words_suffix;
    let mut questions = vec![];
    let mut shown = vec![];
    for field in &form.fields {
        let (choices, multi_select) = match &field.kind {
            FormFieldKind::Choice(choices) => (choices.as_slice(), false),
            FormFieldKind::Choices(choices) => (choices.as_slice(), true),
            // The text companion of a choice field is part of that question.
            FormFieldKind::Text
                if field
                    .key
                    .strip_suffix(suffix)
                    .and_then(kind_of)
                    .is_some_and(has_choices) =>
            {
                continue;
            }
            FormFieldKind::Text => (&[][..], false),
            FormFieldKind::Unsupported => return None,
        };
        let text_key = if choices.is_empty() {
            Some(field.key.clone())
        } else {
            Some(format!("{}{suffix}", field.key))
                .filter(|key| kind_of(key) == Some(&FormFieldKind::Text))
        };
        let (header, prompt) = if wording.description_is_prompt && !field.description.is_empty() {
            let header = (!field.title.is_empty() && field.title != field.description)
                .then(|| choice_label(&field.title));
            (header, &field.description)
        } else {
            (
                None,
                [&field.title, &field.description, &field.key]
                    .into_iter()
                    .find(|text| !text.is_empty())?,
            )
        };
        shown.push(Question {
            id: field.key.clone(),
            header,
            prompt: choice_label(prompt),
            options: choices
                .iter()
                .enumerate()
                .map(|(index, choice)| QuestionOption {
                    id: format!("option-{index}"),
                    label: choice_label(if choice.title.trim().is_empty() {
                        &choice.value
                    } else {
                        choice.title.trim()
                    }),
                    description: choice.description.as_deref().map(choice_label),
                })
                .collect(),
            multi_select,
            allow_free_text: text_key.is_some(),
            // A question the agent asked wants an answer; a bare text field
            // is optional unless the form requires it.
            optional: choices.is_empty() && !field.required,
        });
        questions.push(FormQuestion {
            key: field.key.clone(),
            choices: choices.iter().map(|choice| choice.value.clone()).collect(),
            multi_select,
            text_key,
        });
    }
    if questions.is_empty() {
        return None;
    }
    Some((
        Pending {
            native_id: native_id.clone(),
            tool_call_id: form.tool_call_id.clone().unwrap_or_default(),
            child: None,
            agent: wording.agent,
            kind: Kind::Form { questions },
        },
        ProviderEvent::Question {
            reference: reference(native_id),
            title: format!("{} question", wording.agent),
            questions: shown,
        },
    ))
}

impl Pending {
    /// A permission request shown as one question whose choices are the
    /// agent's options, answered with the chosen option's id.
    pub fn choice_request(
        native_id: &Value,
        tool_call_id: &str,
        choices: Vec<String>,
        wording: &RequestWording,
    ) -> Self {
        Self {
            native_id: native_id.clone(),
            tool_call_id: tool_call_id.into(),
            child: None,
            agent: wording.agent,
            kind: Kind::Question { choices },
        }
    }

    pub fn is_question(&self) -> bool {
        !matches!(self.kind, Kind::Approval { .. })
    }

    /// The response that tells the agent its prompt was cancelled.
    pub fn cancelled(&self) -> Value {
        match self.kind {
            Kind::Form { .. } => elicitation_cancelled(),
            _ => permission_cancelled(),
        }
    }

    /// The native option for the app's `allow` or `deny`.
    pub fn approval(&self, option: &str) -> Result<&str, String> {
        match (&self.kind, option) {
            (
                Kind::Approval {
                    allow: Some(id), ..
                },
                "allow",
            )
            | (Kind::Approval { deny: Some(id), .. }, "deny") => Ok(id),
            _ => Err(format!("Invalid {} approval answer", self.agent)),
        }
    }

    /// The response that carries the user's answers to a question.
    pub fn answer(&self, answers: &[QuestionAnswer]) -> Result<Value, String> {
        match &self.kind {
            Kind::Approval { .. } => Err(format!("Not an {} question", self.agent)),
            Kind::Question { choices } => Ok(permission_selected(self.choice(choices, answers)?)),
            Kind::Form { questions } => {
                Ok(elicitation_accepted(self.form_content(questions, answers)?))
            }
        }
    }

    /// The answered fields of a form under their native keys.
    fn form_content(
        &self,
        questions: &[FormQuestion],
        answers: &[QuestionAnswer],
    ) -> Result<Map<String, Value>, String> {
        let invalid = || format!("Invalid {} answer", self.agent);
        let mut content = Map::new();
        for answer in answers {
            let question = questions
                .iter()
                .find(|question| question.key == answer.question_id)
                .ok_or_else(invalid)?;
            if content.contains_key(&question.key) {
                return Err(invalid());
            }
            let chosen = answer
                .option_ids
                .iter()
                .map(|option| {
                    option
                        .strip_prefix("option-")
                        .and_then(|index| index.parse::<usize>().ok())
                        .and_then(|index| question.choices.get(index))
                        .ok_or_else(invalid)
                })
                .collect::<Result<Vec<_>, _>>()?;
            match chosen.as_slice() {
                [] => {}
                _ if question.multi_select => {
                    content.insert(question.key.clone(), json!(chosen));
                }
                [one] => {
                    content.insert(question.key.clone(), json!(one));
                }
                _ => return Err(invalid()),
            }
            let text = answer.text.trim();
            if !text.is_empty() {
                let key = question.text_key.as_ref().ok_or_else(invalid)?;
                if content.contains_key(key) {
                    return Err(invalid());
                }
                content.insert(key.clone(), json!(text));
            }
        }
        Ok(content)
    }

    /// The native option for the one choice the user picked.
    fn choice<'a>(
        &self,
        choices: &'a [String],
        answers: &[QuestionAnswer],
    ) -> Result<&'a str, String> {
        let [answer] = answers else {
            return Err(format!("Incomplete {} question answer", self.agent));
        };
        let invalid = || format!("Invalid {} answer", self.agent);
        let [option] = answer.option_ids.as_slice() else {
            return Err(invalid());
        };
        if answer.question_id != CHOICE_QUESTION_ID || !answer.text.trim().is_empty() {
            return Err(invalid());
        }
        option
            .strip_prefix("option-")
            .and_then(|index| index.parse::<usize>().ok())
            .and_then(|index| choices.get(index))
            .map(String::as_str)
            .ok_or_else(|| format!("Invalid {} option", self.agent))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only the single-use answers name a kind an agent answering for its
    /// child may choose (GEN-69, owner's answer of 2026-12-08).
    #[test]
    fn only_the_single_use_answers_name_a_kind() {
        let kinds: Vec<_> = approval_options(Some("allow-once"), Some("reject-once"))
            .into_iter()
            .map(|option| (option.id, option.kind))
            .collect();
        assert_eq!(
            kinds,
            [
                ("allow".to_owned(), Some(ApprovalOptionKind::AllowOnce)),
                ("deny".to_owned(), Some(ApprovalOptionKind::Deny))
            ]
        );
    }
    use crate::form_elicitation;

    /// The form OpenCode 2.4.2 sent for one question (GEN-288, observed):
    /// keys count from `q0` and the own-words field ends in `_custom`.
    #[test]
    fn the_own_words_field_follows_the_agents_suffix() {
        let opencode = RequestWording {
            agent: "OpenCode",
            own_words_suffix: "_custom",
            description_is_prompt: true,
        };
        let asked = form_elicitation(&json!({
            "sessionId": "ses_1", "toolCallId": "call_q", "mode": "form", "message": "Questions",
            "requestedSchema": {"type": "object", "properties": {
                "q0": {"type": "string", "title": "Which color?", "oneOf": [
                    {"const": "Red", "title": "Red", "description": "Warm"},
                    {"const": "Blue", "title": "Blue", "description": "Cool"}]},
                "q0_custom": {"type": "string", "title": "Type your own answer"}
            }}
        }))
        .unwrap();
        let (pending, event) = form(&json!(3), &asked, &opencode).unwrap();
        let ProviderEvent::Question {
            reference,
            title,
            questions,
        } = event
        else {
            panic!("a question");
        };
        assert_eq!(
            (reference.as_str(), title.as_str()),
            ("permission:3", "OpenCode question")
        );
        assert_eq!(
            questions.len(),
            1,
            "the own-words field is no question of its own"
        );
        assert!(questions[0].allow_free_text);
        assert_eq!(questions[0].prompt, "Which color?");
        assert_eq!(questions[0].options[1].description.as_deref(), Some("Cool"));
        let answer = |option_ids: &[&str], text: &str| QuestionAnswer {
            question_id: "q0".into(),
            option_ids: option_ids.iter().map(|id| id.to_string()).collect(),
            text: text.into(),
        };
        assert_eq!(
            pending.answer(&[answer(&["option-1"], "")]),
            Ok(json!({"action":"accept","content":{"q0":"Blue"}}))
        );
        assert_eq!(
            pending.answer(&[answer(&[], "Green")]),
            Ok(json!({"action":"accept","content":{"q0_custom":"Green"}}))
        );
        // Under another agent's suffix the same field is a question of its own.
        let antigravity = RequestWording {
            agent: "Antigravity",
            own_words_suffix: "_other",
            description_is_prompt: false,
        };
        let (_, event) = form(&json!(3), &asked, &antigravity).unwrap();
        let ProviderEvent::Question { questions, .. } = event else {
            panic!("a question");
        };
        assert_eq!(questions.len(), 2);
    }
}
