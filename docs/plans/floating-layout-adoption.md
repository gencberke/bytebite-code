# Moving the app to the floating layout

Status: active, rescoped by the owner's decision below

[GEN-290](https://linear.app/gencberke/issue/GEN-290) is the package; it holds who
is working, what is next and what waits for the owner. This plan holds the order,
the technical detail and the owner's decisions so far. The design and its pictures
are on [GEN-289](https://linear.app/gencberke/issue/GEN-289).

## Owner decision, 2026-12-03: keep today's look

After looking at a floating build the owner kept today's shell. Only two pieces
of the floating layout come over: the one-card composer (the draft across the
top, Attach, the work mode's glyph and the model in its foot, the round Send)
and New session's headline with the Project and the branch in the question.
In an open Session a quiet line under the card keeps the folder, the branch
picker and the context ring, since today's shell has no detail cards (T3 Code
also shows the branch under its composer). Everything else of the floating
layout is removed: the frame and its backdrop, the sidebar card and rail, the
detail cards column, Settings and First run as cards, the tab placement, the
sidebar's Archived row with the engine's archived total, the build switch and
the floating fixtures. Git history keeps them.

Order: the two pieces are drawn on today's shell as pending fixtures
(`app-shell:cardComposer*`, `new-session:headline*`) and wait for the owner.
On approval the card and the headline are wired into today's shell and the
floating code is removed; this plan is then retired with that change. The
sections below describe the abandoned adoption and stay only until then.

## Goal

The real app uses the floating layout: the art behind the whole window, the
sidebar as one floating card with a rail set into it, the conversation directly
on the art, the one-card composer, Session detail cards and a floating side
panel on the right, Settings and First run as floating cards. Behavior does not
change; arrangement and look do.

## Where things are

- The layout is on `main` as pending fixtures (merge `c02b6889`, 2026-12-03;
  `pnpm check --quick` passed on it). The side branch and its worktree are
  gone. Since 2026-12-03 the app draws it behind the build switch
  `VITE_SPHYRNA_FRAME=floating` (steps 3 and 4 below); the table keeps the
  mapping it followed.
- The floating pieces are real components that wrap the live composites, so the
  work is mostly screen-level wiring:

  | Floating piece (under `apps/desktop/src/components/`) | Live counterpart | What wiring needs |
  | --- | --- | --- |
  | `app-shell/floating-shell.tsx` (`FloatingShell`) | `AppShell` | `sidebar` becomes `rail` + `list`; the status readouts move to the rail's foot; `title` beside `tabs`; `detail` is new; `rightPanel` becomes `sidePanel`. |
  | `app-shell/sidebar-rail.tsx`, `sidebar-list-column.tsx` | `SidebarContent` | The list body (sections, rows, rename, menus, `RemoveProjectDialog`) lives inside `SessionSidebar` together with the `SidebarContent` wrapper and must be split from it. |
  | `session-timeline/plain-flow.tsx`, `session-view/floating-dock.tsx` | fragments returned by `OpenSessionTimeline` and `OpenSessionDock` | Both need the wrapper element; the floating styles key on `data-slot="plain-flow"` and `data-slot="floating-dock"`. |
  | `composer/floating-composer.tsx` | `Composer` via `ComposerPane` | `ComposerPane` builds the same pickers but passes the work mode (`iconOnly`) and the model to the foot row, and no folder, branch or context ring. |
  | `session-inspector/session-detail.tsx` | `SessionInspector` popover | `sessionInspectorView` already satisfies the view. `mode` and `worktree` need mapping. The popover loads context and changes only while open; the detail column must take over that role. |
  | side panel card | `SidePanelPane` | Drops into the `sidePanel` slot. The focus-return selector on `data-slot="side-panel"` must follow. |
  | `settings/floating-settings-page.tsx`, `onboarding/onboarding.tsx` (`floating`) | `SettingsPage`, `Onboarding` | Near drop-in. `FloatingSettingsPage` has no `responsive` layout yet. |

- `floating-screen-demo.tsx` and `floating-side-panel-demo.tsx` are fixture
  assembly, not app code. The composition rules in them have to be re-owned by
  the screens: the title shows for one open Session and the tab strip from the
  second; the side panel replaces the detail column while it is open; the
  New session canvas hands its quiet area up to the shell's one scene.

## Owner decisions (2026-12-03)

1. Adopt the whole direction. The owner approves the design once the missing
   states are drawn; the decisions it replaces are not an obstacle.
2. **The art moves only on New session.** Behind an open Session, Settings and
   First run it is a still picture.
3. The composer is one card: the draft across the top; Attach, the work mode as
   an icon and the model picker in a foot row; no folder, branch or context ring.
   The context stays on the Agent detail card.
4. The Session details button sits left of the side panel button.
5. New session: the Project's name is appended to the headline ("What should we
   work on?"), underlined and clickable. It opens the Project choice, including
   adding a Project. The branch is settled "somewhere there"; the owner called it
   minor.
6. Child sessions and the resource use readout are not wired now. The engine has
   no data for them; they come later. The resource readout may stay as a filler.
7. Tests follow the new design; they are rewritten where the design moves a
   control, not bent to keep old structure.

Followed from the lead's recommendation, which the owner accepted as a whole;
confirm each when its step starts:

- Session tabs sit over the conversation (`floating-tabs:tabsOverConversation`).
- No lasting "classic or floating" setting. Two shells would double every
  approval and every parity pair.
- Wire on `main` in small steps behind a temporary development switch, then make
  floating the default and delete the old shell. No long-lived branch
  ([Git rules](../working-agreement.md#git)).

## Scope

In: the frame, sidebar, window bar, conversation, composer, detail cards, side
panel, Settings, First run, dialogs, New session, and the tests, fixtures and
documents that describe them.

Out: engine behavior, new capabilities (child Sessions, resource use, search),
persisting panel widths, and any change to what a control does.

## Order of work

Each step lands on `main` as commits that leave the app working. Steps 3 and 4
run behind the switch; today's shell stays the default until step 5.

### 1. Clear the ground

- Done 2026-12-03: `gen-289-floating-frame` is merged into `main` and the branch
  and worktree are removed. The pictures the owner saw are in the main
  checkout's gitignored `artifacts/gen-289/`.
- Done 2026-12-03: only the chosen tab placement (over the conversation) is
  left; the four others, the `tabsLayout` options and the tab strip's `fit` and
  `pill` options that served only them are removed.
- Before starting step 4, the owner should accept or reject what waits In Review
  against today's shell (GEN-77, GEN-45, GEN-76, GEN-281, GEN-285, GEN-286,
  GEN-172). Their pictures compare against a shell this work replaces.
- GEN-246's composer card and window-bar title are superseded by this layout.
  Move anything of it that still stands onto GEN-290 and close it with that note.

### 2. Finish the design and get it approved

Draw as fixtures, following [UI composite](../workflows/ui-composite.md):

- **New session:** the headline with the Project's name as an underlined link
  that opens the Project choice; the branch beside it, shown only for a Git
  folder. Proposal to draw first: "What should we work on in ledger-api?" with a
  quieter "on main" after it, each opening its own picker. The card composer
  below it, without location controls.
  Drawn 2026-12-03, waiting for the owner: `floating-shell:newSession` and
  `floating-new-session:*` (both pickers open, a folder without Git, without a
  Project, no folder yet, long names, the model picker). The question reads
  "What should we work on in ledger-api on main?", the branch part quieter;
  without a Project "…without a project?"; before any folder "What should we
  work on? Choose a folder". A folder shows its own name, its path in the
  title. The words are underlined in the faint ink of the transcript's file
  names and end in an ellipsis past 14rem (the branch 12rem). The branch opens
  the composer's branch picker today has (`BranchPicker`), below the word; the
  Git note under the composer waits until a folder is chosen. In the floating
  card the model's menu now opens from its start, as the work mode's does.
- **Branch in an open Session:** the Workspace detail card's branch row opens
  the same branch picker the composer has today.
- **The still art:** which frame the scene rests on behind a Session, and the
  fallback (glow and dot grid, D-68) behind the whole window when WebGL 2 is
  missing. On the shell's backdrop New session draws no sketch, so without
  WebGL 2 it shows neither the scene nor the hammerhead today.
- **The top of the conversation:** text scrolling under the transparent window
  bar is cut off sharply (no panel edge, no fade); draw a fade or an edge.
- **States the fixtures skip:** notices and error rows on the art (storage
  error, recovery, action error, history loading and failure, the version
  notice, the editor notice), the awaiting-request row, Jump to latest and the
  history fade against the taller composer, the read-only composer (New session
  and Restore actions), an archived Session's tab, the tab menu. Also: the
  detail column while its Session's details load or cannot be read (today the
  empty column keeps its place, so the conversation does not jump), Full access
  and Plan in the Model card, the rail's readout menus opening to its right, the
  narrowest window (800px) with the detail column or the side panel, a long
  Session title, and many tabs (eight at 1440px shrink to three-letter stubs).
- **Dialogs:** delete Session, remove Project, close window, attachment preview.
- **Settings:** save status rows, the error notice and every page. No narrow
  layout: the window is at least 800px wide (`tauri.conf.json`), above the
  768px breakpoint, so neither Settings page's narrow layout can show; the
  stand-in in `FloatingSettingsPage` stays until the minimum changes.
- **The rail's fillers:** the resource use readout (owner decision 6) and Search,
  which is not connected in the live app either. Use the pattern Search already
  has in the live sidebar: the control is visible, disabled, and says it is not
  available yet. No invented numbers. This is an owner exception to the parity
  rule against disabled placeholders ([UI parity](../workflows/ui-parity.md));
  record it with the decision.
- **A glyph of its own for Plan mode.** It shares the Ask glyph now, and the
  mode shows as an icon only.
- **Themes:** capture every state in the color themes, high contrast and reduced
  motion. The `--float-*` tokens are defined for light and dark only and derive
  from the base tokens. Warm, Cool, Midnight and Forest read well in both modes
  (outside review, 2026-12-03); Graphite dark does not: on its black background
  and sidebar the rail, the search well and the card shadows lose their steps
  and the Changes well reads lighter than its card. High contrast now
  strengthens the floating text step and hairline (`--float-muted-mix`,
  `--float-edge`); nobody has looked at it.

Then:

- Record the decision in [decisions](../decisions.md) with a new number. It
  amends D-53 (the frame), D-68 (the scene's place: now behind the whole window,
  moving only on New session), D-66 (see the Transparency open point), and D-57
  and D-59 (composer, Settings).
- Rewrite the [style guide](../design/STYLEGUIDE.md) sections it changes:
  principle 1 (chrome and panel), the surface steps and recipes
  (`surface-float`, `surface-recess` join or replace `surface-panel`), elevation
  (`--elevation-float` is a fourth shadow), glass (blur is no longer the
  composer's alone), lines (`--float-edge`), and the composer.
- Update [surfaces](../design/surfaces.md) and pin the approved revision in the
  [checkpoint](../design/ui-implementation-checkpoint.md).
- A new surface needs an independent design review under the repo rules. The
  owner's personal default starts reviewers only on request, so ask for it
  explicitly (open point 3).

### 3. The switch, the root attribute and the first measurement

Done 2026-12-03 except the measurement: `src/app/window-frame.ts` reads
`VITE_SPHYRNA_FRAME=floating` once (`startupFrame`) and hands it to the screens
through `WindowFrameContext`; tests provide the frame they exercise.
`applyAppearance` marks `<html>` with `data-frame="floating"` and keeps no
`data-window-material` there, since the backdrop is opaque and Transparency is
hidden; the host leaves the native material off in a floating build too
(`window_appearance.rs` reads the same build variable), so a saved
Transparency level costs nothing it cannot show and does not skew the
measurement. The floating text step is one rule for light, dark, the color
themes and high contrast (`--float-muted-mix`), and matches the root at the
themes' weight, so portaled menus read the same step as the shell. Try it with
`VITE_SPHYRNA_FRAME=floating pnpm dev`. The measurement waits for the owner's
word.

- One module owns the choice of frame, read once at startup from a build-time
  variable in the manner of `VITE_SPHYRNA_ACCEPTANCE`. The screens ask that
  module; nothing else reads the variable but the host, which only leaves the
  window material off. It is temporary and step 6 deletes it.
- Put `data-frame="floating"` on `<html>` when the floating frame is chosen
  (`applyAppearance` in `src/app/appearance-root.ts` already owns the root's
  attributes). Today the attribute sits on the shell's own element, so menus,
  popovers, tooltips and dialogs, which portal to `body`, do not get the
  floating tokens. The components keep setting it too, for the fixture gallery.
- Wire the frame first (step 4a), then measure in the real window before going
  further: idle, scrolling a long Session, a streaming reply, typing. Compare
  with today's shell using the existing measurement cases and switches
  ([native testing](../testing-native.md): `short-reply`,
  `SPHYRNA_MEASURE_BACKDROP=none`, `SPHYRNA_MEASURE_TRANSLUCENCY`;
  `scripts/ocean-scene-cost.mjs`). With the art still behind a Session, the
  cards blur a picture that does not change; what remains to learn is the cost
  of the composer and docks blurring the conversation as it scrolls, and of the
  conversation's own blurred wells moving over the art. If it costs more than
  the owner accepts, the levers in order are: drop the blur on the
  conversation's wells and the user bubble, lower `--float-blur`, give the cards
  an opaque tone instead of a blur. Measuring opens windows and needs the
  owner's word (D-48).

### 4. Wire the app, one slice per commit series

Screens map and compose; they add no markup, layout or copy of their own
([journey workflow](../workflows/journey.md)). Keep the `data-slot` names and
labels the tests use wherever the design does not move the control.

**4a. Frame and sidebar** (`screens/session-screen.tsx`, `session-sidebar.tsx`,
`session-list-panes.tsx`, `app-shell/`)

Done 2026-12-03 behind the switch. What differs from the list below:
`SessionList` is the list body both sidebars hold; `SessionsColumn`,
`RailSearchButton` and `RailSettingsButton` own the copy and markup the demo
assembled. The bar's + is the tab strip's + while one tab shows (New session in
a tab beside the current one, named "New session tab" like the strip's, without
⌘N's hint: ⌘N replaces the current tab); otherwise a second tab could never be
opened. The
shell owns the scene and moves it only while the New session canvas hands it its
quiet area (`ShellSceneQuiet`). The resource and Keep awake fillers wait for
step 2's drawing; the status readouts take the rail's step and open to its
right (`StatusPlacementProvider`). The Archived row is left out:
On the owner's word (open point 4) every archived page carries the total
(`22e7d62e`); the row shows it while any are archived and opens the archived
list in the column, with Settings' states. The native cases still read today's
shell, the default until step 5.

- `SessionScreen` renders `FloatingShell` when the switch says so.
- Split `SessionSidebar`'s list body from the `SidebarContent` wrapper, so the
  same body fills `SidebarListColumn`.
- The rail: the brand mark, the view switch fed by `useSidebarPreferences` and
  `chooseSidebar`, Search in its existing not-available state, the provider
  update and usage readouts, the resource filler, Settings.
- The window bar: `NavigationButtons` as now; the Session title for one open
  Session and the tab strip from the second (`tabs.ids.length`, the draft tab
  counted); Fork, Session details, side panel in that order.
- The scene: the shell owns the one `FloatingBackdrop`. It moves only while
  New session shows and nothing covers the window; `NewSessionLaunch` takes the
  shell's backdrop through its existing `backdrop` prop instead of drawing its
  own scene.
- Keep `data-slot="app-shell"`, `app-panel` and `side-panel` on the matching
  floating elements, or update the native cases that read them
  (`tests/native/ui-parity.mjs`, `appearance-settings.mjs`,
  `measurement-appearance.mjs`) in the same commit.
- The archived row at the sidebar's foot is drawn. `SessionArchiveSource`
  already serves the archived list to Settings; feed the row and the list from
  it, or leave the row out of this slice and say so on the issue.

**4b. Conversation and composer** (`screens/open-session-timeline.tsx`,
`open-session-dock.tsx`, `session-composer.tsx`, `session-launch.tsx`)

Done 2026-12-03 behind the switch for the open Session: the Turns sit in
`PlainFlow` (the notices stay outside it, at the timeline's usual gap), the dock
in `FloatingDock`, and `ComposerPane` draws `FloatingComposer` with the same
pickers, the work mode as its glyph. New session keeps today's composer with
its Project and branch pickers until its headline is drawn and approved in step
2; the floating composer has no place for them. Jump to latest, the history fade
and the end gap against the taller card are still to check in the real window.

- Wrap the Turns in `PlainFlow` and the dock in `FloatingDock`. Decide with the
  design whether notices sit inside the flow.
- `ComposerPane` gains the floating arrangement: the same `RuntimeModePicker`
  with `iconOnly` and the same `ModelOptionsPicker`, in `FloatingComposer`; no
  `ComposerLocation`, no `ContextUsageRing`.
- New session: the Project and branch pickers move out of the composer into the
  headline, as drawn in step 2. `new-session-launch.test.tsx` looks for the
  Project picker inside the composer and is rewritten to the new place; what it
  protects (a Project can be chosen and the draft launches there) stays.
- Check Jump to latest, the history fade and the end gap against the taller
  card.

**4c. Detail cards and side panel** (`screens/session-inspector-pane.tsx`,
`session-inspector-mapping.ts`, `side-panel-pane.tsx`)

Done 2026-12-03 behind the switch. `SessionInspectorPane` has a `column` layout
that draws `SessionDetail` from `sessionDetailView` (the popover's view, the
work mode and the worktree mark); the column shows while the side panel is
closed and takes over the popover's role of loading context and changes and of
routing "show task" (a request carries its Session, so another Session never
receives it). The window bar's details button is `DetailToggle`; while a
background task runs it carries the count the popover's trigger had. While the
side panel has the column's place, the details open in today's popover over it
and the panel stays open (open point 5, the owner's answer); the popover goes
with the panel and does not come back with it. The detail column
counts in the shell's width budget. In Plan the Model card shows Plan as the
picker does, without Full access's warning. The branch row
does not open the branch picker yet: it is drawn as a plain row and waits for
step 2's drawing.

- Feed `SessionDetail` from `sessionInspectorView`, adding `mode` (from the
  work-control catalog the composer already reads) and `worktree` (from the
  checkout). No Child sessions card until the engine has the data.
- The detail column's open state takes over what `inspectorOpen` does today:
  loading context and changes, and routing "show task". Decide whether the
  popover stays for narrow windows or goes.
- `SidePanelPane` in the `sidePanel` slot; the side panel replaces the detail
  column while open; update the focus-return selector.
- The branch row opens the branch picker.

**4d. Settings, First run and dialogs** (`screens/settings-screen.tsx`,
`onboarding-screen.tsx`, `components/ui/dialog.tsx` users)

Done 2026-12-03 behind the switch. `SettingsScreen` draws
`FloatingSettingsPage` inside the same `SettingsWindow`, which adds no second
edge, shadow or clip around the card (`card`); the page gained the narrow
layout `SettingsPage` has (the page list across the top below 768px), which the
800px minimum window never reaches. Appearance hides Transparency in the
floating frame, in the app and in the fixture (open point 1's default; the
setting and the native material go in step 6). First run draws `Onboarding`
with `floating`, its art still and its welcome card without the sketch (open
point 7's default; the fixture drew it until now). The dialogs
keep the dialog primitive's own overlay, which is what the fixtures' overlay
copies, and take the floating tokens from the root; nobody has looked at them
in the real window yet.

- `FloatingSettingsPage` inside the existing `SettingsWindow`.
- `Onboarding` with `floating`, on the still art.
- The dialogs and menus pick up the floating tokens through the root attribute;
  look at each one.

After each slice: the component tests of the touched screens, `pnpm check
--quick`, and with the owner's word the few native cases of that flow on a
floating build.

### 5. Make it the default and accept it

- Floating becomes the default frame.
- Repoint the `--ui-parity` pairs from the `app-shell/app-shell`,
  `session-list/sidebar-views` and composer fixtures to the approved floating
  fixtures, and update the regions they compare.
- Follow [UI parity](../workflows/ui-parity.md): fixture and app in the same
  state, viewport and theme, light and dark, and the color themes because color
  is touched; narrow width, focus, hover, reduced motion.
- Embed the pairs in GEN-290's result, move it to In Review, and the owner
  accepts while using the app.

### 6. Remove what it replaced

- `AppShell`, `SidebarContent`'s wrapper, the pill composer arrangement, the
  inspector popover if step 4c retired it, the fixtures of the old frame, the
  classic-only styles (`surface-panel` and what only it used), the switch, and
  `floating-screen-demo.tsx` pieces that only existed to stand in for the app.
- Rename nothing in this step; a rename away from "floating" can follow once
  there is only one frame.
- Archive this plan under
  [documentation maintenance](../workflows/documentation.md).

## Open points

Each has a default the next session follows unless the owner says otherwise.

1. **The Transparency setting.** The floating backdrop is opaque, so the window
   material behind it (Off, 40, 60, 80%, D-66) can no longer be seen. Default:
   hide the setting under the floating frame in step 4d and remove it, with the
   native material, in step 6. That change touches the Rust contract
   (`AppearancePreferences`) and the host's `window_appearance.rs`. The other
   answer is a backdrop that lets the desktop through, which would need drawing
   and measuring.
2. **Tab placement.** Default: over the conversation. The owner has not said so
   in words.
3. **Independent design review.** Default: one review of the finished design
   before step 5, started on the owner's word.
4. **The archived row in the sidebar.** Default: wire it in 4a from the existing
   archive source, since the owner found the drawn sidebar fine. The source had
   no total; the owner chose an engine total (2026-12-03). Done.
5. **The inspector popover.** Default: retire it; the detail cards replace it.
   The outside review of 2026-12-03 asked to keep a way to look at the details
   while Changes or Files is open, and the owner agreed: the popover stays for
   that case only (`floating-shell:changesOpenWithDetails`). Done.
6. **Keep awake.** The fixture's rail shows it beside resource use; it is not in
   the live app either. Default: treat it like the resource filler.
7. **First run.** Default: still art, as for an open Session. D-68 kept the Turn
   sketch as First run's mark; the floating First run drops it.

## Path owners and completion

One completion owner for GEN-290, the session the owner starts it in. Slices 4b,
4c and 4d touch different screens and can run in parallel after 4a, each in its
own worktree with one writer per path; `styles/main.css` and
`session-screen.tsx` are shared and belong to the completion owner. The
completion owner integrates and runs the shared checks on the assembled tree;
separately passing slices are partial evidence.

## Dependencies

- Step 2's approval before step 5. Steps 3 and 4 may start on the parts the
  owner already settled (frame, sidebar, composer, detail cards) while the
  missing states are drawn.
- The In Review batch against today's shell, before step 4.
- The owner's word for every native run and for the measurement.

## Acceptance

GEN-290's "Done when" list. In short: the real app matches the approved floating
fixtures in the affected states in light and dark, the measured cost is one the
owner accepts, and the old shell is gone.

## Checks by impact

| Change | Checks |
| --- | --- |
| Any step | `pnpm check --quick` before each commit |
| Fixtures and styles | `pnpm check:ui`, captures with `scripts/ui-capture.mjs` in light and dark, plus `--palettes` when color is touched |
| A wired screen | Its component tests one file at a time (`pnpm --dir apps/desktop test:file tests/<name>.test.tsx`): `session-screen-render`, `new-session-launch`, `session-sidebar`, `session-tabs`, `tabbed-side-panel`, `session-archive`, `composer-*`, `window-close` as they apply |
| A wired flow in the real window | The few native cases of that flow, on the owner's word |
| Step 3 | The measurement cases, on the owner's word |
| Step 5 | The `--ui-parity` pairs of the repointed surfaces, on the owner's word |

Component tests bind to roles, labels and `data-slot` names; native parity binds
to pictures of today's fixtures and stays on today's shell until step 5.

## Next step

Steps 1, 3 (but the measurement) and 4a–4d are on `main` behind the switch
(`ab45663f`, `5bf3e561`, `1dd8640c`, `e9f61856`, `b6b8fef4`). Step 2 is under
way: New session's headline is drawn and waits for the owner (its wiring, in
4b, follows the approval). Next are the branch row on the Workspace card, the
states the fixtures skip, the rail's fillers and the themes. On the owner's word: a look at
a floating build (`VITE_SPHYRNA_FRAME=floating pnpm dev`) and the measurement
of step 3. The native cases and parity pairs read today's shell until step 5,
so a floating build is checked by the component tests
(`apps/desktop/tests/floating-frame.test.tsx`) and by eye until then. The
outside review's code findings are fixed on `main`; its drawing findings are in
step 2's list.
Carried from GEN-246: five Sessions per Project before Show more (drawn in
`floating-sidebar:projectsFoldedAndShowMore`, not built in either frame).

## Implementation review

- **State:** reviewed once, code findings fixed
- **Last review:** 2026-12-03, an outside read-only review (Gemini) of
  `a4a9aa75..6addbbc4`, checked finding by finding against the code. Fixed: the
  saved window material leaking into the floating frame (web and host), the
  plain flow promoted to one transcript-high layer, the detail column missing
  from the width budget (192px of conversation at the 800px minimum), high
  contrast and the color themes losing the floating text step, the rail
  readouts' focus return, size and menu side, Settings' double edge, a "show
  task" request following the column to another Session, Plan's glyph and
  warning in the Model card, the bar's + named and hinted as ⌘N, the toggle
  losing the running-task count, the scene's one-frame flash, the rail view
  switch's unavailable state, and three fixtures that differed from the app.
  Not reproduced: the narrow Settings layout (unreachable at the 800px minimum).
- **Open findings:** drawing items in step 2 (Graphite dark, the conversation's
  top edge, the states listed there). Open points 4 and 5 answered by the owner
  and done.
