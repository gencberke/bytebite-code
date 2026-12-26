//! Typed marketplace selectors, not shell text. Only display-safe metadata crosses IPC.
use bytebite_code_contracts::{MarketPlugin, PluginAction, PluginChange, PluginMarket};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};

pub const INVALID: &str = "The harness returned an unsupported plugin listing. Check its version.";
pub const STALE: &str = "The plugin or profile changed. Refresh and review it again.";

pub fn part(value: &str) -> bool {
    value.len() <= 110
        && value
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

pub fn package(value: &str) -> bool {
    value.strip_prefix('@').map_or_else(
        || part(value),
        |name| {
            name.split_once('/')
                .is_some_and(|(org, name)| part(org) && part(name))
        },
    )
}

/// A typed selector is permitted without a prior listing only for these two
/// native workflows. No Git, paths, aliases, options, ranges or unpinned npm code.
pub fn direct(market: PluginMarket, change: &PluginChange) -> bool {
    if change.action != PluginAction::Install || change.revision.is_some() {
        return false;
    }
    let Some((name, suffix)) = change.selector.rsplit_once('@') else {
        return false;
    };
    match market {
        PluginMarket::Antigravity => {
            part(name)
                && matches!(
                    suffix,
                    "antigravity-plugins-official" | "antigravity-plugins-partners"
                )
        }
        PluginMarket::OpenCode => {
            package(name) && suffix.len() <= 96 && semver::Version::parse(suffix).is_ok()
        }
        _ => false,
    }
}

pub fn fingerprint(value: &Value) -> String {
    format!("{:x}", Sha256::digest(value.to_string()))
}

pub fn version(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|v| {
            *v != "unknown"
                && v.len() <= 96
                && v.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".-_+".contains(&b))
        })
        .map(str::to_owned)
}

fn origin(v: &Value, market: &str) -> String {
    let source = &v["source"];
    if source.is_string() || source["source"] == "local" {
        return format!("Local plugin in {market}");
    }
    if let Some(url) = source["url"].as_str().and_then(|u| url::Url::parse(u).ok())
        && url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str() == Some("github.com")
        && let Some((owner, repo)) = url
            .path()
            .trim_matches('/')
            .trim_end_matches(".git")
            .split_once('/')
        && part(owner)
        && part(repo)
    {
        return format!("github.com/{owner}/{repo}");
    }
    market.into()
}

/// Both clients return installed/available arrays. Don't combine distinct
/// project copies or return install paths, commands, headers, raw error text.
pub fn directory(bytes: &[u8], market: PluginMarket) -> Result<Vec<MarketPlugin>, String> {
    use PluginAction::*;
    let reply: Value = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
    let mut entries = BTreeMap::new();
    let mut conflicts = HashSet::new();
    for (key, installed) in [("installed", true), ("available", false)] {
        for raw in reply[key].as_array().ok_or(INVALID)? {
            if installed && market == PluginMarket::Claude && raw["scope"] != "user" {
                continue;
            }
            let Some(id) = raw["pluginId"].as_str().or_else(|| raw["id"].as_str()) else {
                continue;
            };
            let Some((name, source)) = id.split_once('@') else {
                continue;
            };
            if !part(name)
                || !part(source)
                || source == "builtin"
                || raw["name"].as_str().is_some_and(|n| n != name)
                || raw["marketplaceName"].as_str().is_some_and(|s| s != source)
                || raw["source"]["source"] == "command"
                || raw["installPolicy"]
                    .as_str()
                    .is_some_and(|p| p != "AVAILABLE")
                || raw["installed"].as_bool().is_some_and(|b| b != installed)
            {
                continue;
            }
            let entry = MarketPlugin {
                selector: id.into(),
                version: version(&raw["version"]),
                origin: origin(raw, source),
                revision: fingerprint(raw),
                installed,
                actions: if !installed {
                    vec![Install]
                } else if market == PluginMarket::Codex && raw["enabled"] == false {
                    vec![]
                } else {
                    vec![Update]
                },
            };
            if entries.insert(id, entry).is_some() {
                conflicts.insert(id);
            }
            if entries.len() > 20000 {
                return Err(INVALID.into());
            }
        }
    }
    Ok(entries
        .into_iter()
        .filter(|(id, _)| !conflicts.contains(id))
        .map(|(_, e)| e)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn directory_drops_ambiguous_selectors_and_keeps_local_metadata_private() {
        let raw = br#"{"installed":[{"id":"cc@builtin","scope":"user"},{"id":"my@shop","scope":"project"}],"available":[
            {"pluginId":"help@shop","description":"secret from a local manifest","source":{"source":"url","url":"https://github.com/acme/help.git?secret=1"},"version":"1.0.0"},
            {"pluginId":"bad@shop","source":{"source":"command"}},{"pluginId":"--help@shop"},
            {"pluginId":"a@b"},{"pluginId":"a@b"}]}"#;
        let result = directory(raw, PluginMarket::Claude).unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].origin, "github.com/acme/help");
        assert!(!serde_json::to_string(&result).unwrap().contains("secret"));
    }
    #[test]
    fn direct_targets_require_an_exact_identity() {
        let change = |s: &str| PluginChange {
            selector: s.into(),
            action: PluginAction::Install,
            revision: None,
        };
        assert!(direct(
            PluginMarket::OpenCode,
            &change("@acme/plugin@1.0.2")
        ));
        for bad in [
            "--flag@1.0.1",
            "../bad@1.0.2",
            "https://bad@1.0.0",
            "foo@latest",
            "a/b@1.0.0",
        ] {
            assert!(!direct(PluginMarket::OpenCode, &change(bad)));
        }
        assert!(direct(
            PluginMarket::Antigravity,
            &change("firebase@antigravity-plugins-official")
        ));
        assert!(!direct(
            PluginMarket::Antigravity,
            &change("firebase@local")
        ));
    }
}
