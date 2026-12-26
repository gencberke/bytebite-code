use serde_json::{Value, json};

/// The params of a `session/request_permission` request: the agent asks the
/// user to pick one option before a tool call proceeds.
#[derive(Clone, Debug, PartialEq)]
pub struct PermissionRequest {
    pub session: String,
    pub tool_call_id: String,
    /// The tool call's fields as sent with the request.
    pub tool_call: Value,
    pub options: Vec<PermissionOption>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PermissionOption {
    pub id: String,
    pub name: String,
    /// `allow_once`, `allow_always`, `reject_once` or `reject_always`.
    pub kind: String,
}

pub fn permission_request(params: &Value) -> Result<PermissionRequest, &'static str> {
    let session = params["sessionId"]
        .as_str()
        .ok_or("permission request names no session")?;
    let tool_call = &params["toolCall"];
    let tool_call_id = tool_call["toolCallId"]
        .as_str()
        .filter(|id| !id.is_empty())
        .ok_or("permission request names no tool call")?;
    let mut options = vec![];
    for option in params["options"]
        .as_array()
        .ok_or("permission request offers no options")?
    {
        let id = option["optionId"]
            .as_str()
            .filter(|id| !id.trim().is_empty())
            .ok_or("permission option has no id")?;
        if options
            .iter()
            .any(|known: &PermissionOption| known.id == id)
        {
            return Err("permission options share an id");
        }
        options.push(PermissionOption {
            id: id.into(),
            name: option["name"].as_str().unwrap_or("").into(),
            kind: option["kind"].as_str().unwrap_or("").into(),
        });
    }
    Ok(PermissionRequest {
        session: session.into(),
        tool_call_id: tool_call_id.into(),
        tool_call: tool_call.clone(),
        options,
    })
}

impl PermissionRequest {
    /// Refuse just this call, without changing the provider's future permissions.
    pub fn decline(&self) -> Value {
        self.options
            .iter()
            .find(|option| option.kind == "reject_once")
            .map(|option| permission_selected(&option.id))
            .unwrap_or_else(permission_cancelled)
    }
}

/// The response that picks one offered option.
pub fn permission_selected(option_id: &str) -> Value {
    json!({"outcome": {"outcome": "selected", "optionId": option_id}})
}

/// The response to a request whose prompt was cancelled.
pub fn permission_cancelled() -> Value {
    json!({"outcome": {"outcome": "cancelled"}})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_is_read_with_its_options_in_order() {
        let request = permission_request(&json!({
            "sessionId": "s1",
            "toolCall": {"toolCallId": "t1", "title": "Write a.txt", "kind": "edit"},
            "options": [
                {"optionId": "allow", "name": "Allow", "kind": "allow_once"},
                {"optionId": "deny", "name": "Deny", "kind": "reject_once"}
            ]
        }))
        .unwrap();
        assert_eq!(request.tool_call_id, "t1");
        assert_eq!(request.tool_call["title"], "Write a.txt");
        assert_eq!(
            request
                .options
                .iter()
                .map(|option| (option.id.as_str(), option.kind.as_str()))
                .collect::<Vec<_>>(),
            [("allow", "allow_once"), ("deny", "reject_once")]
        );
    }

    #[test]
    fn a_request_that_cannot_be_answered_is_refused() {
        for params in [
            json!({"toolCall": {"toolCallId": "t1"}, "options": []}),
            json!({"sessionId": "s1", "toolCall": {}, "options": []}),
            json!({"sessionId": "s1", "toolCall": {"toolCallId": "t1"}}),
            json!({"sessionId": "s1", "toolCall": {"toolCallId": "t1"},
                   "options": [{"optionId": " ", "kind": "allow_once"}]}),
            json!({"sessionId": "s1", "toolCall": {"toolCallId": "t1"},
                   "options": [{"optionId": "a"}, {"optionId": "a"}]}),
        ] {
            assert!(permission_request(&params).is_err(), "{params}");
        }
    }
}
