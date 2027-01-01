//! Initial draft selection and passive checks after returning from a terminal.
//! Existing sessions stay bound to their own account.
use bytebite_code_contracts::{
    CommandReceipt, ProviderCheck, ProviderCheckFailure, ProviderCompatibility,
    ProviderUpdateState, Snapshot,
};
use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(in crate::desktop) struct FocusChecks {
    last: Option<Instant>,
}

impl FocusChecks {
    pub(super) fn due(&mut self, now: Instant, snapshot: &Snapshot) -> Vec<String> {
        if self
            .last
            .is_some_and(|last| now.duration_since(last) < Duration::from_secs(10))
        {
            return Vec::new();
        }
        let mut due = Vec::new();
        for check in &snapshot.provider_checks {
            // A passive login probe may still succeed after a real prompt was
            // rejected. Leave that state visible until an explicit check.
            if check.check_required
                && status(check) == Status::Failed
                && check.failure != Some(ProviderCheckFailure::AuthenticationRejected)
                && !check.sign_in.as_ref().is_some_and(|job| job.running)
                && !check.install.as_ref().is_some_and(|job| job.running)
                && !snapshot.provider_updates.entries.iter().any(|update| {
                    update.provider_instance == check.provider_instance
                        && update.state == ProviderUpdateState::Updating
                })
            {
                due.push(check.provider_instance.clone());
            }
        }
        if !due.is_empty() {
            self.last = Some(now);
        }
        due
    }
}

#[derive(Default)]
pub(in crate::desktop) struct InitialProvider {
    pub(super) deferred: bool,
    pub(super) confirming_permissions: bool,
    primary: Option<String>,
    locked: bool,
    named: Option<String>,
    leaving: Option<String>,
    pending: Option<(String, InitialSelection)>,
    declined: HashSet<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct InitialSelection {
    pub(super) provider_instance: String,
    leaving: Option<String>,
}

impl InitialProvider {
    pub(in crate::desktop) fn picked(&mut self) {
        self.locked = true;
    }

    /// Readiness matters even under a picker. Only an accepted switch
    /// can lock in the account or mark a removed account as left.
    pub(super) fn observe(
        &mut self,
        can_select: bool,
        snapshot: &Snapshot,
    ) -> Option<InitialSelection> {
        let draft = snapshot.draft.as_ref()?;
        // A removed account may still be visible until its event arrives.
        // Never requeue it in response to its own negative receipt.
        self.declined.retain(|id| {
            snapshot
                .provider_checks
                .iter()
                .any(|c| &c.provider_instance == id && !c.checking)
        });
        let can_select = can_select && self.pending.is_none() && !self.confirming_permissions;
        let selected = draft.provider_instance.as_str();
        let current = snapshot
            .provider_checks
            .iter()
            .find(|c| c.provider_instance == selected);
        let named = snapshot
            .provider_profiles
            .iter()
            .any(|p| p.provider_instance == selected);
        if current.is_none() && !named {
            // Built-ins have explicit removal records. Named accounts disappear
            // from both lists. A missing check alone never proves removal.
            let removed = self.named.as_deref() == Some(selected)
                || snapshot
                    .removed_providers
                    .iter()
                    .any(|p| p.provider_instance == selected);
            if !can_select || !removed || self.leaving.as_deref() == Some(selected) {
                return None;
            }
            let next = choose(snapshot, true, &self.declined)?;
            return Some(InitialSelection {
                provider_instance: next,
                leaving: Some(selected.to_owned()),
            });
        }
        self.leaving = None;
        if self.named.as_deref() != Some(selected) {
            self.named = named.then(|| selected.to_owned());
        }
        if self.locked {
            return None;
        }
        if self.primary.get_or_insert_with(|| selected.to_owned()) != selected {
            self.picked();
            return None;
        }
        let check = current?;
        match status(check) {
            Status::Ready | Status::Older => self.picked(),
            Status::Failed
                if can_select
                    && !draft.checking
                    && check.failure != Some(ProviderCheckFailure::InvalidWorkspace) =>
            {
                let next = choose(snapshot, false, &self.declined)?;
                return Some(InitialSelection {
                    provider_instance: next,
                    leaving: None,
                });
            }
            _ => {}
        }
        None
    }

    pub(super) fn submitted(&mut self, token: String, selection: InitialSelection) {
        self.pending = Some((token, selection));
    }

    /// Only a definite refusal of our automatic command may release its
    /// configuration guard. Uncertain delivery still needs user attention.
    pub(in crate::desktop) fn declined_initial(
        &mut self,
        token: &str,
        result: &Result<CommandReceipt, String>,
    ) -> bool {
        let Some((_, selection)) = self.pending.take_if(|(id, _)| id == token) else {
            return false;
        };
        let Ok(receipt) = result else { return false };
        if receipt.command_id != token {
            return false;
        }
        if !receipt.accepted {
            self.declined.insert(selection.provider_instance);
            return true;
        }
        self.leaving = selection.leaving;
        self.picked();
        false
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Status {
    Ready,
    Older,
    Failed,
    Unchecked,
    Checking,
}

fn status(check: &ProviderCheck) -> Status {
    if check.checking {
        Status::Checking
    } else if check.error.is_some() {
        Status::Failed
    } else if let Some(available) = &check.availability {
        match available.compatibility {
            ProviderCompatibility::Broken { .. } => Status::Failed,
            ProviderCompatibility::Unsupported { .. } => Status::Older,
            _ => Status::Ready,
        }
    } else if check.check_required {
        Status::Checking
    } else {
        Status::Unchecked
    }
}

/// Prefer a current release. Wait for outstanding checks before offering an
/// older one. Only removal can leave a draft on an unavailable replacement.
fn choose(snapshot: &Snapshot, removed: bool, declined: &HashSet<String>) -> Option<String> {
    let mut pending = false;
    let mut best = None;
    for check in &snapshot.provider_checks {
        let id = check.provider_instance.as_str();
        if declined.contains(id)
            || snapshot
                .removed_providers
                .iter()
                .any(|entry| entry.provider_instance == id)
        {
            continue;
        }
        let mut state = status(check);
        if state == Status::Checking {
            pending = true;
            continue;
        }
        if state == Status::Unchecked {
            state = Status::Failed;
        }
        let preference = if !removed {
            0
        } else if snapshot
            .provider_profiles
            .iter()
            .any(|p| p.provider_instance == id)
        {
            4
        } else {
            match check.provider.as_str() {
                "Codex" => 0,
                "Claude" => 1,
                "Antigravity" => 2,
                "OpenCode" => 3,
                _ => continue,
            }
        };
        let candidate = (state, preference, id);
        if best.is_none_or(|previous| candidate < previous) {
            best = Some(candidate);
        }
    }
    let (state, _, id) = best?;
    if state != Status::Ready && (pending || (!removed && state != Status::Older)) {
        return None;
    }
    Some(id.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::{
        DraftState, ProviderAvailability, ProviderCapabilities, ProviderCatalog, ProviderUpdates,
        RemovedProvider,
    };

    fn check(id: &str, provider: &str) -> ProviderCheck {
        ProviderCheck {
            failure: None,
            catalog_revision: None,
            sign_in: None,
            install: None,
            work_mode_catalog: None,
            provider_instance: id.into(),
            provider: provider.into(),
            capabilities: ProviderCapabilities::default(),
            check_required: true,
            checking: false,
            availability: Some(ProviderAvailability {
                executable: "cli".into(),
                version: "1".into(),
                compatibility: ProviderCompatibility::Supported,
                title_unavailable_reason: None,
                models: vec![],
            }),
            last_successful_catalog: None,
            error: None,
        }
    }

    fn failed(mut item: ProviderCheck, failure: ProviderCheckFailure) -> ProviderCheck {
        item.failure = Some(failure);
        item.error = Some("failed".into());
        item.availability = None;
        item
    }

    fn older(mut item: ProviderCheck) -> ProviderCheck {
        if let Some(availability) = &mut item.availability {
            availability.compatibility = ProviderCompatibility::Unsupported {
                message: "older".into(),
            };
        }
        item
    }

    fn snapshot(checks: Vec<ProviderCheck>, removed: &[&str], selected: &str) -> Snapshot {
        Snapshot {
            background_task_sessions: None,
            provider_updates: ProviderUpdates {
                checks_enabled: false,
                check_state: None,
                entries: vec![],
                manual_commands: vec![],
            },
            provider_profiles: vec![],
            removed_providers: removed
                .iter()
                .map(|id| RemovedProvider {
                    provider_instance: (*id).into(),
                    provider: "Codex".into(),
                })
                .collect(),
            restart_continuations: vec![],
            epoch: "test".into(),
            provider_checks: checks,
            usage_limits: vec![],
            command_catalogs: vec![],
            projects: vec![],
            runtime_recovery_error: None,
            runtime_cleaning: false,
            storage: None,
            sequence: 1,
            sessions: vec![],
            draft: Some(DraftState {
                work_mode_revision: "r".into(),
                work_modes: None,
                checkout: None,
                workspace_choice: None,
                launch_workspace: None,
                worktrees_unavailable: None,
                provider_instance: selected.into(),
                project_id: None,
                workspace: "/w".into(),
                provider: "Codex".into(),
                checking: false,
                availability: None,
                selection: None,
                error: None,
                runtime_mode: "full".into(),
            }),
        }
    }

    fn admitted(
        policy: &mut InitialProvider,
        can_select: bool,
        snapshot: &Snapshot,
    ) -> Option<String> {
        let selection = policy.observe(can_select, snapshot)?;
        let provider_instance = selection.provider_instance.clone();
        policy.submitted("auto".into(), selection);
        assert!(!policy.declined_initial("auto", &receipt(true)));
        Some(provider_instance)
    }

    fn receipt(accepted: bool) -> Result<CommandReceipt, String> {
        Ok(CommandReceipt {
            command_id: "auto".into(),
            accepted,
            provider_profile_id: None,
            project_id: None,
            session_id: None,
            turn_id: None,
            error: None,
            archive_blocker: None,
            refusal: None,
        })
    }

    #[test]
    fn a_removed_candidate_cannot_loop_or_lock_out_the_next_account() {
        let mut policy = InitialProvider::default();
        let primary = failed(check("default", "Codex"), ProviderCheckFailure::SignedOut);
        let snap = snapshot(
            vec![primary, check("a", "Claude"), check("b", "Claude")],
            &[],
            "default",
        );
        policy.confirming_permissions = true;
        assert_eq!(policy.observe(true, &snap), None);
        policy.confirming_permissions = false;
        let selection = policy.observe(true, &snap).unwrap();
        assert_eq!(selection.provider_instance, "a");
        policy.submitted("auto".into(), selection);
        assert!(!policy.declined_initial("other", &receipt(false)));
        assert_eq!(policy.observe(true, &snap), None);
        assert!(policy.declined_initial("auto", &receipt(false)));
        assert_eq!(admitted(&mut policy, true, &snap), Some("b".into()));
    }

    #[test]
    fn focus_only_probes_failed_accounts_once_per_burst() {
        use bytebite_code_contracts::{ProviderInstall, ProviderSignIn};
        let now = Instant::now();
        let mut focus = FocusChecks::default();
        let mut snap = snapshot(
            vec![check("default", "Codex"), older(check("older", "Claude"))],
            &[],
            "default",
        );
        let failed_check = |id| failed(check(id, "Claude"), ProviderCheckFailure::SignedOut);
        let mut busy = failed_check("busy");
        busy.checking = true;
        let mut login = failed_check("login");
        login.sign_in = Some(ProviderSignIn {
            running: true,
            url: None,
            error: None,
        });
        let mut installing = failed_check("install");
        installing.install = Some(ProviderInstall {
            running: true,
            error: None,
        });
        let mut passive_disabled = failed_check("disabled");
        passive_disabled.check_required = false;
        snap.provider_checks.extend([
            busy,
            login,
            installing,
            passive_disabled,
            failed(
                check("rejected", "Claude"),
                ProviderCheckFailure::AuthenticationRejected,
            ),
        ]);
        assert!(focus.due(now, &snap).is_empty());
        snap.provider_checks.push(failed_check("stale"));
        let mut broken = check("broken", "OpenCode");
        broken.availability.as_mut().unwrap().compatibility = ProviderCompatibility::Broken {
            message: "broken".into(),
        };
        snap.provider_checks.push(broken);
        assert_eq!(focus.due(now, &snap), ["stale", "broken"]);
        assert!(
            focus
                .due(now + Duration::from_millis(9999), &snap)
                .is_empty()
        );
        assert_eq!(
            focus.due(now + Duration::from_secs(10), &snap),
            ["stale", "broken"]
        );
    }

    #[test]
    fn unusable_primary_moves_once_to_first_ready() {
        let mut policy = InitialProvider::default();
        let signed_out = failed(check("default", "Codex"), ProviderCheckFailure::SignedOut);
        let snap = snapshot(
            vec![
                signed_out,
                check("opencode", "OpenCode"),
                check("claude", "Claude"),
            ],
            &[],
            "default",
        );
        assert_eq!(admitted(&mut policy, true, &snap), Some("claude".into()));
        assert_eq!(admitted(&mut policy, true, &snap), None);
    }

    #[test]
    fn waits_for_checks_and_uses_an_older_release_last() {
        let mut policy = InitialProvider::default();
        let signed_out = failed(check("default", "Codex"), ProviderCheckFailure::SignedOut);
        let mut busy = check("opencode", "OpenCode");
        busy.checking = true;
        let pending = snapshot(
            vec![signed_out.clone(), older(check("claude", "Claude")), busy],
            &[],
            "default",
        );
        assert_eq!(admitted(&mut policy, true, &pending), None);
        let settled = snapshot(
            vec![signed_out, older(check("claude", "Claude"))],
            &[],
            "default",
        );
        assert_eq!(admitted(&mut policy, true, &settled), Some("claude".into()));
    }

    #[test]
    fn stale_checking_candidate_and_ready_primary_do_not_move() {
        let mut policy = InitialProvider::default();
        let signed_out = failed(check("default", "Codex"), ProviderCheckFailure::SignedOut);
        let mut stale = check("claude", "Claude");
        stale.checking = true;
        stale.last_successful_catalog = Some(ProviderCatalog {
            version: "1".into(),
            models: vec![],
        });
        let snap = snapshot(vec![signed_out, stale], &[], "default");
        assert_eq!(admitted(&mut policy, true, &snap), None);

        let mut ready_first = InitialProvider::default();
        let ready = check("default", "Codex");
        let claude = check("claude", "Claude");
        assert_eq!(
            admitted(
                &mut ready_first,
                false,
                &snapshot(vec![ready.clone(), claude.clone()], &[], "default")
            ),
            None
        );
        let later = failed(ready, ProviderCheckFailure::SignedOut);
        assert_eq!(
            admitted(
                &mut ready_first,
                true,
                &snapshot(vec![later, claude], &[], "default")
            ),
            None
        );
    }

    #[test]
    fn picked_and_invalid_workspace_do_not_move() {
        let mut workspace = InitialProvider::default();
        let invalid = failed(
            check("default", "Codex"),
            ProviderCheckFailure::InvalidWorkspace,
        );
        let claude = check("claude", "Claude");
        assert_eq!(
            admitted(
                &mut workspace,
                true,
                &snapshot(vec![invalid, claude.clone()], &[], "default")
            ),
            None
        );
        let mut picked = InitialProvider::default();
        picked.picked();
        let signed_out = failed(check("default", "Codex"), ProviderCheckFailure::SignedOut);
        assert_eq!(
            admitted(
                &mut picked,
                true,
                &snapshot(vec![signed_out, claude], &[], "default")
            ),
            None
        );
    }

    #[test]
    fn losing_a_named_check_during_an_edit_is_not_removal() {
        use bytebite_code_contracts::{ProviderDriver, ProviderProfile};
        let mut snap = snapshot(
            vec![check("default", "Codex"), check("work", "Claude")],
            &[],
            "work",
        );
        snap.provider_profiles.push(ProviderProfile {
            id: "work".into(),
            revision: "1".into(),
            provider_instance: "work".into(),
            driver: ProviderDriver::Claude,
            display_name: "Work".into(),
            config_home: "/work".into(),
            executable_path: None,
        });
        for profile_first in [true, false] {
            let mut snap = snap.clone();
            let mut policy = InitialProvider::default();
            // Observe while the draft contains work. Neither half of the
            // removal alone nor a nonempty draft permits a switch.
            assert_eq!(admitted(&mut policy, false, &snap), None);
            if profile_first {
                snap.provider_profiles.clear();
            } else {
                snap.provider_checks.pop();
            }
            assert_eq!(admitted(&mut policy, true, &snap), None);
            snap.provider_profiles.clear();
            snap.provider_checks.truncate(1);
            assert_eq!(admitted(&mut policy, false, &snap), None);
            assert_eq!(admitted(&mut policy, true, &snap), Some("default".into()));
            assert_eq!(admitted(&mut policy, true, &snap), None);
        }
    }

    #[test]
    fn missing_check_is_not_removal_and_removed_draft_moves_once() {
        let mut policy = InitialProvider::default();
        let claude = check("claude", "Claude");
        assert_eq!(
            admitted(
                &mut policy,
                true,
                &snapshot(vec![claude.clone()], &[], "default")
            ),
            None
        );

        let mut removed = InitialProvider::default();
        removed.picked();
        let codex_failed = failed(check("codex", "Codex"), ProviderCheckFailure::Missing);
        let older_claude = older(check("claude", "Claude"));
        let snap = snapshot(
            vec![codex_failed.clone(), older_claude.clone()],
            &["default"],
            "default",
        );
        assert_eq!(admitted(&mut removed, true, &snap), Some("claude".into()));
        assert_eq!(admitted(&mut removed, true, &snap), None);

        let mut fallback = InitialProvider::default();
        let all_failed = snapshot(
            vec![
                failed(check("z-codex", "Codex"), ProviderCheckFailure::Missing),
                failed(check("claude", "Claude"), ProviderCheckFailure::SignedOut),
            ],
            &["default"],
            "default",
        );
        assert_eq!(
            admitted(&mut fallback, true, &all_failed),
            Some("z-codex".into())
        );
    }

    #[test]
    fn a_declined_switch_can_be_reconsidered_until_admitted() {
        let signed_out = failed(check("default", "Codex"), ProviderCheckFailure::SignedOut);
        let other = check("other", "Claude");
        for snap in [
            snapshot(vec![signed_out, other.clone()], &[], "default"),
            snapshot(vec![other], &["default"], "default"),
        ] {
            let mut policy = InitialProvider::default();
            let declined = policy.observe(true, &snap).unwrap();
            assert_eq!(declined.provider_instance, "other");
            assert_eq!(policy.observe(false, &snap), None);
            assert_eq!(admitted(&mut policy, true, &snap), Some("other".into()));
            assert_eq!(policy.observe(true, &snap), None);
        }
    }
}
