use bytebite_code_contracts::ProviderCompatibility;
use bytebite_code_provider::compatibility::CompatibilityPolicy;

/// 1.5.20 is the release the protocol probes ran against.
const POLICY: CompatibilityPolicy = CompatibilityPolicy {
    provider: "Antigravity",
    supported_from: [1, 5, 20],
    recommended_version: "1.5.20",
    broken: &[],
};

pub(super) fn classify(version: &str) -> ProviderCompatibility {
    POLICY.classify(version)
}
