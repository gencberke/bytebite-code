# Archive and restore Sessions

Status: draft, connected in the app; owner review pending. The engine, store,
host commands, renderer source and the visible parts (Session menu action,
automatic archive rows, archived list, restore before sending) are built and
verified over the scripted engine and native WebKit (`m2-parity`); owner review
and design approval are pending.

Upstream reference (read-only): T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, `apps/server/src/orchestration-v2/ThreadSettlementService.ts`, `packages/contracts/src/settings.ts`.

## Purpose

GEN-77 / GEN-45 (O20) removes inactive Sessions from ordinary lists and lets the user restore their history. The Session menu has an optional Archive action in its fixture. The existing engine organization and durable history provide identity and storage. Archive needs its own persisted state, query and restore entry.

## Entities

Each Session has an optional archive (archive time and reason, manual or
inactivity) and a last restore time. They are part of the saved Session
summary; schema 12 marks stores that may hold them, and Sessions saved before
it migrate as unarchived. One global setting,
`general.archiveAfterInactiveDays`, holds a whole number of days from 1 to 90;
no value means Off, the default. Work eligibility and visibility use the same
committed archive state.

## States and transitions

| Current state | Trigger | Result |
| --- | --- | --- |
| Unarchived | Archive from Session menu | Recheck eligibility, record archive and remove from active lists. A pinned Session may still be archived manually and keeps its pin. If selected, navigate to an available Session or the existing empty state. |
| Unarchived | Inactivity exceeds configured interval | Skip pinned Sessions, as upstream does. Use the same guarded operation. Measure from the latest user message, Turn request/start/settlement or restore, falling back to creation. Archive once more than the period's 24-hour days have passed, as upstream compares. |
| Busy or actionable | Manual action or inactivity scan | Explain the blocker for manual actions and skip automatic archive. Archive applies only to a Session that is not working (owner, 2026-12-07): it never interrupts a Turn, Request, subagent, live task, accepted queue or armed recovery (an interrupted Turn's countdown or a usage-limit resume). |
| Archived | Open archive list | Show title, Project and archive time, newest archived first. History remains readable. Restore before sending. |
| Archived | Restore | Clear archive state and reset the inactivity anchor. Return the original Session to both sidebar projections. Resuming a provider remains an explicit subsequent action. |
| Pending action | Dismiss menu or abandon action before submission | Leave membership and selection intact. |

Blockers, in the order they are checked, with the refusal the user reads:

| Blocker | Refusal |
| --- | --- |
| Pending Request | This Session is waiting for your answer. Answer it, then archive. |
| Working or stopping Turn | This Session has a working Turn. Stop it or wait for it to finish, then archive. |
| A provider's own subagent still running after its Turn ([provider subagents](provider-subagents.md)); one waiting on a Request is refused as a pending Request | This Session has a subagent running. Wait for it to finish, then archive. |
| Delegated tasks running ([session delegation](session-delegation.md#stop-quit-restart-archive-and-delete)) | This Session has a delegated task running: `<title>`. Archive it when the task ends, or stop it and archive. (several: "delegated tasks running", named) |
| Live background task (or one whose result is still being delivered) | This Session has background tasks running. Stop them or wait for them to finish, then archive. |
| Queued messages, paused or not | This Session has queued messages. Send or remove them, then archive. |
| Automatic continuation counting down or being prepared | This Session is about to continue its interrupted Turn. Cancel the continuation, then archive. |
| Usage-limit resume armed ([limit recovery](limit-recovery.md)); an archived Session never wakes, so archive would drop it | This Session will resume when its usage limit resets. Cancel the resume, then archive. |
| Deletion in progress | This Session is being deleted. |
| Startup cleanup of a worktree launch cut off by restart ([session worktrees](session-worktrees.md)) | This Session is still cleaning up its worktree. Try again in a moment. |

## Commands and events

Commands (through `dispatch`, each with a command id and a saved receipt):
`ArchiveSession(session)`, `RestoreSession(session)` and
`SetInactivityArchive(days or none)`. A Session that runs delegated tasks
has its own blocker, typed on the receipt as `archiveBlocker`, and its own
commands, `ArchiveWithDelegatedTasks` and `CancelArchiveWait`, with a
dialog in place of the refusal notice
([session delegation](session-delegation.md#stop-quit-restart-archive-and-delete)). A generic `SaveSetting` of the
inactivity key gets the same 1-to-90 validation. Archiving an archived Session
and restoring an active one are accepted without a change.

The host read `read_archived_sessions(query)` returns archived Sessions,
newest archived first, with title, Project id and current name, workspace,
archive time and reason. Pages default to 50 rows (at most 200) and continue
from the previous page's opaque cursor; an unknown cursor is refused.

Membership changes publish only after the durable commit. A committed archive
publishes `sessionArchived(sessionId)`; the active Session list, its
background-task and continuation lists and every later summary event leave the
Session out. A restore publishes `sessionChanged` with the unarchived summary.

The sweep runs once startup recovery has settled and continuations are armed,
when the period changes, after a restore, and at the next due time. While the
period is on it also checks again at least hourly, so a due Session that still
had work, or one unpinned since, is not missed. After an archive commits, the
engine cancels a pending title job, removes any continuation offer, clears the
engine's selection of it and closes its quiet provider runtime through the
existing release path.

Sending to an archived Session is refused with "This Session is archived.
Restore it before sending." (also for Queue, Steer, Resume queue and Continue);
other changes to it are refused with "This Session is archived. Restore it
first." Selecting, reading history, deleting, archiving and restoring stay
available.

## UI

- **Session menu.** Archive sits in its own group before Delete in the row's
  and the card's right-click menu, their "···" menu and the tab's menu. On
  success the Session leaves both sidebar views; if it was open, the window
  moves to the New session draft, as on delete, and keeps the Session's
  composer draft for a restore. A reconnect can miss the archive event.
  A Session absent from the refreshed active list also leaves the window,
  but its draft is removed only on confirmed deletion. If the control read
  fails for another reason the draft survives. Focus that fell to the page moves to the row
  that took its place, else the one before. A refusal reads the engine's
  reason where other sidebar action failures show (the open Session's or New
  session's notice, or Settings'); nothing is interrupted. Dismissing the menu
  changes nothing.
- **Settings → General → Archive.** A switch, Off by default; turning it on
  saves seven days. While on, an "Archive after" field takes whole days from 1
  to 90 and saves on Enter or blur; other input is not saved and the row says
  why; Escape puts back the saved value. A refused save shows the saved period
  again and says so where preference failures show.
- **Settings → General → Archived sessions.** Title, Project ("Without a
  project" when none) and local archive date and time, newest archived first;
  50 rows per read with Show more. Each row has Open and Restore. Loading,
  empty, failed read with Retry and a failed Restore (reason on its row) are
  separate states. The list follows `sessionArchived`, restore and delete
  events while shown; a newly archived Session rereads the rows shown so far.
  A restored row hands focus to the next row's Restore.
- **Reading an archived Session.** Open closes Settings and selects the
  Session: its history and tab title show, it stays out of the sidebar, and
  the composer is read-only with "This session is archived. Restore it before
  sending." and a Restore action. A later `sessionArchived` for it (such as
  being marked read) keeps it open. Reconnecting during or after a refused
  selection keeps the accepted archive open. Archiving also cancels an
  ordinary pending selection, including one queued behind a delayed receipt.
  This applies when a reconnect reveals that the Session left the active
  list, even if its archive event was missed. A new Session still awaiting
  its first listing and an explicit Open from the archive remain eligible.
  When the current read confirms a missing Session, the window closes it
  and forgets its draft. A temporary read failure does neither. After
  Restore it is back in both sidebar views and takes messages.

Pending composites, not yet approved: `session-list/session-archive`
(`menuWithArchive`, `archiveRefused`, `restoreBeforeSending`) and
`settings/session-archive-settings` (`archiveOff`, `archiveOn`,
`archiveDaysInvalid`, `archiveSaveFailed`, `listLoading`, `listEmpty`,
`listReadFailed`, `listMore`, `restoreStates`).

## Invariants

Archive and restore are idempotent across restart. Preserve Project, pin, provider continuation, messages, attachments and workspace files. A race with Send commits either work on a visible Session or archive with Send refused: a Send that was checking its provider while the archive committed is refused when it revalidates. No intermediate state accepts hidden work. Archive asks nothing of the provider beyond closing its quiet runtime, so it holds for every provider, OpenCode included (GEN-302 slice 8).

## Failure modes

A failed write leaves the previous membership visible and retryable. A failed quiet-runtime release stays tracked for cleanup. A missed sweep catches up after startup using current policy. A restore cannot immediately archive again on yesterday's activity.

## Differences from the reference

T3 distinguishes automatic settlement from an explicit archive. GEN-45 requires automatic archive. PR merge triggers, retention and deletion are deferred. T3 sweeps every minute; Sphyrna sweeps at the next due time and at least hourly.

Adopted from T3 Code (D-50): the 1-to-90-day range, skipping pinned Sessions
and Sessions with a pending Request, active run, live background work or
queued Turn start, and the strict "longer than the period" comparison.

## Verification

Engine tests in `crates/sphyrna-engine/src/session_archive_tests.rs` cover
durable, idempotent archive and restore across restart (archiving an
archived Session keeps it selected for reading), the blocker refusals in their
order (deletion last), including a live background task, an armed
automatic continuation and an armed usage-limit resume that the sweep also
skips, the inactivity sweep skipping pinned and busy Sessions, restore resetting the
anchor, catch-up at startup, archive at the due time, list paging and order,
and schema 11 migration. `subagents_tests.rs` covers a background subagent
refusing archive until it ends. `tests/admission_races.rs` covers the Send race and
`tests/app/session-archive-source.test.mjs` the renderer seam.
`apps/desktop/tests/session-archive.test.tsx` drives the real Session screen
over the scripted engine: archive from the menu (dismiss, refusal, selected
and pinned Session, both sidebar views), the archived list (order, paging,
Restore, refused Restore, live changes, failed read and Retry, empty), the
automatic archive setting (default, prefill, bounds, refused save, Off),
reading an archived Session until Restore, and preserving its side panel across
archive and restore while deleting prunes it. Native behavior and fixture pairs
are verified by `m2-parity`; owner acceptance is pending.

## Open questions

Which initial policy and restore entry should ship? Off by default, seven
days prefilled when turned on, and the Archived sessions list in Settings →
General: proposed, built as the default. It makes automatic hiding opt-in and
gives restore a stable home.

Opening an archived Session to read and the Open action on its row are a
proposal beyond T3 Code, whose archived list offers only Unarchive and Delete:
proposed, built as the default. Deleting from the archived list is not built.
