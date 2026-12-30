use super::*;
use bytebite_code_contracts::ProviderSignIn;

// A failed browser job survives passive rechecks. Keep its reason separate
// from the latest check and never show it as the cause of a missing CLI.
pub(super) fn failure(check: &ProviderCheck) -> Option<&str> {
    let job = check.sign_in.as_ref()?;
    if !idle(check)
        || ready(check)
        || check.failure == Some(Failure::Missing)
        || check
            .availability
            .as_ref()
            .is_some_and(|a| a.compatibility.refusal().is_some())
    {
        return None;
    }
    job.error.as_deref().filter(|s| !s.is_empty())
}

pub(super) fn offered(check: &ProviderCheck, onboarding: bool) -> bool {
    idle(check)
        && matches!(check.provider.as_str(), "Codex" | "Claude")
        && (matches!(
            check.failure,
            Some(Failure::SignedOut | Failure::AuthenticationRejected)
        ) || (!onboarding
            && check.failure == Some(Failure::Failed)
            && failure(check).is_some()))
}

pub(super) fn claude_email(value: &str) -> Result<Option<String>, &'static str> {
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
                    && offered(check, false)
                    && !matches!(
                        self.setup_attempts.get(instance),
                        Some(SetupAttempt::Pending(..))
                    )
            })
    }

    pub(super) fn start_sign_in(
        &mut self,
        profile: Option<&ProviderProfile>,
        command: Command,
        cx: &mut Context<Self>,
    ) {
        let Command::SignInProvider {
            provider_instance,
            command_id,
            ..
        } = &command
        else {
            return;
        };
        let Some(check) = self.sign_in_target(provider_instance, profile) else {
            return;
        };
        if !offered(check, self.onboarding)
            || matches!(
                self.setup_attempts.get(provider_instance),
                Some(SetupAttempt::Pending(..))
            )
        {
            return;
        }
        let target = bytebite_code_native_client::workspace_access::LocalTarget::sign_in(
            &self.epoch,
            check,
            profile,
        );
        self.consume_auto_sign_in();
        let instance = provider_instance.clone();
        let token = command_id.clone();
        if self.send_to(command, Some(target), cx) {
            self.setup_attempts
                .insert(instance, SetupAttempt::Pending(token, None));
            if matches!(self.profile_form, Some(ProfileForm::ClaudeSignIn { .. })) {
                self.profile_form = None;
            }
        } else if (self.profile_form.is_none() || self.in_setup(&instance))
            && let Some(reason) = self.notice.take()
        {
            self.setup_attempts
                .insert(instance, SetupAttempt::Refused(reason));
        }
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
        let profile = profile.clone();
        self.start_sign_in(
            profile.as_ref(),
            Command::SignInProvider {
                command_id: id(),
                provider_instance: instance.clone(),
                email,
            },
            cx,
        );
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
        let setup = self.in_setup(&instance);
        let profile = profile.cloned();
        Some(
            button(
                format!("open-sign-in-{instance}"),
                "Open sign-in page",
                cx,
                move |this, _, cx| {
                    if this.agent_row_current(&instance, setup)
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
    fn a_failed_recheck_after_browser_failure_keeps_a_settings_retry_until_ready() {
        let mut check: ProviderCheck = serde_json::from_value(serde_json::json!({
            "providerInstance":"work", "provider":"Claude",
            "capabilities": bytebite_code_contracts::ProviderCapabilities::default(),
            "checkRequired":true, "checking":false,
            "failure":"signedOut", "error":"Sign in required",
            "signIn":{"running":false, "error":"Browser declined"}
        }))
        .unwrap();
        assert!(offered(&check, true));
        check.checking = true;
        assert!(!offered(&check, false));
        assert_eq!(failure(&check), None);
        check.checking = false;
        check.failure = Some(Failure::Failed);
        check.error = Some("Check timed out".into());
        assert_eq!(failure(&check), Some("Browser declined"));
        assert!(offered(&check, false));
        assert!(!offered(&check, true));
        check.sign_in.as_mut().unwrap().running = true;
        assert!(!offered(&check, false));
        check.sign_in.as_mut().unwrap().running = false;
        check.failure = Some(Failure::Missing);
        assert!(!offered(&check, false));
        assert_eq!(failure(&check), None);
        check.failure = None;
        check.error = None;
        check.availability = Some(
            serde_json::from_value(serde_json::json!({
                "executable":"claude","version":"1","models":[]
            }))
            .unwrap(),
        );
        assert!(!offered(&check, false));
        assert_eq!(failure(&check), None);
    }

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
