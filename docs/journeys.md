# Journeys and delivery evidence

Closed on 2026-11-20 (D-49): this file is history and gets no new entries. What
was observed for later work is in each Linear issue's result. Last updated
2026-11-18. This file defines the ten user journeys and keeps the dated
evidence of what was built and observed up to then. It is not a task board: current tasks,
their state and what waits for the owner are in Linear
([tracking](workflows/tracking.md)). The [journey workflow](workflows/journey.md)
owns the method.

Entries below the journey table are historical records. They keep their original
wording, codes and source identities; the [old identifier map](backlog.md#old-identifiers)
translates the codes. A recorded observation applies to its recorded build and
renews no old permission.

## Journey stages

This table records the 2026-11-18 snapshot. Use [status](status.md) and Linear for
the current app and task state, and the [dossier index](reference/README.md#m1-journey-dossiers)
for journey research.

| Journey | Works in the real application | Remaining work |
| --- | --- | --- |
| [Launch and providers](reference/journey-j01-providers-findings.md) | Automatic checks for the default Codex provider; provider Settings page | Claude Code, instances and accounts: [GEN-14](https://linear.app/gencberke/issue/GEN-14), [GEN-15](https://linear.app/gencberke/issue/GEN-15), [GEN-16](https://linear.app/gencberke/issue/GEN-16), [GEN-17](https://linear.app/gencberke/issue/GEN-17) |
| [Projects and Sessions](reference/journey-j02-projects-findings.md) | Create, rename, pin, order and delete; same-folder promotion | Start without a folder: [GEN-18](https://linear.app/gencberke/issue/GEN-18). Moving a Session into a Project is deferred: [GEN-43](https://linear.app/gencberke/issue/GEN-43) |
| [Conversation and work](reference/journey-j03-conversation-findings.md) | Messages, streaming, tools and outcomes | Plans, tasks and usage: [GEN-22](https://linear.app/gencberke/issue/GEN-22) |
| [Control ongoing work](reference/journey-j04-work-control-findings.md) | Stop; durable queue with delete and Resume | Steer, modes and options: [GEN-19](https://linear.app/gencberke/issue/GEN-19) |
| [Approvals and questions](reference/journey-j05-requests-findings.md) | Codex approvals; a conditional subset of blocking questions | General questions and cancellation: [GEN-20](https://linear.app/gencberke/issue/GEN-20); Enter bug: [GEN-21](https://linear.app/gencberke/issue/GEN-21) |
| [History and recovery](reference/journey-j06-recovery-findings.md) | Paged history, reader position, large output, Retry, diff updates, restart | Owner acceptance: [GEN-11](https://linear.app/gencberke/issue/GEN-11); memory use of very large output: [GEN-35](https://linear.app/gencberke/issue/GEN-35) |
| [Attachments and editor links](reference/journey-j07-attachments-findings.md) | Not connected | [GEN-23](https://linear.app/gencberke/issue/GEN-23), [GEN-24](https://linear.app/gencberke/issue/GEN-24) |
| [Git and changes](reference/journey-j08-changes-findings.md) | Read-only panel of current uncommitted changes | Owner acceptance: [GEN-12](https://linear.app/gencberke/issue/GEN-12). Per-Turn diffs and Git actions are later |
| [Exact Revert](reference/journey-j09-revert-findings.md) | Deferred beyond M1 (D-41) | [GEN-42](https://linear.app/gencberke/issue/GEN-42) |
| [Settings and shell](reference/journey-j10-settings-findings.md) | Shell, provider page; Appearance (light/dark, Neutral/Warm/Cool, Motion, sidebar and conversation transparency) saved and applied, owner acceptance pending ([GEN-47](https://linear.app/gencberke/issue/GEN-47), [checkpoint](archive/ui-implementation-checkpoint-before-gen-130.md#gen-47-color-themes-and-window-transparency--2026-11-15)) | [GEN-25](https://linear.app/gencberke/issue/GEN-25), [GEN-26](https://linear.app/gencberke/issue/GEN-26), [GEN-27](https://linear.app/gencberke/issue/GEN-27) |

Every in-scope journey still needs the owner's acceptance where its issue says
so. The [roadmap](roadmap.md) gives scope and dependencies.

## GEN-59 and GEN-87 Claude engine evidence

2026-11-15: the engine-only integration is built on `564e81c`, uncommitted in the
GEN-87 worktree. Test providers have left the production interface. Codex and
Claude share the existing owned-process mechanism; the Claude adapter drives
stream-JSON, approvals, questions, Stop and native conversation resume.

The assembled deterministic checks passed: 22 Claude adapter process cases,
3 real-engine/SQLite cases, 14 peer cases, 21 existing runtime/registry/admission
cases, and the resolved-model persistence case. Native C2-command and C6 also
passed for the Codex path after the shared-runtime move. Source identity, evidence
paths and command/check limits are in the [engine plan](archive/claude-engine-2026-11-20.md#observed-checks).

This proves an engine slice, not Claude availability in the ordinary UI. No live
model call, native Claude journey, final design comparison or owner acceptance
was performed. The design branch advanced separately; these native results do
not accept its assembled appearance. GEN-15 retains those integration gates.

## Owner review queue

What waits for the owner is the set of Linear issues assigned to the owner. The
pending designs and provisional choices that used to be listed here are collected
in [GEN-30](https://linear.app/gencberke/issue/GEN-30); the history and Changes results are [GEN-11](https://linear.app/gencberke/issue/GEN-11) and [GEN-12](https://linear.app/gencberke/issue/GEN-12). The original
numbered queue and the other former live sections are preserved in the
[archived board](archive/journey-board-2026-11-15.md); alternatives are in the [choice register](archive/mock-first-m1-run.md#provisional-choices-awaiting-the-owner).
Existing provisional designs are not approved by this move.

## Open the mock

Historical recipe. GEN-173 removed the mock entry and command. See the
[journey workflow](workflows/journey.md) for the current real-app and fixture routes.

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
Use `scenario=pilot` for the original approval-only walk from the first mock-first round (R1). Browser reload starts
a fresh seeded world. Mock tools also provide **Reload renderer** (recreate the
controller over the same world) and **Restart app** (simulate interruption and
recovery). These development actions do not establish real process persistence.

All ten breadth journeys passed the assembled walk of the second mock-first round (R2). The entry uses only in-memory
state and simulated platform actions; it never opens the real store/workspace
or starts a provider.

## Evidence and commits

The entries below retain their original source identities, observed boundaries
and failures. D-42 supersedes their execution instructions and mock delivery
gates; the current assignment is at the top of this board.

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
  pass. [Calibration](archive/mock-first-calibration.md) records comparison and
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
  Independent visual comparison has no open findings; [limits and captures](archive/mock-first-calibration.md#j03j05-breadth-comparison).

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
  indexed-detail cost remains bounded. [Visual comparison](archive/mock-first-calibration.md#j02-breadth-comparison)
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
  in [calibration](archive/mock-first-calibration.md#j04-breadth-comparison).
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
manual/blocked countdown. [Visual comparison](archive/mock-first-calibration.md#j06-breadth-comparison)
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
  recorded in [calibration](archive/mock-first-calibration.md#j01-breadth-comparison).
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
  [calibration](archive/mock-first-calibration.md#j08-breadth-comparison) separates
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
  app state pairs and seven fixture pairs. [Calibration](archive/mock-first-calibration.md#j07-breadth-comparison)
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
[Visual comparison](archive/mock-first-calibration.md#j01-real-default-provider-comparison)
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

[Visual comparison](archive/mock-first-calibration.md#j04-real-queue-comparison)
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
[Visual comparison](archive/mock-first-calibration.md#j05-real-question-comparison)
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

Historical R5 handoff; superseded for sequencing by D-42 and the recovery plan.
Its unresolved technical obligations remain open.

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
[paging brief](archive/paged-history-brief.md) owns the technical handoff.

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

D-42 continuation note, 2026-11-14: this preserves the product-source pause
and exact unfinished obligations. The current [recovery plan](archive/architecture-recovery-2026-11-15.md)
supersedes its post-M1 sequencing and old execution assignment. Documentation
and non-destructive preservation proceeded; product/native execution did not.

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

## A2 first assembled native history and message flow

2026-11-14: explicitly assigned by the owner. The coordinating session imported
95 product paths from engine a1c1e08 and UI 7f04f26 into the authoritative checkout,
including the earlier storage foundation. Rust contracts are from the engine;
generated TypeScript matches. Recovery docs, named refs and old worktrees were
preserved. No dependency substitution, commit or worktree removal occurred.

[Exact source/check manifest](../artifacts/recovery/2026-11-14-a2/assembled-source.json)
and [integration inputs/before-images](../artifacts/recovery/2026-11-14-a2/integration-inputs.json)
identify the dirty-tree assembly on HEAD 0fca238. All 95 imported path hashes
still match their checkpoint blobs; the three final native test files are
snapshotted separately. No product fix beyond assembly was needed for this slice.

The actual Tauri/WebKit binary, host, engine, SQLite and production Codex adapter
ran together. Only the external provider process was scripted. All native runs
below share binary SHA256
767a96f41b74501b857aa0caa4c3fc80adce0562624509ae2bdfc646904b8ba3.
All workspaces/stores were disposable; the owner's data was not used.

| Check | Evidence | Observed result |
| --- | --- | --- |
| Main conversation / adjacent navigation | [final main](../artifacts/native/2026-11-14T15-53-33.254Z/ui-parity/results.json) | Send/stream/settle, working draft, same-Session follow-up without remount, Session drafts/navigation and 760px captures passed. Tool groups now genuinely expand before capture. |
| Stop with pending approval | [interrupt](../artifacts/native/2026-11-14T15-40-54.308Z/ui-parity/results.json) | Existing Stop → Stopping → Interrupted path passed on the same binary. |
| First bounded history/message flow | [final paging smoke](../artifacts/native/2026-11-14T15-53-47.160Z/ui-parity/paging-smoke/result.json) | Four UI-sent completed Turns reopen as latest three; the first is absent until an older read. The oldest user message is then visible. Jump to latest, same-Session follow-up, visible answer/actual ordinary.txt write, Quit/restart and saved follow-up passed. |
| Affected fixture previews | [focused fixtures](../artifacts/native/2026-11-14T15-53-53.606Z/ui-parity/results.json) | Eleven existing Turn/composer/tool/history-edge/history-content states captured in both themes; no fixture was changed or approved. |
| Page/control/text behavior | Four selected existing app suites | 28 passed, zero failed. |
| Store compatibility / rollback | [migration log](../artifacts/recovery/2026-11-14-a2/migration-checks.log) | Four v8 checks passed: genuine v6 preservation, v6/v7 rollback, corrupt-projection refusal and the existing physical-page measurement. No new RSS/performance claim. |
| Quality | Exact commands in the manifest | Generated contracts, desktop typecheck/native build, focused ESLint/Prettier, Rust format and normal host compile without acceptance passed. |

### Failed attempts and capture corrections

[All attempts](../artifacts/recovery/2026-11-14-a2/native-runs.json) retain their
original result and cleanup. Two smoke attempts at 15:39:34 and 15:41:34 UTC failed
at older loading: the installed embedded driver ignores wheel element origin,
sends to viewport (0,0), and scrolls the window rather than the nested history.
Read-only event/geometry diagnostics showed both events on the header. Its
installed actions/executor source confirmed that limitation. The corrected test
positions the actual scroll viewport and uses measured coordinates; it injects
no domain state/event or backend command. Physical wheel/trackpad remains open.

The stronger 15:48:43 UTC smoke visibly read the oldest message, then timed out
waiting for a follow-up inside the older retained window. The saved store had
five Turns and a completed latest status: work had completed while the reader's
position stayed preserved. The scenario now explicitly uses Jump to latest
before continuing, consistent with the agreed reading policy. No product
scrolling policy was changed. The earlier partial pass is not the final proof.

Independent image inspection found two test-capture gaps: a stale direct-child
disclosure selector skipped tool expansion; immediate screenshots mixed hydrated
and Loading content states. Helpers now assert real expansion/call visibility
and wait for visible content hydration/errors. Final main/smoke/fixture captures
were rerun; prior captures are retained rather than relabelled.

### Visual comparison and remaining boundary

Independent read-only comparison by /root/a2_visual_comparison opened actual PNGs
in both themes and rechecked corrected captures. Working/settled Turn anatomy,
composer surfaces, expanded call indentation/guides/icons and the narrow view
showed no consequential introduced clipping/overlap. The final follow-up pairs
show the same hydrated completed state. Data/capability differences remain:
queue Send + separate Stop versus older Stop-only composer fixture; current/next
settings and steering explanation; model/usage and call count/exit-code/duration
availability. These are listed differences, not exact content/pixel parity.

Comparable native reading states:
[latest three](../artifacts/native/2026-11-14T15-53-47.160Z/ui-parity/paging-smoke/latest-three-light.png),
[older message visible](../artifacts/native/2026-11-14T15-53-47.160Z/ui-parity/paging-smoke/older-loaded-light.png).
Reference/application examples:
[expanded tool fixture](../artifacts/native/2026-11-14T15-53-53.606Z/ui-parity/history-fixtures/session-timeline_tool-run-openRunWithFailure-light.png),
[expanded real work](../artifacts/native/2026-11-14T15-53-33.254Z/ui-parity/main/settled-runs-open-light.png).

This closes A2's first assembled flow only. Full PH1–PH9, large work/output/diff,
near-budget/nested resync anchors, exact clipboard, native loading/retry,
physical input/motion/hover/focus, installed-provider gates and M1 remain open.
The legacy native SQL inspector still reads removed turns/items payload tables;
adapt it to canonical v8 before the broader history/queue/question suites or
aggregate, which are not claimed here. Previous isolated evidence is not a
fresh pass for those flows. PC-01/other pending designs and owner acceptance
remain; the new history-content fixtures are still pending.

Every selected native attempt verified owned-process cleanup and removed its
staging root. Delegates released their paths. Next is A3's bounded library
assessment on this assembled source, while A4/A5 retain foundation completion
and eventual worktree disposition. No A3 dependency or cleanup is started by
this A2 closeout.

## A3 assistant-ui comparison and diff candidate

2026-11-14, owner-assigned assembled evaluation. Completion owner: coordinating
Codex session; sole product writer/native runner. Read-only API/diff research
and independent image comparison released their scopes. No commit or worktree
cleanup occurred. [Decision and next slice](archive/architecture-recovery-2026-11-15.md#a3-viewport-evaluation--closed-without-adoption).

The old isolated trial was adapted to the current bounded history UI using
`@assistant-ui/store@0.3.23`'s public client viewport controller. No full runtime
or mirrored message store. Candidate: 90 product lines removed, 58 added across
SessionView/history-messages; net −32, with real-entry JS +5,871 bytes / gzip
+2,211. It replaced custom follow/resize/scroll and experimentally removed
reader geometry. Paging, control, visible-Turn reporting and retention remain
application responsibilities.

### Native comparison

All runs used the actual Tauri/WebKit, engine, SQLite and production adapter;
only the external Codex process was scripted, with disposable data. Source,
bundle manifests and all seven attempts are in the
[A3 manifest](../artifacts/recovery/2026-11-14-a3-assistant-ui/native-runs.json).

| Source / run under artifacts/native | Result |
| --- | --- |
| Original A2, `2026-11-14T16-10-29.678Z`, chat-scroll | Passed stream/follow, reader-held settlement, Jump, continuation, Stop/draft/navigation and actual file effect. At 40 px from the end, Jump absent. |
| Original A2, `2026-11-14T16-11-30.245Z`, stronger paging-offset probe | Failed: stable Item offset 88 → 45.75 CSS px after prepend/hydration. No library present. |
| Candidate, `2026-11-14T16-13-24.350Z`, chat-scroll | Reached the other assertions, then failed near-end preservation: Jump present at the same 40 px distance. |
| Candidate, `2026-11-14T16-14-34.607Z`, paging-offset probe | Failed with the same 42.25 px drift; candidate does not solve this existing gap. |
| Candidate, `2026-11-14T16-15-09.597Z`, fresh matched-state captures | Other chat assertions pass before the final near-end preservation assertion fails; light/dark/full/reduced pictures retained. |
| Restored product, `2026-11-14T16-16-03.556Z`, chat-scroll | Passed including near-end policy; fresh baseline pictures. |
| Restored product, `2026-11-14T16-17-31.765Z`, ordinary paging-smoke | Passed latest-three, older message read, Jump, same-Session follow-up/file effect and Quit/restart. Does not assert pixel-stable prepend. |

Original binary: `767a96f41b74501b857aa0caa4c3fc80adce0562624509ae2bdfc646904b8ba3`.
Candidate: `55744ed9f4ff9e22` prefix (full hash in manifest). Restored final build:
`d722c426bda577aebabcb130d50d27b5d7a012fa8faef783fdb85a92a5bb4f2f`;
both final selected cases use it. No binary-identity equivalence is assumed.
Every attempt records owned-process cleanup and removed staging roots.

Decision: **do not adopt this viewport replacement**. The public controller has
no configurable equivalent of the existing 48 px following policy and cannot
replace continuous Turn/Item anchor restoration across nested hydration,
eviction and resync. Keeping both would retain most custom geometry and create
conflicting ownership. Exact candidate sources/patches and the failed stronger
probe are preserved locally; the original ordinary paging smoke was retained,
not weakened to turn the measured anchor failure green.

All 95 A2 product path hashes (including deletions), desktop package manifest and
lockfile match their pre-trial bytes. The temporary application dependency was
removed. The durable change is the reusable chat-scroll case/registration and
owning docs. No Rust, contract, fixture, token or current product behavior change
is claimed. The newly measured 42.25 px drift remains an A4/ENG-2 obligation.

### Independent appearance comparison and limits

Read-only /root/a3_visual_comparison opened the actual fresh baseline/candidate
following, reading, settled-at-end, stopped and narrow-reselected light/dark
reduced pairs, plus near-end light/dark and a full-motion-mode appearance.
The extra Jump pill is visible in the candidate at 40 px; no additional
introduced clipping, overlap or anatomy difference was found. Existing reading
Jump overlays transcript text in both versions. Timestamps differ as expected.

Direct same-state pictures:
[restored near-end light](../artifacts/native/2026-11-14T16-16-03.556Z/ui-parity/chat-scroll/near-end-light-reduced.png),
[candidate near-end light](../artifacts/native/2026-11-14T16-15-09.597Z/ui-parity/chat-scroll/near-end-light-reduced.png);
[restored dark](../artifacts/native/2026-11-14T16-16-03.556Z/ui-parity/chat-scroll/near-end-dark-reduced.png),
[candidate dark](../artifacts/native/2026-11-14T16-15-09.597Z/ui-parity/chat-scroll/near-end-dark-reduced.png).

This is before/candidate comparison, not approval of fixtures or all paging.
PC-01 remains provisional. Physical wheel/trackpad, motion timing, native
loading/retry, nested/evicted/resync anchors, large output/diff, exact clipboard
and full PH1–PH9 remain open. No full aggregate or live-provider pass is claimed.

### Diff research and next boundary

Pierre 1.6.4 is a trial candidate only; official public API/registry and current
callsites were inspected. Start with the real provider FileChangeCard body,
preserving header/disclosure/counts, loading/retry and Copy diff. Replace no
engine/schema, historical source or encoded-byte ownership. Its patch parser
takes a full string, while Sphyrna has no canonical before/after file bodies;
partial metadata does not make it an incremental history parser. Existing
DiffLines also serves Changes and Turn rollups.

The [plan's selected native trial](archive/architecture-recovery-2026-11-15.md#a3-next-slice--real-diff-body-evaluation)
defines success, large/Unicode/error/revision/clipboard, WebKit/theme/scroll and
bundle checks. No Pierre package was installed or native diff behavior verified
in this slice. A3 continues there; A4/A5/M1 are not closed by this evaluation.

## A3 Pierre provider-card trial and composer cleanup

2026-11-14, owner-assigned first real card trial and D-43 cleanup. Root owns
completion, product/dependency/test writes and the sole native runner. No new
checkout, commit, checkpoint/index/HEAD/ref operation or live provider call. Only the external
Codex peer is scripted; UI, WebKit/Tauri, engine, SQLite and adapter remain real.
[Selection/remaining boundary](archive/architecture-recovery-2026-11-15.md#a3-pierre-result--provider-cards-and-quiet-composer).

### Observed result and code responsibility

- Pinned `@pierre/diffs@1.6.4` (Apache-2.0) renders the actual provider card body
  through its public APIs, preserving headers, counts, disclosure and Copy diff.
  File-local virtualization owns row layout; conversation/history ownership stays
  unchanged. Source coordinates and copy content are not reinterpreted as Git
  workspace state or authorship.
- Small native add/update/delete rows preserve line numbers, literal `---`/`+++`
  source lines and hunk gaps. OS clipboard reads match all three expected copies
  exactly; no clipboard API or permission was substituted.
- A real 10,003-row two-hunk patch mounts 37 rows at start/38 at end, exposes the
  final hunk and an 11 KB Unicode line, wraps narrowly, reopens and copies exactly.
  This is bounded DOM evidence, not a parse-memory/RSS/startup or unlimited-size claim.
- An unusable provider patch reports Line diff unavailable, without a misleading
  empty result or Copy button. Its pending fixture is `fileChangeUnavailable`.
- Current work/Next turn/steering explanations and duplicate ordinary Working
  activity line are removed. Turn status, transition feedback, Stop, queue/Resume,
  guidance receipts and drafts remain. Frozen label-building is removed; Resume
  uses an explicit active flag.
- The existing provider parser/copy serializer and legacy DiffLines consumers
  remain. Incremental history-diff-parser is still not in production. Runtime
  TS/TSX grows by 100 lines (112 including the pending error fixture): no net code
  reduction is claimed. [Exact delta](../artifacts/recovery/2026-11-14-a3-pierre/product-delta.json).
- Real-entry static JS grows by 337,119 bytes; separately gzipped chunks by
  89,959. Mock/fixture and lazy grammar chunks are excluded.
  [Bundle method/files](../artifacts/recovery/2026-11-14-a3-pierre/bundle-comparison.json).

### Native evidence and failures

Final desktop acceptance binary:
`eb94c59cb4ea9d377608535a08168c282d5a2ce212738fd462ea2b6f48f6429a`.
All five final cases below use it. [Full attempt/source/check manifest](../artifacts/recovery/2026-11-14-a3-pierre/final-source-and-checks.json).

| Case / run under artifacts/native | Result |
| --- | --- |
| `2026-11-14T17-02-36.909Z/codex/C2-file` | Passed real add/update/delete, hunk numbers, literal prefixes, actual file effects, exact clipboard and light/dark/narrow captures. |
| `2026-11-14T17-04-27.163Z/ui-parity/diff-unavailable` | Passed honest unavailable state, absent Copy and continued real work/file effect. |
| `2026-11-14T17-05-47.874Z/ui-parity/chat-scroll` | Passed all four text removals, stream/follow/reader/Jump, same-Session continuation, Stop/draft/navigation and file effect. |
| `2026-11-14T17-07-28.972Z/ui-parity/diff-fixtures` | Five selected fixture states captured light/dark; native renderer hydration observed before capture. This is design evidence, not an engine test. |
| `2026-11-14T17-09-03.402Z/ui-parity/diff-large` | Passed first/final hunk, bounded mounted rows, full long Unicode/narrow wrap, close/reopen and exact large clipboard. |

Before small-card/copy captures are
`2026-11-14T16-40-11.823Z/codex/C2-file` on the prior `d722c426` binary. Earlier
prototype runs/results remain in the [attempt manifest](../artifacts/recovery/2026-11-14-a3-pierre/native-runs.json):

- First visual comparison found extra padding, missing separator, repeated alpha
  backgrounds and a 6 px WebKit horizontal-scrollbar reservation even in wrap
  mode. CSS and matching public metrics now fix these; small-card heights/colors
  match the observed previous app. No reference was edited to hide a mismatch.
- Large 16:48 failed before rendering because the new test-peer scenario still
  requested approval; its scripted scenario was corrected. 16:53 reached the
  card but its new text assertion incorrectly required spaces between flex
  labels. Neither failure is evidence against Pierre.
- Large 16:55/16:57/16:58 failed at the actual final hunk. Diagnostics show stable
  `scrollTop=159776`, `clientHeight=288`, `scrollHeight=160064`, with only the end
  of the first hunk rendered and a 64 px blank tail. Offset compaction alone
  did not fix it. Public `hunkLineCount:1` avoids 1.6.4's final-window batch
  rounding; 17:00 passed, then the final assembled 17:09 run passed again.
  That native check fails without this setting. The partial-offset adaptation
  follows attributed pinned T3 source; no T3 package patch/private API is used.

Every attempt verifies owned-process cleanup and removed staging roots. The test
temporarily uses the actual clipboard and restores previous plain text privately.
Final desktop types/build, focused ESLint/Prettier, Rust format, test syntax and
documentation/whitespace checks pass. No aggregate, live-provider or full paging
acceptance is claimed. Current product/fixture/test source hashes and preserved
inputs are local ignored artifacts; transfer them or rerun for another checkout.

### Independent comparison and next boundary

Read-only /root/a3_visual_comparison opened actual final small-card, quiet
working/stopped, large start/end/Unicode and unavailable images in both themes,
plus the affected file/paused/uncertain fixture states. The reported introduced
color/spacing/scroll-position differences are resolved; no remaining introduced
clipping/overlap was observed in these captures. Header/number/prefix/gap and
error-message anatomy remain readable. Intentional D-43 text removal is separate.

Small-card comparison:
[before light](../artifacts/native/2026-11-14T16-40-11.823Z/codex/C2-file/file-diff-light-reduced.png),
[final light](../artifacts/native/2026-11-14T17-02-36.909Z/codex/C2-file/file-diff-light-reduced.png);
[before dark](../artifacts/native/2026-11-14T16-40-11.823Z/codex/C2-file/file-diff-dark-reduced.png),
[final dark](../artifacts/native/2026-11-14T17-02-36.909Z/codex/C2-file/file-diff-dark-reduced.png).
New states:
[quiet working](../artifacts/native/2026-11-14T17-05-47.874Z/ui-parity/chat-scroll/following-light-reduced.png),
[large final hunk](../artifacts/native/2026-11-14T17-09-03.402Z/ui-parity/diff-large/large-diff-end-light-reduced.png),
[unavailable](../artifacts/native/2026-11-14T17-04-27.163Z/ui-parity/diff-unavailable/diff-unavailable-light-reduced.png).

This closes the assigned first trial, not project-wide library adoption or the
current-workspace Changes feature. New large states have no approved before pair;
fixture/owner acceptance, physical input/motion timing, same-mounted-card revision
replacement, native text-read failure and full history/clipboard budgets remain
open. Next is D-43's dedicated read-only uncommitted workspace query/view. No
Turn rollup or checkpoint integration is required; the mock-only Changes model
is not a real query. Existing A4 prepend drift/full PH1–PH9 and A5 remain open.

## A3 current uncommitted workspace Changes

2026-11-14, owner-assigned D-43 query/panel. Root is the sole product/contracts/
native completion owner; Git/source delegates were read-only. No actual checkout
or worktree was switched or removed, and no commit/publication was performed.
Only the external Codex peer is scripted; UI, native WebKit/Tauri, engine/SQLite,
adapter and Git are real. Git setup mutations below belong only to disposable
test fixtures, never the owner's repository.

### Observed result

- The selected Session authorizes a separate current-workspace query. It reads
  staged/unstaged/nonignored untracked changes, including external edits, unborn
  repositories and nested-folder scope. No Turn capture or checkpoint diff is
  used. A staged change canceled in working bytes remains two layer entries;
  recreated staged deletions also remain distinct. File counts use unique paths.
- Panel open/reopen, visible Refresh and terminal provider work refresh current
  state. One running read plus a trailing refresh coalesces requests; selection,
  deletion, epoch/resync and close invalidate stale responses. Switching real
  Sessions and restarting reloads the correct workspace.
- Current Changes uses the shared Pierre body and existing file controls, with
  independent layer/path identities, wrapping and exact complete raw-patch Copy.
  The real Changes body no longer calls custom DiffLines; legacy checkpoint
  mock previews still do. No Turn picker, checkpoint notice, init or Revert.
- Clean, no Git, missing folder, query failure/Retry, binary/non-UTF-8, conflict
  and preview limits remain distinct. The first query bounds entries (200),
  files/blobs (1 MiB), each patch (256 KiB), total patch bytes (2 MiB), command
  time (5 seconds) and total query time (15 seconds). Omitted bodies cannot be
  copied as complete patches. Aggregate counts are hidden when incomplete.
- Product reads preserve index bytes, HEAD, refs and workspace bytes in selected
  real-Git/native checks. Symlink targets are not followed. Submodule contents
  and configured nonempty clean/process filters are excluded; a configured
  filter makes the whole initial preview unavailable before it can run.

### Source, checks and retained failures

Final desktop binary:
`c1da6ad5437bc9fb55cfd46bed0d61914ceec57cec170f18adc22954d77384c7`.
Source is the dirty `codex/durable-history` checkout at `0fca238`, not a committed
release. [Source/build/check manifest](../artifacts/recovery/2026-11-14-workspace-changes/final-source-and-checks.json)
and preserved before/after files are local ignored artifacts.

| Selected check | Result / evidence |
| --- | --- |
| `sphyrna-checkpoint --test working_changes` | Six real-Git tests pass: mixed/canceled/recreated changes, ignored/force-tracked/tab paths, unborn/nested/no-Git/missing, binary/non-UTF-8/large/symlink, conflicts, entry/patch budgets and filter refusal; index/HEAD/ref assertions. |
| `sphyrna-checkpoint --lib git_read::tests` | Output limit is explicit; deadline kills/reaps the owned process group and closes inherited pipes. |
| `tests/app/workspace-changes-source.test.mjs` | Five deferred-read cases pass: A→B→A, coalescing/settlement, error/retry, epoch/workspace/deletion and panel/lifetime close. |
| `pnpm test:native --ui-parity --case workspace-changes` | [18:01 final real flow](../artifacts/native/2026-11-14T18-01-30.078Z/ui-parity/workspace-changes/result.json) passes visible real data, exact staged/new-file OS clipboard, manual/reopen/settlement refresh, wrap/narrow, Session switch/restart and no-Git/filter/Git error/missing/Retry/clean. |
| `pnpm test:native --codex --case C2-file --built` | [18:02 adjacent case](../artifacts/native/2026-11-14T18-02-09.190Z/codex/C2-file/result.json) passes actual provider add/update/delete, line numbers and all three exact clipboard copies after the shared renderer extension. |
| `pnpm test:native --ui-parity --case workspace-fixtures --built` | [18:02 pending fixtures](../artifacts/native/2026-11-14T18-02-39.774Z/ui-parity/workspace-fixtures/result.json) capture current folded/staged/limits/clean/loading/no-Git/unavailable/error in both themes. Fixture inspection is not native behavior acceptance. |

The first 17:58 native flow and 18:00 fixtures passed on `d5b0550b`; its narrow
capture with the sidebar open crushed the conversation. The final narrow case
uses the existing visible Hide sidebar control; it does not fix or pass automatic
shared-shell responsiveness. A new tracked non-UTF-8 regression first failed by
rejecting the whole query; it now marks that file binary without losing other
entries, and the six Git tests plus final rebuilt native flow pass. A test-only
Debug-bound compile error was corrected before the subprocess checks ran.

All native attempts verify owned-provider/host cleanup and staging-root removal.
The clipboard check restores prior plain text privately. Desktop typecheck,
generated contracts, Rust/host compile and format, contract wire tests, ESLint,
focused Prettier and documentation/whitespace checks pass. The full
`pnpm format:check` reports existing formatting in `tests/app/history-window.test.mjs`
and `apps/desktop/src/fixtures/fixture-gallery.tsx`; both are unchanged from the
earlier source manifest and were not reformatted in this slice. No aggregate, live provider,
RSS/startup or full M1 acceptance is claimed.

### Independent visual comparison and limits

Read-only /root/a3_visual_comparison opened the actual final app images and the
pending fixtures in both themes. Folded/staged/limits/clean/no-Git/folder-unavailable
anatomy, order, labels, colors, spacing and typography match in the inspected
states; no introduced clipping or overlap was reported. The fresh sidebar-hidden
narrow Unicode view remains readable. Copy checkmarks/focus rings, tooltip state
and differing fixture/native frame heights are recorded interaction/frame
differences. Pending fixtures are not approved baselines.

Comparable crops: [light pair](../artifacts/recovery/2026-11-14-workspace-changes/staged-pair-light.png),
[dark pair](../artifacts/recovery/2026-11-14-workspace-changes/staged-pair-dark.png).
Full native [staged light](../artifacts/native/2026-11-14T18-01-30.078Z/ui-parity/workspace-changes/workspace-current-staged-light-reduced.png)
and [narrow dark](../artifacts/native/2026-11-14T18-01-30.078Z/ui-parity/workspace-changes/workspace-current-narrow-dark-reduced.png)
remain available with the fixture captures above.

Owner/fixture acceptance is pending. Native loading timing, conflict/partial-list
images, physical input/motion timing and automatic sidebar-open narrow layout
are unverified here; conflict/limits semantics have real-Git integration evidence.
External files are refreshed on request/reopen rather than continuously watched.
Filter repositories and oversized bodies retain explicit initial limits. Broader
history-diff revision/read-failure/resource gates, existing 42.25 px prepend drift,
full PH1–PH9 and A5 worktree disposition remain open. Detailed Git/branch actions
and per-Turn checkpoint comparison are not added to this first view.

## A4 older-message reading position

2026-11-14, first bounded A4 assignment. Root owns completion, SessionView,
focused test changes and the sole native runner; evidence/design agents are
read-only. No engine/schema/dependency/Git/worktree change is part of this slice.
Current source is the dirty `codex/durable-history` checkout at `0fca238`.
[Preserved source, exact checks and run manifest](../artifacts/recovery/2026-11-14-a4-prepend-anchor/final-source-and-checks.json).

### Cause and observed behavior

The stronger native offset check was restored rather than accepting the earlier
reachability-only smoke as anchor evidence. The current short-message baseline
reproduces **88→61.75 CSS px** for the same Item. Anchor restoration first brings
the Item back near its target, then its own scroll event re-enables near-end live
following and moves it again. SessionView now ignores an event whose position
was already recorded by restoration. Actual changed positions still update
reading/follow intent. No layout, copy, token, fixture or library changes.

The original A3 88→45.75 result remains historical; this run uses current source
and one top-edge reading movement, without a second wheel input during the
measurement. It does not silently transfer acceptance from that older build.

Final product acceptance binary:
`9dae6e88daae1e91a780d03927804d7fcc0d235ceb1634a7ebe30ae1304e4836`.

| Native evidence | Observed result |
| --- | --- |
| [18:16 baseline](../artifacts/native/2026-11-14T18-16-37.887Z/ui-parity/paging-smoke/result.json), prior `c1da6ad5` binary | Failed the strengthened same-Item offset assertion, 88→61.75 px; no product fix present. |
| [18:17 first correction](../artifacts/native/2026-11-14T18-17-16.104Z/ui-parity/paging-smoke/result.json) | Passed short prepend/hydration, 88→88.75 px, plus existing latest/older/Jump/send/file/Quit/restart. |
| [18:22 final paging-smoke](../artifacts/native/2026-11-14T18-22-19.341Z/ui-parity/paging-smoke/result.json) | Passed the same short-message regression and actual delayed long-message reads. Stationary Item remains 88.75 px in all eight pending and eight post-hydration samples against an 88 px target. A different Item selected during the hold remains 46.75→46.75 px in all eight post-hydration samples; no return to the old reading point. |
| [18:23 adjacent chat-scroll](../artifacts/native/2026-11-14T18-23-14.962Z/ui-parity/chat-scroll/result.json) | Same binary passes stream/live following, 40 px near-end zone, reader-held settlement, Jump, continuation, confirmed Stop, draft/navigation and actual file effect. |

Both final scenarios use actual UI/Tauri/WebKit/engine/SQLite/provider adapter;
only the external Codex peer is scripted. The long message is sent through UI
and persisted normally. A fetch gate delays delivery of unmodified actual
`read_history_text` responses; it supplies no replacement data or domain events.
All mounted bodies hydrate before final samples. DOM viewport positioning is
automated real-app evidence, not physical wheel/trackpad acceptance.

Retained harness attempts: 18:15 mixed an additional wheel into the measurement
and is not a clean stationary-anchor comparison. The 18:19/18:21 gated variants
timed out because short messages were complete inline and made no text RPC;
the final separate long-message Session genuinely reaches the held body call.
These attempts remain in the manifest. Every native attempt verifies owned
provider/host cleanup and staging-root removal. Unrelated processes are untouched.

Desktop typecheck, focused ESLint/Prettier, changed-test syntax, docs and
whitespace checks pass. Native rebuilding compiles the assembled implementation.
No full/aggregate or live-provider acceptance is claimed; the two previously
recorded unchanged formatting issues outside this slice were not reformatted.

### Images, comparison and remaining scope

Comparable native viewport crops: [light](../artifacts/recovery/2026-11-14-a4-prepend-anchor/anchor-pair-light.png),
[dark](../artifacts/recovery/2026-11-14-a4-prepend-anchor/anchor-pair-dark.png).
Full final [ordinary light](../artifacts/native/2026-11-14T18-22-19.341Z/ui-parity/paging-smoke/anchor-after-light.png),
[delayed held dark](../artifacts/native/2026-11-14T18-22-19.341Z/ui-parity/paging-smoke/delayed-reader-held-dark-reduced.png)
and [hydrated moved dark](../artifacts/native/2026-11-14T18-22-19.341Z/ui-parity/paging-smoke/hydrated-reader-moved-dark-reduced.png)
remain with the run.

Independent /root/a3_visual_comparison opened baseline/corrected light/dark and
the final held/moved delayed/hydrated pairs. Message anatomy, rows, spacing,
composer and shell stay consistent; the corrected view retains Jump rather than
erroneously following the end. No introduced overlap/clipping was reported. The
long hydrated body is above these reading slices and is not visually assessed
by those captures. Exact offsets and delay/frame behavior come from runtime
assertions, not static images. Approved references are unchanged; provisional
PC-01/paging references and owner approval remain pending.

This closes the first ordinary-message prepend/hydration drift under the
selected conditions. Nested work expansion, eviction/resync, live-output overlap,
near-budget replacement, large history/diff revisions/read failures and full
PH1–PH9 remain A4. Physical input, motion timing, full visual/owner acceptance and
the legacy v8 native inspector work remain open. A5 disposition has not started;
the recovery still finishes A4 before worktree consolidation, then Stage B M1
features continue separately.

## A4 large messages and command output

2026-11-14, owner-assigned next A4 slice. Root owns completion, cache/consumer/
peer/tests and the sole native runner. /root/a4_output_copy owns only ToolDetailContent
and new pending output fixtures; reference/design delegates are read-only. No new
dependency, schema, production engine/adapter retention change or Git/worktree action.
Source remains dirty `codex/durable-history` at `0fca238`.
[Preserved source, checks and complete attempt manifest](../artifacts/recovery/2026-11-14-a4-large-content/final-source-and-checks.json).

### What changed and why

- Normal large messages already hydrate completely and retain Markdown/code
  semantics. The first representative run proves full user/reply/code clipboard
  and output text, then fails because command output has no Copy control.
  ToolDetailContent now reuses the quiet CopyButton for its full retained output,
  including any drop notice. Inner scrolling, command display and failure colors
  stay; right padding keeps text clear of the icon. Empty output has no control.
- The existing retained 8 MiB command output fails to open with the 16 MiB shared
  cache: raw ranges and a full materialized string exceed it together. Completed
  body ownership now transfers to the exact full string and redundant ranges
  retire. Descriptors/revision fences remain, late old ranges are fenced by
  lifetime, live bodies keep append ranges, and marking completion keeps a ready
  display without rereading. Message/output consumers supply authoritative Item
  completion metadata; no generated contract is changed.
- The budgets remain 16 MiB/1,000 entries, with 64 KiB text reads. This is retained
  encoded-content accounting, not a total/peak heap/RSS, parser or CPU claim.
  Completed construction uses temporary bounded input/string data; concurrent
  multi-body/frozen replacement near the limit remains a separate gate.
- The Codex adapter still retains the most recent 8 MiB and marks original bytes
  dropped. Full-copy evidence below means every retained byte plus that notice;
  it does not claim recovery of already dropped original output.
- [T3 loading research](reference/t3code-history-paging-findings.md#a4-loading-and-exact-copy-follow-up--2026-11-14)
  already existed. Read-only follow-up confirms the pinned reference deliberately
  clips command output and transforms some copied directive text, so neither is
  imported as Sphyrna's full/exact-copy acceptance. No new parser or service port.

### Observed checks

Final native desktop binary:
`84c16f589dafbbea3cb46a8c8fda8a6ce8bc35e326ed544fdaa809d91a6d9028`.
All final cases below use these product bytes. UI/Tauri/WebKit/engine/SQLite and
the adapter are real; only the external Codex peer is scripted. Files in the
disposable workspace supply known provider text; no UI store/invoke/domain event
is substituted. The clipboard is actual macOS pbpaste; prior plain text is
restored privately, not all pasteboard formats.

| Check | Result / evidence |
| --- | --- |
| `large-content` | [Final 18:53 run](../artifacts/native/2026-11-14T18-53-14.731Z/ui-parity/large-content/result.json) passes user 81,998 bytes, raw Markdown reply 106,279 bytes, code 106,089 bytes and output 1,065,012 bytes. Paragraph/code/output hashes cover every expected byte; head/middle/tail markers intersect the actual viewport. User/reply/code/output OS clipboard equals the complete expected source. GFM table/link/code, Unicode, output narrow start/end and reply/output copy after restart pass. |
| `large-output` | [18:46 run](../artifacts/native/2026-11-14T18-46-17.740Z/ui-parity/large-output/result.json) passes 8,388,649 displayed/copied bytes: retained 8 MiB plus the original-loss notice. Full DOM text and OS clipboard hashes match before and after Quit/restart; notice and tail are visibly reachable. |
| `paging-smoke` | [18:48 run](../artifacts/native/2026-11-14T18-48-47.746Z/ui-parity/paging-smoke/result.json) preserves the earlier ordinary/delayed anchor and reader-movement assertions plus older read, Jump, send, file effect and restart after the cache handoff. |
| `chat-scroll` | [18:50 run](../artifacts/native/2026-11-14T18-50-54.120Z/ui-parity/chat-scroll/result.json) preserves stream/follow/near-end, reader-held settlement, Jump, continuation, Stop/draft/navigation and file effect. |
| Source cache checks | 24 focused history-text-state/residency tests pass. The completed 8 MiB regression failed before the fix with the real cache-limit error, then passes inside the unchanged budget. Completion/replacement/release and existing live append/Unicode/late-read cases pass. Test doubles protect scheduling/accounting, not native acceptance. |
| `output-fixtures` | [18:52 run](../artifacts/native/2026-11-14T18-52-36.949Z/ui-parity/output-fixtures/result.json) captures pending Success/Failed/DropNotice states in light/dark. Fixture inspection is separate from real clipboard behavior. |

Retained failures: 18:40 reproduces the actual 8 MiB cache error; 18:41 reproduces
missing output Copy after other complete-text/clipboard checks pass. The first
18:38 test expectation omitted Markdown's inter-paragraph DOM newlines; the
corrected case compares every paragraph and separately exact raw clipboard.
18:47 passed content but its narrow picture showed another reading slice;
18:49 explicitly reaches the output tail, and 18:53 also shows the narrow Copy
at the start. 18:51 fixture capture timed out during navigation/settling; the
18:52 helper waits for the requested fixture's actual content before capture.
All attempts/results remain in the manifest; no failure is rewritten as a pass.

All native attempts verify owned host/provider and staging cleanup. Desktop
types/native build, focused ESLint/Prettier, changed-test syntax, Rust format,
docs and whitespace pass. The earlier unrelated format warnings remain unchanged;
no global/aggregate/live-provider or complete PH/M1 pass is claimed.

### Pictures, comparison and remaining work

Comparable retained-output [light](../artifacts/recovery/2026-11-14-a4-large-content/output-pair-light.png)
and [dark](../artifacts/recovery/2026-11-14-a4-large-content/output-pair-dark.png)
crops show the old failure and connected output/Copy. Full final
[narrow start](../artifacts/native/2026-11-14T18-53-14.731Z/ui-parity/large-content/large-output-narrow-start-dark-reduced.png),
[reply end](../artifacts/native/2026-11-14T18-53-14.731Z/ui-parity/large-content/large-reply-end-dark-reduced.png)
and all fixture images remain with the runs.

Independent /root/a3_visual_comparison opened actual before/final wide output,
large user/reply, retained-output and final narrow start/tail images in both
themes, plus all three pending fixtures. No introduced clipping/overlap/color/
spacing issue was reported. Copy stays clear of text, including narrow wrapping;
paragraphs, code, table and link anatomy remain readable. Fixture data/exit
metadata, focus rings and viewport cropping differ from native data. Static
images do not establish complete content, clipboard, timing or resource use.

The selected display/full-copy slice is verified. Pending fixture/owner approval,
physical-input/motion timing, arbitrary giant Markdown, multi-body near-budget
replacement/eviction, nested resync anchors, native text-read failure/retry, diff
revisions and full PH1–PH9/RSS/CPU remain open. No new visible chunk navigator,
copy size policy, file export or broad Markdown renderer is adopted. A4 still
precedes A5 worktree disposition; Stage B M1 features remain separate.

## A4 cold history read failure and Retry

2026-11-14, selected foundation slice. Root owns the assembled change and checks;
read-only failure-boundary tracing and independent design comparison are complete.
The real Tauri/WebKit/engine/SQLite/Codex-adapter path is used, with only the
external provider scripted. No live model or user store/workspace is involved.
[Source/attempt/check manifest](../artifacts/recovery/2026-11-14-a4-read-retry/final-source-and-checks.json).

### Cause and observed recovery

A real external SQLite `BEGIN EXCLUSIVE` on the disposable DELETE-journal store
makes reads exceed the existing 250 ms busy timeout. Previously every SQL failure
became `storageUnavailable`; the engine latched global failure, blocked Send and
could never recover through Retry. Typed body rejection also rendered as
`[object Object]`. The failed-before native case records both defects.

Only SQLite BUSY/LOCKED now returns generated `readUnavailable`, with a readable
local diagnostic. Other SQL errors and corrupt/mismatched data keep the existing
global failure policy. The ordinary-text consumer follows existing typed
`message` projection. No schema, journal mode, timeout, write policy, cache budget,
provider policy, fixture or composite layout changed.

The native test delays an actual cold request before forwarding it, acquires the
real lock, and then releases that request unchanged. It preserves the three
validated recent Turns while the first body's read fails; separately it withholds
an older-page read. Both scopes fail again on explicit Retry while locked, then
recover on Retry after rollback without restarting. There is one initial request
and two explicit retries per scope, with no automatic loop. New work completes
after recovery. The complete recovered 5,748-byte UTF-8 message renders and copies
to the real OS clipboard; prior plain text is restored privately.

### Checks and retained attempts

Product binary: `b12b3bd04fb963b3f6e4505e13cb01bcfc33dcc9ef88337dd5e9fe94f9fb0036`.
Source is the existing dirty recovery assembly plus the focused manifest, not a
new commit. Selected commands/results:

- `pnpm test:native --built --ui-parity --case history-read-retry`:
  [final 19:26:34 run](../artifacts/native/2026-11-14T19-26-34.393Z/ui-parity/history-read-retry/result.json)
  passes both actual lock failures, repeated Retry, complete recovery/Copy,
  subsequent Send and wide/narrow controls in both themes. Eight-frame Item
  offsets stay within 0.75 CSS px of the recorded positions; repeated/recovered
  body Retry stays at 40 px and page Retry at 88→88.75 px.
- `pnpm test:native --built --ui-parity --case paging-smoke`:
  [19:26:55 run](../artifacts/native/2026-11-14T19-26-55.767Z/ui-parity/paging-smoke/result.json)
  preserves the earlier prepend, actual delayed-body/changed-reader, follow-up
  and restart assertions on this same binary.
- `node scripts/rust-command.mjs test -p sphyrna-engine --lib history_paging_tests`:
  all 51 bounded-history/store tests pass, including the new genuine lock test
  and existing cold-corruption global refusal. The new test failed before the
  fix with `StorageUnavailable` instead of `ReadUnavailable`.
- 39 focused existing page/text/residency checks pass. Contracts generation/check,
  desktop types/build, focused ESLint/Prettier, native-test syntax, Rust format,
  documentation and whitespace checks pass. No aggregate/global/live pass claimed.

Retained failures: [19:21 baseline](../artifacts/native/2026-11-14T19-21-43.735Z/ui-parity/history-read-retry/result.json)
reproduces the actual permanent latch and unreadable body error on binary
`84c16f58`. The earlier 19:20 attempt used an invalid compound WebDriver selector;
19:24 reached the corrected local error but its assertion expected `undefined`
where WebDriver serialized absence as `null`. These harness defects are corrected
without weakening the real-store expectations. 19:25 passes before adding the
final narrow input. The manifest retains all attempts; owned processes/staging
are cleaned, with unrelated processes left alone.

### Pictures and remaining boundary

Comparable retry-row crops: [light](../artifacts/recovery/2026-11-14-a4-read-retry/retry-pair-light.png)
and [dark](../artifacts/recovery/2026-11-14-a4-read-retry/retry-pair-dark.png).
They pair the unchanged pending generic-error fixture with the real specific
busy diagnostic. Independent `/root/a3_visual_comparison` opened the actual
fixture and native wide/narrow/recovered images in both themes. No introduced
clipping, overlap, spacing, type or control-visibility defect was reported.
The baseline's blocked composer is visible; its local error is outside that
preserved reading slice and cannot be visually compared there.

These are static appearance and selected cold-read results. Pending-reference/
owner acceptance, physical wheel/trackpad, motion timing, live append/resync
read-failure races, eviction/nested anchors, near-budget multi-body replacement,
diff revisions and full PH/RSS/CPU evidence remain open. Viewport positioning
uses actual DOM scroll and normal app handlers, not a physical-wheel acceptance
claim. A5 remains unstarted; no commit, push, PR or worktree removal.

## A4 foundation completion

2026-11-15. **Technical completion verified; owner/design acceptance pending.**
Root owns the assembled completion and serial native runs. Bounded text/page,
inspector and measurement workers released their paths. Only the external Codex
provider is scripted; Tauri, WebKit, generated contracts, adapter, engine,
SQLite, OS clipboard and current controls are real. Disposable stores/workspaces
and owned-process cleanup preserve the user's data and unrelated processes.

### Result and source identity

The [15-case assembled run](../artifacts/native/2026-11-14T22-31-45.745Z/paged-history/results.json)
passes PH1–PH9's native portions on product binary
`4e6fa20bd405b8132c9529901551c0ebb8d97750716a85652d8ac4e93c59362b`.
The [manifest](../artifacts/recovery/2026-11-14-a4-completion/final-source-and-checks.json)
pins the dirty assembled source, build/peer identities, checks, failed attempts,
read measurements, resource summaries and comparison. This is not a commit.
Ignored evidence needs transfer or rerun in another checkout.

The failures shared one boundary: view retirement, page residency and scroll
restoration could observe different intermediate states. The fix keeps one
scroll owner and one charged body owner. Frozen resync waits for the bounded
anchor window, transfers matching ready bodies and does not publish an empty
collection while retiring it. The actual nested element bounds replace WebKit's
incorrect display:contents Range geometry. Pending reader movement, loading-row
removal and automatic scroll clamping settle before children measure residency.

Live appends retire redundant chunks and carry no fragment backlog. A failed
replacement keeps the validated old body and its matching loss notice, disables
Copy and offers local Retry. One globally shared, cancellable construction slot
builds at most 16 MiB through pooled 64 KiB reads; final admission atomically
replaces the old charge. File refresh retains the open accepted card while
reading around the visible file and fences superseded revisions. No retained
budget, schema, adapter output cap or general Markdown renderer is expanded.

### PH evidence

| Requirement | Observed assembled behavior and complementary checks |
| --- | --- |
| PH1 | 41 saved Sessions open passively; a long Session reads bounded recent windows. Selecting/traversing history causes no extra provider traffic. Engine startup leaves completed detail collections cold. |
| PH2 | Two complete forward/back traversals reach all 2,122 exact Item IDs in order without duplicate identities. Prepend, delayed hydration and real nested resync preserve the reader; eight-frame anchor assertions use a 2 CSS px tolerance. |
| PH3 | Ordinary large user/reply Markdown, code, command output and exact whole retained clipboard content pass, including restart and the unchanged 8 MiB retained-tail/loss-notice policy. The 17.5 MB engine body is read internally without claiming a giant native Markdown renderer. |
| PH4 | Actual delayed page/body/diff responses cannot replace newer revisions. Live append/UTF-8 trim, stale completion, same-mounted-card revisions, file 180 beyond the first descriptor page, genuine cache pressure and explicit Retry are covered. Headless tests force exact scheduling/cancellation races. |
| PH5 | An acceptance-only receiver pause creates real Tokio broadcast lag and normal resyncRequired. Open nested output keeps its DOM node, inner position, outer anchor and unchanged ready body without rereads. Session selection, draft and deletion reject late responses without resurrection. |
| PH6 | While reading old history, full current approval subjects remain answerable once, follow-up resumes the original provider conversation once, Stop targets current work and historical receipts remain read-only. |
| PH7 | Several actual active Sessions plus cold history survive forced host termination and idempotent second restart. Owned-runtime cleanup, recovery/uncertainty and unsaved-body policy remain intact. The existing real-process suites supply duplicate/queue/control coverage. |
| PH8 | A genuine legacy-v6 store migrates to canonical v8 through native startup. Engine checks cover exact migration, forced rollback and newer-schema refusal. Corrupt cold content is untouched at startup; first access reports global storage failure and blocks new work. |
| PH9 | Real SQLite counters show bounded decoded rows/bytes, indexed reads and zero SQL writes. Native samples record cache, entries, DOM nodes, exact host/WebContent RSS and sampled CPU; selecting a draft releases history charges to zero. Limits below remain explicit. |

Commands: `node scripts/native-acceptance.mjs --built --paged-history` passes all
15 cases. `--case PH1` through `PH9` select their native subsets; `--case` also
accepts the registered individual names. A separate
[file-page recapture](../artifacts/native/2026-11-14T22-40-55.737Z/paged-history/history-file-pages/history-file-pages/result.json)
passes unchanged product assertions with the reading-state capture before Copy.
It corrects only the harness camera/target acquisition, not product behavior.

84 focused page/text/control/controller tests, 51 history/store tests and 47
real-process runtime tests pass. The latter use their required diagnostics feature;
the isolated PH9 read measurements do not. The recorded native H1–H5 pass uses
the delivered v8 inspector on an earlier A4 binary; it is complementary evidence,
not a fresh whole-suite claim for this final binary. Desktop types/build, ordinary
host compilation, contracts, selected lint/format, native-test syntax, docs and
whitespace checks pass. No global aggregate or live-provider pass is claimed.

### Resource measurements and limits

The [isolated real-store measurements](../artifacts/recovery/2026-11-14-a4-completion/engine-measurements.json)
record 100 decoded headers against 1.27/13.74 MB stores, 81.4/81.7 KB decoded
header bytes and 9.41/9.18 ms reopened-connection reads. Engine-only startup is
2.48 ms; its cold/warm page reads are 7.04/6.79 ms. A 17,500,000-byte UTF-8 body
uses 268 reads with at most two chunk rows/131,068 decoded bytes per read. Read
SQL writes are zero. Sampled concurrent lock wait/ingest maxima are 6.74/0.034 ms.
These are single local samples, not percentiles, OS-cache-cold tests, native
window startup or a live provider latency claim.

Repeated native traversal peaks at 452,563 retained bytes/223 entries and 923
timeline DOM nodes, with no second-pass accumulation; selecting a draft releases
bytes/entries/nodes to zero. The pressure run stays below the retained
16 MiB/1,000-entry limits and permits only one construction slot. It nevertheless
peaks at **1,429,929,984 bytes WebContent RSS and 571,523,072 bytes host RSS**.
The sampler attributes the exact acceptance WebKit PID and host every 500 ms;
Networking/GPU/provider-peer processes are excluded. Sampled process CPU and
cumulative CPU deltas remain in the manifest. RSS is not heap/physical footprint,
and cache release need not immediately return allocator pages to the OS.
U-27 retains this large-output rendering cost; no low-memory claim follows.

Provider-owned unsaved detail is a separate limit: the existing measured eight
failed partials retain 262,144 bytes across a following Turn and zero after
restart, with RSS unmeasured. This package does not promise bounded arbitrary
unfinished provider output. The adapter's existing output cap is unchanged.

### Pictures, comparison and remaining acceptance

Unscaled screenshot crops show [previous body → recovered Copy, light](../artifacts/recovery/2026-11-14-a4-completion/output-retry-to-ready-light.png)
and [dark](../artifacts/recovery/2026-11-14-a4-completion/output-retry-to-ready-dark.png),
plus [pending fixture/app light](../artifacts/recovery/2026-11-14-a4-completion/output-fixture-native-light.png)
and [dark](../artifacts/recovery/2026-11-14-a4-completion/output-fixture-native-dark.png).
The command row is 688 CSS px in both fixture and native matched captures;
wide/narrow, light/dark and full/reduced appearance captures are retained.

Independent `/root/a4_final_design` opened actual images, including the same
open nested call before/after resync, same-card diff revisions and output
Loading/Retry/Ready. No unlisted product anatomy, spacing, type, color, overlap
or actionable clipping difference was found in comparable states. Fixed fixture
text/2048-byte marker differs from the old intact native body and recovered
524288-byte marker; Ready's focused copied-check differs from idle fixture Copy.
These are listed data/interaction differences, not exact pixel parity.

Retained failed attempts distinguish product defects from harness setup:
the real 8 MiB replacement admission failure, empty resync retirement, stale loss
notice, nested Range anchor, loading-row drift and automatic-clamp eviction have
red/green evidence. Earlier native captures taken after Copy changed the camera;
the final nested and file captures precede Copy. The 22:37 file recapture passed
the target during end-following then waited only forward; 22:39's new navigator
incorrectly parsed the extra non-numbered paging.txt card. Both setup errors are
recorded; 22:40 navigates actual resident ranges in either direction and passes
the original same-node/revision/anchor/current-Copy assertions unchanged.

The three new retained-output fixtures are provisional and need owner approval;
approved historical fixtures are preserved. Static full/reduced images do not
prove timing, physical wheel/trackpad/hover/keyboard paths, every intermediate
frame or screen-reader announcements. Existing physical-input obligations stay
open. Technical completion, independent appearance comparison and owner acceptance
remain distinct. A5 is unstarted; Stage B/M1 and combined implementation review
are separate. No worktree removal, commit, push, PR or live model call occurred.

## GEN-21 question card Enter on a focused option

2026-11-15, [GEN-21](https://linear.app/gencberke/issue/GEN-21). Claude Opus 5.5,
Claude Code session `a5ea41c7-c133-45f9-8722-6d3dcb04a2c6`. Uncommitted working
tree on `main` at `4fe7cd5`; no live model, user store or workspace involved.

### Cause and change

The card-level key handler in `question-card.tsx` treated Enter anywhere in the
card as "move on": it cancelled the key and submitted or advanced with the stored
answer. On a focused option that cancelled the button's own Enter activation, so
the option was never chosen and the earlier choice was sent instead. Space
activates a button on key release and was not cancelled, which is why it worked.
The same interception also turned Enter on a step tab into "move on".

Enter on any button inside the card now reaches that button; Enter on the card
itself still moves on, digits and Esc are unchanged. The options sit in a
`radiogroup` (a `group` of checkboxes for multiple choice) named by the question.
The list/row markup changed from `ul`/`li` to `div` so the group does not contain
the free-text row; classes and tokens are unchanged.

### Observed checks

- `pnpm --dir apps/desktop exec tsx --tsconfig tsconfig.app.json --test tests/question-card-keyboard.test.tsx`:
  the new simulated-DOM regression (Blue chosen, Enter on Red, Space on Green,
  Enter on Submit) failed before the fix with `[['blue']]` submitted and passes
  after. jsdom has no keyboard activation, so the test adds the browser default
  (click when the key event is not cancelled); it is not native proof.
- Native, physical-key check: acceptance build `7c846b27…a91a` against the
  scripted Codex peer (`question-number`). A local probe prepared Blue with a
  click, then OS-level key events posted to the app process moved focus with Tab
  and pressed keys. Enter on Amber chose Amber (not Blue) and advanced without a
  reply; on Shape, Enter on Circle and Space on Square each chose the focused
  option with no reply; Enter on Submit sent exactly one native reply
  `{color: Amber, shape: Circle}`. The probe only read DOM state and the peer
  trace; it injected no focus or DOM events.
- `node scripts/native-acceptance.mjs --built --ui-parity --case questions`
  passes on the same binary (existing click-driven question flow).
- The card region of the native `question-required` captures (light, dark,
  reduced motion) is pixel-identical to the 2026-11-14 10:02 run on the previous
  card source. Focused ESLint/Prettier, desktop typecheck and the existing
  `test:ui-patterns` pass.

Evidence (local, ignored): `artifacts/gen-21/` holds the red/green test output,
the probe script, its per-key `native/state.jsonl` and screenshots, and
`artifacts/native/2026-11-15T13-45-17.298Z/` holds the `questions` run.

### Limits

The physical-key check is a scripted local probe, not a repeatable acceptance
case; the native WebDriver driver still cannot exercise button keyboard
activation. Screen-reader announcement of the group was not inspected. The radio
group keeps one Tab stop per option and has no arrow-key movement; arrow keys that
choose an option would trigger the single-choice auto-advance, so that convention
is left for an owner decision. No approved design baseline exists yet
([GEN-30](https://linear.app/gencberke/issue/GEN-30)); the unchanged pixels show no
visual change, not design parity. No independent design review was run. The
shared checkout also held other sessions' uncommitted work; the bundle was built
at 16:40:29 local time, before the GEN-52 source edits timestamped 16:42 or later,
but earlier intermediate edits by them cannot be excluded from that build.

## GEN-21 and GEN-52 follow-up review and acceptance

2026-11-15, GPT-6.1 Sol, Codex thread
`01a1e052-5531-7791-8a27-2aca83dab67c`. The owner authorized closure after
review and integration into the main source. Both corrections are present in
the uncommitted `main` checkout at `4fe7cd5`; no commit was requested or made.

Source inspection of the Enter handler, question-draft ownership, silent control
adoption and teardown publication found no blocking issue in these fixes.
`pnpm test:app` passes **282/282** on the combined current tree, including the
later history corrections; the focused `question-card-keyboard.test.tsx` command
above passes **1/1**. The reviewed source/test manifest has SHA-256
`9fffdd7a0d7f4f5a58ee7a392952460339f791935e074bdf80bd2878e711168b`;
[the manifest](../artifacts/reviews/2026-11-15-gen-21-gen-52/source.sha256) and
[app-test log](../artifacts/reviews/2026-11-15-gen-21-gen-52/app-tests.log) are local
ignored evidence. Product source was not changed during this review.

The earlier physical-key probe and combined native question cases remain the
native evidence; this follow-up did not repeat native runs, build, lint or
screen-reader checks. This is a bounded review of the two corrections, not
GEN-13's whole history/Changes review. Owner acceptance covers the bug fixes and
GEN-21's unchanged appearance; it does not approve a shared fixture baseline.
That baseline and the question card's arrow-key convention remain in the joint
[GEN-63](https://linear.app/gencberke/issue/GEN-63) /
[GEN-30](https://linear.app/gencberke/issue/GEN-30) delivery. The unrelated full
native failure stays on [GEN-65](https://linear.app/gencberke/issue/GEN-65).

## GEN-11 and GEN-12 review corrections

2026-11-15. Owner requested four technical fixes after the read-only review.
Codex root is completion owner (thread
`01a1df69-e34b-7080-8476-af25edb52a14`); existing GEN-52/controller and
GEN-21/question changes in the shared `main` checkout are preserved. No commit,
Git publication or live model call is included.

### What changed

- A failed initial history window now offers the existing local Retry above the
  composer; current controls still load independently. Retry stays in the same
  Session and clears its read state on success or navigation.
- A replacement history view is published only after its Turn and nested anchor
  reads succeed. A failed nested read retains the validated display, expanded
  output node, inner position and outer reading anchor until explicit Retry.
- Untracked patches include Git file-mode headers from the pinned no-follow
  file read. Copied executable files keep their execute permission and symlinks
  remain links when applied; target file contents are never followed.
- Unavailable file counts no longer contribute a false zero to the disclosure's
  accessible text. Known counts and the visible panel layout stay intact.

### Verification

All four regression checks failed before their fixes. The history/controller
checks reproduced the initial read failure and failed automatic nested resync;
the real-Git check applied the actual patches and caught lost execute permission;
the rendered disclosure check caught the binary file's false zero announcement.
The assembled native runs use binary
`a7a5aa217e4fbe7e1cfe744ae976cfa87ff10fe8488f88191fe696e8b4979a57`:

| Check | Observed result |
| --- | --- |
| Focused controller/control/question/history files | 35 tests pass, including both new history regressions and preserved current-question projection. |
| `sphyrna-checkpoint --test working_changes` | Seven real-Git tests pass, including copied executable/symlink patch application. |
| Rendered unavailable-count disclosure | Passes known counts and binary/large/conflict/unsupported/loading/metadata states. |
| `--built --ui-parity --case history-read-retry` | [Passed](../artifacts/native/2026-11-15T13-59-35.241Z/ui-parity/history-read-retry/result.json): real SQLite initial read failure, visible Retry, same-Session recovery; existing cold body/page retry and exact clipboard. |
| `--built --ui-parity --case history-nested-resync` | [Passed](../artifacts/native/2026-11-15T14-01-21.483Z/ui-parity/history-nested-resync/result.json): actual receiver lag and nested read lock; same output node, inner scroll and eight-frame outer anchor through failure and Retry. |
| `--built --ui-parity --case workspace-changes` | [Passed](../artifacts/native/2026-11-15T14-00-34.425Z/ui-parity/workspace-changes/result.json): actual OS clipboard patches apply with correct bytes, execute permission and link type; unavailable counts omit the false zero; adjacent refresh/switch/restart/failure checks. |

The first nested native attempt reached the failure but stopped at an invalid
WebDriver parent-element lookup; the selector was corrected and the original
behavior assertions passed on the unchanged product binary. The failed attempt
remains under `artifacts/native/2026-11-15T13-59-59.274Z/`. All runs retain
owned-process cleanup and restore prior clipboard plain text. Build/typecheck,
selected format, Rust format and ESLint pass. Focused Rust Clippy is blocked
by the pre-existing `collapsible_if` at `crates/sphyrna-checkpoint/src/git_read.rs:166`;
that file is byte-identical to HEAD and was not changed here. No full aggregate or live-provider
pass is claimed. Source hashes, exact checks and fixture comparison are retained
under `artifacts/review/2026-11-15-gen-11-12/fixes/`.

The owner's provisional visual feedback applies only to the previously shown
GEN-12 set ([decision](decisions.md#gen-11-and-gen-12-visual-feedback--2026-11-15)).
Corrected native behavior and the new dock placement have not received final
owner acceptance. Physical input, actual screen-reader speech and motion timing
remain unverified; appearance captures and DOM accessibility text are separate
from those observations.

The independent `corrections_visual_comparison` inspected fourteen actual
light/dark images and found no introduced clipping, overlap or component-style
discrepancy. The existing HistoryContent retry samples were captured on the same
binary in [fresh fixtures](../artifacts/native/2026-11-15T14-02-53.693Z/ui-parity/history-fixtures/result.json).
This is appearance consistency against provisional fixtures, not baseline approval.
New initial/resync narrow and focus/hover captures remain unverified; the
existing body/page Retry native checks retain their own narrow-width evidence.
The implementation review remains required for the combined cutover
([brief](archive/paged-history-brief.md#recovery-input-and-implementation-review)).


### Owner acceptance — 2026-11-15

After the four corrections and the reported checks, the owner explicitly
accepted GEN-11 and GEN-12 and requested both be marked Done. The delivered
behavior and scoped appearance, including Retry above the composer, are
accepted with the listed verification limits. This supersedes the pending-owner
wording in this dated delivery record. It does not claim additional physical
input, screen-reader or motion evidence, approve unrelated GEN-30 designs, or
close GEN-13's combined implementation review.


## GEN-60 queue decision boundary

2026-11-16, GPT-6 in Codex, thread
`01a1e154-0f86-7801-b27b-21e58963c747`. Structural pilot in the separate
`../sphyrna-v2-gen-60-queue` worktree, branch `codex/gen-60-queue-decisions`,
base `a4c9c43bff0a7427f33d50c0316bb78f67c97cda` plus uncommitted GEN-60
changes. This is worktree evidence, not acceptance of a later main build.
No schema, wire or presentation change and no live-model calls.

The [architecture boundary](architecture.md#queue-decision-boundary) owns the
resulting structure. The [J04 comparison](reference/journey-j04-work-control-findings.md#gen-60-queue-decision-comparison)
records pinned T3 source reads separately from these executed checks.

**Source identity and reproducibility:**
`artifacts/gen60/engine/source.json` records SHA-256 hashes for Cargo metadata,
the new crate, engine call sites and queue tests. The engine checker script,
selected Cargo commands, binary hashes, outputs and stage cleanup are retained
in `artifacts/gen60/engine-checks.mjs` and `artifacts/gen60/engine/`.
It uses the ordinary process staging/fixture preservation code, selects the
five affected engine integration targets and queue shutdown unit test, and
runs them serially while Claude acceptance proceeds independently.

**Observed engine checks:** 40 pass: queue/questions (16), follow-up admission
(5), provider registry (7), process lifecycle (7), runtime shutdown (4), and the
queue-kick shutdown boundary (1). The added real-SQLite acceptance check aborts
an enqueue receipt insert, observes no saved or published queue success, then
restarts and retries the same command once; another restart replays its saved
receipt without another provider start. This is behavior-preservation coverage,
not a claim that the original implementation had that bug.

**Observed compiler boundary:** `python3 artifacts/gen60/boundary-checks.py`
attempted direct rusqlite, provider, engine and std-I/O imports in the decision
crate. All four were rejected, all probes were removed and the normal crate
check passed. Logs/results are under `artifacts/gen60/boundary-*`.
The crate's own code uses `no_std` + `alloc`; contracts still use std.

**Observed quality:** affected strict Clippy (`cargo clippy -p sphyrna-queue
-p sphyrna-engine --all-targets --features diagnostics --no-deps -- -D warnings`),
engine compile, workspace Rust format and generated-contract freshness pass.
These are focused checks, not a workspace Clippy or aggregate/native-suite pass.

**Native queue:** `NODE_OPTIONS=--import=$PWD/artifacts/gen60/native-port.mjs
pnpm test:native --ui-parity --case queue` passed, with real UI/IPC/engine/store
and the external scripted Codex peer. Evidence:
`artifacts/native/2026-11-15T22-43-20.916Z/`. Binary SHA-256:
`937af86370cd34548a13a2f235a6c73b06907262a4bdc52a5de642866244a4cd`.
The preload only selects embedded WebDriver port 4459; it changes no domain data.
The flow covers enqueue, middle deletion, captured settings, navigation/drafts,
and FIFO completion while Settings is open.

**Retained recovery failures and corrections:**

- `artifacts/native/2026-11-15T22-44-59.953Z/`: the diagnostic SQLite reader
  failed with `database is locked` immediately after enqueueing during active
  work. A separate real-DB lock probe reproduced the failure in 0.6 ms; adding
  a bounded 5-second SQLite busy timeout to the read-only test inspector let
  the same probe read after the 150-ms writer released its lock. Red/green
  results and the probe are under `artifacts/gen60/inspector-*`. No engine
  concurrency or assertions were changed. Inspector syntax, lint and format pass.
- `artifacts/native/2026-11-15T22-46-35.893Z/`: the two-frame WebDriver async
  wait in history hydration timed out after restart. The same wait also failed
  with unmodified engine code at `a4c9c43`, with its restarted document hidden:
  `artifacts/native/2026-11-15T22-52-31.071Z/`. Baseline engine hashes and binary
  identity are in `artifacts/gen60/baseline-source.json`; the original GEN-60
  source and binary were restored afterward. Shared runner visibility setup is
  separate open work, [GEN-89](https://linear.app/gencberke/issue/GEN-89).
- `artifacts/native/2026-11-15T22-48-59.945Z/`: the final Turn completed in the
  store, but the restored reading window retained two older Turns and offered
  Jump to latest. The test's mounted-Turn count assumed the reader had already
  returned to latest. The corrected recovery case waits for completion, uses
  the real Jump to latest control when offered, and keeps its visible three-Turn,
  exact-start-count, queue-empty and original-conversation assertions.
- `artifacts/native/2026-11-15T22-54-53.592Z/`: fixture-only preparation failed
  before domain assertions because the JXA zero-argument unhide selector was
  called as a function; the preload was corrected. This is neither a product
  failure nor acceptance evidence.

**Native recovery passed:**
`NODE_OPTIONS=--import=$PWD/artifacts/gen60/native-port-focused.mjs pnpm
test:native --built --ui-parity --case queue-recovery`, evidence
`artifacts/native/2026-11-15T22-55-51.465Z/`, using the same product binary SHA
as the queue pass above. The fixture-only preload selects port 4459, unhides/
activates only the recorded owned fixture-host PID, verifies visible state, and
records before/after visibility and focus. No domain state/events are injected.
Stop, forbidden Resume during Stopping, paused persistence, passive restart,
explicit Resume/failure/second Resume, original conversation identity and exact
provider-start counts all pass. Owned-process cleanup is verified.

Completion-owner self-check covers proposal scope, catalog applicability,
hydration and revalidation, writer/receipt/publication order, position-limit
refusal and cleanup/Stop/answer fences. `artifacts/gen60/final-source.json`
records the final source hashes and native binary; checked engine inputs match
those of the 40-check run. Docs and whitespace checks pass. No independent
implementation/design review, physical-input acceptance or installed-provider
queue fidelity is claimed. Main integration/commit is not part of this worktree
evidence; the current handoff lives in
[GEN-60](https://linear.app/gencberke/issue/GEN-60).


### Independent strict review — 2026-11-16

GPT-6.1 Sol, Codex strict-reviewer subagent `/root/gen60_strict_review`, parent
thread `01a1e154-0f86-7801-b27b-21e58963c747`, reviewed the unchanged 16-file
GEN-60 handoff at base `a4c9c43`, dirty patch SHA-256
`57edf2212eb31aaac331c6900190f97e02cb60ce0b6fa3fa4b90ec20c90b53b2`.
Its verdict is **no blocking findings; accept this snapshot**, with no open
finding IDs. All four issue acceptance items are supported. This supplements
this entry's earlier no-independent-review statement; it establishes no design
review, owner acceptance or later-main acceptance.

The reviewer verified all source and native binary hashes, traced decision and
coordinator boundaries, and inspected the 40-check logs, four compiler probes,
native traces/stores and retained failures/baseline attempts. Hash comparisons
and whitespace checks were executed; suites were not rerun. Native helper
changes preserve the visible assertions. Report:
[GEN-60 strict review](../artifacts/gen60-review/strict-review.md). The
[archived review record](archive/queue-decisions-2026-11-16.md#independent-strict-review--2026-11-16)
names the exact reviewer and scope. Only review metadata follows the inspected
snapshot. Main integration and GEN-89 retain the limits recorded above.


### Committed-main reconciliation and acceptance limit — 2026-11-16

The owner authorized local checkpoint/main integration. `4e7a903` records the
original delivery; integration revision `637e833` merges committed main
`3cbb8db` in the isolated worktree. It preserves provider-generation/setup
checks and applies the model catalog only to the selected Session provider
instance. A real-store assertion rejects an unsupported model on a non-primary
provider; reverting the catalog guard makes that assertion fail.

On this revision, 42 focused engine checks pass (selected suites run serially),
as do affected strict Clippy, Rust formatting, contracts freshness, docs and
whitespace. Native queue and queue recovery pass on one binary, SHA-256
`c3cd637f31376067bf0d057a60e5f7f5f63ec18565e0ea5fa76c8d5cff94b418`.
Evidence: `artifacts/gen60-integration/engine/`, `catalog-red.log`,
`catalog-green.log`, and native runs `2026-11-15T23-19-30.040Z` and
`2026-11-15T23-22-31.431Z`. The isolated port is 4459; a preload supplies
`SPHYRNA_ACCEPTANCE_BACKGROUND=1` to the host, so these runs keep windows hidden.
The outer build metadata's `backgroundWindow:false` describes the outer
environment, not the host override; raw metadata is preserved.

A later unselected GEN-61 runner check on the same engine source fails the
immediate store-reopen assertion in
`blocked_queue_preflight_does_not_retain_store_after_shutdown`: queue suite
15/16, ownership lock `EWOULDBLOCK`, not SQLite busy timeout. The exact test
passes alone. Three controlled queue-suite runs using `3cbb8db` engine sources
pass; these observations establish neither baseline reproduction nor cause.
See [GEN-90](https://linear.app/gencberke/issue/GEN-90) and
`artifacts/gen61/default-engine-rebuilt.log` in the tooling worktree.

GPT-6.1 Sol, the same strict-reviewer subagent, inspected this new evidence and
found no confirmed introduced regression: admission/lifetime/shutdown/store
ownership code and the failing test are unchanged from both earlier bases.
The owner retaining the lock is unknown. Its previous unconditional acceptance
recommendation is therefore limited by this open shutdown/reopen risk; selected
and native passes retain their stated scope. The completion owner's follow-up
record is `artifacts/gen60-review/integration-followup.md`. No latest-main
acceptance, concurrency fix or installed-provider run is claimed here.

### Assembled mode integration — 2026-11-16

Main was fast-forwarded to `1057c7b` after GEN-19 released file ownership. Its
57-file uncommitted mode snapshot was preserved and merged in the isolated
GEN-60 worktree first. The bridge copies borrowed structured WorkModes into the
queue proposal; the engine still selects labels/defaults, checks provider support
and starts the captured mode. GEN-19 modes, bridge adaptation and GEN-64/61
tooling remain uncommitted on main. The guarded integration record verifies 82
assembled files and an unstaged index; no reset, stash, switch or push was used.

Fresh unique `artifacts/gen60-main/engine-confirmed/` evidence records 42/42
focused checks; `modes/` records 12/12 continuation cases. Omitting queue mode
capture makes the existing restart test fail (safe/default instead of full/Plan);
restoring capture passes. App tests pass 289/289, tooling 6/6, canonical wire 3/3.
Boundary check, affected strict Clippy with diagnostics, Rust format, contracts,
scoped JS lint/format, docs and whitespace pass. Wire fixture changes only align
expected existing provider metadata and GEN-19 mode/plan fields.

Hidden native queue `2026-11-16T00-08-20.048Z` and recovery
`2026-11-16T00-09-13.873Z` pass on the same assembled binary:
`1df3765c135f7638e70748267d59ceaa08109c766d2348be83c166c1e2d684b3`.
After accepting queue entries, selecting Read only changes the next mode while
all three completed Turns and provider starts retain workspace-write/default.
FIFO/delete/background/drafts and Stop/restart/failure/explicit Resume remain
verified, with owned-process cleanup. Port 4459 and background-window mode keep
the runs unobtrusive. No live-model call was made.

GEN-19's intentional mode controls invalidated two old absence assertions. The
queue test now asserts enabled controls and captured-mode retention. Its store
inspector now exposes persisted Turn workModes. Intermediate diagnostic/label
failures remain in the native run directories. An engine-check output path was
also accidentally reused: some older detailed integration logs were overwritten;
the original summary/results and the fresh unique rerun are retained. The exact
extent is recorded in `artifacts/gen60-main/evidence-note.txt`.

GPT-6.1 Sol, the same strict-reviewer, verified the combined bridge identities,
GEN-19 preservation, fresh 42 results, native FIFO trace and final test changes:
no new concrete blocker. It did not run suites or verify the later recovery run.
GEN-90 remains open; these passes do not clear the observed default-run ownership
failure or establish blanket native, physical-focus or installed-provider
acceptance. Final source/build identities and reviewer records are under
`artifacts/gen60-main/`.

## GEN-15 installed Claude and provider selection

Observed on 2026-11-16, assembled main through `ffc4ea5`, preserving GEN-47
Appearance. Package boundary `2499ff7` and lifecycle `e20c26e` are separate commits,
merged by `a4c9c43`. Provider selection is `fbdd2fd`; review corrections are
`3568552` and `9c96a35`. The owner explicitly authorized these commits, main
integration and unlimited installed Haiku 5.5 / medium acceptance; no push.

The ordinary picker selects immutable `default` Codex or `claude` Claude. Checks,
model/effort, acknowledgements and first-Session identity follow that selection.
Saved Sessions and queued continuation retain their original instance. Claude
uses Manual mode; the agreed Accept edits/Plan UI connection remains required
GEN-15 work. Dynamic accounts, attachments, steering, fork and rollback are not
claimed by this delivery.

| Evidence | Observed result |
| --- | --- |
| `artifacts/native/2026-11-15T22-52-59.261Z` | CL1–CL6 pass in real Tauri/WebKit/IPC/engine/SQLite with installed Claude Code `2.1.311 (Claude Code)`, alias `haiku`, verified `claude-haiku-5-5`, effort `medium`. |
| CL1 | Exact file writes, real Changes panel, Quit/relaunch, history read without a new model message, follow-up on the same native conversation. |
| CL2 / CL6 | Genuine native Write permission: denial leaves no file; Allow once is correlated by request id and creates exact bytes. |
| CL3 | Genuine AskUserQuestion renders and returns the exact selected answer to its native request. |
| CL4 / CL5 | Stop during actual shell/sleep work and while approval is pending. Matching interrupt success receipt and native result observed; known CLI/proxy/command descendants are gone. Pending effect remains absent. |
| `artifacts/native/2026-11-15T22-58-31.394Z` | Existing Codex C2-command approval flow passes on the same assembled binary in hidden mode. |
| `artifacts/gen-15/` | 26 adapter process tests, 3 engine/SQLite tests, 18 provider registry/check tests, 6 focused app/proxy tests pass; normal host check, native build, contracts, typecheck, scoped lint, UI rules and new-boundary strict clippy pass. |

Installed acceptance binary SHA-256:
`2f17739030b19251cb8c648d978ad1166287944bb98d5241554d74a321ef19b0`.
The final suite uses seven model messages; the development ledger
`artifacts/gen-15/live-ledger.json` records sixteen, including retries. All use
the authorized model/effort. Account fields are redacted in retained wire copies;
forwarded protocol bytes are unchanged. The acceptance proxy's EOF forwarding
and redaction have a focused process regression test.

Failed attempts remain recorded. Initial native selection exposed the adapter/UI
name mismatch; another setup attempt clicked a disabled check before readiness.
A Stop run received its native result and cleaned up but its screenshot helper
waited on an animation frame in an occluded window. These were corrected and the
final suite rerun. Earlier engine-only evidence remains in the preceding record;
its tests do not substitute for this installed run. Workspace-wide lint remains
GEN-88; full native, full workspace and full M1 acceptance were not rerun.

Independent strict review found stream/snapshot identity, mixed answers, provider
naming and recorder/evidence issues; all were corrected, with no confirmed finding
remaining at `ffc4ea5`. The reviewer did not run models. Settled fixture/native
captures and independent design review are recorded in the
[UI checkpoint](archive/ui-implementation-checkpoint-before-gen-130.md#gen-15-provider-selection).
Hidden-window evidence does not verify physical focus, native material or motion
timing. Shared baseline and owner visual acceptance remain pending.


## GEN-15 and GEN-19 provider work modes

2026-11-16, assembled dirty main at `3cbb8db`. The owner authorized all M1 work
modes including Full access, hidden native tests and installed gpt-6-luna /
medium and Claude Haiku 5.5 / medium. Native controls now configure the next
accepted message; active Turns and queue entries retain captured modes. Plans
remain visible when completed work folds, persist across restart and can be
implemented by an explicit later message on the same provider conversation.
Codex Plan keeps its selected sandbox; Claude Plan overrides its effective
permission and retains the execution choice. The open Claude menu explains that
distinction. No steering, queue editing or in-Session model switching was added.

| Observed check | Result and local evidence |
| --- | --- |
| Installed Codex 0.167.0, gpt-6-luna / medium | `WML-Codex` passed in `artifacts/native/2026-11-15T23-47-06.713Z`: genuine question/Amber answer, durable native Plan, folded history/restart, exact Accept edits file and protected `.codex` Full access write, same conversation, immutable captured modes and native effective policy. Three model messages. |
| Installed first default Codex Turn | Existing `L1` passed in `artifacts/native/2026-11-15T23-44-55.859Z`: ordinary exact file write without extra approval, including the first-Turn settings notification. One model message. |
| Installed Claude Code 2.1.311, Haiku 5.5 / medium | `WML-Claude` passed in `artifacts/native/2026-11-15T23-41-38.460Z`: genuine question/answer, Plan artifact, restart and same-conversation implementation, exact Accept edits and outside-workspace Full access writes. Three model messages. |
| Claude restrictions | Three cases passed in `artifacts/native/2026-11-15T23-42-34.749Z`: project `disableBypassPermissionsMode` refusal before sending a prompt, Edit path deny rule blocks Write, and PreToolUse Write hook runs and denies. Two model messages total. No global/managed settings changed. |
| Final scripted native Codex and Claude | `WM-Codex` and `WM-Claude` passed in `artifacts/native/2026-11-15T23-53-08.082Z`, including actual ⇧⌘P open/close for both providers. Real WebKit, IPC, engine, SQLite and adapters; only external peers scripted. Prior combined pass `23-47-41.042Z` used the live-Codex binary. Its generic console banner named old aggregate cases; results correctly record the two mode cases, and the banner is now corrected. |

Final scripted native binary SHA-256:
`0eefd8a59c914f60846e61ba5a0327927c358632937dd20b15221cf50fcda3c3`.
Final live Codex used
`d2a060162c828051361720a7b064d227dd5af706e669c68fae3e9fe64673300e`.
The earlier installed Claude/restriction and first-default Codex runs used
`9601d26d2767912baaeb90406fa7739211e3fe87b5f7699fba95901c6456c490`.
The subsequent production changes were explicit Codex resume confirmation,
questions capability advertisement, and the Claude menu explanation; Claude
adapter behavior was unchanged. The final build additionally contains the connected Plan shortcut and a
clippy-only flattening of the Claude permission-status guard, independently
reviewed and checked with its existing regression. The final two-provider
scripted native pass covers the assembled source; installed model evidence stays
at the exact binaries named above. Source hashes and logs are in `artifacts/gen-19/`.

Retained failures matter: setup readiness initially caused no model message;
installed Codex rejected obsolete `untrusted` before any model Turn, so Read
only now requests `on-request`. An underspecified test prompt elicited a second
question. Two harness attempts read the old completed Turn or the preserved
history window; the corrected harness binds the accepted Turn and uses the real
Jump to latest control. Another attempt completed the Full access file effect
but the adapter rejected completion because unchanged collaboration settings
produced no notification. Explicit matching `thread/resume.collaborationMode`
now confirms that case; absent/mismatching/old settings cannot. A passive
fresh-thread rejoin returned `no rollout found` with zero model messages; that
approach was not implemented. Failed native attempts are retained from
`2026-11-15T23-27-18.932Z` through `2026-11-15T23-40-16.036Z`.
The mode-extension ledger (`artifacts/gen-19/live-mode-ledger.json`) totals
sixteen model messages, including failed attempts, separate from earlier Manual
acceptance. All requested models/efforts were preserved and owned process
cleanup was verified. The installed provider keeps its normal conversation
history, so these test conversations may appear in the desktop sidebar.

The first shortcut run (`23-52-26.984Z`) passed keyboard toggling but encountered
a transient lock in a second diagnostic SQLite read. The harness now reuses the
Turn id returned by its retrying read, and the final run passes without extra
model calls.

Selected checks pass: four Codex mode process tests plus capability metadata;
Claude mode/transition/status process cases and engine sessions; engine mode
capture, provider/draft ABA fencing, legacy/offline queue behavior, 105-plan
paging and interrupted-plan recovery; 27 selected app tests; generated contracts,
desktop typecheck/build, scoped lint/clippy and UI rules. Earlier assembled
process results and later focused corrections are retained separately; no
aggregate workspace/native/M1 pass is claimed. Existing workspace lint scope
GEN-88 was not changed. The interrupted-plan test simulates recovery state and
does not establish a new Stop IPC pass.

Strict source review corrected missing mode confirmation, folded-plan visibility,
stale cross-provider draft commands and interrupted-plan recovery; final focused
rechecks report no actionable findings. Independent fixture/native review found
and then closed the confusing Claude retained-mode label. Ordinary and 760px
light/dark, full/reduced still captures agree in the affected controls; see the
[checkpoint](archive/ui-implementation-checkpoint-before-gen-130.md#gen-15-and-gen-19-work-mode-controls).
The fixture baseline remains provisional. Physical keyboard focus outside WebDriver, actual motion,
OS window material and owner visual acceptance were not established by hidden
still captures. Provider restrictions beyond the named cases (MDM deployment,
root/sudo, restricted mode, destructive operations) were not exercised.

## Combined GEN-19, GEN-60, GEN-64 and GEN-61 checkpoint

Observed on 2026-11-16 after the owner explicitly authorized the combined local
checkpoint and requested verification across both sessions. All 74 working-file
hashes match the previous assembled manifest at parent `1057c7b`; no product
source changed during this verification. The commit contains the mode slice,
captured-mode queue bridge and boundary/test-selection tooling together.

The completion owner traced UI commands and generated contracts through
provider/revision fencing, durable next/accepted modes, pure queue proposals,
commit/effect ordering, Plan paging and both adapters' native policy mapping.
A read-only GPT-6.1 Sol explorer independently traced the same source seams and
the runner/checker integration, finding no concrete mismatch. Its evidence and
limits are in `artifacts/combined-checkpoint-2026-11-16/integration-trace.json`;
this source trace is separate from runtime verification and prior strict reviews.

| Check | Observed result |
| --- | --- |
| `pnpm test:engine` | Full unselected route passes: 230 tests plus all seven packages' doc-test groups, 32 recorded runner results; staging cleanup verified. Evidence: `artifacts/engine/2026-11-16T06-53-38.601Z`. |
| `pnpm test:native --work-modes` | WM-Codex and WM-Claude pass on one freshly assembled main binary: permission/Plan controls and shortcut, durable Plan after restart, same-conversation continuation, exact per-Turn stored modes and effective native policies. Evidence: `artifacts/native/2026-11-16T06-55-42.663Z`. |
| Quality and boundaries | Full JS/TS lint, UI rules, six tooling tests, generated contracts, normal host compilation and Rust dependency boundaries pass. Native build includes desktop typecheck/build. |
| Reused unchanged-source evidence | 289 app tests; native FIFO, captured-mode retention and Stop/restart/failure/Resume; affected strict Clippy and format. The preceding source/build identities remain their limits. |

New native binary SHA-256:
`474b32fb5f72997662f091d3e3f8f4eb7222fdccb04dd175a431c7a3a6e1c1c8`.
Both native cases use hidden windows, port 4459, a 2 GiB Node heap and two Rust
build jobs, with scripted external providers and verified owned-process cleanup.
No live call or new visual acceptance was requested or inferred.

The earlier GEN-90 ownership-lock failure did not reproduce in this default run.
Its cause is still unknown; this green checkpoint does not close that issue or
replace the retained failure. Full `pnpm check`, blanket native coverage and
M1 completion are not claimed. Source/build/checkpoint identities and logs are
in `artifacts/combined-checkpoint-2026-11-16/`; final commit identities live in
the linked Linear issues. All durable docs are included in the checkpoint.

## GEN-47 and GEN-63 main integration — 2026-11-16

The owner requested review, integration and push of the Motion and UI-review
work. The assembled source merges main `2970231` with `gen-47-motion` `7dab365`.
An existing appearance-save race also affected Motion: an older failed request
could be mistaken for a newer pending save after the counter was reused. Save
attempts now have distinct identities. The new regression failed with `error`
instead of `saving` before the fix and passed afterward; the changed source
blob is `4ec65fc5be66e864ca3fe2ec2176a98809085a5f`.

| Check | Observed result |
| --- | --- |
| `pnpm test:app` | 291 passed, including the late-failure regression and Motion root test. |
| `pnpm test:native --ui-parity --case appearance` | Passed in hidden native WebKit with a scripted provider: Motion affects the running indicator, survives Quit/restart, and transparency controls and their explanation follow the real setting. Evidence: `artifacts/native/2026-11-16T07-16-50.178Z`. |
| `pnpm test:native --built --ui-parity --case providers` | Passed on the same binary. The old assertion expected Questions and Plan unavailable; the actual Codex descriptor and work-mode catalog support them, while steering is unavailable. The exact assertion was updated. Evidence: `artifacts/native/2026-11-16T07-18-05.326Z`. |
| `pnpm test:native --built --work-modes` | Both scripted provider journeys passed on the same binary. Evidence: `artifacts/native/2026-11-16T07-18-11.098Z`. |
| Focused quality checks | UI system, lint, desktop typecheck, generated contracts, documentation, the appearance contract test and the bounded UI-pattern tests (4) passed. Formatting passes on the integration's changed files; the aggregate format check still reports the unchanged `tests/app/history-window.test.mjs` and `apps/desktop/src/app/session-history-state.ts`, both already unformatted at parent `2970231`. |

The native binary SHA-256 was
`9797e3c78e9f3776943c419e22e4aa513da7160495d831fcdcd55e96c9059343`.
The hidden runs used port 4459, two Rust build jobs and a 2 GiB Node heap;
their staging and owned-process cleanup passed. The initial new appearance test
failed on an incorrect test selector, then passed after correcting it; the
initial provider run exposed the stale capability assertion described above.

The [checkpoint](design/ui-implementation-checkpoint.md) links the matching
opaque Transparency app/fixture pictures in light and dark and identifies their
limits. The separate branch review covers the attachment and dialog fixtures;
their native comparison, physical input and owner visual acceptance remain open.
No live provider or full native suite was run for this integration. The earlier
GEN-90 store-lock failure remains open despite the passing parent engine run.

## GEN-13 independent foundation review — 2026-11-18

Reviewed clean main `7196ca573e54bc90a6c9f3d641744e8d8990270c` in Codex thread
`01a1ed40-237e-7010-a8b3-65f68c54fc2c`. GPT-6.2 Sol subagent `history_review`
traced the SQLite, live overlay, Tauri, renderer paging, Retry and body
residency paths. GPT-6.2 Sol subagent `changes_review` traced Session
authorization, Git and filesystem reads, refresh, diff and clipboard.
GPT-6 owns integration and the handoffs.

The history reviewer passed 68 focused app checks and reproduced the text,
recovery, live-file replacement and unclaimed body cases in the history
state code. The expired edge-cursor case was traced in source. The Changes
reviewer passed five source tests and checked Git and Pierre behavior with
existing data. Earlier A4 and GEN-11/GEN-12 native results were inspected.
This review did not run a fresh native, live provider or physical-input suite.

| Area | Findings and implementation handoff |
| --- | --- |
| Workspace Changes | [GEN-93](https://linear.app/gencberke/issue/GEN-93) has urgent priority for enforcing the Git conversion boundary. [GEN-95](https://linear.app/gencberke/issue/GEN-95) covers directory binding and non-directory paths. [GEN-96](https://linear.app/gencberke/issue/GEN-96) covers exact per-file patches, file-type changes and parser-compatible headers. [GEN-99](https://linear.app/gencberke/issue/GEN-99) tracks the large status output limit. [Implementation plan](plans/changes-read-boundary.md). |
| Paged history | [GEN-94](https://linear.app/gencberke/issue/GEN-94) covers exact UTF-8 text. [GEN-98](https://linear.app/gencberke/issue/GEN-98) covers anchor and overflow recovery. [GEN-97](https://linear.app/gencberke/issue/GEN-97) covers live file revisions and edge Retry. [GEN-100](https://linear.app/gencberke/issue/GEN-100) covers unclaimed ready body leases. [Original implementation plan](archive/history-recovery-2026-11-21.md). |

The findings apply to the pinned revision. Each fix requires its own
affected checks on the changed source before technical closure.

### History text and workspace binding fixes

The assembled source is `7196ca5` plus the uncommitted app and crate diff
`d7b9fb87619a1d277e4ab002a0214562a3955f15` (Git blob of
`git diff --binary HEAD -- apps crates`). Both selected native cases ran on
binary SHA-256
`5005e4e93d4405fbca7c5d4de663cae9c1fe201528bbfb29e01e6c195cd8786d`.
The visible fixture windows used isolated data and a scripted external
provider. The initial hidden `large-content` attempt timed out waiting for
WebKit animation frames
([GEN-89](https://linear.app/gencberke/issue/GEN-89),
`artifacts/native/2026-11-18T06-36-44.806Z`).

| Change | Observed verification |
| --- | --- |
| [GEN-94](https://linear.app/gencberke/issue/GEN-94), exact history text | Two focused regressions failed on the old BOM handling. The independent follow-up identified a preview that masked the retained-range assertion; using an incomplete preview exercises the appended and trimmed bytes. The final history and Changes source selection passes 42 tests. Native `--ui-parity --case large-content` verifies the literal U+FEFF immediately after the 512-byte preview in the command output, exact OS Copy after reconstruction and after restart, and the other existing content checks (`artifacts/native/2026-11-18T06-46-51.544Z`). |
| [GEN-95](https://linear.app/gencberke/issue/GEN-95), workspace binding | The saved-path redirection and FIFO regressions failed before the fix, as did the search-only ancestor regression on the initial patch. The final checkpoint suite passes 11 tests. A selected real-store engine test confirms the persisted Session is restored and a redirected saved path returns Unavailable (`artifacts/engine/2026-11-18T06-35-57.003Z`). The native `--ui-parity --case workspace-changes` passes refresh, selection, restart, unavailable/Retry, exact clipboard and unchanged Git metadata (`artifacts/native/2026-11-18T06-43-37.300Z`). |

Desktop typecheck, selected ESLint, Prettier and Rust formatting, docs and
whitespace checks passed. The directory permission check ran on macOS;
Linux was not run. The case does not establish atomicity for a repository
replacement during discovery. The Git configuration isolation work and other
review findings have separate acceptance.
