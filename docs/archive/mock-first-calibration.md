# Mock-first pilot calibration

Status: comparison from the first mock-first round (R1), 2026-11-14; pending
owner acceptance. Existing fixtures are unchanged. The [journey record](../journeys.md#r1-structure-and-pilot-evidence)
owns behavior evidence and build identities. The working visual baseline
remains a provisional choice ([GEN-30](https://linear.app/gencberke/issue/GEN-30)).

**History.** This calibration predates the GEN-63 UI system pass and the
2026-11-20 redesign ([D-53](../decisions.md#d-53-capys-frame-and-a-tone-based-design-system)).
It is no guide to today's look; the current working revision is named in the
[checkpoint](../design/ui-implementation-checkpoint.md).

All captures use native WebKit at 1280 × 850 CSS pixels, light/dark, reduced
motion. Native screenshots include the host chrome strip. The completion owner
opened the launch, work, approval and settled captures; a separate review is
recorded below. Same composites/mappers are used in both entries.

| Shared state      | Mock                                                                                                                                                                                           | Real scripted peer                                                                                                                                                                                                             |
| ----------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Ready launch      | [Light](../../artifacts/native/2026-11-13T23-42-31.244Z/mock/pilot/launch-light.png), [dark](../../artifacts/native/2026-11-13T23-42-31.244Z/mock/pilot/launch-dark.png)                       | [Light](../../artifacts/native/2026-11-13T23-37-11.766Z/ui-parity/main/launch-folder-light.png), [dark](../../artifacts/native/2026-11-13T23-37-11.766Z/ui-parity/main/launch-folder-dark.png)                                 |
| Working           | [Light](../../artifacts/native/2026-11-13T23-42-31.244Z/mock/pilot/working-light.png), [dark](../../artifacts/native/2026-11-13T23-42-31.244Z/mock/pilot/working-dark.png)                     | [Light](../../artifacts/native/2026-11-13T23-37-11.766Z/ui-parity/main/working-light.png), [dark](../../artifacts/native/2026-11-13T23-37-11.766Z/ui-parity/main/working-dark.png)                                             |
| Approval          | [Light](../../artifacts/native/2026-11-13T23-42-31.244Z/mock/pilot/approval-light.png), [dark](../../artifacts/native/2026-11-13T23-42-31.244Z/mock/pilot/approval-dark.png)                   | [Light](../../artifacts/native/2026-11-13T23-37-42.944Z/ui-parity/approval/approval-pending-light.png), [dark](../../artifacts/native/2026-11-13T23-37-42.944Z/ui-parity/approval/approval-pending-dark.png)                   |
| Answer submitting | [Light](../../artifacts/native/2026-11-13T23-42-31.244Z/mock/pilot/answer-submitting-light.png), [dark](../../artifacts/native/2026-11-13T23-42-31.244Z/mock/pilot/answer-submitting-dark.png) | [Light](../../artifacts/native/2026-11-13T23-37-42.944Z/ui-parity/approval/approval-submitted-light.png), [dark](../../artifacts/native/2026-11-13T23-37-42.944Z/ui-parity/approval/approval-submitted-dark.png)               |
| Settled receipt   | [Light](../../artifacts/native/2026-11-13T23-42-31.244Z/mock/pilot/settled-light.png), [dark](../../artifacts/native/2026-11-13T23-42-31.244Z/mock/pilot/settled-dark.png)                     | [Light](../../artifacts/native/2026-11-13T23-37-42.944Z/ui-parity/approval/approval-receipt-expanded-light.png), [dark](../../artifacts/native/2026-11-13T23-37-42.944Z/ui-parity/approval/approval-receipt-expanded-dark.png) |

The launch geometry, conversation width, typography, sidebar states, Request
above-composer placement and composer actions remain shared. Scenario text,
project population, provider/model labels, duration, file paths and approval
options differ because the sources provide different data. This is structural
calibration, not a pixel-identical content comparison or a new approved fixture.
Mock shows its development marker on the left of the status bar; it was moved
from beside the composer after direct inspection to keep Send/Stop unobscured.

The first mock capture called an approval scope `/mock/ledger-api` even in the
new-session workspace. Direct inspection found that inconsistent sample value;
the final build derives scope from the owning Session workspace.

Independent Sol xhigh visual and document-continuation review completed with no
open findings on the final 23:42 captures and binary above. The reviewer opened
all ten mock launch/work/approval/submitting/settled theme captures and matching
real states. Early dark-theme artifacts were resolved by draining finite CSS
animations before capture. Pending approval focus differs because the mock
harness opens tool work after returning to the Session, while the real capture
retains Request focus. Matched keyboard-focus behavior, narrow/full-motion and
hover acceptance remain unverified. No new product composite design was needed
for the first round; gaps from the second round (R2) will be separately listed
as pending designs.

## J03/J05 breadth comparison

Pending design, 2026-11-14. Native run `2026-11-13T23-56-51.013Z`, binary
`2d51ed552778ee7144457b8c8db72e14c391a46bac48cf9fdcabc4401c2e643e`.
The coordinator inspected question drafts, sidebar state and finalizing captures;
independent Sol xhigh review inspected all eight named states in both themes.
No actionable layout/anatomy/typography finding remains.

| State                                | Connected mock                                                                                                                                                                                                           | Fixture comparison                                                                                                                   |
| ------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------ |
| Restored multiple choice             | [Light](../../artifacts/native/2026-11-13T23-56-51.013Z/mock/conversation/question-draft-restored-light.png), [dark](../../artifacts/native/2026-11-13T23-56-51.013Z/mock/conversation/question-draft-restored-dark.png) | [Existing question fixture](../../artifacts/native/2026-11-13T23-56-51.013Z/mock/conversation/fixture-twoQuestionsOnSecond-dark.png) |
| Answer submitting                    | [Light](../../artifacts/native/2026-11-13T23-56-51.013Z/mock/conversation/question-submitting-light.png), [dark](../../artifacts/native/2026-11-13T23-56-51.013Z/mock/conversation/question-submitting-dark.png)         | [Existing sending fixture](../../artifacts/native/2026-11-13T23-56-51.013Z/mock/conversation/fixture-sending-dark.png)               |
| Finalizing plan/tasks                | [Light](../../artifacts/native/2026-11-13T23-56-51.013Z/mock/conversation/finalizing-light.png), [dark](../../artifacts/native/2026-11-13T23-56-51.013Z/mock/conversation/finalizing-dark.png)                           | [New pending fixture](../../artifacts/native/2026-11-13T23-56-51.013Z/mock/conversation/fixture-finalizing-light.png)                |
| Cancelled and failed / unknown usage | [Light](../../artifacts/native/2026-11-13T23-56-51.013Z/mock/conversation/cancelled-and-failed-light.png), [dark](../../artifacts/native/2026-11-13T23-56-51.013Z/mock/conversation/cancelled-and-failed-dark.png)       | [New pending fixture](../../artifacts/native/2026-11-13T23-56-51.013Z/mock/conversation/fixture-usageUnavailable-dark.png)           |

The pending `conversation-artifacts` composite composes the existing PlanCard
and task list with a reported/unknown usage row. Active tasks are docked; completed
tasks join the timeline. Question selection, tabs, submitting, Request placement,
dock/composer and sidebar markers retain the existing anatomy. Isolated fixtures
and connected windows differ in width/context, so this is structural comparison.

The full-motion still was captured during a theme transition and is only an
in-motion observation, not stable color or motion-sequence evidence. Narrow
windows, long questions and keyboard focus order remain unverified. All existing
fixtures are untouched. Reported token values are explicit mock scenario data;
real questions, plans, usage and checkpoint settlement remain unconnected.

## J02 breadth comparison

Pending designs, 2026-11-14. Final combined native run `2026-11-14T00-25-42.275Z`,
binary `adf236b383fe5bc6070260944ee3c9df1df341e5ef7a236e64cc9e59b6a578da`.
The coordinator inspected managed launch, conflict preview, move failure, adopted
Project and title fallback. Independent Sol xhigh review inspected all eleven
Projects and Sessions states in both themes on the preceding `00:23:54.111Z` captures with no
open visual finding. The final source keeps dialog titles current during delayed
title generation and adds workspace/title fixture exports; existing fixtures are
unchanged.

| State                      | Connected mock                                                                                                                                                                                                       | Pending reference                                                                                                  |
| -------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------ |
| Existing Project conflicts | [Light](../../artifacts/native/2026-11-14T00-25-42.275Z/mock/projects/existing-project-conflict-light.png), [dark](../../artifacts/native/2026-11-14T00-25-42.275Z/mock/projects/existing-project-conflict-dark.png) | [Conflict fixture](../../artifacts/native/2026-11-14T00-25-42.275Z/mock/projects/fixture-conflicts-dark.png)       |
| Moving                     | [Light](../../artifacts/native/2026-11-14T00-25-42.275Z/mock/projects/moving-light.png), [dark](../../artifacts/native/2026-11-14T00-25-42.275Z/mock/projects/moving-dark.png)                                       | [Moving fixture](../../artifacts/native/2026-11-14T00-25-42.275Z/mock/projects/fixture-moving-light.png)           |
| Unsupported continuation   | [Light](../../artifacts/native/2026-11-14T00-25-42.275Z/mock/projects/move-unsupported-light.png), [dark](../../artifacts/native/2026-11-14T00-25-42.275Z/mock/projects/move-unsupported-dark.png)                   | [Unsupported fixture](../../artifacts/native/2026-11-14T00-25-42.275Z/mock/projects/fixture-unsupported-dark.png)  |
| Title fallback             | [Light](../../artifacts/native/2026-11-14T00-25-42.275Z/mock/projects/title-fallback-light.png), [dark](../../artifacts/native/2026-11-14T00-25-42.275Z/mock/projects/title-fallback-dark.png)                       | [Title fixture](../../artifacts/native/2026-11-14T00-25-42.275Z/mock/projects/fixture-title-unavailable-light.png) |

The new `project-adoption` dialog and `workspace-session` notices are pending.
The dialog uses existing dialog/button/input tokens and explicit per-file choices;
managed launch reuses ProjectPicker with source-specific copy. No clipping or
anatomy defect was observed at 1280 × 850. Different sample paths and fixture
focus rings are expected. Capture now drains descendant finite theme transitions
as well as initial animations; the earlier dark button artifact is resolved.
Narrow windows, long file lists, motion sequences and physical pointer/select
behavior remain unverified. The provisional move-conflict choices and the
shared-root refusal ([GEN-43](https://linear.app/gencberke/issue/GEN-43)) await owner review. Nothing here establishes
real files, actual generated titles, cross-root provider continuation or approval.

## J04 breadth comparison

Pending design, 2026-11-14. Final native run `2026-11-14T00-47-24.835Z`, binary
`21320b36a4ff85c67686c04afd1dcf20bf6707d25fe570699cd9532eda58df39`.
The coordinator inspected captured options, uncertainty/pause, Stop with a draft,
settings rejection and the isolated uncertainty fixture in both theme contexts.
Independent Sol xhigh review found the enabled Resume during active work; it is
now disabled with visible timing copy and a native assertion. Final independent
review inspected four fixture and six app captures with no open concrete layout
finding. Sample effort casing differs (`Medium` in fixture / `medium` in mapping);
this is not exact matched-state parity. A later same-binary walk at
`2026-11-14T00-50-32.652Z` additionally verified changing effort through the picker;
the coordinator inspected its captured-options dark image.

| State                        | Connected mock                                                                                                                                                                                                 | Pending fixture                                                                                     |
| ---------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------- |
| Queue paused after Stop      | [Light](../../artifacts/native/2026-11-14T00-47-24.835Z/mock/controls/stopped-paused-draft-light.png), [dark](../../artifacts/native/2026-11-14T00-47-24.835Z/mock/controls/stopped-paused-draft-dark.png)     | [Paused](../../artifacts/native/2026-11-14T00-47-24.835Z/mock/controls/fixture-paused-light.png)    |
| Unconfirmed steering         | [Light](../../artifacts/native/2026-11-14T00-47-24.835Z/mock/controls/steer-uncertain-paused-light.png), [dark](../../artifacts/native/2026-11-14T00-47-24.835Z/mock/controls/steer-uncertain-paused-dark.png) | [Receipt](../../artifacts/native/2026-11-14T00-47-24.835Z/mock/controls/fixture-uncertain-dark.png) |
| Captured versus next choices | [Light](../../artifacts/native/2026-11-14T00-47-24.835Z/mock/controls/captured-options-light.png), [dark](../../artifacts/native/2026-11-14T00-47-24.835Z/mock/controls/captured-options-dark.png)             | Existing queue/model/permission composites; pending metadata rows                                   |
| Rejected mode change         | [Light](../../artifacts/native/2026-11-14T00-47-24.835Z/mock/controls/settings-rejected-light.png), [dark](../../artifacts/native/2026-11-14T00-47-24.835Z/mock/controls/settings-rejected-dark.png)           | Existing action-error notice                                                                        |

The dock reuses QueueMessages, buttons, notices and chat tokens. Plan and permission
controls use existing composites; existing fixture versions are untouched. The
standalone uncertainty fixture isolates the receipt while the connected capture
also shows its paused queue; width/content differences are expected. Comparison
is structural, not pixel parity. The permission choice set is provisional ([GEN-19](https://linear.app/gencberke/issue/GEN-19)). Narrow windows, long queues,
physical input and motion sequences remain unverified; no owner approval or real
provider enforcement is established.

## J06 breadth comparison

Pending design, 2026-11-14. Final native run `2026-11-14T01-11-37.934Z`, binary
`d83ffa0389768d132db8fa61e4d525f689f5533416fc0ab19cc3937f36e53166`.
The coordinator inspected loading/prepend, manual recovery with uncertain receipt,
and blocked countdown. Independent Sol xhigh review inspected the light/dark
loading/retry, recovery, unavailable/read-only and storage/runtime captures; final
follow-up confirmed the corrected 10-second text and action states with no open
concrete visual finding.

| State                               | Connected mock                                                                                                                                                                                                             | Pending fixture                                                                                             |
| ----------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------- |
| Older read loading                  | [Light](../../artifacts/native/2026-11-14T01-11-37.934Z/mock/history/older-loading-light.png), [dark](../../artifacts/native/2026-11-14T01-11-37.934Z/mock/history/older-loading-dark.png)                                 | [Loading](../../artifacts/native/2026-11-14T01-11-37.934Z/mock/history/fixture-loading-light.png)           |
| Failed older read                   | [Light](../../artifacts/native/2026-11-14T01-11-37.934Z/mock/history/older-retry-light.png), [dark](../../artifacts/native/2026-11-14T01-11-37.934Z/mock/history/older-retry-dark.png)                                     | [Retry](../../artifacts/native/2026-11-14T01-11-37.934Z/mock/history/fixture-retry-dark.png)                |
| Manual recovery                     | [Light](../../artifacts/native/2026-11-14T01-11-37.934Z/mock/history/restart-interrupted-light.png), [dark](../../artifacts/native/2026-11-14T01-11-37.934Z/mock/history/restart-interrupted-dark.png)                     | [Manual](../../artifacts/native/2026-11-14T01-11-37.934Z/mock/history/fixture-manual-dark.png)              |
| Blocked countdown, Cancel available | [Light](../../artifacts/native/2026-11-14T01-11-37.934Z/mock/history/blocked-countdown-cancellable-light.png), [dark](../../artifacts/native/2026-11-14T01-11-37.934Z/mock/history/blocked-countdown-cancellable-dark.png) | [Countdown](../../artifacts/native/2026-11-14T01-11-37.934Z/mock/history/fixture-blockedCountdown-dark.png) |

The quiet top cue preserves space while a read is pending. Recovery composes the
existing notice/button anatomy; unavailable continuation keeps Cancel available.
New fixtures remain pending and existing versions are untouched. ChatFrame uses
688 CSS pixels versus the connected 736-pixel column, so text wrapping differs;
this is structural comparison, not exact pixel parity. Physical scroll/input,
narrow windows, motion sequences and matching fixtures for every failure state
remain unverified. No owner approval or real persistence is implied.

## J01 breadth comparison

Pending design, 2026-11-14. Connected/fixture captures from the combined run
`2026-11-14T01-24-42.026Z` (binary
`56b33f9d0e557e60a8a31489fb11e0037f8c44064679c8c2bbe6be3f5b2983f0`).
The final `2026-11-14T01-28-48.668Z` binary `988b6368b402a021e6b5afb06f23eb3aae4bfc5f9404f6a83f10b11e5c762693` changes only development-tool target/profile
selection and passes the provider walk again. Root inspected ready settings,
bound editor, failed refresh, removed-instance history and Claude launch in both
theme contexts. Independent Sol xhigh opened the ready/checking/stale/signed-out/
untested, editor/removal/history and launch captures; no product layout finding.

| State                 | Connected mock                                                                                                                                                                                                     | Pending fixture                                                                                              |
| --------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------ |
| Ready providers       | [Light](../../artifacts/native/2026-11-14T01-24-42.026Z/mock/providers/settings-ready-light.png), [dark](../../artifacts/native/2026-11-14T01-24-42.026Z/mock/providers/settings-ready-dark.png)                   | [Ready](../../artifacts/native/2026-11-14T01-24-42.026Z/mock/providers/fixture-ready-dark.png)               |
| Automatic checks      | [Light](../../artifacts/native/2026-11-14T01-24-42.026Z/mock/providers/settings-checking-light.png), [dark](../../artifacts/native/2026-11-14T01-24-42.026Z/mock/providers/settings-checking-dark.png)             | [Checking](../../artifacts/native/2026-11-14T01-24-42.026Z/mock/providers/fixture-checking-light.png)        |
| Failed refresh        | [Light](../../artifacts/native/2026-11-14T01-24-42.026Z/mock/providers/settings-failed-refresh-light.png), [dark](../../artifacts/native/2026-11-14T01-24-42.026Z/mock/providers/settings-failed-refresh-dark.png) | [Stale catalog](../../artifacts/native/2026-11-14T01-24-42.026Z/mock/providers/fixture-stale-dark.png)       |
| Bound instance editor | [Light](../../artifacts/native/2026-11-14T01-24-42.026Z/mock/providers/bound-instance-edit-light.png), [dark](../../artifacts/native/2026-11-14T01-24-42.026Z/mock/providers/bound-instance-edit-dark.png)         | [Locked identity](../../artifacts/native/2026-11-14T01-24-42.026Z/mock/providers/fixture-editBound-dark.png) |

Provider management uses existing Settings groups, marks, inputs, dialog and
button tokens. Existing fixtures are unchanged. Fixture viewport is 1100 pixels
versus the connected 1280; some fixture samples have two instances while the
connected failure sample has three. Line wraps and vertical density therefore
differ; this is structural comparison, not exact matched-state pixel parity.
The model id remains visible when a removed instance no longer supplies its
catalog. Physical native selects, narrow layout, motion sequences and exhaustive
focus-order acceptance remain unverified. The provisional provider instance,
untested Claude version and cached model catalog choices ([GEN-16](https://linear.app/gencberke/issue/GEN-16)) and owner
approval stay open.

## J08 breadth comparison

Pending design, 2026-11-14. Captures: `2026-11-14T01-44-34.611Z`, binary
`07efd0d568185aadd9f2db53ad3485e3b615d30e44527839d654bbe3d6003e49`.
Root opened the aggregate/Turn, binary, untracked, capture-failure and narrower
sidebar-hidden states plus pending baseline/binary fixtures. The scope notice
now describes the selected Turn rather than the Session baseline (review J08-R1).
Root also inspected the corrected full large patch: all advertised lines are
inspectable after loading (J08-R2), with counts verified by the regression.
Independent Sol xhigh opened the final pairs and closed both review findings;
no remaining concrete visual issue was identified.

| State              | Connected mock                                                                                                                                                                                                                 | Reference                                                                                                                                                                                                                                             |
| ------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Aggregate baseline | [Light](../../artifacts/native/2026-11-14T01-44-34.611Z/mock/changes/aggregate-baseline-light.png), [dark](../../artifacts/native/2026-11-14T01-44-34.611Z/mock/changes/aggregate-baseline-dark.png)                           | [Pending baseline](../../artifacts/native/2026-11-14T01-44-34.611Z/mock/changes/fixture-changes-boundary-initial-light.png), [existing panel](../../artifacts/native/2026-11-14T01-44-34.611Z/mock/changes/fixture-changes-panel-allChanges-dark.png) |
| Binary file        | [Light](../../artifacts/native/2026-11-14T01-44-34.611Z/mock/changes/binary-light.png), [dark](../../artifacts/native/2026-11-14T01-44-34.611Z/mock/changes/binary-dark.png)                                                   | [Pending binary](../../artifacts/native/2026-11-14T01-44-34.611Z/mock/changes/fixture-changes-boundary-binary-dark.png)                                                                                                                               |
| Failed capture     | [Light](../../artifacts/native/2026-11-14T01-44-34.611Z/mock/changes/capture-failure-in-conversation-light.png), [dark](../../artifacts/native/2026-11-14T01-44-34.611Z/mock/changes/capture-failure-in-conversation-dark.png) | [Pending notice](../../artifacts/native/2026-11-14T01-44-34.611Z/mock/changes/fixture-changes-boundary-captureFailed-light.png)                                                                                                                       |

The 480-pixel panel uses the existing header, counts, file disclosure and diff
anatomy. The new boundary and binary/loading feedback use existing tokens. Data,
whole-window dimensions, fixture height and pointer/focus states differ; these
are structural comparisons, not exact matched-state pixel parity. The narrower
1040-pixel outer-window capture keeps both conversation and panel readable after
hiding the sidebar. Physical pointer menus, resize dragging, full-motion behavior
and exhaustive narrow/focus coverage remain open. No owner acceptance, Git
capture implementation or Revert acceptance is claimed.

## J10 breadth comparison

Pending design, 2026-11-14. Captures: `2026-11-14T02-04-23.946Z`, binary
`71375efb9c5bbff651ee0ad12006bdeb44a6d7852fa69fb3f24d5d0ca74b4f1c`.
Root opened General, applied timeline details, log ready/failure, title unavailable,
narrow General/Session view and pending General fixture. Existing Settings rows,
segmented choices, dialog, tokens and timeline composites remain the visual basis.
Independent Sol xhigh opened all 16 app state pairs and six new fixture pairs
and closed the code/design review with no open P1/P2 finding.

| State           | Connected mock                                                                                                                                                                                                | Pending reference                                                                                                                                                                                  |
| --------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| General         | [Light](../../artifacts/native/2026-11-14T02-04-23.946Z/mock/settings/general-working-light.png), [dark](../../artifacts/native/2026-11-14T02-04-23.946Z/mock/settings/general-working-dark.png)              | [General](../../artifacts/native/2026-11-14T02-04-23.946Z/mock/settings/fixture-general-light.png)                                                                                                 |
| Failed save     | [Light](../../artifacts/native/2026-11-14T02-04-23.946Z/mock/settings/save-failure-light.png), [dark](../../artifacts/native/2026-11-14T02-04-23.946Z/mock/settings/save-failure-dark.png)                    | [Failed save](../../artifacts/native/2026-11-14T02-04-23.946Z/mock/settings/fixture-saveFailed-dark.png)                                                                                           |
| Read-only log   | [Ready](../../artifacts/native/2026-11-14T02-04-23.946Z/mock/settings/log-ready-dark.png), [failed](../../artifacts/native/2026-11-14T02-04-23.946Z/mock/settings/log-failed-light.png)                       | [Log](../../artifacts/native/2026-11-14T02-04-23.946Z/mock/settings/fixture-log-dark.png), [failed log](../../artifacts/native/2026-11-14T02-04-23.946Z/mock/settings/fixture-logFailed-light.png) |
| Narrow Settings | [General](../../artifacts/native/2026-11-14T02-04-23.946Z/mock/settings/narrow-general-dark.png), [Session view](../../artifacts/native/2026-11-14T02-04-23.946Z/mock/settings/narrow-session-view-light.png) | New pending responsive composition of existing page                                                                                                                                                |

The narrow page moves navigation above content; Settings retains its scrollable
body, and diagnostics can fall below the viewport. The pending fixture is
1100×760 CSS pixels versus the 1280×850 connected viewport; its shorter body
clips the lower diagnostics section at the scroll boundary. Data, selections and
focus rings differ, so this is structural comparison rather than exact pixel
parity. Existing fixtures are untouched. Physical native selects, resize dragging,
complete focus traversal and full-motion sequences are unverified. No owner
acceptance or real log/background lifecycle is implied.

## J07 breadth comparison

Pending design, 2026-11-14. Captures: `2026-11-14T02-21-37.964Z`, binary
`13c7f2deed26346b4928f61924f4be361a7ee1741d5988cafc48f0a5015d0346`.
Root inspected preparation/failure, saved cards, image/document previews, editor
failure and narrow saved preview against pending fixtures. Independent Sol xhigh
opened all fifteen app light/dark pairs and seven fixture pairs; no remaining
concrete P1/P2 finding. Review findings J07-R1 (target parsing) and J07-R2
(modal target binding) are
closed with behavior regressions and final native evidence.

| State | Connected mock | Pending reference |
| --- | --- | --- |
| Selection | [Light](../../artifacts/native/2026-11-14T02-21-37.964Z/mock/attachments/selection-light.png) | [Selection](../../artifacts/native/2026-11-14T02-21-37.964Z/mock/attachments/fixture-selection-light.png) |
| Preparation error | [Light](../../artifacts/native/2026-11-14T02-21-37.964Z/mock/attachments/preparation-failed-light.png) | [Failure](../../artifacts/native/2026-11-14T02-21-37.964Z/mock/attachments/fixture-failed-light.png) |
| Saved document | [Dark](../../artifacts/native/2026-11-14T02-21-37.964Z/mock/attachments/saved-document-dark.png) | [Document](../../artifacts/native/2026-11-14T02-21-37.964Z/mock/attachments/fixture-document-dark.png) |
| Editor failure | [Light](../../artifacts/native/2026-11-14T02-21-37.964Z/mock/attachments/editor-failed-light.png) | [Failure](../../artifacts/native/2026-11-14T02-21-37.964Z/mock/attachments/fixture-editorFailed-light.png) |

The new composites use existing chips, dialogs, cards, icons and tokens. Fixture
content width is 688 CSS pixels versus the connected 736-pixel conversation;
fixture viewport is 840×800 versus the 1280×850 main app. Saved-card fixture has
one item versus six in the app. These are structural comparisons, not exact
matched-state pixel parity. The saved-attachments frame clips the top of its row;
the saved-document pair shows the complete six-card arrangement. The attachment-only
frame is scrolled above its new card; native row assertions and the narrow saved
preview supply separate behavior/appearance evidence. Existing fixtures are untouched.
Physical chooser/drop/paste, exhaustive narrow/focus/motion, actual extraction and
editor launch remain unverified. New fixtures and the provisional rule that
unready attachments block sending ([GEN-23](https://linear.app/gencberke/issue/GEN-23)) await owner review.

## J09 breadth comparison

Pending design, 2026-11-14. Final captures: `2026-11-14T07-22-06.051Z`, binary
`2b000f2df00094152c44c61f998328fa5b04d553bcfdd3f436cc4d2049aa112e`.
Root opened inspect, success, restored workspace/history, unavailable dialogs and
the narrow composer/fixture. Independent Sol xhigh inspected seven original app
and five fixture pairs, then the storage/reference and responsive follow-ups.
Review findings J09-R1–R3 are source/behavior findings; finding R4's real button
overlap failed a native
rectangle check before the toolbar wrap and passes afterwards.

| State | Connected mock | Pending reference |
| --- | --- | --- |
| Effects preview | [Light](../../artifacts/native/2026-11-14T07-22-06.051Z/mock/revert/inspect-light.png), [dark](../../artifacts/native/2026-11-14T07-22-06.051Z/mock/revert/inspect-dark.png) | [Preview](../../artifacts/native/2026-11-14T07-22-06.051Z/mock/revert/fixture-inspect-light.png) |
| Restoring | [Dark](../../artifacts/native/2026-11-14T07-22-06.051Z/mock/revert/restoring-dark.png) | [Restoring](../../artifacts/native/2026-11-14T07-22-06.051Z/mock/revert/fixture-restoring-dark.png) |
| Unavailable reference | [Dark](../../artifacts/native/2026-11-14T07-22-06.051Z/mock/revert/conversation-unavailable-dark.png) | [Unsupported](../../artifacts/native/2026-11-14T07-22-06.051Z/mock/revert/fixture-unavailable-dark.png) |
| Narrow read-only composer | [Light](../../artifacts/native/2026-11-14T07-22-06.051Z/mock/revert/read-only-panel-light.png), [dark](../../artifacts/native/2026-11-14T07-22-06.051Z/mock/revert/read-only-panel-dark.png) | [Light](../../artifacts/native/2026-11-14T07-22-06.051Z/mock/revert/fixture-read-only-panel-light.png), [dark](../../artifacts/native/2026-11-14T07-22-06.051Z/mock/revert/fixture-read-only-panel-dark.png) |

Dialogs retain existing tokens, destructive confirmation and quiet Cancel/Close.
App preview targets Turn 6 with zero queued messages; the fixture targets Turn 2
with one queued message and different paths. The 520-pixel narrow composer frame
provides the same 496-pixel content width as the open-panel app and wraps controls
into two rows. Whole-window placement, data and focus differ; exact pixel parity
is not claimed. Existing fixtures remain untouched. Narrower windows, physical
menus, exhaustive focus and full motion remain unverified. No owner acceptance,
real backup or rollback capability follows from these simulated captures.

## J01 real default provider comparison

Pending owner review, 2026-11-14. Real captures are from
`2026-11-14T08-29-03.063Z`; fresh mock/fixture captures are from
`2026-11-14T08-29-53.174Z`. Both use binary
`23750a87970b639c68da05786c7bc9728a5de7b791fb35e41e9edb9fb69cafee`.
The coordinator opened ready light, checking dark, failed-refresh dark and narrow
light real states, plus fresh mock checking/failed-refresh and prior ready states.
The coordinator also compared the untested Settings fixture and real pre-/post-acknowledgement states.
Shared card anatomy, typography, tokens and action spacing are preserved.

| State | Real default Codex | Mock reference |
| --- | --- | --- |
| Ready | [Light](../../artifacts/native/2026-11-14T08-29-03.063Z/ui-parity/providers/settings-ready-light-reduced.png), [dark](../../artifacts/native/2026-11-14T08-29-03.063Z/ui-parity/providers/settings-ready-dark-reduced.png) | [Light](../../artifacts/native/2026-11-14T08-29-53.174Z/mock/providers/settings-ready-light.png), [dark](../../artifacts/native/2026-11-14T08-29-53.174Z/mock/providers/settings-ready-dark.png) |
| Checking | [Dark](../../artifacts/native/2026-11-14T08-29-03.063Z/ui-parity/providers/settings-checking-dark-reduced.png) | [Dark](../../artifacts/native/2026-11-14T08-29-53.174Z/mock/providers/settings-checking-dark.png) |
| Failed refresh | [Dark](../../artifacts/native/2026-11-14T08-29-03.063Z/ui-parity/providers/settings-failed-refresh-dark-reduced.png) | [Dark](../../artifacts/native/2026-11-14T08-29-53.174Z/mock/providers/settings-failed-refresh-dark.png) |
| Untested, before acknowledgement | [Light](../../artifacts/native/2026-11-14T08-29-03.063Z/ui-parity/providers/settings-untested-light-reduced.png) | [Pending Settings fixture](../../artifacts/native/2026-11-14T08-29-53.174Z/mock/providers/fixture-untested-light.png) |
| Acknowledged | [Light](../../artifacts/native/2026-11-14T08-29-03.063Z/ui-parity/providers/settings-acknowledged-light-reduced.png) | No exact acknowledged Settings reference |
| Narrow Settings | [Light](../../artifacts/native/2026-11-14T08-29-03.063Z/ui-parity/providers/settings-narrow-light-reduced.png), [dark](../../artifacts/native/2026-11-14T08-29-03.063Z/ui-parity/providers/settings-narrow-dark-reduced.png) | No exact real-data reference |

Wide app captures share a 1280×850 content viewport; narrow is 760×850. Real mode
has one Codex row, actual executable/version/model/error data, no instance CRUD,
no General/Session view navigation and no save-status row. Consequently its card
starts higher. Mock retains simulated Claude/management and seeded model data;
real startup has no catalog until its first successful check. Real capability
labels deny questions/Plan/steer. These are intentional current-capability/data
differences, not exact pixel parity or permission to omit later M1 work. Existing
fixtures remain unchanged. Independent Sol xhigh `provider_state_closure` opened
all twelve full-motion real Settings captures (six states, both themes), fresh
ready/checking/failed mocks and ready/checking/stale/untested fixtures, plus failed
launch pairs. No unlisted visual defect was found. A static full-motion capture
does not verify an animation sequence.

Visual coverage remains partial: Not checked, refresh-in-flight with retained
models and successful empty catalog lack native pictures; acknowledged and narrow
Settings lack exact references. Full focus/hover/pointer/motion sequences remain
unverified. The provisional visual baseline ([GEN-30](https://linear.app/gencberke/issue/GEN-30)), the cached model catalog
choice ([GEN-16](https://linear.app/gencberke/issue/GEN-16)) and owner acceptance remain open.

## J04 real queue comparison

Pending owner review, 2026-11-14. Mock `08-53-26.470Z`, real FIFO
`08-54-57.697Z`, recovery `08-55-39.347Z` and main `08-56-59.629Z` use binary
`254473743d5a8d20d1f70d282b3ac23fb0373d21d88d82081ffb929002261922`.
The coordinator opened captured-queue light in both modes, real narrow dark,
failed-paused dark in both modes, real stopped-paused light and settled main dark.
Queue rows, captured-settings text, pause card and Resume keep the existing
composite anatomy, tokens and spacing. No fixture was edited.

| State | Real app | Mock reference |
| --- | --- | --- |
| Captured queue | [Light](../../artifacts/native/2026-11-14T08-54-57.697Z/ui-parity/queue/queue-captured-light-reduced.png), [dark](../../artifacts/native/2026-11-14T08-54-57.697Z/ui-parity/queue/queue-captured-dark-reduced.png) | [Light](../../artifacts/native/2026-11-14T08-53-26.470Z/mock/controls/captured-options-light.png), [dark](../../artifacts/native/2026-11-14T08-53-26.470Z/mock/controls/captured-options-dark.png) |
| Stopped, paused | [Light](../../artifacts/native/2026-11-14T08-55-39.347Z/ui-parity/queue-recovery/queue-stopped-paused-light-reduced.png), [dark](../../artifacts/native/2026-11-14T08-55-39.347Z/ui-parity/queue-recovery/queue-stopped-paused-dark-reduced.png) | [Light](../../artifacts/native/2026-11-14T08-53-26.470Z/mock/controls/stopped-paused-draft-light.png), [dark](../../artifacts/native/2026-11-14T08-53-26.470Z/mock/controls/stopped-paused-draft-dark.png) |
| Failed, paused | [Light](../../artifacts/native/2026-11-14T08-55-39.347Z/ui-parity/queue-recovery/queue-failure-paused-light-reduced.png), [dark](../../artifacts/native/2026-11-14T08-55-39.347Z/ui-parity/queue-recovery/queue-failure-paused-dark-reduced.png) | [Light](../../artifacts/native/2026-11-14T08-53-26.470Z/mock/controls/failure-paused-light.png), [dark](../../artifacts/native/2026-11-14T08-53-26.470Z/mock/controls/failure-paused-dark.png) |
| Narrow captured queue | [Light](../../artifacts/native/2026-11-14T08-54-57.697Z/ui-parity/queue/queue-narrow-light-reduced.png), [dark](../../artifacts/native/2026-11-14T08-54-57.697Z/ui-parity/queue/queue-narrow-dark-reduced.png) | No exact same-data narrow reference |

Wide app content is 1280×850; narrow is 760×850. The real queue shows actual low
effort and opaque runtime policy, no mode/Plan/steer actions, no simulated
plans/tasks, and no unobserved next runtime mode. Its next-model label is also
visible in a settled Session. Mock has different messages, options and pause
reasons, plus its existing broader capabilities. These differences affect row
wrapping and whole-window placement; they do not imply exact pixel parity.
The pending [paused fixture](../../artifacts/native/2026-11-14T08-53-26.470Z/mock/controls/fixture-paused-light.png)
uses different data and composite width. Narrow real labels wrap without observed
action overlap. Independent Sol xhigh `queue_integration_review` opened mock/fixture
and real captured, stopped/failed pause, restart, stopping with disabled Resume,
completion/recovery and narrow states, including both themes and full/reduced
samples. No unlisted visual difference was found. Full motion sequences,
exhaustive hover/focus, the generic missing-pause-reason fallback and exact same-data
references remain unverified. The provisional visual baseline ([GEN-30](https://linear.app/gencberke/issue/GEN-30)), the
pending queue design and owner acceptance
remain open.

## J05 real question comparison

Conditional Codex question integration from the last mock-first round (R5),
`b91292e` plus reviewed source diff
`fad6a4f48ffeb3993cb58251baafe2c8e618f68e7debd6828406214716051e6b`.
Real captures use binary `9b11e84f510669def560ffc4e3beff9b025713cf6330462b7ef951c07ec675c1`.
The provisional visual baseline ([GEN-30](https://linear.app/gencberke/issue/GEN-30)) still pins `0b2c1e7`; fixtures are unchanged and no owner
acceptance is transferred from these comparisons.

| State | Mock reference | Real app |
| --- | --- | --- |
| Required, light | [Mock](../../artifacts/native/2026-11-14T09-23-21.906Z/mock/conversation/question-required-light.png) | [Real](../../artifacts/native/2026-11-14T09-18-05.358Z/ui-parity/questions/question-required-light-reduced.png) |
| Sending, dark | [Mock](../../artifacts/native/2026-11-14T09-23-21.906Z/mock/conversation/question-submitting-dark.png) | [Real](../../artifacts/native/2026-11-14T09-18-05.358Z/ui-parity/questions/question-submitting-dark-reduced.png) |
| Accepted answer then Stop, light | [Mock](../../artifacts/native/2026-11-14T09-23-21.906Z/mock/conversation/question-stop-uncertain-light.png) | [Real](../../artifacts/native/2026-11-14T09-18-49.117Z/ui-parity/question-stop/question-stopping-uncertain-light-reduced.png) |
| Accepted answer then restart, dark | [Mock](../../artifacts/native/2026-11-14T09-23-21.906Z/mock/conversation/question-restart-uncertain-dark.png) | [Real](../../artifacts/native/2026-11-14T09-19-35.542Z/ui-parity/question-restart/question-expired-restarted-dark-reduced.png) |

The coordinator opened these states and the real [760 px draft](../../artifacts/native/2026-11-14T09-18-05.358Z/ui-parity/questions/question-draft-narrow-dark-reduced.png),
[normal completed/unconfirmed receipt](../../artifacts/native/2026-11-14T09-18-05.358Z/ui-parity/questions/question-completed-unconfirmed-dark-reduced.png)
and [pre-submit expiry](../../artifacts/native/2026-11-14T09-20-25.911Z/ui-parity/question-expiry/question-preclosed-light-reduced.png).
Question frame, step tabs, choice rows/Other, disabled Sending, focus ring and
receipt anatomy follow the shared composites/tokens; no clipping was observed.
The mock's initial stopped/restarted receipt captures were below the viewport;
they were recaptured after scrolling to the receipt, not accepted as comparison.

Data and capability differences are explicit: the mock has three colors and a
multi-select scope step, real has two required choices with explicit Other. Real
native cancellation, multi-select/optional/secret/async questions, Plan controls,
tasks and usage are unavailable in this subset. The mock recovery notice is a
later recovery design; real retains its existing persisted-loss notice. Under the
provisional choice not to treat question closure as confirmation ([GEN-20](https://linear.app/gencberke/issue/GEN-20)), the
real answer remains uncertain after normal completion because the provider has
no answer-specific acknowledgement. A mock resolved receipt is not proof that
Codex confirmed delivery. Exact-pixel parity is unavailable across these data,
width and capability differences. Static full/reduced captures do not prove the
complete motion sequence or physical keyboard/focus flow. The final mock reference uses the same combined binary as the real runs.
Independent Sol xhigh review found no unlisted visual difference in the bounded
pass. Physical keyboard/focus and owner acceptance remain open.
