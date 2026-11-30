use serde_json::Value;
use sphyrna_acp::PermissionRequest;
use sphyrna_contracts::{ApprovalOption, Question, QuestionAnswer, QuestionOption};
use sphyrna_provider::protocol::ProviderEvent;

/// Antigravity asks questions through the permission method. Their tool call
/// id carries this prefix and their options are the choices.
const QUESTION_PREFIX: &str = "interaction_";
const QUESTION_ID: &str = "question-0";
const CHOICE_LABEL_CHARS: usize = 512;

/// A permission request waiting for the user. `native_id` is the JSON-RPC id
/// exactly as the agent sent it; the response echoes it.
pub(crate) struct Pending {
    pub native_id: Value,
    pub tool_call_id: String,
    kind: Kind,
}

enum Kind {
    /// The native option ids for allowing once and for denying, where offered.
    Approval {
        allow: Option<String>,
        deny: Option<String>,
    },
    /// The native option ids, by the position of the choice shown.
    Question { choices: Vec<String> },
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

pub(crate) fn normalize(
    native_id: &Value,
    request: &PermissionRequest,
    full_access: bool,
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
    if full_access && let Some(allow) = allow {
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
        matches!(self.kind, Kind::Question { .. })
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

    /// The native option for the one choice the user picked.
    pub fn question(&self, answers: &[QuestionAnswer]) -> Result<&str, String> {
        let Kind::Question { choices } = &self.kind else {
            return Err("Not an Antigravity question".into());
        };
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
    use sphyrna_acp::permission_request;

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
            normalize(&json!("1"), &write_request(), false).unwrap()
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
            normalize(&json!(2), &write_request(), true).unwrap(),
            Normalized::Allow(option) if option == "allow"
        ));
        let always_only = request(
            json!({"toolCallId":"t1","title":"Run"}),
            json!([{"optionId":"always","name":"Always","kind":"allow_always"},
                   {"optionId":"deny","name":"Deny","kind":"reject_once"}]),
        );
        let Normalized::Ask(pending, _) = normalize(&json!(3), &always_only, true).unwrap() else {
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
        let Normalized::Ask(pending, event) = normalize(&json!("q"), &question, true).unwrap()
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
        assert_eq!(pending.question(&[answer(&["option-1"], "")]), Ok("c-blue"));
        assert!(pending.question(&[answer(&["option-2"], "")]).is_err());
        assert!(
            pending
                .question(&[answer(&["option-0", "option-1"], "")])
                .is_err()
        );
        assert!(pending.question(&[answer(&[], "blue")]).is_err());
        assert!(pending.approval("allow").is_err());
    }
}
