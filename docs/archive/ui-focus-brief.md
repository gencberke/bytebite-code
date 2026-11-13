> Historical record, archived 2026-11-13. Original location: `docs/ui-focus-brief.md`.
> The body preserves the assignment/observations from that time, including superseded
> statuses and original-context source/artifact paths. It grants no current execution,
> commit, messaging or model-call authority. Current successors and finding dispositions:
> [archive index](README.md), [current status](../status.md), [open work](../backlog.md).

# Existing UI hover and keyboard-focus verification

Status: bounded palette focus-return fix and fixture diagnostics accepted after
coordination review (2026-11-12), checkpointed in `7665f69`. Physical hover and
keyboard acceptance remain unverified; the backlog is open. Assignment/delivery
sections below are historical; the final coordination section records acceptance.
Base: accepted durable history `b9901fe`, with assignment at `3717127`. This
targets already recorded U1 verification debt; it does not design a new UI or close broader U2.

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

## Implementation delivery, 2026-11-12

The controlled search palette had no `DialogTrigger`, so dismissal lost the
previously focused opener. `SessionSearchPalette` now captures that element on
open and restores it on close if it is still connected. The native F5 regression
failed before this fix on Escape focus return in both themes
(`artifacts/native/2026-11-12T02-20-08.434Z/`). After the fix it checks input
autofocus, sample query entry, ArrowDown result handling, Escape focus return and
result activation/return. These are component-event checks in the actual WebView,
not physical-keyboard acceptance.

The fixture gallery accepts an optional `state` query parameter to isolate an
existing named export: otherwise default-open dialogs/popovers in sibling states
interfere with interaction. Row/card fixtures share a local interaction demo that
records selection and child-disclosure counts. This adds no production behavior.
`tests/native/ui-focus.mjs` reuses the existing isolated native runner; it does
not call providers, inject focus/classes, change primitives or introduce a visual
test framework. Direct DOM reads resolve selector paths because this embedded
driver does not deserialize WebDriver element arguments into DOM elements.

| Case | Independent component/rendering observations | Still unverified |
| --- | --- | --- |
| F1 | Selected/unselected row/card, synthetic selection and child disclosure; child action does not select its parent. | Actual pointer hover, Tab reachability and keyboard activation/focus appearance. |
| F2 | Reasoning/tool disclosure expands/collapses under synthetic click; focused control survives collapse. Light/dark, full/reduced motion. | Physical hover and keyboard opening/closing. |
| F3 | Existing accessible labels; actual clipboard write promise resolves and the reply button visibly confirms Copied in both themes. | Physical hover revealing copy controls, Tab reachability and keyboard activation; language-free code copy remains unreached by those inputs. |
| F4 | Existing More dropdown handles synthetic ArrowDown/Escape and returns focus. Fixture rename commit/cancel and delete-dialog Cancel are exercised. No delete is executed. | Session context-menu browser default action and all physical keyboard/pointer criteria. |
| F5 | Reproduced focus-loss defect corrected; fixture query, active result, Escape and result activation restore opener focus. | Physical keyboard/Tab acceptance and any real search/backend behavior. |
| F6 | Existing settings/resource/keep-awake controls render; resource popover and keep-awake menu open, synthetic Escape returns focus; full/reduced motion inspected. | Physical hover/keyboard; underlying keep-awake/resource capabilities remain outside scope. |

### Input prerequisite and bounded investigation

Installed `tauri-plugin-wdio-webdriver` 1.5.1 synthesizes DOM keyboard/pointer
events. Its keyboard default-action path does not implement Tab traversal or
ordinary button Enter/Space activation; pointer movement does not move the native
cursor or establish CSS `:hover`. Right-button events do not produce the browser's
context-menu default action. Its click endpoint also focuses the clicked element,
so that focus is not evidence of keyboard modality. Installed primary-source paths,
hashes and native observations are in
`artifacts/review/ui-focus/input-limitations.json`. No driver modification was made.

Coordination authorized one bounded Codex Computer Use attempt against the
already staged host. CUA inventory did not expose it and `getApp` rejected the
bare executable as an invalid app; no physical input was sent. The attempt and
cleanup are recorded in `artifacts/review/ui-focus/physical-input-probe/`.
No Orca, new `.app` identity, OS permission/security change or notification control
was used. Repeating synthetic Tab/pointer attempts cannot resolve this prerequisite;
the residual requires an accessible existing native window/input surface.

### Checks, identities and review evidence

- `pnpm --dir apps/desktop check` passed; touched-path formatting and lint passed.
- Final root `pnpm check`: all eight gates passed at
  `artifacts/check/2026-11-12T02-33-54.638Z/`, including 26 A/C/H native variants
  at `artifacts/native/2026-11-12T02-34-37.851Z/`. No live model call was made.
- Final `pnpm test:native --built --ui-focus`: 16/16 independent component checks
  passed, but all 16 full-input variants remain `unverified`; command exits 1.
  Evidence: `artifacts/native/2026-11-12T02-43-12.653Z/`. After the root check,
  test-only refinements added sample-query coverage, stable copy-target observation
  and finite-animation capture waits. They are included in this final UI run; their
  touched lint/format checks passed.
- Both native runs used host SHA-256
  `eaea4204972da899393fa4f98541554b99931da08a0882ae9cc33b32bcbdded1`.
  Outer window 1280×850; CSS viewport 1280×818, DPR 2. Every UI case records
  empty provider traffic, verified cleanup and no owned process left running.
- All 130 screenshots have fixture URL, target HTML, observed state and a qualified
  action caption. The browsable index is
  `artifacts/review/ui-focus/screenshots.html`; `inspection.json` lists all-image
  contact-sheet inspection and the representative full-size images inspected. No absent-owner visual approval
  is inferred from those observations.
- Fresh 284-file baseline, final source manifest/patch, ownership exclusions and
  verification receipt are under `artifacts/review/ui-focus/`. Engine, provider,
  storage, generated contracts and production native-host sources are unchanged.
  Coordination's concurrent overnight-plan edit is excluded from this delivery.

Sources are frozen for coordination review. No staging, commit, push or PR was
performed by implementation. This partial delivery fixes one demonstrated defect;
it does not close F1–F6 physical-input acceptance, U1 hover/focus debt or broader U2.

## Coordination review and safe stop

Accepted the bounded focus-return correction and diagnostic infrastructure after
source/evidence review, not the full hover/keyboard acceptance. All 286 source
hashes match; the native red/green F5 lifecycle, final same-build component
results and error/exit-status separation were inspected. Installed Radix and
driver sources support the root cause and input limitation. Representative
actual screenshots were inspected. Review record:
`artifacts/review/ui-focus-coordination/review.md`. No remaining code finding in
this bounded patch; physical-input and absent-owner visual checks remain open.

No more overnight implementation package is assigned. The usable native input
prerequisite must be resolved before closing this debt. The next engine proposal
is subsequent messages plus Codex resume, with provider-history behavior agreed
first. These require follow-up planning, not automatic expansion of this run.
