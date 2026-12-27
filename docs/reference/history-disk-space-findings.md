# History disk space research and measurements

Supporting findings, evaluated options, unselected compression design and
measurements behind [history disk space](../specs/history-disk-space.md)
([GEN-388](https://linear.app/gencberke/issue/GEN-388)). Approved behavior,
invariants, defaults and acceptance live in the spec.

Sources: the engine at `c367f67e` (`history_store.rs`, `history_index.rs`,
`history_read.rs`, `history_canonical.rs`), T3 Code
[#54684](https://github.com/pingdotgg/t3code/pull/54684) and the December 2026
storage changes below.

## Observed store breakdown

One observed store grew from 60 MB to 402 MB in nine days. Text bodies are about
255 MB of it: 103 MB command output, 90 MB tool output, the rest messages and
diffs. At 423 MB the file holds 268 MB of text bodies, 65 MB of Item rows (mostly
work headers with their previews), 37 MB of text rows (19 MB of it previews) and
about 45 MB of indexes. No page is free, and no Session is archived. Reads and
commits are already fast, so the goal is disk space, not speed.

Output distribution (210 MB of output in 21,723 texts, over eleven days of use):

| Output size | Texts | Total |
| --- | --- | --- |
| Under 4 KiB | 11,529 | 17 MB |
| 4 to 16 KiB | 8,041 | 68 MB |
| 16 to 128 KiB | 1,939 | 57 MB |
| Over 128 KiB | 214 | 69 MB |

Keeping short output costs little: texts under 4 KiB are half of all texts and a
twelfth of the bytes. Saved images are not a cause, at about 0.5 MB.

## Part 1 options

| Option | Result | Cost |
| --- | --- | --- |
| Do nothing | New history reuses the space. The file never shrinks | None |
| `VACUUM` once | Shrinks once. Later deletions have the same problem | About 8.5 ms per MB, with the store locked. Extra disk up to 2.1 times the file |
| **Incremental (selected)** | Every later deletion shrinks the file in small steps | The same `VACUUM` once for an existing store, none for a new one. Then about 1 ms per step |

Writing a new file with `VACUUM INTO` and swapping it in was rejected: the
owner lock belongs to the open file, and a swap would add a moment where
neither file is clearly the history. `VACUUM` rewrites the same file.

## What T3 Code chose

T3 Code met the same problem at a larger size and changed course in December 2026:

| Change | State | Lesson here |
| --- | --- | --- |
| [#55332](https://github.com/pingdotgg/t3code/pull/55332), [#55421](https://github.com/pingdotgg/t3code/pull/55421): compress saved output | Closed unmerged | Saved a third, but added read cost and a format older versions refuse |
| [#63120](https://github.com/pingdotgg/t3code/pull/63120): delete old tool output, an opt-in setting | Merged | Output older than three days was never opened on 19 machines over six days |
| #63120 also stores at most 131,072 characters of each new tool text, for everyone | Merged | Here the same limit would save about 41 of 209 MB, and lose exact text |
| [#64302](https://github.com/pingdotgg/t3code/pull/64302): rest in proportion to each step, stop at a log limit | Merged | Both are in Part 1 |
| [#63046](https://github.com/pingdotgg/t3code/pull/63046): keep a reserve of free pages | Open | Part 1 keeps 4 MB |

## Part 2 options

| Option | Effect on the observed store | Cost |
| --- | --- | --- |
| **Delete old command and tool output, an opt-in setting (selected)** | Removes eligible old output. At the observed 17 MB of output a day, 30 days hold about 520 MB, 14 days about 240 MB | Deleted output cannot be shown again. Messages, diffs and titles stay. No new format |
| Compress old output | About 100 MB once and a quarter less growth, still unbounded | Older versions cannot open the history. Design below |
| Store at most 128 KB per output | About a fifth less output | Loses the middle of long output for everyone |
| Existing [archive retention](../specs/session-archive.md#commands-and-events) | Bounds growth by deleting whole Sessions | Off by default, and it deletes the conversation too |

## Unselected alternative: compress old output

Preserved for reference if compression is ever revisited.

### Behavior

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

### What stays the same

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

### Interruption and failure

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

### Compression acceptance (if ever selected)

- Every output reads back byte for byte through paging and Copy, including multi-byte text across a part edge.
- Corrupt, truncated and oversized compressed parts fail only their own body.
- An Item rewritten after compression, a deletion during a batch, and a fork of a compressed Session.
- Upgrade from 17, a failed upgrade, and refusal by an older app without changing the file.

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
