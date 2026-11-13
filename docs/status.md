# Status

What each track is doing now. This file lets a session in any harness pick up where the last one stopped. `roadmap.md` says what comes next and in what order; this file says where things stand today.

Every session updates its track's row and adds a handoff entry before it ends. Keep each entry to a few lines. Durable facts belong in the doc that owns them (`working-agreement.md`, "One home per fact"); this file links to them, it does not repeat them.

## Tracks

| Track | Paths it owns | Now | Next | Open questions for the owner |
| --- | --- | --- | --- | --- |
| Engine | `crates/`, `apps/desktop/src-tauri/`, `docs/specs/` for engine domains, `docs/architecture.md` | 1a and 1b accepted. Group 2 accepted after strict review, actual folder input and all 49 native variants passed. Evidence: the three package briefs. | Await the next agreed package and its prerequisites. | None for Group 2. |
| UI | `apps/desktop/src/` except generated contract types, `docs/design/`, `docs/reference/orca-screens.md` | Post-Group-2 alignment implemented for working launch, model/effort, Project sidebar, timeline and approval flows. Strict review clear; aggregate and all 49 native variants passed, including eight actual folder selections. `design/ui-implementation-checkpoint.md` owns parity and evidence. | Owner visual review of the checkpoint; further alignment passes only at the owner’s chosen time. | Visual acceptance; older broad physical-input debt and fixture-only domains remain explicit in the checkpoint. |

Shared docs, edited by one session at a time: `AGENTS.md`, `docs/roadmap.md`, `docs/decisions.md`, `docs/glossary.md`, `docs/product.md`, `docs/status.md`, `docs/working-agreement.md`, `docs/testing.md`, `docs/walking-skeleton-brief.md`, `docs/first-codex-brief.md`, `docs/durable-history-brief.md`, `docs/ui-focus-brief.md`, `docs/independent-review-2026-11-12.md`, `docs/session-foundation-brief.md`, `docs/session-continuation-brief.md`, `docs/projects-and-sessions-brief.md`, `docs/m1-investigations.md`, `docs/workflows/`, `docs/reference/t3code-inventory.md`.

## Active package and coordination

- **Package:** owner-requested UI/UX alignment pass for working flows after Group 2. `design/ui-implementation-checkpoint.md` owns the screen/state comparison and evidence. No new engine package.
- **UI pass ownership:** main agent owns screen integration, native checks and shared docs. Bounded workers completed design/test mapping, launch/model, sidebar and streaming integration; strict review is complete. Connected UI/components/screens/tests ownership was assigned to this chat; workers are complete and ownership is released at this checkpoint. Engine behavior/contracts remain unchanged unless an independently demonstrated defect needs an explicit scope decision.
- **Previous engine ownership:** the 1a/1b/Group 2 vertical-package exception ended at Group 2 acceptance (`6fe747e`). No engine/contracts writer is active. Local reviewed commits remain authorized on `codex/durable-history`; no push/tag/PR. Purposeful gpt-6-luna / medium verification is authorized; the UI pass uses one Turn plus passive catalog discovery. No later engine package or Claude/packaging investigation is started.
- **Repository note:** local implementation checkpoints are on `codex/durable-history`; 1a `3af77e6`, 1b `7143eda`, Group 2 code `f791bc3`, followed by its acceptance documentation. No push, tag or PR.
- **Review boundary:** the earlier palette correction is accepted. This alignment pass records its own bounded physical evidence; full F1–F6 acceptance and owner visual inspection remain open. Codex resume/subsequent messages are accepted; Claude remains outside the delivered provider scope.
- **Planning:** `roadmap.md`, "Readiness to M1", lists each remaining package with its spec, brief and what must precede it. Groups 3 to 8 lack agreed specs or prerequisites. Stop here; the excluded Claude/packaging investigations were not started.

## Repository

- Reviewed baseline: `27b69fa` (`engine: checkpoint reviewed Codex desktop baseline`). It includes the existing foundation/UI plus accepted skeleton/Codex work. Accepted durable history is `b9901fe` on `codex/durable-history`, after plan `0089911`. The reviewed UI reserve checkpoint is `7665f69` on that same branch. No push/PR was made.
- The owner authorized this implementation chat to make local commits at meaningful strict-reviewed package boundaries for the current overnight run. Push, tag and PR remain unauthorized. Keep recorded path ownership.

## Handoffs

Newest first. Remove entries older than the last ten.

- **2026-11-13, UI alignment (working flows after Group 2).**
  - Connected launch/model controls, sidebar anatomy and folded/grouped Turn work to the approved composites; preserved per-Item streaming and truthful outcomes. Strict review findings fixed and re-reviewed.
  - Aggregate and all 49 native variants passed with eight actual folder selections. One Luna/medium approval Turn, theme/motion/narrow captures and physical model/effort, Turn, approval and row-menu focus checks completed. Baseline folding red/green and failed diagnostic attempts are retained in `design/ui-implementation-checkpoint.md`.
  - Owner visual review and older broad F1–F6 debt remain open; fixture-only capabilities are explicitly excluded. Future UI alignment passes run when the owner schedules them. No next engine package, push/tag/PR or excluded investigation.

- **2026-11-13, acceptance (Group 2 complete).**
  - Computer Use worked; PJ1/PJ2/PJ5/PJ6 now passed with actual NSOpenPanel selections. Focused eight-case suite and final combined 49-case run passed; spec marked implemented.
  - Product/test code unchanged; only acceptance documentation updated. Exact evidence and host hash: `projects-and-sessions-brief.md`, "Native input follow-up". No owner manual input, new decision, live model call or OS permission change.
  - No subsequent package, push, tag or PR. Older physical hover/keyboard debt remains separate.

- **2026-11-13, implementation (Group 2 candidate; acceptance blocked).**
  - Schema v4 Projects, durable Session organization/unread, grouped sidebar, target picker, menus and shortcuts are wired. Product and harness strict re-review found no residual correctness issue; no new product decision.
  - Genuine migration/rollback and PJ3/PJ4 passed; PJ1/PJ2/PJ5/PJ6 connected assertions passed but whole scenarios remain unverified because actual folder-picker input failed in Computer Use with ScreenCaptureKit -3811. Final aggregate exits 1 only for those four unverified cases; 45 native variants and all other checks passed. Visual inspection and exact evidence are in `projects-and-sessions-brief.md`.
  - Spec stays agreed until the missing acceptance completes. No Group 2 model calls; no repeated blocked input probes, later group, Claude/packaging investigation, push, tag or PR. Resume with the brief's manual-picker procedure when real native input is available.

- **2026-11-13, implementation (1b complete).**
  - Durable native Codex continuation, exact owned-runtime recovery, per-run version acknowledgement and bounded incremental output are implemented. Strict review and regression corrections completed with no residual blocker.
  - Final aggregate/41 native variants and same-binary live LT1/LT2/L2 passed. Actual detached work survived host loss and was reaped by application startup. Evidence, failed diagnostic attempts and seventeen 1b Luna/medium Turns: `session-continuation-brief.md`.
  - Group 2 brief is agreed after strict review under conditional overnight authority; no new owner decision. No Claude/packaging investigation, push, tag or PR.

- **2026-11-13, implementation (1a complete, overnight continuation).**
  - Schema v2 migration/entity writes, indexed Session/runtime state, fragment updates and real Session list/detail are implemented. Strict-review connect/renderer/configuration-race findings were fixed and re-reviewed; no residual finding or owner decision.
  - Final aggregate and 33 A/C/H/N native variants passed; live H6/L2 passed on the same binary with two Luna/medium Turns. N6 red/green sizes/timing and full evidence are in `session-foundation-brief.md`.
  - Owner superseded package-stop requirements for overnight work: strict review at boundaries; 1b verify points and Group 2 brief may be agreed if consistent with existing decisions. New product decisions block; no Claude/packaging investigations. Additional Luna/medium verification is authorized when needed.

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
