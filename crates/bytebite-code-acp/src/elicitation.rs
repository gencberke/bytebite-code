use serde_json::{Map, Value, json};
use std::cmp::Ordering;

/// The params of an `elicitation/create` request in form mode: the agent asks
/// the user to fill a flat form before it goes on.
#[derive(Clone, Debug, PartialEq)]
pub struct FormElicitation {
    /// The session it belongs to; an elicitation outside a session names none.
    pub session: Option<String>,
    /// The tool call that asks, where the agent names one.
    pub tool_call_id: Option<String>,
    pub message: String,
    /// The fields ordered by key, numbers by value, so `q2` comes before
    /// `q10`. The order the agent wrote them in is not kept.
    pub fields: Vec<FormField>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FormField {
    /// The property name; the answer is given under it.
    pub key: String,
    pub title: String,
    pub description: String,
    pub required: bool,
    pub kind: FormFieldKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FormFieldKind {
    /// One of the choices; the answer is the chosen value.
    Choice(Vec<FormChoice>),
    /// Any of the choices; the answer is the list of chosen values.
    Choices(Vec<FormChoice>),
    /// Free text.
    Text,
    /// A number, a boolean or a shape this client does not read.
    Unsupported,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FormChoice {
    /// The value the answer carries.
    pub value: String,
    pub title: String,
    pub description: Option<String>,
}

/// Read a form elicitation. Any other mode, such as `url`, is an error: the
/// caller declines it.
pub fn form_elicitation(params: &Value) -> Result<FormElicitation, &'static str> {
    if params["mode"] != "form" {
        return Err("elicitation is not a form");
    }
    let schema = &params["requestedSchema"];
    let properties = schema["properties"]
        .as_object()
        .filter(|properties| !properties.is_empty())
        .ok_or("form elicitation asks for nothing")?;
    let required: Vec<&str> = schema["required"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let mut fields: Vec<FormField> = properties
        .iter()
        .map(|(key, property)| FormField {
            key: key.clone(),
            title: property["title"].as_str().unwrap_or("").trim().into(),
            description: property["description"].as_str().unwrap_or("").trim().into(),
            required: required.contains(&key.as_str()),
            kind: field_kind(property),
        })
        .collect();
    fields.sort_by(|left, right| natural_order(&left.key, &right.key));
    let named = |name: &str| {
        params[name]
            .as_str()
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    };
    Ok(FormElicitation {
        session: named("sessionId"),
        tool_call_id: named("toolCallId"),
        message: params["message"].as_str().unwrap_or("").trim().into(),
        fields,
    })
}

fn field_kind(property: &Value) -> FormFieldKind {
    match property["type"].as_str() {
        Some("string") => match choices(property, &["oneOf"]) {
            Some(choices) => FormFieldKind::Choice(choices),
            None => FormFieldKind::Text,
        },
        Some("array") => match choices(&property["items"], &["anyOf", "oneOf"]) {
            Some(choices) => FormFieldKind::Choices(choices),
            None => FormFieldKind::Unsupported,
        },
        _ => FormFieldKind::Unsupported,
    }
}

/// The choices of a property: titled constants under one of `lists`, or a
/// plain `enum` whose values are their own titles.
fn choices(property: &Value, lists: &[&str]) -> Option<Vec<FormChoice>> {
    let titled = lists.iter().find_map(|list| property[*list].as_array());
    let choices: Vec<FormChoice> = match (titled, property["enum"].as_array()) {
        (Some(options), _) => options
            .iter()
            .filter_map(|option| {
                let value = option["const"].as_str()?;
                Some(FormChoice {
                    value: value.into(),
                    title: option["title"].as_str().unwrap_or(value).into(),
                    description: option["description"]
                        .as_str()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned),
                })
            })
            .collect(),
        (None, Some(values)) => values
            .iter()
            .filter_map(Value::as_str)
            .map(|value| FormChoice {
                value: value.into(),
                title: value.into(),
                description: None,
            })
            .collect(),
        (None, None) => return None,
    };
    (!choices.is_empty()).then_some(choices)
}

/// Compare keys with each run of digits read as a number.
fn natural_order(left: &str, right: &str) -> Ordering {
    let (mut left, mut right) = (left.as_bytes(), right.as_bytes());
    loop {
        match (left.first(), right.first()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(a), Some(b)) if a.is_ascii_digit() && b.is_ascii_digit() => {
                let digits =
                    |text: &[u8]| text.iter().take_while(|byte| byte.is_ascii_digit()).count();
                let (a, b) = (digits(left), digits(right));
                let number = |text: &[u8]| {
                    let significant = text.iter().take_while(|byte| **byte == b'0').count();
                    text[significant.min(text.len().saturating_sub(1))..].to_vec()
                };
                let (first, second) = (number(&left[..a]), number(&right[..b]));
                match first.len().cmp(&second.len()).then(first.cmp(&second)) {
                    Ordering::Equal => (left, right) = (&left[a..], &right[b..]),
                    other => return other,
                }
            }
            (Some(a), Some(b)) => match a.cmp(b) {
                Ordering::Equal => (left, right) = (&left[1..], &right[1..]),
                other => return other,
            },
        }
    }
}

/// The response that submits the form. `content` holds the answered fields
/// under their keys; a field left out was not answered.
pub fn elicitation_accepted(content: Map<String, Value>) -> Value {
    json!({"action": "accept", "content": content})
}

/// The response that turns the form down; the agent goes on without it.
pub fn elicitation_declined() -> Value {
    json!({"action": "decline"})
}

/// The response to a form whose prompt was cancelled.
pub fn elicitation_cancelled() -> Value {
    json!({"action": "cancel"})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_form_reads_its_fields_in_key_order() {
        // The shape Antigravity 1.5.20 sends for two questions.
        let form = form_elicitation(&json!({
            "sessionId": "s1", "toolCallId": "call_1", "mode": "form",
            "message": "The agent has 2 questions.",
            "requestedSchema": {"type": "object", "properties": {
                "q10": {"type": "boolean", "title": "Sure?"},
                "q2_other": {"type": "string", "title": "Other"},
                "q2": {"type": "array", "title": "Which sizes?", "items": {"anyOf": [
                    {"const": "1", "title": "Small"}, {"const": "2", "title": "Large"}]}},
                "q1": {"type": "string", "title": "Which color?", "oneOf": [
                    {"const": "1", "title": "Amber"}, {"const": "2", "title": "Blue"}]},
                "q1_other": {"type": "string", "title": "Other",
                             "description": "Optional free-form answer to: Which color?"},
                "q3": {"type": "string", "enum": ["a", "b"]}
            }, "required": ["q1"]}
        }))
        .unwrap();
        assert_eq!(form.session.as_deref(), Some("s1"));
        assert_eq!(form.tool_call_id.as_deref(), Some("call_1"));
        assert_eq!(form.message, "The agent has 2 questions.");
        assert_eq!(
            form.fields
                .iter()
                .map(|field| field.key.as_str())
                .collect::<Vec<_>>(),
            ["q1", "q1_other", "q2", "q2_other", "q3", "q10"]
        );
        let choice = |value: &str, title: &str| FormChoice {
            value: value.into(),
            title: title.into(),
            description: None,
        };
        assert_eq!(
            form.fields[0],
            FormField {
                key: "q1".into(),
                title: "Which color?".into(),
                description: String::new(),
                required: true,
                kind: FormFieldKind::Choice(vec![choice("1", "Amber"), choice("2", "Blue")]),
            }
        );
        assert_eq!(form.fields[1].kind, FormFieldKind::Text);
        assert!(!form.fields[1].required);
        assert_eq!(
            form.fields[2].kind,
            FormFieldKind::Choices(vec![choice("1", "Small"), choice("2", "Large")])
        );
        assert_eq!(
            form.fields[4].kind,
            FormFieldKind::Choice(vec![choice("a", "a"), choice("b", "b")])
        );
        assert_eq!(form.fields[5].kind, FormFieldKind::Unsupported);
    }

    #[test]
    fn only_a_form_with_fields_is_read() {
        for params in [
            json!({"mode": "url", "url": "https://example.invalid", "message": "Sign in"}),
            json!({"mode": "form", "message": "Nothing", "requestedSchema": {"type": "object"}}),
            json!({"mode": "form", "requestedSchema": {"properties": {}}}),
        ] {
            assert!(form_elicitation(&params).is_err(), "{params}");
        }
    }

    #[test]
    fn keys_order_by_the_numbers_inside_them() {
        let mut keys = ["q10", "q2", "q1_other", "q1", "a", "q02", "q"];
        keys.sort_by(|left, right| natural_order(left, right));
        assert_eq!(keys, ["a", "q", "q1", "q1_other", "q2", "q02", "q10"]);
    }
}
