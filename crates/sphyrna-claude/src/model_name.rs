//! The name a Claude model shows in the app. Claude's catalog names an alias by its family alone
//! ("Opus"), so a Session card could not say which Opus ran; the resolved model id carries the
//! version (`claude-opus-5-5` reads "Opus 5.5", GEN-198).

/// `display_name` with the version from `resolved_model` when the catalog gave the family alone.
pub(crate) fn model_name(display_name: &str, resolved_model: Option<&str>) -> String {
    let family = display_name.trim();
    let version = resolved_model.and_then(|resolved| {
        let rest = resolved.strip_prefix("claude-")?;
        let (name, numbers) = rest.split_once('-')?;
        if !name.eq_ignore_ascii_case(family) {
            return None;
        }
        let parts: Vec<&str> = numbers
            .split('-')
            .take_while(|part| {
                !part.is_empty() && part.len() <= 2 && part.chars().all(|c| c.is_ascii_digit())
            })
            .collect();
        (!parts.is_empty()).then(|| parts.join("."))
    });
    match version {
        Some(version) => format!("{family} {version}"),
        None => display_name.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::model_name;

    #[test]
    fn a_family_alias_takes_the_version_of_the_model_it_resolves_to() {
        assert_eq!(model_name("Opus", Some("claude-opus-5-5")), "Opus 5.5");
        assert_eq!(
            model_name("Haiku", Some("claude-haiku-5-5-20261101")),
            "Haiku 5.5"
        );
        assert_eq!(model_name("Sonnet", Some("claude-sonnet-6")), "Sonnet 6");
    }

    #[test]
    fn other_names_stay_as_the_catalog_gives_them() {
        assert_eq!(
            model_name("Default (recommended)", Some("claude-opus-5-5")),
            "Default (recommended)"
        );
        assert_eq!(model_name("Opus 5.5", Some("claude-opus-5-5")), "Opus 5.5");
        assert_eq!(model_name("Opus", None), "Opus");
        assert_eq!(model_name("Opus", Some("claude-sonnet-5-5")), "Opus");
    }
}
