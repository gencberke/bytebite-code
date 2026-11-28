# Paged history: delivery brief

Historical record, archived 2026-11-28. [GEN-11](https://linear.app/gencberke/issue/GEN-11)
records the accepted history scope, and [GEN-13](https://linear.app/gencberke/issue/GEN-13)
records the later combined review. Use the [current spec](../specs/paged-history.md)
and [contract](../specs/paged-history-contract.md) for implementation. The dated
assignments and limits below describe their original revision.

Status: draft, 2026-11-13. The owner rejected the broad paging visual draft and
clarified the requested UX: latest 2–3 Turns initially, then one preceding Turn
loads at the scroll top with a small indicator and no reading-position jump.
The replacement [draft](../design/paging-states.md) shows only this flow. The
spec/contract are technical drafts, not blanket agreement or an implementation
dispatch. The old body-navigation/copy/render-index expansion is withdrawn.
Documentation correction owner: Codex; ownership is released after the focused
document/preview checks. A2 integration is assigned to the coordinating session under the recovery plan.

D-42 update, 2026-11-14: retained technical draft and acceptance obligations.
Current sequencing/ownership is in [Architecture recovery](../archive/architecture-recovery-2026-11-15.md),
not the historical mock-first assignment. No new execution authority follows
from this draft; reconcile current checkpoints at A1 before product changes.

## Recovery input and implementation review

Current assignment and ownership are in [status](../status.md) and the
[recovery plan](../archive/architecture-recovery-2026-11-15.md), not this retained technical draft.
The earlier mock-first execution/commit allowances are superseded. Delegates
released their paths; the owner subsequently assigned A2 integration and
scripted-native verification to the coordinating session.

Preserved engine checkpoint a1c1e08 (codex/r5-paging-runtime-pause) and shared UI
checkpoint 7f04f26 (codex/r5-paging-consumer-pause) share ancestor d7caedb.
Their product changes are now assembled in the authoritative checkout under A2;
selected first-flow evidence is on the [journey record](../journeys.md#a2-first-assembled-native-history-and-message-flow).
This does not close full paging acceptance. The latest
[pause handoff](../journeys.md#owner-requested-pause-after-mounted-consumer-checks)
and [preservation manifest](../../artifacts/recovery/2026-11-14-worktree-preservation/manifest.json)
retain source identities, review evidence and archive limitations.

A1 mapped the sources and A2 now exercises their first assembled path. Preserve
these existing obligations:

- A2 source migrates v6/v7 to canonical v8; migration preserves settings, provider/runtime
  ownership, history, receipts and all supported older stores.
- Automatic launch checks remain J01 behavior. PH1 forbids extra provider traffic
  from selecting/reading history, without removing legitimate launch checks.
- Restart pauses accepted queued work. Historical question receipts preserve
  submitted answers and uncertainty; full actionable questions remain in control
  state independent from loaded history.
- The final reply is the last completed assistant Item of a terminal Turn.
  Workspace occupancy includes finishing cleanup and required settlement.
- Bounded large work/output/diff rendering, anchors, ordinary Markdown and exact
  whole-content copy remain. No body navigator, clipboard redesign, silent
  truncation or eager full-history compatibility fallback is selected.
- A special giant-Markdown renderer is outside M1; the owner's hundred-page
  single-message clarification does not remove ordinary output/diff/read bounds.

Implementation review state: **review required for the combined cutover**.
2026-11-15: still review required after the GEN-11 initial-read Retry and
nested-anchor failure corrections. The dated self-checks and native results are
in the [journey record](../journeys.md#gen-11-and-gen-12-review-corrections);
these do not replace the outstanding combined implementation review.
Prior independent isolated reviews closed storage/recovery/transition and
controller/mounted-consumer findings at their recorded boundaries; see
[B2/controller](../journeys.md#b2-process-closure-and-controller-recovery--2026-11-14)
and [mounted consumers](../journeys.md#mounted-consumer-corrections--2026-11-14).
R5-J06-R1 through R17 and their red/green limits remain recorded there. A2 now records selected assembled native behavior and scoped independent visual
comparison in the journey record. A4's [completion record](../journeys.md#a4-foundation-completion)
adds all 15 assembled native PH1–PH9 cases, large-output/diff revisions, nested
and near-budget anchors, exact clipboard and actual resource measurements.
No new implementation review, performance target, approved fixture identity or
owner acceptance is claimed. Source-fixed, behavior-verified, independently
compared and owner-accepted states remain distinct.

## Goal and entry points

Deliver [paged-history.md](../specs/paged-history.md) through the exact seam in
[paged-history-contract.md](../specs/paged-history-contract.md). Cold completed history and receipts stay out of
startup memory, and a long Session/Turn/body remains browsable with bounded reads
and retained pages. Current work and approvals stay usable while reading history.
The owner accepted first-access detection of cold corruption (D-34).

Read [AGENTS.md](../../AGENTS.md), [status.md](../status.md), [working-agreement.md](../working-agreement.md), [testing.md](../testing.md), the spec and
contract, then the relevant parts of [architecture.md](../architecture.md) and D-24–D-27/D-32–D-34.
Existing implementations remain evidence, not a requirement to preserve complete
Session arrays. [t3code-history-paging-findings.md](../reference/t3code-history-paging-findings.md) records the reference
without requiring either implementer to reopen or copy it.

## Path ownership

The table allocates responsibilities, not mandatory separate sessions. One
session may hold all rows. With multiple writers, record actual session/path
assignments and one completion owner before implementation; explicitly transfer
ownership before crossing another writer's paths. No model is prescribed.

| Owner | Writes | Does not own |
| --- | --- | --- |
| Engine implementation | `crates/`, `apps/desktop/src-tauri/`, `apps/desktop/src/generated/`, real-store/migration/contract tests, engine spec/architecture notes | UI components, screen mapping, layout, copy or scroll implementation unless also assigned UI ownership |
| UI implementation | `apps/desktop/src/` except generated contracts; associated fixtures and `docs/design/`; `tests/session-detail-cost.mjs` when its consumer changes | Rust contracts, generated type edits, SQLite, provider adapters or migration unless also assigned engine ownership |
| Integration / completion owner: name at dispatch; may be either implementer or the one session holding both roles | `tests/native/paged-history.mjs` case helpers, the PH case map in `tests/native/ui-parity.mjs`, `scripts/native-acceptance.mjs`/aggregate registration, necessary existing native-harness updates, selected combined checks and [testing.md](../testing.md) evidence | Claiming native/visual acceptance from headless tests or changing UI product behavior merely to make a test pass |

[paged-history-contract.md](../specs/paged-history-contract.md), this brief, [status.md](../status.md), [roadmap.md](../roadmap.md),
[decisions.md](../decisions.md), [glossary.md](../glossary.md), [README.md](../specs/README.md) and the acceptance
record are shared: name one writer before editing. The UI owner supplies supported
UI actions/state observations to the integration owner; native scenario ownership
may be explicitly reassigned, never assumed concurrently. No worker may revert
the other track's changes. Use separate branches/worktrees for substantial parallel
code work; one session holding both roles needs no artificial worktree split.
No automatic commit/push/PR permission follows from this brief.

## Engine work

1. Reconcile and confirm the draft contract with the UI implementer before code diverges. Define
   the Rust read/page/text/error types and generated TypeScript, the wire budgets,
   epoch/sequence semantics and metadata/fragment projections. Supply semantic
   wire examples for empty, older/newer, partial Turn, large body, stale content,
   deleted Session and stream gap. They are contract fixtures, not fake product IPC.
2. Capture genuine schema-v4 migration fixtures from the accepted engine (include
   pending/submitted Requests, unfinished Items, receipts and continuation refs).
   Implement the next atomic schema migration, bounded headers/text storage,
   indexes, stable Request/part positions, next-position and overview metadata.
   Preserve read order and all existing content/durability/ownership guarantees.
3. Replace eager `HistoryStore::load` and resident full Session arrays. Keep
   summary/control/runtime state separately. Query indexed recovery candidates
   and command receipts; validate duplicate receipts again after version preflight.
   Organization, cold continuation and deletion must not hydrate history.
4. Implement consistent bounded page/chunk reads and an active-state overlay,
   with current revision data for unfinished text. Enforce the bounds before
   deserializing giant bodies. Evict any historical engine cache; a cache is not
   necessary if indexed reads suffice. Preserve provider-owned active state and
   response permits until lifecycle rules permit release.
5. Project live updates through the new seam. Do not move provider-native
   normalization into the UI. Split oversized fragments in order and preserve
   UTF-8/output trimming, completion replacement and overview correctness. Keep
   the engine independent of Tauri; run host reads off the window thread.
6. Run affected engine/contract/migration checks and provide the generated files, API
   examples, read-cost measurements and known limitations to the UI owner (or
   use them directly in the same session). Final code
   cutover waits for the actual UI consumer; no new schema combined with an
   accidental full-detail production fallback is an acceptable intermediate release.
N6 continues to guard writes proportional to changed entities. If new overview
metadata or split source/index storage requires additional writes for the affected
Turn/Item, update those exact expected tables/rows with measured evidence; do not
relax the audit to allow unrelated historical rewrites or skip it. PH9 is the
complementary read/memory check, not a replacement for N6.

## UI work

Start from the spec and contract above, plus [ui-parity.md](../workflows/ui-parity.md),
[STYLEGUIDE.md](../design/STYLEGUIDE.md), [ui-implementation-checkpoint.md](../design/ui-implementation-checkpoint.md) and existing
Session/Turn/composer/Request composites. Engine capabilities and view types stay
separate. Contract names/shapes are not independently reinvented in screen code.

Before the engine is available, prepare view types and fixture states for:

- initial history loading, latest page and exhausted older/newer edges;
- loading/retry at an edge while current content stays visible;
- partially loaded Turn work/notices/receipts, with truthful counts and final reply;
- large message/output/file-list/diff chunks, including partial/empty/error and
  the distinct existing output-truncation marker;
- reading older history while new work/approval arrives, returning to the live
  end, cache eviction/reload and anchor-preserving resync;
- deleted Session, stale request results and the agreed storage-error state;

These are product fixture states only; do not add production bridge mocks. New
visible states follow D-32 and receive fixture/app capture pairs and independent
design review through the UI workflow. This brief selects no colors, layout,
wording, loading affordance or new standalone screen.

Once generated contracts and the real engine read path are available:

1. Replace `SessionDetailState`'s complete-array assumption with indexed resident
   pages, text ranges and independent control state. Implement the contract's
   page-local fences, bounded pending buffers, selection/resync generations,
   stable insertion and deletion invalidation.
2. Map Turn overviews into existing composites. Never infer latest model, active
   status, final reply, total work or lost-content notices from the loaded subset.
   Read only visible messages and expanded/needed work, Request, notice and file
   pages. Fetching a page never repeats `SelectSession` or clears a draft/unread.
3. Preserve the viewport anchor on prepend, streaming, body reflow and eviction.
   Follow new output only at the live end. Maintain a bounded virtualized history
   and body window; no full-history accumulator hidden behind a virtualized DOM.
   Show only a small loading indicator at the top edge while the preceding Turn
   loads; preserve ordinary message/work/diff rendering and existing copy behavior.
   Large-content read/render details remain draft, not new visible navigation.
4. Keep the actionable approval area and composer bound to control state while
   history scrolls. Switching/reloading still opens the latest page as specified;
   do not add durable scroll preferences, search or a new receipt inspector.
5. Provide native acceptance actions/selectors and fixture/parity evidence to the
   integration owner. Report UI build/fixture checks separately from real-app PH
   results; no feature is complete from screenshots or typecheck alone.

## Dependency order and integration gate

1. Review the new visual drafts with the owner before application work (D-38),
   pin the approved references and explicitly assign implementation. Preserve
   the accepted behavior/spec and confirm one contract revision before work.
2. Engine work publishes generated contract shapes/examples. UI work may prepare
   approved fixture/view states while storage/read semantics are implemented.
   One session may do these steps sequentially or several may split them.
3. Connect client state and screen mappings to working real reads with measured
   invariants. With separate sessions, record and confirm the handoff; in one
   session, continue under its assigned UI responsibility.
4. One completion owner runs PH1–PH9 and selected quality, engine, detail-stream
   and retained native regressions on the assembled implementation, using
   [change impact](../testing.md#select-checks-by-change-impact). Paging changes
   storage, startup, history projections and live controls: explicitly map
   affected A/C/H/N/T/PJ invariants to the chosen scenarios, including migration,
   rollback, restart, continuation, approval/Stop and resync where affected.
   Use genuine folder input for selected chooser cases. A result from separate
   passing slices is not integration evidence, even if all their suites passed.
5. The UI owner completes visual parity for the new states before owner UI testing.
   Record functional, visual and owner-seen status separately, then mark the spec
   implemented only when its required evidence is complete.

Existing UI resync finding TEST-6 intersects PH4/PH5: its gap-recovery fix and
native proof belong to the UI/integration responsibilities, including when the
same session owns engine work. Existing unrelated format/parity debt stays explicitly reported.

## Verification boundaries

- Primary PH1–PH8 proof is the running native app with external scripted peers.
  Headless checks force the exact races, duplicate IDs and transaction failures
  that UI input cannot schedule. Regression tests must fail without the change.
- PH9 uses real SQLite and actual read methods, with many small Sessions and one
  very long Session/Turn; include a body larger than the page/cache budget. Count
  rows/materialized bytes before serialization, inspect query plans, verify no
  read creates SQL writes, and measure cache release and streaming delay. A
  response-size check alone is insufficient.
- PH2 records the anchor entity/content offset and its viewport offset before
  and after prepend/eviction/reflow; use a small explicit CSS-pixel tolerance in
  the native fixture. Record retained pages/bytes and rendered nodes so apparent
  scroll stability cannot conceal an ever-growing backing array.
- Choose focused commands for the assembled implementation. Its broad shared
  impact may justify `pnpm check`, but this is not an automatic package gate;
  record the reason if selected and do not rerun its included `pnpm test:engine`
  unchanged. Use `SPHYRNA_MANUAL_PICKER=1` with actual input for selected Project scenarios.
  The native PH cases are registered in the normal deterministic aggregate.
  `pnpm test:native --built --paged-history` runs their deduplicated native cases;
  `--case PH1` through `PH9` select a requirement's native portion, or use a named
  case such as `--case history-resync`. Real-store decode/rollback/latency checks
  remain engine checks; native aliases do not claim those measurements by themselves.
- No live model calls are authorized by this document-only planning request.
  Retain existing live evidence; propose a specific bounded live check only if
  implementation changes provider lifecycle/durability beyond what scripted
  continuation and recovery prove. Do not spend model calls to test scrolling.

Each track's report gives changed paths, checks/evidence, remaining gaps and any
contract deviation. Final evidence records one source/build identity, every PH
case as passed/failed/unverified, migration/rollback, read/memory measurements,
physical input and visual limits. No retention or automatic cleanup is introduced.

## Documentation and draft checkpoint — 2026-11-13

The earlier D-38 document/design pass was completed before owner review and is
now superseded by the correction below. Application implementation is still
unassigned and awaits the owner's review of the new pictures. Spec/contract,
decision and owning navigation/status documents were updated; no application,
generated-contract, schema, approved fixture or provider code was changed by
this task. Existing concurrent UI work and its D-37 decision were preserved.
Temporary documentation/design ownership is released.

The draft fragment SHA-256 is
`59dfdea75ea5d7f7845346d58902df706689ea5c87d4e1a33bcb319dd56de078`.
Its source, standalone preview, check script, captures and
[results](../../artifacts/paging-design/preview-results.json) are under the
ignored `artifacts/paging-design/` directory. Reproduce with
`uv run --no-project --with playwright python artifacts/paging-design/check-preview.py`.
The script uses local headless Chrome, not the Sphyrna binary or native WebKit.

- `pnpm docs:check` and documentation whitespace checks passed.
- All eight draft states were captured in light/dark and fit at 736/320 px.
  Local Retry, body/diff navigation, current approval/Stop, return to latest,
  copy preparation/error/cancel/retry/limit and resync actions passed. Sample
  anchors stayed within 1 CSS px in the older-read, approval and resync probes;
  reduced/full-motion loading states behaved as selected. No page script errors
  were observed. Initial preview probes needed corrections to their panel/text
  expectations; these were harness mismatches, not reclassified product passes.
- These are preview-only results, not PH acceptance, actual scroll virtualization,
  bounded parsing/index evidence, actual clipboard behavior, implementation
  review, independent native design comparison or owner visual acceptance.
  No native/engine/live-provider run or commit was made for this task.

Owner correction (2026-11-13): the owner rejected these eight-state pictures and
clarified only normal upward history loading with a small top-edge indicator.
The prior preview checks above remain evidence of the rejected prototype only;
they are not owner acceptance. Body-part navigation, copy jobs/limits and the
semantic-render-index extension are withdrawn from the active plan. Review the
replacement simple-flow draft and reconcile the remaining technical draft before
assigning the integrated implementation.

Replacement preview checkpoint (2026-11-13): one conversation, three initial
Turns, a small top-edge spinner/message, then one older Turn prepended. Source
SHA-256: `07b6260b40b13ada973be943f94e89b710d5b7f0dbfb6357a935ee0e53daabfe`.
Headless Chrome checks passed at 736 px light/dark and 320 px light: three initial
rows, visible loading indicator, four rows in correct order, indicator removed,
and anchor preserved within 1 CSS px before further scrolling. The outside demo
action also passed. Captures and [results](../../artifacts/paging-design/upward-loading/preview-results.json)
are preview-only; no native/engine/provider behavior or owner visual acceptance
is claimed. Documentation navigation/whitespace checks passed. Temporary
documentation correction ownership is released; application code remains untouched
by this task and implementation remains unassigned.
