# Resource usage and Keep awake

Status: draft

Upstream reference (read-only): T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, `docs/internals/resource-telemetry.md`, `native/resource-monitor/src/main.rs`.

## Purpose

GEN-76 / GEN-44 (X16, R7) shows desktop CPU and memory and controls automatic idle sleep on macOS. The resource indicator and Keep awake menu in `components/status-bar/` currently use sample measurements and simulated assertion state.

## Entities

The host owns timestamped samples and one process-scoped idle-system-sleep assertion. A process identity combines PID and start time. The engine supplies live Session ownership and the current set of running Turns. Saved mode is On, Agent or Off. Effective state records acquired, inactive or unavailable.

## States and transitions

| Current state | Trigger | Result |
| --- | --- | --- |
| Visible subscriber | Initial read or next interval | Measure the app and its owned descendants. Show total and per-live-Session rows with title, provider, CPU and memory. Open a row to navigate to its Session. |
| Last subscriber leaves | Window hidden or readout removed | Stop periodic collection. Assertion policy continues. |
| On / Agent / Off | Mode, running Turns or host lifetime changes | Request one assertion for On, or Agent with at least one running Turn. Release when neither condition holds and on Quit. |
| Acquisition pending | User selects Off or quits | Discard stale completion and release any acquired assertion. |
| Unavailable | Retry or subsequent successful sample/acquisition | Replace unavailable status with the observed result. |

## Commands and events

Set Keep awake(mode), watch/unwatch resource usage, read assertion status. Report sample(generation, sequence, time, total, Session rows, coverage) and assertion changed(mode, effective state, error?). CPU is percent of one core over the sample interval and can exceed 100. Memory is resident bytes from the same sampling pass.

## Invariants

Count each owned process once in total. Attribute each exclusively owned tree once. Keep shared Codex processes in total and label their Session attribution unavailable. Display partial or unknown metrics explicitly. Never substitute zero for missing CPU baseline. On and Agent survive window close when the host stays alive. An idle attachment alone never holds Agent active.

## Failure modes

Sample failure must leave Sessions usable. Reject out-of-order samples and reset CPU baselines on PID reuse or monitor restart. Show failed acquisition independently of saved mode. An app-process exit releases its assertion. System sleep requested by the user remains possible.

## Differences from the reference

T3 supplies diagnostic collection on demand. Sphyrna uses the status bar, resource popover and three-mode macOS control. Priority changes, monitoring export and historical telemetry are outside X16/R7.

## Open questions

None. Keep awake starts Off (owner, 2026-12-06, D-71), so installation alone leaves power behavior unchanged.
