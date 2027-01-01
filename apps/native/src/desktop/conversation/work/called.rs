//! The words that name one MCP call: "linear · list issues · open bugs".
use serde_json::Value;

/// Inputs that tell one call of a tool from the next, most telling first.
const TELLING: [&str; 9] = [
    "query", "q", "pattern", "title", "name", "url", "path", "command", "id",
];
const MOST: usize = 96;
const SECRET_MARKS: [&str; 10] = [
    "bearer ",
    "ghp_",
    "gho_",
    "github_pat_",
    "glpat-",
    "sk-",
    "xox",
    "akia",
    "eyj",
    "=",
];

pub(super) fn target(name: &str, input: Option<&str>) -> String {
    let label = match name.split_once('.') {
        Some((server, tool)) if plain(server) && plain(tool) => {
            let server = server.strip_prefix("claude_ai_").unwrap_or(server);
            format!("{} · {}", spaced(server), spaced(tool))
        }
        _ => name.to_owned(),
    };
    let Some(Value::Object(values)) = input.and_then(|text| serde_json::from_str(text).ok()) else {
        return label;
    };
    let telling = TELLING.iter().find_map(|key| {
        let line = values.get(*key)?.as_str()?.trim().lines().next()?.trim();
        let line = without_credentials(line);
        (!line.is_empty() && !may_be_secret(&line)).then_some(line)
    });
    match telling {
        Some(line) if line.chars().count() > MOST => {
            let start: String = line.chars().take(MOST - 1).collect();
            format!("{label} · {start}…")
        }
        Some(line) => format!("{label} · {line}"),
        None => label,
    }
}

fn plain(part: &str) -> bool {
    !part.is_empty()
        && part
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

/// "listOpen_issues" as "list Open issues".
fn spaced(name: &str) -> String {
    let mut words = String::with_capacity(name.len() + 4);
    let mut last = ' ';
    for c in name.chars() {
        if matches!(c, '_' | '-') {
            if !words.ends_with(' ') {
                words.push(' ');
            }
        } else {
            if c.is_ascii_uppercase() && (last.is_ascii_lowercase() || last.is_ascii_digit()) {
                words.push(' ');
            }
            words.push(c);
        }
        last = c;
    }
    words.trim().to_owned()
}

/// Drops the user part and the query of every address in the line.
fn without_credentials(line: &str) -> String {
    let mut clean = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(at) = rest.find("://") {
        let (scheme, address) = rest.split_at(at + 3);
        clean.push_str(scheme);
        let end = address.find(char::is_whitespace).unwrap_or(address.len());
        let (address, after) = address.split_at(end);
        let host = address.find('/').unwrap_or(address.len());
        let address = match address[..host].find('@') {
            Some(user) => &address[user + 1..],
            None => address,
        };
        clean.push_str(address.split(['?', '#']).next().unwrap_or_default());
        rest = after;
    }
    clean + rest
}

fn may_be_secret(text: &str) -> bool {
    let lower = text.to_lowercase();
    SECRET_MARKS.iter().any(|mark| lower.contains(mark))
        || text.split(|c: char| !c.is_ascii_alphanumeric()).any(|run| {
            run.len() >= 20
                && run.bytes().any(|b| b.is_ascii_digit())
                && run.bytes().any(|b| b.is_ascii_alphabetic())
        })
}

#[cfg(test)]
mod tests {
    use super::target;

    #[test]
    fn an_mcp_call_names_its_server_its_tool_and_what_it_was_asked() {
        let named = |name, input| target(name, Some(input));
        assert_eq!(
            target("linear--bb-7142931102b24c9f.RetrieveEntities", None),
            "linear bb 7142931102b24c9f · Retrieve Entities"
        );
        assert_eq!(
            named(
                "claude_ai_Linear.list_issues",
                r#"{"limit":5,"query":" open bugs\nmore"}"#
            ),
            "Linear · list issues · open bugs"
        );
        assert_eq!(
            named(
                "web.fetch",
                r#"{"url":"https://me:pw@example.com/docs?key=abc#top"}"#
            ),
            "web · fetch · https://example.com/docs"
        );
        for secret in [
            r#"{"query":"token=abc"}"#,
            r#"{"query":"ghp_abc"}"#,
            r#"{"query":"abcdefghij0123456789"}"#,
            "not json",
        ] {
            assert_eq!(named("docs.look-up", secret), "docs · look up");
        }
        // A secret in one input leaves the next one to tell.
        assert_eq!(
            named("docs.find", r#"{"query":"sk-1","title":"Notes"}"#),
            "docs · find · Notes"
        );
        let long = format!(r#"{{"q":"{}"}}"#, "a ".repeat(90));
        assert_eq!(
            named("docs.find", &long).chars().count(),
            "docs · find · ".chars().count() + 96
        );
        assert_eq!(target("Skill", None), "Skill");
    }
}
