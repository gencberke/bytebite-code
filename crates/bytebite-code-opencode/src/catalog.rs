use bytebite_code_contracts::ModelInfo;
use std::collections::HashSet;

/// Read the `opencode --standalone models` listing: one `provider/model` id
/// per line. The listing gives no effort values and no display names, so a
/// model offers no effort and is labelled with its id until a Session reports
/// more. It marks no default either; the CLI's first model leads.
pub(crate) fn models(listing: &str) -> Result<Vec<ModelInfo>, String> {
    let mut models: Vec<ModelInfo> = vec![];
    // A user with many providers lists thousands of models (GEN-302).
    let mut seen = HashSet::new();
    for line in listing.lines() {
        let id = line.trim();
        let Some((provider, model)) = id.split_once('/') else {
            continue;
        };
        if provider.is_empty()
            || model.is_empty()
            || id.chars().any(char::is_whitespace)
            || !seen.insert(id)
        {
            continue;
        }
        models.push(ModelInfo {
            id: id.into(),
            label: id.into(),
            efforts: vec![],
            default_effort: String::new(),
            is_default: models.is_empty(),
            modes: vec![],
            source: Some(provider.into()),
        });
    }
    if models.is_empty() {
        return Err("OpenCode lists no model".into());
    }
    Ok(models)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_listed_id_is_a_model_without_efforts() {
        // Lines as `opencode --standalone models` 2.4.2 prints them.
        let listing = "opencode/deepseek-v4.1-flash-free\n\
            opencode/big-pickle\n\
            opencode-go/kimi-k3\n\
            opencode/big-pickle\n";
        let models = models(listing).unwrap();
        let summary: Vec<_> = models
            .iter()
            .map(|model| {
                (
                    model.id.as_str(),
                    model.label.as_str(),
                    model.efforts.len(),
                    model.default_effort.as_str(),
                    model.is_default,
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                (
                    "opencode/deepseek-v4.1-flash-free",
                    "opencode/deepseek-v4.1-flash-free",
                    0,
                    "",
                    true
                ),
                ("opencode/big-pickle", "opencode/big-pickle", 0, "", false),
                ("opencode-go/kimi-k3", "opencode-go/kimi-k3", 0, "", false),
            ]
        );
    }

    #[test]
    fn a_listing_without_a_model_id_is_refused() {
        assert!(models("").is_err());
        assert!(models("Error: no providers configured\n/\n").is_err());
    }
}
