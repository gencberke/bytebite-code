//! Compare a local marketplace listing with the matching profile's local
//! plugin cache. Do not infer an installation from its enabled flag.
use bytebite_code_provider::extensions::LocalOffer;
use semver::Version;
use serde_json::Value;
use std::path::Path;

fn part(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 96
        && name != "."
        && name != ".."
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

pub(super) fn offers(text: &str) -> Option<Vec<LocalOffer>> {
    let catalog: Value = serde_json::from_str(text).ok()?;
    let market = catalog["name"].as_str().filter(|s| part(s))?;
    let mut offers = Vec::new();
    for plugin in catalog["plugins"].as_array()? {
        let source = &plugin["source"];
        if source["source"] != "local" {
            continue;
        }
        let name = plugin["name"].as_str().filter(|s| part(s))?;
        let relative = source["path"].as_str()?.strip_prefix("./")?;
        if !relative.starts_with("plugins/")
            || relative.len() > 512
            || !relative.split('/').all(part)
        {
            continue;
        }
        offers.push(LocalOffer {
            name: format!("{name}@{market}"),
            cached: Path::new("plugins/cache")
                .join(market)
                .join(name)
                .join("local/plugin.json"),
            offered: Path::new(relative).join("plugin.json"),
            compare,
        });
        if offers.len() > 128 {
            return None;
        }
    }
    Some(offers)
}

fn compare(id: &str, cached: &str, offered: &str) -> Option<(String, String, bool)> {
    let name = id.split_once('@')?.0;
    let version = |text: &str| {
        let manifest: Value = serde_json::from_str(text).ok()?;
        if manifest["name"] != name {
            return None;
        }
        Version::parse(manifest["version"].as_str().filter(|s| s.len() <= 96)?).ok()
    };
    let from = version(cached)?;
    let to = version(offered)?;
    Some((
        from.to_string(),
        to.to_string(),
        to.cmp_precedence(&from).is_gt(),
    ))
}
