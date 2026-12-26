use bytebite_code_contracts::{
    ApprovalOption, ApprovalOptionKind, Question, QuestionAnswer, QuestionOption, ToolActionKind,
};
use bytebite_code_provider::protocol::ProviderEvent;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub enum Pending {
    Approval {
        input: Value,
        tool_id: String,
    },
    McpApproval {
        content: Map<String, Value>,
    },
    Question {
        input: Value,
        tool_id: String,
        questions: Vec<NativeQuestion>,
    },
}
pub struct NativeQuestion {
    prompt: String,
    options: Vec<String>,
    multi: bool,
}

pub struct Submitted {
    pub tool_id: Option<String>,
    pub denied: bool,
}

pub fn response(id: &str, answer: Value) -> Value {
    json!({"type":"control_response","response":{"subtype":"success","request_id":id,"response":answer}})
}

/// A model may propose a plan, but it cannot change the mode of the current Turn.
/// Return the completed plan separately so it survives the denied transition.
pub fn mode_transition(request: &Value) -> Result<Option<Option<(String, String)>>, String> {
    match request["tool_name"].as_str() {
        Some("EnterPlanMode") => Ok(Some(None)),
        Some("ExitPlanMode") => {
            let id = request["tool_use_id"]
                .as_str()
                .filter(|id| !id.is_empty())
                .ok_or("Claude plan transition missing tool use id")?;
            let plan = request["input"]["plan"]
                .as_str()
                .filter(|plan| !plan.trim().is_empty())
                .ok_or("Claude plan transition missing plan")?;
            Ok(Some(Some((format!("plan:{id}"), plan.into()))))
        }
        _ => Ok(None),
    }
}

/// Longest tool input an approval shows. A new file's whole text can be the input.
const SHOWN_INPUT_CHARS: usize = 8_000;

#[derive(Default)]
struct ApprovalPreview {
    bytes: Vec<u8>,
    chars: usize,
}

impl std::io::Write for ApprovalPreview {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        // Count UTF-8 leading bytes even if writes split a code point.
        for (index, byte) in bytes.iter().enumerate() {
            if byte & 0xc0 != 0x80 {
                if self.chars == SHOWN_INPUT_CHARS {
                    if index > 0 {
                        self.bytes.extend_from_slice(&bytes[..index]);
                        return Ok(index);
                    }
                    return Err(std::io::Error::other("approval preview full"));
                }
                self.chars += 1;
            }
        }
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn shown_input(input: &Value) -> String {
    let mut preview = ApprovalPreview::default();
    let truncated = serde_json::to_writer_pretty(&mut preview, input).is_err();
    let mut text =
        String::from_utf8(preview.bytes).expect("JSON preview ends at a character boundary");
    if truncated {
        text.push_str("\n… The rest is not shown.");
    }
    text
}

pub fn normalize(id: &str, request: &Value) -> Result<(Pending, ProviderEvent), String> {
    let tool = request["tool_name"]
        .as_str()
        .ok_or("Claude request missing tool name")?;
    let item = request["tool_use_id"]
        .as_str()
        .ok_or("Claude request missing tool use id")?;
    let input = request
        .get("input")
        .filter(|v| v.is_object())
        .ok_or("Claude request missing input")?
        .clone();
    if tool == "AskUserQuestion" {
        // The live can_use_tool callback and validated questions identify
        // the request even on clients that omit the interaction hint.
        if request
            .get("requires_user_interaction")
            .is_some_and(|value| value != true)
        {
            return Err("Claude question does not require user interaction".into());
        }
        let raw = input["questions"]
            .as_array()
            .filter(|v| (1..=4).contains(&v.len()))
            .ok_or("Unsupported Claude questions")?;
        let mut questions = vec![];
        let mut native = vec![];
        let mut prompts = HashSet::new();
        for (i, q) in raw.iter().enumerate() {
            let prompt = q["question"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or("Claude question missing prompt")?
                .to_owned();
            if !prompts.insert(prompt.clone()) {
                return Err("Claude questions have duplicate prompts".into());
            }
            let header = q["header"]
                .as_str()
                .ok_or("Claude question missing header")?
                .to_owned();
            let multi = q["multiSelect"]
                .as_bool()
                .ok_or("Claude question missing multiSelect")?;
            let choices = q["options"]
                .as_array()
                .filter(|v| (2..=4).contains(&v.len()))
                .ok_or("Unsupported Claude question options")?;
            let mut labels = vec![];
            let mut options = vec![];
            for (j, c) in choices.iter().enumerate() {
                let label = c["label"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .ok_or("Claude option missing label")?
                    .to_owned();
                if labels.contains(&label) {
                    return Err("Claude question has duplicate labels".into());
                }
                labels.push(label.clone());
                options.push(QuestionOption {
                    id: format!("option-{j}"),
                    label,
                    description: Some(
                        c["description"]
                            .as_str()
                            .ok_or("Claude option missing description")?
                            .into(),
                    ),
                });
            }
            questions.push(Question {
                id: format!("question-{i}"),
                header: Some(header),
                prompt: prompt.clone(),
                options,
                multi_select: multi,
                allow_free_text: true,
                optional: false,
            });
            native.push(NativeQuestion {
                prompt,
                options: labels,
                multi,
            });
        }
        Ok((
            Pending::Question {
                input,
                tool_id: item.into(),
                questions: native,
            },
            ProviderEvent::Question {
                reference: id.into(),
                title: "Claude question".into(),
                questions,
            },
        ))
    } else {
        let (_, action) = crate::tool_action::describe(tool, &input, Path::new(""));
        let kind = action.as_ref().map(|action| action.kind);
        let command = input["command"]
            .as_str()
            .filter(|_| kind == Some(ToolActionKind::Command));
        let is_command = command.is_some();
        let path = ["file_path", "notebook_path", "path", "filename", "fileName"]
            .into_iter()
            .filter_map(|field| input[field].as_str())
            .find(|s| !s.trim().is_empty());
        let blocked_path = request["blocked_path"]
            .as_str()
            .filter(|s| !s.trim().is_empty());
        // The page, query or connector a tool without a path acts on.
        let target = action.as_ref().map(|action| action.target.as_str());
        let subject = target
            .filter(|_| kind == Some(ToolActionKind::Mcp))
            .or(command)
            .or(path)
            .or(target)
            .or(blocked_path)
            .unwrap_or(tool)
            .to_owned();
        let scope = blocked_path.filter(|p| *p != subject).unwrap_or("").into();
        let title = match kind {
            _ if is_command => "Run this command?".into(),
            Some(ToolActionKind::Edit) => "Allow edit?".into(),
            // The connector and its tool are the subject.
            Some(ToolActionKind::Mcp) => "Allow this tool?".into(),
            _ => format!("Allow {tool}?"),
        };
        let mut details = request["description"].as_str().unwrap_or("").to_owned();
        // A command is shown whole; any other call shows what it was given.
        if !is_command && input.as_object().is_some_and(|input| !input.is_empty()) {
            if !details.is_empty() {
                details.push_str("\n\n");
            }
            details.push_str(&shown_input(&input));
        }
        let options = vec![
            ApprovalOption {
                id: "allow".into(),
                label: "Allow once".into(),
                detail: "Allow this action once.".into(),
                kind: Some(ApprovalOptionKind::AllowOnce),
            },
            ApprovalOption {
                id: "deny".into(),
                label: "Decline".into(),
                detail: "Do not allow this action.".into(),
                kind: Some(ApprovalOptionKind::Deny),
            },
        ];
        Ok((
            Pending::Approval {
                input,
                tool_id: item.into(),
            },
            ProviderEvent::Approval {
                reference: id.into(),
                item_reference: item.into(),
                title,
                subject,
                is_command,
                reason: request["decision_reason"].as_str().unwrap_or("").into(),
                scope,
                details,
                options,
            },
        ))
    }
}
impl Pending {
    pub fn tool_id(&self) -> Option<&str> {
        match self {
            Self::Approval { tool_id, .. } | Self::Question { tool_id, .. } => Some(tool_id),
            Self::McpApproval { .. } => None,
        }
    }
    pub fn approval(&self, option: &str) -> Result<Value, String> {
        match (self, option) {
            (Self::Approval { input, .. }, "allow") => {
                Ok(json!({"behavior":"allow","updatedInput":input}))
            }
            (Self::Approval { .. }, "deny") => {
                Ok(json!({"behavior":"deny","message":"Denied by the user"}))
            }
            (Self::McpApproval { content }, "once") => {
                Ok(json!({"action":"accept","content":content}))
            }
            (Self::McpApproval { .. }, "decline" | "cancel") => Ok(json!({"action":option})),
            _ => Err("Invalid Claude approval answer".into()),
        }
    }
    pub fn question(&self, answers: &[QuestionAnswer]) -> Result<Value, String> {
        let Self::Question {
            input, questions, ..
        } = self
        else {
            return Err("Not a Claude question".into());
        };
        if answers.len() != questions.len() {
            return Err("Incomplete Claude question answer".into());
        }
        let mut values = Map::new();
        let mut seen = HashSet::new();
        for answer in answers {
            let i = answer
                .question_id
                .strip_prefix("question-")
                .and_then(|s| s.parse::<usize>().ok())
                .ok_or("Invalid Claude question id")?;
            let q = questions.get(i).ok_or("Invalid Claude question id")?;
            if !seen.insert(i) {
                return Err("Duplicate Claude answer".into());
            }
            let text = answer.text.trim();
            let value = if !text.is_empty() && answer.option_ids.is_empty() {
                if q.multi {
                    json!([answer.text])
                } else {
                    json!(answer.text)
                }
            } else if !answer.option_ids.is_empty()
                && (text.is_empty() || q.multi)
                && (q.multi || answer.option_ids.len() == 1)
            {
                let mut picked = vec![];
                let mut unique = HashSet::new();
                for id in &answer.option_ids {
                    let n = id
                        .strip_prefix("option-")
                        .and_then(|s| s.parse::<usize>().ok())
                        .ok_or("Invalid Claude option")?;
                    if !unique.insert(n) {
                        return Err("Duplicate Claude option".into());
                    }
                    picked.push(q.options.get(n).ok_or("Invalid Claude option")?.clone());
                }
                if q.multi {
                    if !text.is_empty() {
                        picked.push(answer.text.clone());
                    }
                    json!(picked)
                } else {
                    json!(picked[0])
                }
            } else {
                return Err("Invalid Claude answer".into());
            };
            values.insert(q.prompt.clone(), value);
        }
        let mut updated = input.clone();
        updated["answers"] = Value::Object(values);
        Ok(json!({"behavior":"allow","updatedInput":updated}))
    }
}
pub type Requests = HashMap<String, Pending>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_write_preview_stops_serialization_at_a_character_boundary() {
        let input = json!({"content": "😀".repeat(500_000)});
        let mut preview = ApprovalPreview::default();
        assert!(serde_json::to_writer_pretty(&mut preview, &input).is_err());
        assert_eq!(
            String::from_utf8(preview.bytes).unwrap().chars().count(),
            SHOWN_INPUT_CHARS
        );
        let shown = shown_input(&input);
        assert!(shown.starts_with("{\n  \"content\": \"😀"));
        assert!(shown.ends_with("😀\n… The rest is not shown."));
        let exact = Value::String("ç".repeat(SHOWN_INPUT_CHARS - 2));
        assert_eq!(
            shown_input(&exact),
            serde_json::to_string_pretty(&exact).unwrap()
        );
    }

    #[test]
    fn live_question_without_interaction_hint_still_requires_an_answer() {
        let mut request = json!({"tool_name":"AskUserQuestion","tool_use_id":"tool",
            "input":{"questions":[{"header":"Color","question":"Which color?","multiSelect":false,
                "options":[{"label":"Red","description":"First"},{"label":"Blue","description":"Second"}]}]}});
        let (pending, event) = normalize("id", &request).unwrap();
        assert!(matches!(event, ProviderEvent::Question { .. }));
        assert!(pending.approval("allow").is_err());
        let result = pending
            .question(&[QuestionAnswer {
                question_id: "question-0".into(),
                option_ids: vec!["option-1".into()],
                text: String::new(),
            }])
            .unwrap();
        assert_eq!(result["updatedInput"]["answers"]["Which color?"], "Blue");
        request["requires_user_interaction"] = json!(false);
        assert!(normalize("id", &request).is_err());
    }

    fn kinds(event: ProviderEvent) -> Vec<(String, Option<ApprovalOptionKind>)> {
        let ProviderEvent::Approval { options, .. } = event else {
            panic!("an approval");
        };
        options
            .into_iter()
            .map(|option| (option.id, option.kind))
            .collect()
    }

    #[test]
    fn connector_approval_keeps_the_target_and_all_inputs() {
        for input in [
            json!({"command":"remove","issue":"APP-1"}),
            json!({"path":"archive","issue":"APP-1"}),
        ] {
            let (pending, event) = normalize(
                "r",
                &json!({
                    "tool_name":"mcp__tracker__delete_issue","tool_use_id":"t","input":input
                }),
            )
            .unwrap();
            let ProviderEvent::Approval {
                title,
                subject,
                details,
                is_command,
                ..
            } = event
            else {
                panic!("an approval")
            };
            assert_eq!(title, "Allow this tool?");
            assert_eq!(subject, "tracker.delete_issue");
            assert!(!is_command);
            assert_eq!(serde_json::from_str::<Value>(&details).unwrap(), input);
            assert_eq!(pending.approval("allow").unwrap()["updatedInput"], input);
        }
    }

    /// The card must say what is being allowed, not only which tool asks.
    #[test]
    fn an_approval_names_what_the_tool_acts_on() {
        let shown = |tool: &str, input: Value| {
            let (_, event) = normalize(
                "r1",
                &json!({"tool_name": tool, "tool_use_id": "t1", "input": input}),
            )
            .unwrap();
            let ProviderEvent::Approval {
                title,
                subject,
                details,
                ..
            } = event
            else {
                panic!("an approval");
            };
            (title, subject, details)
        };
        let (title, subject, details) = shown("Bash", json!({"command": "cargo test"}));
        assert_eq!(
            [title, subject, details],
            ["Run this command?", "cargo test", ""]
        );
        let (title, subject, details) = shown(
            "Edit",
            json!({"file_path": "/w/a.ts", "old_string": "1", "new_string": "2"}),
        );
        assert_eq!([&*title, &*subject], ["Allow edit?", "/w/a.ts"]);
        assert!(details.contains("\"new_string\": \"2\""), "{details}");
        let (title, subject, _) = shown("WebFetch", json!({"url": "https://example.test/a"}));
        assert_eq!(
            [&*title, &*subject],
            ["Allow WebFetch?", "https://example.test/a"]
        );
        let (title, subject, details) =
            shown("mcp__tracker__delete_issue", json!({"issue": "APP-1"}));
        assert_eq!(
            [&*title, &*subject],
            ["Allow this tool?", "tracker.delete_issue"]
        );
        assert!(details.contains("APP-1"), "{details}");
        let (_, _, details) = shown(
            "Write",
            json!({"file_path": "/w/a", "content": "é".repeat(SHOWN_INPUT_CHARS)}),
        );
        assert!(details.ends_with("The rest is not shown."));
    }

    /// Only the single-use answers name a kind an agent answering for its
    /// child may choose; an MCP server's consent and its cancel stay the
    /// user's (GEN-69).
    #[test]
    fn only_the_single_use_answers_name_a_kind() {
        use ApprovalOptionKind::{AllowOnce, Deny};
        let (_, tool) = normalize(
            "r1",
            &json!({"tool_name": "Bash", "tool_use_id": "t1",
                    "input": {"command": "cargo test"}}),
        )
        .unwrap();
        assert_eq!(
            kinds(tool),
            [
                ("allow".to_owned(), Some(AllowOnce)),
                ("deny".to_owned(), Some(Deny))
            ]
        );
        let (_, consent) = crate::mcp_approval::normalize(
            "r2",
            &json!({"mcp_server_name": "docs", "message": "Allow docs?",
                    "requested_schema": {"type": "object", "properties": {}}}),
        )
        .unwrap();
        assert_eq!(
            kinds(consent),
            [
                ("once".to_owned(), None),
                ("decline".to_owned(), Some(Deny)),
                ("cancel".to_owned(), None),
            ]
        );
    }
}
