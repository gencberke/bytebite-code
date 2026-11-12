# Status

What each track is doing now. This file lets a session in any harness pick up where the last one stopped. `roadmap.md` says what comes next and in what order; this file says where things stand today.

Every session updates its track's row and adds a handoff entry before it ends. Keep each entry to a few lines. Durable facts belong in the doc that owns them (`working-agreement.md`, "One home per fact"); this file links to them, it does not repeat them.

## Tracks

| Track | Paths it owns | Now | Next | Open questions for the owner |
| --- | --- | --- | --- | --- |
| Engine | `crates/`, `apps/desktop/src-tauri/`, `docs/specs/` for engine domains, `docs/architecture.md` | Durable-history subset accepted after H-R1 correction: single-owner SQLite, completed Items, atomic command/effect boundary and truthful recovery. | No engine assignment. Provider resume/subsequent messages need the next product plan. | No new product decision; broader step 5 remains partial. |
| UI | `apps/desktop/src/` except generated contract types, `docs/design/`, `docs/reference/orca-screens.md` | Restored-history, expired/uncertain receipts and storage-error presentation delivered and native-verified in the vertical slice. Earlier extra CUA capture remains unverified. | Verify/correct the bounded existing hover/focus debt under `ui-focus-brief.md`; broader U2 stays separate. | Sphyrna's own `/` commands; Keep computer awake needs a capability outside the inventory (`reference/orca-screens.md`, answer 15). |

Shared docs, edited by one session at a time: `AGENTS.md`, `docs/roadmap.md`, `docs/decisions.md`, `docs/glossary.md`, `docs/product.md`, `docs/status.md`, `docs/working-agreement.md`, `docs/testing.md`, `docs/walking-skeleton-brief.md`, `docs/first-codex-brief.md`, `docs/durable-history-brief.md`, `docs/ui-focus-brief.md`, `docs/workflows/`, `docs/reference/t3code-inventory.md`.

## Active package and coordination

- **Package:** existing UI hover/keyboard-focus verification, the first overnight reserve package. Exact F1–F6 scope/acceptance is in `ui-focus-brief.md`; no new product/UI design decision.
- **Ownership:** the same implementation chat owns the bounded existing composites, native fixture harness and directly relevant docs listed in the brief. Engine/provider/storage/contracts are frozen. Coordination owns scope/review and `overnight-2026-11-12.md`.
- **Coordination:** source/runtime review before acceptance and local checkpoint. No provider calls, resume, second message, multi-Session work or broad U2 redesign.

## Repository

- Reviewed baseline: `27b69fa` (`engine: checkpoint reviewed Codex desktop baseline`). It includes the existing foundation/UI plus accepted skeleton/Codex work. Accepted durable history is `b9901fe` on `codex/durable-history`, after plan `0089911`. The UI reserve continues on that branch with one implementation writer; no branch switch by coordination.
- The owner authorized local commits at meaningful reviewed package boundaries for the overnight run. Coordination owns staging/commits after source freeze; push/PR remain unauthorized. Keep the single implementation writer and recorded path ownership.

## Handoffs

Newest first. Remove entries older than the last ten.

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

- **2026-11-12, coordination (four Codex corrections authorized).**
  - Independent aggregate/native checks passed, but review confirmed detached work surviving cleanup, unsent answers recorded as Resolved, update-diff line loss and stale CLI discovery on retry. Findings/evidence and acceptance are in `first-codex-brief.md`, R1–R4.
  - Owner authorized the same implementation chat to correct and test them. Preserve the initial delivery and review probes with a separate correction baseline/patch. Coordination waits for the owner's completion notice before re-review; no next slice or commit.

- **2026-11-12, implementation (first Codex delivered).**
  - Production app-server adapter, generated work/Request contracts and native setup/approval/receipt wiring are complete for the agreed first Turn. Fixed a reproduced passive-setup Quit race and workspace retry/canonical-path lockout; evidence is in `first-codex-brief.md`.
  - Final combined check and A1–A6/C1–C6 passed; real L1–L4 passed on the same build, including protected-path allow/deny and Stop after 31s active work. Codex Computer Use verified real keyboard focus/approval and the native folder chooser. Owned processes were reaped.
  - Separate 253-file before baseline, after source manifest/patch and version/build/schema hashes preserve earlier evidence. Spec implemented; step 4 in coordination review. No next slice, new chat, agent or commit.

- **2026-11-12, coordination (first Codex assignment authorized).**
  - Owner requested the prepared package in the existing implementation chat, retaining GPT-6.1 Sol / max. Temporary connected ownership is active; scope remains D-21 to D-23 and `first-codex-brief.md`.
  - Implementation must deliver C1–C6 and L1–L4 evidence before this coordination chat reviews it. No new chat, commit or subsequent slice is authorized.

- **2026-11-11, coordination (first Codex package prepared).**
  - Owner accepted workspace-write/on-request with no extra approval for normal project writes (D-23). `specs/first-codex-turn.md` fixes the bounded first-Turn/file/approval lifecycle.
  - Prepared `first-codex-brief.md`, recorded versioned protocol findings and added separate deterministic/live acceptance policy. No provider code, real-provider calls or application tests ran during this docs-only preparation.
  - Package is ready for assignment, not dispatched. Full live file-write/allow/deny/Stop evidence is required before closing step 4; persistence and other providers remain later work.

- **2026-11-11, coordination (skeleton closed; Codex scope chosen).**
  - Both correction findings closed. The original race now passes 3/3 independent attempts; native A1–A6 passed independently again. Evidence is in `walking-skeleton-brief.md`, coordination acceptance.
  - Owner chose Codex app-server first and included file writing/approval flow (D-21, D-22). Exact permission and Request semantics still need agreement in the next spec.
  - Step 3 is done, step 4 is planning. Implementation is idle; no further work, commit or provider call has been dispatched.
