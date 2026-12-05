# Optional Session worktrees

Status: draft

Upstream reference (read-only): T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, `apps/server/src/{worktreesDirectory,vcs/worktreeRemoval,orchestration-v2/ThreadLaunchService}.ts` and `docs/orchestration-v2/orchestrator-mcp-server.md`.

## Purpose

GEN-74 (G2) lets a user start a Session in the current checkout, select an existing linked worktree or create a separate checkout from a local base branch on first Send. Deleting the Session offers a separate cleanup choice where safe. This also supplies a workspace choice to delegated tasks.

## Entities

A draft holds Project/folder and checkout choice. An existing selection identifies its owning repository and registered worktree. A new selection holds a base branch. A launch receipt identifies the request, resolved base commit, reserved path and new branch, provisioning state and eventual Session. The binding records repository identity, registered checkout identity and canonical path, any Session workdir beneath it, current branch observation and creation provenance. Many Sessions can use one tree.

## States and transitions

| State | Trigger | Result |
| --- | --- | --- |
| Draft | Open location picker | Inspect the selected folder. For a Git repository offer current, existing registered usable checkouts and new worktree with a local base. A non-repository retains ordinary folder launch. |
| Draft | Change/cancel selection | Update draft only. New branch in the current checkout follows the separate branch-switching spec. |
| Selected | First Send | Revalidate repository, checkout and branch. For new, resolve base, reserve unique path and branch and persist launch intent before Git creates them. Base is the selected committed revision. Uncommitted files stay in their original checkout. |
| Provisioning | Git succeeds | Verify registered worktree and branch at expected path. Commit binding before dispatch. Runtime starts in the bound workspace. Show actual checkout in Session controls. |
| Provisioning | Failure or cancellation | Before creation retain the draft. After possible creation, reconcile and show the path and outcome before retry or cleanup. A cancelled send starts no provider Turn if dispatch has not begun. |
| Bound | Restart/open | Recheck identity and resolve current Git state. If missing, moved ambiguously or substituted, show unavailable and preserve history. Never silently redirect a Turn to the Project root. |
| Bound | Delete Session | Preview affected checkout and separate removal choice. Cancel leaves both. Keeping files deletes only Session data through normal deletion. Removal rechecks eligibility and claims the checkout against concurrent launch/use. |
| Removing | Git finishes | Complete the recorded deletion. On refusal show the concrete reason and retain a recoverable Session with keep-files or retry choice. Preserve branch and other checkouts. |

## Commands and events

List checkout choices by draft folder, select by checkout identity or base branch, launch with stable request ID, inspect binding, preview deletion and confirm with a removal disposition. Events identify draft/Session, resolved path and branch, provisioning result, failure and cleanup outcome. Check a stale preview again at execution. Agent launch follows the same admission and recovery rules.

## Invariants

- Two simultaneous new requests never reuse each other's branch or path. A repeated request yields one checkout, one Session and one initial message. An occupied name cannot replace files.
- Current and reused selections leave Git topology unchanged. Separate trees have distinct working files. Sessions sharing one tree retain independent Stop and queues. Apply D-30 as amended and the overlap rules in turn-changes to the canonical working tree.
- A main checkout, another repository, a path replacement, a locked or still-used tree cannot be removed. Check saved bindings as well as active Turns, runtime attachments and background tasks. A clean status must account for ignored files before any removal that would discard them.
- Opening a picker or deleting a Session with keep-files never removes files or branches. Ordinary worktree creation needs no provider-specific capability.

## Failure modes

If the base vanishes before provisioning, retain the user's draft and ask for a valid base. If Git creation succeeds and Session persistence fails, reconcile the journal against actual registration and branch before resuming. If provider startup fails after binding, retry within the same checkout. After a crash during deletion distinguish an already removed checkout from a changed or ambiguous path. Withhold destructive retry when identity is uncertain. Never recursively delete a directory as compensation for a Git refusal.

## Existing foundation and differences from the reference

The engine's draft already reads checkout data. Branch switching claims worktree roots and refreshes affected Sessions. The checkpoint crate resolves repository identity. The real new-session screen has a branch picker and still passes `gitKnown={false}` to the workspace picker. Its existing fixture supports current/new/existing selection. Add enumeration, provisioning, durable ownership, deletion preview and real binding. Local branch creation in the current checkout is already covered by D-65.

T3 exposes setup scripts, branch synchronization and force-removal paths. G2 keeps start-time creation/reuse and user-selected removal. Automatic retention, setup-script execution and general worktree administration have no assignment here. Verify creation, reuse, dirty cleanup refusal, restart and two concurrent Sessions in a disposable repository.

## Open questions

None. The owner decided on 2026-12-06 (D-71) that the app does not restrict which worktree the user removes with a Session: an app-created or reused checkout, clean or not. Removal stays an explicit choice when deleting the Session, and the app says when uncommitted changes would be lost instead of refusing. The dirty-cleanup refusal named above no longer applies; the rest of this draft still describes the earlier, narrower proposal and is revised when [GEN-74](https://linear.app/gencberke/issue/GEN-74) starts.
