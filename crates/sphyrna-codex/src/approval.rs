use serde_json::{Value, json};
use sphyrna_contracts::ApprovalOption;
use sphyrna_provider::protocol::ProviderEvent;

pub(crate) struct Approval {
    pub id: Value,
    pub choices: Vec<(String, Value)>,
}

pub(crate) fn normalize(
    method: &str,
    id: Value,
    p: &Value,
) -> Result<(Approval, ProviderEvent), String> {
    let reference = serde_json::to_string(&id).map_err(|e| e.to_string())?;
    let mut choices = vec![];
    let mut options = vec![];
    let mut add = |label: String, detail: String, response: Value| {
        let option_id = format!("choice-{}", choices.len());
        options.push(ApprovalOption {
            id: option_id.clone(),
            label,
            detail,
        });
        choices.push((option_id, response));
    };
    let is_command = method == "item/commandExecution/requestApproval";
    let mut reason = p
        .get("reason")
        .and_then(Value::as_str)
        .unwrap_or("No reason supplied");
    let mut details = None;
    let (title, subject, scope) = match method {
        "item/commandExecution/requestApproval" => {
            if p.get("kind")
                .and_then(Value::as_str)
                .is_some_and(|s| s != "command")
            {
                return Err("Unsupported Codex capability: stdin approval".into());
            }
            add(
                "Allow once".into(),
                "Run this command once with the requested access.".into(),
                json!({"decision":"accept"}),
            );
            add(
                "Allow for this Turn".into(),
                "Use Codex's approval cache for this Turn.".into(),
                json!({"decision":"acceptForSession"}),
            );
            if let Some(amendment) = p
                .get("proposedExecpolicyAmendment")
                .filter(|v| !v.is_null())
            {
                add(
                    "Allow matching commands".into(),
                    format!("Apply the exact proposed execution rule: {amendment}"),
                    json!({"decision":{"acceptWithExecpolicyAmendment":{"execpolicy_amendment":amendment}}}),
                );
            }
            if let Some(amendments) = p
                .get("proposedNetworkPolicyAmendments")
                .and_then(Value::as_array)
            {
                for amendment in amendments {
                    add(
                        format!("Apply network rule {}", options_label(amendment)),
                        format!("Persist the provider-proposed network rule: {amendment}"),
                        json!({"decision":{"applyNetworkPolicyAmendment":{"network_policy_amendment":amendment}}}),
                    );
                }
            }
            add(
                "Deny".into(),
                "Do not run this command; Codex may continue.".into(),
                json!({"decision":"decline"}),
            );
            add(
                "Cancel turn".into(),
                "Deny the command and ask Codex to interrupt the Turn.".into(),
                json!({"decision":"cancel"}),
            );
            (
                "Command approval",
                p.get("command")
                    .and_then(Value::as_str)
                    .unwrap_or("Command not supplied")
                    .to_string(),
                format!(
                    "Working directory: {}{}",
                    p.get("cwd")
                        .and_then(Value::as_str)
                        .unwrap_or("not supplied"),
                    p.get("networkApprovalContext")
                        .filter(|v| !v.is_null())
                        .map(|v| format!("; Network access: {v}"))
                        .unwrap_or_default()
                ),
            )
        }
        "item/fileChange/requestApproval" => {
            add(
                "Allow once".into(),
                "Apply these proposed file changes once.".into(),
                json!({"decision":"accept"}),
            );
            add(
                "Allow for this Turn".into(),
                p.get("grantRoot")
                    .and_then(Value::as_str)
                    .map(|root| format!("Grant write access under {root} for this Turn."))
                    .unwrap_or_else(|| "Allow future changes to these files for this Turn.".into()),
                json!({"decision":"acceptForSession"}),
            );
            add(
                "Deny".into(),
                "Do not apply these file changes; Codex may continue.".into(),
                json!({"decision":"decline"}),
            );
            add(
                "Cancel turn".into(),
                "Deny these changes and ask Codex to interrupt the Turn.".into(),
                json!({"decision":"cancel"}),
            );
            (
                "File change approval",
                "Provider-proposed file changes".into(),
                p.get("grantRoot")
                    .and_then(Value::as_str)
                    .map(|s| format!("Requested write root: {s}; grant lasts at most this Turn"))
                    .unwrap_or_else(|| "Only the proposed files".into()),
            )
        }
        "item/permissions/requestApproval" => {
            let permissions = p
                .get("permissions")
                .ok_or("Codex permission approval lacks requested permissions")?;
            add(
                "Allow for turn".into(),
                "Grant exactly the requested permissions for this Turn.".into(),
                json!({"permissions":permissions,"scope":"turn"}),
            );
            add(
                "Allow for this Turn".into(),
                "Grant exactly the requested permissions for this Turn.".into(),
                json!({"permissions":permissions,"scope":"session"}),
            );
            add(
                "Deny".into(),
                "Grant no additional permissions.".into(),
                json!({"permissions":{},"scope":"turn"}),
            );
            (
                "Permission approval",
                format!("Requested permissions: {permissions}"),
                format!(
                    "Working directory: {}",
                    p.get("cwd")
                        .and_then(Value::as_str)
                        .unwrap_or("not supplied")
                ),
            )
        }
        crate::mcp_approval::METHOD => {
            let elicitation = crate::mcp_approval::describe(p)?;
            reason = elicitation.message;
            let mut form = json!({"once":elicitation.once["content"]});
            if let Some(response) = &elicitation.session {
                form["session"] = response["content"].clone();
            }
            details = Some(form);
            add(
                "Allow once".into(),
                "Allow this request once.".into(),
                elicitation.once,
            );
            if let Some(response) = elicitation.session {
                add(
                    "Allow for this session".into(),
                    "Let Codex remember this approval for the current session.".into(),
                    response,
                );
            }
            add(
                "Decline".into(),
                "Do not grant access. Codex may continue.".into(),
                json!({"action":"decline"}),
            );
            add(
                "Cancel".into(),
                "Cancel this request in Codex.".into(),
                json!({"action":"cancel"}),
            );
            (
                "MCP approval",
                elicitation.subject.into(),
                elicitation.server.into(),
            )
        }
        _ => return Err(format!("Unsupported blocking Codex capability: {method}")),
    };
    let event = ProviderEvent::Approval {
        reference,
        item_reference: p.get("itemId").and_then(Value::as_str).unwrap_or("").into(),
        title: title.into(),
        subject,
        is_command,
        reason: reason.into(),
        scope,
        details: serde_json::to_string_pretty(details.as_ref().unwrap_or(p)).unwrap(),
        options,
    };
    Ok((Approval { id, choices }, event))
}
fn options_label(value: &Value) -> String {
    value
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or("change")
        .into()
}
