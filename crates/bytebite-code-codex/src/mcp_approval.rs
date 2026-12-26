use serde_json::{Map, Value, json};

pub(crate) const METHOD: &str = "mcpServer/elicitation/request";

pub(crate) struct Elicitation<'a> {
    pub subject: &'a str,
    pub server: &'a str,
    pub message: &'a str,
    pub once: Value,
    pub session: Option<Value>,
}

pub(crate) fn describe(params: &Value) -> Result<Elicitation<'_>, String> {
    match params["mode"].as_str() {
        Some("form" | "openai/form" | "openaiForm") => (),
        Some("url") => {
            return Err("The request needs a URL to be opened".into());
        }
        _ => return Err("The request uses an unsupported mode".into()),
    }
    let server = nonempty_string(&params["serverName"]).ok_or("The request has no server name")?;
    let message = nonempty_string(&params["message"]).ok_or("The request has no message")?;
    let meta = &params["_meta"];
    let subject = [
        &meta["app_name"],
        &meta["appName"],
        &meta["app"],
        &meta["target"]["app"],
        &meta["target"]["name"],
        &meta["tool_params"]["app_name"],
        &meta["tool_params"]["app"],
    ]
    .into_iter()
    .find_map(nonempty_string)
    .or_else(|| {
        const PREFIX: &str = "Allow ChatGPT to use ";
        message
            .get(..PREFIX.len())
            .filter(|prefix| prefix.eq_ignore_ascii_case(PREFIX))?;
        message[PREFIX.len()..]
            .strip_suffix('?')
            .map(str::trim)
            .filter(|name| !name.is_empty())
    })
    .or_else(|| nonempty_string(&meta["connector_name"]))
    .or_else(|| nonempty_string(&meta["connectorName"]))
    .unwrap_or(server);

    let schema = params["requestedSchema"]
        .as_object()
        .ok_or("The request has no supported form schema")?;
    if schema.get("type").is_some_and(|kind| kind != "object") {
        return Err("The request has no supported form schema".into());
    }
    let empty_fields = Map::new();
    let fields = match schema.get("properties") {
        Some(value) => value
            .as_object()
            .ok_or("The request has invalid form fields")?,
        None => &empty_fields,
    };
    let required = match schema.get("required") {
        Some(value) if !value.is_null() => value
            .as_array()
            .ok_or("The request has invalid required form fields")?
            .as_slice(),
        _ => &[],
    };
    let mut once = Map::new();
    let mut session = Map::new();
    let persist = &meta["persist"];
    let mut offers_session = is_session(persist)
        || persist
            .as_array()
            .is_some_and(|values| values.iter().any(is_session));
    for (name, field) in fields {
        let options = match field["oneOf"].as_array() {
            Some(values) => values
                .iter()
                .map(|option| &option["const"])
                .collect::<Vec<_>>(),
            None => field["enum"].as_array().into_iter().flatten().collect(),
        };

        let session_option = options.iter().copied().find(|value| is_session(value));
        offers_session |= session_option.is_some();

        // Boolean persistence fields can be explicitly turned off. For enum
        // fields, never let an advertised default silently select persistence.
        let no_persistence = Value::Bool(false);
        let default = &field["default"];
        let persistence = is_persistence(name)
            || options
                .iter()
                .any(|value| value.as_str().is_some_and(is_persistence))
            || default.as_str().is_some_and(is_persistence)
            || [&field["title"], &field["description"]]
                .iter()
                .any(|value| value.as_str().is_some_and(is_persistence));
        let once_option = options
            .iter()
            .copied()
            .find(|value| is_once(value, persistence));
        let fallback = if persistence {
            if field["type"] == "boolean"
                && (options.is_empty() || options.contains(&&no_persistence))
                && field.get("const").is_none_or(|value| value == false)
            {
                Some(&no_persistence)
            } else if once_option.is_some() {
                None
            } else {
                return Err("The request has no safe one-time persistence choice".into());
            }
        } else if is_non_persistent_default(default)
            && (options.is_empty() || options.contains(&default))
        {
            Some(default)
        } else {
            None
        };
        if let Some(value) = once_option.or(fallback) {
            once.insert(name.clone(), value.clone());
        }
        if let Some(value) = session_option.or(fallback.filter(|value| !is_once(value, false))) {
            session.insert(name.clone(), value.clone());
        }
    }
    let complete = |content: &Map<String, Value>| {
        required
            .iter()
            .all(|key| key.as_str().is_some_and(|key| content.contains_key(key)))
    };
    if !complete(&once) {
        return Err("The request requires form input that this approval cannot collect".into());
    }
    Ok(Elicitation {
        subject,
        server,
        message,
        once: json!({"action":"accept","content":once}),
        session: (offers_session && complete(&session))
            .then(|| json!({"action":"accept","content":session,"_meta":{"persist":"session"}})),
    })
}

fn nonempty_string(value: &Value) -> Option<&str> {
    value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

fn is_once(value: &Value, explicit: bool) -> bool {
    let Some(value) = value.as_str() else {
        return false;
    };
    let normalized = value.trim().to_ascii_lowercase().replace(['-', '_'], " ");
    let mut words = normalized.split_ascii_whitespace();
    let first = words.next();
    if !matches!(first, Some("once" | "accept" | "approve" | "allow")) {
        return false;
    }
    match (words.next(), words.next(), words.next()) {
        (None, None, None) => !explicit || first == Some("once"),
        (Some("once"), None | Some("only"), None) | (Some("this"), Some("time"), None) => true,
        _ => false,
    }
}

fn is_session(value: &Value) -> bool {
    value.as_str().is_some_and(|value| {
        let value = value.trim().to_ascii_lowercase();
        let compact = value.replace(['-', '_', ' '], "");
        if matches!(
            compact.as_str(),
            "alwaysallowthissession" | "alwaysallowforthissession"
        ) {
            return true;
        }
        value.contains("session")
            && !is_permanent(&value)
            && !["cancel", "decline", "deny", "reject"]
                .iter()
                .any(|verb| value.starts_with(verb))
    })
}

fn is_persistence(value: &str) -> bool {
    let value = value.to_ascii_lowercase();
    let compact = value.replace(['-', '_', ' '], "");
    ["choice", "approval", "permission", "decision", "consent"]
        .iter()
        .any(|word| compact.contains("save") && compact.contains(word))
        || value.contains("session")
        || value.contains("remember")
        || value.contains("persist")
        || is_permanent(&value)
}

fn is_permanent(value: &str) -> bool {
    ["always", "permanent", "forever", "persistent"]
        .iter()
        .any(|scope| value.contains(scope))
}

fn is_non_persistent_default(value: &Value) -> bool {
    match value {
        Value::Bool(_) | Value::Number(_) => true,
        Value::String(value) => !is_persistence(value),
        Value::Array(values) => values
            .iter()
            .all(|value| value.as_str().is_some_and(|value| !is_persistence(value))),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_persistence_field_needs_an_explicit_safe_answer_even_when_optional() {
        let mut params = json!({"mode":"form","serverName":"docs","message":"Allow?",
            "requestedSchema":{"properties":{"saveChoice":{"type":"boolean","default":true}}}});
        assert_eq!(
            describe(&params).unwrap().once["content"]["saveChoice"],
            false
        );
        params["requestedSchema"]["properties"] =
            json!({"approvalScope":{"type":"string","default":"permanent"}});
        assert!(describe(&params).is_err());
        params["requestedSchema"]["properties"] =
            json!({"approvalScope":{"type":"string","enum":["allow","always"],"default":"allow"}});
        assert!(describe(&params).is_err());
        params["requestedSchema"]["properties"] =
            json!({"savePermission":{"type":"boolean","default":true}});
        assert_eq!(
            describe(&params).unwrap().once["content"]["savePermission"],
            false
        );
        for field in [
            json!({"type":"string","enum":["allow","deny"],"default":"allow"}),
            json!({"type":"string","default":"yes"}),
            json!({"type":"boolean","enum":[true],"default":true}),
            json!({"type":"boolean","const":true}),
        ] {
            let params = json!({"mode":"form","serverName":"docs","message":"Allow?",
                "requestedSchema":{"properties":{"persistApproval":field}}});
            assert!(describe(&params).is_err());
        }
    }
}
