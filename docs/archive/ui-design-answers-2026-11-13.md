> Historical record, archived 2026-11-13. Original location: `docs/reference/orca-screens.md`.
> The body preserves the assignment/observations from that time, including superseded
> statuses and original-context source/artifact paths. It grants no current execution,
> commit, messaging or model-call authority. Current successors and finding dispositions:
> [archive index](README.md), [current status](../status.md), [open work](../backlog.md).

# Orca screens

Which Orca pattern carries which Sphyrna surface. Status: owner answers recorded; assumptions are marked inline.

- Read from `../orca` at `668089d638c0b72ddf43384696438f61b3b72193`, which matches the pin in `README.md`. The checkout had not moved. Nothing in it was built or run.
- Paths are relative to `../orca/src/renderer/src/components/`. `NC/` stands for `native-chat/`. `SH/` stands for `../orca/src/shared/native-chat/`.
- We take Orca's look, not its structure (D-5). Orca is built around worktrees, terminals and tabs; every "Do not take" line below is a piece of that structure.
- Only surfaces whose capability is triaged as Keep are mapped. Later ones, and kept ones that need a spec first, are listed at the end without a design.
- `S<n>` marks a point where the code leaves the visual result unclear and a screenshot of the running Orca app is wanted. The brief that collects them is `../design/orca-screenshot-brief.md`.
- The screenshots are in `~/Documents/github/sphyrna-orca-shots/`, outside the repo. Its `index.md` lists what was captured and what was missed.
  - They come from an installed Orca 1.4.256, build `d28d414bbd77d178d37e720538526f39afa55bda`, which is not the pinned commit, so the code and the screenshots can differ.
  - Missing: the landing screen, sidebar hover and multi-select states, queue states, attachments, the launch flow, diff notes, the status bar usage popover, session search, and the recordings.
- Facts come from reading the code. Lines marked *(inferred)* are not confirmed by it.

## Rules that hold everywhere

- **Orca's chat is the carrier.** Orca has a native chat (`NC/`) for Claude and Codex. It is the closest pattern for the session view, composer, Items and Requests, and most of the mapping below points there.
- **Orca primitives are not copied as is.** Several break Sphyrna's style guide:
  - `ui/popover.tsx` uses arbitrary shadows and `backdrop-blur`.
  - `ui/dropdown-menu.tsx` and `ui/menu-surface.ts` use `rounded-[11px]`, `text-[13px]` and `text-[12px]`.
  - `ui/command.tsx` uses `text-[12px]` and `text-[13px]`.
  - The button `chip` size uses `text-[10px]`.
  - Status colors are raw palette (`text-emerald-500`, `bg-red-500`, `text-amber-500`).
  - The diff-comment CSS uses raw shadows and hex values.
  
  Sphyrna takes shadcn `new-york-v4` primitives and applies Orca's conventions through tokens: `shadow-floating`, `bg-popover`, `rounded-md`/`rounded-xl`, `text-xs`/`text-sm`/`text-2xs`/`text-3xs`.
- **Button sizes:** `xs` is `h-6`, `sm` is `h-8`, `icon-xs` is `size-6`, `icon-sm` is `size-8`, and `pill` is `h-8 rounded-full`. Sphyrna's button primitive needs the same sizes.
- **Tooltips** use `side=top` (`side=bottom` in the titlebar) with an offset of 4–6 and a 600 ms delay. They name controls and may show the shortcut.
- **Status colors map to Sphyrna tokens:**

  | State | Orca | Sphyrna |
  | --- | --- | --- |
  | working | spinner, `border-agent-working` | same token |
  | waiting on user | `MessageCircleQuestion`, `text-agent-question` | same token |
  | done | `CircleCheck text-emerald-500` | `status-success` |
  | failed | `bg-red-500` dot | `destructive` |
  | unconfirmed | `CircleDashed text-amber-500` | `status-warning` |
  | interrupted | `bg-muted-foreground` dot | same |
  | idle | `bg-neutral-500/40` dot | `muted-foreground` mix |

  Source: `AgentStateDot.tsx`. The attention order is in `SH/../agent-status/presentation/agent-list-status.ts`.

## App shell

Sphyrna layout: sidebar | session view | optional right panel (diff). Settings is a full page.

- **Carrier:** `../app-shell/AppWorkspaceShell.tsx`, `TitlebarLeftControls.tsx`, `TitlebarMainStrip.tsx`, `use-app-chrome-layout.ts`. Resizing is in `../hooks/useSidebarResize.ts`.
- **Titlebar:**
  - The titlebar is 36 px with `border-b` and is a drag region. macOS keeps an 80 px traffic-light pad.
  - The sidebar column has its own 36 px header. It uses an inset bottom shadow instead of a border so the height stays exact.
  - Titlebar icon buttons are muted, with `hover:bg-accent`. They use `PanelLeft`/`PanelRight` at size 16.
- **Panel sizes:**
  - Left sidebar: default 280, min 220, max 500. Its resize handle has a 9 px hit area and a 1 px `bg-ring/50` hover line.
  - Right panel: default 350, min 220. It uses `bg-sidebar` and `border-l`, with a 36 px header whose title is 11 px uppercase semibold `tracking-wider`.
- **Collapsed sidebar:** its header floats over the center titlebar. (S2)
- **Settings** is a full page that hides the sidebar.
- **Landing (no session selected):** `Landing.tsx`, `landing-layout.tsx`. A centered `max-w-lg` column holds a mark, a `text-sm` muted hint, two secondary buttons and a shortcut list. Sphyrna's (`components/app-shell/landing.tsx`): an icon tile, "No session open", New session and Add project buttons, and a `ShortcutList` (answer 13). (S1)
- **Do not take:** worktree history navigation, the terminal workbench, the floating terminal, Windows window controls, the star nag and the setup guide.

## Sidebar: projects and sessions

Capabilities:

- O2: tags, pinned sessions, pinned and reordered projects.
- O20: archive.
- O24: sessions without a project.
- G2: optional worktree.
- O19: search entry.

**Carrier:** `sidebar/` for the container and project headers. `activity/activity-thread-row.tsx` is the session row: it is a thread row with agent state, which matches a Session better than Orca's worktree card.

- **Container, top to bottom:**
  1. A search pill that opens a palette.
  2. The section header "Projects": `h-8 px-2`, `text-xs font-semibold text-muted-foreground/80`, with hover-revealed collapse-all and add/filter buttons.
  3. The list.
  4. A footer toolbar with `border-t` and `icon-xs` ghost buttons (settings).
- **Project header row** (`sidebar/worktree-list/rows/SectionHeader.tsx`):
  - `h-7`, a 16 px icon, and a 13 px semibold label.
  - A `size-5` chevron that rotates `-90` when collapsed.
  - Hover actions on an overlay that fades in on hover, on focus or while a menu is open (`rows/ProjectHeaderActions.tsx`).
  - Sticky while scrolling. (S2)
- **Session row** (activity thread row):
  - `rounded-lg border px-1.5 py-1.5`.
  - First line: an `AgentStateDot` (md), the title at 13 px (semibold when unread) and a short time at `text-2xs tabular-nums`.
  - Status line at 13 px, switching to `text-agent-question-text` when the agent needs the user.
  - Meta line at 11 px with the provider icon (13 px), a label, hover-only actions and an unread marker. (S3)
- **Row states** (`main.css:1564–1632` in Orca):
  - Hover is a light foreground wash.
  - The current row is a translucent wash plus a faint border, not a solid fill.
  - Unread is a 6 px dot.

  Sphyrna's style guide says the current row is `bg-sidebar-accent` with `data-current="true"`. See question 1. (S2)
- **Context menu** (`sidebar/workspace-actions/context-menu/WorktreeContextMenuView.tsx`): `min-w-52` with a truncated title label, then Mark read/unread, Rename, Pin, Delete. Sphyrna adds Archive, Fork and Tags as their specs arrive. A fixture exists. Sphyrna's (`session-list/session-menu.tsx`): Rename (in place), Pin, Mark as read/unread, Fork, then Archive and Delete…; the titlebar's More menu uses the same list. Delete asks in a dialog and, for a worktree session, offers to remove the worktree too (G2). Tags wait on their design.
- **Filter:** a `ListFilter` icon with a count badge. **Palette:** `cmd-j/`, `worktree-jump/`, with an `h-12` input and selected rows at `border-border bg-accent`. (S4)
- **Archive:** Orca has no archive UI, only data. Sphyrna designs it.
- **Session without a project:** list it below the project groups without a separate heading. The **worktree indicator** has no confirmed Orca pattern; Orca's worktree and branch pills are not taken.
- **Do not take:** worktree, branch, PR, host, SSH and WSL pills, lineage nesting, the kanban drawer, setup-script cards and the card template compiler.

- **Sidebar top (owner's decision, after Orca, Codex and Claude):** search, then a short list of fixed entries, then the session list. The entries stay while the list scrolls. New session is the first entry (it moved out of the sidebar header); later destinations such as agents or bots join the same list. Built as `SidebarContent` and `SidebarNavButton` in `components/app-shell/`.

### Sidebar structure (owner's reference)

The owner supplied reference screenshots for this section. They fix structure and order only; the look is decided separately. Lines marked *(assumed)* are read from the screenshots and are not yet confirmed.

The sidebar has two views of the same sessions:

- **Project view:** the sessions of each project.
- **Activity view:** sessions sorted by what they need from the user.

The session row and card below are the units both views are built from.

**Project view**

1. **Pinned section.** Pinned sessions from every project. Its rows show no project (owner's choice).
2. **Project groups.** Pinned projects first, then the user's manual order. A new project goes to the end. Projects never move because of activity.
   - Group header: project tile, project name (same size and weight as session titles), session count on the right.
   - Within a group: sessions by the time they were started, newest first. The order is fixed: activity never moves a session.
3. **Projectless sessions.** List them below the projects without a separate heading.
4. **Session row** (two lines, no preview):
   - Line 1: the title, emphasized while unread, then the state icon and the relative time of the last activity on the right.
   - Line 2: a branch icon and the branch name. A worktree session shows a different icon with its worktree or branch name *(assumed)*. Then `↳ N` for child sessions, then the model and provider mark on the right.
   - Clicking `↳ N` expands the child sessions, indented under the parent.
   - The current row is a lifted card with a border. An idle session shows no state icon.

**Activity view**

The view offers two orderings, as recorded in the inventory ("Sidebar views") and the style guide ("Planned sidebar views"):

- **By last activity.** Running sessions sit in a separate Working list at the top. Everything else is grouped by date of last activity (Today, Yesterday, then older groups). A session returns to its date group when it stops running. The owner's reference screenshot does not show this ordering.
- **By attention.** This is the one in the screenshot, described below.

How the user switches between the two orderings is not designed yet.

Attention ordering:

1. Sections in this order: **Needs you**, **Working**, **Recent**. Each header is a muted label with a count.
   - A session appears in one section only *(assumed)*.
   - Needs you holds sessions with a pending approval or question, an error, or an unconfirmed delivery. Errors take precedence over pending approvals. The placement of other states and any tie-breaking by recency remain unconfirmed.
2. **Session card** (the full anatomy, owner answer 2):
   - Row 1: project tile and project name. On the right, Needs you shows the state icon with a state label ("Needs approval", "Error", "Delivery unconfirmed"); other sections show the state icon with the time.
   - Row 2: the title.
   - Row 3: in Needs you, the reason, such as the command waiting for approval or the error text; elsewhere, the latest reply. One line, truncated (owner's choice, to keep cards short).
   - Row 4: branch, `↳ N`, model, provider mark.
3. **Child Requests surface on the parent.** A child session's pending Request appears on its parent's card ("Subtask wants to run …"), and the parent is listed in Needs you.

**Segmentation** (owner's request: sections and projects must not blur into the sessions)

- Top-level sections (Pinned and Projects in the project view; Needs you, Working, Recent or the date groups in the activity view) use a category label (11 px, semibold, uppercase) and, from the second section on, space above. No hairline between sections (owner's choice) (`SessionSection`).
- In the project view, after Codex (owner's choice): the project name and the session titles share one size and weight, the titles start where the project name starts (past the tile), and space separates the groups. No guide line, no bold project name (`ProjectGroup`, `SessionRow underProject`).

**State icons in the reference**

| State | Icon | Token |
| --- | --- | --- |
| Done | `CircleCheck` | `status-success` |
| Needs approval | `ShieldAlert` | `agent-question` |
| Question pending | `MessageCircleQuestion` *(assumed, not in the reference)* | `agent-question` |
| Working | spinner *(assumed, not in the reference)* | `agent-working` |
| Turn failed | `CircleX` | `destructive` |
| Error, the session cannot run (for example, the provider is not signed in) | filled dot | `destructive` |
| Delivery unconfirmed: a delegated result may not have reached the provider | `CircleDashed` | `status-warning` |
| Idle | none | |

## Session view: timeline of Items

Capabilities:

- O3: turn execution.
- O8: plans and todos.
- O10: restart notes.
- O13: subagents.
- O15: background work.
- O16: usage limits.
- O17: compaction.
- P15: per-turn tokens.

**Carrier:** `NC/NativeChatStructuredSession.tsx` and `NC/NativeChatMessageList.tsx`.

- **Column:**
  - The scroll area has a stable gutter and `px-3 pt-10 pb-10`.
  - Content sits in `mx-auto max-w-(--chat-content-max-width) gap-5`, with a 20 px row gap.
  - The composer and the docks share the same width.
  - Orca virtualizes the list (`NC/viewport/virtualization/`). Sphyrna can skip that at first.
- **Header:** icon actions only (`NC/pane/actions/NativeChatPaneHeader.tsx`); Orca puts the title in its tab bar. Sphyrna has no tab bar, so the session title and status need a home. See question 3.
- **Empty session:** `NC/host-access/NativeChatEmptyState.tsx`. A `size-12` round `bg-accent` tile, a `text-sm font-medium` title and a `text-xs` faint subtitle. (S16)
- **Loading:** `NC/host-access/NativeChatLoadingCue.tsx`. A size-5 spinner that fades in after 250 ms, so fast loads paint nothing.
- **Jump to latest:** `NC/viewport/scroll/NativeChatJumpToLatest.tsx`. A pill at the bottom center (`h-8 rounded-full border bg-popover text-xs shadow-floating`). It shows only when the reader has scrolled more than 48 px away from the end. (S15)
- **Unread marker:** `NC/viewport/new-rows/NativeChatNewRowsMarker.tsx`. A "NEW" divider in `text-chat-unread`. (S15)
- **Turn bar:** `NC/conversation/turns/NativeChatWorkingStatus.tsx`.
  - `min-h-8 border-b text-sm` faint tabular text under the user message: "Working for 12s", "Worked for 1m 2s", "Interrupted after …", "Failed after …".
  - A settled turn folds everything except the final answer, plans, notices and subagent rosters behind this bar (`SH/transcript/native-chat-turn-fold.ts`). (S5)
  - Orca shows no model, token or cost data in the timeline. See question 4.
- **Do not take:** the message rail, the find bar (Sphyrna's in-session find, O19, needs its own pattern), fork and rewind from the row, side chat, the crew panel and PR event lines.

### Item kinds

| Item | Carrier | Shape | Shots |
| --- | --- | --- | --- |
| User message | `NC/messages/rows/NativeChatUserMessageRow.tsx` | Right-aligned bubble: `max-w-[80%] rounded-xl border-chat-user-border bg-chat-user-surface px-3.5 py-2.5 text-sm text-chat-foreground-strong`. Markdown. Long messages clip at `max-h-44` with a "Show full message" toggle. Copy and time appear on hover. States: "Sending…" and a failed delivery line with actions. | S14, S15 |
| Assistant message | `NC/messages/rows/NativeChatAssistantMessageRow.tsx`, prose renderers in `sidebar/comment-markdown-element-renderers.tsx`, `NC/markdown/native-chat-markdown.css` | Unboxed, full width, `text-sm leading-relaxed text-chat-foreground`. Copy and time controls only on the last prose row of a settled turn. Streaming is a paced reveal with a 300 ms opacity fade, with reduced motion respected (`NC/markdown/NativeChatPacedMarkdown.tsx`). | S5, R1 |
| Code block, inline code, links | `NC/markdown/code/NativeChatCodeBlock.tsx` | Code block: `rounded-lg border-chat-code-border bg-chat-code-surface` with an `h-7.5` header holding the language label and Wrap/Copy; body `font-mono text-chat-code`. Inline code: 1 px border, `radius-sm`, 0.857em. Links use `--chat-link` with a 40% underline. | S14 |
| File and line links | `NC/tools/lines/NativeChatToolFileTarget.tsx`, `NC/links/` | A path becomes a link only if the file exists. Sphyrna opens it in the user's editor (CL11, X21). How Orca handles a `:line` suffix was not traced. | |
| Reasoning | `NC/messages/reasoning/NativeChatReasoningRow.tsx` | Collapsed to one line: a brain icon and "Thought for 12s" in faint text, with a chevron on hover. Opens into faint markdown, `max-h-80`. | S5 |
| Live activity line | `NC/messages/reasoning/NativeChatTurnActivityLine.tsx` | A size-4 spinner and a label ("Thinking", "Working…", "Stopping…") after the last row. Under reduced motion the spinner becomes an hourglass (`LoadingSpinner.tsx`). | S6, R2 |
| Tool calls and commands | `NC/tools/runs/NativeChatToolRun.tsx`, `NC/tools/lines/NativeChatToolLine.tsx`, `NativeChatToolOutput.tsx` | Consecutive calls merge under one collapsed header: a category icon and a sentence such as "Ran 3 commands · 1 failed", with the latest call named on the right. The header pulses while live. Expanded, each line shows icon, verb, target and `exit N · 120ms`. Its detail is a command box plus output capped at `max-h-64`, with a "Show full output" toggle. | S7 |
| File change | `NC/tools/diffs/NativeChatDiffCard.tsx`, `NativeChatDiffView.tsx` | One row per file: verb icon, file name, `+N −M`, Copy. Expanded, it shows an inline diff in `bg-chat-code-surface`, with a gutter on `--diff-*-gutter`, rows on `--diff-*-background` and a "⋯" separator for hidden lines. | S8 |
| Turn change summary | `NC/tools/diffs/NativeChatTurnDiffRollup.tsx` | A `rounded-lg border p-2 text-xs` card after the turn: "3 changed files +40 −12", per-file rows, "Show N more". This is the bridge from the timeline to the diff view. | S8 |
| Plan and todo | `NC/tools/tasks/NativeChatTaskList.tsx`, `NativeChatDockedTaskList.tsx` | "Tasks 2/5" with Circle, CircleDot and CircleCheck icons. A docked copy sits above the composer. A provider plan document renders as a "Plan" card. | S9 |
| Provider-native subagent | `NC/subagents/NativeChatSubagentRun.tsx`, `NativeChatSubagentSectionHead.tsx` | A roster row: Bot icon, a 6 px state dot, a headline, then verdict, elapsed time and tokens on the right. Child rows nest under `border-l-2 pl-3`. | S12 |
| Background work | `NC/tools/tasks/NativeChatBackgroundTaskRun.tsx` | Same family as the subagent roster *(inferred)*. | S12 |
| Notices | `NC/messages/notices/NativeChatNoticeRow.tsx`, `SH/native-chat-notice.ts` | Compaction: a separator rule with a centered `text-xs` faint label. Plain notices: faint `text-sm`. Toned notices (warning, error): `rounded-md border bg-muted/20 p-3` with an icon, actions and a collapsed "Details". | S13 |
| Usage limit, interrupted | `NC/usage/NativeChatUsageLimitActions.tsx`, `NativeChatUsageLimitAutoContinue.tsx`, `NativeChatInterruptedContinue.tsx` | A toned notice with the reset time, a countdown and "Continue now". Fits O16 and O10. | S13 |
| Error | Notice row with tone `error` | `text-destructive` in the toned box. | |

**Built in Sphyrna** (`components/session-timeline/`, fixture `plans-and-notices`):

- `TaskList` ("Tasks 2/5", Circle, CircleDot in `agent-working`, CircleCheck in `status-success`) and `DockedTaskList` above the composer, folded to the current task.
- `PlanCard`: a "Plan" card with the plan's markdown, cut at a fade with "Show full plan" when long, and Copy.
- `PlainNotice` for one-line notices such as the model switch (answer 4); `TonedNotice` (warning or error, actions, "Details") for provider errors and a turn interrupted by a restart (O10).
- `SessionTurn` takes `kept` Items that stay visible when the turn folds: plans, task lists, notices.

## Requests: approval and question

Capability O7. The style guide requires one shared approval component that is never restyled per provider.

- **Placement:**
  - In Orca, a pending Request replaces the composer in the dock (`NC/NativeChatStructuredSession.tsx`: the composer shows only when there is no prompt).
  - Sphyrna differs (answer 11): the card sits in the dock above the composer, and the composer stays visible, so a message can still be queued or steered while a Request waits.
  - The timeline shows only a one-line "Awaiting input: …" row (`NC/prompts/NativeChatAwaitingInputRow.tsx`), followed by a receipt after resolution.
- **Approval** (`NC/prompts/NativeChatApprovalCard.tsx`):
  - Card: `rounded-lg border-input bg-card px-4 py-3 shadow-xs` inside a security surface that themes cannot restyle.
  - Header: `ShieldQuestion`, a `text-sm font-semibold` title and an X to cancel.
  - Body (`max-h-72`): reason, requested access as a mono path, and a command preview in `text-chat-code`.
  - Options sit in a wrapping row: the first is primary, the others outline.
  - Focus moves to the card on mount; Esc cancels. Fixtures exist. (S10)
- **Question** (`NC/prompts/NativeChatQuestionCard.tsx`, `NativeChatQuestionOption.tsx`):
  - Step tabs for multi-question Requests.
  - Numbered `size-6` option badges that turn into a primary check when picked. Digit keys select.
  - A free-text row and an "n/total" counter. Fixtures exist. (S11)
- **Receipt** (`NC/prompts/NativeChatResolutionReceipt.tsx`): `border-l pl-3 text-xs` faint text: title, answer, then "Resolved · time" or "Cancelled · …".
- **States:** Orca has pending, resolved and cancelled. Sphyrna's glossary also has **expired**, which needs its own receipt wording. See question 5.
- **Do not take:** the terminal-bridge collapse strip, Orca's "needs newer Orca" variant and host-access wording.

## Composer

Capabilities:

- O5: queue and steer.
- O6: stop.
- O8: Runtime mode and Interaction mode.
- O21: attachments.
- O22: rich references (later).
- P15: context usage.
- D-6: model and options inside a Session.
- D-7: shared permission modes.

**Carrier:** `NC/composer/` (`editor/NativeChatComposerField.tsx` holds the markup).

- **Card:**
  - `rounded-xl border p-1.5 shadow-xs border-chat-composer-border bg-chat-composer-surface`. It has no focus ring: the border stays constant.
  - Inside, top to bottom: attachment chips, the editor, a footer toolbar.
  - Editor: `text-sm text-chat-foreground-strong` with a faint placeholder. It grows with CSS alone from `min-h-12` up to 8 lines, then scrolls. Orca uses TipTap. A plain autosizing textarea is enough until O22 needs inline pills.
- **Footer toolbar** (`controls/NativeChatComposerToolbar.tsx`), faint text:
  - Left: attach `+`, the Runtime mode picker and the Interaction mode chip.
  - Right: the model and options pill, the context ring, then Send.
  - As width shrinks, labels collapse to icons first, then low-priority controls move into a "…" popover. The model pill never hides. (S17)
- **Send and Stop** share one slot (`controls/NativeChatComposerActions.tsx`):
  - Idle: a `size-8 rounded-full` primary button with `ArrowUp`.
  - While a turn runs and the draft is empty: a secondary button with a filled `Square`, labelled Stop.
  - After Stop: "Stopping…" and disabled.
  - A typed draft keeps Send. Esc stops.
  - A disabled Send shows its reason in a tooltip. (S6)
- **Keys** (`editor/use-native-chat-composer-keydown.ts`):
  - Enter sends; Shift+Enter inserts a newline.
  - Mod+Enter sends with the alternate behavior (queue or steer); Mod+Shift+Enter steers the first queued message.
  - Esc closes an open picker first, otherwise stops the turn.
  - IME composition is guarded.
- **Model and options** (`NC/session/options/controls/NativeChatSessionOptionPickers.tsx`, `NativeChatModelCombobox.tsx`, `NativeChatSessionOptionRows.tsx`):
  - Trigger: one ghost `xs` pill reading "Model · High · Fast", with the options in faint text.
  - Popover `w-96` with a searchable model list, then option rows:
    - Effort is a segmented toggle group (Min, Med, High, XHigh). Sphyrna differs (owner's choice): picking a model opens a second step with an effort slider, a fast mode toggle and a reset, after the Codex app. Level names are written in full.
    - Booleans are switches.
    - Fast mode is a chip.
  - Unavailable options stay visible but disabled, with a reason line ("Set when the session starts."). Options the model lacks do not render.
  - Options are provider-neutral descriptors, which fits D-6 and D-9 directly. (S19)
- **Runtime mode** (`NC/session/options/controls/NativeChatPermissionModePicker.tsx`):
  - A DropdownMenu radio group. Each item has an icon, a label and a `text-xs` description.
  - Orca's four modes: Ask for approval (`Hand`), Accept edits (`FilePenLine`), Approve for me (`ShieldCheck`), Full access (`ShieldAlert`, in `text-status-warning`).
  - Descriptions can differ per provider, matching D-7's shared modes with honest per-provider copy. The mode set itself waits on the D-7 spec. (S19)
- **Interaction mode** (`controls/NativeChatComposerPlanChip.tsx`): a secondary chip that appears only while plan mode is on. On hover its icon becomes an X ("Exit plan mode"). How plan mode is entered was not found; `/plan` is likely. Sphyrna needs a visible way in. See question 6. (S19)
- **Context usage** (`NC/usage/NativeChatContextUsageRing.tsx`): a 16 px ring in a `size-7` button, turning destructive when critical. Its popover shows used/window, a progress bar and categories. It is absent until the provider reports usage. A fixture exists.
- **Queue and steer** (`NC/queue/NativeChatQueuedMessageList.tsx`, `NativeChatQueuedMessageCard.tsx`):
  - A "Queued · N" card above the composer. Each row has Steer/Send, Delete and Edit, and rows reorder by drag.
  - A setting decides whether Enter queues or steers.
  - Holding Mod turns Send into a labelled "Queue" or "Steer" pill.
  - Steering appears only when the provider supports it (capability, not driver name). (S18)
- **Notices above the composer** (`controls/NativeChatComposerNotices.tsx`): a list of `rounded-md border bg-card text-xs` rows. Errors come first and use `border-destructive/30 bg-destructive/5`. (S20)
- **Attachments** (`NC/attachments/`):
  - Chips: `size-14 rounded-md border`, with an overhanging remove button and a pending spinner. Unavailable chips are dashed.
  - Dragging over the pane shows a whole-pane drop overlay.
  - Pasting a large text block turns it into a "Pasted text" pill. (S20)
- **Slash and @ menus** (`NC/composer/pickers/NativeChatAutocompleteMenus.tsx`): `rounded-lg border bg-popover p-1 shadow-floating`. Selecting and using provider-supported skills from the composer is required (P18); the selection UI is not yet designed. Rich inline file and earlier-response references are later (O22). (S21)
- **Provider instance:** Orca has no provider picker in the composer. The provider is fixed at launch, and accounts switch from the status bar. Sphyrna fixes the provider instance per Session (D-6), so the composer shows it read-only. See question 7.
- **Do not take:** the workspace and branch footer (`NativeChatComposerWorkspace.tsx`, `NativeChatComposerBranchPicker.tsx`), PTY send, the goal chip, `/resume`, side chat, dictation (X7 is later) and remote-host uploads.

## New session flow

Capabilities O2, O24, G2 and P2.

- **No chat-only launch screen exists in Orca.** These are the pieces that carry one:
  - `agent/AgentLaunchPicker.tsx`: a full-width outline button reading "Agent · model · effort".
  - `agent/AgentLaunchSetupPanel.tsx`: a model search plus option rows.
  - `agent/AgentLaunchSetupFooter.tsx`: a first prompt and "Launch chat". The terminal launch is not taken.
  - `agent/AgentLaunchPromptComposer.tsx`: a one-line composer that grows to 6 lines.
  - `new-workspace/ProjectCombobox.tsx`: the project field (`h-9 rounded-md border-input shadow-xs`), with a pinned "Add project" row.
- **Do not take:** worktree name, base branch, host, setup scripts, and Jira, Linear and GitHub sources.
- **Sphyrna's design** (answer 8, built in `components/new-session/`):
  - The empty session view: a "New session" heading with "The first message starts the session.", a row of outline pickers, then the composer. Sending the first message starts the session with those choices.
  - Project picker: a searchable list of projects, then "Without a project…" (a plain folder, O24) and "Add project…".
  - Provider instance picker: every instance with its mark (D-9); an instance that cannot start a session stays visible, disabled, with its reason (P4). The model and options stay in the composer's model pill and follow the chosen provider.
  - Workspace picker, only in a Git folder: Current checkout, New worktree (a new branch from the current one), or an existing worktree (G2).
  - In a folder without Git, a faint line says turn changes and revert are unavailable (D-8).
  - Entry points: the New session entry under sidebar search, a hover "+" on each project header, and the landing. (S22)

## Diff view

Capabilities:

- C2: turn diff with line comments sent to the agent.
- C3: revert.
- D-8: unavailable without Git.

- **Carrier: the light renderer.** It is not Orca's full diff page, which uses Monaco (`editor/diff/monaco-view/DiffViewer.tsx`) and is too heavy and themed outside our tokens. Sphyrna builds the diff panel from `NC/tools/diffs/NativeChatDiffView.tsx` and `NativeChatDiffCard.tsx`, laid out like Orca's combined diff:
  - A toolbar with xs text: file count, a Send comments menu, Expand/Collapse all, Wrap.
  - A file list: rows at `py-1 text-xs`, the active row at `bg-accent/60`, a status letter and the directory in muted text.
  - Sticky file headers with `+N −M` counts in `git-decoration-*` tokens.
  
  Building it needs a unified-diff parser (Orca uses the `diff` package), a line cap or virtualization, and syntax highlighting (Orca uses `shiki` for chat code *(inferred)*). The `--diff-*-emphasis` tokens for word-level highlights exist, but no consumer was found.
- **Line comments** (Orca calls them Notes; `diff-comments/`):
  - A gutter "+" button, a range drag shown with a `ring` fill and a 3 px left bar, a draft card with a textarea plus Cancel (ghost) and Save, and saved comment cards with edit and delete.
  - A send menu offers "This file" and "All unsent".
  - Enter or Mod+Enter submits; Esc cancels.
  
  The CSS must be rewritten with tokens. The details wait on the C2 spec. (S23)
- **Empty and error states:**
  - "No changes to display", centered `text-sm` muted.
  - Too large: a notice with a secondary `xs` "Load diff".
  - Load error: an `AlertCircle` icon, a message and a ghost Retry.
- **Unavailable without Git (D-8):** Orca shows only one muted line with no action (`right-sidebar/source-control/panel/panel.tsx`). The closest message-plus-action pattern is the banner in `right-sidebar/ai-vault/search/AiVaultPanelSearch.tsx` (`border-b px-3 py-3 text-xs` with an action button). Sphyrna's action depends on how detection and the first checkpoint baseline are specified. See question 9. (S24)
- **Revert:** no Orca pattern was found. It is a destructive trust decision, so it uses a blocking Dialog with a destructive confirm, per the style guide.
- **Sphyrna's first build** (`components/changes-panel/`, in the right panel, which is resizable from 320 to 900 px, default 480):
  - Header: a "Changes" category label, a scope menu (All changes, or one turn with its time) and Close. The titlebar's changes toggle opens and closes it.
  - Toolbar: file count, total `+N −M`, Revert… (only for a single turn), Expand/Collapse all, Wrap.
  - Body on `editor-surface`: one section per file with a sticky header (status letter in its `git-decoration-*` color, name, directory, counts) folding its unified diff.
  - States: loading, load error with Retry, "No changes to display", a large diff behind "Load diff", and without Git an explanation plus "Initialize Git" (answer 9).
  - Revert asks in a blocking dialog with a destructive confirm; Cancel is focused first.
  - Not built yet: line comments (C2 spec) and the exact revert effects (C3 spec).
- **Do not take:** branch compare, the commit area, PR checks and conflict review.

## Provider status and settings

Capabilities:

- P2: provider instances.
- P4: detection.
- P6: the update action.
- Desktop notifications.
- P16: diagnostics logs.

- **Settings shell** (`settings/page/settings-page-renderer.tsx`):
  - A 280 px left navigation with search and group labels.
  - A `h-12 border-b` header with a breadcrumb and a ghost X.
  - Content at `max-w-[784px] px-8 pt-6`.
  - Rows (`settings/form-controls/SettingsFormControls.tsx`) put the label and an `text-xs` muted description on the left and the control on the right, with a minimum height of 44 px. (S25)
  - Orca uses two sizes outside Sphyrna's scale (`--text-settings-detail` at 12.5 px and `--text-settings-heading` at 15 px). Sphyrna uses `text-xs` and `text-base` unless the owner wants the tokens added.
- **Providers** (`settings/agents/launch/AgentCatalogRow.tsx`, `AgentDetectionCatalog.tsx`):
  - An "Installed … detected" section with a ghost Refresh button whose icon spins.
  - Rows: a 28 px icon tile, the name, the command in mono `text-2xs`, and an enabled control. Rows not detected are dimmed.
  - States: "Detecting…" in a dashed box, and an inline error with Retry.
  
  Sphyrna adds per-instance rows (P2) and the single "Update providers" action (P6), whose stages follow the in-flight feedback rule. (S25)
- **Notifications** (`settings/notifications/NotificationsPane.tsx`): a master switch, then per-event switches ("work completes", "needs input") that are disabled while the master is off, plus a macOS permission card.
- **Status bar** (`status-bar/StatusBarSurface.tsx`): a thin bar is agreed. A resource indicator for Sphyrna’s own usage and a settings button to its left are proposed by the owner; their exact design is open. Per-provider usage and the provider update action remain candidates, not decisions. (S26)
- **Status bar, first build** (`components/status-bar/`, answer 15): `h-7` bar in the sidebar surface.
  - Left: settings, then `ResourceUsageIndicator` (CPU icon, `14% · 1.2 GB`). Its popover has a "Resources" header with the totals and one row per live Session (provider mark, title, CPU, memory); a row opens its Session. Orca's daemon, kill and folder actions are not taken.
  - Right: `WorkingSessionsCount` (the working spinner and "2 working"; hidden at zero), then `KeepAwakeMenu` after Orca's `CaffeinateStatusSegment.tsx`: a coffee icon, the mode and a dot (foreground while active). The menu's header reads "Keep computer awake" and "On · Active"; the radio items On, Agent and Off carry Orca's descriptions. Agent mode is active only while a turn runs.
- **Sphyrna's first build** (`components/settings/`): a full page with a page list (General, Appearance, Session view, Notifications, Providers) and a `h-12` header with "Settings › Page" and X; Esc closes. Rows sit in `rounded-xl border` cards.
  - General: a "Sidebar" group with the view (Projects, Activity) and the Activity order (answer 12); a "Sessions" group with keep sessions running when the window closes (D-11; its default waits on the spec) and automatic continuation after a restart (O10, off by default).
  - Appearance: theme (System, Light, Dark) and motion (System, Full, Reduced). Transparency and color themes wait on their design.
  - Session view (X20): detail level for reasoning (Hidden, Folded, Open), tool calls and command output (Folded, Open). The owner accepted these levels.
  - Notifications (R6): a master switch, then "Work completes" and "Input is needed", disabled while the master is off.
  - Providers (P2, P4): each instance with its mark, command, status (Ready with version, Not signed in with a hint, Not found) and "Check again".
- **Do not take:** account switching menus for Orca-managed accounts (in-app sign-in, P5, is later), ports, SSH, Orca resource segments as-is, update cards and the plugin settings.

## Session search

Capability O19: search across sessions, plus find within the open session.

- **Carrier:** the session history panel in `right-sidebar/ai-vault/`.
  - A search field: `h-8 rounded-md border bg-input/50` with a clear X.
  - A count bar, then result rows: a 13 px title and a two-line muted preview starting "User:" / "Assistant:".
  - Matches are marked with `rounded-sm bg-sidebar-accent font-medium`.
  - Six skeleton rows while loading, and a centered empty state.
  
  Sphyrna would show this from the sidebar search pill or as a palette rather than a right panel. See question 3. (S27)
- **Find within the open session:** Orca has a find bar (`NC/viewport/find/`) that the timeline explorer did not detail.
- **Do not take:** multi-host scope, resume and fork actions from results, drag-to-resume and index consent wording.
- **Sphyrna's first build** (`components/session-search/`, answer 16): a centered `Dialog` palette after Orca's `worktree-jump/` (an `h-12` input, `sm:max-w-xl`, a footer with ↑↓, ↵ and Esc hints). Empty query: Recent sessions. While typing: Sessions (project tile, title with the match in `font-medium text-foreground`, state icon, project, time) and Messages (author icon, a two-line snippet, then project tile, session title and time). cmdk filtering is off: the engine searches. Enter opens the session, at the message for a message result.

## Token gaps found

These are not yet in `apps/desktop/src/styles/main.css`. Each will be added only when a composite needs it, in light and dark.

| Gap | Needed by | Proposal |
| --- | --- | --- |
| `scrollbar-sleek` utility | Timeline, composer, lists | Port the utility. It has no new colors. |
| Spinner keyframes and reduced-motion rule | `AgentStateDot`, activity line | Port the animation. It has no new colors. |
| Lifted sidebar surface (Orca: `--worktree-sidebar`, #f5f5f5 / #2a2a2a) | Sidebar | Owner decision (question 1). Sphyrna's `--sidebar` is #fafafa / #171717. |
| Settings text sizes (12.5 px, 15 px) | Settings | Do not add; use `text-xs` and `text-base` unless asked. |

## Later or not yet designed

These capabilities are later, or kept but in need of investigation or a spec first, so they are only listed here:

- G1: broader live Git status in the sidebar (later).
- O25: a dedicated notification mailbox (later).
- O22: rich inline references to files and earlier responses (later); composer skill use is required under P18.
- X3: HTML renders (later).
- R5: session files list (kept; detection needs investigation).
- X12: the usage page. It is kept, but its breakdowns need a spec first.

## Built from answers 12 to 20

- **Shortcuts (13):** `lib/shortcuts.ts` holds the bindings and their platform labels; `useShortcuts` binds them for the screen that owns the actions. `ShortcutHint` prints them in tooltips (sidebar toggle, changes toggle, settings, plan mode), on the sidebar search pill, at the end of the New session row on hover, and in the landing's `ShortcutList`.
- **`/` menu (14):** typing `/` as the whole draft opens `SlashMenu` above the composer: Commands, then Skills, each row with its token in mono, a description and, for skills, the scope. Arrows move, Enter or Tab chooses, Esc dismisses for that draft. A skill becomes a `SkillPills` pill above the text; Backspace at the start removes the last one. The three commands in the samples are placeholders.
- **Color themes and transparency (18):** Settings › Appearance has Color theme (Neutral, Warm, Cool) and a Transparency group with the two switches. Warm and Cool override the neutral surface tokens with Tailwind's stone and slate scales in `main.css`, set as `data-palette` on the root element. `AppShell` takes `translucentSidebar` and `translucentConversation` and stops painting those surfaces opaque; the native material itself comes from the Tauri window. Revised: an Amount setting with three presets, Low 20%, Medium 40% and High 60%, names how much shows through the sidebar; the conversation stays more opaque (`main.css`, Transparency presets).
- **Base branch (19):** "New worktree" in `WorkspacePicker` is a submenu with a branch search, the checked-out branch first and marked "current". Clicking the row picks the current branch; choosing in the submenu sets another and closes the menu. The trigger reads "New worktree from <branch>".
- **Restart continuation (19):** `InterruptedTurnNotice` shows "Continuing in Ns" with Continue now and Cancel when `autoContinueAt` is set, otherwise a plain Continue. The engine decides and continues; the notice only counts down. The General setting is off by default.

## Owner answers

Recorded from the UI session. The numbers match the "question n" references above.

| # | Question | Answer | Consequence |
| --- | --- | --- | --- |
| 1 | Sidebar look | Orca's lifted sidebar. | Change the `--sidebar*` tokens in light and dark toward Orca's `--worktree-sidebar*` values. Update the style guide's list-row rule: the current row becomes a translucent wash plus a faint border instead of a solid `bg-sidebar-accent`. Done when the sidebar composite is built. |
| 2 | Session card anatomy | From the owner's reference card. Row 1: project tile and project name, then a state icon and a relative time on the right. Row 2: session title, emphasized; revised: the title is the card's main read at `text-sm`, one step above the rows, and the project tile shrinks to `size-4`. Row 3: the latest status or reply, one line, muted (revised from two lines). Row 4: branch name on the left, then model and provider mark on the right. | See "Sidebar structure (owner's reference)". The look is a separate discussion. |
| 2a | Project tile | Initials on a per-project color from a fixed palette. | Add a project palette as tokens in light and dark. Project color is an identity exception to "color is for state" (style guide). |
| 2b | Provider mark | Each provider's logo in its own brand color, treated equally (D-9). | Logos are assets, not tokens. Check each provider's brand-use terms before adding them. |
| 2c | Branch name | Show the branch. | G1 is marked keep for Git support and the branch name; broader live Git status is later. |
| 3 | Session title and status | Only in the sidebar row. Search opens as a command palette. | The session view has no title. |
| 3a | Where session actions live | A thin, title-less top bar with right-aligned icon buttons (diff panel, fork, more), as in Orca's `NC/pane/actions/NativeChatPaneHeader.tsx`. The row's context menu repeats them. | |
| 4 | Per-turn model and tokens | In the turn bar after the turn settles: "Worked for 1m 2s · model · 12k tokens". | A model switch is a one-line notice row. |
| 5 | Expired Request | Same receipt look as a cancelled one, labelled "No longer answerable". | |
| 6 | Entering plan mode | A visible toolbar button plus a shortcut. | |
| 7 | Provider instance in the composer | A read-only label next to the model pill. Revised after the first composer: the provider's mark sits inside the model pill and on each model in the picker; the instance name appears only as the picker's group heading, and only when the user has more than one instance of that provider. | |
| 8 | New session flow | The empty session view: launch controls above its composer, and sending the first message starts the session. | Close to T3 Code. Orca's launch picker and setup panel are the visual carriers. |
| 9 | Diff view without Git | An explanation plus an "Initialize Git" action. | The exact behavior follows the D-8 spec. |
| 10 | Status bar | Yes, a thin one. A Sphyrna resource-usage indicator and settings button to its left are proposed. | Exact resource display and other contents remain to be designed; per-provider usage and the provider update action are candidates. |
| 11 | Composer while a Request waits | The composer stays visible below the Request card. | The user can queue or steer a message while a Request waits. The card still takes focus when it appears. |
| 12 | Sidebar view switch | Not in the sidebar. A setting chooses Projects or Activity, and the Activity order (by attention or by last activity). ⌘1 and ⌘2 switch views. | Settings › General, "Sidebar". |
| 13 | Shortcuts | ⌘N new session, ⌘K session search, ⌘B sidebar, ⌘, settings, ⌘⇧D changes panel, ⇧⌘P plan mode, ⌘↑/⌘↓ previous and next session, ⌘1/⌘2 sidebar view, Esc stop. Ctrl in place of ⌘ off macOS. | |
| 14 | Composer `/` menu | Typing `/` at the start of the draft opens a list with Skills (from the provider, P18) and Sphyrna's own commands; a chosen skill becomes a pill at the start of the draft. | |
| 15 | Status bar | Left: settings, then the resource indicator (`CPU · memory`, a popover breaks it down per session). Right: the number of working sessions, and "Keep computer awake" (On, Agent, Off) after Orca. | Keep awake needs an engine or shell capability; not in the inventory yet. |
| 16 | Session search | ⌘K opens a centered palette: recent sessions when empty; Sessions and Messages sections while typing; Enter opens the session at the match. | |
| 17 | Session tags | Dropped by the owner. | The O2 inventory row now marks tags as Cut. |
| 18 | Transparency and color themes | Two switches, "Translucent sidebar" and "Translucent conversation", with the native macOS material (U2). Two or three color themes per mode (Neutral, Warm, Cool) as token overrides; accent choice later. | |
| 19 | New worktree base branch; restart continuation | "New worktree" takes a "from <branch>" submenu with search, defaulting to the current branch. An interrupted turn shows "Continuing in 10s" with Continue now and Cancel when the provider allows it, behind a General setting that is off by default. | |
| 20 | Provider marks | Sphyrna is for personal use, so the original icons are used at fitting sizes. Revised: the model makers' marks (Claude, OpenAI), not the harnesses' (Claude Code, Codex). | Supersedes the brand-terms check in 2b. Mono, in the surrounding text color (owner chose it over Claude's orange). |
