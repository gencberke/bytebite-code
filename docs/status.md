# Status

Updated: 2026-11-14. Current handoff only; [open work](backlog.md),
[delivery order](roadmap.md) and [historical evidence](archive/README.md) own the detail.

## Now

- Codex multi-Session foundation, continuation and Project organization have
  accepted functional deliveries. Later hardening has evidence but no passing
  aggregate. Existing dirty UI fixes are source-inspected, not freshly verified.
- The owner rejected the connected UI on 2026-11-13. A first parity pass on the
  dirty tree is captured and reviewed but not accepted; see the
  [checkpoint](design/ui-implementation-checkpoint.md).
- Owner direction (D-40, 2026-11-14): Sphyrna is developed mock-first by journey,
  with research first. The [plan](plans/mock-first-app.md) is queued: it covers
  the move to this structure and M1 delivery as an outcome ladder (safe base,
  structure and pilot, walkable M1 mock, research dossiers, engine foundations,
  real integration, M1 candidate, M1 delivered). Ten M1 journeys and the owner's
  refinements are in D-39; exact Revert keeps its gate. The owner assigned it on
  2026-11-14 as an unattended run with no deadline: one coordinating session
  with subagents, local commits, live turns on two named models. M1 is the
  target and the walkable mock is the first outcome to see.
- Paging's first visual draft was rejected. D-38 now clarifies only ordinary
  upward loading: latest 2–3 Turns, a small top-edge loading indicator, then an
  older Turn prepended without a jump. The [replacement draft](design/paging-states.md)
  awaits review; the technical spec/contract remain draft.
  It remains unimplemented and not dispatched. Claude provider support and
  packaging remain [queued investigations](plans/m1-investigations.md).

## Next work and ownership

| Responsibility | Paths when assigned | Next step |
| --- | --- | --- |
| Engine | `crates/`, `apps/desktop/src-tauri/`, generated contracts, engine specs/architecture | Review the simplified paging draft and reconcile the draft [spec](specs/paged-history.md)/[contract](specs/paged-history-contract.md) before assigning the [plan](plans/paged-history-brief.md). The rejected body-navigation/copy/render-index expansion is withdrawn. |
| UI | Desktop source except generated types; design docs and review adapters | First parity pass captured and reviewed ([checkpoint](design/ui-implementation-checkpoint.md)). D-37 settled UI-6, approval options and the Connection details row. Pending designs are reviewed with mock journeys. PAR-2 and automatic provider checks are agreed, with specs/implementation still needed (D-39). UI-1 needs a host resync hook. The active [mock-first plan](plans/mock-first-app.md) reorders this work by journey. |

These rows describe responsibilities, not live chat reservations. Record actual
writers and one completion owner when starting a task; one session may hold both.
Confirm concurrent writers before editing. This checkout contains existing
uncommitted product work; inspect it rather than relying on an old build hash.

Latest handoff (planning, 2026-11-14): an independent review of the mock-first
plan was accepted by the owner and the plan was rewritten (D-40). Documentation
only: no product source changed, nothing was run except `pnpm docs:check`, and
nothing is committed. The owner then filled in the run assignment. Next: the
coordinating session starts Phase 0 with the checkpoint commits.

Earlier handoff (UI, 2026-11-13): parity fixes for UI-2 to UI-5 and PAR-3/4 are in the
dirty tree, with the owner's D-37 sidebar, approval and launch changes. `pnpm test:native --ui-parity` captures fixture/app pairs. Native and parity
runs passed apart from the unexercised folder chooser (PJ1, PJ2, PJ5, PJ6). Nothing
is committed. Pending: the owner's review of the pairs and the decisions listed in the
checkpoint.
Earlier [startup verification](archive/README.md#startup-simplification-verification) is preserved.
