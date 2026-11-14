# Status

Updated: 2026-11-14. Current handoff only; [open work](backlog.md),
[delivery order](roadmap.md) and [journey evidence](journeys.md) own the detail.

## Now

- Active [mock-first M1 run](plans/mock-first-app.md), completion owner:
  coordinating Codex session. **R1 complete (`141b480`); R2 is 7/10 breadth walks (J01–J06, J08).**
  J10 is next, then remaining breadth and R3–R6.
- `pnpm dev:mock` opens the shared-screen mock at
  `http://127.0.0.1:5177/mock.html`. It uses an isolated in-memory world; no real
  provider, app store or workspace. The ten-journey mock is not complete yet.
- Seventy app checks plus two review regressions pass. J08 native breadth
  and affected real main parity pass; the later mock-only large-patch fix also passes; independent code/design
  review closed both findings. Earlier six combined mock cases and final J01 pass.
  Real aggregate's physical PJ2/PJ5/PJ6 chooser gaps remain. The
  [board](journeys.md#r2-git-and-changes) records identities and limits.
- All ten breadth dossiers are integrated. Depth research and the E1/E2/E3/E5/E6
  assemblies are held for coordinator integration; E3 remains partial and its passive-check fixes have independent review closure; E4 review
  fixes are closed in its isolated checkout. No worker pass means app-connected.
- PC-01 preserves `0b2c1e7` as the provisional working fixture baseline. Existing fixtures
  are unchanged; new conversation-artifacts, project-adoption/workspace notices,
  work-control dock, history/recovery, provider management, changes boundary/capture feedback and PC-02–PC-08 are pending owner review. Exact Revert stays breadth-only at C3;
  specs stay draft, and packaging is unauthorized.

## Active ownership

| Owner                   | Exclusive writes                                                                 | Current work                                                                                                                      |
| ----------------------- | -------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------- |
| Coordinating session    | UI/mock, shared native harness/runs, board/status/plan, integrations and commits | J10 and remaining R2 breadth.                                                                                                     |
| engine_foundations      | Git capture crate/spec/tests in isolated checkout                                | E4 frozen; review closed, 33 Git checks executed and one conditional skip.                                                        |
| research_provider       | Engine/provider/host and generated contracts in isolated checkout                | Assemblies frozen; E3 passive probe fixes reviewed. Settings/account identity remain unconnected. Sole generated-contract writer. |
| provider_journey_review | Read-only, complete                                                              | J08 code/design review closed; both findings verified.                                                                            |
| mock_changes_domain     | Three new nonvisual J08 source/test files in isolated checkout                   | Integrated J08 source; coordinator owns combined checks.                                                                          |
| mock_provider_domain    | Three new nonvisual J10 source/test files in isolated checkout                   | Frozen, six focused checks; held for integration.                                                                                 |
| mock_attachments_domain | Three new nonvisual J07 source/test files in isolated checkout                   | Frozen, seven focused checks; held for integration.                                                                               |
| admission_probe         | Adapter/provider admission and necessary engine callers in isolated checkout     | Closing synchronous version-probe cwd/process ownership gap; no contracts or UI writes.                                           |
| provider_probe_review   | Read-only, complete                                                              | E3 passive version-probe fix closure; 11 scripted checks passed.                                                                  |

E4 independent follow-up review: `git_capture_review` (read-only).

Native acceptance never overlaps. Coordinator checks decisive evidence and the
assembled tree before local commits. No push/tag/PR. The checkpoint commits were
`1fd09b7` (docs) and `0b2c1e7` (product); R0 is `bc31d07`. Prior implementation
and parity records remain in [archive](archive/README.md) and the
[parity checkpoint](design/ui-implementation-checkpoint.md).
