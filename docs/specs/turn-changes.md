# Changed files per Turn

Status: agreed

[D-109](../decisions.md#d-109-edits-fold-in-the-chat-and-files-shows-uncommitted-work)
retires this in the native app. This describes the Tauri app.

Source: [GEN-251](https://linear.app/gencberke/issue/GEN-251),
[consolidation, part 4](../archive/pre-m2-chat-runtime-panel-2026-12-07.md#parts),
[D-8](../decisions.md#d-8-sessions-can-run-without-git),
[D-50](../decisions.md#d-50-t3-code-is-the-default-for-unspecified-behavior),
[D-62](../decisions.md#d-62-daily-one-session-work-is-consolidated-before-m2),
and the 2026-11-24 shared-folder decision
([GEN-257](https://linear.app/gencberke/issue/GEN-257), D-30 and D-64).
[D-109](../decisions.md#d-109-edits-fold-in-the-chat-and-files-shows-uncommitted-work)
retired the line of changed files under a reply.

Upstream reference (read-only): T3 Code at
`bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`. The paths and observed behavior
are listed under [Differences from the reference](#differences-from-the-reference).

## Purpose

Measure the net file changes between a Turn's workspace checkpoints, and name the
documents, pictures and recordings that it left. Those stand as cards under the
reply. Edits themselves show in the chat, in the run of the call that made them
([below](#edits-in-the-chat)), and uncommitted work shows in
[Files](workspace-changes.md). A checkpoint comparison describes the workspace
during the Turn and cannot establish who made an individual edit.

Historical patch browsing, inline file expansion from the older
`TurnChangesCard` (retired, D-75), Git initialization, and Turn revert or restore are outside
this scope.

## Entities

| Entity | Ownership and fields |
| --- | --- |
| Capture window | Engine-owned, identified by Session, Turn, runtime generation and canonical working-tree root. Holds the before checkpoint, terminal boundary and any overlap or capture failure. Checkpoints are temporary inputs to the summary. |
| Turn changes | Optional durable outcome on the Turn header, projected by `TurnOverview` and the live Turn update. Outcomes are pending post-capture, measured, unavailable, or ambiguous. A measured result has a file count, total text additions and deletions, a change kind (all added, all deleted, or edited), and a workspace-relative path only for one file. A measured count of zero has zero line totals and no kind or path. Unavailable records a reason, including missing baseline, non-Git, unsupported workspace, capture failure, lost boundary, background work or a branch switch in the worktree while the Turn's window was open. Ambiguous carries no counts or path. |
| Legacy Turn | An absent field means no measurement was recorded. Older rows load as saved, with no historical recapture or implied zero. |

The result is bounded independently of the number of changed files. Persist the
summary with the Turn and carry it through the [durable history](durable-history.md)
and [paged history](paged-history-contract.md) paths. A history read requires
only saved metadata. It works after workspace removal or later edits.

## States and transitions

### Capture boundaries

| Trigger | Required transition |
| --- | --- |
| Send or queue admission actually starts a Turn | Register its capture window at durable admission. Take a fresh before checkpoint before dispatching provider work, including a warm follow-up, queue drain or restart continuation. A queued entry has no window until admitted. Steering stays in the current window. If [Claude starts a late steer](session-continuation.md#steer-an-active-turn) on its own, keep tracking the continuous writer for overlap. The first Turn lacks a reliable end and the second lacks a baseline. Never attribute their combined diff to either Turn. After a failed or expired before attempt, dispatch normally if the Turn is still eligible. |
| Provider-origin Turn | Use the same registration and checkpoints before an app-dispatched continuation (for example, a queued Codex continuation). Register an autonomous continuation at the earliest confirmed start signal. If provider work can already have run before that signal, record missing baseline and omit totals. A task exit, prior Turn checkpoint or first observed Item cannot supply a before checkpoint in that case. The Turn still participates in overlap tracking. |
| Completed, failed, or interrupted provider work | Close provider execution at the authoritative terminal event, after the provider has stopped work for that Turn. Save the terminal outcome and timestamp without waiting for Git. At that boundary request the after capture immediately if the before checkpoint is valid and the window is still eligible. Keep the result pending until the bounded attempt finishes. An interrupt request alone leaves work in the window. |
| Dispatch or runtime failure, forced interrupt, delete or Quit | Use an after checkpoint only if a before checkpoint exists and cessation of the Turn's work is confirmed at the live terminal boundary. If the app settles before cessation can be confirmed, record an unavailable boundary and discard the attempt. Shutdown and deletion can cancel capture immediately. |
| Startup recovery | Mark an unfinished Turn interrupted and its measurement unavailable in the recovery transaction. Resolve any saved pending post-capture result as unavailable as well. Reaping the old runtime after startup cannot recover the original terminal boundary. Previously measured Turns retain their saved summary. |

Run checkpoint I/O outside the engine state lock. Capture deadlines include
waiting for a worker. A before attempt may defer dispatch only within its
budget. After capture and diff never hold settlement, queue drain, Stop, or
another Session's admission. When the after checkpoint is sealed, comparison
can proceed against the immutable trees. Commit the result before publishing
the Turn update. Match the Turn, runtime generation and capture attempt on
completion. Discard late, duplicate or superseded work.

### Workspace comparison

- Use the existing [Git capture](git-capture.md) tree and filesystem rules
  from `bytebite-code-checkpoint`. Both captures must bind the same workspace and
  repository identity. Represent materialized tracked and nonignored untracked
  files with standard Git excludes, including staged paths at their current
  working-tree content. Preserve executable mode and record symlinks without
  following them. A staged/index-only change or identical edit and undo has no
  net file change. An unborn Git repository can capture both trees, including
  an empty baseline. Check Git eligibility again on every new Turn. If the
  folder first becomes a repository during a Turn without a Git baseline,
  tracking begins with a later Turn.
- A non-Git folder is unavailable under D-8. A nested workspace that the
  capture library cannot scope is unavailable. Never widen its checkpoint to
  a parent folder. Unmerged indexes, unsupported or replaced repository
  identities, selected submodules or nested repositories, unreadable entries,
  and detected mutation during capture use the library's failure rules.
- Compare the two trees with bounded Git path/status and line statistics,
  including whitespace changes. Count each changed path once; a new path is
  added, an absent path deleted, and a changed existing path edited. Follow
  the capture library's no-rename comparison, so a rename is one deletion
  and one addition. Binary files and mode-only changes count as changed
  paths and contribute zero text lines. Git renders symlink target text as
  link content. A tracked file replaced by a directory is that file's
  deletion plus additions for the directory's files. Preserve literal path
  spelling. If a single path cannot be
  represented faithfully or complete statistics cannot be read, omit the
  measurement.
- When both endpoints have different valid HEAD commits, follow the
  reference's path-level import filter. Keep changed paths that differ
  between either endpoint tree and its HEAD, occur in commits dropped from
  the starting HEAD, or occur in commits newly reachable from the ending
  HEAD whose commit time is at or after the before capture. Git records
  whole seconds, so compare at that resolution: a commit in the same second
  as the before capture is kept. For merges use
  the remerge diff for that commit-path evidence. This keeps locally edited
  or committed paths while suppressing clean imports. Use full tree
  statistics for retained paths. With an unchanged or unborn HEAD use the
  direct comparison. A failed required import check makes the result
  unavailable.
- Bound the whole operation, including traversal, bytes read, scratch
  storage, child process output, and concurrent capture workers. Enforce
  limits while reading and producing output. Exhaustion omits the whole
  measurement and cancels and reaps its outstanding work. Use temporary
  checkpoint trees and reclaim their scratch resources on completion,
  cancellation, and next startup after process loss. Per-Turn summaries
  require no retained checkpoint refs or patches. Validate the implementation
  budgets against normal workspaces and an oversized workspace before
  connecting the real UI.

### Shared working trees and background work

Register and close windows in the same serialized engine transitions as
admission and terminal observations. Key by canonical Git worktree root
(or canonical workspace directory when no Git worktree is available), across
Sessions, providers and runtime processes. Folder aliases use the same key.
Distinct linked worktrees use distinct keys, even with a common Git directory.
While a window's Git root is unknown (discovery pending or failed, or no Git),
it intersects any window whose workspace or root contains or lies within its
workspace.
Keep the window registered from admission through confirmed cessation and,
if requested, until the after snapshot seals or is abandoned. Failure or
ineligibility of the before capture does not unregister an active Turn. A
confirmed provider run whose terminal boundary is still unknown remains a
possible writer until cessation, even if its Turn already shows an
interruption. At any intersection mark every intersecting Turn ambiguous,
including one whose measurement is already unavailable. Ambiguity is sticky.
If a subsequent confirmed provider event establishes that a continuation
already overlapped a closed window, invalidate its saved summary as ambiguous
through the same Turn update. Never reopen a window or recompute its diff
from the current workspace. Adjacent windows that share no time can measure
independently. A Turn with an omitted result still participates while it can
affect another window. Never block shared-folder admission to preserve a diff.

A background task belongs to its originating Turn for display and may keep
running after that Turn settles. Its confirmed edits before the terminal
boundary are eligible in the originating Turn's net comparison. If a known
task remains a possible writer between the terminal event and the after
snapshot sealing, the boundary cannot be isolated. Record the measurement as
unavailable because of background work. An older known task active at any point
in a later window can explain its diff independently of that Turn. Omit the
later measurement when the older task could have written in that window.
Treat a live task as a possible writer unless its inability to write there is
established. This does not stop or wait for the task. Changes reflects writes
made while no Turn is active. If they finish before a later Turn starts, those
edits are already in its baseline. Task events alone never append to the
originating Turn's measurement.

Other processes can edit during either capture and between them. A detected
inconsistent capture fails. An undetected external edit can be part of the
net workspace observation. The captures do not provide an atomic filesystem
snapshot or a provenance record.

## Commands and events

No new user command is needed to compute a measurement. Read it with the
existing Turn overview and publish a standard Turn update when a pending
measurement resolves or proven overlap invalidates a result. On repeat
delivery, reconcile by Turn identity without duplicating rows or moving the
reader's anchor.

The cards are the only reader of a measurement. Its counts, verb and path stay in
the saved record and no surface shows them.

Documents, pictures and recordings that the Turn added or changed are named one
by one (owner, 2026-12-26): a card each below the reply, with the name, type and
size it had when the Turn ended. A card opens the file where the conversation's
file links go. Four show at first and “Show all N files” reveals the rest. The
comparison names at most 24 files and 4 KiB of paths. Markdown, deleted files,
symlinks and files past the limit get no card, and neither do ignored files and
folders without Git. Older records name no files. A side chat shows none.

In the native app ([D-114](../decisions.md#d-114-a-turn-ends-with-its-files-and-streamed-text-has-a-soft-edge))
the closing links of a settled reply name the files first, also ignored ones and
those of a folder without Git, and the cards take the place of those links. A
measured file follows unless the reply links or shows it. A link inside the reply
stays a link, and an archive keeps all of them.

- A row holds three cards, or two in a narrow pane. “Show N more” reveals the rest.
- Only the first twelve cards of a Turn can preview the current file. Audio and
  video count toward the twelve. A video shows a play mark and starts no player.
  Later cards keep their icon, name, type and any recorded size. Moving the pointer
  over a card never loads a preview or opens a file.
- The conversation reads visible previews one at a time and keeps at most twelve,
  preserving those still in view. A preview shows the first page, slide, rows,
  lines or picture and reports a changed size or a missing file.
- A press opens it over the window without the side panel. A user whose file links open
  in the editor gets the editor.

## Edits in the chat

A file edit is a call like any other and folds into the run around it.

- The run's sentence names the edits first: one file by name, more by number. A
  created file counts as edited. The heading ends with the line counts of its
  edits.
- An open run has a line per edited file with its folder and counts. It opens to
  that call's own changed lines, which scroll in a box of their own, with **Copy
  changed lines** and **Open in Files**.
- The counts come with the saved call, from what the provider reported. An edit
  without them shows none, never a zero.
- These are the lines of that call as it happened. What the file is now shows in
  Files.

## Invariants

- A published count comes from two accepted checkpoints of the same Turn
  and workspace, with a completely measured comparison.
- Every Turn in a known shared-worktree overlap omits totals, independent of
  which Turn starts or ends first. An unrelated worktree is unaffected.
- Missing results and measured zero remain distinct in saved data. Restore
  and paging never revisit Git to fill a history row.
- Capture has no effect on user files, branch, HEAD, or the real index. It
  does not change Turn outcome or duration, task lifetime, or shared Changes.
- Tool receipts, provider diff events and task output cannot stand in for
  either workspace checkpoint.

## Failure modes

Capture, comparison, cancellation, timeout, resource limits, and stale
identities produce an omitted result. Ambiguity takes precedence when
overlap is known. Never publish partial or guessed totals. Capture failures
can use existing local diagnostics. A SQLite write failure follows
[durable history](durable-history.md#transactions-and-recovery) and
withholds the uncommitted measurement. An unavailable result puts no
additional notice in the timeline and does not affect Files.

## Differences from the reference

| Observed in pinned T3 Code | ByteBite Code |
| --- | --- |
| `apps/server/src/orchestration-v2/RunExecutionService.ts` attempts a baseline before dispatch. `CheckpointService.ts` reuses an existing ref for the previous ordinal. `CheckpointCaptureService.ts` finalizes waiting runs and can capture stopped runs. Its missing-baseline path materializes a baseline during finalization. | Capture immediately before each eligible Turn. Between-Turn edits belong in that Turn's baseline. An absent pre-work checkpoint or lost after boundary omits the measurement. Save settlement independently of capture. |
| `apps/server/src/vcs/GitVcsDriver.ts` captures using a temporary index and synthetic commit refs. `CheckpointService.ts` compares with bounded `numstat`, filters clean Git imports by path, and emits modified-file records. `apps/server/src/checkpointing/Diffs.ts` parses binary counts as zero and supports the rename record format. | Reuse the local tree capture rules, bounded Git statistics, and import semantics. Keep only the summary and use the local path-based comparison and added/deleted kinds for the approved wording. |
| The reference skips side-chat capture on a shared tree. It offers checkpoint diff browsing in `apps/web/src/components/DiffPanel.tsx` and retains refs for rollback. | Apply GEN-257 to all overlapping Turns on that worktree and decline measurements with known unfenced background work. Temporary trees suffice for this feature. |

## Implementation slices and checks

1. **Checkpoint comparison.** Add a bounded, summary-only path over the
   existing capture mechanics. Test with disposable Git worktrees for a dirty
   baseline, unborn HEAD, index-only changes, ignores, text, binary, rename,
   modes, imported commits, empty results, an unsupported workspace, and
   timeout or budget exhaustion with cleanup. Verify the user's index, HEAD
   and files remain intact.
2. **Engine and history.** Integrate user and provider admission, terminal
   events, Quit and startup recovery. Test both overlap finish orders,
   folder aliases and separate worktrees, a next Turn admitted during after
   capture, a queued continuation and an already-running continuation,
   known background writers, capture failure, and restart with measured,
   pending and legacy rows. Check live updates and a cold history page. Run
   focused engine and contract tests, `pnpm contracts:check` and applicable
   quick checks.
3. **Cards and edits.** In the assembled app verify the cards, a run with
   edits closed and open, keyboard use, Find inside an edit, missing counts and
   a kept reading position, in light and dark.

## Open questions

None. Implementation budgets and the providers' ability to supply a timely
continuation boundary are verification items. Missing boundaries already
have a defined result.

## Acceptance

Compare pre-existing edits with a change made during a Turn. Check a failed capture separately so missing evidence cannot be presented as a verified clean diff.
