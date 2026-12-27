//! Parse settings with byte spans so edits can preserve the original document.
use serde::de::IgnoredAny;
use serde_json::Value;
use std::collections::HashSet;
use std::ops::Range;

const MAX_DEPTH: usize = 64;
const MALFORMED: &str = "Invalid JSON settings";
const TOO_DEEP: &str = "JSON settings are nested too deeply";

/// Read strict JSON or JSONC with comments and trailing commas.
pub fn read(text: &str, comments: bool) -> Option<Value> {
    let mut parser = Parser::new(text, comments, comments);
    if parser.document().ok()?.is_none() {
        return Some(Value::Object(Default::default()));
    }
    let mut omitted = parser.omitted.unwrap_or_default();
    if omitted.is_empty() {
        return serde_json::from_str(text).ok();
    }
    // An enclosing trailing comma can be recognized after a following comment.
    omitted.sort_unstable_by_key(|range| range.start);
    let mut normalized = String::with_capacity(text.len());
    let mut start = 0;
    for range in omitted {
        normalized.push_str(&text[start..range.start]);
        normalized.push(' ');
        start = range.end;
    }
    normalized.push_str(&text[start..]);
    serde_json::from_str(&normalized).ok()
}

/// Set or remove one object member, retaining surrounding text verbatim.
pub fn set(
    text: &str,
    comments: bool,
    path: &[&str],
    value: Option<Value>,
) -> Result<String, &'static str> {
    if path.is_empty() {
        return Err("JSON settings require an object key path");
    }
    if path.len() > MAX_DEPTH {
        return Err(TOO_DEEP);
    }
    if let Some(value) = &value {
        check_depth(value, path.len())?;
    }

    let root = Parser::new(text, comments, false).document()?;
    let Some(mut current) = root.as_ref() else {
        return Ok(match value {
            Some(value) => format!("{text}{{{}}}", new_member(path, &value)),
            None => text.to_owned(),
        });
    };
    for (depth, key) in path.iter().enumerate() {
        let members = current
            .members
            .as_ref()
            .ok_or("JSON settings path requires an object")?;
        let Some(index) = members.iter().position(|member| member.key == *key) else {
            let Some(value) = value else {
                return Ok(text.to_owned());
            };
            let mut updated = text.to_owned();
            // Append before the closing brace so existing trailing comments
            // stay with their original member.
            updated.insert_str(current.span.end - 1, &new_member(&path[depth..], &value));
            if let Some(last) = members.last().filter(|member| member.comma.is_none()) {
                updated.insert(last.value.span.end, ',');
            }
            return Ok(updated);
        };

        let member = &members[index];
        if depth + 1 == path.len() {
            let mut updated = text.to_owned();
            if let Some(value) = value {
                updated.replace_range(member.value.span.clone(), &value.to_string());
            } else {
                if let Some(comma) = member.comma {
                    updated.remove(comma);
                }
                updated.replace_range(member.key_start..member.value.span.end, "");
                if member.comma.is_none() && index > 0 {
                    updated.remove(members[index - 1].comma.expect("member separator"));
                }
            }
            return Ok(updated);
        }
        current = &member.value;
    }
    unreachable!("nonempty path reaches a member or a missing ancestor")
}

/// Append to the array under a root key, creating it when absent.
pub fn push(text: &str, comments: bool, key: &str, value: &Value) -> Result<String, &'static str> {
    check_depth(value, 2)?;
    let root = Parser::new(text, comments, false).document()?;
    let Some(member) = root.as_ref().and_then(|root| root.member(key)) else {
        return set(
            text,
            comments,
            &[key],
            Some(Value::Array(vec![value.clone()])),
        );
    };
    let items = member.items.as_ref().ok_or(MALFORMED)?;
    let mut updated = text.to_owned();
    updated.insert_str(member.span.end - 1, &value.to_string());
    if let Some((last, None)) = items.last() {
        updated.insert(last.end, ',');
    }
    Ok(updated)
}

/// Remove one item of the array under a root key.
pub fn remove_item(
    text: &str,
    comments: bool,
    key: &str,
    index: usize,
) -> Result<String, &'static str> {
    let root = Parser::new(text, comments, false).document()?;
    let items = root
        .as_ref()
        .and_then(|root| root.member(key)?.items.as_ref())
        .ok_or(MALFORMED)?;
    let (span, comma) = items.get(index).ok_or(MALFORMED)?;
    let mut updated = text.to_owned();
    if let Some(comma) = comma {
        updated.remove(*comma);
    }
    updated.replace_range(span.clone(), "");
    if comma.is_none() && index > 0 {
        updated.remove(items[index - 1].1.expect("item separator"));
    }
    Ok(updated)
}

fn check_depth(value: &Value, depth: usize) -> Result<(), &'static str> {
    if depth > MAX_DEPTH {
        return Err(TOO_DEEP);
    }
    match value {
        Value::Array(items) => {
            for item in items {
                check_depth(item, depth + 1)?;
            }
        }
        Value::Object(members) => {
            for item in members.values() {
                check_depth(item, depth + 1)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn new_member(path: &[&str], value: &Value) -> String {
    let mut member = String::new();
    for (index, key) in path.iter().enumerate() {
        if index != 0 {
            member.push('{');
        }
        member.push_str(&serde_json::to_string(key).expect("serialize a JSON string"));
        member.push(':');
    }
    member.push_str(&value.to_string());
    for _ in 1..path.len() {
        member.push('}');
    }
    member
}

struct Node {
    span: Range<usize>,
    members: Option<Vec<Member>>,
    /// Each array item and the comma after it.
    items: Option<Vec<(Range<usize>, Option<usize>)>>,
}

impl Node {
    fn member(&self, key: &str) -> Option<&Node> {
        let member = self.members.as_ref()?.iter().find(|m| m.key == key)?;
        Some(&member.value)
    }
}

struct Member {
    key: String,
    key_start: usize,
    value: Node,
    comma: Option<usize>,
}

struct Parser<'a> {
    text: &'a str,
    pos: usize,
    comments: bool,
    omitted: Option<Vec<Range<usize>>>,
}

impl<'a> Parser<'a> {
    fn new(text: &'a str, comments: bool, track_omitted: bool) -> Self {
        Self {
            text,
            pos: 0,
            comments,
            omitted: track_omitted.then(Vec::new),
        }
    }

    fn document(&mut self) -> Result<Option<Node>, &'static str> {
        if self.text.bytes().all(is_json_space) {
            return Ok(None);
        }
        let node = self.value(0)?;
        self.trivia()?;
        if self.pos != self.text.len() {
            return Err(MALFORMED);
        }
        Ok(Some(node))
    }

    fn value(&mut self, depth: usize) -> Result<Node, &'static str> {
        if depth > MAX_DEPTH {
            return Err(TOO_DEEP);
        }
        self.trivia()?;
        let start = self.pos;
        let mut items = None;
        let members = match self.peek() {
            Some(b'{') => Some(self.container(depth, b'}')?.0),
            Some(b'[') => {
                items = Some(self.container(depth, b']')?.1);
                None
            }
            Some(b'"') => {
                self.string()?;
                None
            }
            Some(b'-' | b'0'..=b'9') => {
                while matches!(
                    self.peek(),
                    Some(b'0'..=b'9' | b'+' | b'-' | b'.' | b'e' | b'E')
                ) {
                    self.pos += 1;
                }
                // Validate number syntax without rounding or rejecting overflow.
                serde_json::from_str::<IgnoredAny>(&self.text[start..self.pos])
                    .map_err(|_| MALFORMED)?;
                None
            }
            Some(b't') if self.take("true") => None,
            Some(b'f') if self.take("false") => None,
            Some(b'n') if self.take("null") => None,
            _ => return Err(MALFORMED),
        };
        Ok(Node {
            span: start..self.pos,
            members,
            items,
        })
    }

    #[allow(clippy::type_complexity)]
    fn container(
        &mut self,
        depth: usize,
        close: u8,
    ) -> Result<(Vec<Member>, Vec<(Range<usize>, Option<usize>)>), &'static str> {
        self.pos += 1;
        self.trivia()?;
        let mut members = Vec::new();
        let mut items = Vec::new();
        while self.peek() != Some(close) {
            let key_start = self.pos;
            let key = if close == b'}' {
                let key = self.string()?;
                self.trivia()?;
                self.expect(b':')?;
                Some(key)
            } else {
                None
            };
            let value = self.value(depth + 1)?;
            self.trivia()?;
            let comma = if self.peek() == Some(b',') {
                let comma = self.pos;
                self.pos += 1;
                self.trivia()?;
                if self.peek() == Some(close) {
                    if !self.comments {
                        return Err(MALFORMED);
                    }
                    self.omit(comma..comma + 1);
                }
                Some(comma)
            } else {
                if self.peek() != Some(close) {
                    return Err(MALFORMED);
                }
                None
            };
            if let Some(key) = key {
                members.push(Member {
                    key,
                    key_start,
                    value,
                    comma,
                });
            } else {
                items.push((value.span, comma));
            }
        }
        self.expect(close)?;
        let mut keys = HashSet::new();
        if members
            .iter()
            .any(|member| !keys.insert(member.key.as_str()))
        {
            return Err("JSON settings contain duplicate object keys");
        }
        Ok((members, items))
    }

    fn string(&mut self) -> Result<String, &'static str> {
        let start = self.pos;
        self.expect(b'"')?;
        while let Some(byte) = self.peek() {
            self.pos += 1;
            match byte {
                b'"' => {
                    return serde_json::from_str(&self.text[start..self.pos])
                        .map_err(|_| MALFORMED);
                }
                b'\\' if self.peek().is_some() => self.pos += 1,
                _ => {}
            }
        }
        Err(MALFORMED)
    }

    fn trivia(&mut self) -> Result<(), &'static str> {
        loop {
            while self.peek().is_some_and(is_json_space) {
                self.pos += 1;
            }
            let start = self.pos;
            if self.comments && self.take("//") {
                while self
                    .peek()
                    .is_some_and(|byte| !matches!(byte, b'\n' | b'\r'))
                {
                    self.pos += 1;
                }
            } else if self.comments && self.take("/*") {
                let end = self.text[self.pos..].find("*/").ok_or(MALFORMED)?;
                self.pos += end + 2;
            } else {
                return Ok(());
            }
            self.omit(start..self.pos);
        }
    }

    fn omit(&mut self, span: Range<usize>) {
        if let Some(omitted) = &mut self.omitted {
            omitted.push(span);
        }
    }

    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.pos).copied()
    }

    fn expect(&mut self, byte: u8) -> Result<(), &'static str> {
        if self.peek() != Some(byte) {
            return Err(MALFORMED);
        }
        self.pos += 1;
        Ok(())
    }

    fn take(&mut self, token: &str) -> bool {
        if !self.text.as_bytes()[self.pos..].starts_with(token.as_bytes()) {
            return false;
        }
        self.pos += token.len();
        true
    }
}

fn is_json_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r' | b'\n')
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn edits_nested_jsonc_without_touching_unrelated_bytes() {
        let source = r#"// settings
{
  "settings": { "enabled" /* keep this */ : false, },
  "label": "look: } /* \" ,",
  "large": 12345678901234567890.1234567890123456789,
  "list": [1, /* here */],
} // footer
"#;
        let edited = set(source, true, &["settings", "enabled"], Some(json!(true))).unwrap();
        assert_eq!(edited, source.replacen("false", "true", 1));
        assert_eq!(read(&edited, true).unwrap()["settings"]["enabled"], true);
        assert!(read(source, false).is_none());
        assert!(set(source, false, &["settings"], None).is_err());
    }

    #[test]
    fn edits_array_items_and_keeps_comments() {
        let source = "{\"rules\": [\n  1, // first\n  2 // last\n]}";
        let added = push(source, true, "rules", &json!(3)).unwrap();
        assert_eq!(added, "{\"rules\": [\n  1, // first\n  2, // last\n3]}");
        assert_eq!(remove_item(&added, true, "rules", 2).unwrap(), source);
        let first = remove_item(source, true, "rules", 0).unwrap();
        assert_eq!(read(&first, true), Some(json!({"rules": [2]})));
        assert!(first.contains("// first"));
        assert_eq!(
            push("", false, "rules", &json!(1)).unwrap(),
            r#"{"rules":[1]}"#
        );
        assert_eq!(
            push(r#"{"rules":[]}"#, false, "rules", &json!(1)).unwrap(),
            r#"{"rules":[1]}"#
        );
        assert!(push(r#"{"rules":{}}"#, false, "rules", &json!(1)).is_err());
    }

    #[test]
    fn handles_escaped_and_empty_keys() {
        let source = r#"{"\u0061":{"":1},"unchanged":2}"#;
        let edited = set(source, false, &["a", ""], Some(json!(3))).unwrap();
        assert_eq!(edited, r#"{"\u0061":{"":3},"unchanged":2}"#);
    }

    #[test]
    fn creates_missing_ancestors_and_handles_an_empty_file() {
        assert_eq!(read("", false), Some(json!({})));
        let edited = set(" \r\n", false, &["outer", "a\"b"], Some(json!(true))).unwrap();
        assert_eq!(edited, " \r\n{\"outer\":{\"a\\\"b\":true}}");
        assert_eq!(set("", true, &["outer", "inner"], None).unwrap(), "");
        let edited = set(
            "{\"other\":0 // keep\r\n}",
            true,
            &["outer", "inner"],
            Some(json!(true)),
        )
        .unwrap();
        assert_eq!(
            edited,
            "{\"other\":0, // keep\r\n\"outer\":{\"inner\":true}}"
        );
        assert_eq!(read(&edited, true).unwrap()["outer"]["inner"], true);

        let edited = set(
            r#"{"other":0, /* keep */}"#,
            true,
            &["added"],
            Some(json!(false)),
        )
        .unwrap();
        assert_eq!(edited, r#"{"other":0, /* keep */"added":false}"#);
        assert_eq!(read(&edited, true), Some(json!({"other":0,"added":false})));
    }

    #[test]
    fn rejects_duplicate_keys_even_in_untouched_objects() {
        for source in [
            r#"{"a":1,"a":2}"#,
            r#"{"a":1,"\u0061":2}"#,
            r#"{"a":1,"b":[{"c":2,"c":3}]}"#,
        ] {
            assert!(read(source, true).is_none());
            assert!(set(source, true, &["a"], None).is_err());
        }
    }

    #[test]
    fn removes_first_middle_last_and_only_members_with_minimal_splices() {
        for (source, key, expected) in [
            (r#"{"a":1, "b":2}"#, "a", r#"{ "b":2}"#),
            (r#"{"a":1, "b":2, "c":3}"#, "b", r#"{"a":1,  "c":3}"#),
            (r#"{"a":1, "b":2}"#, "b", r#"{"a":1 }"#),
            (r#"{ "a":1 /* keep */, }"#, "a", "{  /* keep */ }"),
            (r#"{ "a":1, "b":2, }"#, "b", r#"{ "a":1,  }"#),
            (
                r#"{"a":1 /* keep */, "b":2}"#,
                "b",
                r#"{"a":1 /* keep */ }"#,
            ),
        ] {
            let edited = set(source, true, &[key], None).unwrap();
            assert_eq!(edited, expected);
            assert!(read(&edited, true).unwrap().get(key).is_none());
        }
        let source = r#"{"a":{"flag":1},"keep":true}"#;
        assert_eq!(
            set(source, false, &["a", "flag"], None).unwrap(),
            r#"{"a":{},"keep":true}"#
        );
        assert_eq!(
            set(source, false, &["missing", "flag"], None).unwrap(),
            source
        );
    }

    #[test]
    fn rejects_invalid_sources_paths_and_depth() {
        for source in [
            r#"{"a":01}"#,
            r#"{"a":1+2}"#,
            r#"{"a":1e}"#,
            r#"{"a": 1/* comment */2}"#,
            r#"{"a":"\q"}"#,
            r#"{"a":1 /* unfinished}"#,
            r#"{"a":1} {"b":2}"#,
        ] {
            assert!(read(source, true).is_none(), "{source}");
            assert!(set(source, true, &["a"], None).is_err(), "{source}");
        }
        assert!(set("{}", true, &[], Some(json!(true))).is_err());
        assert!(set("[]", true, &["a"], Some(json!(true))).is_err());
        assert!(set(r#"{"a":1}"#, true, &["a", "flag"], Some(json!(true))).is_err());
        let deep = format!(
            "{{\"a\":{}0{}}}",
            "[".repeat(MAX_DEPTH),
            "]".repeat(MAX_DEPTH)
        );
        assert!(read(&deep, true).is_none());
        assert!(set(&deep, true, &["a"], None).is_err());
        assert!(set("{}", true, &["a"; MAX_DEPTH + 1], Some(json!(1))).is_err());
    }

    #[test]
    fn edits_beside_numbers_outside_serde_jsons_range() {
        let source = r#"{"large":1e1000,"enabled":false}"#;
        assert_eq!(
            set(source, false, &["enabled"], Some(json!(true))).unwrap(),
            r#"{"large":1e1000,"enabled":true}"#
        );
    }
}
