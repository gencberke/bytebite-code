# M1 journey board

Updated: 2026-11-14. Completion owner: coordinating Codex session. The
[active plan](plans/mock-first-app.md) owns scope/assignment; the
[journey workflow](workflows/journey.md) owns method and evidence classes.

Current boundary: **R0 complete; R1 next**. R2 (all ten walkable mock journeys) is the
first owner-viewing outcome; work then continues toward R6. R7 requires owner
acceptance and packaging authority. A stage below is filled only from observed
evidence; historical real deliveries do not establish today's assembled pass.

## Open the mock

Not available yet. R1 adds `mock.html` and the documented run command. No mock
may open the user's real store or workspace, or start a real provider.

## Journey stages

“Pending owner” is an acceptance gap, not an implementation blocker under the
run assignment. “Not started” means no evidence is claimed. The breadth dossiers below were inspected and integrated at this boundary; their
depth sections remain preliminary and identify missing provider/implementation
evidence before real integration.

| Journey | Research breadth | Research depth | Mock walkable | Mock accepted | Mock complete | Real connected | Real verified | Owner accepted |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| J01 — Launch and providers | [Ready](reference/journey-j01-providers-findings.md) | Preliminary; gaps recorded | Not started | Pending owner | Not started | Codex manual setup only (historical) | Partial baseline; see evidence | Pending owner |
| J02 — Projects and Sessions | [Ready](reference/journey-j02-projects-findings.md) | Preliminary; gaps recorded | Not started | Pending owner | Not started | Projects and same-root promotion (historical) | Partial baseline; see evidence | Pending owner |
| J03 — Conversation and work | [Ready](reference/journey-j03-conversation-findings.md) | Preliminary; gaps recorded | Not started | Pending owner | Not started | Messages, tools and outcomes (historical) | Partial baseline; see evidence | Pending owner |
| J04 — Control ongoing work | [Ready](reference/journey-j04-work-control-findings.md) | Preliminary; gaps recorded | Not started | Pending owner | Not started | Stop only (historical) | Partial baseline; see evidence | Pending owner |
| J05 — Approvals and questions | [Ready](reference/journey-j05-requests-findings.md) | Preliminary; gaps recorded | Not started | Pending owner | Not started | Codex approvals only (historical) | Partial baseline; see evidence | Pending owner |
| J06 — History and recovery | [Ready](reference/journey-j06-recovery-findings.md) | Preliminary; gaps recorded | Not started | Pending owner | Not started | Full history, resume and recovery (historical) | Partial baseline; see evidence | Pending owner |
| J07 — Attachments and editor links | [Ready](reference/journey-j07-attachments-findings.md) | Preliminary; gaps recorded | Not started | Pending owner | Not started | Not connected (historical) | Not implemented | Pending owner |
| J08 — Git and changes | [Ready](reference/journey-j08-changes-findings.md) | Preliminary; gaps recorded | Not started | Pending owner | Not started | Not connected (historical) | Not implemented | Pending owner |
| J09 — Exact Revert (conditional) | [Ready](reference/journey-j09-revert-findings.md) | Preliminary; gaps recorded | Not started | Pending owner | Not started | Not connected; breadth only until owner gate (historical) | Not implemented | Pending owner |
| J10 — Settings and shell | [Ready](reference/journey-j10-settings-findings.md) | Preliminary; gaps recorded | Not started | Pending owner | Not started | Shell only (historical) | Partial baseline; see evidence | Pending owner |

## Package and engine state

| Slice | Owner | State / evidence | Integration |
| --- | --- | --- | --- |
| E1 Settings storage | engine_foundations | Worker checks passed; awaiting coordinator review/integration | Not connected; contract provisional |
| E2 Provider registry/capabilities | engine_foundations | Assigned after E1; shared contract writer | Not connected |
| E3 Automatic provider checks | engine_foundations | Assigned after E2 | Not connected |
| E4 Git capture/diff | engine_foundations | In progress in separate checkout | Not connected |
| E5 Queue/questions | engine_foundations | Assigned | Not connected |
| E6 Claude protocol findings | research_provider | [Findings](reference/claude-protocol-findings.md): CLI 2.1.311, one Haiku 5.5 text stream observed; control wire/peer still incomplete | No adapter claimed |

The engine lane advances one slice at a time where shared code/contracts would
conflict. Research and coordinator mock work run in parallel. Only the coordinator
runs native acceptance, integrates completed work and commits the combined tree.

## Owner review queue

1. PC-01: pin the working fixture revision; see the [complete fixture register](design/mock-first-baseline.md).
2. Walk the ten journeys once R2 is ready; no mock is accepted yet.
3. C3 exact Revert: evaluate cost/provider/recovery findings when available. J09
   stays breadth-only until the owner resolves this gate.

New pending composites and other provisional choices will be linked here as they
are built. The [plan choice register](plans/mock-first-app.md#provisional-choices-awaiting-the-owner)
records alternatives and reversal, without writing new binding decisions.

## Evidence and commits

| Boundary | Identity | Checks / limits |
| --- | --- | --- |
| Documentation checkpoint | `1fd09b7` | Existing work unchanged. `pnpm docs:check` and documentation-checker syntax passed. |
| Product checkpoint / working visual baseline | `0b2c1e7` | Existing work unchanged; clean tree confirmed. `git diff --check` passed. No new acceptance claimed. |
| R0 documentation settlement | `bc31d07` | Permanent journey workflow, board, glossary, mode scoping and 134-state fixture register. Independent continuation review passed; docs/whitespace checks passed. |
| R0 regression baseline | `0b2c1e7` | `pnpm test:native`: skeleton, Codex, history, foundation and continuation passed; PJ3/PJ4 and migration/rollback passed. PJ1/PJ2/PJ5/PJ6 unverified (native chooser not exercised), aggregate exit 1. [Results](../artifacts/native/2026-11-13T23-02-28.223Z/results.json), [Projects](../artifacts/native/2026-11-13T23-02-28.223Z/projects/results.json). Isolated staging cleanup verified; no live-model call. |

Additional focused evidence on the same product checkpoint:
`SPHYRNA_MANUAL_PICKER=1 pnpm test:native --built --projects --case PJ1` passed,
including three actual NSOpenPanel selections through native computer use, visible
Project results and restart persistence. [PJ1 results](../artifacts/native/2026-11-13T23-09-53.334Z/projects/results.json).
PJ2/PJ5/PJ6 chooser coverage remains unverified; the original aggregate remains
unverified rather than being rewritten as a pass.

Captures from earlier work remain in the [parity checkpoint](design/ui-implementation-checkpoint.md).
New capture locations and matched mock/real comparisons are added at their boundary.

Research integration: all ten breadth dossiers are ready in this commit. The
coordinator corrected Orca-only composer replacement, interaction-draft ownership,
M3 appearance leakage and target-design-versus-code evidence qualification before
integration. Pinned reference heads were checked directly. This proves research
availability, not a walkable mock, depth completeness or provider support.

## Current work and next boundary

Coordinator: R0 settlement, baseline recording and independent documentation
continuation review are complete. Review found no blocking issue; its board-link
correction is applied. `pnpm docs:check` and whitespace checks pass. Next: R1 shared source/platform boundary, controllers, deterministic
mock runtime and pilot calibration. Research workers deliver breadth before each
mock journey and depth before its real package. Engine results remain unconnected
until reviewed and integrated; no unfinished delegated edit enters a commit.
