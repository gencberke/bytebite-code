use bytebite_code_acp::{
    FormElicitation, PermissionRequest,
    request::{self as shared, RequestWording, approval_options},
    tool_item,
};
use bytebite_code_provider::protocol::ProviderEvent;
use serde_json::Value;

pub(crate) use bytebite_code_acp::request::{Pending, reference};

/// OpenCode asks with its `question` tool as a form whose keys count from
/// `q0`, each choice field with a `<key>_custom` text field (observed).
const WORDING: RequestWording = RequestWording {
    agent: "OpenCode",
    own_words_suffix: "_custom",
    description_is_prompt: true,
};

/// What a permission request becomes.
pub(crate) enum Normalized {
    /// Shown to the user as an approval.
    Ask(Pending, Box<ProviderEvent>),
    /// Answered at once with this native allow-once option.
    Allow(String),
}

pub(crate) fn form(native_id: &Value, form: &FormElicitation) -> Option<(Pending, ProviderEvent)> {
    shared::form(native_id, form, &WORDING)
}

/// OpenCode offers `once` (allow once), `always` and `reject` (observed).
/// Only the single-use answers are shown or chosen, so no rule is saved. In
/// Full access every request is allowed once; one
/// without that answer is shown.
pub(crate) fn normalize(
    native_id: &Value,
    request: &PermissionRequest,
    manual: bool,
) -> Result<Normalized, String> {
    let tool = &request.tool_call;
    let option = |kind: &str| {
        request
            .options
            .iter()
            .find(|option| option.kind == kind)
            .map(|option| option.id.clone())
    };
    let (allow, deny) = (option("allow_once"), option("reject_once"));
    let kind = tool["kind"].as_str().unwrap_or("");
    if !manual && let Some(allow) = &allow {
        return Ok(Normalized::Allow(allow.clone()));
    }
    let options = approval_options(allow.as_deref(), deny.as_deref());
    if options.is_empty() {
        return Err("OpenCode asked for a permission with no single-use answer".into());
    }
    let command = tool_item::command(tool);
    let path = tool_item::path(tool);
    let title = tool["title"].as_str().map(str::trim).unwrap_or("");
    // A command's request carries its line as the title (observed).
    let subject = command
        .as_deref()
        .or(path.as_deref())
        .unwrap_or(if title.is_empty() { "Tool" } else { title })
        .to_owned();
    let event = ProviderEvent::Approval {
        reference: reference(native_id),
        item_reference: request.tool_call_id.clone(),
        title: if title.is_empty() {
            "OpenCode approval".into()
        } else {
            title.into()
        },
        subject,
        is_command: kind == "execute" || command.is_some(),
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
