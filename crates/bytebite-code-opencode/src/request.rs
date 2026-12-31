use bytebite_code_acp::{
    PermissionRequest,
    request::{Normalized, RequestWording, approval},
    tool_item,
};
use serde_json::Value;

/// OpenCode asks with its `question` tool as a form whose keys count from
/// `q0`, each choice field with a `<key>_custom` text field (observed).
pub(crate) const WORDING: RequestWording = RequestWording {
    agent: "OpenCode",
    own_words_suffix: "_custom",
    description_is_prompt: true,
};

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
    // A command's request carries its line as the title (observed).
    let is_command = tool["kind"] == "execute" || tool_item::command(tool).is_some();
    approval(native_id, request, !manual, is_command, &WORDING)
}
