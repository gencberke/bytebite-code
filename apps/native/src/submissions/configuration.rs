//! A receipt and its engine updates can arrive in either order. Keep the
//! entire AddProject → SelectProvider → Configure chain under one draft guard.
type TabId = u64;
use bytebite_code_contracts::{Command, CommandReceipt, DraftState, SwitchBranchRequest};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub workspace: String,
    pub project_id: Option<String>,
    pub instance: Option<String>,
    pub model: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Added(Target),
    Selected(Target),
    Configured(Target),
    Branch {
        key: TabId,
        request: SwitchBranchRequest,
        checkout_revision: Option<String>,
    },
}

#[derive(Default)]
pub struct Configuration {
    changes: Vec<Change>,
    // Consumed synchronously by Submissions::send. A project Configure can carry
    // a suggested model, but it is still a target change, not a model edit.
    workspace: Option<Step>,
    /// A place is chosen, and cannot be sent until cleanup after a crash ends.
    pub holding: bool,
}

struct Change {
    session: Option<String>,
    kind: Kind,
    state: State,
    step: Option<Step>,
    provider: Option<String>,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
enum Kind {
    Workspace,
    Provider,
    Model,
    Permissions,
    Checkout,
}

enum State {
    Sent {
        token: String,
        add_folder: Option<String>,
    },
    Applied(u32),
    Continuing,
    Failed,
}

impl Kind {
    fn from(command: &Command) -> Option<Self> {
        Some(match command {
            Command::Configure { model: None, .. } | Command::AddProject { .. } => Self::Workspace,
            Command::Configure { .. } | Command::ConfigureSessionModel { .. } => Self::Model,
            Command::ConfigureWorkModes { .. } => Self::Permissions,
            Command::ChooseDraftWorkspace { .. } => Self::Checkout,
            Command::SelectProvider { .. } => Self::Provider,
            _ => return None,
        })
    }

    fn failure(self) -> &'static str {
        match self {
            Self::Workspace => "Choose the project or folder again before sending.",
            Self::Provider => "Choose the provider again before sending.",
            Self::Model => "Choose the model again before sending.",
            Self::Permissions => "Check permissions and choose again before sending.",
            Self::Checkout => "Choose where to work again before sending.",
        }
    }
}

impl Configuration {
    pub(super) fn accepts(command: &Command, purpose: crate::dispatch::Purpose) -> bool {
        use crate::dispatch::Purpose::*;
        match Kind::from(command) {
            Some(Kind::Provider) => matches!(purpose, InitialProvider | WorkSettings),
            Some(_) => purpose == WorkSettings,
            None => !matches!(purpose, InitialProvider | WorkSettings),
        }
    }
    pub fn stage(&mut self, step: Step) {
        self.workspace = Some(step);
    }

    pub fn blocked(&self, session: Option<&str>) -> Option<&'static str> {
        if session.is_none() && self.holding {
            return Some("Updating workspace…");
        }
        let change = self
            .changes
            .iter()
            .find(|c| c.session.as_deref() == session)?;
        Some(match change.state {
            State::Failed => change.kind.failure(),
            _ if change.kind == Kind::Workspace => "Updating workspace…",
            _ => "Updating work settings…",
        })
    }

    pub fn awaiting_projection(&self) -> bool {
        self.changes
            .iter()
            .any(|change| matches!(change.state, State::Applied(_)))
    }

    pub fn changing_draft(&self) -> bool {
        self.holding
            || self
                .changes
                .iter()
                .any(|change| change.session.is_none() && !matches!(change.state, State::Failed))
    }

    /// Whether the draft is on its way to another place, or failed to get there. A provider, a
    /// model or a permission on its way leaves the place as it is.
    pub fn moving_draft(&self) -> bool {
        self.holding
            || self.changes.iter().any(|change| {
                change.session.is_none() && matches!(change.kind, Kind::Workspace | Kind::Checkout)
            })
    }

    /// Whether a choice for this session, or the draft, still waits for its answer.
    pub fn sending(&self, session: Option<&str>) -> bool {
        self.changes
            .iter()
            .any(|c| c.session.as_deref() == session && !matches!(c.state, State::Failed))
    }

    /// A new explicit selection in the current checkout supersedes a failed
    /// checkout attempt. It cannot resolve an unrelated permission or project error.
    pub fn chose_current_checkout(&mut self) {
        self.changes.retain(|change| {
            !(change.session.is_none()
                && change.kind == Kind::Checkout
                && matches!(change.state, State::Failed))
        });
    }

    pub fn retry_provider(&self) -> bool {
        self.changes.iter().any(|c| {
            c.session.is_none()
                && matches!(c.state, State::Failed)
                && (c.kind == Kind::Provider || c.kind == Kind::Workspace && c.step.is_some())
        })
    }

    pub fn begin(&mut self, command: &Command) -> Result<(), &'static str> {
        let Some(mut kind) = Kind::from(command) else {
            return Ok(());
        };
        let session = command.session_id();
        let mut step = self.workspace.take();
        if step.is_some() {
            kind = Kind::Workspace;
        }
        if let Some(active) = self
            .changes
            .iter()
            .find(|c| c.session.as_deref() == session)
        {
            let switch = kind == Kind::Workspace && active.kind == Kind::Workspace;
            let failed = matches!(active.state, State::Failed);
            let retry = failed
                && (active.kind == kind
                    || (active.kind != Kind::Workspace
                        && matches!(kind, Kind::Workspace | Kind::Provider)));
            if failed
                && kind == Kind::Provider
                && let Command::SelectProvider {
                    provider_instance, ..
                } = command
                && let Some(Step::Configured(target) | Step::Selected(target)) = &active.step
            {
                // Changing accounts cannot validate the old workspace. Retry
                // the requested target on the newly selected account, without
                // carrying the failed account's model across.
                step = Some(Step::Selected(Target {
                    instance: Some(provider_instance.clone()),
                    model: None,
                    ..target.clone()
                }));
                kind = Kind::Workspace;
            } else if !switch && !retry {
                return Err(if failed {
                    active.kind.failure()
                } else {
                    "Wait for the previous selection to finish."
                });
            }
            self.changes.retain(|c| c.session.as_deref() != session);
        }
        let add_folder = match command {
            Command::AddProject { folder, .. } => Some(folder.clone()),
            _ => None,
        };
        self.changes.push(Change {
            session: session.map(str::to_owned),
            kind,
            state: State::Sent {
                token: command.id().into(),
                add_folder,
            },
            step,
            provider: match command {
                Command::SelectProvider {
                    provider_instance, ..
                } => Some(provider_instance.clone()),
                _ => None,
            },
        });
        Ok(())
    }

    fn pending(&mut self, token: &str) -> Option<&mut Change> {
        self.changes
            .iter_mut()
            .find(|c| matches!(&c.state,State::Sent{token:id,..} if id==token))
    }

    /// The command must both succeed and publish the transition from the
    /// selected worktree to this project's checkout. Either can arrive first.
    pub fn after_checkout(&mut self, token: &str, key: TabId, request: SwitchBranchRequest) {
        if let Some(change) = self.pending(token)
            && change.kind == Kind::Checkout
        {
            change.step = Some(Step::Branch {
                key,
                request,
                checkout_revision: None,
            });
        }
    }

    pub fn draft_changed(&mut self, old: &DraftState, new: &DraftState) -> bool {
        if old.work_mode_revision == new.work_mode_revision {
            return false;
        }
        let Some(change) = self
            .changes
            .iter_mut()
            .find(|c| c.session.is_none() && !matches!(c.state, State::Failed))
        else {
            return false;
        };
        let same_checkout = old.project_id == new.project_id
            && old.workspace == new.workspace
            && old.provider_instance == new.provider_instance
            && old.checkout.is_some()
            && old.checkout == new.checkout
            && new.workspace_choice.is_none()
            && new.launch_workspace.is_none()
            && !new.work_mode_revision.is_empty();
        if let Some(Step::Branch {
            request,
            checkout_revision,
            ..
        }) = &mut change.step
        {
            if same_checkout
                && old.workspace_choice.is_some()
                && checkout_revision.is_none()
                && request.expected_draft_revision.as_ref() == Some(&old.work_mode_revision)
                && !request.confirmed
            {
                *checkout_revision = Some(new.work_mode_revision.clone());
            } else {
                change.state = State::Failed;
            }
        }
        same_checkout
            && change.kind == Kind::Permissions
            && old.workspace_choice.is_none()
            && old.launch_workspace.is_none()
    }

    pub fn rejected(&mut self, token: &str) {
        if let Some(change) = self.pending(token) {
            change.state = State::Failed;
        }
    }

    /// Withdraw only the pending draft provider change for a passive initial
    /// selection refused at admission or by the engine. Explicit failures stay guarded.
    pub fn cancel_initial(&mut self, token: &str) {
        self.changes.retain(|change| {
            !(change.session.is_none()
                && change.kind == Kind::Provider
                && matches!(&change.state, State::Sent { token: id, .. } if id == token))
        });
    }

    pub fn receipt(&mut self, token: &str, receipt: &Result<CommandReceipt, String>, through: u32) {
        let Some(change) = self.pending(token) else {
            return;
        };
        let Ok(value) = receipt else {
            change.state = State::Failed;
            return;
        };
        if !value.accepted || value.command_id != token {
            change.state = State::Failed;
            return;
        }
        if let State::Sent {
            add_folder: Some(folder),
            ..
        } = &change.state
        {
            let Some(project_id) = value.project_id.as_ref().filter(|id| !id.is_empty()) else {
                change.state = State::Failed;
                return;
            };
            change.step = Some(Step::Added(Target {
                workspace: folder.clone(),
                project_id: Some(project_id.clone()),
                instance: None,
                model: None,
            }));
        }
        change.state = State::Applied(through);
    }

    pub fn observe(
        &mut self,
        sequence: u32,
        draft: Option<(&str, Option<&str>, &str)>,
    ) -> Option<Step> {
        let mut next = None;
        self.changes.retain_mut(|change| {
            if !matches!(change.state,State::Applied(through) if through<=sequence) {
                return true;
            }
            if let Some(expected) = &change.provider
                && draft.is_none_or(|(instance, _, _)| instance != expected)
            {
                change.state = State::Failed;
                return true;
            }
            let Some(step) = &change.step else {
                return false;
            };
            let confirmed = match step {
                Step::Added(_) => true,
                Step::Branch {
                    checkout_revision, ..
                } => checkout_revision.is_some(),
                Step::Selected(target) | Step::Configured(target) => {
                    draft.is_some_and(|(instance, project, path)| {
                        target
                            .instance
                            .as_deref()
                            .is_none_or(|expected| expected == instance)
                            && (matches!(step, Step::Selected(_))
                                || (project == target.project_id.as_deref()
                                    && (project.is_some() || path == target.workspace)))
                    })
                }
            };
            if !confirmed {
                change.state = State::Failed;
                return true;
            }
            next = Some(step.clone());
            change.state = State::Continuing;
            !matches!(step, Step::Configured(_) | Step::Branch { .. })
        });
        next
    }

    pub fn remove(&mut self, session: &str) {
        self.changes
            .retain(|c| c.session.as_deref() != Some(session));
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Command, CommandReceipt, Configuration, DraftState, Step, SwitchBranchRequest, Target,
    };
    fn receipt(token: &str, accepted: bool) -> Result<CommandReceipt, String> {
        Ok(CommandReceipt {
            command_id: token.into(),
            provider_profile_id: None,
            project_id: Some("project".into()),
            accepted,
            session_id: None,
            turn_id: None,
            error: None,
            archive_blocker: None,
            refusal: None,
        })
    }
    fn choose(id: &str) -> Command {
        Command::Configure {
            command_id: id.into(),
            workspace: "/chosen".into(),
            project_id: Some("project".into()),
            model: None,
            effort: None,
            modes: vec![],
            provider_instance: None,
        }
    }
    fn branch_change() -> (Configuration, DraftState, DraftState) {
        use bytebite_code_contracts::{BranchTarget, WorkspaceCheckout, WorkspaceChoice};
        let mut state = Configuration::default();
        let old = DraftState {
            work_mode_revision: "before".into(),
            work_modes: None,
            checkout: Some(WorkspaceCheckout {
                label: "main".into(),
                is_worktree: false,
                detached: false,
            }),
            workspace_choice: Some(WorkspaceChoice::NewWorktree {
                base: "main".into(),
            }),
            launch_workspace: None,
            worktrees_unavailable: None,
            provider_instance: "local".into(),
            project_id: Some("project".into()),
            workspace: "/chosen".into(),
            provider: "codex".into(),
            checking: false,
            availability: None,
            selection: None,
            error: None,
            runtime_mode: "Ask".into(),
        };
        let next = DraftState {
            work_mode_revision: "checkout".into(),
            workspace_choice: None,
            ..old.clone()
        };
        state
            .begin(&Command::ChooseDraftWorkspace {
                command_id: "pick".into(),
                expected_draft_revision: old.work_mode_revision.clone(),
                choice: WorkspaceChoice::Checkout,
            })
            .unwrap();
        state.after_checkout(
            "pick",
            42,
            SwitchBranchRequest {
                target: BranchTarget::Draft,
                branch: "topic".into(),
                create: false,
                confirmed: false,
                expected_draft_revision: Some(old.work_mode_revision.clone()),
            },
        );
        (state, old, next)
    }

    #[test]
    fn only_another_place_moves_the_draft() {
        let mut state = Configuration::default();
        let Command::Configure {
            command_id,
            workspace,
            project_id,
            modes,
            provider_instance,
            ..
        } = choose("effort")
        else {
            unreachable!()
        };
        state
            .begin(&Command::Configure {
                command_id,
                workspace,
                project_id,
                model: Some("large".into()),
                effort: Some("high".into()),
                modes,
                provider_instance,
            })
            .unwrap();
        assert!(state.blocked(None).is_some() && !state.moving_draft());
        state.rejected("effort");
        assert!(!state.moving_draft());

        let mut state = Configuration::default();
        state.begin(&choose("project")).unwrap();
        assert!(state.moving_draft());
        state.rejected("project");
        assert!(state.moving_draft());
    }

    #[test]
    fn checkout_branch_waits_for_both_the_receipt_and_the_draft_in_either_order() {
        for receipt_first in [false, true] {
            let (mut state, old, next) = branch_change();
            let accepted = receipt("pick", true);
            if receipt_first {
                state.receipt("pick", &accepted, 41);
                assert_eq!(state.observe(40, None), None);
            } else {
                state.draft_changed(&old, &next);
                assert_eq!(state.observe(41, None), None);
            }
            assert!(state.changing_draft());
            assert!(state.blocked(None).is_some());
            if receipt_first {
                state.draft_changed(&old, &next);
            } else {
                state.receipt("pick", &accepted, 41);
            }
            let Some(Step::Branch {
                key: 42,
                request,
                checkout_revision,
            }) = state.observe(41, None)
            else {
                panic!("missing branch choice");
            };
            assert!(!request.confirmed);
            assert_eq!(request.branch, "topic");
            assert_eq!(checkout_revision.as_ref(), Some(&next.work_mode_revision));
            assert!(state.blocked(None).is_none());
            assert_eq!(state.observe(42, None), None);
        }
    }

    #[test]
    fn changed_head_requires_explicit_reselection_and_cannot_clear_an_unrelated_error() {
        let (mut state, old, mut next) = branch_change();
        next.checkout.as_mut().unwrap().label = "other".into();
        state.draft_changed(&old, &next);
        state.receipt("pick", &receipt("pick", true), 41);
        assert_eq!(state.observe(41, None), None);
        assert!(state.blocked(None).is_some());
        assert!(!state.changing_draft());
        state.chose_current_checkout();
        assert!(state.blocked(None).is_none());
        state.begin(&choose("project")).unwrap();
        state.rejected("project");
        state.chose_current_checkout();
        assert!(state.blocked(None).is_some());
    }

    fn provider() -> Command {
        Command::SelectProvider {
            command_id: "provider".into(),
            provider_instance: "codex".into(),
        }
    }
    fn add(state: &mut Configuration) {
        state
            .begin(&Command::AddProject {
                command_id: "add".into(),
                folder: "/chosen".into(),
            })
            .unwrap();
    }
    #[test]
    fn new_project_can_recover_by_switching_accounts_without_unlocking_the_old_folder() {
        let mut state = Configuration::default();
        add(&mut state);
        state.receipt("add", &receipt("add", true), 17);
        assert!(state.observe(16, None).is_none());
        let Some(Step::Added(target)) = state.observe(17, None) else {
            panic!()
        };
        assert_eq!(target.project_id.as_deref(), Some("project"));
        state.stage(Step::Configured(target.clone()));
        state.begin(&choose("set")).unwrap();
        assert!(state.begin(&provider()).is_err());
        state.receipt("set", &receipt("set", false), 0);
        assert!(state.blocked(None).is_some());
        assert!(state.blocked(Some("existing")).is_none());
        state.begin(&provider()).unwrap();
        let old = Some(("codex", Some("old"), "/old"));
        assert!(state.observe(19, old).is_none());
        state.receipt("provider", &receipt("provider", true), 20);
        assert!(state.observe(19, old).is_none());
        let Some(Step::Selected(retry)) = state.observe(20, old) else {
            panic!()
        };
        assert_eq!(
            retry,
            Target {
                instance: Some("codex".into()),
                ..target
            }
        );
        assert!(state.blocked(None).is_some());
        state.stage(Step::Configured(retry));
        state.begin(&choose("retry")).unwrap();
        state.receipt("retry", &receipt("retry", true), 22);
        state.observe(21, old);
        assert!(state.blocked(None).is_some());
        state.observe(22, Some(("codex", Some("project"), "/chosen")));
        assert!(state.blocked(None).is_none());
    }
    #[test]
    fn rejected_or_superseded_selection_never_enables_the_old_folder() {
        let mut state = Configuration::default();
        add(&mut state);
        state.begin(&choose("later")).unwrap();
        state.receipt("add", &receipt("add", true), 20);
        assert!(state.observe(20, None).is_none());
        state.receipt("later", &receipt("later", false), 22);
        state.observe(23, None);
        assert!(state.blocked(None).is_some());
        assert!(state.begin(&provider()).is_err());
        state.begin(&choose("retry")).unwrap();
        state.observe(24, None);
        assert!(state.blocked(None).is_some());
        state.receipt("retry", &receipt("retry", true), 24);
        state.observe(24, None);
        assert!(state.blocked(None).is_none());
    }
    #[test]
    fn a_matching_receipt_cannot_confirm_a_different_account() {
        let mut state = Configuration::default();
        state.stage(Step::Selected(Target {
            instance: Some("codex".into()),
            workspace: "/chosen".into(),
            project_id: Some("project".into()),
            model: Some("model".into()),
        }));
        state.begin(&provider()).unwrap();
        state.receipt("provider", &receipt("provider", true), 24);
        assert!(
            state
                .observe(24, Some(("other", Some("project"), "/chosen")))
                .is_none()
        );
        assert!(state.blocked(None).is_some());
    }

    #[test]
    fn passive_cancel_removes_only_its_pending_initial_provider_change() {
        let mut state = Configuration::default();
        state.begin(&provider()).unwrap();
        assert!(state.blocked(None).is_some());
        assert!(state.changing_draft());
        state.cancel_initial("other");
        assert!(state.blocked(None).is_some());
        state.cancel_initial("provider");
        assert!(state.blocked(None).is_none());
        assert!(!state.changing_draft());

        // An explicit rejection keeps its guard even for a matching token.
        state.begin(&provider()).unwrap();
        state.rejected("provider");
        state.cancel_initial("provider");
        assert_eq!(
            state.blocked(None),
            Some("Choose the provider again before sending.")
        );
    }
}
