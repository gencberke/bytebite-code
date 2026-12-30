//! The beta export is a JSON map of strings. Reject duplicate keys instead
//! of letting a later value hide a pending delivery or replace its target.
use super::{LOCAL, error};
use serde::Deserializer;
use serde::de::{Error, MapAccess, Visitor};
use std::{collections::BTreeMap, fmt};

pub(super) const MAX_ROWS: usize = 8192;
const MAX_KEY: usize = 8192;
pub(super) const MAX_BYTES: usize = 16 * 1024 * 1024;

pub(super) type Items = BTreeMap<String, String>;
pub(super) fn decode<'de, D: Deserializer<'de>>(decoder: D) -> Result<Items, D::Error> {
    struct Storage;
    impl<'de> Visitor<'de> for Storage {
        type Value = BTreeMap<String, String>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a beta storage object")
        }
        fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
            let mut result = BTreeMap::new();
            while let Some(key) = map.next_key::<String>()? {
                if key.len() > MAX_KEY || result.len() >= MAX_ROWS || result.contains_key(&key) {
                    return Err(M::Error::custom(
                        "Duplicate or oversized beta storage entry.",
                    ));
                }
                result.insert(key, map.next_value()?);
            }
            Ok(result)
        }
    }
    decoder.deserialize_map(Storage)
}

pub(super) fn storage(json: &str) -> Result<Items, String> {
    if json.len() > MAX_BYTES {
        return Err("Beta storage export exceeds 16 MiB.".into());
    }
    let mut decoder = serde_json::Deserializer::from_str(json);
    let result = decode(&mut decoder).map_err(error)?;
    decoder.end().map_err(error)?;
    Ok(result)
}

pub(super) fn scoped<'a>(
    raw: &'a str,
    grants: &[&str],
) -> Result<Option<(String, &'a str)>, String> {
    if let Some(key) = raw.strip_prefix("sphyrna.") {
        return Ok(Some((LOCAL.into(), key)));
    }
    let Some(remote) = raw.strip_prefix("bytebite.remote.") else {
        return Ok(None);
    };
    if let Some(scope) = remote.strip_prefix("sidebar.") {
        check_grant(scope, grants)?;
        return Ok(Some((scope.to_owned(), "sidebar")));
    }
    // The outer JSON string can itself contain quotes, colons and escaped JSON.
    let mut stream = serde_json::Deserializer::from_str(remote).into_iter::<String>();
    let invalid = "Invalid remote beta storage key.";
    let scope = stream.next().ok_or(invalid)?.map_err(|_| invalid)?;
    let key = remote[stream.byte_offset()..]
        .strip_prefix(':')
        .ok_or(invalid)?;
    if serde_json::to_string(&scope).map_err(error)? != remote[..stream.byte_offset()] {
        return Err(invalid.into());
    }
    check_grant(&scope, grants)?;
    Ok(Some((scope, key)))
}

pub(super) fn check_grant(scope: &str, grants: &[&str]) -> Result<(), String> {
    let invalid = "Invalid remote beta storage key.";
    let grant: [String; 4] = serde_json::from_str(scope).map_err(|_| invalid)?;
    if scope.len() > 2048
        || grant.iter().any(|s| s.is_empty() || s.contains('\0'))
        || serde_json::to_string(&grant).map_err(error)? != scope
    {
        return Err(invalid.into());
    }
    if !grants.contains(&scope) {
        return Err("Cannot import remote drafts without a verified matching grant.".into());
    }
    Ok(())
}

// Bound the number of JSON items before materializing nested commands and
// snapshots. A byte cap alone still permits millions of tiny array entries.
pub(super) fn records<T: serde::de::DeserializeOwned>(json: &str) -> Result<Vec<T>, String> {
    limit_items(json)?;
    serde_json::from_str(json).map_err(error)
}

pub(super) fn limit_items(json: &str) -> Result<(), String> {
    let mut quoted = false;
    let mut escaped = false;
    let mut items = 0;
    for b in json.bytes() {
        if escaped {
            escaped = false;
            continue;
        }
        match b {
            b'\\' if quoted => escaped = true,
            b'"' => quoted = !quoted,
            b',' | b'[' | b'{' if !quoted => {
                items += 1;
                if items > 32_768 {
                    return Err("Too many items in a beta composer record.".into());
                }
            }
            _ => {}
        }
    }
    Ok(())
}
