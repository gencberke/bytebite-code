# Archive and restore Sessions

Status: draft, engine implemented. The engine, store, host commands and the
renderer seam are built and tested; the visible parts (Session menu action,
Settings row, archived list) are not built yet.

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
| Busy or actionable | Manual action or inactivity scan | Explain the blocker for manual actions and skip automatic archive. Do not interrupt a Turn, Request, live task, accepted queue or armed recovery. |
| Archived | Open archive list | Show title, Project and archive time, newest archived first. History remains readable. Restore before sending. |
| Archived | Restore | Clear archive state and reset the inactivity anchor. Return the original Session to both sidebar projections. Resuming a provider remains an explicit subsequent action. |
| Pending action | Dismiss menu or abandon action before submission | Leave membership and selection intact. |

Blockers, in the order they are checked, with the refusal the user reads:

| Blocker | Refusal |
| --- | --- |
| Pending Request | This Session is waiting for your answer. Answer it, then archive. |
| Working or stopping Turn | This Session has a working Turn. Stop it or wait for it to finish, then archive. |
| Live background task (or one whose result is still being delivered) | This Session has background tasks running. Stop them or wait for them to finish, then archive. |
| Queued messages, paused or not | This Session has queued messages. Send or remove them, then archive. |
| Automatic continuation counting down or being prepared | This Session is about to continue its interrupted Turn. Cancel the continuation, then archive. |
| Deletion in progress | This Session is being deleted. |

## Commands and events

Commands (through `dispatch`, each with a command id and a saved receipt):
`ArchiveSession(session)`, `RestoreSession(session)` and
`SetInactivityArchive(days or none)`. A generic `SaveSetting` of the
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

## Invariants

Archive and restore are idempotent across restart. Preserve Project, pin, provider continuation, messages, attachments and workspace files. A race with Send commits either work on a visible Session or archive with Send refused: a Send that was checking its provider while the archive committed is refused when it revalidates. No intermediate state accepts hidden work.

## Failure modes

A failed write leaves the previous membership visible and retryable. A failed quiet-runtime release stays tracked for cleanup. A missed sweep catches up after startup using current policy. A restore cannot immediately archive again on yesterday's activity.

## Differences from the reference

T3 distinguishes automatic settlement from an explicit archive. GEN-45 requires automatic archive. PR merge triggers, retention and deletion are deferred. T3 sweeps every minute; Sphyrna sweeps at the next due time and at least hourly.

Adopted from T3 Code (D-50): the 1-to-90-day range, skipping pinned Sessions
and Sessions with a pending Request, active run, live background work or
queued Turn start, and the strict "longer than the period" comparison.

## Verification

Engine tests in `crates/sphyrna-engine/src/session_archive_tests.rs` cover
durable, idempotent archive and restore across restart, the blocker refusals,
the inactivity sweep skipping pinned and busy Sessions, restore resetting the
anchor, catch-up at startup, archive at the due time, list paging and order,
and schema 11 migration. `tests/admission_races.rs` covers the Send race and
`tests/app/session-archive-source.test.mjs` the renderer seam. The live
background-task and armed-continuation blockers have no dedicated test; native
behavior is not verified.

## Open questions

Which initial policy and restore entry should ship? Recommend Off, with seven days prefilled on enable, and an Archived Sessions entry in General Settings. It makes automatic hiding opt-in and gives restore a stable home. Off is proposed, built as the default; the prefill and the entry point are still proposals for the UI.
