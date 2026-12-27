# History disk space

Status: agreed

[GEN-388](https://linear.app/gencberke/issue/GEN-388) extends
[durable history](durable-history.md) and the
[paged history contract](paged-history-contract.md). The owner approved
Part 1 on 2026-12-25 (shipped in `0.3.2-beta.2`, `history_space.rs`) and
Part 2 on 2026-12-26 (opt-in deletion, off by default,
`history_output_retention.rs`). Compression remains an unselected alternative.

See [research, options and measurements](../reference/history-disk-space-findings.md)
for the T3 Code comparison, observed store breakdowns, unselected compression
design and macOS benchmarks.

## Purpose

A user who works daily and deletes old Sessions should get that disk space
back, and saved command output should not take more space than it needs.
Retained text stays exact. Maintenance yields between small transactions.

Part 1 returns free space. Part 2 limits the accumulation of large successful
outputs in idle Sessions. Messages, diffs and protected output can still grow.
Deleting whole Sessions by hand or through [archive retention](session-archive.md#commands-and-events)
remains a separate choice. Both parts keep schema 17.

## Part 1: return freed space

SQLite keeps deleted pages in the file and reuses them. Returning them needs
`auto_vacuum=INCREMENTAL`, which an existing store only gains through one full
`VACUUM` (see [Part 1 options](../reference/history-disk-space-findings.md#part-1-options)).
`VACUUM INTO` plus file swap is rejected because the owner lock belongs to
the open file.

### Behavior

- **New store.** Set the mode before creating the first table.
- **Existing store.** Convert once while opening, after migrations and WAL
  setup and before any reader, search index or Turn exists. Live conversion is
  not allowed: `VACUUM` holds the store throughout and SQLite may renumber
  rowids, which message search and usage paging hold while running.
- **Space check.** `VACUUM` puts a copy in the system temporary folder and
  another in the WAL. Require 1.2 times the used size (file minus free pages)
  on each volume, or 2.4 times when they are the same one. Otherwise skip
  and check again at the next launch.
- **After conversion.** Run a truncating checkpoint. Otherwise the WAL stays as
  large as the store: SQLite reuses it but never shortens it, and Quit does not
  close the store. Opening and each worker step shorten a WAL over 16 MB first.
- **After a deletion.** Once the deletion commits, start a background worker
  if more than 1,024 pages (4 MB) are free. It takes the engine lock, frees 16
  pages, releases the lock and rests three times as long as the step took, at
  least 5 ms, until no page is free. So it uses at most a quarter of the lock on
  any disk, as T3 Code does for large backlogs. It finishes with a truncating
  checkpoint, since the file only shrinks then.
- **At launch.** Start the same worker under the same condition.
- **What stays.** Up to 4 MB of free pages wait for new history to reuse them, so
  small deletions do not shrink and regrow the file.

The worker must read `PRAGMA incremental_vacuum(N)` to its last row. In
rusqlite 0.41.1 `execute_batch` frees one page whatever `N` is, and `execute`
also returns an error. T3 Code's PR fixed the same mistake in its driver.

### Interruption and failure

| Event | Result |
| --- | --- |
| App killed during conversion | SQLite keeps the old store or finishes the new one. The next launch retries if needed |
| Disk full or an error during conversion | Keep the store as it was, record a [local error](local-error-log.md), open history normally |
| Quit or crash during the worker | Each step is its own transaction. The rest continues at the next launch |
| A step fails | Stop until the next deletion or launch. This is not a failed write: no transition was lost, so saving continues |
| A diagnostic reader stays open | The file shrinks after the reader ends. Until then the WAL grows, so stop when the WAL cannot be brought under 16 MB, and continue after the next deletion or launch |

**Downgrade.** The mode is a standard SQLite file setting and the schema stays
17. An older app opens the store and reads and writes it. It does not run the
worker, so freed pages wait for reuse or the next upgrade. The engine of v0.3.1
opened a converted 347 MB store, renamed and deleted Sessions and left it intact.

**Running Turn.** The conversion finishes before any Turn can start. The worker
shares the engine lock with streaming, so a step is the longest added wait.
Steps of 16 pages took 1.1 ms at the median and 2.4 ms at p95. The rare
40 to 60 ms steps were probably automatic WAL checkpoints, which are not
unique to this work.

**First launch.** Converting 353 MB through the engine took 1.5 to 3.8 seconds on
the test Mac. It needs 2.4 times the used size free, about 1 GB for 400 MB. The engine opens during app
setup, so this is a slower launch, once. After a crash it also delays cleanup
of leftover provider processes by the same time.

## Part 2: limit growth

The user can choose a retention period for output independently of archiving.
Both archived and unarchived Sessions qualify under the same rules.
For the T3 Code comparison and unselected alternatives (including compression),
see [history disk space findings](../reference/history-disk-space-findings.md#part-2-options).

### Delete old output

#### Setting

Settings → Archive, alongside automatic archive and retention.

- **Name:** Delete old command and tool output.
- **Description:** Messages, file changes and what each command did stay. Deleted output
  cannot be restored.
- **Values:** Off, 7, 14, 30 and 90 days. **Off by default.**
- **Turning it on** first asks for confirmation. The dialog names the amount that will be deleted now,
  using a read-only snapshot of eligible output bytes. This estimates content removed,
  not the size of the file after reclamation. Shortening the period asks again.
- **Turning it off** stops at once. It does not bring anything back.

Key: `general.deleteOutputAfterDays`, absent when Off. An unknown value never enables deletion.

#### What is deleted

The `output` text of an Item, when all of these hold:

- the Item is a finished command, tool, MCP or web search call that succeeded;
- its Session has had no activity for the chosen period, measured as
  [automatic archive](session-archive.md#states-and-transitions) measures it;
- its Session is not pinned, has no working Turn, Request, queue, live task or armed
  recovery;
- the output is over 4 KiB.

Everything else stays: messages, reasoning, plans, file changes and diffs, the command or
tool input, its description, status, exit code and duration. Failed calls keep their
output, because it explains the failure. A long Session in daily use keeps all of its output.

Measuring the Session rather than each call follows T3 Code. A user who returns to a Session
finds it whole or finds it old, never with a moving edge through the middle.

#### What the reader sees

The row looks the same. Opening it shows the command and, in place of the output, the quiet
line "Output deleted to save space". There is no Retry and no Copy output, since nothing failed and
nothing is left to copy. The provider's own dropped-bytes notice is a different fact and does not
appear with it.

#### What else reads old output

| Reader | Effect |
| --- | --- |
| Fork and resume | None. Both use the provider's own conversation, which this setting does not touch |
| A delegated task's link to its child | None. The task id is saved in the Item header when the call finishes |
| Session search and find | None. They read messages |
| Background task output | Separate table with its own bounded tail. Unchanged |
| Provider's own files | Not touched. The setting covers this app's history only |

#### How

- **Marker.** The saved work header gains an optional `outputDeletedAtMs`, and its output value
  becomes empty with a new revision, so open views and cached bodies refresh. Older apps ignore
  the field and show a call without output. The schema stays 17.
- **Worker.** One worker scans metadata outside the engine lock. Each transaction
  handles up to two Items, below the design ceiling of 16 to keep concurrent commits
  within budget. The worker rests like Part 1. It checks eligibility again inside the transaction,
  so a Session that became active keeps its remaining output. The worker publishes
  updated Item headers only after the transaction commits.
- **When.** After startup recovery, when the setting changes, and hourly while it is on.
- **Space.** Freed pages go to the Part 1 worker, which shrinks the file. Part 1 must ship first.
- **Failure.** A failed batch rolls back, records a local error and waits for the next pass.
  A kill leaves whole Items, deleted or not.

#### Acceptance

| Required before release |
| --- |
| Off, missing and unknown values delete nothing through a real launch |
| Only eligible output goes. Failed, short, recent, pinned and busy cases keep theirs, and every message and diff reads back byte for byte |
| A Session that becomes active between selection and deletion keeps its output |
| A fork and a resume of a cleaned Session still work through a scripted provider |
| Kill and full disk during a pass leave each Item whole or deleted, with a passing integrity check |
| The last stable release opens and writes a cleaned store |
| The file shrinks on disk, and commits stay under 5 ms at p95 during the pass |
| An open row changes to the deleted line without losing the reading position |
| Independent QA, since the change deletes user data on a timer |

## Invariants

- Part 1 preserves every saved value. Part 2 only empties eligible output,
  revises its descriptor and records the deletion time. IDs, ordering and receipts stay intact.
- Housekeeping never starts provider work, blocks a command for longer than one
  step or marks storage as failed.
- A store is always readable by the version that last wrote it, whatever moment
  the process stopped.
- Free disk space is checked before a conversion, never assumed.

## Platform differences

The design uses SQLite and Rust code, confining OS volume and free-space checks
to one small platform seam (`history_space_volume.rs`). The numbers
here come from one Mac. Linux shares the Unix volume checks. Test it with
the temporary folder on both the same filesystem as the store and a separate
mount, including a size-limited tmpfs. Measure Windows separately.

- `%TEMP%` can be on another drive, so the space check covers both.
- Virus scanners and slower flushes can stretch the conversion and each step.
- File truncation can fail while another process has the file open. That is
  a retry, not an error shown to the user.

## Acceptance

Tests use synthetic stores and must fail without the change.

| Part | Required before release |
| --- | --- |
| 1 | Deleting Sessions shrinks the file on disk through the real engine, and a step frees the number of pages it asked for |
| 1 | Conversion killed, out of space on either volume, and blocked by a reader: history opens unchanged each time |
| 1 | Search, usage paging and find return the same results before and after conversion |
| 1 | The last stable release opens, reads and writes a converted store |
| Both | A scripted Turn streams during the work. Added wait stays under 5 ms at p95 against the same run without it |
| Both | The above on macOS arm64, Windows x64 and Linux x86_64, with conversion time for a 400 MB synthetic store on each |

**Independent QA** is required for each part, because both rewrite the only
copy of a user's history. The evaluator must not have written the change. They
kill the assembled app at points of their choice, fill the disk, downgrade
and compare exported text before and after. Follow the release rule for a
[store migration](../workflows/release.md#verify-each-package). No live
provider quota is needed.

If converting 400 MB takes more than 10 seconds on any target, stop and
bring back a launch message design before release.

## Remaining platform measurements

Windows conversion time, step time and the space check on two drives are
due before the next Windows release. Check output cleanup on Windows too.
