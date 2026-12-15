# Orca composer findings

Detail behind the composer sections of [orca-screens.md](orca-screens.md), condensed from a read of Orca. Read at `668089d6` (the pinned commit; the checkout had not moved). Current [ByteBite Code surface designs](../design/surfaces.md) override reference observations here.

## Composer
- Files: NC/composer/NativeChatComposerPane.tsx, editor/NativeChatComposerField.tsx (markup), editor/NativeChatPromptEditor.tsx (TipTap), editor/use-native-chat-composer-keydown.ts, controls/NativeChatComposerActions.tsx, controls/NativeChatComposerToolbar.tsx, submit/native-chat-composer-send-state.ts, controls/native-chat-composer-placeholder.ts.
- Outer @container/composer-field shrink-0 bg-chat-pane > .native-chat-composer-gutter pt-2 pb-4 > mx-auto max-w-(--chat-content-max-width). Gutter in NC/appearance/native-chat-appearance.css.
- Card: rounded-xl border p-1.5 shadow-xs border-chat-composer-border bg-chat-composer-surface [contain:paint]; no focus ring/border change. Order: image chips row, editor, footer toolbar.
- Editor: px-2 py-1 text-sm min-h-12 max-h-[calc(8lh+0.5rem)] overflow-y-auto text-chat-foreground-strong; placeholder faint; CSS-only autosize; disabled opacity-50. Placeholder "Ask anything, @ to mention files, / for commands"; stopping: "Queue a message to run after the stop".
- Send/Stop single slot: default size-8 rounded-full ArrowUp size-4 -> working+empty draft: secondary + Square size-3.5 fill "Stop the agent" -> "Stopping…" disabled. Typed draft keeps Send. Disabled reason as tooltip on wrapper span. Ignore double click; onMouseDown preventDefault.
- Keys: IME guard; Enter send; Shift+Enter newline; Mod+Enter alternate (queue/steer); Mod+Shift+Enter steer head queued; Esc closes picker else stops; Up/Down recall on empty draft.
- Toolbar: justify-between text-chat-foreground-faint. Left gap-0.5: attach(+), permission picker, Plan chip. Right gap-1.5: model/options pill, context ring, Send. Priority collapse: labels -> icons, then "…" popover "More chat controls" w-72. Model pill never hidden.
- Buttons: ghost icon-sm (size-8), ghost xs (h-6 text-xs pills), secondary xs chips. Tooltip side=top offset 4, 600ms.
- Docks above composer (NC/NativeChatStructuredSession.tsx ~333-405): queue card, background-task status, composer notices (controls/NativeChatComposerNotices.tsx: ul rounded-md border bg-card text-xs, errors first border-destructive/30 bg-destructive/5, dismiss X), then approval/question card REPLACES composer.
- Pickers NC/composer/pickers/NativeChatAutocompleteMenus.tsx: rounded-lg border bg-popover p-1 shadow-floating; group heading text-2xs semibold uppercase; names mono text-chat-code; desc text-xs muted.
- Inline pills: Badge variant=promptPill rounded-full border bg-secondary px-1.5 text-xs muted.
- Skip: NativeChatComposerWorkspace.tsx, NativeChatComposerBranchPicker.tsx, PTY send, goal chip, /resume, side chat.

## Controls
- No provider/account picker in composer; provider fixed at launch; accounts in status bar (status-bar/CodexSwitcherMenu.tsx, ClaudeSwitcherMenu.tsx, AccountSwitchRowItem.tsx, ProviderAccountChatButton.tsx). ByteBite Code provider instance display needs own design.
- Model+options pill NC/session/options/controls/NativeChatSessionOptionPickers.tsx: ghost xs Popover trigger max-w-64: model (chat-foreground) + " · High · Fast" (faint) + ChevronDown size-3; compact SlidersHorizontal. Popover side=top align=end w-96: Command search (NativeChatModelCombobox.tsx) list max 233px, label + text-xs desc + reserved check slot; option rows below border-t (NativeChatSessionOptionRows.tsx): select -> ToggleGroup segmented xs (Min/Med/XHigh; choosing effort closes), boolean -> Switch row, fast -> Toggle chip Zap. Disappearing rows stay disabled until close (no layout shift).
- Unavailable: rendered disabled + text-xs muted reason line or tooltip; closed set "Set when the session starts." / "Available after the session starts."; pending value busy. Options = provider-neutral descriptors (id, kind, settable, disabledReason, valueSource). Fits ByteBite Code D-6/D-9.
- Permission NC/session/options/controls/NativeChatPermissionModePicker.tsx: DropdownMenu radio, ghost xs max-w-40 icon+label+chevron; menu w-72 side=top align=start; items icon+label+text-xs desc: Ask for approval (Hand), Accept edits (FilePenLine), Approve for me (ShieldCheck), Full access (ShieldAlert, text-status-warning). Provider-specific descriptions (native-chat-permission-mode-labels.ts). Not locked during turn.
- Plan NC/composer/controls/NativeChatComposerPlanChip.tsx + NativeChatComposerModeChip.tsx: chip only while active, secondary xs PencilRuler "Plan", hover icon -> X "Exit plan mode". Entry likely /plan (unverified).
- Context ring NC/usage/NativeChatContextUsageRing.tsx: 16px SVG ring in size-7 rounded-md button; destructive when critical; popover w-72: "Context", used/window tabular, Progress h-1.5, categories %. Absent until usage reported. Fixture exists.

## Queue vs steer
- Setting "Queue follow-ups" (default on): Enter queues, Mod+Enter steers. Holding Mod turns Send into pill "Queue" (ListEnd) / "Steer" (CornerDownRight) / "Steer queued". shared/.../use-native-chat-steer-chord-preview.ts.
- Queue dock NC/queue/NativeChatQueuedMessageList.tsx + NativeChatQueuedMessageCard.tsx: divide-y rounded-md border bg-card text-xs px-4 py-1; header "Queued · N" / "Paused" (bg-muted, Clear all, Resume); rows ListEnd icon (grip on hover), text-sm truncated, caption, Steer/Send ghost xs, Trash icon-xs, "…" Edit; max-h-40; drag reorder bg-primary 2px line; edit = full composer instance.

## Attachments
- + ghost icon-sm "Attach file". Chips NC/attachments/chips/NativeChatImageAttachmentPreview.tsx: size-14 rounded-md border bg-chat-canvas, #N badge text-3xs, remove X size-4 rounded-full at -right-1.5 -top-1.5; pending spinner; unavailable border-dashed ImageOff.
- Drop overlay NC/attachments/intake/NativeChatPaneFileDropSurface.tsx: inset bg-chat-canvas/80, centered rounded-xl border-dashed bg-card shadow-floating, Paperclip in size-9 circle, "Drop to attach to this chat" + text-xs subtitle.
- Paste: image -> chip + "Image #N" pill; >=32KB text -> "Pasted text" pill. Notices attachments/intake/native-chat-attachment-notices.ts.

## New session
- No chat-only flow. Closest: NewWorkspaceComposerModal.tsx (dialog sm:max-w-lg, labels text-xs font-medium muted; Project combobox new-workspace/ProjectCombobox.tsx COMBOBOX_FIELD_SHELL h-9 rounded-md border-input shadow-xs) - mostly Orca-specific.
- agent/AgentLaunchPicker.tsx: outline full-width button AgentIcon "Agent · model · effort" + chevron; agent/AgentLaunchSetupPanel.tsx model Command + option rows (settings layout); agent/AgentLaunchSetupFooter.tsx first prompt + "Launch chat".
- agent/AgentLaunchPromptComposer.tsx: rounded-xl border-foreground/10 bg-background dark:bg-foreground/[0.04], one line -> 6 lines; "Add a prompt (optional)…".

## Cautions
- Orca primitives break ByteBite Code rules: ui/popover.tsx arbitrary shadow + backdrop-blur; ui/dropdown-menu.tsx + ui/menu-surface.ts rounded-[11px], text-[13px]/[12px]; ui/command.tsx text-[12px]/[13px]; button chip text-[10px]. Map to tokens.
- Button sizes: xs h-6, sm h-8, icon-xs size-6, icon-sm size-8, pill h-8 rounded-full, pointer-coarse variants.

## Screenshot needs (composer)
Fixtures: NativeChatContextUsageRing, NativeChatComposerNotices, NativeChatAutocompleteMenus, NativeChatModelFallback, NativeChatApprovalCard, NativeChatQuestionCard, NativeChatInteractiveCard, AccountSwitchRowItem, CodexSwitcherMenu, button, NewWorkspaceComposerProjectSection. None shows full composer or queue dock.
1 Full composer empty/focus/8+ lines/narrow (label collapse, "…").
2 Send/Stop/Stopping.
3 Queue dock: normal, Paused, failed, editing, drag line.
4 Hold Mod: Queue/Steer/Steer queued pill.
5 Model pill popover: with effort+fast, none, disabled reason.
6 Permission dropdown with Full access selected.
7 Plan chip (/plan in Codex), hover X.
8 Context popover.
9 Attachments: pending, file chip, unavailable, drag overlay.
10 Composer notices.
11 Approval card replacing composer.
12 Launch panel (agent picker hover setup panel, prompt composer).
13 / and @ menus.
Unverified: narrow layout, paste line threshold, plan entry, AgentIcon.
