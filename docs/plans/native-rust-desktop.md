# Move the desktop to native Rust

Status: active

[GEN-410](https://linear.app/gencberke/issue/GEN-410) ·
[28 December checkpoint and restart order](../reference/native-rust-checkpoint-2026-12-28.md) ·
[Preliminary findings](../reference/native-rust-findings.md) ·
[Surface designs](../design/surfaces.md) · [Behavior](../specs/README.md)

**Current direction, 29 December 2026.** The owner resumed the private
`gen-410-native-rust` candidate. Keep the installed beta as the working
product. The [28 December record](../reference/native-rust-checkpoint-2026-12-28.md)
is historical. See the [29 December evidence](../reference/native-rust-checkpoint-2026-12-29.md)
and GEN-410 for the current comparison.

Prioritize the beta's local workflows, preserving work and control, reducing
CPU, memory and provider cost, and recovering from interruptions. Keep the
connected browser path working. Further Remote work may be deferred where
it would displace local coverage. Record deferred states as unverified.
The owner moved the 24-hour endurance test and its pass criterion to a
separate task. Keep focused recovery checks and paired measurements here.

**Goal.** Preserve 100% of the screens and interactions in ByteBite Code
`0.4.1-beta.1`. Run the native Rust UI and engine in one desktop process.
Provider processes remain independent. Ordinary use must never start a web
context. Preserve browser and phone access.

**Scope.** The owner authorized an isolated, private candidate and test
packages on 2026-12-28, including live cards on Linux when isolation holds.
Keep the installed beta and its data separate. Replacement and general
release still require owner acceptance. The main agent owns the comparison
and records the decision on GEN-410. Existing
[owner boundaries](../working-agreement.md#owner-decisions-and-agent-decisions)
apply to design changes, data risk, live quota and publication.

## 1. Pin the reference and compare a working slice

First verify the release tag, source commit, package hashes, installed version
and platform for each [beta artifact](../workflows/release.md#verify-each-package).
At planning time publication was in progress. Neither a moving checkout nor
the research snapshot substitutes for the released app. Record any unavailable
build as missing evidence. Keep the reference immutable.

Build a coverage table on the issue or in its evidence bundle. One row per
surface, state and supported platform. Record the route, seed data, viewport,
scale, appearance, expected interaction, beta capture, candidate revision and
capture, comparison result and owner decision. Include loading, empty, error,
disabled, hover, focus, narrow, split, motion and recovery states. Check
against the [design checkpoint](../design/ui-implementation-checkpoint.md).
Flag conflicts with approved behavior separately. Never silently change the target.

Try GPUI first in an isolated candidate using the real engine, temporary
stores and scripted peers. Keep the existing app usable. Match the beta's
sidebar, split conversation, Composer, scene and a diff. Stream while typing,
prepend history without losing position, Stop the intended Turn and reconnect.
Scroll a live HTML card under a menu, expand and return with its state intact.
Check the [web boundary](#web-content-only-while-needed) before broad porting.

Use [release measurement builds](../testing-native.md#measurement-runs) of
the pinned source and candidate. Document instrumentation differences from
the shipped package. Pair repeated runs on the same hardware, power, window,
theme, motion and data. Start with 200 Sessions, sidebar toggles, a 2,000-item
history, two active panes and preview open/close cycles. Alternate run order.

| Report together | Evidence |
| --- | --- |
| Resource use | Whole-app physical memory in MiB at idle, peak and 30/60 seconds after use. Include helpers and show provider costs separately. CPU during scrolling, streaming and hidden idle. |
| Responsiveness | Launch to usable UI, p95 frame interval, keystroke to paint and Stop to acknowledgement in ms. Include missed frames and stalls. |
| Reliability | Crashes, hangs, lost drafts, duplicate dispatches, retries and recovery after interruption. Check that a failed UI cannot silently abandon agent work. |

Show both raw values, paired differences, run count and spread. Label missing
features and unequal workloads. Compare with [current optimization work](resource-stability.md).
An empty shell cannot establish savings.

## 2. Decide and act

Record **worthwhile**, **inconclusive** or **not worthwhile** on GEN-410
with evidence, remaining risks and maintenance cost, including two clients.
Proceed when repeatable user-visible gains exceed run variation, justify
the port and leave a credible path to full parity, isolation and safe recovery.
Speed cannot compensate for a broken control or missing feature. Resolve an
inconclusive result with the smallest discriminating experiment. If the cost
outweighs the benefit, retain the existing app and record why. A negative
decision ends the attempt without claiming migration or acceptance.

## 3. Complete the migration on a positive decision

One main agent owns the combined result, serialized checks and handoff.
Work in dependency order. The following areas seed the inventory. Reconcile
them with the installed beta before claiming full coverage.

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

## 4. Prove upgrade, rollback and parity

Before removing the old renderer, rehearse a versioned, repeatable transfer
of WebView state with disposable profiles. Retain local and per-grant scope,
drafts, comments, skills, pending send and fork IDs, preferences and update
channel. Verify interruption mid-transfer, retry with the same ID, revoked
access, prior-version recovery and unchanged history. Keep a reversible
upgrade path. Never run both writers on the same live store.

Use [focused checks](../testing.md#change-to-check-selection) per changed
behavior, equivalent native interaction tests and [real app comparisons](../workflows/ui-parity.md)
on macOS, Windows and Linux. Include independent design review for new
composites and independent QA for work, control and allowance risks.
Repeat the comparison on the complete candidate. Report matched, mismatched
and unverified states separately. Require every supported row to match,
zero unresolved discrepancies and owner acceptance before replacement.
Keep publication separate under the [release workflow](../workflows/release.md).

## Implementation review

- **State:** reviewed in part. The integrated candidate still needs
  application evidence and owner acceptance.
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
