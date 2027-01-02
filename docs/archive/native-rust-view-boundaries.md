# Split what the native window redraws

> Archived 2027-01-02 from `docs/plans/native-rust-view-boundaries.md`.
> The owner closed step 5 on 31 December. The private trial and bundle
> instructions below describe that stage. Use the
> [shared branch](../plans/native-rust-desktop.md#switching-development-machines)
> for development and the [remaining checks](../plans/native-rust-desktop.md#start-or-resume)
> for platform qualification, upgrades and acceptance.

Status: complete

[GEN-410](https://linear.app/gencberke/issue/GEN-410) ·
[Main plan](../plans/native-rust-desktop.md) ·
[Ownership map](../reference/native-rust-ownership.md) ·
[Measurement procedure](../../tests/native-rust/README.md)

**Goal.** Streaming text or a moving scene should cost what that region
costs, without rebuilding the rest of the window. Settle this before the
remaining step 5 comparisons, because it changes how every screen is painted.

**Scope.** Local desktop presentation in `apps/native/src`, one crash record
and one storage measurement. Commands, schema, contracts, the engine, Remote
and the visual design stay as they are. Motion, transparency and draft
durability are not traded for a number.

**Order against the main plan.** This is an interlude inside step 5. The main
plan allows reopening a workflow for an optimization. It does not start step 6.
The owner requested execution of this plan. One main agent owns the
combined result. No other writer works in `apps/native/src/desktop` meanwhile.

## Evidence before the split

The figures come from the last matched pair in
`artifacts/native-rust/2026-12-30T01-34-16.404Z`, at `9e0dd612` on the
reference Mac. The earlier step 5 drivers used reduced optimization, so
their timings do not count.

| Case | Beta | Rust | Target |
| --- | ---: | ---: | ---: |
| Memory, active median | 454–484 MiB | 104 MiB | 60–100, up to 150 if stable |
| CPU while text streams | 19.4–21.2% | 9.8–10.8% | 5–7% |
| CPU, animated new session | 4.2–4.4% | 5.8% | Below beta |
| Key to paint | 27–30 ms | 33 ms | Below beta |

**Observed.** In each five-second stream the root rendered 133–137 times and
the Session list 127–131 times. The list is the only cached view in the window.
It stays cached while the scene moves (39 root renders, no list renders).
On the new session screen the scene's own layout and paint took 159–161 ms
of the 298–305 ms CPU used in five seconds.

**Traced in source.**

1. `Desktop::apply` notifies `Desktop` for each visible text batch.
2. The reply is drawn while `Desktop` is the current view. GPUI's keyed state
   therefore reports each 33 ms fade tick to `Desktop` as well.
3. `SessionRows` observes `Desktop`, so both invalidate its cache.
4. GPUI marks every ancestor of a changed view dirty. The root still renders
   on each frame. Only cached siblings can be skipped.

**Not known.** How the remaining frame time divides between building the root,
layout, replaying cached regions and submitting the frame. The gain from each
cut below is a hypothesis until measured. The 33 ms key figure is close to two
frames at 60 Hz and may have another cause.

At the current 27 renders per second, the stream target leaves about
1.9–2.6 ms of CPU per render. The scored runs used 3.9–4.2 ms after warm-up.

## 0. Protect the branch

The branch is 401 commits ahead of `main` and has no copy on `origin`, which
is a public repository. Write a Git bundle of `gen-410-integrated` based on
`main` and copy it to the owner's Windows machine. Record its SHA-256 and tip
on GEN-410. Run `git bundle verify` at the destination. Do not push.

**Exit.** The copy verifies on a second machine. Repeat after each step here.

## 1. Make the cost visible

Work in the existing driver and measurement route. Do not add a new runner.

- Count renders per region under the `driver` feature, as `SessionRows` does
  today. Cover the root, Session list, transcript and composer.
- Add a denser stream beside the current one. The current reply is 64
  fragments, 448 bytes, one every 75 ms. Use about 60 fragments per second for
  five seconds. Keep its text inside the preview both clients can display.
  It is a synthetic stress, not a claim about a provider's rate.
- Take one optimized Time Profiler capture each of the stream and the new
  session. Attribute time to root building, layout, text, scene and submission.
- Record a fresh baseline for both streams at the current revision, using two
  matched pairs.

**Exit.** The baseline exists for both streams and the profile names the
largest costs. If root building and layout are not among them, stop and
revise steps 2 and 3 before writing code.

## 2. Give the transcript its own view

Follow the pattern `SessionRows` already uses. A small entity holds a weak
handle to `Desktop` and the tab key, observes `Desktop` and calls its existing
render method. State and commands stay where they are. This moves
the paint boundary only.

1. Move the turn list and its navigator into a cached transcript view, one per
   visible tab. Side chat uses the same view. The fade then reports to the
   transcript instead of `Desktop`.
2. For a batch of text only, notify the transcripts that show that Session.
   Every other event keeps notifying `Desktop`. Reuse the conditions behind
   `hidden_text`, including its popover and pending-setting exceptions.
3. Leave the `SessionRows` observer alone. Once `Desktop` stops receiving text
   and fade notices, its cache works as intended. Replacing the observer with
   hand-picked notices would risk stale rows.

| Risk | What must still hold |
| --- | --- |
| Stale paint | Theme, font size, width, split, Settings return, archive and reconnect all repaint the transcript. |
| Virtual list | Tail following, prepend, scroll anchor, Find and selection survive a cached frame. |
| Live HTML cards | `watch_card` starts and stops a page from paint. Check scroll-out, covering, expansion and hidden windows. |
| Re-entry | A child view must never render while `Desktop` is being updated. |

**Exit.** Streaming text and its fade cause no Session list renders. A visible
status or time change still may. The journeys below pass and the two streams
are remeasured. Commit this on its own.

## 3. Cut what the profile still shows

Take one region at a time, largest cost first, and remeasure after each.
Stop when the target is met or a cut gives no detectable gain. Revert a cut
that does not pay for its extra wiring.

| Candidate | Why | Watch |
| --- | --- | --- |
| New session content above the scene | A scene tick rebuilds the greeting and composer 8 times per second. | Menus, setup notices and the quiet area around the composer. |
| Composer | Text and scene frames rebuild its controls. A keystroke repaints everything. | Marked text, focus, Enter, paste and suggestions. |
| Inspector and panels | They are separate entities already but are not cached. | Selection, terminal output and native page bounds. |
| Tab strip and sidebar chrome | Rebuilt on every frame. | Relative times, drag and drop. |

The scene alone used about 3.2% CPU before submission. Splitting views cannot
remove that. If the total stays above beta after the cuts, treat scene drawing
as its own finding in step 6.

Trace one keystroke from input to presentation before changing anything for
key latency. If the delay comes from the frame schedule, record it and leave
it for step 6.

**`Desktop` ownership.** Its fields went from 83 to 90 and the files adding
methods to it from 73 to 96 since `18e682f6`. Counts are not a target. Move
state into a new view only where that view is its single owner after the cut.
Do not split the type for its own sake here.

**Exit.** Each kept cut has a before and after. The stream is within 5–7% on
the current workload, or the remaining cost is attributed and brought to the
owner. Memory stays inside its range.

## 4. Close two reliability gaps

**Leave a crash record.** The window and engine now share a process, so a
panic in presentation can also end agent supervision. Before this change
the native desktop had no panic hook outside acceptance builds.

- Install one before the engine opens. Write time, version, revision, thread,
  source location and a backtrace to the profile's `diagnostics` folder.
- Omit the panic message. Rust string errors can quote the user's text.
- Keep a small fixed number of records and never upload them. Add no new UI.
- Cause a panic in a driver build while a scripted Turn runs. Confirm the
  record, the interrupted Turn after relaunch, the saved draft and that no
  work is sent again.

This explains a crash. It does not prevent one. A separate engine process is
a different architecture and out of scope.

**Measure draft saving under load.** A save runs on the window thread 110 ms
after typing pauses, with full synchronization. Only the Mac was measured
(0.53 ms p95 at 1 KiB, 10.23 ms at 64 KiB). Repeat on Windows and one Linux
target while a build writes to the same disk. Change nothing here. If a 1 KiB
save exceeds 16 ms at p95, propose a worker design with its ordering, close
and failure rules as a separate decision.

**Exit.** The panic run passes, and both hosts have recorded save timings.

## 5. Let the owner use it

Build the private package with `scripts/native-package.mjs` from the resulting
revision. It uses its own `dev.bytebite.code.native` profile and refuses the
beta's store. It still signs in to real providers and edits real workspaces,
so the owner starts every Turn and ordinary allowance applies. The beta stays
installed. Do not work on the same Session or worktree from both.

Use it for two or three days of normal work. Keep a short list on GEN-410 with
what happened, what was expected and whether it blocked work. Fix lost work,
wrong delivery and lost control first. Purely visual notes join step 5.

**Exit.** The owner says whether it can carry daily work. Then resume step 5
on the resulting revision. Order its open rows by what the trial used and
found, then by risk.

## Checks

Follow [check selection](../testing.md#change-to-check-selection). Run each
affected journey once per kept change. Announce runs that take window focus.

| Change | Journeys in `tests/native-rust/journeys.mjs` |
| --- | --- |
| Transcript view | `stream-reply`, `delta-reply`, `tail-reply`, `long-reply`, `background-stream`, `covered-stream`, `history-race`, `find-occurrence`, `offline-history` |
| Live cards and Side chat | `live-card`, `side-stop`, `side-recovery` |
| Composer or new session | `welcome`, `launch-menus`, `composing-first-receipt`, `late-first-receipt`, `draft-write-retry`, `recall-message`, `idle-composer` |
| Any kept cut | `main-stop`, `window-commands` |

Extend `background-stream`'s existing count so visible text also asserts that
the Session list stays cached. It must fail before step 2. Capture the
affected states with `screens` once at the end and compare them with the
current set. On Windows and Linux run the final revision's transcript, live
card and composer journeys once. Step 5 rows captured earlier need repeating
only where a paint boundary moved.

## Implementation review

### Redraw measurements

The Mac release drivers used two matched pairs per row. The beta stage
was `8e353f04`. The candidate IDs below identify the source changes committed
after each measurement. The build logs in `artifacts/gen-410/views` pair
the pre-commit working tree digest with the executable hash. Run IDs below
are UTC under `artifacts/native-rust/2026-12-30T…Z`.

| Candidate and stream | Run | Stream CPU | Session list renders per stream |
| --- | --- | ---: | ---: |
| Baseline `44a76306`, normal | 21-54-00.772 | 12.15–12.36% | 128–130 |
| Baseline, dense | 22-01-49.552 | 18.32–18.42% | 198–205 |
| Transcript `abda8139`, normal | 22-12-39.500 | 11.51–11.84% | 20–21 |
| Transcript, dense | 22-20-28.096 | 17.70–17.78% | 45–49 |
| Welcome `e8bbec3e`, normal | 22-30-38.621 | 11.77–12.47% | 20 |
| Wider sidebar cache, reverted | 22-43-15.271 | 11.36–11.71% | 20 |

The Mac regression failed before the split (27 to 65 list renders) and
passed after it (13 to 13). Pure text and fade ticks now affect the tab.
A changed preview still sends a separate `SessionChanged` while its first
160 bytes fill. The list must reflect these changes. All 14 transcript and
control journeys passed.

The moving scene rebuilt the composer 39 times in five seconds before
the welcome cut and 0–1 times after it. The nine affected journeys passed.
New Session CPU went from 5.78–6.34% to 5.40–6.14% against 5.29–5.49% for
beta. Active median memory was 103–105 MiB. The wider sidebar cache passed
seven journeys but left mean animated CPU unchanged and stream CPU within
the variation seen with the transcript cut. It was removed. GPUI requires
a definite cached size, so the auto-growing composer stayed in normal
layout during a Turn. No inspector is mounted in this workload.

The unscored Time Profiler captures were 21-51-57.273 and 22-38-26.661.
Across the two measured streams, root building and layout accounted for
80 and 164 of 1,236 samples before the split. Afterward, of 1,116 samples,
164 were text, 158 layout, 106 prepaint, 104 paint, 71 root building, 54
Metal and 101 driver work. Scene work accounted for 173 of 355 samples on
the animated screen. The counts describe sampled stacks.
One key took about 17 ms to reach paint and another 16 ms to the next
frame callback. This does not measure physical presentation. The 5–7%
stream goal, consistent wins on the scene and key latency remain open
for step 6. Motion and frame scheduling are unchanged.

### Recovery and storage

The process owner installs the hook after claiming the profile and before
opening the engine. Only the last five panic reports belong in
`diagnostics/crashes`. If that folder is unusable, a panic tries it once more and
then keeps its report in the verified profile folder. Diagnostics are local and
best effort. Windows pins
the existing log parent and creates a private child without changing inherited
permissions. Unix uses the open directory for creation, inspection and
removal. The independent recovery review identified both issues. File type
checks also handle filesystems without directory entry type hints.

The Mac `panic-recovery` driver panicked during a working scripted Turn,
caught the unwind and exited with code 101 without orderly shutdown.
The same Session and Turn reopened as interrupted with the 37-byte unsent
draft. There was one provider start across both launches and no steering
or injection. The report omitted the panic payload. Eight test panics
left five reports and preserved an unrelated file and symlink.

The unchanged draft store at `bd99deb6` was exercised under same-disk Rust compilation
using the existing temporary probe from the audit. Each cell is p95 in
milliseconds for a synchronized one-key edit over 21 samples per depth
after two warm-ups. The columns count pending corrections on one target.

| System and size | 1 | 16 | 32 |
| --- | ---: | ---: | ---: |
| Windows 11, 1 KiB | 4.09 | 5.72 | 6.12 |
| Windows 11, 64 KiB | 5.38 | 18.78 | 40.44 |
| Ubuntu 24.04 x64, Docker, 1 KiB | 5.07 | 3.51 | 6.25 |
| Ubuntu 24.04 x64, Docker, 64 KiB | 3.77 | 19.63 | 30.75 |

The 1 KiB cases stayed below 16 ms on both machines. The 64 KiB cases
with many pending edits exceeded one frame. Saving still runs synchronously
with the same durability guarantees. The Linux result describes the test
container on the Mac.

### Trial and remaining evidence

The final Mac `screens` run captured 31 states. The 30 local states in
the existing `04dbbd37` set are paired in
`artifacts/gen-410/views/comparison.html`. The working transcript matched
pixel for pixel. Less than 1% of pixels differed in each pair, including
motion and time. This compares two native drivers. Beta parity and owner
acceptance remain open. See GEN-410 for the final revision, platform
results, bundle digests and private package. The owner starts each live Turn
and decides after two or three days whether daily work can move to this build.
