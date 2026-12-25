# Resource stability under repeated use

Status: active

[GEN-395](https://linear.app/gencberke/issue/GEN-395) follows the
[macOS baseline](../platforms.md#macos-performance-baseline-2026-12-25).
Keep scrolling, returning to a Session and stopping work responsive as panes
and modules accumulate. A user should be able to repeat the same work without
each round leaving more resources behind. Preserve Full Motion, transparency,
resolution and [work and recovery guarantees](../architecture.md#invariants-to-preserve).

The first implementation increment covers the comparison and sidebar
workload below. See the [measurement commands](../testing-native.md#measurement-runs). The measurement owner owns
`scripts/measure-matrix*.mjs`, `tests/native/measurement-*.mjs` and tooling
tests. The desktop owner owns presentation and data sources. The engine owner
owns workspace admission. One integration lead owns the combined revision,
serialized checks, independent QA for control changes and final evidence.
Proposed runs follow the [measurement rules](../testing.md#measuring-performance)
and existing approval limits. No live providers, new platform features,
emulator implementation or automatic quality changes are in scope.

## 1. Make the first regression reproducible

Extend [native measurements](../testing-native.md#measurement-runs) and
`pnpm native:matrix`. Keep the workload and comparison logic in the checkout
so the original local GEN-394 archive is optional.

1. Register a sidebar workload in `measurement-workloads.mjs`. Use
   `sessions10x` (200 Sessions, seed 3), dark theme, Full Motion and a
   1280 × 850 window at 2× on AC for the reference Mac. At 40% transparency
   measure Projects expansion, Projects scroll and Activity scroll separately.
   Projects is the first suspect because its median expansion peak went from
   423 to 442 MiB across three noisy runs. Record rows, layout work, frame
   intervals and process peaks before choosing a fix.
2. At 80%, start a fresh run in Activity. Each of three rounds scrolls over
   240 animation frames then hides and shows the sidebar six times. Check
   scroll distance, restored state and all 200 Sessions. Record each toggle
   phase peak, third minus first peak and the final five-second median after
   30 seconds idle. Keep active scroll CPU and p95 frame intervals separate.
   These are scripted scrolls. Check fast physical trackpad reversals separately
   before claiming input smoothness.
3. Keep raw runs, order, phase boundaries, sample gaps, measured build identities,
   process IDs, power, display and effective appearance. Compare app physical
   footprint, WebContent RSS, CPU and wakeups separately. Keep each process
   breakdown. Missing GPU coverage, focus loss during foreground phases, failed
   runs, changed source during build or mismatched workloads invalidate the
   affected comparisons. Report missing cases and metrics explicitly even if
   the remaining numeric keys match. Preserve ordinary exploratory comparisons.
4. Calibrate each primary metric with three same-build pairs (A/A). Then run
   three matched pairs on the same machine, alternating A/B, B/A, A/B with
   equivalent fresh stores and warmup. Pin both staged identities. Each pair
   uses independent launches. Three rounds in one launch are one sample.
   Show raw values, paired median difference and range. For this pilot, flag
   a change only when all pairs agree in direction and the median absolute
   delta exceeds the largest absolute A/A delta. Otherwise record no detectable
   change or inconclusive evidence. Confirm an apparent win in a fresh pair
   before adopting it. Recalibrate on workload or machine changes.

First delivery passes when a clean checkout can reproduce the comparison,
a missing metric cannot appear green and a deliberately rising peak series
is reported. Cover these with saved synthetic inputs in
`tests/tooling/measure-matrix.test.mjs` and verify the real staged workload.
Automate deterministic failures in the tooling suite. Keep machine timings
advisory until repeatability is established. The roughly 400 MiB recovery
goal applies to the reference workload, never as a universal peak ceiling.

## 2. Select one intervention from the evidence

Start with a reproducible Projects regression if present. Separate row
creation and layout from compositing by comparing production settings with
one diagnostic appearance change at a time. Keep diagnostic settings out of
the shipping path. Check keyboard navigation, focus, menus, drag, selection
and reversal before keeping any row reuse or windowing change.

Otherwise take the first measured problem below. Each experiment gets its
own baseline, primary metric, countermeasure and reversible commit. Stop an
experiment if the change is within noise, increases rereads or delays user
control. Keep the reproducer and revert the intervention independently.

### Presentation and animation

- Measure a running scripted Turn with time labels visible, hidden for 60
  seconds, then restored. Compare timer callbacks, CPU and wakeups with a
  visible but unfocused window. If hidden ticks matter, pause only the
  subscribed intervals in `lib/clock.ts`. Refresh both snapshots before
  notifying subscribers once on return. Test midnight, repeated transitions,
  last unsubscribe and late subscriptions. Audit the separate one-shot
  timers in `lib/presentation-clock.tsx` independently.
- Keep visibility, focus, viewport intersection and surface coverage distinct.
  Ocean already gates its frame loop. Resource sampling follows visibility
  and holders. Dashboard automatic work also depends on focus and coverage.
  Share a signal when two consumers need identical semantics. Add native
  occlusion only after demonstrating a missed transition on that platform.
- For the next animated surface, measure it alone and beside Ocean. Verify
  no recurring draws while hidden, no catch-up burst, reduced motion,
  resize, context loss, restore and disposal. Compare visible frame pacing
  and GPU footprint. Extract shared scheduling only if duplicate wakeups
  persist. Never gate streaming delivery, notifications, approvals, Stop,
  persistence or recovery on presentation state.

### Memory across two panes

`real-source/session-source.ts` constructs a separate `RealWorkspaceFiles`
per view. Each allows 10 MiB of inactive previews, 32 MiB of chat image
strings and 20,000 inactive directory entries. `app/history-cache-budget.ts`
accounts for 16 MiB and 1,000 entries per budget. These are accounting units.
Decoded images, GPU surfaces and process memory require separate measurements.

Compare one pane, two panes reading the same workspace and two independent
workspaces. Cycle through 20 Sessions with text, Markdown and image previews,
close the second pane and revisit the first. Log retained costs by owner,
pending reads, misses, rereads and reopen latency alongside 30 and 60 second
recovery. Check that closed owners release subscriptions and late results
cannot repopulate them. Fix a lifetime leak first. If duplicate inactive
payloads dominate, try a window budget for that cache alone. Evict only
reconstructible inactive data. Preserve workspace and revision boundaries,
visible content, drafts, unfinished output, selection and scroll anchors.

### Contention and control

Use controlled blocking readers in engine tests. In
`workspace_files.rs` four permits are shared and the five-second deadline
includes waiting. A timed-out caller can leave a worker holding its permit
and workspace guard. Test a fifth read, pane closure, reconnect and release
in reverse order. Verify that a branch switch waits or reports busy safely.
Measure Stop and Send acceptance separately in the scripted app under load.
A slow read alone does not establish control latency.

Prefer discarding obsolete queued requests at their source. Keep history
reservations, attachment cancellation, Changes deadlines and search ordering
local. Never free a live worker's permit early. Require independent QA for
changes touching control, including duplicate sends, lost requests and
recovery. Keep cold full-text indexing and durable receipt changes separate.

## 3. Verify sustained use and future modules

Run a 30-minute mixed workload before a release or when short runs show drift.
Repeat the same navigation, streaming, preview, resize and hide/show sequence
with fixed input sizes. Compare settled samples after warmup, midway and at
the end. Extend to two hours for persistent drift or before integrating a
long-lived external process. Separate intended history growth from retained
UI work. Stop on lost control, corrupted output or unbounded resource growth.

Repeat on real 8 GB hardware and battery when available. Establish Windows
WebView2 process coverage independently. Record missing hardware as unverified.
For Remote Control or emulators, measure host alone, module alone and combined
load, then disconnect and reconnect. Attribute external processes separately
and verify cleanup of owned resources without terminating user-owned work.

Close GEN-395 with paired sidebar and pane evidence, a decision on the first
intervention and remaining risks. Link confirmed follow-ups separately.
Keep [large output recovery](https://linear.app/gencberke/issue/GEN-35)
and [return from Settings](https://linear.app/gencberke/issue/GEN-225)
deferred under their existing acceptance criteria. Neither is implied by
sidebar recovery.

## Implementation review

- **State:** not reviewed
- **Last review:** No implementation yet. On 2026-12-25, Gemini Neon advisor
  (task `35f52c8d`) and Opus 5.6 critic (task `6c2a8aff`) examined the approach
  against the checkout at `c119e126`. Codex selected paired measurements
  before any shared scheduling or cache policy.
- **Open findings:** not assessed
