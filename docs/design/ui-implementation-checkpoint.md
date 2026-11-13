# UI implementation checkpoint

Status: implemented and verified alignment pass; owner visual review is pending. Requested on 2026-11-13, after accepted Group 2.
Baseline: `6fe747e`. Functional acceptance is not visual parity.

This document owns app/design parity. `ui-backlog.md` owns remaining UI work;
`engine-needs.md` owns missing engine capabilities. Future alignment passes run
when the owner schedules them after engine batches (`../working-agreement.md`).

## Delivered boundary

Existing Codex launch/continuation, Project/Session organization, timeline,
approvals and failure/recovery presentation use the approved composites and
`STYLEGUIDE.md` / `../reference/orca-screens.md`. Engine behavior and generated
contracts are unchanged. A fixture control is not an implemented capability.

| Working surface/state | Design reference | Applied alignment | Evidence/status |
| --- | --- | --- | --- |
| New Session, ready | `new-session/new-session.fixture.tsx`; owner answer 8 | Centered launch choices and composer. Workspace/CLI diagnostics moved into a collapsed Connection details disclosure; setup errors remain visible and actionable. | Native launch light/dark/full/reduced captures; C1 setup and retry. |
| Draft model/effort | Composer two-step ModelOptionsPicker | Real provider catalog in the composer pill, model search then effort panel. Same-model inspection preserves effort; configuration ordering fences and mounted effort input preserve sequential changes. | Native live discovery and physical effort changes passed; final native focus-transition check passed (`final-focus-fixed/`). |
| Saved Session model/effort | Composer picker; frozen configuration in current Session spec | Same pill shows recorded model/effort and explains that this Session's configuration is fixed. | Physical open/Escape checked; continuation gates retained. |
| Shell/titlebar/status | AppShell and StatusBar | Icon More actions contains real Session actions and Quit Sphyrna; status shows the actual working count. Technical boilerplate removed. | Native connected captures and quit cleanup. |
| Project/Session sidebar | ProjectGroup, SessionRow, SidebarNavButton | Fixed New session navigation above the scrolling list, Projects section, aligned title indentation, relative activity times, actions revealed on hover/focus/open menu. | PJ1–PJ6 and migration/rollback passed in the final combined run. Physical row hover, Tab/Return menu activation, right-click and Escape focus return observed. |
| Working/settled Turn | SessionTurn, ToolRun, ToolLine | Work and interim replies fold separately from the final answer. Adjacent tools group under a disclosure. Requests/notices and uncertain/failed work remain visible; per-Item fragment subscriptions retained. | C1 regression red on baseline, green on candidate. Physical Space folds work without hiding final answer. |
| Approval and receipt | ApprovalCard, AwaitingRequestRow, RequestReceipt | Live dock and awaiting row use existing designs. Receipt no longer renders an empty time separator. Native provider options/meaning retained. | One Luna/medium protected-path Turn: Tab/Enter Allow once; absent effect before, exact file after, receipt observed. |
| Setup/version/storage/recovery errors | LaunchConnection, TonedNotice, agreed failure specs | Routine setup is compact; actionable setup errors and persistent recovery/version/storage notices retained. | C1 fixtures/retries passed; version, storage and recovery scenarios passed in the combined run. |
| Narrow/theme/motion | Tokens and existing composites | The settled conversation was inspected at 760 px; long output wraps and timeline scrolls independently of composer. Narrow approval/other states are not claimed from this capture. | Connected 1280×850 and 760×700 captures, light/dark × full/reduced. Owner review pending. |

“Applied” means connected product code, not approval of every pixel by the owner.
The sections below make remaining differences explicit.

## Intentional capability limits

- Codex is the only implemented provider. Its launch control is fixed; no fake
  provider choice, account management or settings shortcut is shown.
- The current Session spec freezes model/effort after the first Turn. Draft
  configuration works; in-Session switching remains a later engine package.
- Project/folder selection works. Git status and worktree choices are absent;
  the app does not infer “not a Git repository” from missing engine data.
- Search/Activity, archive/fork, attachments, queue/steer, general permission
  modes, usage/context, settings and native material remain fixture-only or
  unimplemented. They are not counted as app parity.
- Provider-reported file changes are visible, but the complete Turn diff/revert
  product flow is not implemented. File/editor opening remains later work.
- Approval close/Escape is not invented as a response: the native provider's
  actual options remain authoritative, including Cancel turn when provided.

## Verification and remaining gaps

Evidence is under repository-relative `artifacts/` paths (local, not committed):

- Baseline: `artifacts/native/2026-11-13T07-33-47.995Z/`.
- Genuine folding regression: `artifacts/ui-alignment/red-folding/` and
  `red-folding.log`; baseline binaries/hashes in `baseline-bin/manifest.json`.
  The old app exposes failed work despite its collapsed Turn bar. Candidate C1
  passes at `artifacts/native/2026-11-13T08-04-08.150Z/`.
- Live/appearance/input: `artifacts/ui-alignment/visual/UI-L2/`, its `result.json`,
  trace and `../staging.json`; physical observations in
  `artifacts/ui-alignment/physical-observations.md`. One gpt-6-luna / medium Turn.
  This candidate precedes the final model-transition focus/order corrections;
  final-build passive discovery/focus evidence is recorded separately below.
- Initial diagnostic attempts are retained: `red/` timed out before setup gates
  were released (not a regression red); first C1 at
  `artifacts/native/2026-11-13T08-01-45.206Z/` used an obsolete first-tool-group
  assertion (harness corrected); the first aggregate at
  `artifacts/check/2026-11-13T08-15-48.149Z/` caught a prefer-const lint error,
  corrected before the final aggregate. The next aggregate
  (`artifacts/check/2026-11-13T08-16-45.779Z/`) passed A/C/H, then found the old
  DOM/persisted Item-order comparison. Sorting only the DOM membership assertion
  retains the independent exact persisted-order check. The focused foundation
  retry (`artifacts/native/2026-11-13T08-20-05.726Z/`) then found the New session
  selector included its new shortcut label. Scoped navigation selectors corrected
  it; N4 passed at `artifacts/native/2026-11-13T08-21-10.667Z/`.
  The next combined run (`artifacts/native/2026-11-13T08-25-40.071Z/`) passed
  all 41 A/C/H/N/T variants, then found the equivalent old DOM-order assertion
  in Project migration. Its membership comparison was corrected too; exact
  persisted migration/history comparisons remain unchanged.
- Final physical model navigation: `artifacts/ui-alignment/final-focus-fixed/`
  passes Search → focused effort slider → model Search → same-model effort
  preservation → Escape focus return, using installed Codex discovery with zero
  Turns. `final-visual/UI-focus/result.json` retains the failed initial focus
  attempt; deferred thumb focus corrected it. Targeted fixture states are captured
  in the final focus run in both themes and motion settings.
- Strict source review found and rechecked grouped streaming, model/effort
  ordering/preservation, focus transitions and uncertain-result wording. No
  residual correctness finding. Source review does not replace native evidence.

The old broad F1–F6 physical-input debt is **not** closed by this pass. The working
Session row's Tab/Return menu activation and Escape return passed in
`artifacts/ui-alignment/row-focus/` on the final aggregate binary. AX represents
its nested trigger as the outer row; the follow-up confirms actual activation
rather than treating that representation as a keyboard failure. Palette, all
fixture-only hover states, native window drag, sidebar width persistence and
broader U2 coverage remain in `ui-backlog.md`.

Final combined gate: `SPHYRNA_MANUAL_PICKER=1 pnpm check` passed at
`artifacts/check/2026-11-13T08-29-35.568Z/`; all **49** native variants passed at
`artifacts/native/2026-11-13T08-30-21.845Z/`, including **eight actual NSOpenPanel
selections**. Host SHA-256:
`6fd4788870d5552eaaf967d52e2982b830722ba9269c7b07fa49ec256c76bb55`.
The live Turn, corrected focus check and final aggregate are separately hashed
runs; their staging manifests preserve that distinction. Raw-token audit and
`git diff --check` passed. No new engine behavior, dependency or copied reference
source; no live Turn beyond the one bounded approval run.

Owner review: inspect the native launch, settled/expanded Turn, approval and
Project sidebar screenshots. No new product decision is needed to use the
implemented flows; owner visual acceptance is still pending.

## Visual review entry points

- [Native launch, light](../../artifacts/ui-alignment/visual/UI-L2/launch-light-full.png)
- [Native settled Turn, dark](../../artifacts/ui-alignment/visual/UI-L2/settled-dark-reduced.png)
- [Native live approval, light](../../artifacts/ui-alignment/visual/UI-L2/approval-light-reduced.png)
- [Final Project sidebar and expanded work](../../artifacts/native/2026-11-13T08-30-21.845Z/projects/PJ2/completed.png)
- [Composer effort reference in the native gallery](../../artifacts/ui-alignment/final-focus-fixed/UI-focus/fixture-codexSessionEffortPanel-light-reduced.png)
- [Project controls reference in the native gallery](../../artifacts/ui-alignment/final-focus-fixed/UI-focus/fixture-projectGroupControls-dark-reduced.png)

Gallery references include future capabilities; compare only the supported
boundary above. Motion/theme attributes were set for each capture; the gallery's
own toolbar label can retain its URL's initial value.
