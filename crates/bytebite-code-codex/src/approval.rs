use bytebite_code_contracts::{ApprovalOption, ApprovalOptionKind};
use bytebite_code_provider::protocol::ProviderEvent;
use serde_json::{Value, json};

pub(crate) struct Approval {
    pub id: Value,
    pub choices: Vec<(String, Value)>,
}

/// Native children inherit the Ask sandbox. They cannot escalate it.
pub(crate) async fn decline_child(
    runtime: &mut crate::TurnConnection,
    method: &str,
    id: &Value,
    params: &Value,
) -> Result<(), String> {
    let response = normalize(method, id.clone(), params)
        .ok()
        .and_then(|(approval, _)| {
            approval
                .choices
                .into_iter()
                .find(|(_, value)| kind(value) == Some(ApprovalOptionKind::Deny))
        });
    let message = match response {
        Some((_, result)) => json!({"id":id,"result":result}),
        None => {
            json!({"id":id,"error":{"code":-32601,"message":"This task cannot request additional permissions"}})
        }
    };
    runtime.write(&message).await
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
            kind: kind(&response),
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
                "Run once".into(),
                "Run this command once with the requested access.".into(),
                json!({"decision":"accept"}),
            );
            add(
                "Allow for this turn".into(),
                "Allow it again until this turn ends.".into(),
                json!({"decision":"acceptForSession"}),
            );
            if let Some((amendment, prefix)) =
                p.get("proposedExecpolicyAmendment").and_then(|rule| {
                    let prefix = rule
                        .as_array()?
                        .iter()
                        .map(Value::as_str)
                        .collect::<Option<Vec<_>>>()?;
                    (!prefix.is_empty()).then_some((rule, prefix))
                })
            {
                let prefix = prefix
                    .iter()
                    .map(|argument| format!("{argument:?}"))
                    .collect::<Vec<_>>()
                    .join(" ");
                add(
                    "Allow matching commands".into(),
                    format!("Allow future commands that start with {prefix}."),
                    json!({"decision":{"acceptWithExecpolicyAmendment":{"execpolicy_amendment":amendment}}}),
                );
            }
            if let Some(amendments) = p
                .get("proposedNetworkPolicyAmendments")
                .and_then(Value::as_array)
            {
                for amendment in amendments {
                    let (Some(action @ ("allow" | "deny")), Some(host)) =
                        (amendment["action"].as_str(), amendment["host"].as_str())
                    else {
                        continue;
                    };
                    add(
                        format!("Apply network rule ({action})"),
                        format!("Save a rule to {action} network access to {host}."),
                        json!({"decision":{"applyNetworkPolicyAmendment":{"network_policy_amendment":amendment}}}),
                    );
                }
            }
            add(
                "Decline".into(),
                "Do not run it. The agent may continue.".into(),
                json!({"decision":"decline"}),
            );
            add(
                "Cancel turn".into(),
                "Decline and ask Codex to stop this turn.".into(),
                json!({"decision":"cancel"}),
            );
            (
                "Run this command?",
                p.get("command")
                    .and_then(Value::as_str)
                    .unwrap_or("Command not supplied")
                    .to_string(),
                command_access(p),
            )
        }
        "item/fileChange/requestApproval" => {
            add(
                "Allow once".into(),
                "Apply these proposed file changes once.".into(),
                json!({"decision":"accept"}),
            );
            add(
                "Allow for this turn".into(),
                p.get("grantRoot")
                    .and_then(Value::as_str)
                    .map(|root| format!("Allow writing under {root} until this turn ends."))
                    .unwrap_or_else(|| "Allow changes to these files until this turn ends.".into()),
                json!({"decision":"acceptForSession"}),
            );
            add(
                "Decline".into(),
                "Do not apply these file changes. Codex may continue.".into(),
                json!({"decision":"decline"}),
            );
            add(
                "Cancel turn".into(),
                "Decline and ask Codex to stop this turn.".into(),
                json!({"decision":"cancel"}),
            );
            (
                "Allow edit?",
                "Proposed file changes".into(),
                p.get("grantRoot")
                    .and_then(Value::as_str)
                    .map(|root| format!("Write access: {root}"))
                    .unwrap_or_else(|| "Only the proposed files".into()),
            )
        }
        "item/permissions/requestApproval" => {
            let permissions = p
                .get("permissions")
                .ok_or("Codex permission approval lacks requested permissions")?;
            // Codex can keep a session grant on the thread. This choice ends with
            // the Turn, so it asks for the Turn's own scope.
            add(
                "Allow for this turn".into(),
                "Grant exactly this access until this turn ends.".into(),
                json!({"permissions":permissions,"scope":"turn"}),
            );
            add(
                "Decline".into(),
                "Do not grant this access. Codex may continue.".into(),
                json!({"permissions":{},"scope":"turn"}),
            );
            let access = access_targets(&permissions["network"], &permissions["fileSystem"]);
            (
                "Allow more access?",
                // Details keep the whole request; a shape this list cannot read shows here too.
                if access.is_empty() {
                    format!("Requested permissions: {permissions}")
                } else {
                    access.join(" · ")
                },
                String::new(),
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
                    "Ask the MCP server to remember this approval for the session.".into(),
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
        details: if is_command {
            String::new()
        } else {
            serde_json::to_string_pretty(details.as_ref().unwrap_or(p)).unwrap()
        },
        options,
    };
    Ok((Approval { id, choices }, event))
}

/// What a decision does where it decides exactly the one action asked
/// about: `accept` runs or applies it once, and a decline, or granting no
/// permissions, refuses it. A grant for the Turn, a saved rule, a cancel
/// and an MCP server's consent name no kind (GEN-69).
fn kind(response: &Value) -> Option<ApprovalOptionKind> {
    if *response == json!({"decision":"accept"}) {
        Some(ApprovalOptionKind::AllowOnce)
    } else if [
        json!({"decision":"decline"}),
        json!({"action":"decline"}),
        json!({"permissions":{},"scope":"turn"}),
    ]
    .contains(response)
    {
        Some(ApprovalOptionKind::Deny)
    } else {
        None
    }
}

fn command_access(params: &Value) -> String {
    let mut targets = Vec::new();
    if let Some(cwd) = params["cwd"].as_str() {
        targets.push(format!("Working directory: {cwd}"));
    }
    let network = &params["networkApprovalContext"];
    if let Some(host) = network["host"].as_str() {
        let target = match network["protocol"].as_str() {
            Some(protocol) => format!("{host} ({protocol})"),
            None => host.into(),
        };
        targets.push(format!("Network access: {target}"));
    }
    let additional = &params["additionalPermissions"];
    // The named host says more than the general network permission.
    let general = if network["host"].is_string() {
        &Value::Null
    } else {
        &additional["network"]
    };
    targets.extend(access_targets(general, &additional["fileSystem"]));
    targets.join(" · ")
}

/// The access a Codex permission profile asks for, one readable target each.
fn access_targets(network: &Value, files: &Value) -> Vec<String> {
    let mut targets = Vec::new();
    if network["enabled"].as_bool() == Some(true) {
        targets.push("Network access".into());
    }
    let label = |access: &str| match access {
        "read" => "Read access".to_owned(),
        "write" => "Write access".to_owned(),
        other => format!("{other} access"),
    };
    for access in ["read", "write"] {
        if let Some(paths) = files[access].as_array() {
            targets.extend(
                paths
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|path| format!("{}: {path}", label(access))),
            );
        }
    }
    if let Some(entries) = files["entries"].as_array() {
        for entry in entries {
            let path = &entry["path"];
            let target = match path["type"].as_str() {
                Some("path") => path["path"].as_str().map(str::to_owned),
                Some("glob_pattern") => path["pattern"].as_str().map(str::to_owned),
                Some("special") => special_access_path(&path["value"]),
                _ => None,
            };
            // Show a form this list cannot name as it came, never less than was asked.
            let target = target.unwrap_or_else(|| path.to_string());
            let access = entry["access"].as_str().unwrap_or("Unspecified");
            targets.push(format!("{}: {target}", label(access)));
        }
    }
    targets
}

fn special_access_path(path: &Value) -> Option<String> {
    let root = match path["kind"].as_str()? {
        "root" => "/",
        "minimal" => "Minimal system paths",
        "project_roots" => "Project roots",
        "tmpdir" => "System temporary folder",
        "slash_tmp" => "/tmp",
        _ => path["path"].as_str()?,
    };
    Some(match path["subpath"].as_str() {
        Some(subpath) => format!("{root}/{subpath}"),
        None => root.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(method: &str, params: Value) -> Vec<(String, Option<ApprovalOptionKind>)> {
        let (_, event) = normalize(method, json!(1), &params).unwrap();
        let ProviderEvent::Approval { options, .. } = event else {
            panic!("an approval");
        };
        options
            .into_iter()
            .map(|option| (option.label, option.kind))
            .collect()
    }

    fn approval(method: &str, params: Value) -> (Vec<Value>, ProviderEvent) {
        let (approval, event) = normalize(method, json!(1), &params).unwrap();
        let responses = approval.choices.into_iter().map(|(_, r)| r).collect();
        (responses, event)
    }

    /// The card says a permission grant ends with the Turn, so Codex is never
    /// asked to keep it for the thread.
    #[test]
    fn a_permission_grant_is_scoped_to_the_turn_and_names_its_access() {
        let permissions = json!({
            "network": {"enabled": true},
            "fileSystem": {"write": ["/w/a.txt"], "entries": [
                {"access": "read", "path": {"type": "path", "path": "/etc/hosts"}},
                {"access": "write", "path": {"type": "future", "root": "/x"}}
            ]}
        });
        let (responses, event) = approval(
            "item/permissions/requestApproval",
            json!({"permissions": permissions, "cwd": "/w"}),
        );
        assert!(responses.iter().all(|response| response["scope"] == "turn"));
        assert_eq!(responses[0]["permissions"], permissions);
        let ProviderEvent::Approval { title, subject, .. } = event else {
            panic!("an approval");
        };
        assert_eq!(title, "Allow more access?");
        assert_eq!(
            subject,
            "Network access · Write access: /w/a.txt · Read access: /etc/hosts · \
             Write access: {\"root\":\"/x\",\"type\":\"future\"}"
        );
    }

    /// Only the single-use answers name a kind a parent's agent may choose:
    /// a grant for the Turn, a saved rule, a cancel of the Turn and an MCP
    /// server's consent stay the user's.
    #[test]
    fn only_running_once_and_declining_name_a_kind() {
        use ApprovalOptionKind::{AllowOnce, Deny};
        let command = kinds(
            "item/commandExecution/requestApproval",
            json!({"command": "cargo test", "cwd": "/w",
                   "proposedExecpolicyAmendment": ["cargo", "test"],
                   "proposedNetworkPolicyAmendments": [{"action": "allow", "host": "crates.io"}]}),
        );
        assert_eq!(
            command,
            [
                ("Run once".into(), Some(AllowOnce)),
                ("Allow for this turn".into(), None),
                ("Allow matching commands".into(), None),
                ("Apply network rule (allow)".into(), None),
                ("Decline".into(), Some(Deny)),
                ("Cancel turn".into(), None),
            ]
        );
        let permissions = kinds(
            "item/permissions/requestApproval",
            json!({"permissions": {"network": {"enabled": true}}, "cwd": "/w"}),
        );
        assert_eq!(
            permissions,
            [
                ("Allow for this turn".into(), None),
                ("Decline".into(), Some(Deny)),
            ]
        );
        let files = kinds(
            "item/fileChange/requestApproval",
            json!({"grantRoot": "/w", "reason": "edit"}),
        );
        assert_eq!(
            files,
            [
                ("Allow once".into(), Some(AllowOnce)),
                ("Allow for this turn".into(), None),
                ("Decline".into(), Some(Deny)),
                ("Cancel turn".into(), None),
            ]
        );
        let consent = kinds(
            crate::mcp_approval::METHOD,
            json!({"mode": "form", "serverName": "docs", "message": "Allow docs?",
                   "requestedSchema": {"type": "object", "properties": {}},
                   "_meta": {"persist": "session"}}),
        );
        assert_eq!(
            consent,
            [
                ("Allow once".into(), None),
                ("Allow for this session".into(), None),
                ("Decline".into(), Some(Deny)),
                ("Cancel".into(), None),
            ]
        );
    }
}
