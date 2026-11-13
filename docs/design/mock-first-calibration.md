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
