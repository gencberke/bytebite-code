# Sphyrna surfaces

These are the owner's current surface choices. The [style guide](STYLEGUIDE.md) owns general visual rules; the [parity checkpoint](ui-implementation-checkpoint.md) records what is actually verified. A fixture is a design reference, not proof that a capability works. The original answers and their revisions are preserved in [the archive](../archive/ui-design-answers-2026-11-13.md).

The [Capy appearance study](capy-appearance-study.md) records a second visual
reference and its comparison fixture as a draft for review.

## Shell and sidebar

The shell has a sidebar, conversation and optional changes panel. The sidebar uses Orca's lifted look: the current row has a translucent wash and faint border. Search and fixed navigation precede the scrolling list; New session is first. Project tiles use initials and a fixed token palette. Project view has a pinned section, project groups in manual order (pinned projects first), and projectless Sessions below in a Recents section (D-37). Sessions within groups are newest started first; activity does not reorder them. Project names and Session titles share size, weight and indentation; space separates groups without guide lines. Top-level sections use uppercase category labels and spacing, not hairlines.

A Session row has title, state and relative activity time on the first line; branch/worktree identity, child count, model and model-maker mark on the second. Idle has no state icon. Pinned rows omit the Project. A Project group header is tile and name only, with no count or chevron; clicking it folds the group, and the tile aligns with the section label ([D-37](../decisions.md#d-37-project-groups-recents-approval-options-and-launch-connection)). Sessions without a Project sit in a Recents section below Projects. New projectless Sessions use app-managed workspaces without a folder picker (D-39); existing workspaces remain. Adoption into an existing Project previews and merges files into its root with conflict choices. The connected move design is still pending; the center action bar stays title-less.

Activity view is planned, not connected: a setting chooses Projects or Activity and the Activity order; ⌘1/⌘2 switch views. Last activity groups by date with working Sessions separately; attention groups into Needs you, Working and Recent, with errors ahead of pending approvals. Remaining priorities and some child/worktree details need design. Activity cards show Project and state/time, a prominent title, one truncated status/reply line, then branch, child count, model and mark. Child Requests surface on the parent. See `components/session-list/` fixtures and [Orca mapping](../reference/orca-screens.md).

## Conversation and Requests

Expanded command output has a quiet Copy output icon for the full retained value,
including any existing byte-loss notice. It keeps the bounded inner scroll and
reserves space for the icon. The command-output success/failure/drop fixtures
are pending owner acceptance; no body-part navigator is added.

The Session title and status live in its sidebar row. The center has a thin, **title-less** action bar with right-aligned changes, fork and more icons; the row menu repeats the actions. Only supported actions appear. A settled Turn bar shows duration and, when supplied, model and token count; a model switch is a one-line notice. The expired Request receipt says “No longer answerable”. The composer stays below a pending Request; planned queue/steer availability follows provider capabilities and the Request takes focus when it appears. See `components/session-timeline/` and `components/session-requests/` fixtures.

## New Session and composer

D-43 removes the Current work, Next turn and unavailable-steering explanation
paragraphs above the composer and the duplicate ordinary Working activity line.
Keep the Turn status and actionable Stop/queue/Resume and guidance
receipts; the model/options controls already provide the relevant choices.

New Session uses the empty conversation view with launch controls above the composer; sending the first message starts it. The model-maker mark appears in the model pill and each picker model; an instance name is a group heading only when multiple instances of that provider exist. Plan mode has a visible toolbar button and shortcut when supported. Typing `/` at the draft start opens provider Skills and Sphyrna commands; a selected skill becomes a pill. The exact Sphyrna commands remain undecided. See `components/new-session/` and `components/composer/` fixtures.

The connected mode controls use provider-native choices under D-44. Selection
applies to the next accepted message; an in-flight change disables the controls
and Send until its engine receipt arrives. Codex Plan retains its selected
sandbox. Claude Plan labels the effective permission as Plan and explains the
saved execution permission inside the menu. Selecting an execution permission
leaves Claude Plan. The existing Plan button and ⇧⌘P shortcut use the same
configuration command. New work-mode fixtures remain provisional pending owner
acceptance; comparison evidence is in the [checkpoint](ui-implementation-checkpoint.md#gen-15-and-gen-19-work-mode-controls).

## Paging interactions and visual drafts

D-38's clarification rejects the broad eight-state draft. The intended flow
opens the latest 2–3 Turns; reaching the loaded top displays a small loading
message/spinner, then prepends the preceding Turn without moving the reading
anchor. No separate message/diff navigator or changed copy/approval UI is agreed.
The [replacement draft](paging-states.md) shows only this flow and still awaits
visual review; it does not replace the approved baseline.

## Planned surfaces and choices

- Changes shows current uncommitted workspace changes with compact Staged/Unstaged/New file labels, no Turn scope picker or rollup (D-43). The real read-only query/panel is connected; provider cards are separate receipts. Open/reopen, Refresh and settled work refresh the list; external edits are not continuously watched. Non-Git remains usable with an honest state; Initialize Git and detailed Git/branch actions are later. New workspace-changes fixtures are pending acceptance. Search is a centered ⌘K palette with recent Sessions when empty and Session/message results while typing.
- A thin status bar's chosen anatomy is settings and CPU/memory with a per-Session breakdown on the left, working Session count and Keep computer awake (On, Agent, Off) on the right. Resource usage (X16) and Keep awake (R7) are M2 under D-39; measurement and native lifecycle remain to be specified. M1 keeps settings access and working count.
- Appearance is connected; its choices are under [Retained detailed choices](#retained-detailed-choices). Accent choice is later. A new worktree chooses its base branch, defaulting to current. Provider-supported restart continuation is off by default and offers Continue now and Cancel during its countdown.
- Shortcuts: ⌘N new Session, ⌘K search, ⌘B sidebar, ⌘, settings, ⌘⇧D changes, ⇧⌘P plan mode, ⌘↑/⌘↓ previous/next Session, ⌘1/⌘2 sidebar view, Esc stop; Ctrl replaces ⌘ off macOS. Only implemented capabilities are offered.
- Session tags were dropped. The [inventory](../reference/t3code-inventory.md), specs and the Linear issues ([old identifier map](../backlog.md#old-identifiers)) govern scope and outstanding work; fixtures do not authorize future functionality.

## Retained detailed choices

These choices carry forward the latest approved design answers; they do not
expand the implementation scope above.

- Activity card title is `text-sm`, Project tile `size-4`, and the latest reply/status
  is one muted line. Planned working/attention/date orderings retain their separate
  anatomy. Child Sessions expand under their parent; idle has no state icon.
- The slash menu is above the composer, Commands before Skills, with mono tokens,
  description and skill scope. Arrows navigate, Enter/Tab chooses, Escape dismisses
  for that draft; Backspace at the start removes the last selected skill pill.
  Sphyrna commands (R8) are designed with Skills in M2; samples are not the final command set.
- Settings is a full page with General, Appearance, Session view, Notifications
  and Providers navigation, a breadcrumb/header close action and Escape dismissal.
  General contains sidebar view/order and separately specified Session policies.
  Session detail levels are reasoning Hidden/Folded/Open, tools and command output
  Folded/Open. Notifications has a master switch plus Work completes/Input is
  needed, disabled while the master is off. Provider rows show each instance's
  mark, command, readiness/version or missing/sign-in hint, and Check again.
- Transparency has Low 20%, Medium 40%, High 60% presets for how much shows through
  the sidebar; the conversation remains more opaque. A Material choice picks what the
  window shows behind translucent surfaces: Frosted (the system's sidebar material, the
  default) or Liquid Glass, which shows more of the desktop and reads lighter in dark
  mode (GEN-47). The window has no native title bar: the traffic lights sit on the
  sidebar header's line, in the inset the shell reserves, and the headers drag the
  window. Over a busy desktop, secondary text on a translucent
  surface moves toward the foreground so it keeps 4.5:1 at High. Neutral/Warm/Cool are
  the agreed token themes, not permission to introduce arbitrary palette values:
  Warm and Cool keep Neutral's lightness steps and add one quiet tint per mode.
  Appearance (System/Light/Dark, color theme, Motion System/Full/Reduced, both
  switches, the amount and the material) is saved and applied by the real app; Motion
  joined M1 in D-47. While both surfaces are opaque, a note says Amount and Material
  apply once one of them is translucent (pending owner acceptance, GEN-47).
- The UI system pass's bolder moves (GEN-63), approved in their fixtures on
  2026-11-16: an empty surface (the landing, New session) has one 20px title; the
  composer comes forward while it holds focus; a working Turn's "Working for …"
  line carries one soft shimmer; a dialog dims and softly blurs the app behind it;
  keys are drawn as keycaps (shortcut list, palette footer). The
  [style guide](STYLEGUIDE.md) owns how they are built.
- New worktree opens a searchable base-branch submenu, current branch first and
  marked current; the main row picks current, another selection closes the menu.
  Its trigger says New worktree from the selected branch.
- Planned automatic restart continuation is behind a General setting off by
  default. The agreed design shows Continuing in 10s with Continue now and Cancel;
  the engine owns timing and eligibility. Current explicit continuation never
  starts automatically merely because that fixture exists.
- Search results use Recent sessions for an empty query, otherwise Sessions and
  Messages with project/title/time and a two-line message snippet. Enter opens a
  Session at the matching message where applicable; the engine searches rather
  than client-only sample filtering. Find within the open Session still needs design.
- The resource popover has totals and per-live-Session rows (mark, title, CPU,
  memory); clicking one opens that Session. Working count hides at zero. Keep
  awake's On/Agent/Off menu follows the approved concept; Agent is active only
  while a Turn runs. Both are assigned to M2 (D-39); implementation/spec gaps are tracked as [GEN-44](https://linear.app/gencberke/issue/GEN-44).

## Fixture entry points

These paths locate the existing designs; they are not a newly approved revision.
The parity pass records named exports, reference version and owner approval.

- [Session row](../../apps/desktop/src/components/session-list/session-row.fixture.tsx)
  and [Session card](../../apps/desktop/src/components/session-list/session-card.fixture.tsx)
- [Composer](../../apps/desktop/src/components/composer/composer.fixture.tsx)
- [Turn flow](../../apps/desktop/src/components/session-timeline/session-turn.fixture.tsx)
  and [grouped work](../../apps/desktop/src/components/session-timeline/tool-run.fixture.tsx)
- [Approval](../../apps/desktop/src/components/session-requests/approval-card.fixture.tsx)
- [Launch connection](../../apps/desktop/src/components/new-session/launch-connection.fixture.tsx)

Legacy source comments referring to the numbered answers in `orca-screens.md`
point to the preserved [answer record](../archive/ui-design-answers-2026-11-13.md).
The current rules are here and in the style guide; answer 20's monochrome
model-maker marks supersede answer 2b's brand colors.
