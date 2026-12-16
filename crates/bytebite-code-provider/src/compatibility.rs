use bytebite_code_contracts::ProviderCompatibility;
use std::ops::Range;

type Release = [u32; 3];

pub struct CompatibilityPolicy {
    pub provider: &'static str,
    pub supported_from: Release,
    pub recommended_version: &'static str,
    pub broken: &'static [Range<Release>],
}

impl CompatibilityPolicy {
    pub fn classify(&self, version: &str) -> ProviderCompatibility {
        let Some(release) = stable_release(version) else {
            return ProviderCompatibility::Unknown;
        };
        let provider = self.provider;
        let recommended = self.recommended_version;
        if self.broken.iter().any(|range| range.contains(&release)) {
            ProviderCompatibility::Broken {
                message: format!(
                    "{provider} {version} is incompatible with ByteBite Code. Install {provider} {recommended} or newer."
                ),
            }
        } else if release < self.supported_from {
            ProviderCompatibility::Unsupported {
                message: format!(
                    "{provider} {version} is outside the supported range. Install {provider} {recommended} or newer."
                ),
            }
        } else {
            ProviderCompatibility::Supported
        }
    }
}

pub fn stable_release(version: &str) -> Option<Release> {
    fn number(part: &str) -> Option<u32> {
        if !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        part.parse().ok()
    }

    let version = version.strip_prefix('v').unwrap_or(version);
    let mut parts = version.split('.');
    let major = number(parts.next()?)?;
    let minor = number(parts.next()?)?;
    let patch = number(parts.next()?)?;
    parts.next().is_none().then_some([major, minor, patch])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_floor_unknown_releases_and_broken_range() {
        let policy = CompatibilityPolicy {
            provider: "Test provider",
            supported_from: [1, 2, 0],
            recommended_version: "1.2.0",
            broken: &[[1, 1, 1]..[1, 1, 3]],
        };
        assert_eq!(policy.classify("1.2.0"), ProviderCompatibility::Supported);
        assert_eq!(policy.classify("v1.10.0"), ProviderCompatibility::Supported);
        assert_eq!(
            policy.classify("1.2.0-beta.1"),
            ProviderCompatibility::Unknown
        );
        assert_eq!(
            policy.classify("development"),
            ProviderCompatibility::Unknown
        );
        assert!(matches!(
            policy.classify("1.1.3"),
            ProviderCompatibility::Unsupported { .. }
        ));
        assert_eq!(
            policy.classify("1.1.1").refusal(),
            Some(
                "Test provider 1.1.1 is incompatible with ByteBite Code. Install Test provider 1.2.0 or newer."
            )
        );
    }
}
