> Historical record, archived 2026-11-13. Original location: `docs/independent-review-2026-11-12.md`.
> The body preserves the assignment/observations from that time, including superseded
> statuses and original-context source/artifact paths. It grants no current execution,
> commit, messaging or model-call authority. Current successors and finding dispositions:
> [archive index](README.md), [current status](../status.md), [open work](../backlog.md).

# Independent review — 2026-11-12

Scope: the accepted walking skeleton, first Codex Turn, durable-history subset
and UI focus package at `7665f69` plus the uncommitted documentation changes, and
the M1 delivery plan. Requested by the owner; the owner then approved the
recommendations. Decisions are in `decisions.md` (D-27 to D-30), the revised plan
in `roadmap.md`, evidence limits in `testing.md`. This file keeps the findings
those docs refer to.

## Verdict

The accepted slices do what their specs say and the docs state their limits
honestly. Command, receipt and effect intent commit before a provider effect
starts; recovery replays nothing; unfinished content never reaches SQL; approval
selection, submission, resolution and work outcome stay separate; owned Codex
work is cleaned up on normal exit. The storage and live-stream shape, however,
fits one Session and one Turn only, and the M1 plan had missing dependencies.

## Findings

Open unless marked fixed. Line numbers are as reviewed.

| # | Finding | Evidence | Where it is handled |
| --- | --- | --- | --- |
| 1 | Every commit writes the whole application history twice: the single-row JSON projection and a full copy in `events`. | `crates/sphyrna-engine/src/history_store.rs` `commit`. Live H6 store, one Turn with five Items: projection 2.8 KB, `events` 15 rows / 26.5 KB. | D-27, package 1a |
| 2 | Nothing reads `events` or `effects` back; there is no decider. The glossary terms Event, Projection, Decider and Outbox effect do not describe the code. | `history_store.rs` `load`; `architecture.md`, "One write path". | D-27 (open question), `architecture.md` note |
| 3 | Each provider update clones the whole snapshot, copies it twice more to compare, and sends the whole Session to the UI. Command output is resent in full on every delta. | `provider_ingest.rs` `ingest`; `lib.rs` `transition`, `emit`; `sphyrna-codex/src/lib.rs` output delta. Cost not measured. | D-27, package 1a |
| 4 | The adapter accepts only `codex-cli 0.167.0`. | `sphyrna-codex/src/lib.rs` `version`. | D-28, package 1b |
| 5 | After a host crash the launchd-owned Codex runtime can survive; the app does not reap it on startup. | `testing.md`, "Durable-history acceptance"; `tests/native/durable-history.mjs` `crash`. | Package 1b |
| 6 | MCP, plan and subagent Items, and command output over 8 MiB, fail the Turn and kill the runtime. | `sphyrna-codex/src/lib.rs` `normalize_item`, output delta. | D-29, package 1b |
| 7 | Engine code contained Codex-specific text and matched an adapter display string to build an approval subject. | `sphyrna-engine/src/lib.rs`, `setup.rs`, `provider_ingest.rs`. | Fixed 2026-11-12 |
| 8 | Engine, store and contracts assume one Session, one Turn and one runtime; the store rejects more as corrupt. | `history_store.rs` `load`; `sphyrna-contracts/src/lib.rs` `EngineEvent`. | D-27, package 1a |
| 9 | The Codex loop scans the system process list on every message and every 200 ms. | `sphyrna-codex/src/lib.rs` `run`, `runtime.rs` `observe_children`. | Package 1b, when the loop is restructured |
| 10 | Codex runs on macOS only and relies on private Apple process interfaces; the protocol loop is one long unformatted block. | `runtime_job.rs`; `sphyrna-codex/src/lib.rs` `run`. | Documented limit; restructure the loop in 1b |
| 11 | A headless test failed once on the first run after a clean build. | `testing.md`, "Known evidence limits". | Diagnostics added; cause open |
| 12 | H4's "ownership released" step could not fail. | `tests/native/durable-history.mjs`, H4. | Fixed 2026-11-12 |
| 13 | The tested binary is not the ordinary binary; several ordinary paths run in no test. | `testing.md`, "Known evidence limits". | Packaging investigation |
| 14 | `--case` was ignored for the live suite. | `scripts/native-acceptance.mjs`. | Fixed 2026-11-12 |

## Plan findings

- Package 1 depended on more than one Session (D-26), which the plan had placed
  in group 2. Split into 1a and 1b.
- No group covered an installable app; the app runs only through `pnpm dev`.
- The Claude protocol is unknown and unrecorded although step 4 named the
  investigation.
- P2 depends on a settings store no earlier group provides; a resume reference
  is only valid for the instance that created it.
- Group 4 is large; provider questions matter most for daily use.
- Nothing said whether two Turns may run in one workspace (now D-30).

## Not verified by this review

Native A/C/H before the fixes, live L1–L4 and H6, UI appearance, runtime
behavior of `thread/resume`, and the performance cost in finding 3.
