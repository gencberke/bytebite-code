use bytebite_code_acp::{
    FormElicitation, PermissionRequest,
    request::{self as shared, RequestWording, approval_options, choice_label},
};
use bytebite_code_contracts::{Question, QuestionOption};
use bytebite_code_provider::{AGENT_SERVER, AGENT_TOOLS, protocol::ProviderEvent};
use serde_json::Value;

pub(crate) use bytebite_code_acp::request::{Pending, reference};

/// Antigravity 1.5.20 asks its questions as a form (`ask_question`, observed).
/// A choice field `q1` may come with a text field `q1_other` for an answer of
/// the user's own.
const WORDING: RequestWording = RequestWording {
    agent: "Antigravity",
    own_words_suffix: "_other",
    description_is_prompt: false,
};
/// Older runtimes ask a question through the permission method (read from T3
/// Code, not observed): the tool call id carries this prefix and the options
/// are the choices.
const QUESTION_PREFIX: &str = "interaction_";
#[cfg(test)]
const QUESTION_ID: &str = shared::CHOICE_QUESTION_ID;
#[cfg(test)]
use bytebite_code_contracts::QuestionAnswer;

/// What a permission request becomes.
pub(crate) enum Normalized {
    /// Shown to the user as an approval or a question.
    Ask(Pending, Box<ProviderEvent>),
    /// Full access: answered at once with this native allow-once option.
    Allow(String),
}

/// A form as a question card. `None` when it holds a field the card cannot
/// show; the caller declines it and the agent asks in the chat instead.
pub(crate) fn form(native_id: &Value, form: &FormElicitation) -> Option<(Pending, ProviderEvent)> {
    shared::form(native_id, form, &WORDING)
}

/// Known endpoint calls only. Antigravity 1.5.31 wraps the server,
/// tool and arguments in two copies. Never trust a title, a partial
/// request or conflicting copies for a permission decision.
pub(crate) fn endpoint_call(tool: &Value) -> Option<(&str, &Value)> {
    let name = tool["name"].as_str()?;
    let (operation, arguments) = if name == "call_mcp_tool" {
        let input = &tool["args"];
        if tool["kind"] != "execute"
            || input != &tool["rawInput"]
            || input.as_object()?.len() != 3
            || input["ServerName"] != AGENT_SERVER
            || !input["Arguments"].is_object()
        {
            return None;
        }
        (input["ToolName"].as_str()?, &input["Arguments"])
    } else {
        let operation = name
            .strip_prefix("mcp_")?
            .strip_prefix(AGENT_SERVER)?
            .strip_prefix('_')?;
        (operation, &tool["rawInput"])
    };
    AGENT_TOOLS
        .contains(&operation)
        .then_some((operation, arguments))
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
                    label: choice_label(if name.is_empty() { &option.id } else { name }),
                    description: None,
                }
            })
            .collect();
        let prompt = tool["title"].as_str().map(str::trim).unwrap_or("");
        let event = ProviderEvent::Question {
            reference,
            title: "Antigravity question".into(),
            questions: vec![Question {
                id: shared::CHOICE_QUESTION_ID.into(),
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
            Pending::choice_request(native_id, &request.tool_call_id, choices, &WORDING),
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
    let own_tool = agent_tools && endpoint_call(tool).is_some();
    if (full_access || own_tool)
        && let Some(allow) = allow
    {
        return Ok(Normalized::Allow(allow));
    }
    let options = approval_options(allow.as_deref(), deny.as_deref());
    if options.is_empty() {
        return Err("Antigravity asked for a permission with no single-use answer".into());
    }
    let command = bytebite_code_acp::tool_item::command(tool);
    let path = bytebite_code_acp::tool_item::path(tool);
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
        Pending::approval_request(native_id, &request.tool_call_id, allow, deny, &WORDING),
        Box::new(event),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_acp::{form_elicitation, permission_request};
    use serde_json::json;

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
    fn wrapped_mcp_permissions_need_matching_endpoint_identity_and_single_use_consent() {
        let input = json!({"ServerName":"bytebite-code","ToolName":"capabilities","Arguments":{}});
        let call = json!({"toolCallId":"c1","name":"call_mcp_tool","kind":"execute",
            "title":"MCP Tool capabilities","args":input,"rawInput":input});
        let verdict = |call, attached| {
            let mut req = write_request();
            req.tool_call = call;
            normalize(&json!(4), &req, false, attached).unwrap()
        };
        for (field, value) in [
            ("ServerName", "elsewhere"),
            ("ToolName", "capabilities_extra"),
        ] {
            for part in ["args", "rawInput", "both"] {
                let mut other = call.clone();
                for key in ["args", "rawInput"] {
                    if part == "both" || part == key {
                        other[key][field] = json!(value);
                    }
                }
                assert!(matches!(verdict(other, true), Normalized::Ask(..)));
            }
        }
        assert!(matches!(verdict(call.clone(), false), Normalized::Ask(..)));
        let mut imitation = call.clone();
        imitation["name"] = json!("run_command");
        assert!(matches!(verdict(imitation, true), Normalized::Ask(..)));
        let mut missing = call.clone();
        missing["args"] = Value::Null;
        assert!(matches!(verdict(missing, true), Normalized::Ask(..)));
        let mut conflicting = call.clone();
        conflicting["args"]["Arguments"]["text"] = json!("something else");
        assert!(matches!(verdict(conflicting, true), Normalized::Ask(..)));
        assert!(matches!(verdict(call, true), Normalized::Allow(option) if option == "allow"));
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
