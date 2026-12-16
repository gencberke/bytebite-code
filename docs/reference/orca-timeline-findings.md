# Orca timeline findings

Detail behind the timeline sections of [orca-screens.md](orca-screens.md), condensed from a read of Orca. Read at `668089d6` (the pinned commit; the checkout had not moved). Current [ByteBite Code surface designs](../design/surfaces.md) override reference observations here.

## Structure
- Virtualized list (NC/viewport/virtualization), row gap 20px (gap-5). Skip virtualization at first.
- Pending Requests replace the composer in the dock (NC/NativeChatStructuredSession.tsx: composerShown = prompt===null). Timeline shows one-line "Awaiting input" row, then a receipt.
- Settled turn folds behind "Worked for 1m 2s ›" bar (SH/native-chat/transcript/native-chat-turn-fold.ts); keeps last answer prose, user rows, plans/notices, subagent rosters. Running turns open.

## Layout
- Root NC/NativeChatStructuredSession.tsx: header, scroll (NC/NativeChatMessageList.tsx), queued cards, task dock, composer|prompt card.
- Scroll: scrollbar-sleek overflow-y-auto [overflow-anchor:none] [scrollbar-gutter:stable_both-edges]; px-3 pt-10 pb-10 sm:px-4 (NC/appearance/native-chat-appearance-style.ts). Column mx-auto max-w-(--chat-content-max-width) gap-5 px-[5px]; composer shares width.
- Header NC/pane/actions/NativeChatPaneHeader.tsx: icon actions only, no title (title in Orca tab bar - don't copy).
- Empty NC/host-access/NativeChatEmptyState.tsx: size-12 round bg-accent tile + MessageSquare size-6, text-sm font-medium title, text-xs faint subtitle; error tile bg-destructive/10 + TriangleAlert.
- Loading NC/host-access/NativeChatLoadingCue.tsx: centered size-5 spinner, delay-250 fade. Older history NC/viewport/history/NativeChatOlderHistoryRow.tsx.
- Jump to latest NC/viewport/scroll/NativeChatJumpToLatest.tsx: bottom-3 centered pill h-8 rounded-full border bg-popover text-xs font-medium shadow-floating, ArrowDown size-3.5; threshold 48px.
- Unread NC/viewport/new-rows/NativeChatNewRowsMarker.tsx: "NEW" divider text-2xs semibold uppercase text-chat-unread + hr bg-chat-unread/50.
- Skip: message rail, find bar, /clear fade, crew panel, worker-lifetime, fork/rewind/side chat.

## Items
- User: NC/messages/rows/NativeChatUserMessageRow.tsx. Right bubble max-w-[80%] rounded-xl border-chat-user-border bg-chat-user-surface px-3.5 py-2.5 text-sm text-chat-foreground-strong, markdown; clip max-h-44 + mask + "Show full message"; hover meta row (Copy, time); "Sending…"; failed delivery text-2xs text-destructive/80 + ghost xs actions.
- Assistant: NC/messages/rows/NativeChatAssistantMessageRow.tsx. Unboxed text-sm leading-relaxed text-chat-foreground. Prose renderers orca/src/renderer/src/components/sidebar/comment-markdown-element-renderers.tsx; NC/markdown/native-chat-markdown.css. Hover controls size-6 rounded-md faint, hover:bg-accent, -mb-5 into gap, only on last prose row, never while working.
- Streaming NC/markdown/NativeChatPacedMarkdown.tsx: paced reveal, 300ms opacity fade, reduced-motion respected.
- Code block NC/markdown/code/NativeChatCodeBlock.tsx: my-3 rounded-lg border-chat-code-border bg-chat-code-surface; h-7.5 header (lang text-xs faint, wrap + copy); pre font-mono text-chat-code px-3.5 pb-3.
- Inline code: 1px border, radius-sm, padding 1px/5px, 0.857em. Links --chat-link, 40% underline, offset 0.25em.
- File links NC/tools/lines/NativeChatToolFileTarget.tsx.
- Reasoning NC/messages/reasoning/NativeChatReasoningRow.tsx: collapsed one-liner brain icon, "Thought for 12s" faint, chevron on hover; open pl-5.5 max-h-80. Live NativeChatTurnActivityLine.tsx spinner + "Thinking"/"Working…"/"Stopping…".
- Tool run NC/tools/runs/NativeChatToolRun.tsx: consecutive calls merge under one collapsed header: category icon size-3.5, sentence "Ran 3 commands" faint, "· 1 failed", Check size-3, trailing latest-call text-xs. Live: animate-pulse. Open: ml-1.75 border-l border-chat-code-border pl-3.25, bounded scroll + mask.
- Tool line NC/tools/lines/NativeChatToolLine.tsx: min-h-6.5, icon, faint verb, target truncated, "exit N · 120ms" text-xs tabular-nums (nonzero destructive). Detail ml-6 command box rounded-lg bg-chat-code-surface p-2 mono; output NativeChatToolOutput.tsx max-h-64 + "Show full output".
- Edit diff NC/tools/diffs/NativeChatDiffCard.tsx: FilePen/FilePlus2/FileMinus2, "Edited", basename link, +N −M, chevron, copy. Open ml-6 max-h-72 rounded-lg border bg-chat-code-surface mono, gutter --diff-*-gutter, rows --diff-*-background, "⋯" gaps. Turn rollup NativeChatTurnDiffRollup.tsx: rounded-lg border p-2 text-xs card "3 changed files +40 −12", 5 files then "Show N more".
- Plan/todo NC/tools/tasks/NativeChatTaskList.tsx ("Tasks 2/5", Circle/CircleDot/CircleCheck); docked NativeChatDockedTaskList.tsx rounded-md border bg-muted/30. Plan document = Card "Plan" in NC/messages/notices/NativeChatNoticeRow.tsx.
- Subagents NC/subagents/NativeChatSubagentRun.tsx: Bot icon, 6px dot (pulse working, destructive failed), headline, right text-xs verdict · elapsed · tokens; nested section border-l-2 border-border/60 pl-3. Background tasks NC/tools/tasks/NativeChatBackgroundTaskRun.tsx.
- Notices NC/messages/notices/NativeChatNoticeRow.tsx + SH/native-chat/native-chat-notice.ts: compaction = role=separator rule with centered text-xs faint label; plain faint text-sm; toned box rounded-md border bg-muted/20 p-3 + icon size-4 + actions + "Details" (NC/messages/diagnostics/NativeChatProviderDetails.tsx). Usage limit NC/usage/NativeChatUsageLimitActions.tsx, NativeChatUsageLimitAutoContinue.tsx; interrupted NativeChatInterruptedContinue.tsx.
- Turn bar NC/conversation/turns/NativeChatWorkingStatus.tsx: min-h-8 border-b text-sm faint tabular-nums under user bubble: "Working for 12s", "Worked for 1m 2s", "Interrupted after", "Failed after". NO model/token/cost in timeline; context ring in composer NC/usage/NativeChatContextUsageRing.tsx. ByteBite Code per-turn tokens/model = new design decision.

## Requests (NC/prompts/)
- Approval NativeChatApprovalCard.tsx in composer slot: rounded-lg border-input bg-card px-4 py-3 shadow-xs, SecuritySurface; ShieldQuestion size-4, title text-sm semibold, X cancel; body max-h-72 text-sm muted; options wrap row, first bg-primary, rest border bg-background; focus on mount, Esc cancels.
- Question NativeChatQuestionCard.tsx + NativeChatQuestionOption.tsx: step tabs, numbered size-6 badges -> primary check, digit keys, auto-advance, free text row, "n/total".
- Timeline footprint NativeChatAwaitingInputRow.tsx ("Awaiting input:" pulsing -> "Asked: …"); receipt NativeChatResolutionReceipt.tsx border-l pl-3 text-xs faint.
- States only pending/resolved/cancelled; NO expired (ByteBite Code glossary has expired -> new).

## Running turn
- Turn bar + tail activity line + pulsing run header. Reduced motion: Hourglass (orca/src/renderer/src/components/LoadingSpinner.tsx).
- Stop: composer send button size-8 round ArrowUp primary -> Stop (Square size-3.5, secondary) when working and draft empty (NC/composer/controls/NativeChatComposerActions.tsx). Esc stops. "Stopping…". Queue cards NC/queue/*.

## Fixtures with compositions
tools/diffs/NativeChatTurnDiffRollup: completedTranscript, completedTranscriptOpened, liveTranscript, settled, opened; messages/notices/NativeChatNoticeRow; messages/rows/NativeChatMessageRow; prompts/NativeChatApprovalCard; prompts/NativeChatQuestionCard; usage/NativeChatContextUsageRing.

## Screenshot needs (timeline)
Setup: open a worktree, start Orca-native structured Claude or Codex chat (not terminal view).
1 Full turn rhythm live+settled: "Read package.json, then add a one-line comment to README.md and tell me what you changed."
2 Fold vs unfolded after (1).
3 Live: "Run `sleep 20 && echo done`, then summarize." + press Stop -> "Stopping…", "Interrupted after".
4 Mixed run expanded: "Run `ls /nope`, then `git log -3`, then read README.md."
5 Diff card + rollup: "Rename foo.txt to bar.txt, add a function to x.ts, and delete tmp.txt."
6 Tasks inline + docked; Claude plan mode (Shift+Tab) -> Plan card + plan approval.
7 Approval cards (ask mode): "Run `npm test`", "Edit src/a.ts"; receipt; narrow pane.
8 Question card: single-select, multi-question tabs, free text, receipt.
9 Subagents: "Spawn two subagents to research A and B in parallel", collapsed vs open.
10 Notices: /compact divider, /clear, usage limit/signed out (fixture substitute).
11 Hover/focus states (user meta row, response controls, reasoning chevron, code-block buttons).
12 Jump-to-latest pill, NEW marker (enable Mark-new-messages), long prompt fold.
13 Motion: screen recording.
14 Empty and loading.
15 Light and dark for keystone compositions.

Unverified: bubble at narrow widths; autoscroll re-stick; file:line link handling. Orca not run.
