# Move the desktop to native Rust

Status: active

[GEN-410](https://linear.app/gencberke/issue/GEN-410) ·
[28 December checkpoint](../reference/native-rust-checkpoint-2026-12-28.md) ·
[29 December measurements](../reference/native-rust-checkpoint-2026-12-29.md) ·
[Integration and change ledger](../reference/native-rust-integration.md) ·
[Behavior inventory and paired comparison](../reference/native-rust-comparison.md) ·
[Package ownership and review](../reference/native-rust-ownership.md) ·
[Preliminary findings](../reference/native-rust-findings.md) ·
[Step 5 redraw and recovery evidence](../archive/native-rust-view-boundaries.md) ·
[Structure phase, closed 31 December](../archive/native-rust-structure.md) ·
[Surface designs](../design/surfaces.md) · [Behavior](../specs/README.md)

**Goal.** Preserve the local desktop workflows of ByteBite Code
`0.4.1-beta.1` with the [approved design changes](#approved-designs-1-january).
Run the native Rust UI and engine in one desktop process.
Provider processes remain independent. Ordinary use must never start a web
context. A new layout for an existing
workflow should leave its commands, persistence and recovery unchanged.
Use clearly fewer resources than the beta, against the
[owner's targets](#6-meet-the-resource-targets).

**Order.** Steps 1–5 record reconciliation, the workflow inventory,
package boundaries, implementation, review and comparison. Resume with
[the current targets](#start-or-resume). Reopen affected workflows for a
defect, an optimization or a substantiated cross-workflow finding. Rewrite
a part only when a recorded finding shows that moving it is not enough.

**Scope change, 30 December.** The owner moved Remote to a separate plan
after GEN-410. Apply the seven steps and exit criteria to local workflows
on each computer. Preserve existing Remote code and shared dependencies.
Keep earlier measurements and inventory rows as historical evidence.
Pairing, cross-computer features, browser and phone parity, and Remote
qualification belong to the follow-up.

**Decision.** Develop the candidate on the shared [`rust` branch](https://github.com/gencberke/bytebite-code/tree/rust).
The paired Mac results do not establish savings or parity on other targets.
Keep the installed beta, live profiles and providers separate. Use disposable stores and scripted peers.
Prioritize reliable, uninterrupted local work and user control.
The 24-hour endurance run and its pass criterion remain a separate task.
Local test packages have a separate identity. Check the current assignment
before installing one or starting CI.
Follow the [owner boundaries](../working-agreement.md#owner-decisions-and-agent-decisions)
for design, data, cost and release decisions.

## Start or resume

Use [one branch across machines](#switching-development-machines).
Check the assignment and latest signed handoff on
[GEN-410](https://linear.app/gencberke/issue/GEN-410) before taking
[ownership](../workflows/tracking.md#working-an-issue). The original
`main` plan and Windows recovery instructions predate integration.

**Resume at steps 6 and 7.** The histories are reconciled and the owner
closed step 5 on 31 December. Start from the
[Mac candidate and target handoff](#macos-050-candidate-2-january).
Compare local workflows with [approved designs](#approved-designs-1-january)
in the same state on Windows x64 and Linux x86_64, including Arch.
The [resource results](#6-meet-the-resource-targets) apply to the measured
Mac revisions. Complete the other targets, then prove the
[upgrade and rollback](#7-prove-upgrades-and-obtain-acceptance).
Keep owner acceptance and publication separate. Record a signed handoff
and update **Now** at each transition or pause.

For each remaining step, record the tested build, commit range and a short
Turkish handoff on GEN-410. Describe what changed, how to try it and what
remains open. Escalate risks to user data, new visual directions, missing
authority or a resource target that requires a visible tradeoff.

| Record on GEN-410 | Include |
| --- | --- |
| Position | Step, checkout, branch, tested SHA, pending files or patch digest and last completed unit, such as a Windows commit or a screen and state. |
| Evidence | What passed, failed or was skipped, on which host and build, with paths to results. Keep source, runtime, visual match and owner acceptance distinct. |
| Next action | First unresolved unit, the check that would settle it and any missing input, access or decision. |

Check off a step only with its exit evidence. If a host, permission or
review is missing, leave the affected item open and proceed with independent
work within the current assignment. Preserve the input revision for deferred
checks. Reopen affected claims if later changes invalidate their evidence.
Never treat a plan,
past run or phase transition as permission to run restricted checks,
spend live quota, move live data, push or publish.

## 1. Reconcile the two histories

**Completed on 30 December.** The [integration ledger](../reference/native-rust-integration.md)
records the Mac base, the archive recovery at `385fd187`, all 54 Windows
changes and combined checks. Preserve the original worktrees as evidence.
Do not replay the recovery bundles, the synthetic Windows import or the
archive patch onto the integrated branch.

### Windows recovery point, 2026-12-29

The Windows [recovery checkpoint](../reference/native-rust-windows-recovery.md)
records the original tests of the 1,029 restored build inputs from
`8677ebe3`. Their source archive SHA-256 was
`5e1f8ae614851135876b26d5bf6a5fbbf724d72ccec7a0549d6dee1b8300a110`.
The private Windows branch kept beta.1 outside that manifest. Its earlier
driver ran from a Visual Studio developer shell with the Git Bash tools on
PATH. Use the matching [driver instructions](../../tests/native-rust/README.md)
when reproducing those checks on the integrated source. The
[Windows functional inventory](../reference/native-rust-windows-development.md)
maps later changes to beta.1 and distinguishes driver, window and pending checks.

### Switching development machines

Use [`rust`](https://github.com/gencberke/bytebite-code/tree/rust) for
the GPUI desktop on every platform. `main` remains the default branch.
A new machine only needs Git for the source handoff.

```sh
git clone --branch rust https://github.com/gencberke/bytebite-code.git bytebite-rust
cd bytebite-rust
git status -sb
git rev-parse HEAD
```

For an existing clone of the upstream repository, check `git worktree list`,
`git status -sb` and `git fetch origin`. If there is no local `rust` branch,
use `git worktree add --track -b rust ../bytebite-rust origin/rust` with
an unused path. Otherwise use its existing checkout. On a clean `rust`
branch, run `git pull --ff-only origin rust` and compare `git rev-parse HEAD`
with `git rev-parse origin/rust` and the handoff. Preserve any local commits,
patches, untracked files and target reports. Reconcile differences before
applying or replacing work.

Record the **tested commit**, target, unfinished work, evidence and next
action on GEN-410 before switching. A local commit is available elsewhere
only after an [authorized push](../working-agreement.md#git).
[Build and check locally](../platforms.md#rust-desktop-candidate).
Keep profiles, logs, build products and installers out of Git. A ZIP or
bundle is unnecessary for normal development.

## 2. List the gaps and make the measurements comparable

**Gap list.** Before restructuring, list every beta.1 surface and workflow
once as present, partial or missing in the integrated candidate. Name the
missing behavior and the workflow in step 4 that will complete it. Read the
source and use the assembled app. Screenshots can wait for step 5. The
[29 December record](../reference/native-rust-checkpoint-2026-12-29.md#what-the-comparison-establishes)
mapped captures to 250 of 1,690 platform and state rows, some partial.

Keep beta.1 as the visual and behavioral reference. Separately check fixes
on `main` since beta.1 against the candidate. Start with the beta.2 Linux
memory change (`bde14a7f`). Measure whether an arena limit still helps GPUI,
respect user overrides and check that app-only limits stay out of child
tools. Record what to retain, adapt or skip and why.

**Inputs.** Pin beta.1 source to `8e353f04` and the candidate to the
integrated SHA. Verify the tag, package hash, installed version and platform
for each [beta artifact](../workflows/release.md#verify-each-package). Label
missing builds and differences between measurement, driver and shipped builds.

**Fair timing.** The recorded first partial (200 and 222 ms in beta, 386 and
344 ms in Rust) and Stop (32 and 28 ms, 97 and 97 ms) cannot be compared.
The GPUI driver polls every 25 ms and also waits for the session and turn
counts. The WebDriver path checks other conditions. Time both clients from
the same input event to the same visible result, using timestamps taken in
the app. Keep the old values as history. Add GPU time and wakeups, which the
paired runs did not record.

**Workload.** Use [release measurement builds](../testing-native.md#measurement-runs)
and the same script on both sides. Start with 200 Sessions, sidebar toggles,
a 2,000-item history, streaming with Full Motion, two active panes and
preview open/close cycles. Exercise typing during a stream, history prepend,
Stop on the intended Turn, reconnect, and a failed draft write with retry
and reopen. Pair repeated runs on the same hardware, power, window, theme,
motion and data. Alternate run order. Check [web lifetime](#web-content-only-while-needed).

| Report together | Evidence |
| --- | --- |
| Resource use | Whole-app physical memory in MiB during active use, at idle, at peak and 30/60 seconds after use. CPU, GPU time, wakeups and available energy measurements during scrolling, streaming and hidden idle. Include helpers. Show provider processes separately. |
| Responsiveness | Launch to usable UI, p95 frame interval, keystroke to paint, send to first visible partial and Stop to acknowledgement in ms. Include missed frames and stalls. |
| Reliability | Crashes, hangs, lost drafts, duplicate dispatches, retries and recovery after interruption. Check that a failed UI cannot silently abandon agent work. |

Mark active intervals and the visible screen in both drivers. At a fixed
sample cadence take the median of the active samples per run and per
screen. Report peaks separately. Exclude setup, idle and recovery waits
from active medians. Repeat the same route in one process after warm-up.
Compare like screens and settled memory across rounds against the measured
run-to-run variation. Investigate sustained growth even below the target.

Show both raw values, paired differences, run count and spread. Label missing
features and unequal workloads. Compare with [current optimization work](resource-stability.md).
An empty shell cannot establish savings.

**Exit.** Every beta.1 surface has a gap-list entry assigned to a workflow.
Record the disposition of relevant later fixes and any pending host checks.
Save the baseline inputs, build identities, paired samples and known
differences. Use the [Mac measurement procedure](../../tests/native-rust/README.md)
on a suitable host. If it is unavailable, keep reproducible inputs, leave
the measurements open and continue with the portable work.

## 3. Set the package boundaries

The [ownership map](../reference/native-rust-ownership.md) covers the split
and review. Before the split, one Rust package let a screen reach storage
or the engine directly. The boundary check could only see edges between
packages. Counts at `18e682f6` with the 20 pending archive files:

| Finding | Evidence in `apps/native/src` |
| --- | --- |
| One type owns most client state | `Desktop` has 82 fields. 74 files add methods to it, so splitting files did not split responsibility. |
| Screens open SQLite | `desktop/choices/workspace.rs` and `desktop/branches/pending.rs`. |
| Presentation calls the engine crate | 11 files import both GPUI and `bytebite_code_engine`. |
| Saving runs in the UI update | `desktop/delivery.rs` schedules a save after 110 ms, then writes to SQLite on the UI thread. Measure the actual write delay and the live connection's durability settings. |
| Much of the client is already separate | `drafts`, `dispatch`, `connection`, `history`, `host` and `remote` do not import GPUI. |

Start from that last row. Move the GPUI-free modules into a client package
that owns drafts, dispatch, delivery identity, the connection and bounded
views of engine events. The presentation package depends on it and on GPUI.
Forbid direct presentation dependencies on the engine and SQLite. Keep
GPUI out of the client. The application binary wires up the process.
Check both directions with failing examples in the boundary check.

The client may use the engine and storage internally. Keep their handles
private. In the baseline `Host.engine` was public and `Desktop` held a `DraftStore`.
Expose actions and bounded results to screens. A screen must have no way
to obtain the engine, write a draft row or settle a receipt itself. Prove
the boundary on the first send and recovery path before widening the split.
Confirm the final names and split with the independent review.

Then divide `Desktop` by responsibility as each workflow moves in step 4.
Give every piece of state one owner. The window keeps layout, focus and
composition. Add an abstraction only for a current need. Line counts are
evidence of nothing by themselves and are never a target. The later
[structure phase](../archive/native-rust-structure.md#rules-for-every-slice) sets its
own limit on growth.

**Exit.** The packages build on the available hosts and the forbidden
dependencies fail the check. Review the public API for indirect access.
Exercise send, late receipt and recovery through the client without a
window, then verify the affected step 1 journeys in the assembled app.
An independent architecture review covers the combined
implementation, and each finding is assigned to a workflow. GEN-410 has a
one-page map of the packages and who owns which state.

## 4. Move and complete one workflow at a time

Take them in this order unless a finding shows a greater risk to work or
control. Finish one before starting the next.

1. Draft, send, late receipt, Stop and recovery
2. Conversation, history, queue, Side chat and forks
3. Shell, Sessions, sidebar, tabs, Projects, Activity, search and Archive
4. Approvals, questions and delegation
5. Files, Changes, terminal, media and previews
6. Onboarding, Settings, appearance, providers, accounts, Usage and Extensions
7. Local notifications and updates

For each workflow fix the ownership, complete its gap-list entries, reduce
its tests to those that protect something, then close it. In the first one
trace the edit through SQLite, command admission, the engine event and the
visible result after restart. Repeat with a newer edit and a late receipt.
Identify who owns each transition, how long work can queue and which screen
updates.

| Responsibility | What to establish |
| --- | --- |
| Engine and contracts · `crates/` | One authoritative outcome per command. Preserve order, distinguish admission from completion, recover gaps from a consistent snapshot and keep Stop reachable under load. |
| Storage · engine history and `crates/bytebite-code-native-client/src/drafts*` | Trace transaction and schema ownership, write failures, restart and rollback. No lost edits, resurrected drafts or second dispatch on an unknown receipt. Measure the UI delay of synchronous saves under slow or locked storage before changing scheduling. |
| Client state · `bytebite-code-native-client` and remaining state in `desktop/` | Derive bounded views from engine events. Keep pending edits and delivery identity alive across screen replacement. Look for duplicate state, broad invalidation and unbounded work. |
| Presentation · `apps/native/src/` | Keep layout, styling and focus local. Use shared controls, theme values and preferences. Read available actions and options from capabilities. Screens compose views and map actions. Rendering must not dispatch work or write to SQLite. |
| Platform integration · host and preview implementations | Keep OS APIs, paths, process lifetime and capability checks behind their existing platform boundaries. Shared behavior must be exercisable on any development host. |

For each finding record a concrete failure, cost or change that crosses
unrelated owners. Rank work loss, duplicate paid work and loss of control
first. Check that rearranging a workflow's controls or opening the same
action from a second surface preserves the command, stored state and outcome
without editing the engine or schema. Reuse existing surfaces such as
Archive in Settings and the sidebar.

### Evidence per change

Follow [check selection](../testing.md#change-to-check-selection). Use the
smallest existing check that observes the failure. For a regression, show
it failing before the fix. Assert user-visible outcomes, durable data,
dispatch counts or measured bounds. Avoid assertions about source text,
file layout or incidental widget structure. Repeat only for changed inputs,
failed checks or a specific unresolved risk.
Keep broad platform runs out of the per-edit loop.

Review each workflow's tests as it moves. Name the failure a test protects.
Keep those for lost work, duplicate dispatch, Stop, recovery, permissions and
data migration. Merge duplicates. Remove tests that only restate copy, layout
or internal structure, and say in the commit which failure no longer has a
test, if any. Replace fixed sleeps with the awaited event where possible.

| When | What runs | Proposed budget |
| --- | --- | ---: |
| Each change | The affected behavior | 1–2 min |
| Closing a workflow or step | Its acceptance cases and adjacent journeys affected by shared changes or unresolved risks | 10 min |
| Release candidate | Required release checks, parallel across independent hosts when authorized | 15 min |

Reuse evidence for unchanged inputs at closure. For example, a shared
dispatch change can affect send, Stop and recovery. A color change alone
needs the affected visual states. Record the reason for broadening coverage.

The budgets are goals and have not been measured. Record actual times,
separating compilation from execution, before changing the runners. Meet
them by removing waste. Never skip a check that protects work or control.

**Exit.** Every local workflow is closed, with no local gap-list entry left unexplained.
Link the independent findings and their disposition. Demonstrate that a
delayed receipt preserves a newer edit, recovery never resends
uncertain work, and both Archive surfaces use the same restore rules.
Verify fixes in the assembled app. Keep unresolved work, control or cost
risks visible and block dependent changes until resolved.

## Architecture audit before step 5

Step 4 proves each local workflow works. Now assess how the whole desktop
will behave and evolve when those workflows share state, storage and
resources. Pin the integrated SHA and review the system afresh, including
unchanged shared code and interactions that individual reviews could miss.
Keep Remote out of scope.

**Challenge the design.** Ask what structure we would choose today.
Give past effort no weight. Compare keeping the current design, a local
fix and a broader redesign against the same evidence of reliability,
change cost, resource use and migration risk. Make substantial changes
when the benefits warrant them. Avoid speculative abstractions and
rewrites without a demonstrated need.

**Consult before deciding.** For consequential or judgment-heavy choices,
consult Claude Opus 5.6 at Medium effort as a read-only advisor before
committing to an approach. Group related decisions. Share the constraints,
evidence and viable alternatives. Ask for the strongest credible objection,
a concrete failure case and what evidence would change the recommendation.
Agreement is welcome when the evidence supports it. The lead agent checks
the evidence, decides within scope and records the advice, any disagreement
and the rationale on GEN-410. If that model or effort is unavailable,
leave the affected decision open and continue independent work.

1. Map ownership and dependency direction across the engine, contracts,
   client, SQLite stores, UI, platform adapters and test infrastructure.
   Update the [ownership map](../reference/native-rust-ownership.md) where
   it changed. Trace a change shared by multiple screens and a failure that
   crosses stores or survives restart. Identify who can mutate state,
   which work is bounded and how it ends.
2. Use the analysis methods in `improve-codebase-architecture` and
   `codebase-design`, with `rust-best-practices` for Rust decisions.
   Use the project glossary and decisions. Select improvements autonomously
   within scope. Get an independent assessment of the integrated system.
   Inspect `Desktop` and its methods for unrelated responsibilities, shared
   mutable state, duplicated rules and excessive redraws. Check blocking
   writes, recovery ordering, queues, timers, retained data and helper
   lifetime. Judge coupling by the impact of a change, never by line counts.
3. Review the tests together. Identify duplicated coverage, brittle internal
   assertions and gaps at shared interfaces. Compare compilation and execution
   costs. Preserve protection against lost work, duplicate sends and lost
   control. Avoid repeating every workflow to establish the same fact.
4. Rank findings by risk, frequency and cost of future changes. For each,
   record concrete evidence, affected owners and the decision to fix,
   retain or defer with reasons. Implement justified in-scope improvements
   in small commits. Verify the changed paths together, including affected
   real app journeys. Revisit invalidated evidence and have the combined
   fixes independently reviewed. Escalate unresolved owner decisions.

**Exit and mandatory pause.** Record the before/after ownership and costs,
review findings and dispositions, focused checks, runnable build, commit
range and remaining risks in a concise Turkish handoff on GEN-410. Leave
unresolved work or control risks open. Mark the audit complete only with
evidence. The owner authorized step 5 after the audit closed at `9d435f1b`.

## 5. Compare with beta.1 and qualify each target

**Closed by the owner on 31 December 2026.** The owner accepted the Mac
beta comparison for every target. See the
[closing results and what was accepted open](../reference/native-rust-qualification.md#closing-pass-31-december).

Use the [design checkpoint](../design/ui-implementation-checkpoint.md)
and the real beta. Keep one row per local surface, state and target with route,
seed, viewport, scale, theme, interactions, both revisions and captures,
result and owner decision. Include loading, empty, error, disabled, hover,
focus, narrow, split, motion and recovery states. Flag design conflicts.
Evaluate `erkamyaman/rust-anything` on `updateNotes` and `update_notes`
using identical fenced Markdown and line endings. Check that a deliberate
mismatch in a scratch copy is detected. Keep the tool only if it improves
on existing checks. Real windows and storage still need direct evidence.

| Owner and paths | Work and proof |
| --- | --- |
| Client and host · `apps/desktop/src/app`, `real-source`, `apps/desktop/src-tauri`, `crates/` | Preserve engine ownership, ordered events, bounded history and command receipts. Reconnect startup, windows, background work, Quit, notifications, clipboard, links, sleep, logs, signed updates and relaunch. |
| Native UI · successor to `apps/desktop/src/components`, `screens`, `styles` | Recreate tokens, fonts, icons, scenes, transparency, onboarding, shell, tabs, Projects, Activity, archive, search, inspector and panels. Check card variants, palettes, custom text sizes, shortcuts, drag, IME and accessibility. |
| Conversation and tools · same UI paths | Cover launch, history, Side chat, queues, approvals, questions, delegation, forks, attachments, quotes, worktrees, diff comments, Files, terminal, diagrams, math, media and documents. Include Settings, providers, Extensions, Usage, updates and diagnostics. |

### Web content only while needed

- No prewarming, hidden app shell, pooled view or idle web context. Trace
  app-attributed WebKit, WebContent and WebView2 processes from cold launch
  through ordinary use. Require zero web contexts and zero app-owned web
  helpers before a qualifying need.
- Allow isolated content only where native rendering cannot preserve the
  required behavior. Start with [live pages](../specs/visual-replies.md#linked-pages)
  on supported targets, including the existing viewport and isolation rules.
  Document each additional need. Keep untrusted pages isolated from app
  commands, storage, other files and the network. Fail closed if isolation
  cannot be established.
- On leaving the allowed range or closing the last consumer, destroy the
  view and cancel scripts, workers, reads and timers. Verify repeated cycles,
  background activity, CPU, memory and process exit. Identify OS caching
  separately. A lingering helper remains an open discrepancy until resolved.
  Never terminate unrelated system processes.

Every reference state needs a result or an explicit gap. Fix and recheck
shared mismatches. Carry remaining target-specific rows into the platform
checks with reproduction steps. A captured image alone is unreviewed.

### Platform checks

During development, trace all targets, verify on the current host and
[record target gaps](../workflows/platform-maintenance.md#record-only-outstanding-work).
Exercise OS-specific risks early where possible. At qualification use
the same integrated revision on macOS, Windows 11, Debian, Ubuntu and Arch.
Distinguish real Wayland, X11 and virtual displays. Include physical input,
clipboard, notifications, window lifetime and helper teardown. Record
what each environment could actually exercise. Fix shared defects once,
repeat affected cases and compare against the baseline under matched load.
Report energy and latency gaps explicitly.

**Exit.** Link results for all five targets to the candidate revision,
including resource deltas, recovery and web lifetime. Resolve discrepancies
and missing evidence before claiming parity. Preserve the tested revision
and identify exactly which results a subsequent fix invalidates.

## 6. Meet the resource targets

The [step 6 review](../reference/native-rust-ownership.md#step-6-review)
starts at `b4b8f01e`. Compare the same scripted workload before and after
tuning. Keep idle animation separate from a settled conversation.

The owner set these on 30 December. Matching the beta is not enough. Use the
paired workload from step 2 with Full Motion and transparency unchanged.

| Metric | Beta, paired runs | Rust, 29 December | Target |
| --- | ---: | ---: | ---: |
| App memory, median in use | Record in step 2 | Record in step 2 | 60–100 MiB, stable. 100–150 MiB is acceptable if stable |
| App memory, peak | 451–456 MiB | 102–103 MiB | Report per screen. Returns to the median range after use |
| App memory, 60 s after use | 204–222 MiB | 94–95 MiB | Within the median range |
| CPU while text streams | 27–30% | 16–18% | 5–7% |
| CPU, animated new session | 5.3–5.6% | 9.0–10.1%, later 8.3–8.9% | Clearly below beta |
| GPU | Not recorded | Not recorded | Near zero at rest. No frames when nothing visible changes. Compare GPU time per frame and missed frames during motion |
| Latency and launch | Remeasure in step 2 | Remeasure in step 2 | Clearly below beta |

Use the active medians and repeated rounds from step 2. Aim for the lower
range first. If the median settles in the 100–150 MiB range, record what
holds the remainder and why it stays.

GPUI draws with the GPU, so motion has some cost. Measure it, then remove
redundant frames and invalidation first. Fix costs caused by ownership or
scheduling in step 4 and check these metrics when a workflow closes. Keep
the remaining tuning here. Change one cause at a time and keep the evidence.

**Provider processes.** Reducing their memory and CPU is a stretch goal.
ByteBite controls how many run, what they share and when idle ones close.
It cannot change a provider's own use. Report them separately and preserve
the [lifetime rules](../specs/provider-runtime-lifetime.md). A process with
running or pending work never closes to save memory.

**Result on macOS, 1 January.** Measured at `20f4525c` and `b4be88be` with
transparency and a scene that moves inside Sessions, which most people use:

| Metric | Target | Result |
| --- | --- | --- |
| Memory, median and peak in use | Up to 100, or 150 MiB if stable | 105 and 106 MiB, the same in both rounds |
| Memory, 60 s after use | Within the median range | 105 MiB |
| CPU while text streams | 5–7% | 6.7–7.2%. 5.2% with the default look |
| CPU, animated new session | Clearly below beta | 3.1–3.4% against 4.5–5.5% |
| GPU | Near zero at rest | 0.1 ms/s in a still, settled Session. Below the beta in each phase |

The surfaces that hold the last frames keep the memory above 100 MiB. Without
them each frame would be painted whole. The
[record of the round](../reference/native-rust-ownership.md#optimization-round-1-january)
has the full comparison and what the app still loses.

**Exit.** Paired runs on the candidate meet every target, and repeated use
shows no memory growth. Recovery and control checks still pass. Repeat the
step 5 results that tuning invalidated. If a target
is missed, attribute the remaining cost and bring the choice to the owner.
Never lower a target, reduce motion or weaken durability to pass.

## 7. Prove upgrades and obtain acceptance

Before removing the old renderer, rehearse a versioned, repeatable transfer
of WebView state with disposable profiles. Retain local and per-grant scope,
drafts, comments, skills, pending send and fork IDs, preferences and update
channel. Verify interruption mid-transfer, retry with the same ID, revoked
access, prior-version recovery and unchanged history. Keep a reversible
upgrade path. Never run both writers on the same live store.

Verify package identity, signing, installer, update and relaunch on each
target before distribution. Use [real app comparisons](../workflows/ui-parity.md).
Include independent design review for new composites and independent QA
for work, control and allowance risks. Use both for the milestone audit.
Repeat the comparison on the complete candidate. Report matched, mismatched
and unverified states separately.

**Exit.** Attach the upgrade and rollback results, exact build and comparisons
to GEN-410. When only the owner's decision remains, move to In Review with
the build to try and the decision needed. Require every supported row to
match, zero unresolved discrepancies and owner acceptance before replacement.
Keep publication separate under the [release workflow](../workflows/release.md).

### Transfer and package, 1 January

`bytebite-code-transfer` (feature `transfer` of `bytebite-code-native-client`)
copies a beta profile into a new native one. It reads only copies of the two
databases, holds the lock of the beta's history meanwhile and publishes the
result in one rename. An interrupted run leaves no profile and can be repeated.

```text
bytebite-code-transfer <beta data folder> <localstorage.sqlite3> \
  <new folder>/dev.bytebite.code.native --beside|--replace
```

| | `--beside` | `--replace` |
| --- | --- | --- |
| Use | Try the native app while the beta stays in use | The final switch |
| Starts by itself in the copy | Nothing. Resume after a limit, archive, delete and idle compaction are off | As saved |
| Worktrees from before the copy | Never removed by the copy | Removed when chosen, as before |

- **Keep the beta's folder in both cases.** Provider sign-ins, older worktrees,
  folders of Sessions without a Project and Skills are used from there by path.
- **The two histories do not merge.** Continue a Session in one app only, or
  fork it first. A later `--replace` starts from the beta again, and work done
  in the copy is not in it. The owner picks the winner before parallel use.
- **Left out:** the identity and drafts of paired computers, browser page guards
  and diagnostics. The tool counts what it leaves out.
- **Windows has no path yet.** WebView2 does not keep its storage in SQLite.
- macOS asks again for folder access, because the app has a new identity. New
  session waits with "Updating workspace…" until that question is answered.

On 1 January the owner closed the beta and approved the switch on macOS. The
native app now holds a `--replace` copy with the beta's 281 Sessions and 891
Turns. The beta's data was not written and stays as the way back.

| Target | Package | State |
| --- | --- | --- |
| macOS | `e702b7c5`, 45 of 45 package checks | Installed beside the beta, in use |
| Windows 11 x64 | `3e10fe04`, packaged | Installed beside the beta. The installed app itself was not opened yet. |
| Debian and Arch | `3e10fe04` | Building on the Linux laptop |

`3e10fe04` differs from `e702b7c5` in the version numbers of the lock file.

Still open for this step: updates and relaunch of the packaged app, journeys
on this version, the independent design review, and the owner's acceptance.

### Approved designs, 1 January

The app has the designs of [D-104 to D-109](../decisions.md): state marks,
glass and open Session details, the model picker with hidden models, Project
rows, folded edits and Files. On Windows and Linux it draws its own window
buttons, as the beta does. At `e702b7c5` all native tests pass on macOS (650)
and on Windows (796 with the client), and Clippy is clean on both. Two
independent source reviews found 18 defects, among them a crash on cancelling
a line comment, and all are fixed.

Not verified: no journey ran on this version on macOS, because the owner
needed the Mac. Fast and Ultracode had no live turn, and Persistent was not
tried because it spends much allowance.

The owner's first use of this version led to [D-112](../decisions.md#d-112-session-details-stand-on-the-main-frame)
and steadier menus: a model, effort or permission on its way to the engine no
longer hides Import session or the project default, dims Send or moves the model
card. [D-113](../decisions.md#d-113-side-panel-files-open-in-one-preview-tab)
adds one replaceable preview tab and a list of open files.
Check [Project sorting](../decisions.md#d-111-each-project-chooses-how-its-sessions-are-sorted),
[Turn file cards](../decisions.md#d-114-a-turn-ends-with-its-files-and-streamed-text-has-a-soft-edge)
and the [sidebar switch](../decisions.md#d-115-one-icon-beside-search-switches-the-sidebar-view)
against the [current visual checkpoint](../design/ui-implementation-checkpoint.md#native-050-candidate-on-macos-2-january).

### macOS 0.5.0 candidate, 2 January

The local arm64 archive comes from clean commit `ce9967d1`. All 45 package
checks passed. The follow-up at `016d6e45` changed documentation and a
driver journey only. Use the package commit for a like-for-like rebuild. A private copy of the extracted app with the same program
opened a generated history of 2,000 Turns and quit normally. The installed
app and its store were left alone. Six disposable migration tests passed,
including interrupted copy and recovery. This is the ad-hoc native test channel
with manual updates. The public release workflow still packages Tauri.

The Mac driver ran 17 foreground journeys (741 steps) across two
revisions. At `68410bc7`, ten covered the panel, keyboard, queue, archive,
model selection and streaming. At `ce9967d1`, seven covered delegation,
Activity, generated files, Session details, the sidebar and a custom run.
Sixteen journeys have named cases in [the driver](../../tests/native-rust/journeys.mjs).
The 19-step `custom-views` run used local input. The `sidebar-peek`
journey includes the focus check recorded at `016d6e45`.
The [Mac app previews](../design/ui-implementation-checkpoint.md#native-050-candidate-on-macos-2-january)
pair representative captures with their journeys. The package has no driver.

For the Windows and Linux handoff, first review any local reports and patches
in `gen-410/agent` on each target (Windows task `GEN410-agent`, Linux user
unit `gen410-agent`). Compare them with this branch before
applying outstanding changes. Rebuild the same revision on Windows x64 and
on Arch and Debian x86_64. Compare light and dark, narrow and wide windows.
While text streams, scroll up, type a draft, return to the latest reply
and stop it. Check focus in the empty and filled message field, sidebar
scrolling, child reports and queue controls.

- **Windows 11 x64:** check NSIS, display scaling and window controls.
  Prove WebView2 data transfer separately from the SQLite path.
- **Arch first, then Debian:** check the [native package](../platforms.md#rust-desktop-candidate),
  focus, scrolling, input methods and isolated page rendering. Exercise
  real Wayland and X11 sessions separately.
- Record the revision, OS, display session, package digest, matching states
  and remaining differences. Recheck affected targets after shared fixes.

Production identity, signing, Mac notarization, upgrade, rollback, updater
and owner acceptance are still open before replacing the public app.

**Known differences from the beta:**

- Times follow a 12-hour clock whatever the system's language is.
- The plan card has no fade, and closing surfaces do not animate out.
- Some actions are missing in the tabs of a remote Session.
- Code colors differ slightly, and the effort slider's track is a shade lighter.
- The approved Fast hint says that it uses 2 to 2.5 times the allowance.

## Left open by the structure phase

The [structure phase](../archive/native-rust-structure.md) closed on
31 December at `d9349d25`. Conversations, the sidebar and engine command
families now own their state and decisions. These items remain:

- **Before release:** build and test the candidate on Windows and Linux.
  Run the full `pnpm check` under the [testing rules](../testing.md#command-routes).
  Its Tauri checks cannot establish GPUI acceptance.
- **`ingest_turn_event`:** still 930 lines on the path of every streamed
  event. The form used for commands fits. Keep that change apart from
  tuning and measure streaming before and after.
- **Refusals still compared as text:** "Session unavailable" in
  `peer/stream.rs` needs a Remote contract change. `agent_messages.rs` looks
  for "worktree" and `limit_recovery.rs` compares two sentences.
- **No journey covers** saved comments, quoting into another conversation,
  the project default row, the folder prompt, the provider rail or the branch
  button in Details. They were compared in source only.

## Implementation review

- **State:** review required for changes since the step 5 comparison,
  including performance and the Mac candidate through `ce9967d1`.
  The checks below cover their named revisions.
- **Step 5 closed on 31 December.** The [second local architecture review](../reference/native-rust-ownership.md#second-review-before-platform-qualification)
  started at `c2a1bfb6`. The Mac diagnostic driver passed 17 targeted
  journeys at `14520386`. After the final receipt shortcut correction,
  `b17b3294` passed both affected journeys and the journal checks.
  The owner authorized local comparison and platform checks only.
  See the [whole-window comparison and platform evidence](../reference/native-rust-qualification.md)
  for the results and the rows accepted without a journey. Resource targets,
  upgrade checks and final acceptance belong to steps 6 and 7.
- **Remaining local risk.** A branch opening interrupted before binding
  can retain its question after the source Session is deleted. Keep the
  journal intact pending a deletion policy and durable evidence. See the
  [failure path](../reference/native-rust-ownership.md#retained-costs-and-failure-paths).
- **Earlier reviews.** The combined Gemini Neon review covered
  `a799e60f..18758839`. Independent Claude Opus QA covered attachment
  intake, Quit and Remote receipts. Its findings led to checks for
  interrupted saves, retried reads and deferred AppKit termination.
  The design review covered release notes, quota and Settings. See the
  [issue record](https://linear.app/gencberke/issue/GEN-410) for the
  specific follow-ups. These reviews do not cover later platform fixes.
- **Open findings:** [GEN-410](https://linear.app/gencberke/issue/GEN-410).
  Check later changes against the original failures. Use targeted
  independent QA when a new risk affects work, control or allowance.
  Keep visual discrepancies and unverified platforms visible in the
  [target handoff](#macos-050-candidate-2-january) and
  [visual checkpoint](../design/ui-implementation-checkpoint.md#native-050-candidate-on-macos-2-january).
