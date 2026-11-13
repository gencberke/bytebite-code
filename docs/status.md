# Status

Updated: 2026-11-14. Current handoff only; [open work](backlog.md),
[delivery order](roadmap.md) and [journey evidence](journeys.md) own the detail.

## Now

- Active [mock-first M1 run](plans/mock-first-app.md), completion owner:
  coordinating Codex session. **R1 complete, including independent code/design and
  permanent-document continuation reviews.** R2 (all ten walkable journeys) is next, then R3–R6.
- `pnpm dev:mock` opens the shared-screen pilot at
  `http://127.0.0.1:5177/mock.html`. It uses an isolated in-memory world; no real
  provider, app store or workspace. The ten-journey mock is not complete yet.
- Five controller/world checks, native mock pilot, real parity main/approval and
  physical-picker PJ1 pass. Real aggregate matches the before baseline; PJ2/PJ5/
  PJ6 physical chooser gaps remain. [Board](journeys.md#r1-structure-and-pilot-evidence)
  records results, build identities and formatting limitation.
- All ten breadth dossiers are integrated. Completed depth research and E1/E4/E6
  code are held for coordinator integration. No worker pass means app-connected.
- PC-01 preserves `0b2c1e7` as the provisional working fixture baseline. No fixture
  has changed or been approved. Exact Revert remains breadth-only behind C3;
  specs stay draft, and packaging is unauthorized.

## Active ownership

| Owner | Exclusive writes | Current work |
| --- | --- | --- |
| Coordinating session | UI/mock, shared native harness/runs, board/status/plan, integrations and commits | J03/J05 and remaining R2 breadth. |
| engine_foundations | Engine/host and generated contracts in isolated checkout | E1 held; E2 registry/capabilities in progress, then E3. Sole generated-contract writer. E4 held separately. |
| research_provider | Queue/question Rust contracts, engine/provider/adapter and tests in separate checkout | E5; no generated TypeScript writes. E6 research/peer held for integration. |
| r1_code_review | Read-only, complete | R1 code/design/continuation review passed; released. |

Native acceptance never overlaps. Coordinator checks decisive evidence and the
assembled tree before local commits. No push/tag/PR. The checkpoint commits were
`1fd09b7` (docs) and `0b2c1e7` (product); R0 is `bc31d07`. Prior implementation
and parity records remain in [archive](archive/README.md) and the
[parity checkpoint](design/ui-implementation-checkpoint.md).
