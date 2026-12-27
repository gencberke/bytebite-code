# ByteBite Code surfaces

These are the owner's current surface choices. The [style guide](STYLEGUIDE.md) owns general visual rules; the [parity checkpoint](ui-implementation-checkpoint.md) pins approved designs. Use [app evidence](../workflows/ui-parity.md#review-screenshots) to verify actual behavior. The original answers and their revisions are preserved in [the archive](../archive/ui-design-answers-2026-11-13.md).

The [original baseline](../decisions.md#d-53-capys-frame-and-a-tone-based-design-system)
was accepted on [GEN-130](https://linear.app/gencberke/issue/GEN-130).
Use the current decisions below for each state.

## App icon

[Akıntı](../decisions.md#d-87-the-high-contrast-hammerhead-icon) shows the hammerhead
turning under the surface, viewed obliquely from above. Light picks out the
head, fins and tail against dark water. Preserve this framing across the
macOS appearances and the [static exports](STYLEGUIDE.md#identity).

## Shell and sidebar

Remote Session tabs show the host device immediately after the provider mark.
The Session inspector names the environment for both local and remote work.
It opens as a narrow card in the main frame's tone, its sections parted by
space rather than rules (owner, 2026-12-27).
Reconnecting replaces the device mark with a spinner. A known offline host
has a dimmed mark. After reconnecting, a green check appears for three seconds,
then the device mark returns. A healthy connection needs no status text.

[GEN-316](https://linear.app/gencberke/issue/GEN-316), selected December 13.
Use the Tasks ring across Session rows, cards, tabs and search results.
Working, background and failed use a yellow, grey and red center respectively.
Done uses a green check, Error a red cross, approval an orange lock, answer
an orange question mark, paused a grey pause and limited a warning clock.
Only the current tab's working dot pulses once. Preserve the state's accessible
name and the existing read timeout. Pending operations use a still clock.

Back and Forward move only when the destination opens. While a selection
is pending, keep the previous position. A refusal leaves both directions
intact. If a later selection wins, record only the place actually opened.
Keep the current tab and keyboard focus until its neighbor opens. A refused
New session tab leaves the next sidebar selection in the current tab.

Sidebar and tab labels resist text selection. Dragging a Session hides the
preview and cannot start a text selection across the window. Title fields and
conversation text stay selectable outside the gesture. Dragging a Session to the tab strip shows an insertion
mark and opens or moves its tab there. Dragging a tab within its strip reorders it in place.

**Pending multi-Session design** ([GEN-366](https://linear.app/gencberke/issue/GEN-366),
[GEN-367](https://linear.app/gencberke/issue/GEN-367)). Keep the single-pane
main frame's top row. With two panes, put each strip and its Session actions directly
above its conversation. A short underline identifies the focused current tab.
Use a hairline between conversations, a translucent fill and focus
outline for the proposed half (or the whole pane when two are open), and the
same outline around a Composer that can receive a link. Tools in a pane narrow
its conversation as in the single window, down to 200px each. A pane under
400px shows the tools in place of the conversation until they close. The
temporary sidebar comes in from the left with the existing footer. The
anchored preview puts state, model and time above two lines of prompt and
three of reply. The reference shows the local title with the chat mark
and a remove button in drafts. See [navigation](../specs/projects-and-sessions.md#multi-session-navigation).

The window has two full-height parts (owner, 2026-12-25, after the Claude and Codex apps): the sidebar on a darker chrome, and the main frame, flush with the window's top, right and bottom edges and set off by a step of tone alone. No bar crosses both; each has its own top row on one line. The sidebar's holds the traffic lights and the sidebar toggle, then at its right edge Back and Forward through the places opened in this window (D-59). The main frame's holds the Session tabs and the Session's actions. The optional side panel stands beside the main frame at full height, in the main frame's tone, parted from it by a hairline alone (owner, 2026-12-27). On Windows and Linux the app draws [window controls](../plans/windows-frame.md) in the top right corner. The row that reaches that corner makes room for them. When the sidebar is hidden, its controls stay in place at the start of the main frame's row, with Back and Forward beside the toggle. In a split, each pane carries its own row and a hairline parts the panes; there and in the Dashboard the frame's own row shows only while the sidebar is hidden. After Codex (owner, 2026-11-23), the sidebar opens under its controls with the app's name, ByteBite Code, in `text-title`, and at its right the search icon; the New session row follows. The search icon opens the Session palette. The sidebar's current row is a soft fill without a border. A Project is a monochrome folder, open while its group is unfolded (after Codex, owner 2026-11-23). Project view has a pinned section, project groups in manual order (pinned projects first), and projectless Sessions below in a Recents section (D-37). Sessions within groups are newest started first; activity does not reorder them. A Project or Recents lists its newest five Sessions, then a quiet Show N more row that reveals the rest 25 at a time, and once more than five show, Show less; the selected Session and any that needs the user, is at work (background tasks included), has a held queue or failed unread stay listed past the five, and Pinned has no limit. How many each group shows lasts while the sidebar is shown (after T3 Code's settled shelf; [GEN-290](https://linear.app/gencberke/issue/GEN-290)); folded Projects and Recents are remembered on the device (owner, 2026-12-25, [#10](https://github.com/gencberke/bytebite-code/pull/10)). Project names and Session titles share size, weight and indentation; space separates groups without guide lines. Top-level sections use sentence-case headings and spacing, not hairlines. The project groups have no heading of their own: the Projects tab names them, and its row ends with Add project where Activity has its settings (owner, 2026-12-27). The Recents heading folds its Sessions as a Project bar does; without a folder to show it, a chevron beside the label says whether it is open (owner, 2026-12-25, [#5](https://github.com/gencberke/bytebite-code/issues/5)). The status bar is the sidebar's foot, one row of icons after Capy's; with the sidebar hidden the icons group at the lower left of the main panel without moving the composer up. They stack vertically when the panel is too narrow for a row beside the composer.

The Session tabs in a single pane are one strip. A tab shows its provider's mark, the Session's title fading at its end as a sidebar row's does, and at its end the Session's state as the row's icon, by the row's rules (owner, 2026-12-03). With a pointer, its close button and "···" show only while the tab is hovered, keyboard-focused or its menu is open, in the state's place. The New session draft is one tab at most. Choosing a Session anywhere shows it in its open tab, otherwise in place of the current tab; + opens the draft in a new tab beside it. Closing the current tab selects the tab that takes its place, else the one before; the strip is never empty. Tabs are view state ([Projects and Sessions](../specs/projects-and-sessions.md#ui)).

A Session row in Projects view is one line: the harness mark, the title, then its state as an icon alone, with no latest Turn. Project rows have no age. An Activity card shows its last activity time before the state on the top line (GEN-407). Neither view shows a state label; the icon's name is for assistive technology (owner, 2026-12-03, [GEN-290](https://linear.app/gencberke/issue/GEN-290)). Under a Project the mark starts at the Project name's edge. A child count, when a Session has children, sits before the state. A Session whose Turn ended while subagents or delegated children still run shows Working (owner, 2026-12-22, GEN-319). Working, an approval or a question keep their mark while they last, read or not. So does a held queue: when Stop, a failure or a restart pauses a queue that still has messages (D-51), the Session shows Queue paused, the circled pause glyph in the secondary text step, until Resume; it ranks below a Request, a working Turn and Failed (a failure also holds the queue; the row says Failed and the open Session's queue says Queue paused) and above agents still at work after their Turn and Done ([GEN-245](https://linear.app/gencberke/issue/GEN-245); T3 Code's sidebar has no such state). Done and Failed are news: their mark stays while the Session is unread and goes 30 seconds after it is read, or after it finished if it was read already, after T3 Code's unseen completion ([GEN-258](https://linear.app/gencberke/issue/GEN-258), GEN-290). Titles, project names and the Activity card's last line fade out at their end instead of ending in an ellipsis, after the Codex sidebar ([GEN-259](https://linear.app/gencberke/issue/GEN-259)). Idle has no state icon. Pinned rows omit the Project. A Project group header shows folder and name at rest (no count or chevron), with New session and Project actions revealed on hover/focus; clicking it folds the group, and the folder aligns with the section label ([D-37](../decisions.md#d-37-project-groups-recents-approval-options-and-launch-connection)). Sessions without a Project sit in a Recents section below Projects. New projectless Sessions use app-managed workspaces without a folder picker (D-39). The Project picker shows “Without a project”. The saved Session shows its workspace path above the conversation. Existing workspaces remain. The mock adoption design previews a merge into an existing Project, with conflict choices. That move is deferred beyond M1 (D-41). The center action bar stays title-less.

Closing the last window keeps work running by default and shows the same window again from the Dock ([GEN-76](https://linear.app/gencberke/issue/GEN-76), [spec](../specs/window-close-and-quit.md)). With "Keep sessions running when the window closes" off, a close that would stop live work asks first in a dialog: "Stop running work and quit?", Cancel and a destructive Quit, after the dialog recipe; Escape is Cancel and focus returns where it was. See the [dialog reference](ui-implementation-checkpoint.md).

Activity view ([GEN-77](https://linear.app/gencberke/issue/GEN-77), [spec](../specs/activity-view.md)): the Projects and Activity buttons above the list, ⌘1/⌘2 and Settings → General choose the view. Activity settings offers Attention and Last activity independently ([GEN-400](https://linear.app/gencberke/issue/GEN-400)). Attention puts Needs you above Working. Done follows Working with a count and holds each card while its Done mark is visible. Last activity divides the remaining Sessions by day in place of Recent. The menu stays open after each check and saves the choices. The [compact layout](https://linear.app/gencberke/issue/GEN-407) keeps one control above Activity: the device menu, once the list holds several computers. The other filters live in Activity settings, whose button fills and counts them while any is set. A phone shows its device chips alone, with both groups on (owner, 2026-12-27). Cards put title, age and state on the first line. The second names the Project, computer and any linked worktree with the child count and harness at the end. Narrow cards separate Project and computer with a dot. Hover or focus for the latest Turn. A card without a Project says "Without a project" in the Project's place. Child Requests surface on the parent. See the [Activity references](ui-implementation-checkpoint.md). See [Orca mapping](../reference/orca-screens.md).

Notification permission states were accepted on 2026-12-06 ([GEN-41](https://linear.app/gencberke/issue/GEN-41), [spec](../specs/notifications.md)): Settings → Notifications shows the approved master switch and the Work completes and Input is needed switches with their saved values. Turning it on while macOS asks shows a still clock beside the busy switch and "Asking macOS for permission…"; a denied permission puts how to allow it (System Settings › Notifications › ByteBite Code) in the master row's description, also when it is withdrawn while on; a build that cannot notify shows only the master row with "Unavailable in this build" and no switch. The fixture `settings/notification-settings` holds them with alternatives for each (a note under the rows or a warning above the group; disabled rows or the group's description; the switch shown on, or a still clock in its place). A click on a notification for a Session that no longer exists opens New session with the existing action error notice, "The session from this notification no longer exists."

A usage-limit stop is connected ([GEN-72](https://linear.app/gencberke/issue/GEN-72), [spec](../specs/limit-recovery.md)): the limited Turn shows one faint line, the owner's choice, with the reset in local time and Resume and Resume at reset inline, or Resumes at with Resume now and Cancel while armed; the row and card show the Usage glyph in the warning tone and the Session stays in Needs you; Settings → Sessions adds the switch "Resume after usage limits", off by default. See the [checkpoint](ui-implementation-checkpoint.md).

[GEN-334](https://linear.app/gencberke/issue/GEN-334) sidebar revision. See [acceptance scope](ui-implementation-checkpoint.md#scope-of-december-acceptance).
Use one rounded sidebar accent behind the Archived heading and its expanded list, inset to match the sidebar rows. Activity cards
reveal Archive and the menu in place of the state and age on hover or focus.
See [sidebar actions](../specs/session-archive.md#ui) for the two IDs.
After the user archives a Session, the Archived heading offers Undo for a few seconds.

Session archive was accepted on 2026-12-05 ([GEN-45](https://linear.app/gencberke/issue/GEN-45), [spec](../specs/session-archive.md)): Archive sits in its own group before Delete in every Session menu, and an archived Session leaves both active lists and moves to the fixed, collapsible Archived section above the sidebar footer (GEN-310). Open reads the Session and Restore returns it to the active list. The sidebar and Settings share a paged archive. On either surface, a refusal shows where other sidebar action failures show. Settings → Archive contains independent archive and deletion period menus ([GEN-335](https://linear.app/gencberke/issue/GEN-335), pending visual review) and Archived sessions (title, Project and archive time, newest first, Show more, and Open and Restore on each row); these choices are proposed, built as the default. An archived Session opened to read keeps its history and offers Restore in place of sending. The original composites are `session-list/session-archive` and `settings/session-archive-settings`.

## Extensions

[Behavior](../specs/extensions.md) · [Visual reference](ui-implementation-checkpoint.md#extensions).

Open the page from the sidebar below Dashboard, outside the Session tabs.
Keep the header, local search and task collections. Separate Discover,
Installed and Updates. Group entries under Plugins, MCP servers and Skills.
Installed starts with All projects, All harnesses and All types together.
Show overlapping harness marks with their scope on hover and focus. Keep
ordinary defaults in details. A combined view has no bulk access switch.

## Dashboard

[First design, D-89](../decisions.md#d-89-keep-recent-project-recaps-visible-while-asking-questions)
· [Visual reference](ui-implementation-checkpoint.md#dashboard).

- Keep the New session and Dashboard shortcuts visible in the sidebar.
  Dashboard uses Cmd+D on macOS and Ctrl+D elsewhere. Include Dashboard in
  Search and actions and the keyboard reference.
- The conversation leads. In both layouts the composer stays at the foot,
  the conversation takes the height above it and scrolls in its own area.
  Settings → Dashboard shows the two layout diagrams with a description.
  Both share one chat and draft.
- Before the first question, Overview shows Recent work for the last
  seven days. Each Project has a recap excerpt or a labeled latest Session
  preview, plus a link to a Session needing attention or its latest Session.
  The right column lists Projects with Session counts and waiting and
  working counts where applicable. Either Project entry opens the full
  recap in the conversation and points the next question at it. A chip in
  the composer names the Project and removes it.
- Reading & chat puts the full recap on the left. Before the first
  question, show that Project's latest Sessions in the conversation area.
  Project chips in the header switch both.
- Both columns have three independently scrolling sections. Projects or
  the reader sits above Sessions, with Usage at the foot. Resize the inner
  edge by dragging or with the arrow keys. Remember each layout's width.
  In narrow windows put Projects or the reader and Sessions side by side
  above Usage, all above chat. Omit the bars and week's estimate there.
- Keep Usage in view in both layouts: each provider's tightest limit and the
  week's estimate. The heading folds it to the tightest limit of all, such as
  Codex 42% left. The readings open the full panel. Remember the fold.
- Sessions shows All by default. Group Needs you and To review under
  Waiting for you when present. Follow with the remaining Sessions by
  latest activity, without duplicates. The filter beside Sessions offers
  All, Needs you, To review, Working and Done with counts. Offer a local
  search across Project names, Session titles and previews.
- Under a reply, offer Save to notes. Add Open session and Message session
  when the answer concerns one Project.
- Use the Session card composer for a multiline question.
  Enter asks or requests a draft. Shift+Enter starts a new line.
- With Provider colors on, use the full-color Antigravity mark, coral Claude, a
  theme-contrasting OpenAI mark and the two-tone OpenCode mark. Stack
  daily bars by provider using Antigravity blue, Claude coral, foreground
  for Codex and gray for OpenCode. Show week shares by name and daily
  amounts and shares on hover and keyboard focus. Label today. Keep normal
  remaining-limit meters neutral. Use the same critical threshold
  as Settings (10% or less on any meter in the window).
- Projects cover the last seven days of activity. Older Projects remain
  available by asking for them by name.
- Show suggested questions above the empty composer. Keep one
  conversation. When only a recap is open, Overview returns to Recent work
  and keeps the unsent question. Once there are replies, Clear chat resets
  the conversation and question and leaves recaps, notes and Sessions intact.
  Offer a brief undo. Notes shows its count, supports adding and deleting notes
  and can save a reply. Show which notes informed an answer.
- Use the composer model picker beside @ Session and Notes. Browse ready
  accounts, search models and adjust reasoning effort. Dashboard keeps its
  selection separate from the Session composer. Clear model removes the choice.
- Use @ Session for a draft or one direct send
  to a chosen Session. Settings → Dashboard holds the same layout, model
  and effort choices and controls [automatic recap](../specs/dashboard.md).
- The full Usage panel shows remaining subscription limits and a seven-day
  chart that switches between tokens and estimated API cost.

## First run

An empty store opens the first run before the app, on the app's own chrome and
inset panel. The steps keep to a column on the left and New session's ocean
scene stays open on the right through all of them, moving under the Motion
setting. Without WebGL 2 the glow stands there, with the still hammerhead where
it fits whole. The
owner chose this layout on 2026-12-22 (B, from the pictures at `0c951e25`,
[GEN-355](https://linear.app/gencberke/issue/GEN-355)); the owner
accepted the built screens at `baf6cffe` the same day. It replaces the centered design of
[GEN-82](https://linear.app/gencberke/issue/GEN-82).

The step list marks the current page. Welcome leads to Agents, then Account
when remote access is available, then Basics with Theme, Color theme and
Preferred editor. A step change moves focus to the new step's heading. Only the step's content scrolls, so Back and the way on stay in reach in the
smallest window.

The agents step gives each agent one line in one card: its mark, its status in
the words Settings uses, the one action it needs (Sign in, Cancel, Try again, or
Install) and Remove. Install starts the [provider installer](../specs/provider-checks.md#provider-installation).
The row offers Cancel while it runs. A failure shows the reason, Try again,
the official guide and a copyable command where available. A custom executable
path stays under the user's control. Check again sits under the card,
with a + button for each removed agent, so removal needs no confirmation
([GEN-352](https://linear.app/gencberke/issue/GEN-352), accepted 2026-12-22).
One ready agent enables Continue, also while others are still checking; with
none, the step offers Continue without an agent.

Account offers registration, existing sign-in and Skip for now. An account
is optional for local work. A one-time recovery code requires acknowledgement
before leaving the step. Naming the computer and allowing connections reuse
Remote access settings. Phone pairing is offered when connections are allowed.

Every choice saves at once and stays in Settings. Finishing records the first
run in the settings store and opens the New session canvas; it never shows
again. The window leaves the first run only once finishing is saved; a failed
save stays on the step with its reason in a row error's line and the same button
tries again (`onboarding/onboarding:basicsSaveFailed`,
[GEN-245](https://linear.app/gencberke/issue/GEN-245)).

## Conversation and Requests

[Visual replies](../specs/visual-replies.md) use the conversation width and
the code inset with its source and copy controls. A diagram opens on click.
A visual has local inputs and a larger view. A [linked page](../specs/visual-replies.md#linked-pages)
runs on the same inset at a fixed height, and **Expand** fills the window with it
(`linkedPage`, provisional for [GEN-363](https://linear.app/gencberke/issue/GEN-363)). [Linked audio](../specs/visual-replies.md#linked-audio)
plays from a compact rounded player on the same inset (`linkedAudio`, pending owner review). Tables stay on the canvas with
Expand visible. Reveal Markdown and CSV on hover or keyboard focus. Keep
them visible on touch devices and in the expanded table. Ask in chat appears over selected answer text. Its popover is a small composer: two quiet lines of the passage, a field that grows with the comment and a round add button. The card is the field, so it draws no inner box. The passage stays marked in the reply
(`quote-editor.fixture.tsx`, provisional for [GEN-365](https://linear.app/gencberke/issue/GEN-365)).
Saved quotes wrap above the draft with a muted excerpt, comment and remove control. Click a quote to edit its comment.
The `visualReply` and `technicalReply` examples in `chat-markdown.fixture.tsx`
illustrate [GEN-357](https://linear.app/gencberke/issue/GEN-357).

Turns show only their time, so a faint centered line names each new day: Today,
Yesterday or the date. The conversation's first Turn has one when it is not
today's or when it follows a fork's inherited Turns, which have none (`session-timeline/session-turn:acrossDays`). From an hour on, a
duration reads “1h 15m”.

The live Turn starts with still, left-aligned text alone, such as “Working for
12s”. Only a failed or limited Turn carries a mark. Show provider
reasoning as “Thinking”, including the Session view setting. Fold consecutive
thoughts and ordinary tool calls into a single summary between messages.
Opening it reveals the original order. Preserve detail preferences and show
failures, interruptions and declines on the folded group. Keep requests,
plans, file changes and subagents separate. A background command stands on
its own while it runs, then joins the group around it with the outcome it
really had (owner, 2026-12-26).
Keep live activity in the group from arrival through completion. On the same
header line show the latest running target and any distinct provider intent,
or “Thinking” for a streaming thought after tools. Keep parallel calls in
chronological order inside and update open rows in place.
Open a call to read its captured arguments above its output in the same well.
A shell command keeps its literal command there. A call without details has
no disclosure ([GEN-311](https://linear.app/gencberke/issue/GEN-311)).

A command's label names up to three steps of a chain and counts the rest, such as
“git status, rg exitCode, cargo test +2 more”. Setup steps like `cd` and `echo` are
left out. An MCP call names its server, tool and most telling input. Exit code and
duration appear when the provider reports them. A run counts a file once however
often it was read. Output reads as a terminal leaves it: no color codes, and only
the last state of a rewritten line. Compact JSON is indented. Copy output still
gives the saved text as the provider sent it.

Accepted by the owner on 2026-12-05 ([GEN-245](https://linear.app/gencberke/issue/GEN-245)):
when an open Session's provider account is signed out, missing or failing its
check, a warning above the composer says so in the provider version notice's
place and recipe (after T3 Code's provider status banner), with the check's own
reason, Open Settings (Settings → Providers) and Dismiss
(`session-timeline/plans-and-notices:providerStatus`). The New session draft's
setup error adds Open Settings beside Check when the provider itself failed
(`new-session/launch-connection:signedOut`).

Selecting a background task in Session details loads its Turn when it is outside
the current history window. The conversation holds that position and focuses
the task disclosure. If the Turn is missing, the inspector reports it and
preserves the current reading position.

A provider's own subagent is one row in the parent's Turn where it was
launched, as delivered under [GEN-68](https://linear.app/gencberke/issue/GEN-68)
and [GEN-308](https://linear.app/gencberke/issue/GEN-308)
([spec](../specs/provider-subagents.md)): its provider's mark with a state
badge, its reported role and title, and its state and elapsed time on the right.
Selecting the row opens the detail in the side panel's single Subagents tab.
It includes the brief, outcome, activity and what the provider cannot report.
The parent controls Stop. Back returns to the list. Chat reserves the second
line for the last completed public message, the labeled brief before it speaks,
or the settled outcome.

The owner selected option B for the panel on 2026-12-23
([GEN-319](https://linear.app/gencberke/issue/GEN-319)). The Subagents tab
has no idle outer divider. Counts sit above one list with waiting children first,
then running and settled work. The completed count says "done" if it includes
a child without a confirmed outcome or one that stopped. Each row keeps the
mark, medium-weight task name and duration on one line. Hover or keyboard
focus reveals a chevron beside the name. It points down while the report is open.
A muted line below names the child's model (provider if unavailable)
and effort. A pending request, stop status or live progress takes the effort's
place while the row is collapsed. Selecting a row opens one inset report with provider, state, a short excerpt when available
and `View activity`. Selecting it again folds it. Back from activity restores the
expanded row and the list position.
The pinned detail title wraps above a muted model ·
effort line. State and time sit at the top right, with a text-only
`Open session` action below for delegated children. It underlines on hover
and retains the keyboard focus ring. Missing fields are named in the tooltip.
When neither is available the line reads "Not reported". The brief uses an
inset. A reported result or failure appears in reading text before Activity
so the answer stays near the assignment even with a long tool history.
From a delegated child's second Turn on, Activity shows the conversation
instead of repeating the latest brief and result above it. Each prompt
precedes its work and reply. The panel follows new messages at the bottom
and pauses following while the reader scrolls back.
Children launched together share one header
with their counts and a stack of their marks, up to five; subagent lines
stand a step taller than transcript lines; a child that outlives its Turn stays in view under the
folded Turn as a subagent line, never as a background task. Several share
one header there too, folded at first so the reply stays in view. A group
the user folds or opens stays that way for the app run, through scrolling,
Session switches and the end of the Turn (owner, 2026-12-22). The Session
popover counts the subagents next to Changes and opens the tab; one running
after its Turn lights the popover trigger. A child's
approval or question takes the shared card in the composer's place with the
child's name. Fixtures: `session-timeline/child-work`, and
`session-inspector/session-inspector` (`subagents`).

A delegated child's events inside its parent's working Turn leave a line
only for what the parent's agent received
([GEN-69](https://linear.app/gencberke/issue/GEN-69), D-79; the owner's
choice C of 2026-12-08, "cleaner", over a line for every event in the work
or kept below it): a message the child sent on the way is one line of the
child, its words after "reported" and cut where the line ends, and a result
pushed into the Turn is the child's end line. Both stand in the work where
the agent received them, fold with it, and open the child in the Subagents
tab; neither is a message bubble. A report the parent's provider refused or
never confirmed says "report not delivered" or "report sent, delivery
unconfirmed" in the same place (proposed, built as the default). A Request
the child opens leaves no line of its own: the child's row and the shared
card show it. Fixture: `session-timeline/child-work:eventLinesReceivedC`.
See the [design checkpoint](ui-implementation-checkpoint.md) for the
installed reference and earlier comparisons.

For supported Codex and Claude Code MCP approvals the shared card displays
the app or connector name and the provider's message. An automatic decline
appears in the conversation with its reason. The connector states await
owner acceptance.

Approval receipts fold with the Turn’s work when it settles. Expanding the
Turn shows each decision and status alongside its subject. Long subjects
start with a short preview. “Show full details” opens the complete text
with its line breaks in a bounded scrolling area. “Show less” folds it
again. Pending approval cards still show the full subject.

A question whose answer was sent and whose response path closed without
confirmation shows “Answer sent · Delivery unconfirmed” in its saved receipt.
The distinction is in the status line of the existing Request receipt.

A failed Turn with a provider process excerpt shows its summary in the usual
notice and reveals the excerpt through Details. The excerpt stays associated
with the Turn in saved history.

Expanded command output has a quiet Copy output icon for the full retained value,
including any existing byte-loss notice. It keeps the bounded inner scroll and
reserves space for the icon. The command-output success/failure/drop fixtures
are part of the baseline the owner accepted on 2026-11-20; no body-part navigator is added.

The Turn navigator sits halfway down the left side of the message column,
including when the sidebar is hidden. Each mark has a 40 × 16 px target.
The current Turn is bright and 16 px wide. Other marks stay 12 px wide.
Hover or keyboard focus previews the question and reply without moving the
marks or dimming the current Turn. Click or Enter goes to that Turn.
This refines the original [GEN-327](https://linear.app/gencberke/issue/GEN-327) design.

The Session title lives in its sidebar row and its tab, its status in both. The conversation has no header of its own: the side panel and fork icons sit at the right end of the main frame's top row. A Session's actions are behind the "···" on its tab, shown on hover and focus, and its sidebar row's menus repeat them; Quit is ⌘Q and the app menu (D-55). Only supported actions appear. The user's message is a borderless bubble. A Turn is headed by one quiet left-aligned line without rules ("Worked for 22s · GPT-6.2 · 18k tokens", D-62); settled, it shows duration and, when supplied, model and token count, and its chevron folds the work. A Markdown table in a reply sits on the canvas with header and row rules and scrolls sideways when wider than the column; a folded tool run reads "Read 4 files, ran 2 commands"; a model switch is a one-line notice. The expired Request receipt says “No longer answerable”. The composer stays below a pending Request; planned queue/steer availability follows provider capabilities and the Request takes focus when it appears. See `components/session-timeline/` and `components/session-requests/` fixtures.

For [Session fork](../specs/session-fork.md) the owner chose A on December 8
([GEN-67](https://linear.app/gencberke/issue/GEN-67)). Fork from this response
appears after Copy and time on hover and focus. A faint line names the other
Session with Open inline. Inherited Turns keep their reply time without reply
actions. The owner deferred Bring back on December 22, retaining A for the
action and staged pill and B for the carried line. Fixtures:
`session-timeline/session-fork`, `composer/fork-transfer`, `session-view/bring-back`.

Inside a running Turn, a provider's “Context compacted” notice is a quiet
divider with inward chevrons. It folds with the work, as do settled questions.
Standalone compaction Turns use the same divider in every state but failed
([spec](../specs/idle-compaction.md#what-is-visible), awaiting the owner's look
on [GEN-73](https://linear.app/gencberke/issue/GEN-73)). It shows the elapsed
time while an automatic compaction runs (a manual one's Turn line already does)
and the tokens when reported; a failure is the toned notice with Details. An
automatic compaction is its notice alone, without a Turn line. Stop stays in
the composer (`session-timeline/compaction-notice`). Settings → Sessions has
"Compact idle sessions", a select row with While you're away, When you return
and Never (`settings/compaction-setting`).

The side panel starts closed and remembers each Session's visibility, ordered tabs and active tab across restarts. A single header holds the scrollable tab strip, New tab, tab actions and Close side panel. The tab strip and Changes follow A and New tab follows B (GEN-310). The panel shares the main frame's transparency. New tab keeps search at the top and centers the tools as one group in the remaining height, however many are available. Changes shows available line counts, Files the workspace name and Subagents their status. Recent paths only appear in search results. Search filters recent files, visible changes and files in loaded folder pages. ⌘⇧D opens or activates Changes, or hides the panel when Changes is already active. Files lists the workspace in pages, and a file opened from the tree or Changes has its own read-only tab. The viewer uses the editor surface and starts unwrapped. A conversation file link opens its file here by default, or in the preferred editor ([workspace files](../specs/workspace-files.md#implementation-slices-and-checks), slice 4). The approved comparison is `side-panel/panel-tabs` at `7c427ac`; the Open page's roomier tiles and the viewer's syntax colors (2026-11-25, owner request) await the owner's look.

[Side chat](../specs/side-chat.md) has one tab beside the main Session.
The [approved layout](ui-implementation-checkpoint.md#surface-references)
keeps the main draft in view. The side panel has its own timeline, composer
and Stop control. It shows the permissions and model inherited from the
main Session. Add to main draft places a
removable quote above the existing text. Closing the tab discards the chat
with a brief Undo action. Hiding the panel preserves it.

[GEN-397](https://linear.app/gencberke/issue/GEN-397) introduces compact
Files rows with visible extensions and aligned Git marks. Find a file,
Refresh and Collapse sit together below the tab strip. Tabs share their
icons with tools and tree rows. The open-tab list shows full paths when
the strip overflows. Documents flow vertically with quiet gaps. Expand file
centers the content over a dimmed workspace, without a frame. The title
and page controls recede while reading. Escape returns to the same tab.
The owner accepted these [macOS views](ui-implementation-checkpoint.md#surface-references)
at `30466021` on 2026-12-26. See [local previews](../specs/workspace-files.md#local-previews-and-focus-gen-397).

## New Session and composer

D-43 removes the Current work, Next turn and unavailable-steering explanation
paragraphs above the composer and the duplicate ordinary Working activity line.
Keep the Turn status and actionable Stop/queue/Resume; the model/options
controls already provide the relevant choices. Guidance sent into a working Turn
has no receipt on the composer: it is the user's message among that Turn's work,
folds with it behind "Worked for", and says under it when it was not delivered
and why (owner, 2026-11-27; `session-timeline/user-message:steerDelivery`).
D-55 brought a working line back; the owner removed it again on 2026-11-27, so a
working Turn says so only in its line above the work. D-55 also keeps Stop in the composer while a draft is written
(no separate Stop above it) and drops the launch's Connection details row
([GEN-140](https://linear.app/gencberke/issue/GEN-140)).

On New session, “Welcome back”, or how many Sessions need the user as a link to the next one (pending review), and the headline question sit over the scene
chosen in Settings → Scene, the ocean by default (D-68, D-98); where it cannot be drawn, the still Turn hammerhead, a soft glow
and a dot texture stand in. Sending the first message starts the Session. The
composer holds Attach and a round Send control. Stop takes Send's place during work.
When the working Turn cannot take the draft (for example the model catalog is
unavailable for Queue), Enter keeps the draft and says why in a status line in
the draft's column, and Stop's tooltip names the same reason
([GEN-172](https://linear.app/gencberke/issue/GEN-172); fixture
`composer/work-control:queueUnavailable`).
An idle Session that cannot send says why the same way on Enter (GEN-285),
except for a short wait, whose progress shows in the send slot.
Stop shows the Stopping clock from the click, before the engine's update
arrives (fixture `composer/work-control:stopRequested`).
The draft reads at message prose's size on a proportional line, and its
attachments and skill pills sit above it on the text's leading edge. A ready
image shows a thumbnail of the prepared image; a file, or an image whose
thumbnail could not be made, keeps its icon (owner, 2026-11-29,
[GEN-281](https://linear.app/gencberke/issue/GEN-281)).
The same slot shows a disabled progress control while a send is waiting for
its receipt or a settled Turn is releasing its runtime. The draft stays visible.
Composer A (GEN-310) has the draft across the top, then Attach, permissions,
model and the separated round Send or Stop. At tight widths hide the permission
label, effort and provider mark before the model name. Requests and queued
messages share tray B, with their actions above the draft.
New session's headline names the place and the branch, "What should we work on
in ledger-api on main?", the branch quieter, and each underlined word opens its
picker: the Project picker, and in a Git folder the branch picker, whose pick
waits for the first message. Without a Project it asks "…without a project?",
and before a folder is chosen the choice follows the question. In an open
Session the folder and its checkout (branch, detached HEAD or worktree) are in
the Session details' Workspace row, where the checkout label opens the branch
picker: search, the local branches with the current one checked, and "Create
branch <name>" for a new name; while the Session's own Turn works the label is
disabled ([branch switching](../specs/branch-switching.md), D-65). The context
is in the details' Model section.

Session worktree controls were accepted on 2026-12-06
([GEN-74](https://linear.app/gencberke/issue/GEN-74),
[spec](../specs/session-worktrees.md)). In a Git folder the headline's
checkout word opens the workspace menu (design A): "on main" for the current
checkout, whose row opens its branches as the branch picker does; "in a new
worktree from main", whose row opens the base branches, current first; or
"in <folder name>" for an existing worktree, listed with its branch. The first
Turn of a new worktree says "Creating worktree" until the provider starts,
and a failed creation says why on the Turn (design (c)). Session details show
the worktree's mark, folder name and branch on one row (design (a)). Deleting a
Session in a worktree offers "Also remove the worktree" off by default; ticked,
a warning counts the files that will be lost and the button reads "Delete and
remove worktree"; a worktree another Session uses is named and kept (dialog A).
Pending fixtures: `new-session/new-session:workspaceMenuA*` (B and C beside
them for comparison), `session-inspector/session-inspector:worktreeInline`
(`worktreeTwoLines` for comparison, `worktreeUnavailable`, `worktreeCreating`,
`worktreeNotCreated`),
`session-timeline/session-turn:creatingWorktree` and `worktreeNotCreated`,
and `session-list/session-menu:deleteWorktree*` (B and C for comparison). The model chip
shows the whole effort; a long model name shortens first. The harness has no
chip of its own: the model picker has a narrow strip of harness marks on its
left, and the list beside it shows the chosen harness's models under its name
(owner choice 2026-11-22, [GEN-192](https://linear.app/gencberke/issue/GEN-192)).
The picker opens on the current model’s effort and options when available.
Choosing the model name opens the searchable list. A model with no settings
opens directly on the list.
On New session any available harness can be picked; an unavailable one stays
in the strip, dimmed, and choosing it shows its reason in place of the models.
Two instances of one provider share a mark; the tooltip and the heading name
them. A started Session shows only its own mark, with a note that another
harness needs a new session (D-6). Available choices
remain reachable when the row wraps. [Approved design](../decisions.md#d-57-adopt-the-pill-composer-new-session-canvas-and-solid-app-icon).

At the minimum window width, opening the side panel reserves 240px for the
conversation so the text field, Attach and Stop stay within reach. Each panel
returns to its chosen width when space permits. As the composer narrows, the
permission label gives way first, leaving its icon. The model keeps its name
and effort as long as they fit, then drops the effort, and last the name,
leaving the provider mark (owner, 2026-12-23; `composer/composer-responsive:narrowing`).

The composer floats over the transcript: the transcript runs on beneath it and fades out along the panel's foot, its end stopping clear of the composer. The composer is a pane with a light rim and sheen along its top, opaque by default; the Transparency setting (Appearance › Transparency) turns it into liquid glass at the chosen amount. The running Turn's collapsible task list follows the latest message. When the latest Turn ends with unfinished steps its list stays there, below the reply; its current step reads as in progress while subagents of that Turn still run, and as not reported otherwise. A completed list, and any earlier Turn's, is inside Worked for. The list folds in every place and keeps the user's choice for the app run (owner, 2026-12-22, GEN-319). Written Plans stay in the conversation when work is folded. The model-maker mark appears in the model chip and each picker model; an instance name is a group heading only when multiple instances of that provider exist. There is no Plan control (D-60). Typing `/` at the draft start opens the Session provider's own commands and Skills, and after whitespace its Skills only ([slash menu](../specs/slash-menu.md), GEN-75); a chosen command becomes plain text and a chosen Skill a pill. ByteBite Code adds no commands of its own (R8 is out of M2). See `components/new-session/` and `components/composer/` fixtures.

The queue sits on the composer in the shared request tray ([GEN-294](https://linear.app/gencberke/issue/GEN-294)). A header names it, "Queued" with its count, and folds it; folded, it shows the count and the next message, and the choice holds for the app run, across new messages and Session switches. Each message is a `bg-card` row inside the `bg-inset` list with up to two lines of its text, its images as 32px thumbnails (files by name) and its model · effort · access on a quiet line; the list keeps its height and scrolls. A row offers Steer while a Turn works, Edit and Delete. A control that cannot act stays, disabled, with its reason in the tooltip; with Steer chosen as the follow-up, a message Enter queued instead says why on its quiet line ([GEN-292](https://linear.app/gencberke/issue/GEN-292)). Edit loads the message into the composer, which names the edit with Cancel while the row says "Editing in the composer" ([GEN-293](https://linear.app/gencberke/issue/GEN-293)). Resume shows the static clock (`PendingIcon`) until the queue moves; a queue that pauses again at once says it was tried just now and why. A message held for background tasks names the running task. Fixtures: `composer/work-control` (`queueOne`, `queueThree`, `queueMany`, `queueCollapsed`, `queueEditing`, `queueInsteadOfSteer`, `queueSteerNotReady`, `queueThumbnails`, `resuming`, `resumeTriedAgain`) and `composer/held-queued-messages`.

The composer offers no choice to compact first (D-78): a message to a stale
Session waits in the queue tray behind the compaction, and Send keeps its
name. While a compaction runs, a queued message offers no Steer and waits for
it to finish ([GEN-73](https://linear.app/gencberke/issue/GEN-73), the owner,
2026-12-08).

A lost Send or Queue reply keeps the draft in place. Enter retries the unchanged draft through the existing composer. The toolbar keeps its regular Send or Stop control.

The connected mode controls use provider-native choices under D-44. Selection
applies to the next accepted message; an in-flight change disables the controls
and Send until its engine receipt arrives. Plan has no control (D-60); a
Session saved in Plan labels its permission as Plan and explains the saved
execution permission inside the menu, and choosing any permission leaves Plan.
Codex Plan retains its selected sandbox. The work-mode fixtures were accepted with the
baseline on 2026-11-20. See the [GEN-130 comparison](https://linear.app/gencberke/issue/GEN-130)
and the [GEN-19 behavior result](https://linear.app/gencberke/issue/GEN-19).

## Paging interactions and visual drafts

D-38's clarification rejects the broad eight-state draft. The intended flow
opens the latest 2–3 Turns; reaching the loaded top displays a small loading
message and clock, then prepends the preceding Turn without moving the reading
anchor. No separate message/diff navigator or changed copy/approval UI is agreed.
The [historical preview](paging-states.md) shows that flow. The accepted scope
is on [GEN-11](https://linear.app/gencberke/issue/GEN-11), with later visual
revisions in the [checkpoint](ui-implementation-checkpoint.md).

## Planned surfaces and choices

General's **Workspace** group holds the rows of the accepted `settings/file-link-settings`
drawing. Conversation file links default to the side panel's read-only viewer,
and can use the preferred editor directly. Verified workspace images in replies
use `session-timeline/pending-turn:imageThumbnail` and `imageExpanded`. Unavailable
images leave their alternative text in the reply. The native comparison for
these connected states remains open.

Expanded images in replies, attachments and Files share one frameless viewer
([GEN-343](https://linear.app/gencberke/issue/GEN-343), direction requested
2026-12-23). Fit the whole image against the dimmed
window with breathing room on all sides. Keep Close in the top right. Pointer
movement, Tab or gallery navigation reveals the title and file information
over a dark fade at the top without moving the image. Let the information
fade when idle and keep it readable while the pointer is over it.

- Changes shows current uncommitted workspace changes grouped under Conflicts, Staged, Unstaged and Untracked headings, no Turn scope picker or rollup (D-43). The headings replace the label each row repeated (2026-12-05, [GEN-296](https://linear.app/gencberke/issue/GEN-296)); an expanded file mounts its diff only while it is near the visible part of the list. The real read-only query/panel is connected; provider cards are separate receipts. Open/reopen, Refresh, a Session switch, window focus and settled work refresh the list, and a switch keeps showing that Session's last list while it reads; external edits are not continuously watched. Non-Git remains usable with an honest state; Initialize Git and detailed Git/branch actions are later. The workspace-changes fixtures were accepted with the baseline on 2026-11-20. Search is a centered ⌘K palette with recent Sessions when empty and Session/message results while typing.
- The updates popover also has a ByteBite Code section above the CLI list
  ([GEN-338](https://linear.app/gencberke/issue/GEN-338)). Show the installed
  version, refresh, check result and a separate Update & restart action.
  Keep the same background and a thin divider above the provider list.
  Settings → General → App updates owns the Stable/Beta channel choice. An available app update shares the availability dot. The CLI
  list keeps its own refresh and Update all. The extension awaits visual review.
- What's New? ([GEN-358](https://linear.app/gencberke/issue/GEN-358)) opens
  the offered version from Updates. Without an offer, or from General →
  View changelog and the dismissible upgrade notice, expand the installed
  version first. The same scrollable dialog labels Available and Installed
  and lets readers expand earlier versions without leaving the app.
- Provider updates stays beside Settings in the status bar (D-85). Its
  popover offers Refresh even with automatic checks off. A dot marks any
  available release, including a manual one. The icon uses an arrow at rest, a still clock for a running installer, a green check for success, a red
  mark for failure or amber when the version is still old or unverified. The popover lists
  the providers and versions and shows the command for manual installs.
  Both the popover and Settings → Providers offer Update all for one or more
  eligible CLI installs ([GEN-323](https://linear.app/gencberke/issue/GEN-323)). Running Turns
  settle on their current version. During that provider's update a new send
  keeps its text in the draft. The [approved states](https://linear.app/gencberke/issue/GEN-137)
  supply the visual reference. Resource usage (X16) and Keep computer awake
  (R7) belong to M2 under D-39. Provider usage limits show in the Usage popover
  ([usage limits](../specs/usage-limits.md)).
- Consolidation before M2 (D-62): the owner accepted these drawings for now on 2026-11-24 (`7c427ac`, [GEN-250](https://linear.app/gencberke/issue/GEN-250)). Built: the Turn line, tables on the canvas and the comma run sentence, including a live run’s mixed-tense wording ("Read 4 files, running a command") ([GEN-249](https://linear.app/gencberke/issue/GEN-249)). [GEN-251](https://linear.app/gencberke/issue/GEN-251) wires the measured changed-files line under the reply to the Session’s current Changes view. It is a box across the reply’s column with a chevron at its end (owner, 2026-12-25), apart from the tool rows; its tooltip and accessible name say “Open current workspace changes”, since the counts are the Turn’s and Changes is the workspace now ([GEN-286](https://linear.app/gencberke/issue/GEN-286), `session-timeline/pending-turn:changesLine`, which shows the “Hovered or focused” state). Documents, pictures and recordings the Turn made stand above it as cards that open the file, and leave its counts (owner, 2026-12-26; `session-timeline/turn-files`, [spec](../specs/turn-changes.md#commands-and-events)). The [background task UI](https://linear.app/gencberke/issue/GEN-71) and [Session inspector](https://linear.app/gencberke/issue/GEN-255) use the same design revision. Verification and acceptance are recorded on the linked issues. The M1 inspector omits MCP servers and Outputs because neither has an engine source. A background task is a tool row in the conversation with Stop on hover and focus and its output in the usual well, and folds with that work when it ends within its Turn. A task that outlives its Turn stays visible. Its end line sits below the owning Turn’s answer and changes or opens the Turn the provider starts from it ([GEN-324](https://linear.app/gencberke/issue/GEN-324)). The active Turn’s work has no closing line (owner, 2026-11-27). In the Session popover, choosing a task closes the popover and centers and focuses its disclosure when its row is mounted. Running tasks are listed with Stop in the Session popover, whose trigger carries the working ring, and the grey sidebar ring represents background agents or a queued follow-up waiting on a task. A completed Turn with only a command left running shows Done until 30 seconds after reading or completion, whichever comes later. The grey ring then returns in the same slot while the command remains live. An interrupted Turn with a live command shows the ring immediately. When the Done mark expires the Session moves to Recent or its date group. A held follow-up after a task ends appears only in the paused queue. The separate task tray above the composer shows main-agent progress supplied by the provider (D-60). The right panel's one header bar holds tabs of what is open (Changes, Files, one per opened file) and a "+" page that offers what can be opened; the current tab is marked by its text alone. The Files tree uses the Changes rows' shape without file icons, and a file opens in its own tab without wrapping. The Codex desktop app is the structural reference for the panel and the popover; tokens, type and marks stay ByteBite Code's. Fixtures: `session-timeline/pending-turn`, `session-timeline/background-task`, `composer/held-queued-messages`, `session-list/background-session`, `session-inspector/session-inspector`, `side-panel/panel-tabs`, `files-panel/files`, `settings/file-link-settings`.
- Appearance is connected; its choices are under [Retained detailed choices](#retained-detailed-choices). Accent choice is later. A new worktree chooses its base branch, defaulting to current. Provider-supported restart continuation is off by default and offers Continue now and Cancel during its countdown.
- Shortcuts: ⌘N new Session, ⌘T a new tab, ⌘W closes the tab (with one tab left, the window), ⌘K search and actions, ⌘J the next Session that needs the user, ⌘/ the shortcut list, ⌘F find in the open Session, ⌘B sidebar, ⌘, settings, ⌘⇧D changes, ⌘↑/⌘↓ previous/next Session (a text field holding text, such as a written draft, keeps them for its caret), ⌘[/⌘] back/forward, ⌘1/⌘2 sidebar view, Esc twice stops (the first press says “Press Esc again to stop” in the message box; [GEN-378](https://linear.app/gencberke/issue/GEN-378)), ↑ in an empty message box brings back the last Turn's message; Ctrl replaces ⌘ off macOS. A shortcut on punctuation matches the character typed, so it works where the layout needs Shift or Option for it. Only implemented capabilities are offered.
- The floating layout drawn under [GEN-289](https://linear.app/gencberke/issue/GEN-289) was dropped after the owner saw it in the app (2026-12-03): the shell above stays, and only the card composer and New session's headline came over ([GEN-290](https://linear.app/gencberke/issue/GEN-290)). Fixtures: `composer/composer`, `app-shell/app-shell`, `new-session/new-session`, `session-inspector/session-inspector` (`branchControl…`); every fixture shows the card and the headline (D-75).
- Session tags were dropped. The [inventory](../reference/t3code-inventory.md), specs and the Linear issues ([old identifier map](../backlog.md#old-identifiers)) govern scope and outstanding work; fixtures do not authorize future functionality.

## Retained detailed choices

These choices carry forward the latest approved design answers; they do not
expand the implementation scope above.

- Activity card title is `text-row`, Project folder `size-3.5`, and the latest reply/status
  is one muted line. Planned working/attention/date orderings retain their separate
  anatomy. Child Sessions expand under their parent; idle has no state icon.
- The slash menu is above the composer, Commands before Skills, with mono tokens,
  description and the source on the right; the highlighted row's argument hint
  sits in a footer. Arrows navigate, Enter/Tab chooses, Escape dismisses for
  that text; Backspace at the start removes the last Skill pill. A list without
  rows says why in one muted line, with Retry as an option when reading again
  may help; Retry alone starts unhighlighted, so Enter still sends. A sent
  message names its Skills in a faint mono `/name` line opening its bubble
  (owner's choice B, 2026-12-06,
  `session-timeline/user-message:sentWithSkills`). Row, section and state
  variants B and C are pending fixtures drawn by fixture support, not by the
  product menu (GEN-75).
- Settings opens in a tab of its own, last in the strip, and fills the main frame
  (owner, 2026-12-25, amending D-59). Its pages are listed at the left in named groups
  ([D-100](../decisions.md#d-100-settings-uses-one-control-per-kind-and-a-page-per-area)):
  App (General, Appearance, Scene, Notifications), Work (Sessions, Transcript, Dashboard,
  Archive) and Agents (Providers, Usage), the current page under its name beside it. In a narrow frame a menu replaces the list. The
  sidebar stays in reach. The Session it covers stays mounted with its draft, place
  and side panel, and its shortcuts wait. Choosing a Session, New session or Back
  returns to the Sessions and keeps the tab; its close button, ⌘W or Escape closes
  it. A split gives Settings the whole frame, and the tab stays in the strip of the
  pane it was opened from. The tab is view state and does not return after a restart.
  For M1 the owner chose (2026-11-20, [GEN-130](https://linear.app/gencberke/issue/GEN-130))
  `settings/application-settings` as the General reference and the compact
  `settings:providers` list as the Providers reference and `settings:general` as the
  later design of the sidebar rows; both fixtures have since retired (below).
  The real Providers page keeps the compact row and adds what M1 needs to it: Add account beside Check all, Edit and Remove in the
  row's menu, an instance's name only when a provider has more than one, and the
  version and update states, with the composer refusing to send on a known broken
  version, warning on an unsupported one and holding new messages while the provider
  updates (owner approved 2026-11-20, GEN-137).
  Every row has its label and description at the left and its control at the right
  edge: a choice is one menu button at one width (`ChoiceRow`), an on/off setting a
  switch (`SwitchRow`), an action an outline button. A group keeps to one kind of
  control where it can, and its first group goes unheaded when it is the page's own subject.
  General holds Workspace (sidebar view, file links, editor), App updates and
  Diagnostics. Appearance holds the theme, Text and Color; Scene holds the drawing and
  the user's own scenes. Sessions holds New sessions, Conversation, Unattended work and
  Session titles. Transcript offers three detail choices. Archive groups automatic
  archiving, deletion and the archived list. Providers keeps the check for updates in a
  group below the list. In a narrow window one menu, with the same groups, replaces the list.
  These drawings (`settings/settings-directions`) await the owner's acceptance.
  Providers distinguishes missing tools from sign-in problems. A missing tool
  offers Install for automatic discovery and a guide for manual setup or recovery.
  Each eligible row can be rechecked individually. Details include
  the check reason and a copyable install command when available.
  Notifications has a master switch plus Work completes/Input is
  needed, disabled while the master is off. Provider rows show each instance's
  mark, command, readiness/version or missing/sign-in hint, and Check again.
  OpenCode shows its own mark rather than a model maker's, following Provider colors like the
  others (owner, 2026-12-06); its rows wait for the owner on
  [GEN-302](https://linear.app/gencberke/issue/GEN-302).
  The compact `settings:providers` and `settings:general` fixtures retired with
  their unused sections (GEN-245); `settings/provider-management` and
  `settings/application-settings:sidebarRows` carry those references.
  Accepted by the owner on 2026-12-05 (GEN-245): a page or group no longer repeats its own
  title. Appearance and Providers show no group heading under the page title
  (Providers keeps its description and actions), and the editor's row reads Preferred editor.
  Default permissions names, under the select, the mode each provider starts in
  for the choice, from the provider's own catalog ("Codex: Read only · Claude:
  Manual"), and Full access adds a caution in the warning text color.
  A row's Sign in the engine refuses shows its reason on the row, as a failed
  sign-in does (`settings/provider-management:signInRefused`).
  Accepted by the owner on 2026-12-22 (GEN-352): Add provider replaces Add account.
  It opens one window that goes from choosing a provider, through naming another
  account, to a setup step that follows the command-line tool and the account
  until it is ready (`addProvider`, `addAccount`, `setupMissing` to
  `setupReady`). Every row's menu can remove its provider. The confirmation says what stays, how many Sessions
  use it and whether they can continue (`removeProvider`, `removeAccount`). An
  empty list says how to start again (`noProviders`). Its sessions keep their
  own state in the sidebar rather than Error, since removing was a choice; the
  composer says why they cannot continue.
- Transparency is one choice for the whole window (D-59, amended by D-66): Off,
  10%, 20%, 30%, 40%, 60% or 80%, all drawn over the system's sidebar material
  (`NSVisualEffectView`; Liquid Glass was retired for GPU cost). It applies to
  the sidebar, the conversation, the composer (glass over the transcript) and
  Settings together, keeping the conversation panel more opaque than the chrome
  (94%, 88%, 82%, 75%, 60% or 45% opaque, measured over the desktop with the chrome's tint
  beneath it) so text keeps its contrast. Windows and Linux offer Off,
  20%, 40%, 60% or 80% and let a quarter of the named amount through, or about five eighths where a Linux desktop blurs what is behind the window. Legacy `translucent` and `liquidGlass`
  values and earlier per-surface switches migrate
  to the nearest offered level. The window has no native title bar: the traffic lights sit
  on the sidebar's top row, in the inset the shell reserves, and the top rows drag the
  window. Over a busy desktop, secondary text on a translucent surface moves toward
  the foreground so it keeps its contrast. Neutral, Warm, Cool, Midnight, Forest and Graphite
  are the agreed token themes (D-59), with a Standard/High contrast choice; they
  are not permission to introduce arbitrary palette values: the tinted themes keep
  Neutral's lightness steps and add one tint per mode, Midnight and Forest one
  accent for the focus ring and links. Appearance (System/
  Light/Dark, color theme, contrast, Motion, the Scene group of D-98, the Text group of D-59 and Transparency) is
  saved and applied by the real app.
- Scene opens with a live preview of New session or a session, drawn by the app's own
  scene at the window's proportions, so every choice shows at once (owner request,
  2026-12-27). Under it each scene is picked from its own still drawing, then come
  movement, strength, Behind text and Show in sessions; changing the last one turns the
  preview to a session. Create a scene copies the prompt for an agent, opens the scenes
  folder and lists files the app cannot draw (D-98). `settings/settings:scene` and
  `session-view/session-scene:fadedBehindText` and `visibleBehindText` were accepted as
  previews by the owner on 2026-12-27; the assembled app is not yet compared.
- The UI system pass's bolder moves (GEN-63), approved in their fixtures on
  2026-11-16: an empty surface has one 20px title (New session gave its title up for
  the hammerhead in the Capy revision, and the landing that carried the other one
  retired on 2026-11-20, GEN-130); the
  composer comes forward while it holds focus. A dialog dims and softly blurs
  the app behind it.
  Keys are drawn as keycaps (palette footer). The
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
  Session at the matching message where applicable. The Find bar sits
  above the transcript with the position, total, previous, next and close.
  An underlined highlight locates the active occurrence. See
  [Session search](../specs/session-search.md) and GEN-49 for design review.
- The bottom-left Usage popover (GEN-299, C) shows the lowest balance per
  provider with its bar, plan, window and refill time. Expand for each
  account or model by window, with bars. An unavailable provider keeps its
  explanation. The status icon retains the low-balance warning.
  The icon's tooltip identifies the tightest window and its account or model
  when named. A window past its reset reads full, without a refill time, until the next
  read. The header names the last read and offers Refresh. Cost and tokens live on the
  Settings Usage page ([GEN-210](https://linear.app/gencberke/issue/GEN-210)), not
  here. The engine reads the limits ([usage limits](../specs/usage-limits.md)).
- Settings → Usage follows T3 Code's Usage page (owner reference, 2026-11-22,
  [GEN-210](https://linear.app/gencberke/issue/GEN-210); pending design). Its
  header holds Cost / Tokens / Limits on the left and, for Cost and Tokens, the
  period (24 hours, 7 days, 30 days, 90 days) and Refresh on the right; on Limits
  the right side names the last limits read. As in T3 Code it opens on Limits and
  30 days; the choice lasts for the application run. Cost shows the estimated total
  with a session count, an API estimate label (partial when reports or prices are incomplete), pricing coverage for mixed totals and an info tooltip saying it is an
  API-equivalent estimate, not a bill; a row per provider (series dot, mark, name and
  amount, with sessions and share below, or a note when no usage was reported); a stacked area chart per
  provider over the period's hours or days using the same provider colors or gray steps
  as Dashboard; Totals (processed, input, cache reads and writes,
  output, estimated cache savings); Cost by type as a segmented bar; and a Breakdown
  by Model (rank, mark, model, a thin bar by share, cost or Unpriced, share,
  tokens) or by Day/Hour (hours or days with usage, newest first). Tokens is the
  same page measured in tokens. Limits shows the popover's cards, two columns when
  there is room. Sources that are missing, partial or unreadable are named above
  the figures; the first read says "Reading usage…", a failed read offers Retry
  and keeps earlier figures, and an empty period says so. The engine reads the
  history ([usage history](../specs/usage-history.md)).
- The resource popover has totals and per-live-Session rows (mark, title, CPU,
  memory); clicking one opens that Session. Keep
  awake's On/Agent/Off menu follows the approved concept; Agent is active only
  while a Turn runs. Both shipped in M2 (D-39), recorded on [GEN-44](https://linear.app/gencberke/issue/GEN-44).
  The popover's first sample, shared Codex runtime, partial, failed and
  uncounted-window states and Keep awake's refused assertion follow variant
  A, the owner's choice of 2026-12-08 (`status-bar/resource-keep-awake-states`):
  the first sample's memory with CPU as a dash until the next reading, the
  shared runtime as one row naming its Sessions that opens nothing, the other
  states as notes under the rows; a refused assertion puts a warning mark in
  the dot's place with the reason under the menu header. The app's bar shows
  both, wired to the engine and the host.

## Fixture entry points

These paths locate the existing designs; they are not a newly approved revision.
The parity pass records named exports, reference version and owner approval.

- [Session row](../../apps/desktop/src/components/session-list/session-row.fixture.tsx)
  and [Session card](../../apps/desktop/src/components/session-list/session-card.fixture.tsx)
- [Card composer](../../apps/desktop/src/components/composer/composer.fixture.tsx)
- [Turn flow](../../apps/desktop/src/components/session-timeline/session-turn.fixture.tsx)
  and [grouped work](../../apps/desktop/src/components/session-timeline/tool-run.fixture.tsx)
- [Approval](../../apps/desktop/src/components/session-requests/approval-card.fixture.tsx)
- [Launch setup notices](../../apps/desktop/src/components/new-session/launch-connection.fixture.tsx)
- [Shell](../../apps/desktop/src/components/app-shell/app-shell.fixture.tsx),
  [Session tabs](../../apps/desktop/src/components/session-tabs/session-tab-strip.fixture.tsx)
  and [side panel](../../apps/desktop/src/components/side-panel/panel-tabs.fixture.tsx)
- [Settings](../../apps/desktop/src/components/settings/settings.fixture.tsx)
  and [the Usage page](../../apps/desktop/src/components/usage/usage-page.fixture.tsx)
- [First run](../../apps/desktop/src/components/onboarding/onboarding.fixture.tsx)

Legacy source comments referring to the numbered answers in `orca-screens.md`
point to the preserved [answer record](../archive/ui-design-answers-2026-11-13.md).
The current rules are here and in the style guide; Appearance → Provider colors now controls
the treatment of model-maker marks across all surfaces (GEN-372).
