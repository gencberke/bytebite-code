use bytebite_code_contracts::ModelInfo;

/// Thinking levels in the order they are offered.
const LEVELS: [&str; 6] = ["minimal", "low", "medium", "high", "xhigh", "max"];

/// Read the `agy models` listing: one `id<TAB>name` line per model and thinking
/// level. Ids ending in a thinking level group under their base model, which
/// is the value the agent's `model` setting takes. A model listed without a
/// thinking level is left out: every Turn names one.
pub(crate) fn models(listing: &str) -> Result<Vec<ModelInfo>, String> {
    let mut models: Vec<ModelInfo> = vec![];
    let mut confirmed = std::collections::HashSet::new();
    for line in listing.lines() {
        let Some((id, name)) = line.split_once('\t') else {
            continue;
        };
        let (id, name) = (id.trim(), name.trim());
        let Some((base, level)) = id
            .rsplit_once('-')
            .filter(|(base, level)| !base.is_empty() && LEVELS.contains(level))
        else {
            continue;
        };
        if !matches!(level, "max" | "minimal")
            || name.rsplit_once(" (").is_some_and(|(_, suffix)| {
                suffix
                    .strip_suffix(')')
                    .is_some_and(|label| label.eq_ignore_ascii_case(level))
            })
        {
            confirmed.insert(base);
        }
        match models.iter_mut().find(|model| model.id == base) {
            Some(model) => {
                if !model.efforts.iter().any(|known| known == level) {
                    model.efforts.push(level.into());
                }
            }
            None => models.push(ModelInfo {
                id: base.into(),
                label: base_name(name).into(),
                efforts: vec![level.into()],
                default_effort: String::new(),
                is_default: false,
                modes: vec![],
                source: None,
            }),
        }
    }
    models.retain(|model| model.efforts.len() > 1 || confirmed.contains(model.id.as_str()));
    if models.len() > 1000 {
        return Err("Antigravity model catalog is invalid".into());
    }
    for model in &mut models {
        model
            .efforts
            .sort_by_key(|effort| LEVELS.iter().position(|level| level == effort));
        model.default_effort = if model.efforts.iter().any(|effort| effort == "medium") {
            "medium".into()
        } else {
            model.efforts[0].clone()
        };
    }
    // The listing has no default marker; the CLI's first model leads.
    match models.first_mut() {
        Some(first) => first.is_default = true,
        None => return Err("Antigravity lists no model with a thinking level".into()),
    }
    Ok(models)
}

/// "Gemini 4 Neon (High)" names the model "Gemini 4 Neon".
fn base_name(name: &str) -> &str {
    match name.rsplit_once(" (") {
        Some((base, level)) if level.ends_with(')') && !base.trim().is_empty() => base.trim(),
        _ => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ambiguous_suffix_needs_a_sibling_or_a_level_label() {
        let found = models("solo-max\tSolo Max\nsolo2-minimal\tSolo Minimal\nreal-max\tReal (Max)\nfamily-max\tFamily\nfamily-low\tFamily").unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].id, "real");
        assert_eq!(found[1].efforts, ["low", "max"]);
    }

    #[test]
    fn thinking_levels_group_under_their_base_model() {
        // Lines as `agy models` 1.5.20 prints them.
        let listing = "gemini-4-neon-high\tGemini 4 Neon (High)\n\
            gemini-4-neon-xhigh\tGemini 4 Neon (XHigh)\n\
            gemini-4-neon-medium\tGemini 4 Neon (Medium)\n\
            gemini-4-neon-low\tGemini 4 Neon (Low)\n\
            gemini-pro-orchestrator-neon\tOrchestrator (Neon)\n\
            gemini-pro-orchestrator\tOrchestrator (Carbon)\n\
            gemini-3.8-flash-high\tGemini 3.8 Flash (High)\n\
            gemini-3.8-flash-low\tGemini 3.8 Flash (Low)\n\
            gpt-oss-120b-medium\tGPT-OSS 120B (Medium)\n";
        let models = models(listing).unwrap();
        let summary: Vec<_> = models
            .iter()
            .map(|model| {
                (
                    model.id.as_str(),
                    model.label.as_str(),
                    model.efforts.join(","),
                    model.default_effort.as_str(),
                    model.is_default,
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                (
                    "gemini-4-neon",
                    "Gemini 4 Neon",
                    "low,medium,high,xhigh".to_string(),
                    "medium",
                    true
                ),
                (
                    "gemini-3.8-flash",
                    "Gemini 3.8 Flash",
                    "low,high".to_string(),
                    "low",
                    false
                ),
                (
                    "gpt-oss-120b",
                    "GPT-OSS 120B",
                    "medium".to_string(),
                    "medium",
                    false
                ),
            ]
        );
    }

    #[test]
    fn a_listing_without_a_usable_model_is_refused() {
        assert!(models("Fetching available models...\n").is_err());
        assert!(models("gemini-pro-orchestrator\tOrchestrator (Carbon)\n").is_err());
    }

    #[test]
    fn minimal_and_max_thinking_levels_are_grouped_in_order() {
        let listing = "gemini-4-neon-max\tGemini 4 Neon (Max)\n\
            gemini-4-neon-minimal\tGemini 4 Neon (Minimal)\n\
            gemini-4-neon-high\tGemini 4 Neon (High)\n\
            gemini-4-neon-xhigh\tGemini 4 Neon (XHigh)\n\
            gemini-4-neon-low\tGemini 4 Neon (Low)\n\
            gemini-4-neon-medium\tGemini 4 Neon (Medium)\n";
        let models = models(listing).unwrap();
        assert_eq!(models.len(), 1);
        assert_eq!(
            models[0].efforts,
            ["minimal", "low", "medium", "high", "xhigh", "max"]
        );
        assert_eq!(models[0].default_effort, "medium");
    }
}
