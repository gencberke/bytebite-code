# Status

Updated: 2026-11-14. Current handoff only; [open work](backlog.md),
[delivery order](roadmap.md) and [journey evidence](journeys.md) own the detail.

## Now

- Active [mock-first M1 run](plans/mock-first-app.md), completion owner:
  coordinating Codex session. **R1 complete (`141b480`); R2 is 2/10 breadth walks (J03/J05).**
  J02 is next, then remaining breadth and R3–R6.
- `pnpm dev:mock` opens the shared-screen mock at
  `http://127.0.0.1:5177/mock.html`. It uses an isolated in-memory world; no real
  provider, app store or workspace. The ten-journey mock is not complete yet.
- Eight controller/world checks, native pilot + conversation, real approval and
  physical-picker PJ1 pass. Real aggregate matches the before baseline; PJ2/PJ5/
  PJ6 physical chooser gaps remain. [Board](journeys.md#r2-conversation-and-questions)
  records results, build identities and formatting limitation.
- All ten breadth dossiers are integrated. Completed depth research and assembled E1/E2/E5/E6
  code are held for coordinator integration; E3 proceeds and E4 review fixes run. No worker pass means app-connected.
- PC-01 preserves `0b2c1e7` as the provisional working fixture baseline. Existing fixtures are unchanged; new conversation-artifacts
  fixtures and PC-02 cancellation are pending owner review. Exact Revert remains breadth-only behind C3;
  specs stay draft, and packaging is unauthorized.

## Active ownership

| Owner | Exclusive writes | Current work |
| --- | --- | --- |
| Coordinating session | UI/mock, shared native harness/runs, board/status/plan, integrations and commits | J02 next and remaining R2 breadth. |
| engine_foundations | Git capture crate/spec/tests in isolated checkout | E4 capture-boundary review fixes; five regressions reproduced. |
| research_provider | Engine/provider/host and generated contracts in isolated checkout | E1/E2/E5/E6 assembly frozen; E3 in progress. Sole generated-contract writer. |
| r1_code_review | Read-only, complete | J03/J05 code/design review passed; E4 re-review follows fixes. |

Native acceptance never overlaps. Coordinator checks decisive evidence and the
assembled tree before local commits. No push/tag/PR. The checkpoint commits were
`1fd09b7` (docs) and `0b2c1e7` (product); R0 is `bc31d07`. Prior implementation
and parity records remain in [archive](archive/README.md) and the
[parity checkpoint](design/ui-implementation-checkpoint.md).
