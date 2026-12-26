# History disk space

Status: draft

Proposal for [GEN-388](https://linear.app/gencberke/issue/GEN-388). It extends
[durable history](durable-history.md) and leaves the
[paged history contract](paged-history-contract.md) unchanged. The two parts
can be approved separately. The owner approved Part 1 on 2026-12-25. Its code
is `history_space.rs`. Part 2 has a proposed design and is open.

Sources: the engine at `c367f67e` (`history_store.rs`, `history_index.rs`,
`history_read.rs`, `history_canonical.rs`), T3 Code
[#54684](https://github.com/pingdotgg/t3code/pull/54684) and the
later storage changes listed under [Part 2](#what-t3-code-chose), and the
[measurements](#measurements) below.

## Purpose

A user who works daily and deletes old Sessions should get that disk space
back, and saved command output should not take more space than it needs.
History stays exact, and the running Turn does not wait for housekeeping.

One observed store grew from 60 MB to 402 MB in nine days. Text bodies are about
255 MB of it: 103 MB command output, 90 MB tool output, the rest messages and
diffs. At 423 MB the file holds 268 MB of text bodies, 65 MB of Item rows (mostly
work headers with their previews), 37 MB of text rows (19 MB of it previews) and
about 45 MB of indexes. No page is free, and no Session is archived. Reads and
commits are already fast, so the goal is disk space, not speed.

Neither part limits growth by itself. Only deleting Sessions does, by hand or
through [archive retention](session-archive.md#commands-and-events), which is off by default.

| | Part 1: return freed space | Compressing old output, one Part 2 option |
| --- | --- | --- |
| User gets | Deleting Sessions shrinks the file | Same history in less space |
| Estimate for the 402 MB store | Whatever is free now, then every later deletion | About 100 MB once, and about a quarter less growth |
| Schema version | Stays 17 | Becomes 18 |
| Older app can open the store | Yes | No, unless it already ships the reader |
| Depends on the other | No | Needs Part 1 to shrink the file. Alone it only makes room for new history |

## Part 1: return freed space

### Choice

SQLite keeps deleted pages in the file and reuses them. Returning them needs
`auto_vacuum=INCREMENTAL`, which an existing store only gains through one full
`VACUUM`. Today `auto_vacuum` is 0, where `incremental_vacuum` does nothing.

| Option | Result | Cost |
| --- | --- | --- |
| Do nothing | New history reuses the space. The file never shrinks | None |
| `VACUUM` once | Shrinks once. Later deletions have the same problem | About 8.5 ms per MB, with the store locked. Extra disk up to 2.1 times the file |
| **Incremental (recommended)** | Every later deletion shrinks the file in small steps | The same `VACUUM` once for an existing store, none for a new one. Then about 1 ms per step |

Writing a new file with `VACUUM INTO` and swapping it in is rejected. The
owner lock belongs to the open file, and a swap would add a moment where
neither file is clearly the history. `VACUUM` rewrites the same file.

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

Part 1 returns space only when Sessions are deleted. Something else has to stop a
history from growing with daily use. This is open and needs the owner.

### What T3 Code chose

T3 Code met the same problem at a larger size and changed course in December 2026:

| Change | State | Lesson here |
| --- | --- | --- |
| [#55332](https://github.com/pingdotgg/t3code/pull/55332), [#55421](https://github.com/pingdotgg/t3code/pull/55421): compress saved output | Closed unmerged | Saved a third, but added read cost and a format older versions refuse |
| [#63120](https://github.com/pingdotgg/t3code/pull/63120): delete old tool output, an opt-in setting | Merged | Output older than three days was never opened on 19 machines over six days |
| #63120 also stores at most 131,072 characters of each new tool text, for everyone | Merged | Here the same limit would save about 41 of 209 MB, and lose exact text |
| [#64302](https://github.com/pingdotgg/t3code/pull/64302): rest in proportion to each step, stop at a log limit | Merged | Both are in Part 1 |
| [#63046](https://github.com/pingdotgg/t3code/pull/63046): keep a reserve of free pages | Open | Part 1 keeps 4 MB |

### Options

| Option | Effect on the observed store | Cost |
| --- | --- | --- |
| **Delete old command and tool output, an opt-in setting (recommended)** | Bounds growth: only recent output stays. At the observed 17 MB of output a day, 30 days hold about 520 MB, 14 days about 240 MB | Deleted output cannot be shown again. Messages, diffs and titles stay. No new format |
| Compress old output | About 100 MB once and a quarter less growth, still unbounded | Older versions cannot open the history. Design below |
| Store at most 128 KB per output | About a fifth less output | Loses the middle of long output for everyone |
| Existing [archive retention](session-archive.md#commands-and-events) | Bounds growth by deleting whole Sessions | Off by default, and it deletes the conversation too |

### Proposed design: delete old output

Proposed on 2026-12-25 and not built. The owner decides the questions at the end.

#### What the observed store holds

210 MB of output in 21,723 texts, over eleven days of use:

| Output size | Texts | Total |
| --- | --- | --- |
| Under 4 KiB | 11,529 | 17 MB |
| 4 to 16 KiB | 8,041 | 68 MB |
| 16 to 128 KiB | 1,939 | 57 MB |
| Over 128 KiB | 214 | 69 MB |

Keeping short output costs little: texts under 4 KiB are half of all texts and a
twelfth of the bytes. Saved images are not a cause, at about 0.5 MB.

#### Setting

Settings, on the page that holds automatic archive and retention, because all three
remove saved history after a time.

- **Name:** Delete old command and tool output.
- **Description:** Messages, file changes and what each command did stay. Deleted output
  cannot be restored.
- **Values:** Off, 7, 14, 30 and 90 days. **Off by default.**
- **Turning it on** first asks for confirmation. The dialog names the amount that will be deleted now,
  such as "This deletes 120 MB of output older than 30 days." Shortening the period asks again.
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
- **Worker.** One owner in the engine, paced like Part 1: up to 16 Items per transaction,
  then a rest of three times the step. It checks eligibility again inside the transaction,
  so a Session that became active keeps its output.
- **When.** After startup recovery, when the setting changes, and hourly while it is on.
- **Space.** Freed pages go to the Part 1 worker, which shrinks the file. Part 1 must ship first.
- **Failure.** A failed batch rolls back, records a local error and waits for the next pass.
  A kill leaves whole Items, deleted or not.

#### Expected result

At the observed 17 MB a day, 30 days settle near 520 MB of output, 14 days near 240 MB. These are
upper estimates for a user who finishes Sessions, and a lower bound for one who keeps
the same Sessions active for weeks.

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

### Alternative: compress old output

#### Behavior

- **What.** Only the `output` text of a completed command or tool Item, once
  its Turn has been settled for 24 hours. Messages, reasoning, titles, paths and
  diffs stay as they are.
- **How.** Bodies are already saved in parts of at most 64 KiB. Compress each
  part alone with fast zlib and store it as a BLOB in the same `content`
  column, where plain parts are TEXT. The value's type tells them apart. Keep a
  part plain if it is under 1 KiB or would shrink by less than 10%.
- **Codec.** `flate2` with its Rust backend is already in the lockfile, behaves
  the same across desktop targets and checks an Adler-32 sum on read.
- **When.** A background worker handles 16 parts per transaction with the same
  pauses as Part 1. It compresses, decompresses and compares each part before
  replacing it. New output is still saved plain, so commits do not change.
- **Progress.** Schema 18 adds a `packed` flag to `paging_texts` and a partial
  index over unpacked output. Rewriting a body clears its flag.

#### What stays the same

- **Exact text and Copy.** Reads return the original bytes. Byte length,
  preview, text id and revision describe the uncompressed text and do not change,
  so open views, cursors and cached bodies remain valid.
- **Paging.** `start_byte` still counts uncompressed bytes. A window touches at
  most three parts, as today, and unpacks only those.
- **Search.** Session search and find read message text, not output, so they
  never meet a compressed part.
- **Agent tools.** The SQL that reads `content` directly in `agent_calls.rs` and
  `delegated_tasks.rs` selects message text only. This is why messages are
  excluded.

Three readers need one shared decoder: `read_text`, the canonical `text` reader
and `text_matches`. It refuses output above 64 KiB, a wrong length, a failed
checksum or invalid UTF-8 with today's storage error for that body. The rest of
the Session stays readable.

#### Interruption and failure

| Event | Result |
| --- | --- |
| App killed during the schema step | One transaction. The store stays at 17 or is complete at 18 |
| App killed while compressing | Finished batches stay compressed, the rest plain. Both are valid indefinitely |
| Disk full or a failed batch | Roll the batch back, stop until the next launch. Text is untouched |
| A part does not compare equal | Leave it plain and record a local error |
| Session deleted meanwhile | The worker rereads its rows under the lock and skips missing ones |

**Downgrade.** This is the real cost. An app that knows only schema 17
refuses the store with its "newer schema" error and changes nothing, so the
user must return to the newer version. To soften this, ship in two releases.
The first can read compressed parts and accepts schema 18, but still writes 17.
The second starts compressing. Going back one release then works; going
back further does not.

**Backup.** Compression replaces the only copy of a body. The compare step
guards against a codec error, but not a decoder bug in a later release. Do not
make an automatic copy, which would need the disk space this work is meant to
save. Release notes should say how to copy the closed store before upgrading.

**Running Turn.** Reading, compressing and writing 16 parts took 2.4 ms at the
median and 4.5 ms at p95, without the compare step. Compress outside the engine lock and hold it only to
recheck and write. Reading the last two parts of a large output rose from 0.02 to 0.32 ms.

## Invariants

- No saved text, id, order, receipt or revision changes in either part.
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

## Measurements

Through the real engine, 2026-12-25, M2 MacBook Air with 16 GB, release build. The
synthetic store has 353 MB, 140 Sessions and 29,400 Items.

| Case | Result |
| --- | --- |
| Convert at first launch | 1.5 to 3.8 s, text and Items identical. Later launches 2 ms |
| Delete 56 of 140 Sessions | 347 to 212 MB, returned in about 16 s |
| Commits before / while returning space | p50 0.50 / 0.50 ms, p95 0.68 / 1.73 ms, max 2.8 / 15 ms |
| Kill during conversion, 9 times, and while deleting or returning, 4 times | Integrity check passes, no text changed, and the next launch finishes the conversion |
| Killed after the conversion committed, with a 349 MB WAL left | The next launch shortens the WAL, and deleting Sessions shrinks the file |
| Volume too small | Conversion skipped, history opens |
| Volume fills during the conversion | Conversion fails, history opens unchanged. The next launch with room converts |

SQLite's own rewrite of a copy of the observed 424 MB store took 4.2 s and left
416 MB, so the first launch alone saves little there.

Earlier measurements of the raw SQLite operations, on synthetic stores with the
Item and text tables of schema 17. Each case ran once, so treat small differences
as noise. Killing the process does not prove safety on power loss.

| Case | Result |
| --- | --- |
| Convert 80 / 160 MB, nothing deleted | 0.72 / 1.36 s, 161 / 343 MB extra disk at peak |
| Convert after deleting 8 of 20 Sessions, 80 MB | 0.39 s, 93 MB extra, file 80.0 to 46.5 MB |
| Return 31 MB in steps of 4 / 16 / 64 / 256 pages | 5.9 / 3.8 / 2.1 / 1.3 s in total, step p95 0.9 / 2.4 / 7.0 / 64 ms |
| Commits during steps of 16 | p50 1.0 ms, p95 2.2 ms (35 commits) |
| Ordinary commits, mode off / incremental | p50 0.12 / 0.12 ms, p99 4.6 / 4.9 ms, file 0.1% larger |
| Reader held open during the steps | File unchanged and WAL 25 MB, then shrinks once the reader ends |
| Volume with 30 MB free, 80 MB store | Conversion fails with "disk is full", store intact. Incremental steps succeed |
| Kill during conversion, 10 times | Integrity check passes and text is identical every time |
| Compress 51.4 MB of output | 19.2 MB. File 80.1 to 49.7 MB after returning pages |
| Kill during compression, 10 times | Mixed plain and compressed parts, text identical every time |
| 64 KiB part | Compress 0.28 ms, decompress 0.20 ms at the median |

The synthetic text compressed 2.7 times. Real bodies were measured at about 2.1
times (237 to 114 MB), so the 100 MB estimate uses the real ratio.

## Acceptance

Tests use synthetic stores and must fail without the change.

| Part | Required before release |
| --- | --- |
| 1 | Deleting Sessions shrinks the file on disk through the real engine, and a step frees the number of pages it asked for |
| 1 | Conversion killed, out of space on either volume, and blocked by a reader: history opens unchanged each time |
| 1 | Search, usage paging and find return the same results before and after conversion |
| 1 | The last stable release opens, reads and writes a converted store |
| Compression | Every output reads back byte for byte through paging and Copy, including multi-byte text across a part edge |
| Compression | Corrupt, truncated and oversized compressed parts fail only their own body |
| Compression | An Item rewritten after compression, a deletion during a batch, and a fork of a compressed Session |
| Compression | Upgrade from 17, a failed upgrade, and refusal by an older app without changing the file |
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

## Open questions

1. Should growth be limited by the [proposed setting](#proposed-design-delete-old-output)? Recommended: yes, Off by
   default, with 30 days as the first value offered.
2. Should failed calls keep their output? Recommended: yes.
3. Windows: conversion time, step time and the space check on two drives are not
   measured. They are due before the next Windows release.
