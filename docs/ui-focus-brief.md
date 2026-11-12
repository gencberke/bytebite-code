# Existing UI hover and keyboard-focus verification

Status: assigned under the owner's overnight reserve authority, 2026-11-12.
Base: accepted durable history `b9901fe`. This closes already recorded U1
verification debt; it does not design a new UI or close broader U2.

## Goal and ownership

Verify the existing interactive composites in the running native fixture gallery,
then correct only reproduced defects whose expected behavior is already settled
by the style guide, existing primitive or semantic control. Read AGENTS/status,
`design/STYLEGUIDE.md`, `design/ui-backlog.md`, `workflows/ui-composite.md`, and
only the matching reference findings needed for a specific ambiguity.

Continue in the same implementation chat/model/effort. You are not alone in the
checkout; do not revert other work. Keep the current branch; coordination will
not switch it. No additional agent/chat. Coordination owns planning/review and
`overnight-2026-11-12.md`; implementation owns this bounded package:

- Session row/card/menu and their direct shared session-list presentation pieces.
- Timeline disclosure rows and copy controls, plus their existing fixtures.
- Session-search palette/panel and status-bar controls, plus their fixtures.
- Only directly needed primitive fixes where a demonstrated shared defect lives;
  explain the affected callers. Existing tokens only; no theme/token redesign.
- Native fixture harness/routing and directly needed test command plumbing.
- This brief, the exact closed/residual backlog row, and relevant testing/status
  notes. Coordinate before editing other shared docs.

Engine/provider/storage/contracts/native production host behavior is out of scope.
No search engine wiring, project CRUD, settings behavior, keep-awake capability,
editor integration, new shortcuts, provider calls, appearance redesign or broad
formatting. A new behavior/design decision is a blocker for that item, not a
reason to expand the package. Continue independent cases if one is blocked.

## Evidence matrix

Use the existing bundled `fixtures.html?file=...&theme=...&motion=...` through
native WebDriver and the same-byte staging runner. Vite already bundles the
fixture gallery. Navigate back to the app for ordinary cleanup where useful;
no new .app identity or OS permission changes. Every test store is isolated.

| Case | Existing behavior to verify |
| --- | --- |
| F1 session row/card | Pointer hover, keyboard-reachable selection control and visible focus; selected/unselected styling remains distinguishable. Check existing child disclosure separately so nested actions do not accidentally select a parent. |
| F2 timeline disclosure | Hover and visible keyboard focus, keyboard open/close, expanded state and focus retention; no lost focus when content collapses. |
| F3 copy controls | Hover/focus visibility and accessible label for existing message/code copy buttons. Exercise supported existing keyboard activation and confirmation without expanding clipboard permissions. |
| F4 menu | Existing menu trigger/open state, keyboard navigation, Esc dismissal and focus return to the trigger; nested rename/delete interactions only to the extent already defined in fixtures. Never execute destructive real-data actions. |
| F5 search palette | Existing fixture open/input/result keyboard navigation and dismissal/focus return. This proves component interaction with fixture results, not real search or a new app shortcut. |
| F6 status segments | Hover/focus on existing status controls, keyboard opening and Esc/return focus for their existing menus/popovers. Do not implement underlying keep-awake/resource functionality. |

Inspect each surface in light and dark at a fixed viewport; animated surfaces
also in full/reduced motion. Use a representative matrix, not every permutation
of every fixture. Saved screenshots must show the actual hovered/focused target,
with a small case/action record linking fixture URL, target, observed state and
image. Real WebDriver pointer/keyboard actions establish behavior; DOM/computed
style reads may explain it. Do not manufacture focus/hover by injecting classes
or calling element.focus and count that as keyboard acceptance.

A displayed result must be actually visible. Include collapsed/expanded or
menu open/closed checks where applicable; source-text assertions and style-class
snapshots are not evidence. Inspect the screenshots yourself before delivery.
For a fix, preserve a concrete before failure and after result; add a small
behavior regression only when it protects that defect. Reuse existing fixtures
and runner rather than introducing a general visual-test framework/dependency.

## Checks and delivery

Take a fresh separate baseline under `artifacts/review/ui-focus/`, preserving all
earlier evidence. Record changed files, final source/build hashes, commands and
case outcomes. Native setup/tool gaps remain unverified. Do not re-run live Codex.
Run `pnpm --dir apps/desktop check`, touched-path format/lint and the native fixture
cases; run one final root `pnpm check` if production UI or shared runner changed.
No repeated broad tests after passing without a new change or concrete concern.

Remove the backlog's hover/focus debt only for surfaces actually covered; keep
residuals explicit. Do not mark all U2 or every U1 surface verified. No new visual
choice is approved on the absent owner's behalf; preserve screenshots for morning
owner inspection, while coordination independently reviews the agreed behavior.

Send one compact delivery or actionable blocker message to coordination chat
`01a1cbfa-54fd-7ec0-a943-b6922128f7c1`, host `local`; two-way communication is
owner-authorized. Freeze sources for review. Coordination alone stages/commits
accepted packages. No push/PR, extra agent, feature expansion or subsequent package.
Overnight cutoff is 08:00 Istanbul; no new package after 07:15. If acceptance cannot
finish in time, preserve exact verified/unverified status and the reviewable diff.
