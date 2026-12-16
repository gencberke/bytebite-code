//! The name a Codex model shows in the app. Codex's catalog can name a model by its slug
//! (`gpt-6.2-sol`); the app shows it as Codex Desktop does, "GPT-6.2 Sol" (GEN-198).

/// `display_name`, or a readable name when the catalog gave a `gpt-` slug.
pub(crate) fn model_name(display_name: &str) -> String {
    let slug = display_name.trim();
    let is_slug = !slug.chars().any(|c| c.is_uppercase() || c.is_whitespace());
    let Some(rest) = slug.strip_prefix("gpt-").filter(|_| is_slug) else {
        return display_name.to_string();
    };
    let mut parts = rest.split('-').filter(|part| !part.is_empty());
    let Some(version) = parts.next() else {
        return display_name.to_string();
    };
    let words = parts.map(|part| {
        let mut chars = part.chars();
        chars
            .next()
            .map(|first| first.to_uppercase().chain(chars).collect::<String>())
            .unwrap_or_default()
    });
    std::iter::once(format!("GPT-{version}"))
        .chain(words)
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::model_name;

    #[test]
    fn a_gpt_slug_reads_as_a_name() {
        assert_eq!(model_name("gpt-6.2-sol"), "GPT-6.2 Sol");
        assert_eq!(model_name("gpt-6.2-codex-max"), "GPT-6.2 Codex Max");
        assert_eq!(model_name("gpt-6"), "GPT-6");
    }

    #[test]
    fn a_name_the_catalog_already_wrote_stays() {
        assert_eq!(model_name("GPT-6.2 Sol"), "GPT-6.2 Sol");
        assert_eq!(model_name("Scripted Codex model"), "Scripted Codex model");
        assert_eq!(model_name("o5-mini"), "o5-mini");
    }
}
