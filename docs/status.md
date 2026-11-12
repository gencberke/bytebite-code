# Status

What each track is doing now. This file lets a session in any harness pick up where the last one stopped. `roadmap.md` says what comes next and in what order; this file says where things stand today.

Every session updates its track's row and adds a handoff entry before it ends. Keep each entry to a few lines. Durable facts belong in the doc that owns them (`working-agreement.md`, "One home per fact"); this file links to them, it does not repeat them.

## Tracks

| Track | Paths it owns | Now | Next | Open questions for the owner |
| --- | --- | --- | --- | --- |
| Engine | `crates/`, `apps/desktop/src-tauri/`, `docs/specs/` for engine domains, `docs/architecture.md` | Review fixes committed. `specs/session-foundation.md` and `specs/projects-and-sessions.md` are agreed; `specs/session-continuation.md` has the owner's answers and waits on its protocol investigation. Nothing dispatched. | Implement package 1a from `session-foundation-brief.md` in a separate implementation session; investigations in `m1-investigations.md` can run beside it. | None. |
| UI | `apps/desktop/src/` except generated contract types, `docs/design/`, `docs/reference/orca-screens.md` | Palette focus-return fix and bounded fixture diagnostics accepted. Component observations passed; physical hover/Tab/context-menu acceptance remains unverified. | Establish a usable real native input surface, then finish the retained hover/focus debt; broader U2 remains separate. | Owner visual inspection; existing `/` commands and Keep awake decisions remain later. |

Shared docs, edited by one session at a time: `AGENTS.md`, `docs/roadmap.md`, `docs/decisions.md`, `docs/glossary.md`, `docs/product.md`, `docs/status.md`, `docs/working-agreement.md`, `docs/testing.md`, `docs/walking-skeleton-brief.md`, `docs/first-codex-brief.md`, `docs/durable-history-brief.md`, `docs/ui-focus-brief.md`, `docs/independent-review-2026-11-12.md`, `docs/session-foundation-brief.md`, `docs/session-continuation-brief.md`, `docs/m1-investigations.md`, `docs/workflows/`, `docs/reference/t3code-inventory.md`.

## Active package and coordination

- **Package:** none active. Package 1a is ready to dispatch from `session-foundation-brief.md`.
- **Ownership:** implementation chat is idle. Coordination completed scope/review and final checkpoints. The normal track ownership above resumes for future assignments; no competing writer is active.
- **Repository note:** review fixes and the documentation set are committed on `codex/durable-history` after `7665f69`; no push or PR.
- **Review boundary:** the UI correction is accepted, but full F1–F6 physical-input acceptance and owner visual inspection are open. Full step 5 also remains partial; resume/subsequent messages are not implemented.
- **Planning:** `roadmap.md`, "Readiness to M1", lists each remaining package with its spec, brief and what must precede it. Groups 3 to 7 wait on evidence or owner answers and have no spec yet.

## Repository

- Reviewed baseline: `27b69fa` (`engine: checkpoint reviewed Codex desktop baseline`). It includes the existing foundation/UI plus accepted skeleton/Codex work. Accepted durable history is `b9901fe` on `codex/durable-history`, after plan `0089911`. The reviewed UI reserve checkpoint is `7665f69` on that same branch. No push/PR was made.
- The owner authorized local commits at meaningful reviewed package boundaries for the overnight run. Coordination owns staging/commits after source freeze; push/PR remain unauthorized. Keep the single implementation writer and recorded path ownership.

## Handoffs

Newest first. Remove entries older than the last ten.

- **2026-11-13, planning (specs and briefs to M1).**
  - Owner approved removing the stored event log and effect intents (D-27) and asked for the plan and foreseeable specs to M1; implementation will run in a separate implementation session. Drafted `specs/session-foundation.md`, `specs/session-continuation.md`, `specs/projects-and-sessions.md`, their two briefs and `m1-investigations.md`; added "Readiness to M1" to the roadmap.
  - No web research, model calls or product-code changes in this step. The owner then answered every open question: launch shows the new-session view, the other recommendations stand, and D-31 records one runtime per Turn.

- **2026-11-12, independent review (findings applied).**
  - Reviewed completed work and the M1 plan; findings in `independent-review-2026-11-12.md`. Owner approved the recommendations: D-27 to D-30, package 1 split into 1a/1b, parallel Claude-protocol and packaging investigations.
  - Applied and committed (`abb7cc9`, docs `6d6da60`) mechanical fixes: provider-specific text and approval-subject composition moved out of the engine, H4 release assertion, reopen diagnostics in the headless approval tests, live `--case`, skeleton labels. Check results and the open cold-build flake are in `testing.md`, "Known evidence limits". No push or PR.

- **2026-11-12, coordination (documentation audit, M1 plan and review handoff).**
  - Reconciled stale architecture/UI/provider-protocol descriptions and package status headers against accepted specs/code; recorded the recommended M1 sequence. Owner accepted D-26: readable non-resumable old history, native resume for new Sessions. Implementation remains unassigned; migration/entry/failure details still need a spec after independent review.
  - Removed only generated Rust intermediates; all existing evidence/logs and top-level build files were hash-verified unchanged. Cleanup receipt: `../artifacts/maintenance/2026-11-12-cleanup.json`. The next Cargo build regenerates its cache. Documentation checks only; no application/model tests repeated or new commit.

- **2026-11-12, coordination (overnight safe stop).**
  - Independently reviewed and accepted the bounded palette fix/fixture diagnostics; all 286 source hashes and final native build match. Root checks and 26 A/C/H regressions pass; 16 component variants pass separately from their explicitly unverified physical-input criteria.
  - No further clear, low-risk implementation package remains: UI input needs a real native surface, and the next engine slice needs a resume discussion. No repeated blocked probes. Final outcomes, six Luna/medium Turns and cleanup are in `overnight-2026-11-12.md`.

- **2026-11-12, implementation (UI reserve partially delivered).**
  - Corrected reproduced palette opener-focus loss; native fixture component checks passed in 16 theme/motion variants, with 130 action-linked screenshots. Root check and all 26 A/C/H variants passed; no provider calls in this package.
  - Physical hover/Tab/keyboard criteria remain unverified: the driver synthesizes DOM input, and one bounded Codex CUA attempt could not access the staged host. Exact evidence and residuals are in `ui-focus-brief.md`; backlog stays open.
  - Sources frozen for coordination review; no implementation stage/commit/push/PR, next package or OS permission change.

- **2026-11-12, coordination (durable history accepted).**
  - Inspected all 283 final source hashes, transaction/ownership/recovery paths and native/live evidence. Reproduced H-R1 in the actual app, then accepted its terminal-work correction after red/green native restart review. Final check and 26 A/C/H variants passed; H6 used two total Luna/medium Turns.
  - Checkpoint next, then a separately scoped UI hover/focus reserve package if suitable. Resume/subsequent messages remain unassigned; review details are linked in `durable-history-brief.md`.

- **2026-11-12, implementation (durable history delivered).**
  - Single-owner SQLite, explicit Item completion, transactional command/receipt/effect boundary and truthful Quit/crash recovery are implemented. H1–H5, prior A/C regressions and combined checks passed; one actual H6 `gpt-6-luna` / `medium` Turn passed on the same binary with no replay.
  - Source/build/store identities, rollback/crash/process evidence and limits are in `durable-history-brief.md`; separate 281-file baseline and delivery are under `artifacts/review/durable-history/`. Earlier evidence preserved; no OS permission changes.
  - Sources frozen and ownership released for coordination review. No stage/commit/push/PR, new agent/chat or next package. Full step 5 remains partial.

- **2026-11-12, coordination (durable-history assignment).**
  - Published the owner-approved completed-message and SQLite choices as D-24/D-25, precise recovery/transaction spec and H1–H6 acceptance. The same implementation chat receives connected ownership; no new chat or agent.
  - First Codex is checkpointed at `27b69fa`. Passing checks is not acceptance; the new package must freeze sources and return evidence for independent review. No provider resume or full step-5 closure.

- **2026-11-12, coordination (first Codex accepted).**
  - Source/evidence review accepted R1–R4 and the later concurrent-discovery revision. All 277 delivered hashes matched; final aggregate/native gates passed. Test staging handles the observed Documents-consent prerequisite; ordinary development permissions and extra CUA capture remain separate limits.
  - Coordinator owns checkpoint and next spec/brief preparation. Owner-approved durable-history choices, commit authority, reserve scope and 08:00 cutoff are in `overnight-2026-11-12.md`.

- **2026-11-12, implementation (Codex review corrections delivered).**
  - R1 uses inherited macOS runtime ownership; R2 expires unsent selections; R3 preserves update hunk lines; R4 rediscovers the CLI on explicit retry. Fresh baseline, red/green, native/live build and preservation evidence are linked in `first-codex-brief.md`.
  - `pnpm check`, A1–A6/C1–C6 and real L1–L4 passed; live calls used the owner-selected `gpt-6-luna` / `medium`. An extra Codex Computer Use repeat failed at macOS capture, is unverified, and its test app was closed with owned work reaped.
  - Sources frozen for coordination re-review; original evidence preserved. No next slice, new agent/chat or implementation commit. Coordination owns subsequent review/commit dispatch under the overnight plan.
