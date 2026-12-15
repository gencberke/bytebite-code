use crate::request::Pending;
use bytebite_code_contracts::{ApprovalOption, ApprovalOptionKind};
use bytebite_code_provider::protocol::ProviderEvent;
use serde_json::{Map, Value};

pub(crate) const SUBTYPE: &str = "elicitation";

pub(crate) fn normalize(
    id: &str,
    request: &Value,
) -> Result<(Pending, ProviderEvent), &'static str> {
    match request["mode"].as_str() {
        None if request["mode"].is_null() => (),
        Some("form") => (),
        Some("url") => return Err("This request needs a URL to be opened."),
        _ => return Err("This request uses an unsupported mode."),
    }
    let server = nonempty(&request["mcp_server_name"]).ok_or("The request has no server name.")?;
    let reason = nonempty(&request["message"]).ok_or("The request has no prompt.")?;
    let subject = nonempty(&request["display_name"])
        .or_else(|| nonempty(&request["title"]))
        .unwrap_or(server);
    let content = consent_content(&request["requested_schema"])?;
    let mut details = nonempty(&request["description"])
        .unwrap_or_default()
        .to_owned();
    if !content.is_empty() {
        if !details.is_empty() {
            details.push_str("\n\n");
        }
        details.push_str(&serde_json::to_string_pretty(&content).unwrap());
    }
    // Allowing is the user's consent to what the server asks, so it names
    // no kind an agent could choose; declining is a plain denial.
    let options = [
        ("once", "Allow once", "Allow this request once.", None),
        (
            "decline",
            "Decline",
            "Do not grant access. Claude can continue.",
            Some(ApprovalOptionKind::Deny),
        ),
        ("cancel", "Cancel", "Cancel this request in Claude.", None),
    ]
    .into_iter()
    .map(|(id, label, detail, kind)| ApprovalOption {
        id: id.into(),
        label: label.into(),
        detail: detail.into(),
        kind,
    })
    .collect();
    Ok((
        Pending::McpApproval { content },
        ProviderEvent::Approval {
            reference: id.into(),
            item_reference: String::new(),
            title: "MCP approval".into(),
            subject: subject.into(),
            is_command: false,
            reason: reason.into(),
            scope: server.into(),
            details,
            options,
        },
    ))
}

fn consent_content(schema: &Value) -> Result<Map<String, Value>, &'static str> {
    const INVALID: &str = "This request has no supported form schema.";
    let schema = schema.as_object().ok_or(INVALID)?;
    if schema.get("type").is_some_and(|kind| kind != "object") {
        return Err(INVALID);
    }
    let mut content = Map::new();
    if let Some(properties) = schema.get("properties") {
        for (name, field) in properties.as_object().ok_or(INVALID)? {
            if !field.is_object() {
                return Err(INVALID);
            }
            let options = if let Some(choices) = field["oneOf"].as_array() {
                choices.iter().map(|choice| &choice["const"]).collect()
            } else {
                field["enum"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
            };
            // Consent may choose a one-time value or turn off persistence. Arbitrary
            // defaults could submit data or widen permission without the user's knowledge.
            if let Some(choice) = options.iter().copied().find(|choice| is_once(choice)) {
                content.insert(name.clone(), choice.clone());
            } else if field["type"] == "boolean"
                && (name.eq_ignore_ascii_case("persist")
                    || [
                        Some(name.as_str()),
                        field["title"].as_str(),
                        field["description"].as_str(),
                    ]
                    .into_iter()
                    .flatten()
                    .any(names_persistence))
                && (field["const"].is_null() || field["const"] == false)
                && (options.is_empty() || options.contains(&&Value::Bool(false)))
            {
                content.insert(name.clone(), Value::Bool(false));
            }
        }
    }
    if let Some(required) = schema.get("required").filter(|value| !value.is_null())
        && !required
            .as_array()
            .ok_or(INVALID)?
            .iter()
            .all(|name| name.as_str().is_some_and(|name| content.contains_key(name)))
    {
        return Err("This request needs form input the approval card cannot collect.");
    }
    Ok(content)
}

fn nonempty(value: &Value) -> Option<&str> {
    value
        .as_str()
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

fn names_persistence(value: &str) -> bool {
    let value = value.to_ascii_lowercase();
    ["session", "always", "permanent", "forever", "persistent"]
        .iter()
        .any(|scope| value.contains(scope))
}

fn is_once(value: &Value) -> bool {
    let Some(value) = value.as_str() else {
        return false;
    };
    let value = value.trim().to_ascii_lowercase();
    ["once", "allow", "accept", "approve"]
        .into_iter()
        .any(|prefix| {
            value.strip_prefix(prefix).is_some_and(|suffix| {
                suffix.is_empty()
                    || matches!(
                        suffix
                            .split(|c: char| c == '_' || c == '-' || c.is_whitespace())
                            .filter(|word| !word.is_empty())
                            .collect::<Vec<_>>()
                            .as_slice(),
                        ["once" | "onceonly" | "thistime"] | ["once", "only"] | ["this", "time"]
                    )
            })
        })
}
