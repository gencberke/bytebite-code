use super::*;
use bytebite_code_contracts::ProviderSignIn;

fn claude_email(value: &str) -> Result<Option<String>, &'static str> {
    let address = value.trim();
    if address.is_empty() {
        return Ok(None);
    }
    if address.starts_with('-')
        || address.chars().any(|c| c.is_whitespace() || c.is_control())
        || !address
            .split_once('@')
            .is_some_and(|(user, host)| !user.is_empty() && !host.is_empty() && !host.contains('@'))
    {
        return Err("Enter an email address or leave the field empty.");
    }
    Ok(Some(address.to_owned()))
}

// The CLI prints a browser URL with a one-time query. Keep the query out of
// labels and only open the exact address still attached to the running job.
fn sign_in_page(sign_in: &ProviderSignIn) -> Option<&str> {
    let address = sign_in.url.as_deref()?;
    if !sign_in.running
        || address.strip_prefix("https://")?.starts_with('/')
        || address
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
    {
        return None;
    }
    let url = reqwest::Url::parse(address).ok()?;
    (url.has_host() && url.username().is_empty() && url.password().is_none()).then_some(address)
}

impl Preferences {
    fn sign_in_target(
        &self,
        instance: &str,
        profile: Option<&ProviderProfile>,
    ) -> Option<&ProviderCheck> {
        if !self.visible
            || cfg!(feature = "acceptance")
            || self.setup_read_only
            || (self.onboarding && self.step != onboarding::Step::Agents)
            || (!self.onboarding && self.page != Page::Providers)
            || self
                .profiles
                .iter()
                .find(|p| p.provider_instance == instance)
                != profile
        {
            return None;
        }
        self.checks.iter().find(|c| c.provider_instance == instance)
    }

    pub(super) fn can_prefill(&self, instance: &str, profile: Option<&ProviderProfile>) -> bool {
        !self.onboarding
            && self.sign_in_target(instance, profile).is_some_and(|check| {
                check.provider == "Claude"
                    && idle(check)
                    && matches!(
                        check.failure,
                        Some(Failure::SignedOut | Failure::AuthenticationRejected)
                    )
            })
    }

    pub(super) fn sign_in_with_email(&mut self, field: EntityId, cx: &mut Context<Self>) {
        let Some(ProfileForm::ClaudeSignIn {
            instance,
            profile,
            email,
        }) = &self.profile_form
        else {
            return;
        };
        if email.entity_id() != field || !self.can_prefill(instance, profile.as_ref()) {
            return;
        }
        let email = match claude_email(&email.read(cx).value()) {
            Ok(email) => email,
            Err(reason) => {
                self.notice = Some(reason.into());
                cx.notify();
                return;
            }
        };
        self.send(
            Command::SignInProvider {
                command_id: id(),
                provider_instance: instance.clone(),
                email,
            },
            cx,
        );
        if self.notice.is_none() {
            self.profile_form = None;
        }
    }

    pub(super) fn sign_in_link(
        &self,
        check: &ProviderCheck,
        profile: Option<&ProviderProfile>,
        cx: &Context<Self>,
    ) -> Option<Button> {
        self.sign_in_target(&check.provider_instance, profile)?;
        let address = sign_in_page(check.sign_in.as_ref()?)?.to_owned();
        let instance = check.provider_instance.clone();
        let provider = check.provider.clone();
        let profile = profile.cloned();
        Some(
            button(
                format!("open-sign-in-{instance}"),
                "Open sign-in page",
                cx,
                move |this, _, cx| {
                    if this.profile_form.is_none()
                        && let Some(current) = this.sign_in_target(&instance, profile.as_ref())
                        && current.provider == provider
                        && current.sign_in.as_ref().and_then(sign_in_page) == Some(address.as_str())
                    {
                        cx.open_url(&address);
                    }
                },
            )
            .xsmall()
            .ghost(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn claude_prefill_is_optional_and_never_passes_an_option_or_multiple_addresses() {
        assert_eq!(claude_email("  "), Ok(None));
        assert_eq!(
            claude_email(" work+test@example.test "),
            Ok(Some("work+test@example.test".into()))
        );
        for invalid in ["--flag@example.test", "a@b@c", "a@b\nc@d", "missing-host@"] {
            assert!(claude_email(invalid).is_err());
        }
    }

    #[::core::prelude::v1::test]
    fn sign_in_links_require_a_running_job_and_a_clean_https_address() {
        let valid = "https://auth.example.test/oauth/authorize?state=abc&redirect_uri=http%3A%2F%2Flocalhost";
        let mut login = ProviderSignIn {
            running: true,
            url: Some(valid.into()),
            error: None,
        };
        assert_eq!(sign_in_page(&login), Some(valid));
        login.running = false;
        assert_eq!(sign_in_page(&login), None);
        login.running = true;
        for invalid in [
            "file:///tmp/sign-in",
            "http://example.test",
            "https:///example.test",
            "https://user:password@example.test",
            "https://example.test\\other",
            "https://example.test/\nx",
        ] {
            login.url = Some(invalid.into());
            assert_eq!(sign_in_page(&login), None);
        }
    }
}
