use serde_json::{Map, Value, json};
use sphyrna_acp::{
    FormElicitation, FormFieldKind, PermissionRequest, elicitation_accepted, elicitation_cancelled,
    permission_cancelled, permission_selected,
};
use sphyrna_contracts::{ApprovalOption, Question, QuestionAnswer, QuestionOption};
use sphyrna_provider::{is_agent_tool, protocol::ProviderEvent};

/// Antigravity 1.5.20 asks its questions as a form (`ask_question`, observed).
/// A choice field `q1` may come with a text field `q1_other` for an answer of
/// the user's own.
const OTHER_SUFFIX: &str = "_other";
/// Older runtimes ask a question through the permission method (read from T3
/// Code, not observed): the tool call id carries this prefix and the options
/// are the choices.
const QUESTION_PREFIX: &str = "interaction_";
const QUESTION_ID: &str = "question-0";
const CHOICE_LABEL_CHARS: usize = 512;

/// A request from the agent waiting for the user. `native_id` is the JSON-RPC
/// id exactly as the agent sent it; the response echoes it.
pub(crate) struct Pending {
    pub native_id: Value,
    /// The tool call the request belongs to; empty where it names none.
    pub tool_call_id: String,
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

/// What a permission request becomes.
pub(crate) enum Normalized {
    /// Shown to the user as an approval or a question.
    Ask(Pending, Box<ProviderEvent>),
    /// Full access: answered at once with this native allow-once option.
    Allow(String),
}

/// The app's id for a request: the native id as JSON text, so the string "1"
/// and the number 1 stay apart.
pub(crate) fn reference(native_id: &Value) -> String {
    format!("permission:{native_id}")
}

/// A form as a question card. `None` when it holds a field the card cannot
/// show; the caller declines it and the agent asks in the chat instead.
pub(crate) fn form(native_id: &Value, form: &FormElicitation) -> Option<(Pending, ProviderEvent)> {
    let kind_of = |key: &str| {
        form.fields
            .iter()
            .find(|field| field.key == key)
            .map(|field| &field.kind)
    };
    let has_choices =
        |kind: &FormFieldKind| matches!(kind, FormFieldKind::Choice(_) | FormFieldKind::Choices(_));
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
                    .strip_suffix(OTHER_SUFFIX)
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
            Some(format!("{}{OTHER_SUFFIX}", field.key))
                .filter(|key| kind_of(key) == Some(&FormFieldKind::Text))
        };
        let prompt = [&field.title, &field.description, &field.key]
            .into_iter()
            .find(|text| !text.is_empty())?;
        shown.push(Question {
            id: field.key.clone(),
            header: None,
            prompt: bounded(prompt),
            options: choices
                .iter()
                .enumerate()
                .map(|(index, choice)| QuestionOption {
                    id: format!("option-{index}"),
                    label: bounded(if choice.title.trim().is_empty() {
                        &choice.value
                    } else {
                        choice.title.trim()
                    }),
                    description: None,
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
            kind: Kind::Form { questions },
        },
        ProviderEvent::Question {
            reference: reference(native_id),
            title: "Antigravity question".into(),
            questions: shown,
        },
    ))
}

/// `agent_tools` says the conversation has the app's agent endpoint, whose
/// own tools are allowed once without a Request in every mode (GEN-300).
pub(crate) fn normalize(
    native_id: &Value,
    request: &PermissionRequest,
    full_access: bool,
    agent_tools: bool,
) -> Result<Normalized, String> {
    let reference = reference(native_id);
    let native_id = native_id.clone();
    let tool = &request.tool_call;
    if request.tool_call_id.starts_with(QUESTION_PREFIX) {
        if request.options.is_empty() {
            return Err("Antigravity asked a question without choices".into());
        }
        let options = request
            .options
            .iter()
            .enumerate()
            .map(|(index, option)| {
                let name = option.name.trim();
                QuestionOption {
                    id: format!("option-{index}"),
                    label: bounded(if name.is_empty() { &option.id } else { name }),
                    description: None,
                }
            })
            .collect();
        let prompt = tool["title"].as_str().map(str::trim).unwrap_or("");
        let event = ProviderEvent::Question {
            reference,
            title: "Antigravity question".into(),
            questions: vec![Question {
                id: QUESTION_ID.into(),
                header: None,
                prompt: if prompt.is_empty() {
                    "Choose an option.".into()
                } else {
                    prompt.into()
                },
                options,
                multi_select: false,
                allow_free_text: false,
                optional: false,
            }],
        };
        let choices = request
            .options
            .iter()
            .map(|option| option.id.clone())
            .collect();
        return Ok(Normalized::Ask(
            Pending {
                native_id,
                tool_call_id: request.tool_call_id.clone(),
                kind: Kind::Question { choices },
            },
            Box::new(event),
        ));
    }
    // An allow-always option would save a permission rule; it is never offered or chosen.
    let option = |kind: &str| {
        request
            .options
            .iter()
            .find(|option| option.kind == kind)
            .map(|option| option.id.clone())
    };
    let (allow, deny) = (option("allow_once"), option("reject_once"));
    let own_tool = agent_tools
        && tool["name"]
            .as_str()
            .is_some_and(|name| is_agent_tool(name, "mcp_", "_"));
    if (full_access || own_tool)
        && let Some(allow) = allow
    {
        return Ok(Normalized::Allow(allow));
    }
    let mut options = vec![];
    if allow.is_some() {
        options.push(ApprovalOption {
            id: "allow".into(),
            label: "Allow once".into(),
            detail: "Allow this action once.".into(),
        });
    }
    if deny.is_some() {
        options.push(ApprovalOption {
            id: "deny".into(),
            label: "Deny".into(),
            detail: "Do not allow this action.".into(),
        });
    }
    if options.is_empty() {
        return Err("Antigravity asked for a permission with no single-use answer".into());
    }
    let command = crate::tool_item::command(tool);
    let path = crate::tool_item::path(tool);
    let title = tool["title"].as_str().map(str::trim).unwrap_or("");
    let subject = command
        .as_deref()
        .or(path.as_deref())
        .unwrap_or(if title.is_empty() { "Tool" } else { title })
        .to_owned();
    let event = ProviderEvent::Approval {
        reference,
        item_reference: request.tool_call_id.clone(),
        title: if title.is_empty() {
            "Antigravity approval".into()
        } else {
            title.into()
        },
        subject,
        is_command: command.is_some(),
        reason: String::new(),
        scope: String::new(),
        details: String::new(),
        options,
    };
    Ok(Normalized::Ask(
        Pending {
            native_id,
            tool_call_id: request.tool_call_id.clone(),
            kind: Kind::Approval { allow, deny },
        },
        Box::new(event),
    ))
}

impl Pending {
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
            _ => Err("Invalid Antigravity approval answer".into()),
        }
    }

    /// The response that carries the user's answers to a question.
    pub fn answer(&self, answers: &[QuestionAnswer]) -> Result<Value, String> {
        match &self.kind {
            Kind::Approval { .. } => Err("Not an Antigravity question".into()),
            Kind::Question { choices } => Ok(permission_selected(Self::choice(choices, answers)?)),
            Kind::Form { questions } => Ok(elicitation_accepted(Self::form_content(
                questions, answers,
            )?)),
        }
    }

    /// The answered fields of a form under their native keys.
    fn form_content(
        questions: &[FormQuestion],
        answers: &[QuestionAnswer],
    ) -> Result<Map<String, Value>, String> {
        let invalid = || "Invalid Antigravity answer".to_owned();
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
    fn choice<'a>(choices: &'a [String], answers: &[QuestionAnswer]) -> Result<&'a str, String> {
        let [answer] = answers else {
            return Err("Incomplete Antigravity question answer".into());
        };
        let [option] = answer.option_ids.as_slice() else {
            return Err("Invalid Antigravity answer".into());
        };
        if answer.question_id != QUESTION_ID || !answer.text.trim().is_empty() {
            return Err("Invalid Antigravity answer".into());
        }
        option
            .strip_prefix("option-")
            .and_then(|index| index.parse::<usize>().ok())
            .and_then(|index| choices.get(index))
            .map(String::as_str)
            .ok_or_else(|| "Invalid Antigravity option".into())
    }
}

fn bounded(text: &str) -> String {
    match text.char_indices().nth(CHOICE_LABEL_CHARS) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use sphyrna_acp::{form_elicitation, permission_request};

    fn request(tool_call: Value, options: Value) -> PermissionRequest {
        permission_request(&json!({"sessionId":"s1","toolCall":tool_call,"options":options}))
            .unwrap()
    }

    fn write_request() -> PermissionRequest {
        request(
            json!({"toolCallId":"t1","title":"Write hello.txt","kind":"edit",
                   "locations":[{"path":"/work/hello.txt"}]}),
            json!([
                {"optionId":"always","name":"Always allow","kind":"allow_always"},
                {"optionId":"allow","name":"Allow","kind":"allow_once"},
                {"optionId":"deny","name":"Deny","kind":"reject_once"}
            ]),
        )
    }

    #[test]
    fn an_approval_offers_only_single_use_answers() {
        let Normalized::Ask(pending, event) =
            normalize(&json!("1"), &write_request(), false, false).unwrap()
        else {
            panic!("manual mode asks the user");
        };
        let ProviderEvent::Approval {
            reference,
            item_reference,
            subject,
            is_command,
            options,
            ..
        } = *event
        else {
            panic!("an approval");
        };
        assert_eq!(reference, r#"permission:"1""#);
        assert_eq!(item_reference, "t1");
        assert_eq!(subject, "/work/hello.txt");
        assert!(!is_command);
        assert_eq!(
            options
                .iter()
                .map(|option| option.id.as_str())
                .collect::<Vec<_>>(),
            ["allow", "deny"]
        );
        assert_eq!(pending.approval("allow"), Ok("allow"));
        assert_eq!(pending.approval("deny"), Ok("deny"));
        assert!(pending.approval("always").is_err());
    }

    #[test]
    fn full_access_allows_once_and_never_always() {
        assert!(matches!(
            normalize(&json!(2), &write_request(), true, false).unwrap(),
            Normalized::Allow(option) if option == "allow"
        ));
        let always_only = request(
            json!({"toolCallId":"t1","title":"Run"}),
            json!([{"optionId":"always","name":"Always","kind":"allow_always"},
                   {"optionId":"deny","name":"Deny","kind":"reject_once"}]),
        );
        let Normalized::Ask(pending, _) = normalize(&json!(3), &always_only, true, false).unwrap()
        else {
            panic!("without an allow-once option the user is asked");
        };
        assert!(pending.approval("allow").is_err());
        assert_eq!(pending.approval("deny"), Ok("deny"));
    }

    #[test]
    fn a_question_answers_with_the_native_choice() {
        let question = request(
            json!({"toolCallId":"interaction_7","title":"Which color?"}),
            json!([{"optionId":"c-red","name":"Red","kind":"allow_once"},
                   {"optionId":"c-blue","name":"","kind":"allow_once"}]),
        );
        // Full access never answers a question.
        let Normalized::Ask(pending, event) =
            normalize(&json!("q"), &question, true, false).unwrap()
        else {
            panic!("a question waits for the user");
        };
        let ProviderEvent::Question { questions, .. } = *event else {
            panic!("a question");
        };
        assert_eq!(questions[0].prompt, "Which color?");
        assert_eq!(
            questions[0]
                .options
                .iter()
                .map(|option| (option.id.as_str(), option.label.as_str()))
                .collect::<Vec<_>>(),
            [("option-0", "Red"), ("option-1", "c-blue")]
        );
        let answer = |option_ids: &[&str], text: &str| QuestionAnswer {
            question_id: QUESTION_ID.into(),
            option_ids: option_ids.iter().map(|id| id.to_string()).collect(),
            text: text.into(),
        };
        assert_eq!(
            pending.answer(&[answer(&["option-1"], "")]),
            Ok(json!({"outcome":{"outcome":"selected","optionId":"c-blue"}}))
        );
        assert!(pending.answer(&[answer(&["option-2"], "")]).is_err());
        assert!(
            pending
                .answer(&[answer(&["option-0", "option-1"], "")])
                .is_err()
        );
        assert!(pending.answer(&[answer(&[], "blue")]).is_err());
        assert!(pending.approval("allow").is_err());
        assert_eq!(
            pending.cancelled(),
            json!({"outcome":{"outcome":"cancelled"}})
        );
    }

    /// The form Antigravity 1.5.20 sent for two questions (observed).
    fn two_questions() -> FormElicitation {
        form_elicitation(&json!({
            "sessionId": "s1", "toolCallId": "call_1", "mode": "form",
            "message": "The agent has 2 questions.",
            "requestedSchema": {"type": "object", "properties": {
                "q1": {"type": "string", "title": "Which color?", "oneOf": [
                    {"const": "1", "title": "Amber"}, {"const": "2", "title": "Blue"}]},
                "q1_other": {"type": "string", "title": "Other",
                             "description": "Optional free-form answer to: Which color?"},
                "q2": {"type": "array", "title": "Which sizes?", "items": {"anyOf": [
                    {"const": "1", "title": "Small"}, {"const": "2", "title": "Medium"},
                    {"const": "3", "title": "Large"}]}},
                "q2_other": {"type": "string", "title": "Other",
                             "description": "Optional free-form answer to: Which sizes?"}
            }}
        }))
        .unwrap()
    }

    #[test]
    fn a_form_is_one_card_and_answers_under_its_native_keys() {
        let (pending, event) = form(&json!("1"), &two_questions()).unwrap();
        assert!(pending.is_question());
        assert_eq!(pending.tool_call_id, "call_1");
        let ProviderEvent::Question {
            reference,
            questions,
            ..
        } = event
        else {
            panic!("a question");
        };
        assert_eq!(reference, "permission:\"1\"");
        // The "Other" fields are not questions of their own.
        assert_eq!(
            questions
                .iter()
                .map(|question| (
                    question.id.as_str(),
                    question.prompt.as_str(),
                    question.multi_select,
                    question.allow_free_text,
                    question.optional,
                    question
                        .options
                        .iter()
                        .map(|option| option.label.as_str())
                        .collect::<Vec<_>>()
                ))
                .collect::<Vec<_>>(),
            [
                (
                    "q1",
                    "Which color?",
                    false,
                    true,
                    false,
                    vec!["Amber", "Blue"]
                ),
                (
                    "q2",
                    "Which sizes?",
                    true,
                    true,
                    false,
                    vec!["Small", "Medium", "Large"]
                ),
            ]
        );
        let answer = |question: &str, option_ids: &[&str], text: &str| QuestionAnswer {
            question_id: question.into(),
            option_ids: option_ids.iter().map(|id| id.to_string()).collect(),
            text: text.into(),
        };
        assert_eq!(
            pending.answer(&[
                answer("q1", &["option-1"], ""),
                answer("q2", &["option-0", "option-2"], " and XL ")
            ]),
            Ok(json!({"action":"accept","content":{
                "q1":"2","q2":["1","3"],"q2_other":"and XL"}}))
        );
        // An answer in the user's own words goes to the companion field.
        assert_eq!(
            pending.answer(&[answer("q1", &[], "Green")]),
            Ok(json!({"action":"accept","content":{"q1_other":"Green"}}))
        );
        for invalid in [
            vec![answer("q3", &["option-0"], "")],
            vec![answer("q1", &["option-2"], "")],
            vec![answer("q1", &["option-0", "option-1"], "")],
            vec![
                answer("q1", &["option-0"], ""),
                answer("q1", &["option-1"], ""),
            ],
        ] {
            assert!(pending.answer(&invalid).is_err(), "{invalid:?}");
        }
        assert!(pending.approval("allow").is_err());
        assert_eq!(pending.cancelled(), json!({"action":"cancel"}));
    }

    #[test]
    fn a_form_the_card_cannot_show_is_not_asked() {
        let read = |properties: Value| {
            form_elicitation(&json!({"mode":"form","message":"",
                                     "requestedSchema":{"properties":properties}}))
            .unwrap()
        };
        // A number has no place on a question card.
        let mixed = read(json!({"name":{"type":"string","title":"Name"},
                                "age":{"type":"integer","title":"Age"}}));
        assert!(form(&json!(1), &mixed).is_none());
        // Text alone is a question to type an answer to.
        let (pending, event) = form(
            &json!(1),
            &read(json!({"name":{"type":"string","title":"Your name?"}})),
        )
        .unwrap();
        let ProviderEvent::Question { questions, .. } = event else {
            panic!("a question");
        };
        assert!(questions[0].options.is_empty() && questions[0].allow_free_text);
        assert!(questions[0].optional);
        assert_eq!(pending.tool_call_id, "");
        assert_eq!(
            pending.answer(&[QuestionAnswer {
                question_id: "name".into(),
                option_ids: vec![],
                text: "Ada".into()
            }]),
            Ok(json!({"action":"accept","content":{"name":"Ada"}}))
        );
    }
}
