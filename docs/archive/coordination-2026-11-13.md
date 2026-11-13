> Historical record, archived 2026-11-13. Original location: `docs/status.md`.
> The body preserves the assignment/observations from that time, including superseded
> statuses and original-context source/artifact paths. It grants no current execution,
> commit, messaging or model-call authority. Current successors and finding dispositions:
> [archive index](README.md), [current status](../status.md), [open work](../backlog.md).

# Status

What each track is doing now. This file lets a session in any harness pick up where the last one stopped. `roadmap.md` says what comes next and in what order; this file says where things stand today.

Every session updates its track's row and adds a handoff entry before it ends. Keep each entry to a few lines. Durable facts belong in the doc that owns them (`working-agreement.md`, "One home per fact"); this file links to them, it does not repeat them.

## Tracks

| Track | Paths it owns | Now | Next | Open questions for the owner |
| --- | --- | --- | --- | --- |
| Engine | `crates/`, `apps/desktop/src-tauri/`, `docs/specs/` for engine domains, `docs/architecture.md` | 1a/1b/Group 2 hardening delivered; evidence/aggregate limits remain in `testing.md`. Paged-history spec, shared contract and split implementation brief are drafted; direction and first-access corruption policy accepted in D-34. No paging code changed. | Agree the detailed `specs/paged-history.md` / `paged-history-contract.md` seam, then start the separate engine slice in `paged-history-brief.md`. Claude owns its UI slice. | No unanswered scope/error-policy question; detailed drafts are not yet an agreed implementation package. |
| UI | `apps/desktop/src/` except generated contract types, `docs/design/`, `docs/reference/orca-screens.md`, `.claude/agents/design-reviewer.md` | Owner rejected the visual result of the post-Group-2 alignment on 2026-11-13 (sidebar, session card, composer, conversation flow). D-32 makes the approved composites the visual contract. Run as its own session, separate from the engine track. | First parity pass by `workflows/ui-parity.md`: state list and capture pairs per surface, fixes, design-reviewer check, owner sees the pairs. Also UI-1 to UI-6 in `independent-review-2026-11-13.md`. | Meaning of the Project count (UI-6); each approved-difference candidate in the checkpoint. |

Shared docs, edited by one session at a time: `AGENTS.md`, `docs/roadmap.md`, `docs/decisions.md`, `docs/glossary.md`, `docs/product.md`, `docs/status.md`, `docs/working-agreement.md`, `docs/testing.md`, `docs/walking-skeleton-brief.md`, `docs/first-codex-brief.md`, `docs/durable-history-brief.md`, `docs/ui-focus-brief.md`, `docs/independent-review-2026-11-12.md`, `docs/independent-review-2026-11-13.md`, `docs/session-foundation-brief.md`, `docs/session-continuation-brief.md`, `docs/projects-and-sessions-brief.md`, `docs/paged-history-contract.md`, `docs/paged-history-brief.md`, `docs/m1-investigations.md`, `docs/workflows/`, `docs/reference/t3code-inventory.md`.

## Active package and coordination

- **Package:** document-only paged-history preparation follows the completed 1a/1b/Group 2 hardening. This planning chat owns the spec, contract, split brief and shared-doc reconciliation. Future engine code, generated types and native bridge belong to the engine slice; UI/client store/fixtures belong to the owner's Claude session. `paged-history-brief.md` assigns one final integration/check owner. No implementation, Group 3, retention change, model call or commit is authorized by this planning task.
- **UI pass ownership:** main agent owns screen integration, native checks and shared docs. Bounded workers completed design/test mapping, launch/model, sidebar and streaming integration; strict review is complete. Connected UI/components/screens/tests ownership was assigned to this chat; workers are complete and ownership is released at this checkpoint. Engine behavior/contracts remain unchanged unless an independently demonstrated defect needs an explicit scope decision.
- **Previous engine ownership:** the 1a/1b/Group 2 vertical-package exception ended at Group 2 acceptance (`6fe747e`). Subsequent engine hardening kept UI separate and completed its bounded live gate. Prior local-commit authority belonged to the overnight implementation and does not extend to this planning task. No later engine implementation or Claude/packaging investigation is started.
- **Repository note:** local implementation checkpoints are on `codex/durable-history`; 1a `3af77e6`, 1b `7143eda`, Group 2 code `f791bc3`, followed by its acceptance documentation. No push, tag or PR.
- **Review boundary:** the earlier palette correction is accepted. This alignment pass records its own bounded physical evidence; full F1–F6 acceptance and owner visual inspection remain open. Codex resume/subsequent messages are accepted; Claude remains outside the delivered provider scope.
- **Planning:** `roadmap.md`, "Readiness to M1", lists each remaining package with its spec, brief and what must precede it. Groups 3 to 8 lack agreed specs or prerequisites. Stop here; the excluded Claude/packaging investigations were not started.

## Repository

- Reviewed baseline: `27b69fa` (`engine: checkpoint reviewed Codex desktop baseline`). It includes the existing foundation/UI plus accepted skeleton/Codex work. Accepted durable history is `b9901fe` on `codex/durable-history`, after plan `0089911`. The reviewed UI reserve checkpoint is `7665f69` on that same branch. No push/PR was made.
- The owner authorized local commits at strict-reviewed package boundaries during the completed overnight implementation. That authority does not extend to the current hardening; no commit, push, tag or PR is requested. Keep recorded path ownership.

## Handoffs

Newest first. Remove entries older than the last ten.

- **2026-11-13, planning (paged history; engine/Claude UI split).**
  - Owner chose paging and first-access cold-corruption detection with the existing storage-error policy (D-34). Drafted `specs/paged-history.md`, `paged-history-contract.md` and `paged-history-brief.md`; the former staged lazy-loading brainstorm is superseded.
  - Defined Turn overviews/nested pages, bounded versioned content, independent live controls, page-local sequence fences, migration/read-cost acceptance and separate path ownership. Claude has fixture/mapping work and an explicit engine dependency; one owner runs final native integration.
  - Read current code and pinned T3 behavior; checked doc links/consistency and whitespace. No application/generated-code changes, test/model calls or commit. Drafts are not yet an agreed or implemented package; visual states remain under Claude's D-32 workflow.

- **2026-11-13, engine hardening (1a, 1b, Group 2).**
  - D-33 implemented: unacknowledged untested versions refuse the send before a Turn or message Item exists; the draft survives. The probe runs outside the engine lock, with receipt/setup revalidation before acceptance. UI product files were not edited.
  - ENG-1 and TEST-1–5 closed; engine, 49 same-byte native variants (48 broad + focused PJ6 retry), and causal live LT2 passed. T7 and N6 negative checks exposed their intended regressions. Four live Luna/medium Turns total. Aggregate remains red on two existing UI format files; exact evidence and failed attempts: `testing.md`.
  - On-demand history/receipt-loading brainstorm is in `architecture.md`; no implementation or automatic pruning. No commit, push, tag or PR. UI parity and TEST-6 remain with Claude.

- **2026-11-13, review and coordination (1a, 1b, Group 2; design parity).**
  - Independent read-only review of `2c3ad75..eb28811`: engine sound, `pnpm test:engine` passed; UI behavior defects, visible gaps and partial acceptance evidence are in `independent-review-2026-11-13.md` by track.
  - Owner rejected the connected UI by eye and decided D-32: approved composites are the visual contract. Added `workflows/ui-parity.md`, the `design-reviewer` agent and the Design parity rule in `working-agreement.md`; the checkpoint lists the open parity work. No product code changed.

- **2026-11-13, investigation (engine reuse and Harness Bridge).**
  - Traced pinned Arky/AionCore/SDK sources and the current sibling Harness Bridge; recorded reusable Claude protocol pieces, future delegation/Git references and concrete replacement mismatches in `reference/engine-reuse-findings.md`.
  - Quota-free selected suites passed; two disposable Arky terminal probes reproduced failed/interrupted Turns becoming success. No product-code change, inference call or architecture/dependency decision. Group 3 remains unimplemented.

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
