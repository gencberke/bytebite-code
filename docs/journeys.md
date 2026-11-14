# M1 journey board

Updated: 2026-11-14. Completion owner: coordinating Codex session. The
[active plan](plans/mock-first-app.md) owns scope/assignment; the
[journey workflow](workflows/journey.md) owns method and evidence classes.

Current boundary: **R4 complete at `bc81003`; R5 default-Codex slice committed at `e02c173`; durable queue committed at `b91292e`; J05 conditional subset committed at `c78501b`; J06 mock selection depth committed at `9c89044` after verification and independent review**.
The walkable mock is ready for owner review; the run is paused at the owner’s request.
See the [current pause handoff](#owner-requested-pause-after-mounted-consumer-checks). R7 requires owner
acceptance and packaging authority. A stage below is filled only from observed
evidence; historical real deliveries do not establish today's assembled pass.

## Current scope after owner deferral

Owner direction, 2026-11-14 ([D-41](decisions.md#d-41-defer-session-to-project-move-and-exact-revert-beyond-m1)):
Session-to-Project move/adoption and J09 exact Revert are deferred beyond M1.
Backlog PAR-2-MOVE and U-16 retain them; C3 is closed by deferral. The completed
ten-journey R2 mock, research, captures and existing same-root promotion remain
evidence for their recorded builds. They do not create a new M1 delivery gate.
Managed projectless launch, ordinary Project/Session organization, C1 checkpoints
and C2 Turn diffs remain in scope. This docs-only scope update changes no product
code or fixtures and claims no new behavior, visual or owner acceptance.
`pnpm docs:check` and `git diff --check` pass. A read-only continuation check
found stale D-16 and current-boundary wording; both now point to the deferral.

## Open the mock

Run `pnpm dev:mock`, then open `http://127.0.0.1:5177/mock.html`.
The current mock uses the same screens as real mode: send, inspect work/plan/tasks,
answer approval and questions, queue/delete, steer, change future work options,
continue, Stop/resume, switch Sessions, rename and pin. The visible **Mock** tools can
pause/advance time, reset or choose unavailable/failed behavior. URL parameters
`stage=launch|working|approval|question|finalizing|settled`, `profile=ready|unavailable|failure`,
`autoplay=0`, `theme=dark` and `motion=reduced` reopen reproducible seed states.
Providers are checked automatically; the bottom-left Settings button opens General, Session view and provider
management. Mock tools can simulate each provider failure. `checks=ready` is an
explicit harness preset that skips startup checking for unrelated journeys.
Use `scenario=pilot` for the original R1 approval-only walk. Browser reload starts
a fresh seeded world. Mock tools also provide **Reload renderer** (recreate the
controller over the same world) and **Restart app** (simulate interruption and
recovery). These development actions do not establish real process persistence.

All ten breadth journeys passed the assembled R2 walk. The entry uses only in-memory
state and simulated platform actions; it never opens the real store/workspace
or starts a provider.

## Journey stages

“Pending owner” is an acceptance gap, not an implementation blocker under the
run assignment. “Not started” means no evidence is claimed. The breadth and depth dossiers below were inspected and integrated. Source traces
identify missing provider and integration evidence; research readiness does not
make an unobserved provider capability available.

| Journey                            | Research breadth                                        | Research depth             | Mock walkable                                         | Mock accepted | Mock complete | Real connected                                            | Real verified                  | Owner accepted |
| ---------------------------------- | ------------------------------------------------------- | -------------------------- | ----------------------------------------------------- | ------------- | ------------- | --------------------------------------------------------- | ------------------------------ | -------------- |
| J01 — Launch and providers         | [Ready](reference/journey-j01-providers-findings.md)    | Source traced; gaps recorded | [Breadth walk passed](#r2-launch-and-providers)       | Pending owner | Not started   | Default Codex automatic checks and provider Settings (partial J01)                      | [Default Codex slice passed](#r5-j01-automatic-provider-state); full J01 incomplete | Pending owner  |
| J02 — Projects and Sessions        | [Ready](reference/journey-j02-projects-findings.md)     | Source traced; gaps recorded | [Breadth walk passed](#r2-projects-and-sessions)      | Pending owner | Not started   | Projects; existing same-root promotion preserved, new move/adoption deferred (D-41)             | Partial baseline; see evidence | Pending owner  |
| J03 — Conversation and work        | [Ready](reference/journey-j03-conversation-findings.md) | Source traced; gaps recorded | [Breadth walk passed](#r2-conversation-and-questions) | Pending owner | Not started   | Messages, tools and outcomes                              | Partial baseline; see evidence | Pending owner  |
| J04 — Control ongoing work         | [Ready](reference/journey-j04-work-control-findings.md) | Source traced; gaps recorded | [Breadth walk passed](#r2-work-controls)              | Pending owner | Not started   | Stop and durable queue/delete/Resume (partial J04)         | [Scripted queue slice passed](#r5-j04-durable-queue-controls); full J04 incomplete | Pending owner  |
| J05 — Approvals and questions      | [Ready](reference/journey-j05-requests-findings.md)     | Source traced; gaps recorded | [Breadth walk passed](#r2-conversation-and-questions) | Pending owner | Partial depth: Stop/restart uncertainty | Codex approvals and conditional blocking choice/Other | [Scripted subset passed](#r5-j05-blocking-question-subset); full J05 incomplete | Pending owner |
| J06 — History and recovery         | [Ready](reference/journey-j06-recovery-findings.md)     | Source traced; gaps recorded | [Breadth walk passed](#r2-history-and-recovery)       | Pending owner | Not started   | Full history, resume and recovery (historical)            | Partial baseline; see evidence | Pending owner  |
| J07 — Attachments and editor links | [Ready](reference/journey-j07-attachments-findings.md)  | Source traced; gaps recorded | [Breadth walk passed](#r2-attachments-and-editor-links)                                           | Pending owner | Not started   | Not connected (historical)                                | Not implemented                | Pending owner  |
| J08 — Git and changes              | [Ready](reference/journey-j08-changes-findings.md)      | Source traced; gaps recorded | [Breadth walk passed](#r2-git-and-changes)            | Pending owner | Not started   | Not connected (historical)                                | Not implemented                | Pending owner  |
| J09 — Exact Revert (deferred) | [Ready](reference/journey-j09-revert-findings.md) | Source traced; retained research | [Historical breadth passed](#r2-revert-breadth) | Not required for M1 | Deferred | Not connected; no further M1 work (D-41) | Not implemented; excluded from M1 | No M1 gate |
| J10 — Settings and shell           | [Ready](reference/journey-j10-settings-findings.md)     | Source traced; gaps recorded | [Breadth walk passed](#r2-settings-and-shell)         | Pending owner | Not started   | Shell only (historical)                                   | Partial baseline; see evidence | Pending owner  |

## Package and engine state

| Slice | Owner | State / evidence | Integration |
| --- | --- | --- | --- |
| E1 Settings storage | Coordinator | [R4 combined store/migration/rollback checks passed](#r4-engine-foundations) | Mechanism integrated; concrete settings UI remains R5 |
| E2 Provider registry/capabilities | Coordinator | R4 registry, runtime ownership and process checks passed | Immutable registry integrated; CRUD/account identity remains R5 |
| E3 Automatic provider checks | Coordinator | R4 passive checks, owned admission, native startup/history and continuation checks passed | [Default Codex check/Settings connected](#r5-j01-automatic-provider-state); instance management remains R5 |
| E4 Git capture/diff | Coordinator | R4 standalone real-Git checks: 33 executed, one filesystem-dependent early return | Library integrated; Turn settlement/Changes remain R5 |
| E5 Queue/questions | Coordinator | R4 FIFO, restart/Stop, question and shutdown ownership checks passed | [Durable queue UI verified](#r5-j04-durable-queue-controls); [Conditional question mapping verified](#r5-j05-blocking-question-subset); full J04/J05 remain R5 |
| E6 Claude protocol findings | Coordinator | [Findings](reference/claude-protocol-findings.md), one observed Haiku 5.5 text stream and nine scripted peer checks | Peer integrated; no actual Claude adapter or interactive fidelity claimed |

Engine slices use isolated checkouts; one owner writes generated contracts and
the coordinator resolves overlapping engine edits before integration. Research and coordinator mock work run in parallel. Only the coordinator
runs native acceptance, integrates completed work and commits the combined tree.

## Owner review queue

1. PC-01: pin the working fixture revision; see the [complete fixture register](design/mock-first-baseline.md).
2. Walk the in-scope journeys; no mock is accepted yet. The original ten-journey
   mock remains available, with J09 and J02 move as deferred previews.
   Review the pending conversation-artifacts finalizing/usage-unavailable designs
   and PC-02 question cancellation, plus PC-14 outcome-less Codex question closure; see [comparison](design/mock-first-calibration.md#j03j05-breadth-comparison).
3. Review J02 managed launch and workspace/title notices. Project-adoption and PC-03/PC-04 are deferred beyond M1 (D-41). [Comparison](design/mock-first-calibration.md#j02-breadth-comparison).
4. Review J04 queue/steering receipts and current/next modes (PC-05); [comparison](design/mock-first-calibration.md#j04-breadth-comparison).
5. Review J06 top-edge loading/retry and manual/countdown recovery composites; the isolated shared-screen preparation adds a pending `history-content` loading/retry composite (not integrated); [comparison](design/mock-first-calibration.md#j06-breadth-comparison). Automatic continuation remains off by default, with the agreed 10-second countdown.
6. Review J01 provider management and PC-06–PC-08 (stable instance identity, app-run version acknowledgement and stale catalogs), including the pending real default-provider view without unsupported management actions and its Not checked state; [comparison](design/mock-first-calibration.md#j01-breadth-comparison).
7. Review J08 baseline/scope and failed-capture notices, binary/loading file states; [comparison](design/mock-first-calibration.md#j08-breadth-comparison).
8. Review J10 General contents, autosave/failure, log viewer and narrow Settings; PC-09–PC-12 cover background work, saving, editor choices and log access. [Comparison](design/mock-first-calibration.md#j10-breadth-comparison).
9. Review J07 selection/preparation, saved previews and editor failure feedback; PC-13 covers preparation blocking. [Comparison](design/mock-first-calibration.md#j07-breadth-comparison).
10. J09 preview/progress/unavailable designs remain a deferred reference, not an M1 review gate. Its shared narrow composer wrap still belongs to normal conversation review; [comparison](design/mock-first-calibration.md#j09-breadth-comparison). D-41 closes C3 by deferral.

New pending composites and other provisional choices will be linked here as they
are built. The [plan choice register](plans/mock-first-app.md#provisional-choices-awaiting-the-owner)
records alternatives and reversal, without writing new binding decisions.

## Evidence and commits

| Boundary                                     | Identity  | Checks / limits                                                                                                                                                                                                                                                                                                                                                                                                    |
| -------------------------------------------- | --------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Documentation checkpoint                     | `1fd09b7` | Existing work unchanged. `pnpm docs:check` and documentation-checker syntax passed.                                                                                                                                                                                                                                                                                                                                |
| Product checkpoint / working visual baseline | `0b2c1e7` | Existing work unchanged; clean tree confirmed. `git diff --check` passed. No new acceptance claimed.                                                                                                                                                                                                                                                                                                               |
| R0 documentation settlement                  | `bc31d07` | Permanent journey workflow, board, glossary, mode scoping and 134-state fixture register. Independent continuation review passed; docs/whitespace checks passed.                                                                                                                                                                                                                                                   |
| R0 regression baseline                       | `0b2c1e7` | `pnpm test:native`: skeleton, Codex, history, foundation and continuation passed; PJ3/PJ4 and migration/rollback passed. PJ1/PJ2/PJ5/PJ6 unverified (native chooser not exercised), aggregate exit 1. [Results](../artifacts/native/2026-11-13T23-02-28.223Z/results.json), [Projects](../artifacts/native/2026-11-13T23-02-28.223Z/projects/results.json). Isolated staging cleanup verified; no live-model call. |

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

## R2 work controls

J04 breadth closes in `ui: Make ongoing work controls walkable`. This is simulated
behavior, not real queue/steer/provider-policy support. The optional source keeps
real mode's fixed options and Stop behavior intact. Queued messages capture their
selection and modes; completed work advances FIFO, Stop/failed/uncertain work
retains and pauses it. Explicit Resume waits until active work ends. Guidance has
submitting/applied/rejected/unconfirmed receipts; confirmed effects survive a later
rejected instruction. Current and next settings remain distinct. PC-05 records
mode semantics pending the owner/provider evidence.

- `pnpm test:app`: 27 checks pass, including four controller/world flows and two
  regression sequences observed failing without their fixes (confirmed guidance
  lost after rejection; a stale pause surviving deletion of the entire queue).
- `pnpm test:native --mock --case controls`: [passed](../artifacts/native/2026-11-14T00-47-24.835Z/mock/results.json),
  binary `21320b36a4ff85c67686c04afd1dcf20bf6707d25fe570699cd9532eda58df39`.
  Queue/delete, captured settings, background drafts, all steering receipts,
  uncertainty pause, Stop/resume, Plan/read-only, unavailable steer and rejected
  settings were walked. Native store unchanged; zero provider traffic; isolated
  staging cleanup verified. Select scenario changes are scripted DOM change events,
  not physical native-select evidence.
- Additional same-binary [J04 walk](../artifacts/native/2026-11-14T00-50-32.652Z/mock/results.json)
  passed with the real model/options picker and keyboard effort slider changing
  Medium to High; the queued entry captured High while current work stayed Medium.
- `pnpm test:native --built --continuation --case T1`: [real mode passed](../artifacts/native/2026-11-14T00-48-19.424Z/results.json)
  on the same binary: first/follow-up admission, preserved provider conversation,
  active-work blocking and visible Stop. This checks the shared controller/send path.
- UI type/build, lint, touched formatting, indexed-detail cost, docs and whitespace
  pass. Unchanged fixture-gallery formatting remains the prior repository-wide gap.
  Temporary dependency hoist links pointed into an isolated checkout; two offline
  reinstall attempts did not repair them. Relinking those generated paths to the
  same root package versions restored typechecking; no manifests/source workaround.
- Independent Sol xhigh code/design review found three issues: lost confirmed
  guidance, stale empty-queue pause and enabled Resume while work was active.
  All are source-fixed and behavior-verified; final visual comparison is recorded
  in [calibration](design/mock-first-calibration.md#j04-breadth-comparison).
- Failed native attempts retained: [00:44:07](../artifacts/native/2026-11-14T00-44-07.761Z/results.json)
  (menu driver needed keyboard opening), [00:44:40](../artifacts/native/2026-11-14T00-44-40.804Z/results.json)
  (test read transcript text for an action notice outside that region). The
  [00:46:33 pass](../artifacts/native/2026-11-14T00-46-33.666Z/results.json) precedes
  the Resume visual refinement; the final run above includes it.

Pending composites: `work-control` dock (paused queue, captured choices and
steering receipts). Existing fixtures are unchanged. Narrow layouts, physical
pointer/select, full-motion sequences and real provider enforcement remain
unverified; owner acceptance remains pending.

## R2 history and recovery

J06 breadth closes in `ui: Make history and recovery walkable`. Saved Sessions
open at the latest three Turns; reaching the top loads one older Turn while
preserving the reader's current anchor, including scrolling during the read.
A failed read retains the boundary and offers Retry. History remains readable
with an unavailable provider or read-only Session. Mock renderer recreation
retains the active world; simulated application restart drops unfinished Items,
expires pending Requests with delivery uncertainty preserved, and pauses queues.
Eligible interrupted work offers Continue or the optional 10-second countdown;
Cancel and deliberate Stop prevent automatic resumption. Continuation retains
the interrupted Turn's settings and cannot overlap another Session in its workspace.

- App checks: 47 passed on the combined source; the final duration correction
  passed all 20 focused history checks, including no dispatch at 9,999 ms and
  one at 10,000 ms. Regressions reproduced before their fixes: workspace overlap,
  partial Items after a previously stopped Turn, and submitted-answer uncertainty.
- [Combined five mock cases](../artifacts/native/2026-11-14T01-03-22.411Z/mock/results.json)
  passed on binary `1776737b9daee206957827a070be7df6ea59536a08c93d424eeefa4ffa74d25a`.
  This precedes the new recovery fixtures, corrected manual viewport and duration.
- Final `pnpm test:native --mock --case history` [passed](../artifacts/native/2026-11-14T01-11-37.934Z/mock/results.json)
  on binary `d83ffa0389768d132db8fa61e4d525f689f5533416fc0ab19cc3937f36e53166`.
  The walk checks visible 10 seconds, Cancel/Stop after 12 seconds, in-flight
  reading anchor, continuation failure/retry, read-only/provider/storage/runtime
  failures, Request uncertainty and paused queue. Native store unchanged, zero
  provider traffic and isolated staging cleanup verified.
- Affected real `pnpm test:native --built --continuation --case T1`
  [passed on the same binary](../artifacts/native/2026-11-14T01-12-32.139Z/results.json).
  The optional history capability remains absent in real mode; shared timeline,
  first/follow-up work, conversation identity and Stop retain their behavior.
- Type/build, lint, touched formatting, docs and whitespace pass. Independent Sol
  xhigh code/design review closed five findings, including retaining Cancel when
  the provider becomes unavailable during the countdown. Root inspection caught
  the initial 5-second default; deadline/early-start checks failed before its fix.
- Native failures retained: [00:57](../artifacts/native/2026-11-14T00-57-47.706Z/results.json)
  invalid Retry selector, [00:59:06](../artifacts/native/2026-11-14T00-59-06.053Z/results.json)
  reproduced reading-anchor movement during loading, and
  [00:59:45](../artifacts/native/2026-11-14T00-59-45.295Z/results.json)
  did not advance paused mock configuration before typing. Selectors/timing were
  corrected without weakening product assertions.

Pending composites: `history-edge` loading/retry and `recovery-notice`
manual/blocked countdown. [Visual comparison](design/mock-first-calibration.md#j06-breadth-comparison)
separates structure from exact parity. Physical scrolling/input, narrow layouts,
motion sequences and unmatched failure fixture pairs remain unverified. The
countdown setting is currently a Mock scenario control; J10 will connect General
settings. No bounded database read, real restart persistence, runtime cleanup or
provider continuation is established by this simulation; owner acceptance is pending.

## R2 launch and providers

J01 breadth closes at `5f63748` (`ui: Make provider launch and settings walkable`).
Automatic startup/restart checks, Codex/Claude selection, named instance
create/edit/remove, model catalogs, missing installation, signed-out,
incompatible/untested version and failed-refresh/retry states are simulated.
Settings and launch read the same instance state. Existing Sessions retain their
bound provider and captured work choices when the draft provider changes. Removal
leaves history readable and blocks further work without substituting an account.
Claude steering is unavailable in this mock profile. PC-06–PC-08 remain provisional.

- `pnpm test:app`: 61 checks passed on the assembled tree. The controller regression
  failed against the previous controller: an untested draft Claude instance blocked
  a saved Codex Session. Bound-instance availability now allows that follow-up.
- Initial [J01 native walk](../artifacts/native/2026-11-14T01-23-10.540Z/mock/results.json)
  and [combined six cases](../artifacts/native/2026-11-14T01-24-42.026Z/mock/results.json)
  passed, binary `56b33f9d0e557e60a8a31489fb11e0037f8c44064679c8c2bbe6be3f5b2983f0`.
  The latter also verifies draft retention across Settings and Escape returning
  from the editor to Settings. These cover J01–J06 plus the original pilot.
- Final `pnpm test:native --mock --case providers` [passed](../artifacts/native/2026-11-14T01-28-48.668Z/mock/results.json)
  on binary `988b6368b402a021e6b5afb06f23eb3aae4bfc5f9404f6a83f10b11e5c762693`. The only subsequent product difference from the combined
  run is in development tools: deleting their selected target chooses the visible
  remaining diagnostic target, and switching targets retains the actual profile.
  Product provider selection still never falls back. Native store unchanged,
  zero provider traffic and staging cleanup verified.
- Independent Sol xhigh review identified those two development-tool defects.
  The deletion regression [failed on the old binary](../artifacts/native/2026-11-14T01-27-44.624Z/mock/providers/result.json)
  (`ready` instead of `missing`); both behaviors pass in the final native walk.
  No open product findings remain. Root and independent visual inspection are
  recorded in [calibration](design/mock-first-calibration.md#j01-breadth-comparison).
- Affected real `pnpm test:native --built --ui-parity --case main`
  [passed](../artifacts/native/2026-11-14T01-26-43.231Z/ui-parity/main/result.json) on the combined
  binary above. The later fix touches mock development tools only. Real mode
  retains its current one-instance manual setup and omits unavailable capabilities.
- UI type/build, lint, touched formatting, docs and whitespace pass. The existing
  unrelated fixture-gallery formatting gap is unchanged.

The pending provider-management composite extends the existing Settings anatomy;
existing fixtures are untouched. No real registry, account isolation, passive
Claude check/catalog, live Claude continuation or provider capabilities are
established. Settings currently exposes Providers only; the other M1 pages follow
in J10. Narrow layouts, physical native selects, motion sequences, exhaustive
focus order and owner acceptance remain open.

## R2 Git and changes

J08 breadth closes in `ui: Make Git changes walkable`. The existing Changes panel
now reads the same Session/Turn world as the conversation: aggregate and per-Turn
workspace changes, scoped baseline, file disclosure/counts/wrapping, large-file
loading, binary explanation, empty and failed-capture/retry. Finalization keeps
capture pending until settlement. Capture failure preserves the conversation and
has a visible review action. No-Git work remains usable; Initialize Git starts a
new baseline and never reconstructs earlier Turns. No Revert action is connected.

- `pnpm test:app`: 70 checks passed, followed by two added review regressions
  (72 total). Eleven focused J08 checks cover capture/finalization, queued work,
  no-Git boundaries, failure recovery, Plan's unchanged mock files, per-Turn data,
  diagnostic changes and stale large-file loads. Scope-notice and full large-patch regressions
  first failed on the old implementation and passed after their fixes.
- `pnpm test:native --mock --case changes`
  [passed](../artifacts/native/2026-11-14T01-44-34.611Z/mock/changes/result.json), binary
  `07efd0d568185aadd9f2db53ad3485e3b615d30e44527839d654bbe3d6003e49`.
  Captures cover both themes, panel scopes/file states, conversation capture
  failures, finalizing, initialization and a narrower shell with sidebar hidden.
  The isolated native store is unchanged; provider traffic is empty; cleanup verified.
- Affected real `pnpm test:native --built --ui-parity --case main`
  [passed](../artifacts/native/2026-11-14T01-42-24.145Z/ui-parity/main/result.json) on
  binary `b5d35fef151eda5a6be89274d8032e6e69c6ee90fbca12a91bf16c3e8f0ad999`.
  The only later product edit fills the mock large-file patch; real behavior is
  unaffected. Real mode still omits Changes because no real source is connected.
- Retained harness failures: [first](../artifacts/native/2026-11-14T01-39-39.921Z/mock/changes/result.json)
  clicked a native scope menu without its keyboard opening step; [second](../artifacts/native/2026-11-14T01-40-33.846Z/mock/changes/result.json)
  used the first-Turn terminal helper after a deliberately interrupted first Turn.
  The harness now opens the menu with the established ArrowDown path and checks
  the latest tracked Turn. Product requirements and assertions were not weakened.
- Independent Sol xhigh found J08-R1: a single-Turn diff incorrectly described
  the aggregate baseline. The mapper and regression are fixed; current captures
  show the selected Turn boundary. J08-R2 found the large-file payload showed one
  line despite a 1200/300 counter. Loading now exposes all advertised lines and
  native assertions reach the final entries. Both findings are independently closed
  on the final source/captures; no open P1/P2 findings remain.
- UI type/build, lint, touched formatting and whitespace pass. Root inspected
  scope, binary, untracked, capture-failure, pending-fixture and narrow captures;
  [calibration](design/mock-first-calibration.md#j08-breadth-comparison) separates
  these observations from owner acceptance.

This is simulated workspace state, not real Git or attribution evidence. Actual
capture retry after a later workspace change, baseline capture/storage failure,
shared-workspace external edits, retention and filesystem/provider cases remain
for depth/integration. No new retention or restore policy is approved. New
baseline/capture and binary/loading designs remain pending; existing fixtures are
unchanged. Physical pointer menu interaction, resize dragging, full motion and
complete narrow-layout/focus coverage remain unverified.

## R2 Settings and shell

J10 breadth closes in `ui: Make settings and shell walkable`. General, Session
view and Providers share the existing Settings page. Saved detail preferences
control timeline folding; failed saves retain the draft while the last saved
values remain active. Global title-model selection is captured separately from
the conversation model and falls back to the first message when unavailable.
The editor preference is consumed by J07. Active work remains visible in the
footer. Simulated window closing follows the saved background-work preference;
closing with it off stops work, pauses queues and cancels recovery countdowns.

- `pnpm test:app`: 85 passed. Thirteen settings-focused checks cover commit/failure/
  retry/restart fences, global title capture/fallback and manual rename, both
  close policies, existing recovery and a save completing after close, plus log
  failure/retry and stale callbacks. History integration now changes committed
  Settings instead of bypassing them through its former test control.
- `pnpm test:native --mock --case settings --built`
  [passed](../artifacts/native/2026-11-14T02-04-23.946Z/mock/settings/result.json), binary
  `71375efb9c5bbff651ee0ad12006bdeb44a6d7852fa69fb3f24d5d0ca74b4f1c`.
  Visible save/failure/retry, timeline effects, log loading/read/error, retained
  settings after simulated restart, title fallback, both window-close policies,
  Settings shortcut/Escape/focus return and narrow navigation were walked.
  Native store unchanged; no provider traffic; process cleanup verified.
- Affected provider-settings navigation
  [passed](../artifacts/native/2026-11-14T02-05-30.168Z/mock/providers/result.json)
  on the same binary. History
  [passed](../artifacts/native/2026-11-14T02-05-59.358Z/mock/history/result.json)
  on the same binary; its countdown toggle now waits for the settings commit.
- Affected real `pnpm test:native --built --ui-parity --case main`
  [passed](../artifacts/native/2026-11-14T02-07-20.076Z/ui-parity/main/result.json)
  on the same binary. Real mode keeps its default timeline settings and omits the
  unconnected Settings capability.
- The [first native run](../artifacts/native/2026-11-14T01-57-20.439Z/mock/settings/result.json)
  caught focus returning to the composer after clicking the Settings gear. The
  screen now distinguishes gear and shortcut entry; the final native run proves
  both return targets. A follow-up build caught an unused parameter during the
  edit (`01-58-43.838Z/build.log`); it was corrected before running the app.
  [Two](../artifacts/native/2026-11-14T01-58-56.356Z/mock/settings/result.json)
  [later failures](../artifacts/native/2026-11-14T02-03-15.460Z/mock/settings/result.json)
  were harness selectors: assistant-only text excluded visible command output,
  and the single-choice editor control exposes `aria-checked`, not `aria-pressed`.
  Assertions now inspect the actual visible tool row and radio state.
- UI type/build, lint, touched formatting and whitespace pass. Root inspected
  General, saved timeline, log ready/failure, unavailable title, narrow General/
  Session view and pending fixture captures in both theme contexts. Independent
  Sol xhigh code/design review inspected all 16 app state pairs and six pending
  fixture pairs and closed with no open P1/P2 finding.

This proves the shared mock, not real settings persistence, log filesystem access,
editor launching or native background lifecycle. Log retry is source-tested;
the native failure walk closes/reopens after changing the scenario. Physical
native selects, resize dragging, full motion and exhaustive focus coverage remain
unverified. PC-09–PC-12 and all new application-settings fixtures remain pending
owner review; existing fixtures are unchanged. J06's earlier development-only
countdown toggle now writes the same Settings source.

## R2 Attachments and editor links

J07 breadth closes in `ui: Make attachments and editor links walkable`. The same
composer accepts mock selections and browser drop/paste metadata, shows preparation,
image/document previews, removal and retry, and preserves attachments across draft
navigation. Accepted sends save an immutable attachment snapshot against the exact
user message; attachment-only sends work. Relative editor links resolve against
the selected Session workspace and capture the saved editor preference.

- `pnpm test:app`: 107 passed, including seven attachment-source checks, twelve
  attachment integration checks and three file-reference regressions. They cover
  refused sends, snapshots/retries, later draft additions, deletion, stale callbacks,
  wrong-target admission, restart inspection and editor preference/failure. The
  initial integration regressions and parser/picker regressions failed without fixes.
- `pnpm test:native --mock --case attachments --built`
  [passed](../artifacts/native/2026-11-14T02-21-37.964Z/mock/attachments/result.json),
  binary `13c7f2deed26346b4928f61924f4be361a7ee1741d5988cafc48f0a5015d0346`.
  Selection, preparation, image/PDF/DOCX previews, unavailable/read retry, removal,
  browser synthetic drop/paste, draft navigation, send/saved inspection, restart,
  attachment-only follow-up and editor failure/retry were walked. Picker/preview
  block application navigation shortcuts. Native store unchanged; zero provider
  traffic; process cleanup verified.
- Affected real `pnpm test:native --built --ui-parity --case main`
  [passed](../artifacts/native/2026-11-14T02-22-36.060Z/ui-parity/main/result.json)
  on the same binary. Real mode exposes no attachment/editor capability yet.
- Independent Sol xhigh found J07-R1: paths containing spaces lost line/column
  parsing. The parser and regression now preserve the exact target. J07-R2 found
  navigation shortcuts could retarget an open selection. The picker now captures
  its target, source admission rejects a changed target, and modal shortcuts are
  guarded. The [native red](../artifacts/native/2026-11-14T02-21-14.294Z/mock/attachments/result.json)
  is retained; both findings are independently closed on the final source/native
  evidence. No open P1/P2 remains.
- The [first native run](../artifacts/native/2026-11-14T02-16-40.353Z/mock/attachments/result.json)
  reached the last narrow step but used an incorrect sidebar selector. The harness
  now uses the actual Hide sidebar control; no behavior assertion was removed.
- UI type/build, lint, touched formatting and whitespace pass. Root inspected
  saved cards, image/document previews, error/preparation, narrow preview, editor
  feedback and pending fixture captures. Independent review opened all fifteen
  app state pairs and seven fixture pairs. [Calibration](design/mock-first-calibration.md#j07-breadth-comparison)
  records framing and viewport limits separately from owner acceptance.

Files are simulated samples; drop/paste reads metadata only. Actual OS chooser,
physical drag/clipboard gestures, bytes, extraction, provider format/size limits,
real editor launch/security and durable attachments remain unverified. Queue and
steer with attachments are explicitly unavailable, retain the draft and remain a
depth gap. PC-13 provisionally blocks sending while any selected item is preparing
or failed. New attachment composites are pending; existing fixtures are unchanged.
Narrow evidence is one 840-pixel saved preview, not exhaustive layout/focus/motion.

## R2 Revert breadth

J09 closes in `ui: Make simulated Revert walkable`. A tracked Turn's Changes
view opens an effects preview, with selected/later Turns, affected paths and a
clearly simulated backup destination. Cancel leaves the world unchanged. Confirm
passes through backing up and restoring, removes selected/later work across the
same timeline, requests/questions, queue, recovery, Changes and saved attachments,
retains earlier work and unsent draft, and allows new work at the retained point.
The unsupported profile is reachable without claiming real provider rollback.

- All 115 app checks passed on the initial combined source. After review fixes,
  59 focused Revert/history/provider/work-control integration checks passed;
  independent final Revert checks passed 40/40. These include stale confirmation,
  delayed sends/queues/callbacks, moves/shared workspaces, provider/reference and
  storage/runtime failures at operation boundaries, and zero-Turn continuation.
- `pnpm test:native --mock --case revert`
  [passed](../artifacts/native/2026-11-14T07-22-06.051Z/mock/revert/result.json),
  binary `2b000f2df00094152c44c61f998328fa5b04d553bcfdd3f436cc4d2049aa112e`.
  Inspect/cancel, storage and missing-conversation refusal, unsupported rollback,
  staged restore, coherent Changes/history, draft retention, simulated restart
  and subsequent work passed. Mock left the isolated native store unchanged,
  emitted no provider traffic and verified process cleanup.
- Affected real `pnpm test:native --built --ui-parity --case main`
  [passed](../artifacts/native/2026-11-14T07-23-05.211Z/ui-parity/main/result.json)
  on the same final binary, including the shared composer layout. Real mode still
  exposes no Revert capability.
- Independent Sol xhigh found J09-R1 (storage/runtime fence bypass), J09-R2
  (bound provider/reference availability bypass) and J09-R3 (empty Claude
  history displayed the default Codex model). All were reproduced and fixed;
  availability is rechecked at each phase and the bound model is retained.
- J09-R4 found read-only composer controls overlapping with Changes open. The
  toolbar now wraps at constrained widths. A real-rectangle assertion
  [failed on the prior binary](../artifacts/native/2026-11-14T07-20-33.366Z/mock/revert/result.json)
  and passes on the final binary; the new narrow fixture remains pending.
- Retained harness failures: [compound selector](../artifacts/native/2026-11-14T02-30-54.927Z/mock/revert/result.json),
  [restart paging expectation](../artifacts/native/2026-11-14T02-31-26.302Z/mock/revert/result.json),
  and [restart panel expectation](../artifacts/native/2026-11-14T02-32-10.030Z/mock/revert/result.json).
  The harness now uses chained selectors, explicitly verifies the latest three
  retained Turns after restart, and verifies the recreated shell's closed panel.
  The narrow fixture's missing required prop failed the
  [build](../artifacts/native/2026-11-14T07-21-30.346Z/build.log) and was corrected.
- Native build/type checks, lint, touched formatting and whitespace pass. Root
  inspected dialog, unavailable, restored world and narrow composer/fixture
  captures. Independent code/design review closed J09-R1–R4; no open P1/P2.

C3 remains open. No backup is written, no real file restored and no provider
conversation rewound. The simulated workspace rejects a missing baseline, active
work/move, or another Session's writes after the target baseline. Actual backup
failure, durable partial restore/recovery, retention, costs, real provider rollback
and native continuation remain outside this breadth implementation. Physical menu
input, exhaustive narrow/focus and full-motion coverage remain unverified. The
existing Revert fixture is preserved; all new designs await owner review.

## R2 assembled breadth

`pnpm test:native --mock --built` passed on product commit `adc250b`, binary
`2b000f2df00094152c44c61f998328fa5b04d553bcfdd3f436cc4d2049aa112e`.
The [combined results](../artifacts/native/2026-11-14T07-24-57.375Z/mock/results.json)
cover all ten M1 journeys plus the original pilot (J03/J05 share one case).
Every case verified unchanged isolated native storage, no provider traffic and
owned-process cleanup. The staged acceptance directory was removed successfully.
Per-journey capture comparisons and independent reviews above remain applicable
to this unchanged binary. No live provider, physical input, real integration or
owner acceptance is inferred from the mock pass. J09 remains breadth-only at C3.

## R3 depth research

All ten dossiers now include depth research. The coordinator inspected decisive
reference paths and the integration diff; a separate readiness review checked
scope and stale claims. References remain pinned to T3 Code
`bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41` and Orca
`668089d638c0b72ddf43384696438f61b3b72193` (read-only, clean). Source reads,
observed behavior and recommendations remain marked separately. The Claude
findings add pinned SDK control-wire evidence; this is not installed-CLI fidelity.

Remaining integration gates include passive auth/catalog side effects and instance
identity, queue/Stop/question lifetime, capture baseline and partial failure,
paging/recovery, actual attachment format limits and editor launching, cross-root
continuation, and J09 backup/recovery cost. J09 remains assessment and mock breadth
only. J10's window-close prototype (PC-09) does not move the roadmap's M2 native
lifecycle into M1. Historical source observations retain their inspected identity.
`pnpm docs:check` and whitespace checks pass; no runtime or owner acceptance is
inferred from this documentation integration.

## R4 engine foundations

The reviewed 52-file foundation patch is assembled in the root with mock contract
compatibility and native schema-fixture updates. The frozen patch SHA-256 is
`bd052428380943eec4161ef59e7cdd6423c5fd06c08a496b039bd966f710059b` against `6101f2b`;
root integration follows R3 `bbdee78`. Independent assembly review found no open
P1/P2 before combined native verification.

- Root `pnpm test:engine` [passed](../artifacts/engine/2026-11-14T07-32-59.704Z/results.json),
  including store migration/rollback, queue/questions, passive and admission
  process checks, runtime ownership and shutdown. Staged cleanup passed.
- `cargo test --locked -p sphyrna-checkpoint -p sphyrna-provider` passed: 33 Git
  cases executed, one returned early on this case-insensitive filesystem, and
  nine scripted Claude-peer cases. This is standalone Git and peer evidence.
- All 147 app checks, UI types/native build, contracts check, workspace Clippy,
  Rust formatting, lint, touched formatting, docs and whitespace passed.
- On binary `eeb4fb595f853ee0c09e2e036f5a667cdac0c12ede61583000688f95c86bdd45`,
  [history](../artifacts/native/2026-11-14T07-36-16.958Z/history/results.json),
  [Codex](../artifacts/native/2026-11-14T07-42-19.016Z/codex/results.json),
  [Project migrations](../artifacts/native/2026-11-14T07-42-47.803Z/projects/results.json)
  and [Session foundation](../artifacts/native/2026-11-14T07-42-52.526Z/foundation/results.json)
  passed. All stores/workspaces were disposable; staging cleanup passed.
- Retained native failures: [H2](../artifacts/native/2026-11-14T07-33-58.162Z/history/results.json)
  exposed the old zero-startup-traffic assumption; D-39 now requires a separately
  asserted passive startup exchange before exact no-history-traffic fences.
  [N1 completed](../artifacts/native/2026-11-14T07-37-05.314Z/foundation/results.json)
  needed the new null question default; [N1 pending](../artifacts/native/2026-11-14T07-38-27.347Z/foundation/results.json)
  needed the restarted queue's explicit paused state. Legacy fixtures are unchanged.
- Independent root review R4-INT1 caught a late-traffic interval hidden by a
  baseline reset; exact equality through Quit now protects it. R4-INT2 caught
  equivalent stale Project relaunch expectations; the same explicit startup
  fence is applied. Changed final harness assertions require affected reruns;
  physical PJ1/PJ2/PJ5 and live LT1 remain unverified on this tree. Strengthened
  exact-through-Quit fences passed for [H2](../artifacts/native/2026-11-14T07-48-37.075Z/history/results.json),
  [H3 pending](../artifacts/native/2026-11-14T07-48-43.738Z/history/results.json) and
  [H3 submitted](../artifacts/native/2026-11-14T07-48-50.462Z/history/results.json).
- [Continuation T1–T3 passed, T4 failed](../artifacts/native/2026-11-14T07-39-14.275Z/continuation/results.json):
  the new generic probe-error refusal dropped the accepted failed-follow-up
  behavior. The existing T4 assertion and requirement are retained; a bounded
  engine correction and closure are recorded below.
- Independent continuation [T5](../artifacts/native/2026-11-14T07-43-53.184Z/continuation/results.json),
  [T6](../artifacts/native/2026-11-14T07-44-00.563Z/continuation/results.json),
  [T8](../artifacts/native/2026-11-14T07-45-15.251Z/continuation/results.json) and
  [T7](../artifacts/native/2026-11-14T07-46-41.149Z/continuation/results.json) passed
  on the same binary. T7's [first run](../artifacts/native/2026-11-14T07-44-04.336Z/continuation/results.json)
  retained a stale warning element across startup/recheck remount; the saved
  screenshot and DOM show the warning. Fresh visible-state polling fixes that
  harness race. Restart now discovers the untested version before sending, so
  the case proves blocked UI/refused command, no work replay and a fresh explicit
  acknowledgement. T1 still proves draft retention after a later version change.

The T4 correction patch is `7d3c1bf90f882645dfc8baf24aa6c1d263e0eff6436dad4cb11895c70d0dfa0e`;
root follow-up checks passed 5/5 and owned-admission checks passed 10/10. Independent
R4-INT3 review closed on unchanged [native T4](../artifacts/native/2026-11-14T07-55-04.055Z/continuation/results.json),
binary `3e4ff28fdba6d270b04a3813d779910e6579b80fcc922e3b64b1aec63fe44bfc`.
The fifth Turn retains the failed follow-up message without any provider attempt.
Adjacent [T1](../artifacts/native/2026-11-14T07-55-09.728Z/continuation/results.json)
and final [T7](../artifacts/native/2026-11-14T07-55-13.363Z/continuation/results.json)
passed on the same binary with staging cleanup.
A worker staged run at `2026-11-14T07-50-07.063Z` failed once immediately reopening
its disposable store; a later full staged pass does not explain that failure.
Root and independent review found R4-INT4: an untracked queued dispatch task can
retain the store after shutdown returns, even for an empty queue. The exact earlier
failure attribution remains unknown. A deterministic barrier reproduces this
source race. Patch `6809efe9773e49d86ef6bcf32885ea18042a02e6f13edfffbce4c44db8d9cb55`
registers and awaits queue kicks under the state lock. The barrier test fails
before and passes after, including concurrent shutdown callers; independent
review closed INT4. [Red/green evidence](../artifacts/engine/r4-integration-review/REPORT.md)
preserves the earlier unattributed failure separately.

Final root [engine run](../artifacts/engine/2026-11-14T07-59-04.310Z/results.json)
passed with staging cleanup. Final INT4 [native T4](../artifacts/native/2026-11-14T07-59-58.037Z/continuation/results.json)
also passed. R4-INT5 was found by the first aggregate mock attempt: the new host
startup check ran before navigation to mock.html, violating zero provider traffic
in the disposable acceptance host. [Failed pilot](../artifacts/native/2026-11-14T08-00-18.105Z/mock/pilot/result.json)
is retained. Acceptance-only explicit mock mode now suppresses host startup checks;
ordinary builds always run them, and every real test explicitly selects real mode.
The zero-traffic assertion is unchanged and store comparisons now include settings.
Independent source review closed INT5.

On final binary `de7c67930ccc3edcb0a78ea0fbf720d129221811dc0025ead29b9f5263a37be6`,
[all ten mock cases](../artifacts/native/2026-11-14T08-04-22.083Z/mock/results.json),
[real restart N2](../artifacts/native/2026-11-14T08-06-25.346Z/foundation/results.json)
and [real main](../artifacts/native/2026-11-14T08-06-30.607Z/ui-parity/results.json)
passed sequentially with owned-process and staging cleanup. Mock stores stayed
unchanged with no provider traffic; N2 proves real startup checks remain enabled.
The coordinator inspected final dark launch and light expanded conversation
captures against `2026-11-14T07-23-05.211Z`, and the final mock launch. Anatomy,
spacing and tokens are preserved; real launch now has the automatically loaded
model catalog. Timestamp, elapsed time and generated Project color differences
are data, not fixture changes. No new fixture approval or exhaustive visual pass
is inferred. R4-INT1–INT5 are closed; real connected journey closure remains R5.

Concrete provider CRUD/account identity, real-source provider/settings mapping,
queue/question UI, Git Turn settlement/Changes and an actual Claude adapter remain
R5 work. Nothing here approves a spec/fixture, proves installed Claude interactive
fidelity, or advances J09 beyond C3 breadth.

## R5 J01 automatic provider state

Committed at `e02c173`. The default Codex instance now has a real provider source fed through the shared
sequence-fenced engine connection. Actual check/catalog/capability state reaches
the existing provider Settings composite; unsupported management actions are absent.
PC-08 provisionally retains a transient last-successful catalog labelled stale,
without using it for current model selection or admission. Existing Session model
options remain fixed, and the launch Check action still validates typed workspace.
The final app suite passes 150 checks. Root focused engine tests pass provider
checks (9), follow-up preflight (5), registry (7) and queue/questions (15). Types,
build, lint, selected Clippy, Rust/touched formatting and contracts check pass.

On binary `23750a87970b639c68da05786c7bc9728a5de7b791fb35e41e9edb9fb69cafee`,
[real provider Settings](../artifacts/native/2026-11-14T08-29-03.063Z/ui-parity/results.json),
[continuation T1](../artifacts/native/2026-11-14T08-29-37.902Z/continuation/results.json),
[failed-follow-up T4](../artifacts/native/2026-11-14T08-29-41.944Z/continuation/results.json),
[selected Codex C1](../artifacts/native/2026-11-14T08-29-47.765Z/codex/results.json),
[restart acknowledgement T7](../artifacts/native/2026-11-14T08-32-57.085Z/continuation/results.json)
and [mock providers](../artifacts/native/2026-11-14T08-29-53.174Z/mock/results.json)
pass with process and staging cleanup. The C1 run leaves unselected C2–C6
unverified; it is not an aggregate Codex pass. The new real flow verifies no work
before Send, a failed refresh preserving the draft, current-version acknowledgement
while an invalid workspace stays refused, retry and a subsequent successful Turn.
[Visual comparison](design/mock-first-calibration.md#j01-real-default-provider-comparison)
is partial: independent review found no unlisted difference; missing states and
owner acceptance remain open.

Independent review found R5-J01-R1 (old draft version overriding a successful
current check) and R5-J01-R2 (current untested check acknowledgement rejected after
an invalid workspace). R1 has a failing-before/passing-after source regression;
R2's correction preserves invalid workspace readiness and passes the native
provider case. Original engine patch: `5230eac95467cedc5bb39413e982dd2dc6653762bdcd4be9d18d7e9cfb5bcc09`;
R2 patch: `66bfb377c73afff61ea169513bc62b3fea8e3e0ea3f95f103a27353254891469`.
R1 [red](../artifacts/engine/r5-provider-review/R1-before.txt)/[green](../artifacts/engine/r5-provider-review/R1-after.txt)
is retained. Worker R2 tests also failed with each fix removed. Its first queue
check lacked the scripted binary; building that fixture and rerunning passed.
An isolated docs invocation unexpectedly installed cached dependencies; its two
new node_modules directories were removed, no tracked lock/config changed, and
root checks passed. Independent Sol xhigh `provider_state_closure` closed R1/R2
and found no additional code defect on HEAD `bc81003` plus product diff
`7531dd745f3847cfd5310ee27a542a3e8e927c6b01e14e6bfc55bb372a9cdaf7`.
The review opened all twelve real Settings captures and fresh mock/fixture pairs;
visual evidence gaps are listed in the calibration, not treated as acceptance.

## R5 J04 durable queue controls

Committed at `b91292e`.

The real source projects the sequence-fenced Session queue into the existing
shared dock. Enqueue captures the latest actual model/effort; queued runtime-mode
labels come directly from durable engine entries. Delete and Resume are engine
commands. Command receipts do not optimistically mutate the queue, and closed
sources cannot issue later actions. Mock strict mode/selection controls remain;
real future model/mode changes and steering are still unavailable.

On binary `254473743d5a8d20d1f70d282b3ac23fb0373d21d88d82081ffb929002261922`:

- [Mock controls](../artifacts/native/2026-11-14T08-53-26.470Z/mock/results.json)
  pass, including the added failure-pause/explicit-Resume depth reference, with
  unchanged native store and zero provider traffic.
- [Real FIFO](../artifacts/native/2026-11-14T08-54-57.697Z/ui-parity/results.json)
  passes: captured settings, delete before dispatch, exactly three native starts
  for the first message and two retained entries, continuation while Settings is
  open, and a draft retained through navigation/background completion.
- [Real recovery](../artifacts/native/2026-11-14T08-55-39.347Z/ui-parity/results.json)
  passes: Stop keeps accepted queue and draft; Resume is disabled until stopping
  settles; two relaunches perform only a passive startup check and retain the
  paused queue; provider failure pauses later entries; explicit Resume continues
  the same provider conversation once.
- [Adjacent T1](../artifacts/native/2026-11-14T08-56-23.524Z/continuation/results.json)
  and [main](../artifacts/native/2026-11-14T08-56-59.629Z/ui-parity/results.json)
  pass. Their draft-during-work assertions now require Queue plus a separate Stop,
  preserving Stop reachability under the newly connected capability.

All selected runs verified owned-process cleanup and removed staged directories.
Root app checks pass 158/158, assembled TypeScript/lint/native build pass. The
nonvisual patch is `ee5a700fe79176f9db9adbcc657a2b14bc42e38916f396d2ca96fb47ceb63105`.
Receipt/no-optimism and in-flight navigation evidence comes from focused source
and controller tests; the transport-substituted connection test is unit evidence,
not native acceptance. Existing engine queue race checks remain recorded in R4.

Retained failures: [first mock run](../artifacts/native/2026-11-14T08-51-02.256Z/mock/controls/result.json)
waited for an invisible effort slider while the saved DOM contained the slider and
a closed permission menu still painted in the image. An explicit existing
animation/frame-settled capture before model selection made the rerun pass;
precise cause is not established. [First real queue run](../artifacts/native/2026-11-14T08-53-57.018Z/ui-parity/results.json)
incorrectly expected medium instead of the scripted provider's actual low default.
The assertion now compares the UI to the stored Turn's exact selection; required
capture semantics and all other assertions are unchanged.

[Visual comparison](design/mock-first-calibration.md#j04-real-queue-comparison)
retains capability/data differences and missing exact references. Independent Sol xhigh `queue_integration_review` found no concrete code defect or
unlisted visual difference on HEAD `6889129` plus tracked UI diff
`f5e3bfacff597a2be79271e7d29a036635e081038ad8cb30a0dff8dd9c2d55c3`;
new real queue source hash is
`55ea78758f481a3b30141327ae85bfddd830f42476def0aa5645d05c034b7801`.
Installed-provider queue fidelity, native in-flight
receipt navigation, delete-versus-dispatch race, future selection/mode changes,
steering and attachments are not established by this slice. Full J04 and owner
acceptance remain open.

## R5 J05 blocking question subset

Provisional integration on `b91292e` plus the pending question slice. The real
source uses the existing generated Question/Answer types and one engine stream;
sequence-stamped reads hydrate only selected or pending/tracked-pending Sessions.
Drafts survive navigation, off-screen Requests remain tracked, and admitted
answers restore from the store after renderer reload. No receipt invents a
resolution, unsupported question cancellation is absent, and the screen separates
questions from approval cards/receipts. There are no simulated real progress,
plan, task or usage values.

The Codex adapter handles only blocking, required, non-secret single choices and
explicit Other. Native integer/string RPC, thread/Turn/item/question identities
and exact native labels are preserved. Experimental opt-in is confined to work;
passive checks remain nonexperimental. General `questions` advertisement remains
false pending the installed-provider/mode gate. This conditional subset is not
complete J05 or a verified Plan control.

R5-J05-R1 found that native closure plus successful Turn completion could falsely
confirm our answer: a closure can have been sent before the local write. The
wire has no answer outcome. PC-14 removes that inference; terminal settlement
retains an accepted answer in an expired, delivery-uncertain receipt. Stop uses
cancelled/uncertain; handled pre-submit closure expires without a write. The
[red regression](../artifacts/engine/r5-questions-2026-11-14T09-09-05.579Z/R5-J05-R1-before-fix.log)
fails against the original adapter (`Resolved` versus `Expired`), and the
[final selected process run](../artifacts/engine/r5-questions-2026-11-14T09-19-37.137Z/results.json)
passes 11 question and 7 adjacent approval tests. Explicit-secret, missing-secret
flag and the whole mixed question payload are omitted from diagnostic traces.
Independent Sol xhigh `queue_integration_review` closed R5-J05-R1 and found no
new concrete code defect or unlisted visual difference in the combined slice.
Reviewed tracked source diff: `fad6a4f48ffeb3993cb58251baafe2c8e618f68e7debd6828406214716051e6b`;
new real source: `ffcfd59ed157b4ba77904c89371fde467c2bb163467aa6cb1283474a122778e0`.
[Visual comparison](design/mock-first-calibration.md#j05-real-question-comparison)
keeps unmatched data/capabilities and physical/motion gaps explicit.

On combined native binary
`9b11e84f510669def560ffc4e3beff9b025713cf6330462b7ef951c07ec675c1`:

- [Answer flow](../artifacts/native/2026-11-14T09-18-05.358Z/ui-parity/results.json):
  required choice/Other, navigation draft, exact one native response, renderer
  reload of accepted answers, background completion in Settings, one truthful
  unconfirmed receipt and no duplicate approval card.
- [Stop](../artifacts/native/2026-11-14T09-18-49.117Z/ui-parity/results.json):
  cancellation and retained uncertain answer, stopping settlement, passive
  relaunch and no answer replay.
- [Actual host loss](../artifacts/native/2026-11-14T09-19-35.542Z/ui-parity/results.json):
  callback expiry, saved answer and uncertainty, passive startup/history read,
  no replacement answer or Turn.
- [Pre-submit closure](../artifacts/native/2026-11-14T09-20-25.911Z/ui-parity/results.json):
  expiry removes the card without sending a partial draft or failing the Turn.
- [Adjacent approval](../artifacts/native/2026-11-14T09-21-06.174Z/ui-parity/results.json)
  passes with working-runtime experimental opt-in.
- [T1 continuation](../artifacts/native/2026-11-14T09-21-34.068Z/continuation/results.json)
  and [queue](../artifacts/native/2026-11-14T09-22-35.459Z/ui-parity/results.json)
  pass on the changed shared connection/controller.
- [Final combined mock](../artifacts/native/2026-11-14T09-23-21.906Z/mock/results.json)
  passes the conversation reference and added Stop/restart uncertainty states,
  with unchanged native store and zero provider traffic.

Root inspected these results and process/staging cleanup. App checks pass
169/169; types, lint, formatting, Clippy, native build and documentation checks pass. Transport-substituted connection tests
are unit evidence for stale reads/resync, off-screen updates, publication order,
competing/lost commands, deletion and closure; they are not native acceptance.
The initial adapter patch is `46061f64453067e849bfacb9484f0e3507fbbf8690e40993a3a5f3dd3694c2e3`,
then root corrected R1. The nonvisual source patch is
`82626db009b36e164bb32f48ea5a10d535eae69f53aa63687ee73178f86b8c04`.

Retained attempts: direct Cargo tests from Documents failed launchd launcher
connectivity before their intended flows (`/tmp/sphyrna-r5-question-adapter-tests.txt`);
selected tests passed using the repository's process staging. The red-check setup
first lacked a sibling fake-provider binary, then used the built root binaries;
the expected behavioral failure is retained above. The first mock depth run
[09-12-39.784Z](../artifacts/native/2026-11-14T09-12-39.784Z/mock/conversation/result.json)
failed on an invalid combined WebDriver text selector; scoped selectors fixed it.
The next run passed, but receipt captures were off-screen; an explicit scroll
produced the inspected [09-15-14.862Z reference](../artifacts/native/2026-11-14T09-15-14.862Z/mock/results.json).
The first real run [09-17-05.197Z](../artifacts/native/2026-11-14T09-17-05.197Z/ui-parity/results.json)
passed the answer flow but expected presentation `done` in an engine-state data
attribute; using the actual contract value `completed` fixed the assertion.
No product requirement was weakened.

Full J05 remains incomplete: native multi-select/optional/secret/async shapes,
provider-native question cancellation, installed-provider app fidelity and
answer-specific confirmation are not established. R5 continues; owner acceptance
and fixture approval remain pending.

## Current work and next boundary

R0–R4 are complete; R4 is `bc81003`. R5 default-Codex checks are `e02c173`,
protocol research is `6889129`, and durable queue controls are `b91292e`.
The conditional question slice is committed at `c78501b` after selected process/native/mock checks
and independent code/design review. Advance
paged history (J06) in the plan's dependency order. Full J01/J04/J05 still need
instance/account/Claude support, future model/mode/Plan/steer controls and the
remaining provider question shapes/gates; a conditional scripted pass does not
close those obligations. D-41 defers J09 and Session-to-Project move beyond M1;
C3 is closed by deferral. The coordinator alone
writes generated contracts, runs native acceptance and commits the assembled
tree. Specs remain draft and owner acceptance is pending.

## R5 J06 paging integration in progress

Baseline `c78501b` preserves the verified question slice. Current production still
uses full Session history; no paging acceptance is claimed. The coordinating
session owns the UI, generated TypeScript and native runs. A Terra max delegate
owns Rust engine/contracts and host changes only in
`/tmp/sphyrna-r5-paging-engine`, with no production cutover until integration.

The current code trace confirms schema v6, full-history startup and receipt
hydration, and full Session array dependencies in recovery/control paths. The
draft must include queue recovery and historical question answers, preserve the
last **completed** assistant reply as the final answer, and keep runtime cleanup
occupancy separate from terminal Turn status. Automatic J01 launch checks remain;
history reads must cause no additional provider traffic. Large Markdown/diff
rendering must remain ordinary scrolling with bounded content, without the
rejected body-part controls or silently clipped content. The
[paging brief](plans/paged-history-brief.md) owns the technical handoff.

J06 mock depth now resets the visible range to the latest three Turns on selection
and fences an older read from a prior selection, without resetting recovery
countdowns. The regression failed on the preceding source (`loading` remained
true), then passed after the fix; a second timing assertion protects a new read
at the same boundary. [Red](../artifacts/native/2026-11-14T09-38-07.789Z/selection-before-fix.txt)
and [green](../artifacts/native/2026-11-14T09-38-07.789Z/selection-after-fix.txt)
are retained. All 170 app tests, native build/typecheck, touched lint/format and
[the native mock history journey](../artifacts/native/2026-11-14T09-38-07.789Z/mock/results.json)
pass on binary SHA-256
`2e27a416fff5644dab50300b8c4c7f987a9b481f600b14aefe6d2b8a657be85b`.
The mock run left the isolated native store unchanged, caused zero provider
traffic and verified process/staging cleanup. Root viewed the new reselected
light capture and loading dark capture against the unchanged loading fixture;
no new composite/style difference was observed. Independent native Sol xhigh review found no concrete code or unlisted visual
difference after inspecting the red/green evidence and both-theme latest,
reselected, loading/prepended and fixture captures. This is mock depth evidence,
not real paging or owner acceptance.

### Current isolated engine review and migration provenance

Engine stage A is checkpointed at `d7caedb` in the isolated checkout, not integrated.
Independent native Sol xhigh review found
**R5-J06-R1** (valid-JSON header identity/parent/order mismatch accepted by reads)
and **R5-J06-R2** (nonresolved unanswered questions exposed as skipped-answer rows).
Both were reproduced, fixed and independently closed on 2026-11-14. Reads now
validate canonical identities/parents/order and text ownership before returning
projections, including first-user/last-completed-assistant relationships.
The current receipt predicate stays `Resolved || answers.length > 0`; resolved
optional empty answers remain skipped, while unanswered expiry does not invent a
response. The isolated `target/review-r5-j06/red.log` and `red-optional.log` retain
the failing cases; `green.log` records 18 passing focused history checks. Clippy,
formatting and whitespace checks pass. An earlier compilation failure from a
shared target collision is not regression evidence; the successful checks use the
isolated build target. Runtime/startup/live-overlay/host cutover is still stage B work.

The actual v6 native app now supplies
[genuine migration fixtures](../tests/fixtures/paged-history/README.md), including
working/submitted/unfinished and settled/uncertain states. The
[fixture provenance](../tests/fixtures/paged-history/provenance.json) records source
commit, binary and original database/export hashes. The
[native question run](../artifacts/native/2026-11-14T10-02-18.947Z/ui-parity/results.json)
passed; its owned processes and staging were cleaned up. Each SQL export roundtrips
to schema 6 and all nine original tables unchanged. The capture helper uses SQLite
backup on the isolated app database, never the user's app store. This closes the
fixture-origin gap. Migration and injected rollback against both exports now pass,
preserving all nine original tables, provider references, receipts, settings and
runtime tokens. Tests never execute those tokens. Independent review checked the
export/backup hashes, integrity and migration assertions.

Root's separate `/tmp/sphyrna-r5-paging-ui` checkout has an unconnected text-range
consumer using generated Rust types. Six focused checks cover late revisions,
selection/eviction, Unicode overlap, bounded retention across more than 16 MiB,
coalescing/concurrency, retry and shared admission/read limits between consumers.
Native Sol xhigh inspected the initial raw text cache
source/tests with no concrete finding; root ran the checks. These are preparation
only: actual page/text integration, live app behavior and ordinary huge
Markdown/diff rendering remain open.

### Owner-requested pause

2026-11-14: the owner requested a healthy pause. R0–R4 are complete, R5 remains
incomplete, and no background implementation or native acceptance continues.
The main app remains on its existing schema/read path with the verified mock.

- Engine checkout `/tmp/sphyrna-r5-paging-engine` is clean at `d7caedb`, retained
  by `codex/r5-paging-storage`. Stage B has no code edits. The proposed internal
  `EntityUpdate` / wire `EngineUpdate` split remains a proposal, not a finalized API.
- UI preparation `/tmp/sphyrna-r5-paging-ui` is clean at `6774f08`, retained by
  `codex/r5-paging-text`, based on `d7caedb` so its generated and Rust contracts
  match. Six text-state tests, desktop typecheck, focused lint/format and whitespace
  pass. The final shared budget/read-pool addition needs independent review before
  integration; the earlier raw text review does not cover that addition.
  `/tmp/sphyrna-r5-text-state-pause-tests.txt` retains the focused result. Temporary
  dependency symlinks were removed after checks; no dependencies were installed.
- On resume, inspect both checkpoints before writing. Begin stage B with
  summary-only startup/indexed recovery and receipt lookup, without decoding a
  full latest Turn just to obtain control metadata. Then connect active overlays,
  bounded wire events and host reads under a consistent sequence fence. Root
  owns generated TypeScript and the shared UI consumer; huge ordinary Markdown/
  diff rendering and clipboard fidelity remain unresolved integration work.
- No schema cutover, full paging pass, owner acceptance or fixture approval is
  claimed. HB is prohibited. The previous run limits and J09/C3 gate still apply.

**Resumed, 2026-11-14:** the owner explicitly resumed the goal and asked for clean
foundations, focused delivery and consideration of simpler disk/CPU alternatives.
Root rechecked all three clean trees. Terra compares storage/runtime paths against
the existing bounds; root compares rendering costs and continues the shared
consumer. The pause evidence remains historical; its outstanding integration and
review limits still apply. No requirement is relaxed by this comparison.

The [focused comparison](reference/journey-j06-recovery-findings.md#focused-alternatives-after-resume--2026-11-14)
supports keeping indexed chunks while removing duplicate legacy Turn/Item
payloads at the atomic cutover; reconstruction/rollback and physical allocation
measurements are required. Engine stage B is in progress. UI preparation now adds
bounded page-local state and a shared pending replay budget, with 12 focused
page/text checks passing and desktop typecheck/lint passing. Both changes remain
isolated and unreviewed at this new boundary. Rendering measurements establish
the existing full-body parser's cost, not a replacement or a complete PH pass.

The coordinator's Stage B1 inspection found **R5-J06-R3**: recovery from an
already-v8 store did not reuse bounded canonical header/text validation before
rewriting active Turns or unfinished Items. The delegate reproduced seven corrupt
header variants and an invalid older-active/newer-terminal ordering in
`/tmp/sphyrna-r5-paging-engine/target/v8-review/r3-red.log`. Its source correction
passes the five selected recovery checks in `r3-green.log`; independent closure
remains pending. The broader compact runtime is held at this
review boundary. B1's cold-start integration regression is still red because the
temporary eager diagnostic reconstruction has not yet been removed.

Terra released Stage B1 writes for native Sol xhigh review. Selected storage and
recovery checks, three contract-wire checks, formatting and clippy pass. A broader
library run reported 42 passing tests with the known cold-start test excluded;
this is not an all-tests pass. It also unintentionally included the self-spawning
`continuation_tests::loss_after_confirmation_before_store_keeps_session_read_only`
outside the prescribed process-staging route. The child used temporary directories
and `/tmp/sphyrna-r5-paging-engine/target/build/debug/deps`, with no real provider,
native app or captured token executed. **That result does not count as authorized
process acceptance.** The coordinator retains sole process/native acceptance
ownership; any needed replacement evidence follows the normal staging route.

Root UI preparation is now based on merge `adf7c5f`, incorporating the verified
main-tree mock fixes. New page/replay/text work remains uncommitted for review:
19 focused cache checks plus 21 retained mock history checks pass together
(`/tmp/sphyrna-r5-history-merged-tests.txt`). Typecheck and focused lint pass.
Tests cover revision-bound append/UTF-8 trim, old-selection read limits, same-view
retention during pending reads, empty-page insertions and epoch changes only on
mock app restart. Retention/empty-page failures are preserved in
`/tmp/sphyrna-r5-history-retain-empty-red.txt`. This is headless preparation only.
The isolated docs check reports missing external sibling links/artifacts; the
owning main checkout's documentation check passes. No native paging run exists.

Native Sol xhigh independently closed R3's reported failures and found no concrete
page/text preparation defect. It identified **R5-J06-R4**: an active pending
Request's original text/answer payload can differ from its internally valid
historical projection and recovery still commits. Terra is correcting this with
bounded content equality checks before mutation; cold completed bodies must stay
unread. R4 blocks broad storage/recovery review closure. Its nine failing cases,
including differences beyond the first 64 KiB, are retained in the isolated
`target/v8-review/r4-red.log`.

Root filled the review's two specific page-test gaps: replay-byte overflow before
the event limit, and Turn/nested row and encoded-byte wire limits preserving the
valid window. New current-control preparation keeps latest work, cleanup and full
pending actions independent from visible historical pages. A delayed latest-Turn
selection regression is red in `/tmp/sphyrna-r5-control-position-red.txt`, then
green in `/tmp/sphyrna-r5-control-state-tests.txt`; all 12 page and six control
checks pass in `/tmp/sphyrna-r5-page-control-tests.txt`. Current-control code is
under separate independent review. No source/controller/screen cutover is claimed.

**B1 review closure:** native Sol independently closed R4 after inspecting the
shared chunkwise Request validator and recovery call before mutation. Nine
corruptions are red/green, including differences past 64 KiB; valid large Unicode
answers and eleven named nonprocess adjacent checks pass. Root inspected the
decisive code/logs. Before B2 edits, the delegate retained all 11 dirty B1 files in
`/tmp/sphyrna-r5-paging-engine/target/v8-review/b1-reviewed-snapshot`, based on
`d7caedb`; its SHA256SUMS manifest hashes to
`3a26965116de299287b4288ad5df1fd0624c7fd50ef56e4f7a604a331c0fad00`.
B1 remains uncommitted with the unfinished runtime; this snapshot identifies the
reviewed preparation, not production acceptance.

B2 has started. The existing cold-start regression is now green in
`target/v8-review/b2-cold-green-attempt.log` after summary/indexed-recovery startup;
cold commands, active overlays, bounded events and host wiring are still in
progress. Full-store inspection will be test-only/nondefault diagnostics, with no
production full-history fallback. Independent UI follow-ups found no defect in
current-control merging, the added page-limit evidence, or the
[measured accounting optimization](reference/journey-j06-recovery-findings.md#focused-alternatives-after-resume--2026-11-14).
The eight typed real read adapters match the draft contract but remain unconnected.
No runtime/native paging pass, visual acceptance or owner choice is inferred.


### B2 review and shared-source cutover — 2026-11-14

The owner expects exceptional hundred-page message material as `.md` files;
no special giant-Markdown renderer will be built for M1. Ordinary messages,
copy fidelity and bounded history/work/diff reads remain required. Real Revert
may be deferred if it delays delivery; it is still breadth-only and does not
block this independent history package.

Independent Sol xhigh B2 review found **R5-J06-R7 (P2, open)**: fallible wire
projection after committing an accepted command could return a rejected receipt
while its durable receipt stayed accepted and its effect was skipped. Root
confirmed the call chain; Terra max owns its transactional correction and actual
red/green evidence. The same review flagged accumulated unsaved bodies after
terminal Turns. Existing lifecycle behavior retains accepted live output on
failure, so silent eviction is not an authorized fix. The saved-history bound
and volatile unsaved retention must be reported separately while this boundary
is reconciled; no total constant-memory claim is made.

Root ran `CARGO_NET_OFFLINE=true node scripts/engine-integration.mjs` in the
engine checkout with diagnostics enabled only for compiled test targets. The
staged run failed at `process_lifecycle::sqlite_failure_rolls_back_message_receipt_event_and_start_intent`:
its fault injection still referenced the removed `turns` table. The invariant
remains required; update the injection to the canonical v8 table and rerun.
`artifacts/engine/2026-11-14T12-21-21.077Z` in that checkout retains output and
`staging-cleanup.json` confirms the temporary root was removed. No native or
live model run occurred. Other unexecuted suites remain unverified.

Shared UI preparation found **R5-J06-R6**, a delayed error from `open()` waiting
for an unrelated read; its per-read reporting fix has retained red/green evidence
(`/tmp/sphyrna-r5-r6-{red,green}.txt`) and independent closure. Proposed R5-J06-R5
was withdrawn because the separate mock question validator did not permit the
claimed empty-answer path; it is not a verified regression.

The mock reader and bounded event stream now pass ten focused tests, including
actual `MockWorld` transitions through `SessionHistoryState`, and targeted lint
(`/tmp/sphyrna-mock-bounded-events{,-eslint}.log`). The selected real question
source reconciles snapshot/control reads without background Session reads;
six focused checks and lint pass (`/tmp/sphyrna-real-question-reconciliation-*.log`).
These slices still need root combined review. Root has started source/controller
cutover; old full-history screen/test consumers remain and desktop typecheck is
not green. Earlier green preparation checks do not describe this intermediate
tree. Both implementation checkouts remain isolated; no product commit or
production schema/read change is made at this documentation boundary.


Retention authority clarification: [D-37 item 6](decisions.md#d-37-project-groups-recents-approval-options-and-launch-connection)
already explicitly requires showing accepted cut-off text in a failed/interrupted
Turn until relaunch. The tentative PC-15 entry from `90ba9f1` is withdrawn: this
is an existing owner decision, not a new approval request. The engine measurement
(`/tmp/sphyrna-r5-retention-measure.txt`) ingested eight 32,768-byte partials
through real engine transitions and SQLite, alternating failure/interruption.
Resident unsaved Items/text grew from 1/32,768 to 8/262,144 and survived subsequent
Turns; the first remained readable through the paging API. Restart left zero
resident live Items/text bytes and an empty stored unfinished body. These are raw
text-byte counts, not heap or RSS measurements. Saved-history cache bounds do not
make this owner-selected volatile behavior constant in the number of interrupted
Turns. No unfinished text was made durable and no retention policy was changed.


### B2 process closure and controller recovery — 2026-11-14

**R5-J06-R7 is independently closed.** Candidate wire projections are validated
inside the SQLite transaction before committing rows/receipt/sequence. The
post-commit publisher performs no fallible store reads. Root inspected that path;
Sol xhigh checked the original refusal/accepted-receipt red case and both first
and later projection-failure rollback checks. No Interrupt or partial command
event escapes either failure; storage failure still closes the runtime safely.
Nullable `latestTurn` represents an empty mock Session truthfully, while real
control reads retain their required latest-Turn validation.

The second staged engine run at `2026-11-14T12-42-43.719Z` passed the corrected
engine rollback probe but stopped at the Codex approval rollback probe's same
obsolete table list. Root changed that probe to compare all thirteen current
canonical entity/index/text/receipt tables, retaining the exact before/after
rollback and no-native-response assertions. Neither historical failed run is
relabelled successful.

The follow-up at `2026-11-14T12-45-24.223Z` passed admission, approval and doctests.
Its `reused-evidence.json` references the nineteen previously passed executables
only after matching each binary SHA-256 and all three scripted-peer binary hashes.
Both runs' `staging-cleanup.json` confirm removal of their temporary roots.
Together they cover all compiled engine/contracts/Codex test executables on this
isolated Rust tree; this is not a single fresh aggregate or native paging pass.
`/tmp/sphyrna-r5-b2-staged-engine-{rerun,remainder}.txt` retain output; the bounded
continuation runner is preserved at the engine checkout's ignored
`artifacts/engine/run-unfinished.mjs`. The feature-off desktop host compiles
(`/tmp/sphyrna-r5-b2-host-final.txt`); diagnostics remains test-only/nondefault.

The actual shared source/controller now consumes bounded history and independent
control. Independent review found four integration races: **R8**, four retired
reads could strand a new selection; **R9**, history-only resync retired valid
live controls; **R10**, a missed Session deletion was not reconciled from the
fresh snapshot; **R11**, a removed reading anchor did not fall back to the latest
surviving page. All four have source fixes and focused passing checks; independent Sol xhigh
closed R8–R11 on the current source and retained evidence. Near-budget frozen
and replacement views remain a viewport-integration test gap. R8's red reproduces the old
fail-at-four admission semantics in the new adapter; it is not an untouched
baseline run. R9–R11 failed against the pre-fix controller before correction.

The combined current headless run passes 145 affected tests, including those
races, late-page deletion fencing, nested child eviction, question submissions
and retained mock controller journeys. Root's focused lint passes. Evidence:
`/tmp/sphyrna-r5-shared-controller-{final,eslint}.txt`,
`/tmp/sphyrna-r5-r9-r11-{red,green}.txt` and
`/tmp/sphyrna-r5-j06-r8-{red,green,focused}.log`. These are source/controller
checks. Screens still depend on full Session arrays and desktop typecheck is not
green; text/viewport/nested-render integration and combined native/visual proof
remain required. No new fixture or owner acceptance is implied.


Before screen work, root retained the reviewed dirty source files with SHA-256
manifests: engine `target/v8-review/b2-reviewed-snapshot` (26 files, manifest
`54d44a28e61b8e3474e2e2011b0ddca8fd931f115ac6384a65063612ba3d11c5`)
and UI `target/ui-review/controller-reviewed-snapshot` (33 files, manifest
`050bac011ba59abc410da59555bc8c4a8d331dc83060d4175a8ef3289b16e74d`)
inside their isolated checkouts. Generated contracts match Rust. These preserve
the review boundary without committing an assembled UI that does not yet compile.
The named clean refs remain the earlier checkpoints; dependency symlinks are not
source and must never be staged.


### Shared history screens: first connected preparation — 2026-11-14

In `/tmp/sphyrna-r5-paging-ui` (base `adf7c5f`, uncommitted preparation), the
screen now maps generated Turn/Item/Request headers through shared page/text
consumers. The obsolete full-array `SessionDetailState`, `ItemReader` and old
screen consumers are removed. Current controls remain independent. Turn edges,
ordinary content, lazy tools and nested receipt/file collections are connected;
this is not yet the production cutover. Existing fixtures are unchanged; the
new `history-content` loading/retry composite is pending owner review.

Root's native CUA browser inspection at 1280×850 used the isolated mock on port
5181, leaving the owner's port 5177 untouched. It observed latest three Turns,
PageUp prepending one older Turn, Jump to latest, send, tool/output expansion,
approval, question and terminal receipts. No console errors were observed. An
empty free-text answer caused a trailing comma in the new receipt mapping; the
mapping now excludes the empty field. Capture in the isolated checkout:
`artifacts/manual-ui/shared-history-first-walk.jpg`. This is a browser mock
observation, not a scripted native acceptance pass, a fixture comparison or owner
acceptance. A first tool-group click did not stick; a second opened and remained
open. That first observation is not yet isolated. The existing UserMessage
fold measurement also remained stale after a 319→1280 viewport resize; a fresh
selection at 1280 rendered normally. No unrelated fixture was changed.

Independent Sol xhigh closed **R5-J06-R12**: ordinary content previously reread
its complete native body on every live revision even with all matching ranges
resident. The source now reads only missing ranges. A lease lifecycle regression
uses 80 KiB plus 300 fragments, verifies exact text after every revision and only
two initial reads, with zero subsequent reads. Six checks pass in
`/tmp/sphyrna-r5-r12-green.txt`; the retained red disables resident reuse and fails
at four reads versus two (`/tmp/sphyrna-r5-r12-red.txt`). The red is a focused
behavior restoration, not the untouched original module. It does not mount React.

Child page releases now close only their matching instance; parent replacement
invalidates loaded child pages without hidden reads. Mock older reads carry the
existing 500 ms delay and failure/retry profile through the shared reader, and
selection/reset/close settle pending reads. Root inspected these seams. Current
selected evidence: 42 data checks, two page-retention/edge checks, and 113 adjacent
controller/question/queue/attachment/recovery checks pass. The first adjacent run
was stopped after its old test scheduling hung behind the new deterministic delay;
one deletion-race test also saw the cancelled delay instead of its intended late
captured response. Advancing the mock clock before the preserved gate restores
that scenario without weakening its assertions. Logs:
`/tmp/sphyrna-r5-screen-data-checks.txt`, `/tmp/sphyrna-r5-window-checks.txt`,
`/tmp/sphyrna-r5-screen-adjacent-{checks,rerun}.txt`. Desktop app TypeScript,
targeted ESLint and Vite build pass at that preparation boundary. Native N3,
rendered copy and full light/dark/narrow comparison remain unverified.

The subsequent screen review found **R13** (expanded grouped tools expose only
the first paging marker, allowing a visible later page to be evicted), **R14**
(Jump to latest is dropped behind a pending edge read, then walks intermediate
Turns) and **R15** (an incomplete live text revision briefly renders Loading,
unmounting the paced message and restarting its reveal). These were open at
that first screen-review boundary; their later corrections and closure are
recorded below. Large work/output/diff rendering, nested
resync anchors, near-budget frozen/replacement behavior and combined engine/native
verification remain required. Preparation stays uncommitted until coherent.

The owner requested a separate, read-only architecture/performance brainstorming
chat, `01a1da33-91e0-7650-8ab3-ced40d483c56`. Its first read-only report is complete: finish J06, measure live queue/lock/render costs, then choose narrow changes. No write or execution ownership was granted, and its proposals do not automatically change this run.


### Mounted consumer corrections — 2026-11-14

R13–R17 are independently closed at the source and controlled browser boundary.
Root used native CUA with the isolated Vite mock and actual shared React consumers
in `tests/browser/history-consumers.tsx`, React StrictMode and normal motion at
1280×850. This development probe has no real transport, store or provider and is
not native acceptance or design parity. Existing fixtures are unchanged.

| Finding | Observed failure | Corrected observed result |
| --- | --- | --- |
| R13 grouped tool eviction | Restoring the old group-wide marker removes call 150 after scrolling to it; only calls 1–99 remain. | Per-call markers and stable overlapping group identity retain calls 100–199; call 150 and its open output remain visible after the first page leaves. |
| R14 latest intent | Restoring drop-while-busy behavior yields `around,before` plus 38 `after` reads and 42 resident Turns, with no latest read. | The queued/coalesced latest intent waits for the older read, then issues exactly `latest`; only Turns 58–60 remain. |
| R15 live-message remount | Restoring revision-keyed observation produces two remount observations, one text-length regression and two reads on one append. | Three ordinary paced-text appends keep zero remounts/regressions and only one initial body read. |
| R16 page-only replacement | Independent review found that an unchanged old lineage could satisfy a new same-ID descriptor; the focused test failed before correction. | With only a new authoritative page prop and a held body read, the old text disappears into Loading; release displays the new body. A fresh three-append run still has zero remounts/regressions and one read. |
| R17 historical nested overread | On the original collection source, reaching call 99 reads `first,after,after` and retains all 250 calls without further scrolling. | Historical collections stop at `first,after` with 199 calls, preserving call 99's open output. Intermediate edges do not activate live following. |

R13–R15 red controls reconstruct the specific previous behaviors; they are not
untouched historical builds. All three fixed files were restored byte-for-byte
before the subsequent source review; R13 was observed green again afterwards.
R16 carries a genuine focused pre-fix failure; R17's first mounted run used the
pre-fix collection source. Sol xhigh inspected the decisive corrections and
retained evidence; it did not operate the browser independently.

Captures in the isolated checkout's `artifacts/manual-ui/`:
`r13-visible-tool-{red,green}.jpg`, `r14-latest-intent-{red,green}.jpg`,
`r15-streaming-red.jpg`, `r15-streaming-copy-green.jpg`,
`r16-page-replacement-green.jpg`, `r17-historical-work-overread-{red,green}.jpg`.
Copy reply visibly reached Copied, but the IAB clipboard API returned an empty
value; exact clipboard contents are **unverified**, not passed. Initial probe
setup had an invalid duplicate item position and was corrected before these runs.
An HMR createRoot warning is retained; fresh reloads supplied the reported cases.
The earlier full mock walkthrough also had denied linked-dependency font assets;
the probe server explicitly allows the existing real dependency path. The first
walkthrough is therefore not typography parity evidence.

Current 55 selected page/text/control/window/controller/recovery checks pass;
app TypeScript, targeted ESLint, touched formatting, Vite build and whitespace
checks pass. Logs: `/tmp/sphyrna-r5-mounted-{adjacent,types,eslint,format,build}.txt`.
The R16 delegate's 38 focused checks and pre-fix failure are retained in
`/tmp/sphyrna-r15-prop-{red,focused,tsc,eslint}.log`. Passing subsets are not summed
into a new aggregate pass.

Root preserved 65 changed/deleted source entries in the isolated checkout at
`target/ui-review/mounted-reviewed-snapshot`, base `adf7c5f`, manifest SHA-256
`f6957c6b7edcc49f97d7494f19469d2c618debf70eb0ce569511e53f88b4d786`.
The separate in-progress streaming diff parser and dependency symlinks are excluded.
The parser is preparation for bounded work/diff views, not connected behavior.

Next: integrate bounded large work/output/diff presentation, restore nested
reading anchors on resync and prove near-budget frozen/replacement behavior.
Then assemble the engine and shared consumer for PH1–PH9 and affected native
flows, exact copy and fixture/mock/real visual comparison. Production remains on
the previously committed full-read path; no paging cutover or owner acceptance
is claimed. D-41's Project move and Revert deferrals do not remove these obligations.


The standalone diff parser preparation is also released: bounded resumable
patch/add/delete scanning, 4 KiB line segments and totals only at EOF. Four
focused tests cover split headers, CRLF, Unicode, checkpoint replay and an exact
segment boundary before newline/EOF; delegate type/lint checks pass. Root read
the parser and tests; UI integration and native performance remain unverified.
A local headless comparison replaced per-character TextEncoder allocation with
UTF-8 width calculation: four runs on a 2.25 MB patch took 455–486 ms before and
51–60 ms after; a 1.8 MB Unicode line took 159–224 ms before and 14–24 ms after.
These include result/bound measurement and differing warmup, not native latency,
RSS or PH3 acceptance. No persisted line index or contract change was added.


## Owner-requested pause after mounted consumer checks

2026-11-14: the owner explicitly requested stopping work and recording what is
and is not done. This supersedes the earlier pause/resume instructions above.
No implementation, subagent or native acceptance continues. All delegates are
complete and have released ownership. The owned temporary Vite probe server on
port 5181 was stopped (session 70197 exited 130); the owner's mock on 5177 was
left untouched. No new large-output/diff UI implementation started after the
preceding mounted-consumer boundary; the continuation only inspected its inputs.

Completed and preserved:

- R0–R4 and the original ten-journey mock remain delivered at their recorded
  boundaries. R5's default-provider, durable-queue and conditional-question
  slices remain committed in main; R5/R6 are not complete.
- D-41 defers Session-to-Project move and exact Revert beyond M1; backlog entries
  and current acceptance scope are committed at `419089b`. Checkpoints, diffs
  and managed projectless launch remain M1.
- Engine preparation is checkpointed at **`a1c1e08`**, named ref
  **`codex/r5-paging-runtime-pause`**, in `/tmp/sphyrna-r5-paging-engine`.
  All 26 files exactly matched the previously reviewed B2 snapshot before commit.
  Tracked/untracked source is clean there. Earlier `d7caedb` is preserved.
- Shared UI/source preparation is checkpointed at **`7f04f26`**, named ref
  **`codex/r5-paging-consumer-pause`**, in `/tmp/sphyrna-r5-paging-ui`.
  Its 65 reviewed source entries exactly matched the mounted-review snapshot;
  the two released parser files are included with their separately recorded
  focused checks. Only the existing untracked dependency symlinks remain; they
  are not committed. Earlier `adf7c5f` is preserved.
- Generated contracts match between the two preparations. These are isolated
  preparation checkpoints, **not** merged production/native delivery. Main's
  product read/storage path is unchanged. No stash, reset, checkout switch,
  push, tag or PR was used.
- R13–R17 source/controlled-browser closure, the 55 selected checks, app typecheck,
  lint/build and parser checks remain the evidence recorded above, not a new
  aggregate pass. Whitespace checks pass on both checkpoint trees. The latest
  earlier evidence commit is `b1d8a94`.

Not done / safe next action after explicit resume:

1. Inspect the two checkpoint refs and current main before writing; do not infer
   integration from their separate passing checks. Root remains sole generated
   contract writer and native acceptance runner when work is reassigned.
2. Connect bounded large work/output/diff presentation using normal scrolling.
   Only the incremental diff parser is prepared; it is not yet consumed by the
   UI. Whole-content copy behavior and native clipboard contents still need proof.
3. Complete nested resync reading anchors and near-budget frozen/replacement
   view checks. Assemble engine/host/real source/shared consumer, then run PH1–PH9,
   affected real flows and fixture/mock/real visual comparisons. No native paging
   cutover, full parity, fixture approval or owner acceptance is claimed.
4. Continue remaining in-scope M1 integrations in the plan's dependency order.
   Packaging/signing remains unauthorized; post-M1 architecture stays queued.

The separate owner-requested architecture chat's planning edits in main are
preserved, unstaged and uncommitted: its new plan plus navigation/roadmap/status
and active-plan links. They were not folded into these pause checkpoints and do
not authorize implementation. Ignored snapshots, captures and logs remain local;
source survives through the named refs even if temporary worktrees are removed.
