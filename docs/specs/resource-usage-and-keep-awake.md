# Resource usage and Keep awake

Status: draft; no open question for the owner. Both are built on `main`
(2026-12-08) with the owner's variant A for the resource popover's states and
for a refused assertion: KA1, RU1, RU2 and the native KA2 and RU3 pass, and
the wired readouts wait for the owner's look
([GEN-44](https://linear.app/gencberke/issue/GEN-44))

Sources: inventory rows X16 and R7, [D-39](../decisions.md#d-39-m1-mock-coverage-and-owner-refinements),
[D-50](../decisions.md#d-50-t3-code-is-the-default-for-unspecified-behavior),
[D-64](../decisions.md#d-64-a-provider-runtime-outlives-its-turn) and
[D-71](../decisions.md#d-71-m2-scope-and-choices-settled-at-its-start) items 4 and 7;
the status bar's approved concept ([surfaces](../design/surfaces.md),
[answer 15](../archive/ui-design-answers-2026-11-13.md)).
Upstream reference (read-only): T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`:
`docs/internals/resource-telemetry.md` (sampling only while watched, process
identity, generations), `native/resource-monitor/src/main.rs` (CPU baselines,
interval bounds), `apps/server/src/resourceTelemetry/NativeTelemetryClient.ts`
(`resolveNativeSampleIntervalMs`: 1 s, 5 s on battery, 15 s when constrained,
none without a watcher), `Model.ts` (CPU as percent of one core, resident
totals per group) and `apps/web/src/components/settings/ResourceTelemetryDiagnostics.tsx`.
T3 Code has no keep-awake control; Orca's `CaffeinateStatusSegment.tsx`, which
the approved design follows, is not in this checkout.

## Purpose

The status bar tells the user how much CPU and memory ByteBite Code and the
agents it runs are using, overall and per Session, and lets them keep the Mac
from going to sleep on its own: always (On), while an agent works (Agent), or
never (Off, the default, D-71 item 4). Installing the app changes nothing about
sleep until the user picks a mode.

Not here: process priority (X16 Later), killing processes from the readout,
history or charts of usage, exporting telemetry, preventing display sleep, and
blocking a sleep the user asks for.

## Entities

| Entity | Identity and fields |
| --- | --- |
| Owned process set | Every process in a kernel coalition the app owns: the app's own (the host and WebKit's helpers, which share it when launchd started the app, Probe R1) and each provider runtime's and short-lived job's private launchd coalition. Each job's record in the runtime registry names its coalition once its root started; the engine keeps those records with the work each serves. Started any other way, as from a terminal, the app counts only its own process. |
| Process identity | PID, unique id and PID version, as the runtime layer reads them (`lib.rs:58`). A PID that is reused gets a new identity. |
| Sample | Taken by the engine: time, a generation that starts each time watching starts, a sequence within it, the total, one row per Session attachment on its own runtime, one row per shared runtime, and the coverage (`complete`, or `partial` with how many processes could not be read). |
| Row | Provider instance and provider, whether the runtime is shared, the Session (or, for a shared runtime, the Sessions attached to it) with titles, CPU and memory. A process's CPU is absent until its second reading; a row's CPU sums its processes that have one and is absent when none has. |
| Keep awake mode | Setting `general.keepAwake`: `on`, `agent` or `off`. No value or one that does not decode means `off`. |
| Keep awake state | Held by the host: `held` (an assertion is acquired), `inactive` (none is needed), or `failed` with the system's reason. At most one assertion exists. |

CPU is the time the row's processes ran during the interval as a percentage
of one core, so it can exceed 100%. Memory is the sum of each process's
physical footprint, the figure Activity Monitor's Memory column shows, from
the same pass. A process is counted once in the total and in at most one row.

### Per provider

| Provider | Runtime | Row |
| --- | --- | --- |
| Claude Code | One per Session (D-64). | The Session's row: the runtime's coalition, which includes the commands and tools it starts. |
| Antigravity | One per Session ([Antigravity](antigravity.md)). | The Session's row, as Claude Code. |
| Codex | One per provider instance, shared by its Sessions (D-64, [runtime lifetime](provider-runtime-lifetime.md)). Commands for every Session run in its coalition. | One row for the runtime naming its Sessions. With a single attached Session the row is that Session's. Usage is never split between Sessions, since nothing says which thread a process serves. |
| OpenCode | One per Session when its adapter lands. | As Claude Code. |

Rows exist only for runtimes alive at the sample. A quiet runtime kept for its
next Turn still has a row; a released one has none. The app itself, provider
checks, title generation and slash-menu reads count in the total only.

## States and transitions

### Resource usage

| Current state | Trigger | Result |
| --- | --- | --- |
| Not watched | The status bar's resource tooltip or popover opens | The UI sends `WatchResourceUsage { watching: true }`. The engine starts a generation, samples at once (memory now, CPU absent) and again after the interval, then publishes each sample. |
| Watched | Interval passes | Sample and publish. The interval is 1 s, 5 s on battery, and 15 s in Low Power Mode or a serious or critical thermal state, as in T3 Code. |
| Watched | The last tooltip or popover closes, or the window hides | `watching: false`; the engine stops its sampler. Nothing samples while nothing shows the readout. The window counts its tooltip and popover and follows `document.hidden`. |
| Watched | A runtime starts or ends, or a Session attaches or detaches | The next sample reflects it; a new process has no CPU until its second reading. |
| Watched | A process cannot be read (it exited mid-pass, permission) | It is left out of that sample; the coverage says partial with the count. |
| Watched | The whole pass fails | The sample says so with the reason; the previous figures are not shown as current. The next interval tries again. |
| Any | A row is chosen | Its Session opens and the popover closes. A shared-runtime row naming several Sessions opens nothing (variant A). |

### Keep awake

| Current state | Trigger | Result |
| --- | --- | --- |
| App starts | Saved mode read | `on`: acquire. `agent`: acquire when a Session is working. `off`: nothing. |
| Mode `off` | User picks On | Save the mode; acquire. |
| Mode `on` or `agent` | User picks Off | Save the mode; release. The host acquires and releases synchronously on its one Keep awake thread, so no acquisition is ever pending when Off arrives. |
| Mode `agent` | The first Session starts working | Acquire. |
| Mode `agent` | The last working Session settles | Release at once. macOS's idle timer is minutes long, so the gap before a queued message starts its Turn does not let the Mac sleep. |
| `held` | The last window closes and work keeps running | Unchanged: the host lives on ([window close](window-close-and-quit.md)). |
| `held` | Quit | Released when shutdown begins, before the process exits; no later change acquires again. |
| `held` | The app crashes | The system releases it with the process. |
| `held` | The user puts the Mac to sleep, closes the lid or logs out | The Mac sleeps as asked; the assertion only stops idle sleep. On wake it is still held. |
| Acquiring | The system refuses | State `failed` with the reason; the mode stays saved; the next change of mode or working set tries again, never a retry loop. |
| `held` | The mode changes between On and Agent while it is wanted | The assertion is released and acquired again under the new mode's name, so at most one ever exists. |

A Session is working for Agent mode while its latest Turn is working or
stopping, which is when the sidebar shows it working or waiting on a Request: a Turn the user started, a provider-origin Turn, a
Turn waiting for an approval or an answer, a limit or restart continuation
once started, a Turn provisioning its worktree and a compaction Turn, also an
automatic one that the sidebar does not show ([compaction](idle-compaction.md);
the lead's choice, GEN-73: the provider still works). Not working: a running
background task with no active Turn, a held queue, an armed limit resume and a
restart countdown. This is R7's "active only while a Turn runs".

The assertion is macOS's prevent-idle-system-sleep assertion, named
"ByteBite Code keeps this Mac awake (On)" or "(Agent)", so `pmset -g
assertions` names it. It does not keep the display on.

## Commands and events

- `WatchResourceUsage { commandId, watching }`, always accepted, as
  `WatchUsageLimits` is (`crates/sphyrna-contracts/src/lib.rs:984`). Several
  watchers count once; the UI sends one watch per window.
- `ResourceUsageChanged { sample: { generation, sequence, sampledAtMs, total,
  rows, coverage, windowCounted, error? } }`, an update that is not part of the
  snapshot. The UI ignores a sample from an older generation or with a lower
  sequence.
- The mode is saved with the existing settings command. The host reads it at
  startup and applies each saved change it observes on the engine's update
  stream, which it already subscribes to (`apps/desktop/src-tauri/src/main.rs:465`).
- The host reports `KeepAwakeStatus { revision, mode, state, reason? }` to the
  window as the `keep-awake-changed` event, and answers `read_keep_awake` when a
  window connects. `revision` grows with each change, so the window ignores a
  read older than an event it already has. The host follows the saved setting
  and the Sessions' summaries on one subscription of its own, on one thread that
  blocks on the stream: nothing polls. A stream gap reads both again.
- The engine publishes the working set it already holds; no new engine
  command is needed for Agent mode.

## Invariants

1. Each owned process is counted once in the total and at most once in a row;
   the sum of rows never exceeds the total.
2. CPU is never shown as 0% for lack of a baseline; it is absent until two
   readings of the same process identity exist. A reused PID starts again.
3. Nothing samples unless a readout is watched.
4. Sampling never holds the engine's state lock while it reads processes.
5. With mode `off`, no assertion is ever acquired. A fresh install is `off`.
6. At most one assertion exists; after Quit none remains.
7. Agent mode holds the assertion exactly while a Session is working by the
   definition above.
8. Session work, history and controls never depend on sampling or on the
   assertion: either failing leaves the app usable.

## Failure modes

- **Sampling fails:** the readout says it could not read resource use; the
  next interval tries again; nothing else changes.
- **A runtime's coalition cannot be enumerated:** its row is left out and the
  coverage is partial.
- **The system refuses the assertion:** `failed` with the reason, shown on
  the Keep awake control; the mode stays as chosen.
- **Store unreadable at startup:** mode `off`.
- **Clock or sleep gap:** a CPU interval longer than 30 s is discarded (T3
  Code's limit) and the next one starts a new baseline, so a wake from sleep
  does not show one huge or tiny figure.

## Verification

| Id | Scenario | Evidence |
| --- | --- | --- |
| RU1 | Attribution | Engine (`resource_usage_tests.rs`): a scripted Claude runtime on a real process in its own launchd coalition is its Session's row while quiet and has none once released; on fixed readings, a Session's row includes a command it started, two Codex Sessions share one runtime row, a provider check counts in the total only and each process counts once. A shared Codex runtime on real processes is not exercised. |
| RU2 | Baselines and watching | Engine: the first sample has memory and no CPU; the second has CPU; no sampling without a watcher; each watch starts a generation; on fixed readings, a reused PID gets no CPU from the old baseline and an interval over 30 s is discarded. The window's watch, its samples and variant A's states: `apps/desktop/tests/resource-usage.test.tsx` on the scripted connection. |
| KA1 | Mode policy | Host unit tests of the policy beside `window_close.rs`'s (`keep_awake.rs`, with a fake assertion layer): no value means off; On holds; Agent follows the working set by the definition above, including a waiting Turn and excluding a background task; Off releases; a refusal fails once and the next change retries; a mode change never holds two; Quit releases and no later change acquires. One case takes the real IOKit assertion and checks that `pmset -g assertions` lists it while held and not after release. |
| KA2 | Native | Scripted provider in the assembled app: pick Agent, start a Turn, the cup shows active and `pmset -g assertions` lists the app's assertion; the Turn settles and it is gone; pick On and close the window, still listed; Off, gone; Quit, gone; the relaunch holds the saved On again. One case; the `pmset` reading supports the visible state, never replaces it. Passed 2026-12-08. |
| RU3 | Native | The resource popover lists a running scripted Claude Session with memory, then CPU on the next sample, and opens it. Light and dark. Passed 2026-12-08. |

Engine cases are the `resource_usage` tests of the engine library; KA1 beside
`window_close.rs`'s tests; KA2 and RU3 are the native cases `keep-awake` and
`resources` of the UI parity runner (`tests/native/keep-awake-and-resources.mjs`).
No live provider case is needed: attribution depends on process ownership, not
on a model.

RU3 also answered two points on the built acceptance app (2026-12-08). Closing
the popover stops sampling, and so does hiding the window: WKWebView fires
`visibilitychange` with `document.hidden` true when the app hides and again
when it shows, and on reopening or showing again the readout restarts with a
first sample without CPU, the start of a new watch. Started by the WebDriver
harness (not by launchd), the app counts only its own process: the popover says
"This window's own processes are not counted." and its WebContent helper is
left out. Whether a launchd-started app counts its WebContent helper remains
unobserved on the built app.

## Probes needed before building

- **R1, host measurement (answered 2026-12-08):** XPC helpers launched for an
  app share its resource coalition: on this Mac Finder's coalition held its
  `com.apple.WebKit.Networking` helper. So the total counts the app's whole
  coalition when launchd started the app (its parent is PID 1). Started any
  other way, the coalition is its parent's, so only the app's own process
  counts and the popover says the window's own processes are not counted. Not
  yet seen on the built app's own WebContent helper (native).

## What is visible

| Surface | Covered by | Needs |
| --- | --- | --- |
| Speedometer icon with "Resources · CPU 14% · 1.2 GB" tooltip | Approved concept, fixture `status-bar/status-bar:working` and `resourcesOpen` (`components/status-bar/resource-usage-indicator.tsx`, in the app's bar since 2026-12-08). | Nothing new for the measured state. |
| Resource popover with Session rows | `status-bar/status-bar:resourcesOpen` (totals, rows with mark, title, CPU, memory; a row opens its Session) and `idle` ("No session is running a provider process."). | First sample, shared Codex runtime, partial coverage, read failure and the uncounted window: variant A, the owner's choice of 2026-12-08 (`status-bar/resource-keep-awake-states:resources*A`). Wired in the app's bar; waits for the owner's look. |
| Keep awake cup and menu | Approved concept, fixture `status-bar/status-bar:keepAwakeOpen` and `working` (`components/status-bar/keep-awake-menu.tsx`): On, Agent, Off with their descriptions, "Mode · Active/Inactive", the active dot. | Acquisition failed: variant A, the owner's choice of 2026-12-08 (`status-bar/resource-keep-awake-states:keepAwakeFailedA`, `keepAwakeFailedAOpen`). Wired in the app's bar; waits for the owner's look. |
| Status bar in the app | The real bar shows Settings, provider updates, usage limits, resources and Keep awake (`screens/status-bar-readouts.tsx`). | Done 2026-12-08: both controls joined the bar as the fixture places them. |

## Build outline

1. **Keep awake (KA1).** The host's assertion and policy, the setting, the
   working set from the engine, and wiring the approved menu into the real
   bar. Built 2026-12-08, the failed state as the owner's variant A.
2. **Resource sampling (RU1, RU2).** Runtime root identities reported to the
   engine, coalition enumeration, footprint and CPU deltas, rows by
   attachment, `WatchResourceUsage` and the event. Built 2026-12-08 from the
   runtime registry's records rather than new adapter reports.
3. **Resource readout in the app (RU3).** Wire the icon and popover to the
   samples. Built 2026-12-08 with the owner's variant A.
4. **Native cases** KA2 and RU3, and the owning-doc updates
   ([settings storage](settings-storage.md#defined-keys) for the key,
   [surfaces](../design/surfaces.md), [testing-native](../testing-native.md)).

## Decisions made here

Routine choices:

- The engine samples, because it holds the attachments that turn processes
  into Session rows and already depends on the runtime layer; the host holds
  only the assertion.
- Memory is physical footprint, so the figure matches Activity Monitor's.
- Process identity is the runtime layer's PID, unique id and PID version,
  stronger than T3 Code's PID and start time.
- Agent mode releases at once when work ends, with no grace period.
- One pass lists this user's processes once and asks each for its coalition,
  reading time and footprint only for owned ones; the engine lock is held only
  to copy the plan and to publish. Measured 2026-12-08 on a debug build: about
  0.2 ms per pass over some 760 processes, and 0.04 ms for the power state.
- Built on the lead's choice (2026-12-08), for the owner's information: a
  row's CPU sums its processes that have a second reading, so a new command
  does not hide its Session's CPU; rows follow the sidebar's order, then
  shared runtimes; a shared runtime with no attached Session is a row with no
  names; before the first sample of a watch (a few milliseconds) the popover
  shows only its header.
- The assertion keeps the system from idle sleep, not the display.
- The mode is applied by the host from the saved setting, as the close
  preference `general.keepRunning` already is.
- Built on the lead's choice (2026-12-08), for the owner's information: the
  cup shows the host's status, never the click, so a mode shows once it is
  saved and applied; a refused save leaves the saved mode in use and says so
  app-wide ("Keep awake could not be saved. … The last saved mode is still in
  use.").

Following T3 Code, the approved concept or existing rules (for the owner's
information):

- Sampling only while the readout shows, at 1 s, 5 s on battery and 15 s when
  constrained, with CPU as percent of one core and generations that restart
  with each watch (T3 Code).
- A shared Codex runtime is one row, never divided (honest attribution; the
  draft already said so).
- On, Agent and Off with the approved descriptions; Off by default (D-71).
- Agent counts exactly the Sessions the sidebar shows working, which is R7's
  "while a Turn runs": a Turn waiting for the user counts, a background task on
  its own does not.
- On and Agent survive closing the window while the app keeps running.

## Differences from the reference

- T3 Code's telemetry is a diagnostics page with a process tree, signals and
  I/O counters; X16's Keep is the status-bar total and per-Session readout, and
  process actions and history are left out.
- T3 Code samples with a separate monitor process through `sysinfo`; the app
  reads its own coalitions, which it already enumerates for ownership.
- T3 Code has no keep-awake control; R7 and the approved concept define it.

## Open questions

None for the owner. Keep awake starts Off (D-71). The owner chose variant A
for the new popover and cup states on 2026-12-08; the wired result waits for
the owner's look.
