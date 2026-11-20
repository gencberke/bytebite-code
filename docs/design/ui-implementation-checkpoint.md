# UI implementation checkpoint

This page records, per surface and state, the fixture revision the real app is
compared with and where that stands: not compared, compared, or accepted by the
owner. From 2026-11-20 (D-49) the account of a comparison (captures, checks,
what was seen) goes in the Linear issue's result, not here; the dated accounts
below are history and no model for new entries.
The [parity workflow](../workflows/ui-parity.md) defines the comparison;
[separate tracks](../workflows/journey.md#design-and-engine-on-separate-tracks)
says when a feature may close. Open work is in Linear.

**Current working revision (2026-11-20):** every surface of the real app is
compared with the fixtures as merged into `main` in `e2ce4c6`: the redesign the
owner approved in [D-53](../decisions.md#d-53-capys-frame-and-a-tone-based-design-system)
([Capy appearance study](capy-appearance-study.md), [style guide](STYLEGUIDE.md),
[surfaces](surfaces.md)). The owner accepted the native fixture/app pairs and
their listed differences on 2026-11-20, which pins this revision as the
approved baseline ([GEN-130](https://linear.app/gencberke/issue/GEN-130), with
the GEN-30 checklist). A later visible change is compared with it and needs its
own acceptance. Existing accepted states retain their baseline. The surface table and the
[mock-first register](mock-first-baseline.md) below describe earlier builds.

For New session, D-55's current revision uses
`new-session/new-session` for the Project and folder launches and
`new-session/launch-connection` for checking and setup errors. The open
Connection details states and their pairs are retired under
[GEN-140](https://linear.app/gencberke/issue/GEN-140).

**States built with the M1 connections:** `new-session/new-session:managedPickerOpen`,
`new-session/launch-connection:managedDetailsOpen` and
`session-list/workspace-session:managed` ([GEN-18](https://linear.app/gencberke/issue/GEN-18));
`session-requests/approval-card:mcpConnector` ([GEN-131](https://linear.app/gencberke/issue/GEN-131));
`session-requests/approval-card:claudeMcpConnector` is provisional ([GEN-138](https://linear.app/gencberke/issue/GEN-138));
`session-timeline/plans-and-notices:providerProcessFailure` ([GEN-133](https://linear.app/gencberke/issue/GEN-133));
`session-timeline/tool-run:externalToolsRunning` and `externalToolsSettled`
([GEN-134](https://linear.app/gencberke/issue/GEN-134)); `composer/work-control:applied`
and `rejected` ([GEN-19](https://linear.app/gencberke/issue/GEN-19)). Whether each is
accepted is on its issue.

**GEN-130 comparison (2026-11-20):** `e3ae7b6` identifies the assembled app
compared against the `e2ce4c6` redesign. The pairs and accepted differences are
on [GEN-130](https://linear.app/gencberke/issue/GEN-130). The provider update and
version states use `status-bar/status-bar`, `settings/provider-management` and
`composer/composer` ([GEN-137](https://linear.app/gencberke/issue/GEN-137)).
D-55's references include the tab actions menu
(`session-tabs/session-tab-strip:tabActionsMenuOpen`), signed-out setup
(`new-session/launch-connection:signedOut`) and idle Codex composer
(`composer/work-modes:codexIdle`). The landing fixture is retired.

**Where the design contract stood (2026-11-15, superseded by the current working revision above):** no fixture revision was
approved as the baseline yet, and no parity pass has been accepted. The owner
rejected the connected sidebar, Session card, composer and conversation flow on
2026-11-13 and asked for a surface-by-surface design walk-through before
approving a revision. That walk-through is [GEN-30](https://linear.app/gencberke/issue/GEN-30). Until a revision is
pinned, comparisons run against a provisional working revision and every result
below stays "Not accepted". No difference has been approved.

**Capy shell revision (2026-11-20, before the GEN-130 comparison):** the shell, sidebar, Session tabs, status
bar, side panel, composer, Turn bar, user bubble, send button, New session and
Settings frame follow the [Capy appearance study](capy-appearance-study.md). The
working revision for those surfaces is the current `components/app-shell/app-shell`,
`components/session-tabs/session-tab-strip`, `components/status-bar/status-bar`
and `components/side-panel/panel-tools` fixtures. That build's status bar had
Settings after the owner removed the working count.

**Tone, type and rhythm revision (2026-11-20, owner-approved direction):** every
surface's fixture changed: boxes became tone steps (`surface-panel`,
`surface-inset`, `surface-card`), text moved to four sizes and two weights, radii
to 8/12/16 px, spacing to 4 px steps; Session rows and Activity cards lost the
branch line, and the hammerhead replaced the New session dot texture. After an
independent design review and its fixes the owner approved these fixtures
(D-53). They reached `main` in `e2ce4c6` and became the baseline after the
GEN-130 comparison.

On 2026-11-15 the owner chose to deliver that walk-through as an acceptance
sub-issue of [GEN-63](https://linear.app/gencberke/issue/GEN-63), together with the
consistent UI system. The shared baseline remains unapproved until that joint
delivery is accepted; linking the issues grants no visual approval.

**UI system pass (2026-11-15, [GEN-63](https://linear.app/gencberke/issue/GEN-63), commit `78654d5`, merged into `main` by `f6c1a15`):** every composite moved onto one control scale, one set of state, focus, motion and surface recipes, and shared primitives ([style guide](STYLEGUIDE.md#controls)). The fixtures' data and states are unchanged; their rendering is not, so each comparison below predates this pass and needs a rerun before it counts. Evidence is `node scripts/ui-capture.mjs` before and after (396 fixture states and mock stages, light and dark, headless Chrome), reviewed as side-by-side sheets; the captures are git-ignored. No native WebKit run and no parity pass was made. Owner acceptance of the whole pass: not given. The owner approved its bolder moves in their fixtures on 2026-11-16 ([decision record](../decisions.md#gen-63-bolder-moves--2026-11-16)).

**The pass's review notes and Motion (2026-11-16, GEN-63 and [GEN-47](https://linear.app/gencberke/issue/GEN-47)):**
- An unavailable provider's label is now as readable as its reason: 5.5:1 in light, 7.9:1 in dark.
- The attachment remove target is 25×24 px and stops at the next tile's edge.
- Dialog Close has its "Close" tooltip. The tooltip stays shut for the dialog's own opening focus and opens on keyboard focus, checked with real keys in headless Chrome.
- Settings → Appearance shows Motion, the Glass composer switch and a note on what Amount and Material apply to. The note and the switch are pending owner acceptance.

Evidence (git-ignored): `artifacts/gen-63-review` (98 before/after fixture states, the dialog keyboard probe, the Appearance note in light and dark). The independent design review found only the target-size slip, which is now fixed. No native capture of these four changes was made during the branch review.

**Main integration (2026-11-16):** the assembled native app and fixture show the
same opaque Transparency controls and note in
[light, app](../../artifacts/native/2026-11-16T07-16-50.178Z/ui-parity/appearance/app-transparency-light.png) /
[fixture](../../artifacts/native/2026-11-16T07-16-50.178Z/ui-parity/appearance/fixture-transparency-light.png)
and [dark, app](../../artifacts/native/2026-11-16T07-16-50.178Z/ui-parity/appearance/app-transparency-dark.png) /
[fixture](../../artifacts/native/2026-11-16T07-16-50.178Z/ui-parity/appearance/fixture-transparency-dark.png).
GPT-6 / Codex independently inspected these states; the fixture has additional
unsupported Settings pages and no save-status row. The note is still provisional
and awaits owner acceptance. Native comparison of the attachment and dialog
fixtures remains open; physical input and motion timing were not established by
the hidden run. See the [journey record](../journeys.md#gen-47-and-gen-63-main-integration--2026-11-16).

New integration compares fixture and native app (decision D-42). Prior mock/real
comparisons below keep their source identities and limits; mock acceptance is
not a development gate. The full earlier evidence is in
[the archived checkpoint](../archive/ui-alignment-2026-11-13.md).

The four stages are distinct: **source change** records code inspection; **runtime behavior verification** observes the changed build running; **visual comparison** compares matching fixture/app captures independently; **owner acceptance** records the owner's decision. An earlier build's evidence cannot establish a later dirty-tree change. A matching visual comparison alone is not owner acceptance.

First parity pass, 2026-11-13, dirty tree on HEAD `eb28811`. Evidence: [`artifacts/native/2026-11-13T15-14-15.580Z/ui-parity`](../../artifacts/native/2026-11-13T15-14-15.580Z/ui-parity/results.json), produced by `pnpm test:native --ui-parity` (scripted Codex peer, native WebKit, 1280x850, light and dark). Each `pairs/<id>-<theme>.png` puts the fixture and the app side by side. On the same tree, the full native suite (`artifacts/native/2026-11-13T15-11-18.408Z`) passed the skeleton, codex, history, foundation and continuation suites, and PJ3, PJ4 and the migration cases. PJ1, PJ2, PJ5 and PJ6 ran their assertions but stay unverified until the real folder chooser is exercised (`SPHYRNA_MANUAL_PICKER=1`). Three independent design reviews (sidebar/chrome, composer/launch, conversation) re-checked the fixes. Artifacts are git-ignored: a later tree needs a rerun.

"Matches" below means the reviewer found no unlisted difference against that fixture. A fixture marked *pending* was added after the owner-reviewed set (apparently `7665f69`; not yet confirmed) and cannot carry approval until the owner approves it.

| Surface / state | Source change | Runtime behavior verification | Visual comparison (pair id) | Owner acceptance |
| --- | --- | --- | --- | --- |
| Sidebar: pinned section, Project groups, Recents, Session rows | Composites only. Owner's [D-37](../decisions.md#d-37-project-groups-recents-approval-options-and-launch-connection): no Project count or chevron, the tile starts at the section label, and projectless Sessions sit under Recents. Row actions overlay the time on hover. Project tile colours are distinct. Model labels come from the catalog. | Verified (main case; PJ2 asserts the Recents placement). | `sidebar-full`, `sidebar-working` against the D-37-updated `projectView`. The connected second line shows the latest Turn preview beside the model and provider mark. Search, branch and child count are absent (unsupported). | Not accepted. The Project count question was settled by D-37. |
| Collapsed Project group, Project bar | Clicking the Project bar folds the group (D-37). It has `aria-expanded`/`aria-controls`, hover and open-menu backgrounds, and gets focus back after a rename. | Folding verified. Focus after rename was not exercised natively. | `sidebar-collapsed-group` against pending `projectGroupFolded`. With no chevron, only the missing rows show that a group is folded (owner's choice). The rename field shifts the name about 7 px. | Not accepted. |
| Session row menu, Remove Project dialog | `SessionMenuButton` and `RemoveProjectDialog` composites. Project menu has icons and a separator before Remove. | Verified (open, rename, pin, remove). | `sidebar-row-menu` matches pending `rowActionsMenuOpen`. The keyboard-opened menu highlights "Rename" (capture method). Project menu (`main/project-menu-*`) has no fixture. | Not accepted. |
| Status bar | Working-Session count only. | Verified. | `status-bar`: CPU/memory and keep-awake are absent (unsupported). The bar is empty when nothing is working. | Not accepted. |
| Composer in a Session: idle, working, stopping, working draft | `ComposerBlock` reasons in the composite. Typing is allowed while working. Drafts are kept per Session. | Typing while working and per-Session drafts asserted in the main case. A Session switch during a send was not exercised ([GEN-33](https://linear.app/gencberke/issue/GEN-33)). | `composer-idle` matches pending `work-modes:codexIdle`; `composer-working`, `composer-working-draft`, `composer-stopping` match pending `codexSession*`. | Not accepted. |
| Composer that cannot continue | Read-only with an engine reason and a "New session" action. | Not reached in a native case. | Fixture only (pending `codexSessionCannotContinue`). | Not accepted. |
| Model picker | Unchanged. | Verified. | `composer-model-open` matches `modelPickerOpen` in anatomy. Rows have no descriptions because the contract carries none ([engine needs](engine-needs.md)). | Not accepted. |
| Launch: Project, folder, no folder | The picker's empty-folder copy and the no-target reason are in composites. | Verified. | `launch-project` and `launch-folder` match. D-55 removes the collapsed "Connection details" row ([GEN-140](https://linear.app/gencberke/issue/GEN-140)); D-37's choice to keep it is superseded. The no-folder state (`main/launch-first-*`) has no fixture. | Not accepted. |
| Launch: Connection details open (superseded by D-55, removed by GEN-140), untested version | Empty lines are dropped. The version title drops the binary name. | Verified (version case). | `launch-connection` (ready, checked) matches pending `readyDetailsOpen` (D-37). Before approval, the reviewer questions the heavy full-width Check Codex button, raw mode wording, and an editable Workspace field next to the picker. The resolved path stays, because it differs from the typed one under symlinks. `launch-version` matches pending `stateNotices`. | Not accepted. |
| Turn: working, settled folded and expanded, runs open, file changes | Tool-call wording composite. The answer is the last completed reply. Hour times without a leading zero. | Verified. | `turn-working`, `turn-settled-folded`, `turn-settled-expanded`, `turn-runs-open`, `turn-file-changes` match. Token count is absent (no data). | Not accepted. |
| Turn: failed, interrupted | `TurnOutcomeNotice`. Interrupted without an error shows one notice. | Verified (failure and interrupt cases). | Folded `turn-failed-notice` and `turn-interrupted` match pending `turnOutcomes`. The reply streams in as it arrives. After a failure or interruption, the opened Turn keeps the cut-off text, while a relaunch does not show it; the owner chose to keep it ([D-37](../decisions.md#d-37-project-groups-recents-approval-options-and-launch-connection) item 6). | Not accepted. |
| Approval: pending, Details open, sending | Option buttons are labels only; the provider's option explanations are under Details (D-37). | Verified. | `approval-dock` and `window-approval` match the layout and focus ring. `approval-details-open` against pending `optionDescriptionsInDetails`. `approval-submitted` matches `sendingAnswer`, including the ring: the card takes focus back when the chosen option is disabled. With Details open, the raw provider JSON below the option list is cut at the 288 px scrolling body; the owner kept it for now (2026-11-13), to revisit if it causes trouble. | Not accepted. |
| Approval receipt | Receipt keeps the subject and answer. It can say delivery is uncertain. | Subject and answer asserted in the live flow. Not checked after a relaunch ([GEN-33](https://linear.app/gencberke/issue/GEN-33)). | `approval-receipt` matches. The settle time is absent ([engine needs](engine-needs.md)). | Not accepted. |
| Storage, runtime-recovery and action errors | `state-notices.tsx` composites. | Not reached natively. | Fixture only (pending `stateNotices`). | Not accepted. |
| Resync while streaming ([GEN-11](https://linear.app/gencberke/issue/GEN-11)) | Buffered events survive the detail reread. | Not verified. It needs a host hook to force `resyncRequired` ([engine needs](engine-needs.md)). | Not applicable. | Not accepted. |
| Window chrome | Traffic lights, tabs, Session actions on the tab menu, and Quit on ⌘Q and the app menu (D-55). | Verified with the tab menu and app-menu Quit (GEN-19). | `window-settled`, `window-new-session` and `tab-menu`. The overlay title bar reserves the traffic-light inset. | The redesigned baseline is accepted in GEN-130. |
| Narrow window (760 px) | Unchanged. | Captured. | `narrow` is paired with `settledSession` only; there is no approved narrow fixture. | Not accepted. |
| Center header / folder identity | No change. The title-less header stays. | Not applicable. | Open design question for Sessions started without a folder ([GEN-18](https://linear.app/gencberke/issue/GEN-18)). | No new placement approved. |

The Claude file approval uses the provisional `approval-card/fileEdit` baseline
from `c1ababc`. Claude supplies its own target and one-time choices. The
`tool-run/declined` fixture shows the expanded run after a denial. Both states
await owner acceptance in [GEN-112](https://linear.app/gencberke/issue/GEN-112).

The owner's review queue is in Linear ([GEN-30](https://linear.app/gencberke/issue/GEN-30) and the issues assigned to the owner); this checkpoint retains visual evidence. Historical owner decisions pending at this parity pass (the Project count, approval options, the Connection details row and the cut-off reply were settled by D-37):

- the pinned baseline revision: the owner wants a design walk-through first, surface by surface, and then a revision they approve (2026-11-13);
- approving or rejecting each pending fixture;
- Sessions started without a folder ([GEN-18](https://linear.app/gencberke/issue/GEN-18));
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

The real app connects General and Session view settings, queued work, Codex
steering and attachments. Search, Activity view, archive, fork and exact Revert
remain beyond the connected M1 surfaces. The [roadmap](../roadmap.md#remaining-m1-work)
links the issues and [engine needs](engine-needs.md) records the design dependencies.

## Shared-source calibration, first mock-first round (R1)

[Mock/real calibration](mock-first-calibration.md) records the 2026-11-14 pilot captures and their limits. Current progress is tracked in Linear; this is not owner acceptance of the older fixtures.


## History and recovery in the mock

The pending D-38 top-edge cue is now walkable in mock mode; [history and recovery comparison](mock-first-calibration.md#j06-breadth-comparison)
records captures and independent review. This supersedes the earlier “no paging
source/native behavior” statement only for the simulated entry. Real bounded
paging remains unconnected and the replacement design remains pending owner review.

## Default Codex provider Settings, last mock-first round (R5)

The [real/mock comparison](mock-first-calibration.md#j01-real-default-provider-comparison)
records the first connected default-Codex Settings slice on binary
`23750a87970b639c68da05786c7bc9728a5de7b791fb35e41e9edb9fb69cafee`.
Selected native behavior passes and independent review found no unlisted visual
difference. Capture/reference gaps remain explicit; the full launch and providers journey, fixture approval
and owner acceptance are incomplete. This supersedes the earlier fixture-only
settings statement only for the connected default provider page.

## Durable queue controls, last mock-first round (R5)

The [queue comparison](mock-first-calibration.md#j04-real-queue-comparison) records
connected FIFO/delete/Resume, Stop/restart/failure and the corresponding mock
reference on binary `254473743d5a8d20d1f70d282b3ac23fb0373d21d88d82081ffb929002261922`.
The real dock now shows captured queue settings and next model. Real future model,
mode and steering controls remain unavailable. Behavior, visual coverage and owner
acceptance are separate; the full journey for controlling ongoing work remains incomplete.

## Conditional question integration, last mock-first round (R5) — 2026-11-14

The blocking Codex choice/Other subset now uses the shared QuestionCard and
RequestReceipt with real engine identities and saved answers. Source and selected
native verification, R5-J05-R1 red/green evidence, failed attempts and the binary
identity are on the [journey record](../journeys.md#r5-j05-blocking-question-subset).
The [mock/real comparison](mock-first-calibration.md#j05-real-question-comparison)
records inspected required/submitting/draft/narrow and cancelled/expired/uncertain
states, capability differences and missing exact/physical-motion evidence.
Fixtures remain unchanged; the provisional visual baseline ([GEN-30](https://linear.app/gencberke/issue/GEN-30)), the provisional
question-closure choice ([GEN-20](https://linear.app/gencberke/issue/GEN-20)) and owner acceptance are pending.

## History selection depth in the mock — 2026-11-14

The mock now opens the latest three Turns after reselecting a Session and ignores
older reads from a prior selection. Existing composites and fixtures are unchanged.
The [journey record](../journeys.md#r5-j06-paging-integration-in-progress) records the red/green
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

## First assembled history and work (A2) — 2026-11-14

Engine/UI preparation is now assembled in the authoritative checkout. The
[journey record](../journeys.md#a2-first-assembled-native-history-and-message-flow) records
source identity, selected native passes and exact light/dark fixture/app paths
on binary 767a96f41b74501b857aa0caa4c3fc80adce0562624509ae2bdfc646904b8ba3.

Independent read-only comparison by /root/a2_visual_comparison opened the actual
working/settled Turn, composer, stopping, expanded calls and 760px captures.
After correcting test capture readiness, fresh tool-open and follow-up pairs
showed no consequential introduced clipping/overlap. Call grouping/counts,
exit-code/duration/usage availability, queue Send + separate Stop and dock
current/next settings remain listed content/capability differences from older
fixture samples. They are not exact pixel/content parity or approved exceptions.

The new history-content loading/retry fixtures were inspected in both themes;
matching native retry and two-theme loading transitions remain unavailable.
Native top-edge loading/retry, full-motion/physical wheel/hover/focus, the full
paging matrix, approval of the provisional visual baseline ([GEN-30](https://linear.app/gencberke/issue/GEN-30)) and references,
and owner acceptance remain open. This step closes only its selected first native
flow and scoped comparison, not the full history and recovery journey.

## Scroll library viewport candidate (A3) — 2026-11-14

The [assembled before/candidate/restored comparison](../journeys.md#a3-assistant-ui-comparison-and-diff-candidate)
records matched light/dark states and exact source/build identities. Independent
/root/a3_visual_comparison opened the actual images: the candidate adds Jump to
latest at 40 px from the end, with no other introduced anatomy/clipping difference
observed in the selected states. It was rejected and current product bytes were
restored. This is experiment comparison, not fixture/owner approval. Full-motion
captures prove appearance only; existing paging, physical-input, motion timing,
loading/retry and acceptance gaps stay open.

## Pierre file cards and quieter composer (A3) — 2026-11-14

The [journey record](../journeys.md#a3-pierre-provider-card-trial-and-composer-cleanup)
records the current source/build, matched before/final light/dark/narrow card
captures, large/Unicode/unavailable states and D-43's intentional text removal.
Independent /root/a3_visual_comparison opened the actual images and rechecked
fixed padding, repeated alpha backgrounds, scrollbar space and separator gaps.
No remaining introduced clipping/overlap/color/spacing difference was observed
in the selected final states. Meaningful controls, status and drafts remain.
Native unavailable anatomy matches the pending fileChangeUnavailable fixture;
large/Unicode states have no approved before pair. This is scoped experiment
comparison, not owner/fixture acceptance or full performance/physical-input proof.

## Current uncommitted Changes (A3) — 2026-11-14

The [journey record](../journeys.md#a3-current-uncommitted-workspace-changes) records the
connected real query/panel on binary `c1da6ad5`, same-binary workspace and adjacent
provider-card native cases, and pending workspace-changes fixtures. Read-only
/root/a3_visual_comparison opened actual folded/staged/limits/clean/no-Git/
folder-unavailable and narrow Unicode images in light/dark. No introduced
clipping/overlap/alignment/color/spacing issue was reported in those states.

[Light pair](../../artifacts/recovery/2026-11-14-workspace-changes/staged-pair-light.png)
and [dark pair](../../artifacts/recovery/2026-11-14-workspace-changes/staged-pair-dark.png)
show pending fixture beside the real Git panel. Copy confirmation/focus and
frame-height differences are expected observed states. Approved historical
Turn/checkpoint fixtures are preserved. New fixture/owner approval, loading
timing, conflict/partial-list native images and physical input/motion are open.
The readable narrow capture uses the existing Hide sidebar action; it does not
pass automatic shared-shell responsiveness with both sidebars open.

The pending `workspace-changes/trackedTypeChange` fixture uses the existing
Changes row for a tracked file replaced by a symlink. Both patch sections are
visible in the expanded row. Owner acceptance is tracked in
[GEN-96](https://linear.app/gencberke/issue/GEN-96).

## Ordinary-message prepend anchor, history foundation (A4) — 2026-11-14

The [history foundation record](../journeys.md#a4-older-message-reading-position) pins source,
the 88→61.75 px baseline failure, 88→88.75 px correction, actual delayed body/
reader-movement assertions and matching native captures. SessionView's only
product change ignores its already-accounted programmatic scroll event; markup,
styles, copy and fixtures are unchanged.

Independent /root/a3_visual_comparison opened baseline/final light/dark and all
final reduced-motion delayed/hydrated held/moved pairs. No introduced appearance
issue was found; visible messages/rows/composer/Jump remain consistent. Upper
viewport cropping changes with the corrected reading position. The long older
body is outside those reading slices; these pictures do not establish its full
appearance, timing or intermediate frames. Runtime assertions supply offsets.
Owner/reference approval, physical wheel/trackpad, motion timing and remaining
nested/eviction/resync paged-history case coverage are still open.

## Large messages and command output, history foundation (A4) — 2026-11-14

The [large-content record](../journeys.md#a4-large-messages-and-command-output)
pins current source/build, actual full-text/clipboard/restart checks, 8 MiB cache
failure/fix and comparable native images. ToolDetailContent adds a quiet Copy
output icon with reserved right padding; max-height/scrolling, whitespace,
command and failure colors remain. New command-output fixtures are pending;
approved fixture definitions are preserved.

Independent /root/a3_visual_comparison opened both-theme before/final output,
large user/reply/code/table/link, retained-output, narrow start/tail and pending
Success/Failed/DropNotice fixtures. No introduced appearance defect was found;
the narrow Copy is visible and clear of wrapped text. Data/exit metadata and
focus/crop differences remain explicit. Static images do not prove complete
content, clipboard or memory/CPU. Owner/reference, physical-input/motion and
the remaining resource/resync/failure/diff gates stay open.

## Cold history read failure and Retry, history foundation (A4) — 2026-11-14

The [read/Retry record](../journeys.md#a4-cold-history-read-failure-and-retry)
pins the failed-before source, native real-lock assertions, fresh wide/narrow
light/dark captures and unchanged pending generic-error reference. Read SQL
classification and typed-message projection change; composites/fixtures do not.
[Light pair](../../artifacts/recovery/2026-11-14-a4-read-retry/retry-pair-light.png)
and [dark pair](../../artifacts/recovery/2026-11-14-a4-read-retry/retry-pair-dark.png)
show unchanged retry anatomy with the specific native diagnostic.

Independent `/root/a3_visual_comparison` opened actual fixture and fresh body/page
retry-visible, narrow and recovered PNGs in both themes. No introduced visual
defect was found; local text/Retry remain readable and recovered content/composer
use their normal anatomy. The before composer is blocked; its local error lies
outside that reading slice. Static pictures do not prove offsets, clipboard or
recovery behavior. Pending-reference/owner acceptance, narrower wrapping and
physical input/motion timing remain open.

## History foundation completion (A4) — 2026-11-15

The [completion record](../journeys.md#a4-foundation-completion) pins source,
all 15 assembled native PH1–PH9 cases, measurements and retained failed attempts
on binary `4e6fa20bd405b8132c9529901551c0ebb8d97750716a85652d8ac4e93c59362b`.
Source-fixed, runtime-verified, independently compared and owner-accepted remain
different states. This entry supersedes earlier history foundation remaining-runtime lists for
the recorded technical foundation; it does not rewrite their historical evidence.

New pending exports in command-output.fixture.tsx are commandOutputRefreshing,
commandOutputRetainedRetry and commandOutputRetainedReady. Existing Success,
Failed and DropNotice definitions are preserved. The matched ToolLine row is
688 CSS px in both native app and fixture at the same WebKit viewport; wide and
760px native captures cover light/dark and full/reduced appearance. Fixture
sample output differs from actual pressure payloads and loss counts.

Comparable crops: [fixture/app light](../../artifacts/recovery/2026-11-14-a4-completion/output-fixture-native-light.png),
[dark](../../artifacts/recovery/2026-11-14-a4-completion/output-fixture-native-dark.png),
[Retry/recovered light](../../artifacts/recovery/2026-11-14-a4-completion/output-retry-to-ready-light.png)
and [dark](../../artifacts/recovery/2026-11-14-a4-completion/output-retry-to-ready-dark.png).
They are unscaled screenshot crops with labels outside the original pixels.
Full source captures and crop rectangles remain in the local manifest.

Independent /root/a4_final_design opened the actual output Loading/Retry/Ready,
narrow output, eight nested-resync states and twelve same-card revision
images. No unlisted introduced anatomy, readability, spacing, type, color,
overlap or actionable clipping issue was found in the comparable visible states.
Native Ready is focused/copied while the pending fixture's Copy is idle; fixed
fixture text/2048-byte marker, intact old native body, recovered 524288-byte
marker, real command/paths, timers and shell context are listed differences.

An initial later-file Ready camera gap was corrected without changing product
code or weakening the same-node/current-revision/anchor/Copy assertions. Fresh
[pending light](../../artifacts/native/2026-11-14T22-40-55.737Z/paged-history/history-file-pages/history-file-pages/later-file-refresh-pending-light-full.png)
and [ready light](../../artifacts/native/2026-11-14T22-40-55.737Z/paged-history/history-file-pages/history-file-pages/later-file-revision-two-light-full.png)
show the same open file 180 and surrounding reading slice; the reviewer also
opened their dark/full/reduced counterparts. Capture now precedes Copy's own
scrollIntoView. Prior post-Copy pictures do not prove that visual transition.

No approved nested/resync or exact revision-transition fixture is supplied, and
the three output fixtures remain provisional. Narrow nested/diff/later-file,
physical wheel/trackpad/hover/keyboard and accessibility behavior, actual motion
timing/intermediate frames and owner acceptance remain unverified. Pending
later-file content is visible but the page-level Loading label is outside this
reading slice. Runtime tests separately verify pending Copy is disabled, exact
literal clipboard data and anchor continuity. This is scoped independent
appearance comparison, not full owner-approved parity or M1 acceptance.

## GEN-11 and GEN-12 review corrections — 2026-11-15

The owner found the shown GEN-12 images acceptable for now; the exact scope and
limits are recorded in [decisions](../decisions.md#gen-11-and-gen-12-visual-feedback--2026-11-15).
This does not approve the unrelated paging/loading drafts or every surface.

The new initial/resync Retry reuses `HistoryContent` in the Session dock above
the composer. It remains visible while the validated reading view is frozen;
no screen-owned markup, new copy, tokens or component style was introduced.
New-file patch metadata does not change its line rendering. Unavailable counts
are omitted from file disclosures, including their screen-reader text.

Fresh native initial failure/recovery (light/dark and full/reduced appearance):
[failed light](../../artifacts/native/2026-11-15T13-59-35.241Z/ui-parity/history-read-retry/initial-history-failed-light-reduced.png),
[recovered light](../../artifacts/native/2026-11-15T13-59-35.241Z/ui-parity/history-read-retry/initial-history-recovered-light-reduced.png).
Fresh nested read failure and preserved reader:
[failed light](../../artifacts/native/2026-11-15T14-01-21.483Z/ui-parity/history-nested-resync/nested-resync-failed-light-reduced.png),
[ready light](../../artifacts/native/2026-11-15T14-01-21.483Z/ui-parity/history-nested-resync/nested-reading-after-resync-light-reduced.png).
The [journey record](../journeys.md#gen-11-and-gen-12-review-corrections) records
source identity, independent comparison and remaining acceptance limits.

Independent `corrections_visual_comparison` opened fourteen specified light/dark
PNGs: existing HistoryContent Retry fixtures, initial failure/recovery, nested
failure/recovery, workspace limits and mode-preserving copy. No introduced
clipping, overlap, readability, color or spacing discrepancy was observed.
Retry is clear of Jump to latest and disappears on recovery. Text/frame widths
are listed data/frame differences. New initial/resync narrow-width and
focused/hovered Retry captures, physical input and actual motion timing remain
unverified; this comparison does not approve a fixture baseline.


Owner acceptance, 2026-11-15: the owner accepted the delivered GEN-11/GEN-12
behavior and scoped appearance after the fixes and requested closure. This
includes the corrected Retry placement with the listed evidence limits; it
does not approve unrelated fixtures or establish GEN-30's shared baseline.

## GEN-47 color themes and window transparency — 2026-11-15

The real app's Settings has an Appearance page (System/Light/Dark, Neutral/Warm/Cool,
translucent sidebar and conversation, Low/Medium/High). Choices save to the engine's
settings store, apply at once and survive restart; the native window shows the system
sidebar material behind translucent surfaces. Warm and Cool were rebuilt on Neutral's
lightness steps with one quiet tint each, so contrast matches Neutral: text 4.5:1 or
more and marks and the focus ring 3:1 or more on every opaque surface in all six
theme/mode pairs (measured from the computed tokens). Light `agent-working` moved from
1.75:1 to 3.2:1. Over the owner's busy desktop at High, sampled translucent surfaces
were `#ebebeb`/`#f2f4f5` (light) and `#393c3c`/`#25282b` (dark); secondary text on
translucent surfaces is strengthened so it keeps about 5.4:1 there; the chat's faint
text is derived from it again on translucent surfaces.

Evidence is local and ignored: fixture before/after per theme under
`artifacts/gen-47/before` and `artifacts/gen-47/after` (`node scripts/ui-capture.mjs
--palettes neutral,warm,cool`), whole-window captures over the owner's desktop under
`artifacts/gen-47/real-after` (isolated acceptance build, fake provider, 840×760 window:
each theme and mode at High, Low and Medium, sidebar-only, and the Appearance page in
dark and light, the light one switched live through its controls), and the material
comparison under `artifacts/gen-47/real-material`. Liquid Glass worked on macOS 27.2,
including resize and restart, but read lighter in dark mode (`#595d5e` sidebar at High)
and lost secondary-text contrast, so Frosted (the sidebar material) is the default.
The owner then asked for both (2026-11-15): Settings has a Material choice, Frosted or
Liquid Glass, applied live and kept after restart (`artifacts/gen-47/real-overlay`). The window also lost its native title bar (overlay style,
hidden title, traffic lights at 14,20 so they center on the 36px header line), so the
material reaches the top edge; double-click on a header zooms the window. Not verified:
owner acceptance, dragging the window by a header (synthetic mouse input did not move
it, so the owner needs to try it by hand), the composer, approval and diff surfaces in the real window under every
theme, and Motion, which stays fixture-only.


## GEN-15 provider selection

2026-11-16: connected installed Codex/Claude selection reuses the existing
ProviderInstancePicker, model/effort picker and LaunchConnection. Source through
`ffc4ea5`; the fixture reference is provisional at the same revision (the
separate GEN-63 title approval does not approve this whole surface).

Settled native/fixture pairs are under
`artifacts/native/2026-11-15T22-55-42.172Z/claude/CS1/`:

- `provider-picker-{light,dark}-reduced.png` ↔
  `fixture-provider-picker-{light,dark}-reduced.png`.
- `claude-draft-{light,dark}-reduced.png` ↔
  `fixture-claude-draft-{light,dark}-reduced.png`.
- `claude-connection-{light,dark}-reduced.png` ↔
  `fixture-connection-{light,dark}-reduced.png`.
- `claude-draft-narrow-{light,dark}-reduced.png` checks the supported narrow
  native state; no matching narrow fixture was captured.

Independent design review opened all these states. Menu/panel anatomy, order,
spacing, marks, selection check and light/dark legibility match; narrow controls
show no clipping. The first hidden captures froze color transitions and appeared
washed out. The capture helper now finishes finite animations; fresh comparisons
closed both contrast concerns without a product CSS change.

Listed data/capability differences: two immutable Default instances instead of
fixture account examples; actual folder, catalog, version, executable and Manual
mode; the native Connection details disclosure; absent unsupported branch/mode,
Plan and attachment controls. Accept edits/Plan UI remains an agreed GEN-15
obligation, not an approved permanent omission.

Behavior is verified by scripted CS1 and installed CL1–CL6 in the
[journey record](../journeys.md#gen-15-installed-claude-and-provider-selection).
Hidden native WebKit captures preserve real rendering but do not verify physical
keyboard/focus behavior, native material or motion timing. No new color rules
were added, so Warm/Cool were not recaptured. No unlisted visual finding remains
in the compared states. Shared baseline and owner visual acceptance remain pending.


## GEN-15 and GEN-19 work mode controls

2026-11-16: the existing runtime picker and Plan toggle now consume the real
provider catalog and engine receipts. Pending changes disable controls and Send;
active and queued messages retain their choices. Claude Plan visibly distinguishes
its effective permission from the saved execution permission, including in the
open menu. The six `components/composer/work-modes` fixture states are provisional;
no earlier approved fixture was altered.

Independent GPT-6.1 Terra review compared actual images at ordinary and 760px
widths, light/dark, full/reduced still states. No actionable visual finding remains
after adding the explanatory menu label. Compare these local pairs:

- Codex: `artifacts/native/2026-11-15T23-47-06.713Z/work-modes/WML-Codex/`:
  `fixture-mode-menu-narrow-light-full.png` and `mode-menu-narrow-light-full.png`.
- Claude: `artifacts/native/2026-11-15T23-47-41.042Z/work-modes/WM-Claude/`:
  `fixture-mode-menu-narrow-light-full.png` and `mode-menu-narrow-light-full.png`.

The same directories include Plan-selected and Full access pairs in both themes
and still motion settings. The native selected-row wash differs from the fixture
because the native menu was opened and focused through keyboard input; interaction
states are not identical, so this is not an established parity defect. Provider
model labels outside the assigned mode controls also differ in display spelling.
The final scripted run `artifacts/native/2026-11-15T23-53-08.082Z` additionally
verifies ⇧⌘P through actual WebDriver key input for both providers. Hidden captures
do not verify physical focus, full keyboard journeys, real motion or native material. Owner approval of the provisional baseline remains outstanding.
Behavior/build evidence is in the [journey record](../journeys.md#gen-15-and-gen-19-provider-work-modes).
