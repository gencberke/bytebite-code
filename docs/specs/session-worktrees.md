# Optional Session worktrees

Status: agreed

[GEN-74](https://linear.app/gencberke/issue/GEN-74) records the visible design choice.

Upstream reference (read-only): T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`:
`apps/server/src/worktreesDirectory.ts`, `apps/server/src/vcs/worktreeRemoval.ts`,
`apps/server/src/vcs/GitVcsDriverCore.ts` (`createWorktree`, `removeWorktree`,
`deleteLocalBranch`), `apps/server/src/orchestration-v2/ThreadLaunchService.ts`,
`apps/server/src/orchestration-v2/ThreadDeletion.ts`, `apps/server/src/project/threadWorkspaceRoot.ts`,
`packages/shared/src/git.ts`, `packages/client-runtime/src/operations/commands.ts`
(`startThreadTurn`), `apps/web/src/components/BranchToolbar.logic.ts`,
`BranchToolbar.tsx`, `BranchToolbarEnvModeSelector.tsx`,
`apps/web/src/components/chat/useComposerSend.ts`, `apps/web/src/hooks/useThreadActions.ts`
(`deleteThread`) and `apps/web/src/worktreeCleanup.ts`. Decisions D-30, D-50, D-65 and D-71 item 3.

## Purpose

In a Git project the user chooses where a new Session works: the current
checkout, an existing linked worktree of the repository, or a new worktree that
the app creates on first Send from a chosen local base branch. The Session shows
the checkout it works in. Deleting a Session that works in a linked worktree
offers to remove that worktree as well.

Not here: creating a new branch in the current checkout, which is the
[branch switching](branch-switching.md) path (D-65); moving an existing Session
into another checkout; setup scripts, remote bases and other worktree
administration (see Differences).

## Entities

- **Workspace choice** of the New session draft, one of: `checkout` (the
  Project's folder as it is), `newWorktree` with a `base` (a local branch, or
  the current commit when HEAD is detached), or `existingWorktree` with the
  worktree's canonical path. A folder that is not in a Git repository has only
  `checkout`. The choice is part of the draft, so changing it changes the
  draft revision a first message is checked against.
- **Worktree list** for the draft's repository: every registered linked
  worktree whose folder exists, excluding the main checkout. Each entry has its
  canonical path, its folder name, its branch (absent when detached, then its
  short commit), and whether it is locked. The local branch list for `base`
  comes from the branch switching list: current first, then most recently
  committed.
- **Worktree binding** of a Session, saved with the Session. It records the
  repository's common Git directory, the worktree's canonical path, the
  Session's workspace inside it, and its provenance: `created` (the app made
  it, with the base name, the base commit and the branch it made) or `reused`
  (the user chose an existing one). Its state is `provisioning`, `ready` or
  `notCreated` (provisioning failed or was cancelled; nothing of it is in use).
  A Session in the current checkout has no binding. Many Sessions can bind the
  same worktree.
- **New worktree names.** The branch is `bytebite/<8 lowercase hex digits>`,
  or `bytebite-<8 hex>` when a branch named `bytebite` exists. The folder is
  `<application data>/worktrees/<repository folder name>/<branch with "/" as
  "-", at most 23 bytes>-<first 16 hex digits of SHA-256 of the common Git
  directory, a NUL byte and the branch>`. The application data directory is the
  one that holds managed workspaces ([Projects and Sessions](projects-and-sessions.md#managed-workspaces)).
- **Session workspace in a worktree.** For a Project whose root is the top of
  its checkout, the worktree's top folder. For a Project rooted in a subfolder,
  see Open questions 3.
- **Deletion preview** for one Session: whether it has a worktree binding, the
  worktree's path and folder name, the titles of other Sessions (archived ones
  included) bound to the same worktree, and, when no other Session uses it, the
  number of changed tracked files and untracked files Git reports there and
  whether the worktree is locked or its folder is missing. A missing folder
  Git still registers keeps its branch and lock in the preview, read from the
  repository even when the Session's checkout folder is gone too.

## States and transitions

| State | Trigger | Result |
| --- | --- | --- |
| Draft in a Git folder | Open the workspace picker | Read the worktree list and the local branches outside the engine lock. Offer Current checkout, New worktree (base defaults to the current branch) and each existing worktree, except one a launch is still making or a binding not `ready` holds. |
| Draft | Pick a choice or a base | The draft records it; nothing changes on disk. Choosing another Project or folder, or removing the draft's Project, resets the choice to `checkout`. |
| Draft, `existingWorktree` | Picked | The headline names the worktree; the draft's checkout label stays the project's. The draft keeps its Project and folder; the Session workspace inside the worktree is set at first Send. The menu's branch list belongs to Current checkout: picking a branch there returns the choice to the checkout. |
| Draft, `newWorktree` | Picked | The headline shows the base. A branch picked earlier for the current checkout is forgotten: the current checkout keeps its branch. |
| Draft, `checkout` or `existingWorktree` | First Send | As today: the Session is created in that workspace. An existing worktree is checked first: still registered in the same repository, folder present and not a link, and not one another Session's launch is making or left unmade (refused, also when chosen, with "Another session has not finished creating this worktree."). Otherwise the first message is refused with the reason and the draft stays. The binding is saved `ready`, `reused`, with the Session. |
| Draft, `newWorktree` | First Send | Check that the base still names a commit. Accept the Session, its first Turn and message durably with the binding `provisioning`, `created`, holding the reserved branch and folder, before Git runs. The Turn shows "Creating worktree". |
| Provisioning or `notCreated` | Queue a message | Refused: "Wait until the worktree is created to queue a message". A message queued then could not start if creation failed or stopped. Send works again once the Turn has settled. |
| Provisioning | Git creates the branch at the base commit and adds the worktree at the reserved folder | Verify the folder is a registered worktree of the repository with the reserved branch checked out at the base commit. Save the binding `ready` before the provider is dispatched. The provider runtime starts in the Session workspace. |
| Provisioning | Git refuses or fails | Remove only what this launch created, with Git, never by deleting a folder directly: the reserved folder when it is a registered worktree on the reserved branch at the base commit (forced `git worktree remove`), then the reserved branch when it still points at the base commit and no worktree has it checked out. What the launch made is proven by its reserved names, free in Git when reserved, and the branch still at the base commit: a branch Git refused as already existing is not the launch's, and a worktree at the reserved folder without the launch's branch is left and named in the Turn's error. The Turn fails with "The worktree could not be created." and Git's message as its failure detail, behind Details. The binding becomes `notCreated`; history and the message stay. See Open questions 2 for the next Send. |
| Provisioning | Stop | No provider Turn starts. On Unix a running `git worktree add` gets SIGTERM. On Windows it has up to ten seconds to finish on its own. Neither platform forces it to exit. Once Git exits, clean up as on failure. The Turn settles as stopped. |
| Provisioning | Git runs for 10 minutes | On Unix ask Git to stop. Report a failure with the time limit. Leave any still-running writer alone and name its folder. |
| Provisioning | A provider update starts, or the Session's provider profile changes its launch, while Git runs | As for an admitted Turn waiting for its runtime: the update waits for the Turn to start (and fails with "A running turn is still starting. Retry when it is ready." if the Turn has not started within 45 s), so the Turn never starts during the install; after a profile change the Turn fails once the worktree is ready, with "The session's provider profile changed while this turn was waiting. Send the message again.", and no provider starts. The binding stays `ready`. |
| Provisioning | The app quits | Request Stop as above. Quitting waits for Git alongside the rest of shutdown, at most 15 s for all launches together, and never past Quit's own limit (10 s unless an accepted installer is still running). One still running then is left to startup recovery. The Turn is interrupted as for any active Turn. |
| Provisioning | The app stops before the binding is `ready` | Startup recovery interrupts the Turn as for any active Turn. See Open questions 4 for the worktree left behind. Until that cleanup ends, a message to the Session is refused with "This session is still working or cleaning up", and Delete, Archive and a branch switch with "This session is still cleaning up its worktree. Try again in a moment.", so nothing races its Git or drops what it says was left; afterwards a message makes a new worktree. |
| Provisioning or `notCreated` | Branch switch in the Session | Refused: "Wait until the worktree is created to switch its branch." |
| Ready | Send, queue head, restart, reopen | Before each start, the follow-up admission check every Session has applies: the Session workspace is still present and is the same folder. If not, refuse to start with "The session workspace no longer exists or has changed: <path>". History stays readable. Work never moves to the Project folder. Git registration is checked at removal, not on each Send. |
| Ready | Branch switch in the Session | As [branch switching](branch-switching.md), keyed by the worktree's root. The binding keeps its path; the Session shows the new branch. |
| Session with a binding, no active Turn or runtime | Delete | Show the deletion preview. Cancel changes nothing. |
| Preview, another Session uses the worktree | Confirm | Delete the Session only. The dialog names the other Sessions and says the worktree stays; it offers no removal. |
| Preview, no other Session uses it | Confirm without removal | Delete the Session only; the worktree and its branch stay. |
| Preview, no other Session uses it | Confirm with "Also remove the worktree" | Delete the Session as today, then remove the worktree. When the preview counted changes or untracked files, the dialog says how many will be lost before the user confirms. The branch stays. |
| Removing | Recheck passes | Run forced `git worktree remove -- <path>` (once forced, so a locked worktree is refused) with untracked files counted regardless of `status.showUntrackedFiles`. Report removal. |
| Removing | Recheck fails or Git refuses | The worktree stays. Report "Could not remove <folder name>." with the reason. The Session is already deleted. |
| Removing | The folder is already missing and Git still registers it | Remove that registration alone (`git worktree remove --force -- <path>`, never the repository-wide `git worktree prune`, which would drop other missing worktrees' records) and report removal. |
| Preview, folder present but not the registered worktree (unregistered, or replaced by a link or another folder) | Delete | No removal is offered; the dialog is the plain one. |

The recheck at removal requires: the path is a registered linked worktree of
the recorded repository (never the main checkout), the folder is not a link,
no remaining Session binds it, and no Turn, runtime, background task or branch
switch is in it. A Session that began using the worktree after the preview
keeps it.

## Commands and events

- **Read worktrees** for the draft: the worktree list and the branch of the
  draft folder's own checkout (which Current checkout works on), or the reason
  they are unavailable. A read for a folder the draft has left is dropped.
- **Choose workspace** for the draft: the choice and the expected draft
  revision. A different draft refuses. The reply is the updated draft.
- **Start Session** is unchanged on the wire: it carries the draft revision,
  and the engine takes the workspace choice from that draft. A repeated command
  id returns the saved receipt and creates no second worktree, branch, Session
  or message.
- **Preview deletion** for a Session: the deletion preview.
- **Delete Session** gains `removeWorktree` (true or false). The engine reads
  the binding itself; the client sends no path.
- Events: the Session summary carries the binding's state, path, folder name
  and provenance and the current checkout label. The first Turn shows
  "Creating worktree" while the binding is `provisioning`. A worktree removal
  outcome names the folder and says removed or kept, with the reason.

## Invariants

1. Two concurrent new-worktree launches never share a branch or a folder. An
   occupied branch name or folder is never overwritten or reused; the launch
   picks a new name or fails without touching it.
2. A repeated Start Session command yields one Session, one first message and
   at most one worktree and branch.
3. The binding is saved `ready` before any provider work starts in it. A Turn
   never runs in the Project folder for a Session bound to a worktree.
4. Choosing `checkout` or an existing worktree changes no Git state. Creating a
   worktree changes only the new branch and the new folder; the current
   checkout's files and branch are unchanged, and its uncommitted changes are
   not copied.
5. Opening a picker, cancelling, or deleting without removal removes no file,
   folder or branch.
6. The app never removes the main checkout, a path that is not a registered
   worktree of the recorded repository, a folder replaced by a link, or a
   worktree another Session binds. It never deletes a folder recursively in
   place of a Git command, as compensation or otherwise. It never deletes a
   branch the user did not get from this launch.
7. Removal is never automatic: only a Session deletion the user confirmed with
   removal chosen removes a worktree.
8. Sessions in different worktrees measure Turn changes independently; Sessions
   sharing one worktree follow D-30 as amended and the
   [shared working tree rules](turn-changes.md#shared-working-trees-and-background-work).
9. Worktree creation and removal need no provider capability; every provider
   only receives the Session workspace as its working folder. OpenCode
   included: `opencode acp` starts in the worktree and opens its
   conversation there, never in the Project's folder (GEN-302 slice 8,
   `bytebite-code-opencode::engine_sessions`).

### Removal and Windows file access

Session deletion, startup recovery and cleanup of an unfinished launch claim
the worktree before removal. Overlapping Files, Changes and Turn snapshot
workers must drain within 15 seconds. Otherwise keep the folder. A new read
cannot start inside the claim or in a folder containing it.

On Windows the app pins the parent of a new worktree and checks that the
Git metadata names the expected checkout. Before removal, check the tree
and Git's worktree records without following reparse points. Git for Windows
can follow a junction during recursive deletion. Refuse removal on any such
entry, including ignored folders, on inaccessible paths or when an existing
handle denies delete access. A handle or junction that appears after the
checks can still interfere. These checks do not lock out external writers.

Read commands run in bounded Windows jobs. A writing Git may outlive Stop
or Quit. When creation outlasts the wait, the Turn names the folder left
behind and no provider starts. Background removal keeps the claim while
the Git job runs, including after the normal two-minute limit.

## Failure modes

- **The platform cannot make worktrees:** the draft carries
  `worktreesUnavailable`; New session offers no worktree and the engine refuses
  a worktree choice with that reason ([platforms](../platforms.md)).
- **Base vanished before Send:** the first message is refused ("Branch <base>
  no longer exists. Pick another base.") and the draft stays.
- **Base vanished after acceptance:** Git refuses; handled as provisioning failure.
- **Store write fails after Git created the worktree:** clean up as on failure
  when the binding was never saved `ready`.
- **Provider start fails after binding:** the Turn fails as today; the next
  Send starts in the same worktree.
- **Worktree removed, moved or replaced outside the app:** the Session shows it
  unavailable and refuses work; deletion still works and offers removal only
  while Git still registers the path (then pruning it).
- **Crash during removal:** Git may leave a registered worktree with part of its
  files. The app does not retry; the folder stays visible to Git.

## UI

- New session headline: in a Git folder the checkout word opens the workspace
  menu (design A of the GEN-74 package, `new-session/new-session:workspaceMenuA*`).
  It reads "on main" for the current checkout, "using a new worktree from main"
  for a new one, and "using <folder name>" for an existing one (not "in": the
  headline already says "in <project>"). The chosen row carries a trailing
  check and New worktree the worktree mark. Current checkout
  opens the checkout's branches as the branch picker does; New worktree opens
  the base branches, current first; existing worktrees follow with their
  branches.
- Open Session: the Session details' Workspace row shows the worktree mark, its
  folder name and its branch for a bound Session; the plain folder and branch
  otherwise. Until the binding is `ready`, and for a ready worktree without a
  checkout to read, the row says why instead, with the path as its title and
  no branch picker, even if Git left a checkout there: "Creating worktree…"
  while it is made, "Worktree not created" after a failed or stopped creation,
  "Worktree folder is unavailable" for a ready worktree whose checkout cannot
  be read; never "No Git".
- The first Turn of a new worktree shows "Creating worktree" until the provider
  starts, and Stop is available.
- Delete dialog: as today, plus, for a Session with a binding, the checkbox
  "Also remove the worktree" over the folder name (off by default). With
  removal ticked, "The branch <branch> stays." appears and a warning counts what will be lost
  ("3 changed files and 2 untracked files will be lost.") and the button reads
  "Delete and remove worktree". A missing folder, a locked worktree or counts
  that could not be read each add one plain line. When another Session uses
  the worktree, the dialog names it ("“<title>” also uses this worktree, so it
  stays.") and offers no removal. While the preview is read, the dialog says
  "Reading the worktree…" with a still clock, in the space the checkbox will take,
  and Delete still deletes without removal.

## Acceptance

Real disposable Git repositories in temporary folders; real store; scripted providers.

| Id | Scenario | Required evidence |
| --- | --- | --- |
| WT1 | New worktree | First Send creates `bytebite/<hex>` at the base commit in the worktrees folder; the provider's working folder is the worktree; the current checkout's branch and uncommitted files are unchanged. |
| WT2 | Existing worktree | The picker lists linked worktrees but not the main checkout or a missing one; the Session works there; Git topology is unchanged. |
| WT3 | Concurrency and repeat | Two simultaneous launches get distinct branches and folders; a repeated command id creates nothing more. |
| WT4 | Failure and Stop | A refused `git worktree add` fails the Turn with a plain sentence and Git's message under Details, leaves no branch or folder of that launch, and starts no provider. Stop during provisioning does the same and settles as stopped. |
| WT5 | Restart | A ready binding survives relaunch and the follow-up runs in the worktree; a missing worktree shows unavailable and refuses work; a launch interrupted while provisioning behaves as Open questions 4 decides. |
| WT6 | Delete | Without removal the folder and branch stay. With removal a dirty worktree is removed after the dialog counted its changes and untracked files; the branch stays. A worktree another Session uses offers no removal. A locked worktree is reported kept with Git's reason. The main checkout is never offered. |

Evidence lives in `crates/bytebite-code-checkpoint/tests/worktrees.rs` (Git
operations), `crates/bytebite-code-engine/tests/session_worktrees.rs` (WT1–WT6 on
the engine), `crates/bytebite-code-engine/tests/provider_updates.rs` (an update
and a profile change while Git runs), `apps/desktop/tests/session-worktrees.test.tsx` (menu and delete
dialog on the real controller) and native PJ7 ([testing-native](../testing-native.md#projects-and-sessions-acceptance)).
Live (2026-12-06, PJL7): Codex on gpt-6-luna and Claude Code on Haiku 5.5, both
at medium, completed a short Turn in an app-made worktree with no folder-trust
or approval request and no difference from the main checkout.

## Differences from the reference

- T3 can start a worktree from a remote branch (`startFromOrigin`), runs project
  setup scripts, initializes submodules, offers a "previous worktree" shortcut,
  lets the user set the worktrees folder, removes worktrees automatically on
  delete as a setting, retains settled worktrees for a period (inventory S6) and
  exposes worktree tools to agents. None of these are in G2's Keep row; the base
  is a local branch (D-65 lists remote branches as later).
- T3 lets a thread without a worktree move into a new worktree on a later send.
  G2 keeps the choice to the start of a Session.
- T3 asks about removal in a second confirmation after the deletion is
  confirmed; the app shows both in one dialog and adds the uncommitted-changes
  count (D-71 item 3). Like T3, it removes with force, keeps the branch, and
  offers nothing when another Session shares the worktree.
- T3 renames the temporary branch in the background to a generated name (see
  Open questions 1).

## Open questions

1. **Branch name.** T3 creates `t3/<8 hex>` and then renames it in the
   background to a name a text model generates from the first message.
   Recommendation: create `bytebite/<8 hex>` and leave out the rename in GEN-74;
   file generated names (with the global title model) as a follow-up.
   Built as recommended overnight (GEN-74).
2. **Next Send after a failed or stopped provisioning.** T3 clears the thread's
   worktree, so its next send goes to the project's current checkout unless the
   user picks New worktree again. Recommendation: the Session keeps
   "New worktree from <base>" and its next Send provisions again, so work never
   lands in the shared checkout without the user choosing it.
   Built as recommended overnight (GEN-74).
3. **Project rooted in a subfolder of its repository.** T3 runs the thread at
   the worktree's top folder. Recommendation: use the same subfolder inside the
   worktree, so the Session sees the part of the repository its Project names.
   Built as recommended overnight (GEN-74).
4. **Restart while provisioning.** T3 has no answer. Recommendation: treat it as
   a stopped launch: when the reserved folder is a registered worktree of the
   repository on the reserved branch, remove it and the branch with Git; when
   anything differs, leave it and name the path in the interrupted Turn. The
   removal is not forced, so Git keeps a worktree with files changed or added
   since Quit, and the Turn names it. The recorded repository is asked
   directly, so a Project folder gone too still finds the branch. The
   binding becomes `notCreated`.
   Built as recommended overnight (GEN-74).
5. **Removal when another Session uses the worktree.** D-71 item 3 says the
   app does not restrict which worktree a user removes; T3 offers no removal
   while another thread shares the worktree. Recommendation: follow T3, name
   the other Sessions in the dialog and offer no removal.
   Built as recommended overnight (GEN-74).
