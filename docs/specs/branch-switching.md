# Branch switching

Status: agreed

D-65 and [GEN-263](https://linear.app/gencberke/issue/GEN-263).

Upstream reference (read-only): T3 Code, `apps/web/src/components/BranchToolbarBranchSelector.tsx`,
`BranchPicker.tsx`, `apps/server/src/vcs/GitVcsDriverCore.ts` (`switchRef`)

## Purpose

The branch opens a list of the workspace repository's local branches: in New
session the branch word of the headline, in an open Session the checkout label
in the Session details' Workspace row (GEN-290; until then the label sat under
the composer). Picking one switches the workspace's checkout to it; typing a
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
  folder; `refused` with a message (Git's own message when Git refused);
  `interrupted` with a message when the checkout began but did not finish.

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
| A draft switch whose `expectedDraftRevision` is not the current draft's (the draft moved to another Project or folder while a confirmation was open, or while the switch was being prepared) | `refused` before any checkout runs: the engine checks the revision when it claims the checkout and again in its final serialized step, after its last Git probe, with nothing blocking between that step and Git starting. The UI dismisses a pending confirmation when the draft's target changes and ignores any reply (`switched`, `refused`, `interrupted` or `needsConfirmation`) that arrives for a draft target it has since left; after the switch it checks again that the draft is the one the message was sent from before it sends. A Session switch carries no revision. |
| Not `create` and no local branch has the name | `refused` ("No local branch named …"); Git would otherwise detach onto a tag or commit, or track a remote branch. |
| Branch is checked out in another worktree | Listed with that worktree and not selectable. |
| Branch is already current | No checkout runs; `switched` with the unchanged checkout. |
| Git refuses (uncommitted changes would be overwritten, locks, …) | `refused` with Git's message; nothing is stashed or forced. |
| On Windows, an existing branch would change a path through a junction or another reparse point | Refuse before checkout. No files or refs change. |
| On Windows, Git or a descendant is still running after 2 minutes | Report `interrupted`. Keep the checkout claimed until the job is empty. The app never forces a writing Git to exit. |
| On Unix, the checkout is still running after 2 minutes (a hung filter, say) | Git's process group gets SIGTERM, so Git removes its own lock files; it is never killed outright. When Git exits within 10 seconds: `interrupted` ("Git did not finish switching branch in 2 minutes and was stopped. The working tree may be partly switched; check `git status`."). |
| Git is still running 10 seconds after SIGTERM | `interrupted` ("… did not stop when asked. The checkout's state is unknown; no new work starts in it until Git exits."). The switch reports at once; the checkout stays claimed until Git exits, so sends and first messages there are refused and queue heads wait meanwhile. |
| After `interrupted` | Files and Changes of every Session in the worktree are refreshed (`checkoutSwitched`), and again once a still-running Git exits. Waiting queue heads in the worktree are paused ("A branch switch was interrupted, so this checkout may be partly switched. Check its files, then resume the queue.") and start only when the user resumes them. The picker or composer shows the message. |
| The workspace's `.git` file points at an external Git directory | Classified by what that directory holds, never by the names of the folders it lies in: with a `commondir` file it is a linked worktree, whose `gitdir` backlink must name this folder's `.git`; without one it is its own repository (a submodule's), whose `core.worktree` (read with Git's config syntax: quotes, escapes, inline `#`/`;` comments, whitespace), or without one the `.git/modules/` layout, must name this folder. Such a folder is listed and switched like any worktree; a copy whose metadata serves the original is refused. |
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
5 seconds. On Unix the checkout runs in its own process group and is only ever asked
to stop (SIGTERM, after 2 minutes), never killed while it rewrites files. The
switch only ever waits for Git's exit, each wait bounded: up to the limit,
then up to 10 seconds after SIGTERM, after which a Git still alive is left to
a background waiter that holds the claim. Its stdout and stderr are drained on
reader threads that keep at most their caps and discard the rest, so Git never
blocks on a full pipe; once Git exits they are given one second, and a reader
whose pipe a filter's descendant still holds is left behind.

On Windows a Job Object covers Git for Windows, its launcher and descendants.
Read jobs end on close. A checkout is allowed to finish on close, including
when the app exits. A running app retains the claim until the whole job exits.
Before switching to another branch, compare the index with the local ref
without rename detection. Walk each changed path from the pinned root one
component at a time without following links. Refuse on a reparse point, an
unverifiable path, excess output or timeout. This checks the paths present
at the last probe. An external actor can still change a path or ref after it.

Every command, the checkout included, starts at the opened root (by descriptor
on Unix, by its pinned path on Windows) and
pins `GIT_DIR`, `GIT_COMMON_DIR` and `GIT_WORK_TREE` to directories validated
as pointing back to the workspace's worktree; a copied linked worktree or
submodule whose metadata points elsewhere is refused. An ordinary
repository's are named relative to that descriptor (`.git` and `.`), so a
root replaced after it was opened lends Git none of its metadata. A linked
worktree's or submodule's administrative directory lies elsewhere and is
named by its absolute path; its identity is checked again just before Git
starts, which leaves a window of one process spawn in which a replaced
administrative directory could still be used. The checkout label, the branch
list and the Files reader apply the same rule, so such a copy shows
no label.

All Git I/O runs outside the engine state lock; the engine resolves the
target's workspace first and checks that it has not changed before it reports.
It opens the workspace folder once, without following links, and asks Git for
its worktree root. The root must be the opened folder or an ancestor,
verified by walking `..` on Unix or by the pinned path on Windows. The
root's path must still name that same directory, so a folder replaced in between binds nothing; the same identity is
checked again just before Git starts. Before claiming, the engine runs the
checks that change nothing and works out which saved Session folders lie in
the worktree, without running Git per Session. It then claims the root under
the lock and rechecks that the target's own Turn is idle. Files, Changes,
Turn snapshots and branch probes register under the same lock. The claim
blocks new overlapping reads and waits up to 15 seconds for earlier workers
outside the lock. A timeout refuses the switch. Files and Changes include
queueing in their 5 and 15 second limits. A worker keeps its read guard even
when its caller times out. Every blocking probe, the last check that the branch
still exists included, runs before the final serialized step, which rechecks
the draft revision, makes open change windows unavailable and admits the
checkout. The claim is held until Git has exited and released when the switch
reports, fails or panics, or, for a Git still running, when it exits.

## New session

Picking a branch in New session only records the choice; the label shows the
chosen name. When the first message is sent, the app switches (or creates) the
branch first, under the same rules, and sends the message only after
`switched`. `needsConfirmation` asks then; `refused` keeps the draft and shows
the message above the composer. Changing the Project or folder clears the
choice. A workspace that is not a Git repository shows no label and no picker.

## Picker

A popover from the branch: New session's headline word, opening below it, or
the checkout label in an open Session's details, which closes the picker, and
cancels a switch it asked to confirm, when the details close or show another
Session. It holds a search field ("Search branches"), the branch rows (the
current one with a check, one in another worktree dimmed with its folder name),
and, when the typed name matches no branch exactly, "Create branch <name>".
Loading, empty ("No branches") and unavailable states say so in the list. A
detached HEAD shows its short commit as the label and lists the branches the
same way. Keyboard: arrows move, Enter picks, Escape closes and returns focus
to the label.

## Checks

- Real-Git disposable repositories (as `crates/bytebite-code-checkpoint/tests/real_git.rs`):
  list order and current, a branch in a linked worktree, detached HEAD,
  switch, create, a name starting with `-`, an existing name on create, a dirty
  tree Git refuses (its message returned, files untouched), not a repository, a
  workspace replaced by a symlink to another repository (refused, untouched),
  a folder replaced after Git named its root (refused, neither switched), a
  filter child that outlives Git (the switch returns at once), a hung filter
  (stopped at the limit, `interrupted`, no lock left), a root replaced just
  before Git starts (the replacement keeps its branch), a submodule (switches),
  a submodule under a folder named `worktrees` with a quoted, commented
  `core.worktree` (label, list and switch), and a copy of a submodule (refused,
  no label). Supervisor: a Git double that ignores SIGTERM is handed back
  running within the limits and its waiter returns only once it exits; busy
  pipes held by descendants never hold the supervisor.
- Engine: refusal while the own Turn works, also when it starts while the
  switch opens the checkout; `needsConfirmation` while another Session in the
  same worktree works (at its root or in a subfolder, not in a nested linked
  worktree) and `switched` once confirmed; no send, first message or queue head
  starts while the switch runs, and the queue head starts after it; an
  interrupted checkout refreshes the worktree's Sessions and pauses a queue
  head that waited; the draft's checkout follows a switch; a draft that moves
  on after the claim or during the last probe switches nothing; idle Sessions in the worktree start no Git process; picking the
  current branch or a refused name keeps a working Turn's change window.
- App: the picker's states and keyboard path in a component test; the New
  session first-message order (switch, then StartSession; nothing sent on
  refusal); a late `needsConfirmation` for a draft that moved on opens no
  dialog, and a late `switched`, `refused` or `interrupted` neither sends nor
  reports; a draft reconfigured while its branch switches sends nothing.

## Acceptance

Switch to an existing branch in a disposable workspace. Force a refused switch and verify the picker reports the failure and reflects the actual checkout.
