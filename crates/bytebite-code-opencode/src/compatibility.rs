use bytebite_code_contracts::ProviderCompatibility;
use bytebite_code_provider::compatibility::CompatibilityPolicy;

/// 2.4.2 is the release the protocol probes ran against.
const POLICY: CompatibilityPolicy = CompatibilityPolicy {
    provider: "OpenCode",
    supported_from: [2, 4, 2],
    recommended_version: "2.4.2",
    broken: &[],
};

pub(super) fn classify(version: &str) -> ProviderCompatibility {
    POLICY.classify(version)
}

/// `opencode --version` prints `opencode v2.4.2`; the version is the part
/// after the `v`. A bare version is read as it is.
pub(super) fn read_version(output: &str) -> Result<String, String> {
    let printed = output.split_whitespace().last().unwrap_or_default();
    let version = printed.strip_prefix('v').unwrap_or(printed);
    if version.is_empty() {
        return Err("OpenCode version is empty".into());
    }
    Ok(version.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_is_the_part_after_the_v() {
        // As OpenCode 2.4.2 prints it.
        assert_eq!(read_version("opencode v2.4.2\n").unwrap(), "2.4.2");
        assert_eq!(read_version("2.4.5").unwrap(), "2.4.5");
        assert!(read_version("  \n").is_err());
        assert_eq!(classify("2.4.2"), ProviderCompatibility::Supported);
        assert!(matches!(
            classify("2.3.9"),
            ProviderCompatibility::Unsupported { .. }
        ));
    }
}
