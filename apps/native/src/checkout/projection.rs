use super::*;
use bytebite_code_contracts::{BranchEntry, SessionWorktreeState, WorkspaceChangesData};

pub(super) const STALE: &str =
    "The workspace or branch changed. Reopen the picker and choose again.";

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Binding {
    target: BranchTarget,
    revision: Option<String>,
    epoch: String,
    workspace: String,
    pub choice: WorkspaceChoice,
    pub unavailable: Option<String>,
}

pub(super) struct Inventory {
    pub binding: Binding,
    pub branches: BranchList,
    pub trees: Option<WorktreeList>,
    pub dirty: bool,
}

pub(super) fn launch_matches(
    target: &BranchTarget,
    revision: Option<&str>,
    request: &SwitchBranchRequest,
) -> bool {
    *target == BranchTarget::Draft
        && request.target == *target
        && !request.confirmed
        && revision.is_some_and(|s| !s.is_empty())
        && request.expected_draft_revision.as_deref() == revision
        && !request.branch.trim().is_empty()
}

fn check_branch(list: &BranchList, request: &SwitchBranchRequest) -> Result<(), String> {
    if let Some(reason) = &list.unavailable {
        return Err(reason.clone());
    }
    let name = &request.branch;
    if name.trim().is_empty() || name.starts_with('-') || name.chars().any(char::is_control) {
        return Err("Enter a valid local branch name.".into());
    }
    match (
        request.create,
        list.branches.iter().find(|b| &b.name == name),
    ) {
        (true, None) => Ok(()),
        (true, Some(_)) => Err(format!("A branch named {name} already exists.")),
        (false, Some(b)) if b.worktree.is_none() => Ok(()),
        (false, Some(_)) => Err("That branch is checked out in another worktree.".into()),
        (false, None) => Err(STALE.into()),
    }
}

impl Binding {
    fn read(
        engine: &Engine,
        target: &BranchTarget,
        revision: Option<&str>,
    ) -> Result<Self, String> {
        // A one-shot engine projection, read only on the blocking worker.
        let snapshot = engine.subscribe().snapshot;
        if let Some(error) = snapshot.storage.and_then(|s| s.error) {
            return Err(error);
        }
        let (workspace, choice, unavailable) = match target {
            BranchTarget::Draft => {
                let draft = snapshot.draft.ok_or(STALE)?;
                if draft.work_mode_revision.is_empty()
                    || revision != Some(draft.work_mode_revision.as_str())
                {
                    return Err(STALE.into());
                }
                (
                    draft.workspace,
                    draft.workspace_choice.unwrap_or(WorkspaceChoice::Checkout),
                    draft.worktrees_unavailable,
                )
            }
            BranchTarget::Session { session_id } => {
                if revision.is_some() {
                    return Err(STALE.into());
                }
                let row = snapshot
                    .sessions
                    .into_iter()
                    .find(|s| &s.id == session_id && s.archive.is_none())
                    .ok_or(STALE)?;
                if row.latest_turn_status.is_active() {
                    return Err("Stop the agent to switch branch.".into());
                }
                if row
                    .worktree
                    .as_ref()
                    .is_some_and(|tree| tree.state != SessionWorktreeState::Ready)
                {
                    return Err("Wait until the worktree is ready to switch its branch.".into());
                }
                (row.workspace, WorkspaceChoice::Checkout, None)
            }
        };
        if workspace.is_empty() {
            return Err("There is no workspace folder.".into());
        }
        Ok(Self {
            target: target.clone(),
            revision: revision.map(str::to_owned),
            epoch: snapshot.epoch,
            workspace,
            choice,
            unavailable,
        })
    }

    fn current(&self, engine: &Engine) -> Result<(), String> {
        if Self::read(engine, &self.target, self.revision.as_deref())? != *self {
            return Err(STALE.into());
        }
        Ok(())
    }

    pub fn switch(
        &self,
        engine: &Engine,
        request: SwitchBranchRequest,
        current: Option<String>,
    ) -> Result<Outcome, String> {
        if request.target != self.target
            || request.expected_draft_revision != self.revision
            || self.choice != WorkspaceChoice::Checkout
        {
            return Err(STALE.into());
        }
        // The confirmation is tied to the same checkout the picker showed.
        // The engine performs its own final checks while claiming that tree.
        let latest = engine.read_branches(self.target.clone())?;
        if latest.workspace != self.workspace || latest.current != current {
            return Err(STALE.into());
        }
        check_branch(&latest, &request)?;
        self.current(engine)?;
        let branch = request.branch.clone();
        let outcome = engine.switch_branch(request)?;
        if let Outcome::Switched { checkout } = &outcome {
            if checkout.detached || checkout.label != branch {
                return Err(STALE.into());
            }
            if self.target == BranchTarget::Draft {
                self.current(engine)?;
            }
        }
        Ok(outcome)
    }
}

impl Inventory {
    pub fn read(
        engine: &Engine,
        target: &BranchTarget,
        revision: Option<&str>,
    ) -> Result<Self, String> {
        let binding = Binding::read(engine, target, revision)?;
        let branches = engine.read_branches(target.clone())?;
        if branches.workspace != binding.workspace {
            return Err(STALE.into());
        }
        let trees = if *target == BranchTarget::Draft && binding.unavailable.is_none() {
            Some(
                engine
                    .read_worktrees()
                    .unwrap_or_else(|message| WorktreeList {
                        worktrees: Vec::new(),
                        checkout_branch: None,
                        unavailable: Some(message),
                    }),
            )
        } else {
            None
        };
        let dirty=match target {
            BranchTarget::Session {session_id} if branches.unavailable.is_none() =>
                engine.read_workspace_change_counts(session_id).is_ok_and(|snapshot|
                    snapshot.workspace==binding.workspace && snapshot.epoch==binding.epoch
                    && matches!(snapshot.data,WorkspaceChangesData::Ready {files,truncated} if !files.is_empty() || truncated)),
            _=>false,
        };
        binding.current(engine)?;
        Ok(Self {
            binding,
            branches,
            trees,
            dirty,
        })
    }

    /// The draft picker always lists the project checkout, including while a
    /// worktree is selected. A real switch still requires a new checkout binding.
    pub fn check_draft_choice(&self, request: &SwitchBranchRequest) -> Result<(), String> {
        if !launch_matches(
            &self.binding.target,
            self.binding.revision.as_deref(),
            request,
        ) {
            return Err(STALE.into());
        }
        check_branch(&self.branches, request)
    }

    pub fn check(&self, request: &SwitchBranchRequest) -> Result<(), String> {
        if request.target != self.binding.target
            || request.expected_draft_revision != self.binding.revision
            || self.binding.choice != WorkspaceChoice::Checkout
        {
            return Err(STALE.into());
        }
        check_branch(&self.branches, request)
    }

    pub fn permits(&self, choice: &WorkspaceChoice) -> bool {
        match choice {
            WorkspaceChoice::Checkout => true,
            WorkspaceChoice::ExistingWorktree { path } => {
                self.trees.as_ref().is_some_and(|trees| {
                    trees.unavailable.is_none() && trees.worktrees.iter().any(|w| &w.path == path)
                })
            }
            WorkspaceChoice::NewWorktree { base } => {
                self.trees
                    .as_ref()
                    .is_some_and(|trees| trees.unavailable.is_none())
                    && self.branches.unavailable.is_none()
                    && (base == "HEAD" && self.branches.current.is_none()
                        || self.branches.branches.iter().any(|e| &e.name == base))
            }
        }
    }
}

/// Match the beta picker's bounded list. Search covers all rows and a
/// case-sensitive exact match always wins, even after the visible limit.
pub(super) fn search<'a>(
    entries: &'a [BranchEntry],
    name: &str,
) -> (Vec<&'a BranchEntry>, usize, bool) {
    let needle = name.to_lowercase();
    let exact = entries.iter().find(|e| e.name == name);
    let mut shown: Vec<_> = exact.into_iter().collect();
    let mut more = 0;
    for row in entries {
        if row.name == name || !needle.is_empty() && !row.name.to_lowercase().contains(&needle) {
            continue;
        }
        if shown.len() < 100 {
            shown.push(row);
        } else {
            more += 1;
        }
    }
    (shown, more, exact.is_some())
}

#[cfg(test)]
mod tests {
    use super::{
        BranchEntry, BranchList, BranchTarget, SwitchBranchRequest, check_branch, launch_matches,
        search,
    };

    fn launch() -> SwitchBranchRequest {
        SwitchBranchRequest {
            target: BranchTarget::Draft,
            branch: "topic".into(),
            create: false,
            confirmed: false,
            expected_draft_revision: Some("selected".into()),
        }
    }

    #[::core::prelude::v1::test]
    fn cannot_replay_an_old_confirmation_or_launch_into_another_draft() {
        let mut request = launch();
        assert!(launch_matches(
            &BranchTarget::Draft,
            Some("selected"),
            &request
        ));
        assert!(!launch_matches(
            &BranchTarget::Draft,
            Some("other"),
            &request
        ));
        request.confirmed = true;
        assert!(!launch_matches(
            &BranchTarget::Draft,
            Some("selected"),
            &request
        ));
        request.confirmed = false;
        request.expected_draft_revision = None;
        assert!(!launch_matches(&BranchTarget::Draft, None, &request));
    }

    #[::core::prelude::v1::test]
    fn a_branch_that_moved_to_another_worktree_is_not_a_create_candidate() {
        let mut branches: Vec<_> = (0..110)
            .map(|i| BranchEntry {
                name: format!("topic-{i}"),
                current: false,
                worktree: None,
            })
            .collect();
        branches.push(BranchEntry {
            name: "topic".into(),
            current: false,
            worktree: Some("/other".into()),
        });
        let (rows, more, exact) = search(&branches, "topic");
        assert_eq!(rows[0].name, "topic");
        assert_eq!((rows.len(), more, exact), (100, 11, true));
        let list = BranchList {
            workspace: "project".into(),
            current: None,
            branches,
            unavailable: None,
        };
        assert!(check_branch(&list, &launch()).is_err());
        assert!(
            check_branch(
                &list,
                &SwitchBranchRequest {
                    create: true,
                    ..launch()
                }
            )
            .is_err()
        );
    }
}
