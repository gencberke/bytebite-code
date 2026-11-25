# Branch switching

Status: agreed (D-65, [GEN-263](https://linear.app/gencberke/issue/GEN-263)); not built yet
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
| A draft switch whose `expectedDraftRevision` is not the current draft's (the draft moved to another Project or folder while a confirmation was open) | `refused` before any Git runs; the UI dismisses a pending confirmation when the draft's target changes. A Session switch carries no revision. |

After `switched`, the engine updates the draft when its folder lies in the
switched worktree, whichever target asked, and publishes `checkoutSwitched`
with every Session in that worktree (matched by worktree root; a linked
worktree nested inside is another checkout), so their Files and Changes reads
are refreshed. When the checkout starts, every still-open Turn change window in
that worktree becomes unavailable with reason `branchSwitch`
([Turn changes](turn-changes.md)), so a switch is never counted as a Turn's
edits. A picker that closes drops any list read still in flight.
| Not `create` and no local branch has the name | `refused` ("No local branch named …"); Git would otherwise detach onto a tag or commit, or track a remote branch. |
| Branch is checked out in another worktree | Listed with that worktree and not selectable. |
| Branch is already current | No checkout runs; `switched` with the unchanged checkout. |
| Git refuses (uncommitted changes would be overwritten, locks, …) | `refused` with Git's message; nothing is stashed or forced. |
| Success | `switched`; the composer label, the Session inspector and New session show the new branch. |

Git commands run in the workspace with the checkpoint library's process
settings (inherited `GIT_*` cleared, hooks and fsmonitor off, optional locks
off): list `git for-each-ref --sort=-committerdate
--format=%(refname:lstrip=2)%00%(HEAD)%00%(worktreepath) refs/heads`, so a branch
that shares a tag's name keeps its literal name; switch
`git checkout <name> --`; create `git checkout -b <name>`. Probes time out after
5 seconds. The checkout itself is never killed: it runs to exit with bounded
output retention, so Git is never stopped while it rewrites files. Every
command, the checkout included, pins `GIT_DIR`, `GIT_COMMON_DIR` and
`GIT_WORK_TREE` to directories validated as pointing back to the workspace's
worktree; a copied linked worktree whose metadata points elsewhere is refused. All Git I/O runs outside the engine state lock;
the engine resolves the target's workspace first and checks that it has not
changed before it reports. It opens the workspace folder once, without
following links, asks Git for its worktree root, and claims that root under
the lock (rechecking that the target's own Turn is idle) before Git switches;
Git runs in the folder opened then. The claim is released when the switch
reports, fails or panics.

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
  workspace replaced by a symlink to another repository (refused, untouched).
- Engine: refusal while the own Turn works, also when it starts while the
  switch opens the checkout; `needsConfirmation` while another Session in the
  same worktree works (at its root or in a subfolder, not in a nested linked
  worktree) and `switched` once confirmed; no send, first message or queue head
  starts while the switch runs, and the queue head starts after it; the draft's
  checkout follows a switch.
- App: the picker's states and keyboard path in a component test; the New
  session first-message order (switch, then StartSession; nothing sent on
  refusal).
