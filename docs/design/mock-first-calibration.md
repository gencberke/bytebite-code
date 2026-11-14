# Mock-first pilot calibration

Status: R1 comparison, 2026-11-14; pending owner acceptance. Existing fixtures
are unchanged. The [journey board](../journeys.md#r1-structure-and-pilot-evidence)
owns behavior evidence and build identities. PC-01 remains provisional.

All captures use native WebKit at 1280 × 850 CSS pixels, light/dark, reduced
motion. Native screenshots include the host chrome strip. The completion owner
opened the launch, work, approval and settled captures; a separate review is
recorded below. Same composites/mappers are used in both entries.

| Shared state | Mock | Real scripted peer |
| --- | --- | --- |
| Ready launch | [Light](../../artifacts/native/2026-11-13T23-42-31.244Z/mock/pilot/launch-light.png), [dark](../../artifacts/native/2026-11-13T23-42-31.244Z/mock/pilot/launch-dark.png) | [Light](../../artifacts/native/2026-11-13T23-37-11.766Z/ui-parity/main/launch-folder-light.png), [dark](../../artifacts/native/2026-11-13T23-37-11.766Z/ui-parity/main/launch-folder-dark.png) |
| Working | [Light](../../artifacts/native/2026-11-13T23-42-31.244Z/mock/pilot/working-light.png), [dark](../../artifacts/native/2026-11-13T23-42-31.244Z/mock/pilot/working-dark.png) | [Light](../../artifacts/native/2026-11-13T23-37-11.766Z/ui-parity/main/working-light.png), [dark](../../artifacts/native/2026-11-13T23-37-11.766Z/ui-parity/main/working-dark.png) |
| Approval | [Light](../../artifacts/native/2026-11-13T23-42-31.244Z/mock/pilot/approval-light.png), [dark](../../artifacts/native/2026-11-13T23-42-31.244Z/mock/pilot/approval-dark.png) | [Light](../../artifacts/native/2026-11-13T23-37-42.944Z/ui-parity/approval/approval-pending-light.png), [dark](../../artifacts/native/2026-11-13T23-37-42.944Z/ui-parity/approval/approval-pending-dark.png) |
| Answer submitting | [Light](../../artifacts/native/2026-11-13T23-42-31.244Z/mock/pilot/answer-submitting-light.png), [dark](../../artifacts/native/2026-11-13T23-42-31.244Z/mock/pilot/answer-submitting-dark.png) | [Light](../../artifacts/native/2026-11-13T23-37-42.944Z/ui-parity/approval/approval-submitted-light.png), [dark](../../artifacts/native/2026-11-13T23-37-42.944Z/ui-parity/approval/approval-submitted-dark.png) |
| Settled receipt | [Light](../../artifacts/native/2026-11-13T23-42-31.244Z/mock/pilot/settled-light.png), [dark](../../artifacts/native/2026-11-13T23-42-31.244Z/mock/pilot/settled-dark.png) | [Light](../../artifacts/native/2026-11-13T23-37-42.944Z/ui-parity/approval/approval-receipt-expanded-light.png), [dark](../../artifacts/native/2026-11-13T23-37-42.944Z/ui-parity/approval/approval-receipt-expanded-dark.png) |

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
for R1; R2 gaps will be separately listed as pending designs.

## J03/J05 breadth comparison

Pending design, 2026-11-14. Native run `2026-11-13T23-56-51.013Z`, binary
`2d51ed552778ee7144457b8c8db72e14c391a46bac48cf9fdcabc4401c2e643e`.
The coordinator inspected question drafts, sidebar state and finalizing captures;
independent Sol xhigh review inspected all eight named states in both themes.
No actionable layout/anatomy/typography finding remains.

| State | Connected mock | Fixture comparison |
| --- | --- | --- |
| Restored multiple choice | [Light](../../artifacts/native/2026-11-13T23-56-51.013Z/mock/conversation/question-draft-restored-light.png), [dark](../../artifacts/native/2026-11-13T23-56-51.013Z/mock/conversation/question-draft-restored-dark.png) | [Existing question fixture](../../artifacts/native/2026-11-13T23-56-51.013Z/mock/conversation/fixture-twoQuestionsOnSecond-dark.png) |
| Answer submitting | [Light](../../artifacts/native/2026-11-13T23-56-51.013Z/mock/conversation/question-submitting-light.png), [dark](../../artifacts/native/2026-11-13T23-56-51.013Z/mock/conversation/question-submitting-dark.png) | [Existing sending fixture](../../artifacts/native/2026-11-13T23-56-51.013Z/mock/conversation/fixture-sending-dark.png) |
| Finalizing plan/tasks | [Light](../../artifacts/native/2026-11-13T23-56-51.013Z/mock/conversation/finalizing-light.png), [dark](../../artifacts/native/2026-11-13T23-56-51.013Z/mock/conversation/finalizing-dark.png) | [New pending fixture](../../artifacts/native/2026-11-13T23-56-51.013Z/mock/conversation/fixture-finalizing-light.png) |
| Cancelled and failed / unknown usage | [Light](../../artifacts/native/2026-11-13T23-56-51.013Z/mock/conversation/cancelled-and-failed-light.png), [dark](../../artifacts/native/2026-11-13T23-56-51.013Z/mock/conversation/cancelled-and-failed-dark.png) | [New pending fixture](../../artifacts/native/2026-11-13T23-56-51.013Z/mock/conversation/fixture-usageUnavailable-dark.png) |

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
J02 states in both themes on the preceding `00:23:54.111Z` captures with no
open visual finding. The final source keeps dialog titles current during delayed
title generation and adds workspace/title fixture exports; existing fixtures are
unchanged.

| State | Connected mock | Pending reference |
| --- | --- | --- |
| Existing Project conflicts | [Light](../../artifacts/native/2026-11-14T00-25-42.275Z/mock/projects/existing-project-conflict-light.png), [dark](../../artifacts/native/2026-11-14T00-25-42.275Z/mock/projects/existing-project-conflict-dark.png) | [Conflict fixture](../../artifacts/native/2026-11-14T00-25-42.275Z/mock/projects/fixture-conflicts-dark.png) |
| Moving | [Light](../../artifacts/native/2026-11-14T00-25-42.275Z/mock/projects/moving-light.png), [dark](../../artifacts/native/2026-11-14T00-25-42.275Z/mock/projects/moving-dark.png) | [Moving fixture](../../artifacts/native/2026-11-14T00-25-42.275Z/mock/projects/fixture-moving-light.png) |
| Unsupported continuation | [Light](../../artifacts/native/2026-11-14T00-25-42.275Z/mock/projects/move-unsupported-light.png), [dark](../../artifacts/native/2026-11-14T00-25-42.275Z/mock/projects/move-unsupported-dark.png) | [Unsupported fixture](../../artifacts/native/2026-11-14T00-25-42.275Z/mock/projects/fixture-unsupported-dark.png) |
| Title fallback | [Light](../../artifacts/native/2026-11-14T00-25-42.275Z/mock/projects/title-fallback-light.png), [dark](../../artifacts/native/2026-11-14T00-25-42.275Z/mock/projects/title-fallback-dark.png) | [Title fixture](../../artifacts/native/2026-11-14T00-25-42.275Z/mock/projects/fixture-title-unavailable-light.png) |

The new `project-adoption` dialog and `workspace-session` notices are pending.
The dialog uses existing dialog/button/input tokens and explicit per-file choices;
managed launch reuses ProjectPicker with source-specific copy. No clipping or
anatomy defect was observed at 1280 × 850. Different sample paths and fixture
focus rings are expected. Capture now drains descendant finite theme transitions
as well as initial animations; the earlier dark button artifact is resolved.
Narrow windows, long file lists, motion sequences and physical pointer/select
behavior remain unverified. PC-03/PC-04 await owner review. Nothing here establishes
real files, actual generated titles, cross-root provider continuation or approval.
