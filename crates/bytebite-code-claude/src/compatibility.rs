use bytebite_code_contracts::ProviderCompatibility;
use bytebite_code_provider::compatibility::CompatibilityPolicy;

const POLICY: CompatibilityPolicy = CompatibilityPolicy {
    provider: "Claude Code",
    supported_from: [2, 1, 311],
    recommended_version: "2.1.311",
    broken: &[],
};

pub(super) fn classify(version: &str) -> ProviderCompatibility {
    POLICY.classify(version.strip_suffix(" (Claude Code)").unwrap_or(version))
}
