# M1 journey board

Updated: 2026-11-14. Completion owner: coordinating Codex session. The
[active plan](plans/mock-first-app.md) owns scope/assignment; the
[journey workflow](workflows/journey.md) owns method and evidence classes.

Current boundary: **R1 complete (`141b480`); R2 in progress (3/10 breadth walks)**. R2 (all ten walkable mock journeys) is the
first owner-viewing outcome; work then continues toward R6. R7 requires owner
acceptance and packaging authority. A stage below is filled only from observed
evidence; historical real deliveries do not establish today's assembled pass.

## Open the mock

Run `pnpm dev:mock`, then open `http://127.0.0.1:5177/mock.html`.
The current mock uses the same screens as real mode: send, inspect work/plan/tasks,
answer approval and questions, continue, Stop, switch Sessions, rename and pin. The visible **Mock** tools can
pause/advance time, reset or choose unavailable/failed behavior. URL parameters
`stage=launch|working|approval|question|finalizing|settled`, `profile=ready|unavailable|failure`,
`autoplay=0`, `theme=dark` and `motion=reduced` reopen reproducible seed states.
Use `scenario=pilot` for the original R1 approval-only walk. Reload starts a fresh
seeded world, not the preceding interaction state.

Three breadth journeys are walkable; the ten-journey R2 mock is not complete. The entry uses only in-memory
state and simulated platform actions; it never opens the real store/workspace
or starts a provider.

## Journey stages

“Pending owner” is an acceptance gap, not an implementation blocker under the
run assignment. “Not started” means no evidence is claimed. The breadth dossiers below were inspected and integrated at this boundary; their
depth sections remain preliminary and identify missing provider/implementation
evidence before real integration.

| Journey | Research breadth | Research depth | Mock walkable | Mock accepted | Mock complete | Real connected | Real verified | Owner accepted |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| J01 — Launch and providers | [Ready](reference/journey-j01-providers-findings.md) | Preliminary; gaps recorded | Not started | Pending owner | Not started | Codex manual setup only (historical) | Partial baseline; see evidence | Pending owner |
| J02 — Projects and Sessions | [Ready](reference/journey-j02-projects-findings.md) | Preliminary; gaps recorded | [Breadth walk passed](#r2-projects-and-sessions) | Pending owner | Not started | Projects and same-root promotion (historical) | Partial baseline; see evidence | Pending owner |
| J03 — Conversation and work | [Ready](reference/journey-j03-conversation-findings.md) | Preliminary; gaps recorded | [Breadth walk passed](#r2-conversation-and-questions) | Pending owner | Not started | Messages, tools and outcomes | Partial baseline; see evidence | Pending owner |
| J04 — Control ongoing work | [Ready](reference/journey-j04-work-control-findings.md) | Preliminary; gaps recorded | Pilot Stop | Pending owner | Not started | Stop only | Partial baseline; see evidence | Pending owner |
| J05 — Approvals and questions | [Ready](reference/journey-j05-requests-findings.md) | Preliminary; gaps recorded | [Breadth walk passed](#r2-conversation-and-questions) | Pending owner | Not started | Codex approvals only | Partial baseline; see evidence | Pending owner |
| J06 — History and recovery | [Ready](reference/journey-j06-recovery-findings.md) | Preliminary; gaps recorded | Not started | Pending owner | Not started | Full history, resume and recovery (historical) | Partial baseline; see evidence | Pending owner |
| J07 — Attachments and editor links | [Ready](reference/journey-j07-attachments-findings.md) | Preliminary; gaps recorded | Not started | Pending owner | Not started | Not connected (historical) | Not implemented | Pending owner |
| J08 — Git and changes | [Ready](reference/journey-j08-changes-findings.md) | Preliminary; gaps recorded | Not started | Pending owner | Not started | Not connected (historical) | Not implemented | Pending owner |
| J09 — Exact Revert (conditional) | [Ready](reference/journey-j09-revert-findings.md) | Preliminary; gaps recorded | Not started | Pending owner | Not started | Not connected; breadth only until owner gate (historical) | Not implemented | Pending owner |
| J10 — Settings and shell | [Ready](reference/journey-j10-settings-findings.md) | Preliminary; gaps recorded | Not started | Pending owner | Not started | Shell only (historical) | Partial baseline; see evidence | Pending owner |

## Package and engine state

| Slice | Owner | State / evidence | Integration |
| --- | --- | --- | --- |
| E1 Settings storage | research_provider (assembly) | Combined E1/E2/E5 worker checks passed; held for coordinator review | Not connected; contract provisional |
| E2 Provider registry/capabilities | research_provider (assembly) | Combined checks passed; identity/acknowledgement limits remain explicit | Not connected |
| E3 Automatic provider checks | research_provider | Worker engine/process/contracts checks passed on assembled E1/E2/E5; actual provider-settings mutation remains unwired | Not connected |
| E4 Git capture/diff | engine_foundations | Original capture-boundary gaps fixed and 27 worker Git tests passed; follow-up review found case spelling and linked-worktree permission gaps, fixes in progress | Not connected |
| E5 Queue/questions | research_provider | Combined E1/E2/E5 checks and generated contracts passed in isolated checkout | Not connected |
| E6 Claude protocol findings | research_provider | [Findings](reference/claude-protocol-findings.md): CLI 2.1.311, one Haiku 5.5 text stream observed; scripted peer passed worker checks, held for integration; live interactive fidelity remains unverified | No adapter claimed |

Engine slices use isolated checkouts; one owner writes generated contracts and
the coordinator resolves overlapping engine edits before integration. Research and coordinator mock work run in parallel. Only the coordinator
runs native acceptance, integrates completed work and commits the combined tree.

## Owner review queue

1. PC-01: pin the working fixture revision; see the [complete fixture register](design/mock-first-baseline.md).
2. Walk J02/J03/J05 now, then all ten once R2 is ready; no mock is accepted yet.
   Review the pending conversation-artifacts finalizing/usage-unavailable designs
   and PC-02 question cancellation; see [comparison](design/mock-first-calibration.md#j03j05-breadth-comparison).
3. Review J02 managed launch, project-adoption and workspace/title notices; PC-03/PC-04 cover conflict choices and shared roots. [Comparison](design/mock-first-calibration.md#j02-breadth-comparison).
4. C3 exact Revert: evaluate cost/provider/recovery findings when available. J09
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

## R1 structure and pilot evidence

Source boundary, shared controller/cache, injected clock and isolated mock entry
are implemented. Five `pnpm test:app` checks pass; independent review reproduced
and closed R1-CR1 (follow-up options) and R1-CR2 (workspace reservation), proving
the added test fails when each fix is removed. The late-send/navigation and reset
checks pass. The existing indexed-detail cost check passes: 300 active Item
notifications, zero old Item notifications and zero timeline invalidations.

- Initial mock attempt [23:28](../artifacts/native/2026-11-13T23-28-27.107Z/mock/pilot/result.json)
  failed at an incorrect Stop selector after successful approval/settlement.
  The harness now waits for follow-up admission, uses the actual action label,
  and captures failures before navigating back for host cleanup.
- Final [mock pilot](../artifacts/native/2026-11-13T23-42-31.244Z/mock/results.json)
  passes; native store unchanged and provider trace empty. Binary SHA-256
  `4783eed7b45dd624649aefc6fa778a2f8684515b3320dcb20477184220c56a29`.
  An earlier 23:36 run mislabeled its host metadata as “no mocks”; the
  final runner metadata correctly labels the simulated entry. Independent
  inspection also found theme-transition captures were taken too early; the
  harness now drains finite animations like the real parity harness.
- [Real aggregate](../artifacts/native/2026-11-13T23-33-43.683Z/results.json)
  matches the before baseline: skeleton/Codex/history/foundation/continuation,
  PJ3/PJ4 and migration/rollback pass; PJ1/PJ2/PJ5/PJ6 chooser coverage unverified,
  aggregate exit 1. Binary SHA-256
  `b37791da957f3be9ffc71a9eb9e6fb23cb31f6ef13dba3bea99d6c95cd3900dd`.
  Subsequent source changes affect only mock scope text and tool placement.
- Focused [PJ1](../artifacts/native/2026-11-13T23-38-08.406Z/projects/results.json)
  passes with three actual native NSOpenPanel selections, visible Projects,
  duplicate-root handling and restart checks on the final R1 binary.
- Real [main captures](../artifacts/native/2026-11-13T23-37-11.766Z/ui-parity/main/result.json)
  and [approval captures](../artifacts/native/2026-11-13T23-37-42.944Z/ui-parity/approval/result.json)
  pass. [Calibration](design/mock-first-calibration.md) records comparison and
  differences in scenario data, separately from owner acceptance.
- UI types/build, lint, touched-file format, docs and whitespace pass.
  Repository `pnpm format:check` still flags the unchanged
  `src/fixtures/fixture-gallery.tsx` checkpoint formatting; no fixture was edited.

## R2 conversation and questions

J03/J05 breadth is walkable in the `ui: Make conversation and question journeys
walkable` commit. First/follow-up work, plan/tasks, required single choice/free
text, optional multiple choice, navigation-preserved answers, submitting,
finalizing, reported usage/context, cancellation and failure are simulated.
A failed tool can coexist with a successful Turn. Stop immediately closes
answerability; its late response cannot change the interrupted outcome.

- Eight `pnpm test:app` behavior checks pass. Independent Sol review closed CR1
  (answer accepted immediately after Stop); the regression fails without the fix.
- [Native pilot + conversation](../artifacts/native/2026-11-13T23-56-51.013Z/mock/results.json)
  pass; store unchanged and provider trace empty. Binary SHA-256
  `2d51ed552778ee7144457b8c8db72e14c391a46bac48cf9fdcabc4401c2e643e`.
  The first [conversation attempt](../artifacts/native/2026-11-13T23-52-27.481Z/mock/conversation/result.json)
  failed because the usage assertion searched assistant text instead of the
  usage surface; the visible behavior was preserved and the selector corrected.
- [Affected real approval flow](../artifacts/native/2026-11-13T23-58-23.062Z/ui-parity/approval/result.json)
  passes on the same binary. Questions/progress stay absent without capability.
- UI types/build, lint, touched-file formatting, docs and whitespace pass.
  Independent visual comparison has no open findings; [limits and captures](design/mock-first-calibration.md#j03j05-breadth-comparison).

This is breadth, not mock-complete or real-connected evidence for questions,
plans or usage. Unconfirmed operations, expired/uncertain questions, restart
answerability and full-motion/keyboard/narrow-window comparison remain for depth.
New fixtures remain pending; no owner acceptance is claimed.

## R2 Projects and Sessions

J02 breadth is walkable in `ui: Make project and session journeys walkable`.
New projectless Sessions get separate simulated workspaces. The Session menu
opens an existing/new Project move preview, requires an explicit conflict choice,
then updates workspace/membership while preserving identity, provider reference
and history. Generated titles never replace a later manual rename; unavailable
title models keep the first-message fallback. Missing folders, busy deletion,
move failure/recovery and unsupported continuation are reachable in Mock tools.

- Fourteen app checks pass. Independent code review closed stale selected
  workspace, missing-Project first-message admission and shared-root move findings.
  The actual integration regressions fail when each fix is removed in memory.
- [Combined pilot, conversation and Projects walks](../artifacts/native/2026-11-14T00-25-42.275Z/mock/results.json)
  pass; native store unchanged, zero provider traffic, staging cleanup verified.
  Binary SHA-256 `adf236b383fe5bc6070260944ee3c9df1df341e5ef7a236e64cc9e59b6a578da`.
- [Affected real PJ3](../artifacts/native/2026-11-14T00-25-00.544Z/projects/results.json)
  passes on binary `b5a4638dc77d7680db3c28709506e00669c9e2afe060864a1cff89bcc9caa347`.
  Later changes affect mock adoption title mapping and new pending fixture exports only.
- UI types/build, lint, touched-file format, docs and whitespace pass. Existing
  indexed-detail cost remains bounded. [Visual comparison](design/mock-first-calibration.md#j02-breadth-comparison)
  is separate from owner acceptance and real move support.

Retained failed attempts: 00:10 invalid descendant selector; 00:10:50 Rename
clicked through the driver; 00:11:57 stale workspace (fixed); 00:13:57 and
00:19:56 new-Session selectors (reused the existing helper); 00:16:34 and 00:19:05
unsuccessful autofocus corrections (reverted); 00:18:14 build failed during that
reversion; 00:21:11 native select default action absent; 00:22:51 missing-folder
assertion read body text instead of the visible composer placeholder. Results
remain under their timestamped `artifacts/native/2026-11-14T…` directories.
No behavior assertion was weakened to claim success.

The driver explicitly calls `el.focus()` after `el.click()`, explaining why
Rename loses its editor under that driver. Existing native tests already use
keyboard Rename. Selects use the real DOM control's change event; physical
pointer/select behavior is unverified. Narrow/long-list and motion-sequence
review, partial filesystem recovery and actual provider continuation at another
root remain for depth/real integration. Only in-memory merges are established.

## Current work and next boundary

R1 is complete at `141b480`; J03/J05 breadth at `2d280fe`; J02 at this boundary.
Advance R2 with J04, then J06/J01/J08/J10/J07/J09. Completed depth research and
E1/E2/E3/E5/E6 assembled worker outputs are held for coordinator review/integration.
E3 remains partial without concrete provider settings and persisted account
identity. E4 follow-up review fixes proceed independently. Generated contracts
have one worker writer; native runs have one coordinator owner.
