# Status

Updated: 2026-11-14. Current handoff only; [open work](backlog.md),
[delivery order](roadmap.md) and [historical evidence](archive/README.md) own the detail.

## Now

- Active unattended [mock-first M1 run](plans/mock-first-app.md), completion owner:
  coordinating Codex session. Current rung: **R1 in progress**, after R0 `bc31d07`. First viewing
  outcome: R2, all ten walkable journeys; then continue toward R6.
- Existing dirty work was preserved unchanged in documentation checkpoint
  `1fd09b7` and product checkpoint `0b2c1e7`. The clean tree was confirmed.
  Fresh native baseline passed skeleton/Codex/history/foundation/continuation,
  PJ3/PJ4 and migration/rollback. PJ1/PJ2/PJ5/PJ6 remain unverified because the
  native folder chooser was not exercised; aggregate exit 1. A subsequent focused
  PJ1 run passed with three actual native chooser selections; PJ2/PJ5/PJ6 remain
  open. See the board.
- All ten breadth dossiers are integrated and reviewed for scope/evidence;
  depth is preliminary. E6 has one bounded Haiku 5.5 stream observation, not
  interactive-provider parity. E1 awaits assembled review; E4 is in progress.
- [Journey board](journeys.md) owns stage/evidence and owner review state.
  Mock entry is not implemented yet. PC-01 uses `0b2c1e7` as a provisional
  [working visual baseline](design/mock-first-baseline.md); no fixture approval
  or new parity acceptance is claimed.
- Exact Revert remains behind C3 after breadth. Owner choices remain provisional;
  no spec is newly agreed, no fixture approved, and no packaging is authorized.

## Active ownership

| Owner | Exclusive writes | Current work |
| --- | --- | --- |
| Coordinating session | UI/mock, native harness and runs, shared docs, integrations and commits | R1 source/controller boundary and pilot; R2 stays first priority. |
| engine_foundations | Engine, host, generated contracts, engine specs/tests in isolated checkouts | E1 ready, held for review/integration. E4 advancing independently; E2/E3/E5 assigned. Sole generated-contract writer. No native runs. |
| research_core | J03/J05/J02/J04/J07/J10 dossiers in isolated checkout | Breadth first; finished files held for coordinator review. |
| research_provider | E6 findings and J01/J06/J08/J09 dossiers in isolated checkout | Claude facts and journey breadth/depth; no adapter claim. |

No other live writers are assigned by this run. Prior assignments and handoffs
below are historical context. Native acceptance never overlaps; worker writes
are reviewed and integrated before the completion owner commits.

Previous planning handoff (2026-11-14, before this run): an independent review of the mock-first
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
