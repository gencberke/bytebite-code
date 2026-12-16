use bytebite_code_contracts::ProviderCompatibility;
use bytebite_code_provider::compatibility::CompatibilityPolicy;

const POLICY: CompatibilityPolicy = CompatibilityPolicy {
    provider: "Codex",
    supported_from: [0, 167, 0],
    recommended_version: "0.167.0",
    broken: &[],
};

pub(super) fn classify(version: &str) -> ProviderCompatibility {
    let version = version.strip_prefix("codex-cli ").unwrap_or(version);
    // Only the acceptance binary can classify this synthetic release as broken.
    #[cfg(feature = "acceptance")]
    if std::env::var("BYTEBITE_CODE_CODEX_COMPATIBILITY_FIXTURE").as_deref() == Ok("broken-version")
    {
        return CompatibilityPolicy {
            broken: &[[0, 0, 9999]..[0, 0, 10000]],
            ..POLICY
        }
        .classify(version);
    }
    POLICY.classify(version)
}
