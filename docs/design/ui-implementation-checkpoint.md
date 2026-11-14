# UI implementation checkpoint

The owner rejected the connected sidebar, Session card, composer and conversation flow on 2026-11-13. No parity pass has been accepted and no difference has been approved. The [workflow](../workflows/ui-parity.md) defines the evidence and owner review required; [backlog](../backlog.md) tracks open work. The full earlier evidence is in [the archived checkpoint](../archive/ui-alignment-2026-11-13.md).

The four stages are distinct: **source change** records code inspection; **runtime behavior verification** observes the changed build running; **visual comparison** compares matching fixture/app captures independently; **owner acceptance** records the owner's decision. An earlier build's evidence cannot establish a later dirty-tree change. A matching visual comparison alone is not owner acceptance.

First parity pass, 2026-11-13, dirty tree on HEAD `eb28811`. Evidence: [`artifacts/native/2026-11-13T15-14-15.580Z/ui-parity`](../../artifacts/native/2026-11-13T15-14-15.580Z/ui-parity/results.json), produced by `pnpm test:native --ui-parity` (scripted Codex peer, native WebKit, 1280x850, light and dark). Each `pairs/<id>-<theme>.png` puts the fixture and the app side by side. On the same tree, the full native suite (`artifacts/native/2026-11-13T15-11-18.408Z`) passed the skeleton, codex, history, foundation and continuation suites, and PJ3, PJ4 and the migration cases. PJ1, PJ2, PJ5 and PJ6 ran their assertions but stay unverified until the real folder chooser is exercised (`SPHYRNA_MANUAL_PICKER=1`). Three independent design reviews (sidebar/chrome, composer/launch, conversation) re-checked the fixes. Artifacts are git-ignored: a later tree needs a rerun.

"Matches" below means the reviewer found no unlisted difference against that fixture. A fixture marked *pending* was added after the owner-reviewed set (apparently `7665f69`; not yet confirmed) and cannot carry approval until the owner approves it.

| Surface / state | Source change | Runtime behavior verification | Visual comparison (pair id) | Owner acceptance |
| --- | --- | --- | --- | --- |
| Sidebar: pinned section, Project groups, Recents, Session rows | Composites only. Owner's [D-37](../decisions.md#d-37-project-groups-recents-approval-options-and-launch-connection): no Project count or chevron, the tile starts at the section label, and projectless Sessions sit under Recents. Row actions overlay the time on hover. Project tile colours are distinct. Model labels come from the catalog. | Verified (main case; PJ2 asserts the Recents placement). | `sidebar-full`, `sidebar-working` against the D-37-updated `projectView`. Search, branch and child count are absent (unsupported). | Not accepted. UI-6 settled by D-37. |
| Collapsed Project group, Project bar | Clicking the Project bar folds the group (D-37). It has `aria-expanded`/`aria-controls`, hover and open-menu backgrounds, and gets focus back after a rename. | Folding verified. Focus after rename was not exercised natively. | `sidebar-collapsed-group` against pending `projectGroupFolded`. With no chevron, only the missing rows show that a group is folded (owner's choice). The rename field shifts the name about 7 px. | Not accepted. |
| Session row menu, Remove Project dialog | `SessionMenuButton` and `RemoveProjectDialog` composites. Project menu has icons and a separator before Remove. | Verified (open, rename, pin, remove). | `sidebar-row-menu` matches pending `rowActionsMenuOpen`. The keyboard-opened menu highlights "Rename" (capture method). Project menu (`main/project-menu-*`) has no fixture. | Not accepted. |
| Status bar | Working-Session count only. | Verified. | `status-bar`: CPU/memory and keep-awake are absent (unsupported). The bar is empty when nothing is working. | Not accepted. |
| Composer in a Session: idle, working, stopping, working draft | `ComposerBlock` reasons in the composite. Typing is allowed while working (UI-3). Drafts are kept per Session (UI-5). | UI-3 and UI-5 asserted in the main case. The UI-5 send/switch race was not exercised. | `composer-idle`, `composer-working`, `composer-working-draft`, `composer-stopping` match pending `codexSession*`. | Not accepted. |
| Composer that cannot continue | Read-only with an engine reason and a "New session" action. | Not reached in a native case. | Fixture only (pending `codexSessionCannotContinue`). | Not accepted. |
| Model picker | Unchanged. | Verified. | `composer-model-open` matches `modelPickerOpen` in anatomy. Rows have no descriptions because the contract carries none ([engine needs](engine-needs.md)). | Not accepted. |
| Launch: Project, folder, no folder | The picker's empty-folder copy and the no-target reason are in composites. | Verified. | `launch-project` and `launch-folder` match. The owner kept the collapsed "Connection details" row (D-37). The no-folder state (`main/launch-first-*`) has no fixture. | Not accepted. |
| Launch: Connection details open, untested version | Empty lines are dropped. The version title drops the binary name. | Verified (version case). | `launch-connection` (ready, checked) matches pending `readyDetailsOpen` (D-37). Before approval, the reviewer questions the heavy full-width Check Codex button, raw mode wording, and an editable Workspace field next to the picker. The resolved path stays, because it differs from the typed one under symlinks. `launch-version` matches pending `stateNotices`. | Not accepted. |
| Turn: working, settled folded and expanded, runs open, file changes | Tool-call wording composite. The answer is the last completed reply. Hour times without a leading zero. | Verified. | `turn-working`, `turn-settled-folded`, `turn-settled-expanded`, `turn-runs-open`, `turn-file-changes` match. Token count is absent (no data). | Not accepted. |
| Turn: failed, interrupted | `TurnOutcomeNotice`. Interrupted without an error shows one notice. | Verified (failure and interrupt cases). | Folded `turn-failed-notice` and `turn-interrupted` match pending `turnOutcomes`. The reply streams in as it arrives. After a failure or interruption, the opened Turn keeps the cut-off text, while a relaunch does not show it; the owner chose to keep it ([D-37](../decisions.md#d-37-project-groups-recents-approval-options-and-launch-connection) item 6). | Not accepted. |
| Approval: pending, Details open, sending | Option buttons are labels only; the provider's option explanations are under Details (D-37). | Verified. | `approval-dock` and `window-approval` match the layout and focus ring. `approval-details-open` against pending `optionDescriptionsInDetails`. `approval-submitted` matches `sendingAnswer`, including the ring: the card takes focus back when the chosen option is disabled. With Details open, the raw provider JSON below the option list is cut at the 288 px scrolling body; the owner kept it for now (2026-11-13), to revisit if it causes trouble. | Not accepted. |
| Approval receipt | Receipt keeps the subject and answer (UI-4). It can say delivery is uncertain. | UI-4 asserted in the live flow. Not checked after a relaunch. | `approval-receipt` matches. The settle time is absent ([engine needs](engine-needs.md)). | Not accepted. |
| Storage, runtime-recovery and action errors | `state-notices.tsx` composites. | Not reached natively. | Fixture only (pending `stateNotices`). | Not accepted. |
| Resync while streaming (UI-1) | Buffered events survive the detail reread. | Not verified. It needs a host hook to force `resyncRequired` ([engine needs](engine-needs.md)). | Not applicable. | Not accepted. |
| Window chrome, titlebar More menu | More menu = Session items + Quit. | Quit was not exercised. | `window-settled`, `window-new-session`. PAR-1: the reserved inset may sit under a native title bar (host-owned). The More menu was not captured. | Not accepted. |
| Narrow window (760 px) | Unchanged. | Captured. | `narrow` is paired with `settledSession` only; there is no approved narrow fixture. | Not accepted. |
| Center header / folder identity | No change. The title-less header stays. | Not applicable. | PAR-2 open design question. | No new placement approved. |

The [journey board](../journeys.md) owns the current review queue; this checkpoint retains visual evidence. Historical owner decisions pending at this parity pass (UI-6, approval options, the Connection details row and the cut-off reply were settled by D-37):

- the pinned baseline revision: the owner wants a design walk-through first, surface by surface, and then a revision they approve (2026-11-13);
- approving or rejecting each pending fixture;
- PAR-2;
- approved-difference candidates: search, branch/child count, Fork/Changes, settings, CPU/memory, keep-awake, approval X/Esc, receipt time, token count.

The earlier 2026-11-13T09-20 run is superseded. No fixture edit can silently redefine the baseline.

## Paging drafts, separate from the connected parity pass

2026-11-13 correction: the owner rejected the eight-state paging preview. Its
successful preview checks are evidence of a rejected prototype, not acceptance.
D-38 now records the clarified single flow: latest 2–3 Turns, a small top-edge
loading indicator, then an older Turn prepended without a reading-position jump.
The [replacement draft](paging-states.md) awaits review. Manual body navigation,
copy jobs/limits and new approval/resync appearances are withdrawn. No paging
source, native behavior, implementation review or parity is claimed; preserve
all existing unrelated open decisions above.

In real mode only supported capabilities enter parity; unsupported controls are absent. Mock capabilities follow the journey board and never stand in for real verification. Codex launch/continuation, Project and Session organization, work timeline and approvals are connected; broader settings, search/Activity, archive/fork, queue/steer, attachments and complete diff/revert remain fixture-only or unimplemented. Consult the [backlog](../backlog.md) and [engine needs](engine-needs.md) for their status and dependencies.

## R1 shared-source calibration

[Mock/real calibration](mock-first-calibration.md) records the 2026-11-14 pilot captures and their limits. The journey board owns current progress; this is not owner acceptance of the older fixtures.


## J06 mock history and recovery

The pending D-38 top-edge cue is now walkable in mock mode; [J06 comparison](mock-first-calibration.md#j06-breadth-comparison)
records captures and independent review. This supersedes the earlier “no paging
source/native behavior” statement only for the simulated entry. Real bounded
paging remains unconnected and the replacement design remains pending owner review.

## R5 default Codex provider Settings

The [real/mock comparison](mock-first-calibration.md#j01-real-default-provider-comparison)
records the first connected default-Codex Settings slice on binary
`23750a87970b639c68da05786c7bc9728a5de7b791fb35e41e9edb9fb69cafee`.
Selected native behavior passes and independent review found no unlisted visual
difference. Capture/reference gaps remain explicit; full J01, fixture approval
and owner acceptance are incomplete. This supersedes the earlier fixture-only
settings statement only for the connected default provider page.

## R5 durable queue controls

The [queue comparison](mock-first-calibration.md#j04-real-queue-comparison) records
connected FIFO/delete/Resume, Stop/restart/failure and the corresponding mock
reference on binary `254473743d5a8d20d1f70d282b3ac23fb0373d21d88d82081ffb929002261922`.
The real dock now shows captured queue settings and next model. Real future model,
mode and steering controls remain unavailable. Behavior, visual coverage and owner
acceptance are separate; full J04 remains incomplete.

## R5 J05 conditional question integration — 2026-11-14

The blocking Codex choice/Other subset now uses the shared QuestionCard and
RequestReceipt with real engine identities and saved answers. Source and selected
native verification, R5-J05-R1 red/green evidence, failed attempts and the binary
identity are on the [board](../journeys.md#r5-j05-blocking-question-subset).
The [mock/real comparison](mock-first-calibration.md#j05-real-question-comparison)
records inspected required/submitting/draft/narrow and cancelled/expired/uncertain
states, capability differences and missing exact/physical-motion evidence.
Fixtures remain unchanged; PC-01/PC-14 and owner acceptance are pending.

## J06 mock selection depth — 2026-11-14

The mock now opens the latest three Turns after reselecting a Session and ignores
older reads from a prior selection. Existing composites and fixtures are unchanged.
The [board](../journeys.md#r5-j06-paging-integration-in-progress) records the red/green
check, native history pass, binary identity and cleanup. Root and an independent
native Sol xhigh reviewer opened fresh
[latest light](../../artifacts/native/2026-11-14T09-38-07.789Z/mock/history/latest-three-light.png),
[reselected light](../../artifacts/native/2026-11-14T09-38-07.789Z/mock/history/reselected-latest-three-light.png),
[loading dark](../../artifacts/native/2026-11-14T09-38-07.789Z/mock/history/older-loading-dark.png)
and [unchanged fixture dark](../../artifacts/native/2026-11-14T09-38-07.789Z/mock/history/fixture-loading-dark.png).
The reviewer additionally inspected corresponding opposite-theme and prepended
captures: no unlisted visible difference. These full-width reduced-motion captures
do not establish new narrow/full-motion or physical-input evidence. Real paging,
fixture approval and owner acceptance remain open.
