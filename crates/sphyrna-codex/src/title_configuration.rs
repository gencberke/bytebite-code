use serde_json::Value;
use std::collections::{HashMap, HashSet};

const CUSTOM_ENDPOINT: &str =
    "Codex uses a custom endpoint. Choose a title model that uses the built-in endpoint.";
const RETAINED_MCP: &str =
    "Codex keeps an MCP server enabled outside the user configuration. Choose another title model.";
const UNVERIFIED: &str = "Codex could not verify its configuration for isolated titles. Recheck Codex or choose another title model.";

pub(super) fn unavailable_reason(response: &Value) -> Option<&'static str> {
    let effective = &response["config"];
    if uses_custom_endpoint(std::iter::once(effective)) {
        return Some(CUSTOM_ENDPOINT);
    }
    // config/read returns enabled and disabled layers in descending precedence.
    let Some(layers) = response["layers"].as_array() else {
        return Some(UNVERIFIED);
    };
    let mut retained = Vec::new();
    let mut seen_servers = HashSet::new();
    let mut retained_servers = HashMap::<&str, Option<bool>>::new();
    for layer in layers {
        if layer["disabledReason"].is_string() {
            continue;
        }
        let Some(source) = layer["name"]["type"].as_str() else {
            return Some(UNVERIFIED);
        };
        let config = &layer["config"];
        if !config.is_object() {
            return Some(UNVERIFIED);
        }
        let retained_layer = source != "user";
        if retained_layer {
            retained.push(config);
        }
        if config["mcp_servers"].is_null() {
            continue;
        }
        let Some(servers) = config["mcp_servers"].as_object() else {
            return Some(UNVERIFIED);
        };
        for (name, server) in servers {
            if !server.is_object() {
                return Some(UNVERIFIED);
            }
            seen_servers.insert(name.as_str());
            if retained_layer {
                let enabled = retained_servers.entry(name.as_str()).or_default();
                if enabled.is_none()
                    && let Some(configured) = server.get("enabled")
                {
                    let Some(configured) = configured.as_bool() else {
                        return Some(UNVERIFIED);
                    };
                    *enabled = Some(configured);
                }
            }
        }
    }
    if uses_custom_endpoint(retained.into_iter()) {
        return Some(CUSTOM_ENDPOINT);
    }
    if retained_servers
        .values()
        .any(|enabled| enabled.unwrap_or(true))
    {
        return Some(RETAINED_MCP);
    }
    // A server with no visible origin cannot be attributed to the ignored user layer.
    if !effective["mcp_servers"].is_null()
        && effective["mcp_servers"].as_object().is_none_or(|servers| {
            servers.iter().any(|(name, server)| {
                server["enabled"] != false && !seen_servers.contains(name.as_str())
            })
        })
    {
        return Some(UNVERIFIED);
    }
    None
}

fn uses_custom_endpoint<'a>(config: impl Iterator<Item = &'a Value> + Clone) -> bool {
    let profile = config.clone().find_map(|layer| layer["profile"].as_str());
    let setting = |name| {
        profile
            .and_then(|profile| {
                config.clone().find_map(|layer| {
                    layer["profiles"][profile]
                        .get(name)
                        .filter(|v| !v.is_null())
                })
            })
            .or_else(|| {
                config
                    .clone()
                    .find_map(|layer| layer.get(name).filter(|v| !v.is_null()))
            })
    };
    setting("model_provider").is_some_and(|value| value != "openai")
        || setting("openai_base_url").is_some()
        || setting("chatgpt_base_url").is_some_and(|value| {
            value
                .as_str()
                .is_none_or(|url| url.trim_end_matches('/') != "https://chatgpt.com/backend-api")
        })
}
