# Move the desktop to native Rust

Status: active

[GEN-410](https://linear.app/gencberke/issue/GEN-410) ·
[28 December checkpoint](../reference/native-rust-checkpoint-2026-12-28.md) ·
[29 December measurements](../reference/native-rust-checkpoint-2026-12-29.md) ·
[Preliminary findings](../reference/native-rust-findings.md) ·
[Surface designs](../design/surfaces.md) · [Behavior](../specs/README.md)

**Goal.** Preserve 100% of the screens and interactions in ByteBite Code
`0.4.1-beta.1`. Run the native Rust UI and engine in one desktop process.
Provider processes remain independent. Ordinary use must never start a web
context. Preserve browser and phone access. A new layout for an existing
workflow should leave its commands, persistence and recovery unchanged.

**Decision.** The paired Mac results justify continuing privately. They
do not establish final savings or parity. Keep the installed beta, live
profiles and providers separate. Use disposable stores and scripted peers.
Prioritize local work and user control. Keep deferred Remote cases open.
The 24-hour endurance run and its pass criterion remain a separate task.
The 28 December scope covered private test packages and isolated Linux
cards. Check the current assignment before running them or starting CI.
Follow the [owner boundaries](../working-agreement.md#owner-decisions-and-agent-decisions)
for design, data, cost and release decisions.

## Start or resume

Read the current assignment, [GEN-410](https://linear.app/gencberke/issue/GEN-410)
and its latest signed handoff. Check `git worktree list`, `git status -sb`
and `git log -3` against the recorded checkout and revision. Use the plan
in the active candidate. The original `main` plan and Windows recovery plan
predate reconciliation. Follow [tracking](../workflows/tracking.md#working-an-issue)
to take ownership. If work already exists, inspect it before replaying a
patch or rerunning a check.

The six items on GEN-410 correspond to the sections below. Within the
assigned scope, continue to the next ready action without waiting for a new
kickoff. Update **Now** and leave a signed comment at each transition,
handoff or pause. Record progress within long steps at completed batches.

| Record on GEN-410 | Include |
| --- | --- |
| Position | Step, checkout, branch, tested SHA, pending files or patch digest and last completed unit, such as a Windows commit or a screen and state. |
| Evidence | What passed, failed or was skipped, on which host and build, with paths to results. Keep source, runtime, visual match and owner acceptance distinct. |
| Next action | First unresolved unit, the check that would settle it and any missing input, access or decision. |

Check off a step only with its exit evidence. If a host, permission or
review is missing, leave the affected item open and proceed with independent
work. Preserve the input revision for deferred checks. Reopen affected
claims if later changes invalidate their evidence. Never treat a plan,
past run or phase transition as permission to run restricted checks,
spend live quota, move live data, push or publish.

## 1. Reconcile the two histories

The main agent owns the combined result and serializes shared
checks. Get the latest handoff and input hashes from GEN-410. Preserve both
original checkouts. In a fresh comparison worktree, start from the Mac
`gen-410-native-rust` history. Keep its packaging and test tooling.

1. Locate the source handoff directory in the issue. Verify `SHA256SUMS`
   and both bundles against beta.1, then follow its README in a clean tree.
   Preserve the menu work in `7a773a41`. Check the 20 pending archive
   files against `tray-f.diff` and the recorded tree ID. Never apply the
   patch twice. Review and checkpoint the Mac work separately before
   importing Windows changes.
2. Windows `85e5ac3c` recovered 1,029 build inputs from Mac `8677ebe3`
   over beta.1. Exclude that synthetic commit. Compare the 54 subsequent
   commits through `3287105d` in `series.json` order. Start with account
   selection (`9d1aa1bb`), then archive recovery (`a5e300f2`). Record the
   resulting commit or why each change was already covered or superseded.
   Keep both Windows evidence documents and reconcile their links here.
3. Resolve overlaps by behavior. Preserve archive reading, copy,
   paging, Undo and focus across a disconnect. A delayed Restore must only
   affect its original archive entry. Keep keyboard controls, Stop and
   saved panel layout working. Check the combined journeys, including
   `archive-tray` and `archive-restore-offline`, on the available desktop.
   Use `offline-followup` for a pending send and `offline-stop` for Stop.
   Inspect the actual draft and dispatch counts alongside the UI.

**Exit.** All 54 changes are accounted for. The combined flows pass on a
clean integrated SHA. Record that SHA and target gaps before restructuring.

### Switching development machines

One machine owns the next change. Before switching, checkpoint finished
work and record the base, tip, outstanding edits, evidence and next action
on GEN-410. Transfer a Git bundle from a shared base, plus any unfinished
patch and new files separately. Check hashes, prerequisites and ancestry
at the destination. Restore in a clean worktree and verify the resulting
tree before handing over. Preserve divergent work for reconciliation.
Copy source and required evidence only. Recreate build outputs and private
test profiles locally. An offline machine can resume its last verified copy.

## 2. Establish the baseline before restructuring

Pin beta.1 source to `8e353f04` and the candidate to the integrated SHA.
Verify the tag, package hash, installed version and platform for each
[beta artifact](../workflows/release.md#verify-each-package). Label missing
builds and differences between measurement, driver and shipped builds.
Use the same scripted workload on both sides. Exercise streaming while
typing, history prepend, Stop on the intended Turn and reconnect. Fail a
draft write, retry and reopen. Scroll a live card under a menu, expand and
return with state intact. Check [web lifetime](#web-content-only-while-needed).

Use [release measurement builds](../testing-native.md#measurement-runs) of
the pinned source and candidate. Defer host-specific measurements to the
relevant machine. Pair repeated runs on the same hardware, power, window,
theme, motion and data. Start with 200 Sessions, sidebar toggles, a 2,000-item
history, two active panes and preview open/close cycles. Alternate run order.

| Report together | Evidence |
| --- | --- |
| Resource use | Whole-app physical memory in MiB at idle, peak and 30/60 seconds after use. Include helpers and show provider costs separately. CPU and available energy measurements during scrolling, streaming and hidden idle. |
| Responsiveness | Launch to usable UI, p95 frame interval, keystroke to paint and Stop to acknowledgement in ms. Include missed frames and stalls. |
| Reliability | Crashes, hangs, lost drafts, duplicate dispatches, retries and recovery after interruption. Check that a failed UI cannot silently abandon agent work. |

Show both raw values, paired differences, run count and spread. Label missing
features and unequal workloads. Compare with [current optimization work](resource-stability.md).
An empty shell cannot establish savings.

**Exit.** Save the baseline inputs, build identities, paired samples,
recovery results and known differences. Use the [Mac measurement
procedure](../../tests/native-rust/README.md) on a suitable host. If it is
unavailable, keep the pinned builds or reproducible inputs, do the portable
checks and start the source audit. Leave missing measurements open.

## 3. Audit the shared implementation and simplify by workflow

Start with a draft sent as the connection drops. Trace the edit through
SQLite, command admission, the engine event and the visible result after
restart. Repeat with a newer edit and a late receipt. Identify who owns
each transition, how long work can queue and which screen updates. Use
the same questions for archive, history, settings and Remote.

| Responsibility | What to establish |
| --- | --- |
| Engine and contracts · `crates/` | One authoritative outcome per command. Preserve order, distinguish admission from completion, recover gaps from a consistent snapshot and keep Stop reachable under load. |
| Storage · engine history and `apps/native/src/drafts*` | Trace transaction and schema ownership, write failures, restart and rollback. No lost edits, resurrected drafts or second dispatch on an unknown receipt. Measure the UI delay of synchronous saves under slow or locked storage before changing scheduling. |
| Client state · `connection.rs`, `dispatch.rs`, `desktop/` | Derive bounded views from engine events. Keep pending edits and delivery identity alive across screen replacement. Look for duplicate state, broad invalidation and unbounded work. |
| Presentation · `apps/native/src/` | Keep layout, styling and focus local. Use shared controls, theme values and preferences. Read available actions and options from capabilities. Screens compose views and map actions. Rendering must not dispatch work or write to SQLite. |
| Platform integration · host and preview implementations | Keep OS APIs, paths, process lifetime and capability checks behind their existing platform boundaries. Shared behavior must be exercisable on any development host. |

For each finding record a concrete failure, cost or change that crosses
unrelated owners. Rank work loss, duplicate paid work and loss of control
first. Seek independent review of the combined implementation. Change one
workflow at a time. Check that rearranging its controls or opening the
same action from a second surface preserves the command, stored state and
outcome without editing the engine or schema. Reuse existing surfaces such
as Archive in Settings and the sidebar. Avoid speculative frameworks and
line-count targets.

### Evidence per change

Follow [check selection](../testing.md#change-to-check-selection). Use the
smallest existing check that observes the failure. For a regression, show
it failing before the fix. Assert user-visible outcomes, durable data,
dispatch counts or measured bounds. Avoid assertions about source text,
file layout or incidental widget structure. When reviewing tests, identify
the distinct failure each protects before consolidating duplicates.
Repeat only for changed inputs, failed checks or a specific unresolved risk.
Keep broad platform runs out of the per-edit loop.

**Exit.** Link the independent findings and their disposition. Demonstrate
that a delayed receipt preserves a newer edit, recovery never resends
uncertain work, and both Archive surfaces use the same restore rules.
Verify fixes in the assembled app. Keep unresolved work, control or cost
risks visible and block dependent changes until resolved.

## 4. Compare behavior and screens with beta.1

Use the [design checkpoint](../design/ui-implementation-checkpoint.md)
and the real beta. Keep one row per surface, state and target with route,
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
| Remote · `apps/remote`, `apps/desktop/src/remote-source`, `services/remote` | Keep the browser client working throughout. Preserve shared dependencies until replaced. Test pairing, permissions, phone input, push, offline recovery, transfers and terminal disconnects against the [Remote contract](../remote-access.md). |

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

**Exit.** Every reference state has a result or an explicit gap. Fix and
recheck shared mismatches. Carry remaining target-specific rows into the
platform checks with reproduction steps. A captured image alone is unreviewed.

## 5. Qualify each target and stabilize the candidate

During development, trace all targets, verify on the current host and
[record target gaps](../workflows/platform-maintenance.md#record-only-outstanding-work).
Exercise OS-specific risks early where possible. At qualification use
the same integrated revision on macOS, Windows 11, Debian, Ubuntu and Arch.
Distinguish real Wayland, X11 and virtual displays. Include physical input,
clipboard, notifications, window lifetime and helper teardown. Record
what each environment could actually exercise. Fix shared defects once,
repeat affected cases and compare against the baseline under matched load.
Report energy and latency gaps explicitly. Reassess gains against variation,
remaining risks and maintenance of both clients before switching.

**Exit.** Link results for all five targets to the candidate revision,
including resource deltas, recovery and web lifetime. Resolve discrepancies
and missing evidence before claiming parity. Preserve the tested revision
and identify exactly which results a subsequent fix invalidates.

## 6. Prove upgrades and obtain acceptance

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

## Implementation review

- **State:** review required for later Mac work, the Windows changes and
  the integrated candidate. Application evidence and owner acceptance remain open.
- **Last reviews:** The combined Gemini Neon review covered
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
  [current record](../reference/native-rust-checkpoint-2026-12-29.md).
