# Branch switching

Status: implemented (D-65, [GEN-263](https://linear.app/gencberke/issue/GEN-263)); reviewed twice on 2026-11-26 (Codex passes 1 and 2), findings fixed
Upstream reference (read-only): T3 Code, `apps/web/src/components/BranchToolbarBranchSelector.tsx`,
`BranchPicker.tsx`, `apps/server/src/vcs/GitVcsDriverCore.ts` (`switchRef`)

## Purpose

The branch label under the composer opens a list of the workspace repository's
local branches. Picking one switches the workspace's checkout to it; typing a
new name creates that branch from the current HEAD and switches to it. In New
session the choice waits for the first message. This is the only place the app
changes a branch: [Git capture](git-capture.md), [current Changes](workspace-changes.md)
and [changed files per Turn](turn-changes.md) still never do.

Out of the first slice (owner, 2026-11-25): remote branches, pull request
checkout, worktree mode ([GEN-74](https://linear.app/gencberke/issue/GEN-74)),
stashing, and watching HEAD for changes made outside the app.

## Entities

- **Branch list** for a target (an open Session or the New session draft):
  `workspace`, `current` (branch name, absent when HEAD is detached) and
  `branches`, each `{ name, current, worktree }`, where `worktree` is the path of
  another linked worktree that has it checked out. Local branches only, most
  recently committed first, the current one first of all. `unavailable` carries
  the reason when there is nothing to list (no workspace, not a Git repository,
  Git failed); the list is then empty.
- **Branch switch request**: target, `branch`, `create` (make it from HEAD
  first), `confirmed` (the user accepted switching under other working
  Sessions), and for the draft `expectedDraftRevision`, the draft revision the
  switch was chosen in, carried on the first request and the confirmed one.
- **Branch switch outcome**: `switched` with the new `WorkspaceCheckout`;
  `needsConfirmation` with the titles of the other Sessions working in that
  folder; `refused` with a message (Git's own message when Git refused).

## Rules

| Situation | Result |
| --- | --- |
| The target Session's own Turn is working or stopping | Picker disabled ("Stop the agent to switch branch"); the engine refuses as well. |
| Another Session whose folder lies in the same Git worktree (its root or any folder inside it; a linked worktree nested inside is another checkout) is working or stopping, `confirmed` false | `needsConfirmation`; the UI asks, and on Switch repeats with `confirmed` true. |
| A Turn would start in that worktree while the switch runs (a send, a first message, a queue head) | A send or first message is refused ("The branch of this checkout is being switched. Send again when it finishes."); a queue head waits and starts when the switch ends. |
| Another switch is already changing that checkout | `refused` ("Another branch switch is changing this checkout."). |
| The workspace folder is missing, or a symlink now stands at its path | `refused` ("Workspace folder is unavailable."); Git never runs through a link. |
| Branch name starts with `-`, or `git check-ref-format --branch` rejects it | `refused`, nothing runs. |
| `create` and the name already exists | `refused` ("A branch named … already exists"). |
| A draft switch whose `expectedDraftRevision` is not the current draft's (the draft moved to another Project or folder while a confirmation was open, or while the switch was being prepared) | `refused` before any checkout runs: the engine checks the revision when it claims the checkout and again immediately before Git switches. The UI dismisses a pending confirmation when the draft's target changes and ignores a `needsConfirmation` that arrives for a draft target it has since left. A Session switch carries no revision. |
| Not `create` and no local branch has the name | `refused` ("No local branch named …"); Git would otherwise detach onto a tag or commit, or track a remote branch. |
| Branch is checked out in another worktree | Listed with that worktree and not selectable. |
| Branch is already current | No checkout runs; `switched` with the unchanged checkout. |
| Git refuses (uncommitted changes would be overwritten, locks, …) | `refused` with Git's message; nothing is stashed or forced. |
| The checkout is still running after 2 minutes (a hung filter, say) | Git's process group gets SIGTERM, so Git removes its own lock files; it is never killed outright. When Git has exited: `refused` ("Git did not finish switching branch in 2 minutes and was stopped. The working tree may be partly switched; check `git status`."). |
| The workspace is a submodule (its `.git` file points under the superproject's `.git/modules/`) | Listed and switched like any worktree when the module's `core.worktree` (or, without one, the modules layout) names this folder; a copy of the folder whose module serves the original is refused. |
| Success | `switched`; the composer label, the Session inspector and New session show the new branch. |

After `switched`, the engine updates the draft when its folder lies in the
switched worktree, whichever target asked, and publishes `checkoutSwitched`
with every Session in that worktree (its root or any folder inside it with no
`.git` entry on the way; a linked worktree, submodule or repository nested
inside is another checkout), so their Files and Changes reads are refreshed.
Only when a checkout really begins, after every check that changes nothing
(the branch already current, the name, the branch's existence, confirmation),
does every still-open Turn change window in that worktree become unavailable
with reason `branchSwitch` ([Turn changes](turn-changes.md)), so a switch is
never counted as a Turn's edits and a switch that runs nothing leaves them be.
A picker that closes drops any list read still in flight.

Git commands run in the workspace with the checkpoint library's process
settings (inherited `GIT_*` cleared, hooks and fsmonitor off, optional locks
off): list `git for-each-ref --sort=-committerdate
--format=%(refname:lstrip=2)%00%(HEAD)%00%(worktreepath) refs/heads`, so a branch
that shares a tag's name keeps its literal name; switch
`git checkout <name> --`; create `git checkout -b <name>`. Probes time out after
5 seconds. The checkout runs in its own process group and is only ever asked
to stop (SIGTERM, after 2 minutes), never killed while it rewrites files; its
output is read only while Git runs, so a filter's descendant that keeps a pipe
open after Git exits holds nothing. Every command, the checkout included, pins
`GIT_DIR`, `GIT_COMMON_DIR` and `GIT_WORK_TREE` to directories validated as
pointing back to the workspace's worktree; a copied linked worktree or
submodule whose metadata points elsewhere is refused. The composer's checkout
label and the Files reader apply the same rule, so such a copy shows no label.

All Git I/O runs outside the engine state lock; the engine resolves the
target's workspace first and checks that it has not changed before it reports.
It opens the workspace folder once, without following links, and asks Git for
its worktree root. The root is reached from that opened folder's descriptor
(walking `..`) and accepted only when the root's path still names that same
directory, so a folder replaced in between binds nothing; the same identity is
checked again just before Git switches. Before claiming, the engine runs the
checks that change nothing and works out which saved Session folders lie in
the worktree, without running Git per Session. It then claims the root under
the lock (rechecking that the target's own Turn is idle); Git runs in the
folder opened then. The claim is held until Git has exited and released when
the switch reports, fails or panics.

## New session

Picking a branch in New session only records the choice; the label shows the
chosen name. When the first message is sent, the app switches (or creates) the
branch first, under the same rules, and sends the message only after
`switched`. `needsConfirmation` asks then; `refused` keeps the draft and shows
the message above the composer. Changing the Project or folder clears the
choice. A workspace that is not a Git repository shows no label and no picker.

## Picker

A popover from the checkout label in the composer's location row (New session
and open Session): a search field ("Search branches"), the branch rows (the
current one with a check, one in another worktree dimmed with its folder name),
and, when the typed name matches no branch exactly, "Create branch <name>".
Loading, empty ("No branches") and unavailable states say so in the list. A
detached HEAD shows its short commit as the label and lists the branches the
same way. Keyboard: arrows move, Enter picks, Escape closes and returns focus
to the label.

## Checks

- Real-Git disposable repositories (as `crates/sphyrna-checkpoint/tests/real_git.rs`):
  list order and current, a branch in a linked worktree, detached HEAD,
  switch, create, a name starting with `-`, an existing name on create, a dirty
  tree Git refuses (its message returned, files untouched), not a repository, a
  workspace replaced by a symlink to another repository (refused, untouched),
  a folder replaced after Git named its root (refused, neither switched), a
  filter child that outlives Git (the switch returns at once), a hung filter
  (stopped at the limit, reported, no lock left), a submodule (switches) and a
  copy of it (refused, no label).
- Engine: refusal while the own Turn works, also when it starts while the
  switch opens the checkout; `needsConfirmation` while another Session in the
  same worktree works (at its root or in a subfolder, not in a nested linked
  worktree) and `switched` once confirmed; no send, first message or queue head
  starts while the switch runs, and the queue head starts after it; the draft's
  checkout follows a switch; a draft that moves on after the claim switches
  nothing; idle Sessions in the worktree start no Git process; picking the
  current branch or a refused name keeps a working Turn's change window.
- App: the picker's states and keyboard path in a component test; the New
  session first-message order (switch, then StartSession; nothing sent on
  refusal); a late `needsConfirmation` for a draft that moved on opens no
  dialog.
