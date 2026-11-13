> Historical record, archived 2026-11-13. Original location: `docs/design/ui-backlog.md`.
> The body preserves the assignment/observations from that time, including superseded
> statuses and original-context source/artifact paths. It grants no current execution,
> commit, messaging or model-call authority. Current successors and finding dispositions:
> [archive index](README.md), [current status](../status.md), [open work](../backlog.md).

# UI backlog

UI work that is agreed or noticed but not done yet. Remove an entry in the same change that does it.

| Item | Why it waits | Notes |
| --- | --- | --- |
| Syntax highlighting in code blocks and tool output | `shiki` is a heavy dependency. Decide when the timeline is used for real code. | Orca uses `shiki` (`native-chat/markdown/code/NativeChatHighlightedCode.tsx`). Load it lazily so the first paint does not wait for it. |
| File links open in the user's editor (CL11, X21) | References render as links and call `OpenFileContext`; opening the editor needs the shell (`engine-needs.md`, Session timeline). | `file-reference.ts`, `ChatMarkdown`. |
| Hover and keyboard focus states | Computer Use now works. This alignment pass verifies a bounded subset; broader physical hover/Tab/keyboard acceptance remains open. Check before U2 ends. | Session row/card, disclosure, copy, menu, palette and status observations plus one corrected palette focus-return defect: `../ui-focus-brief.md`. Current physical observations and remaining coverage: `ui-implementation-checkpoint.md`. Owner visual approval remains pending. |
| Broader WebKit rendering | The connected skeleton/Codex setup, approval, receipt and work surfaces were inspected in native WebKit, light/dark and full/reduced motion; native approval keyboard focus and the folder dialog were also checked with Codex Computer Use; this does not cover every U1 surface. | Evidence: `../walking-skeleton-brief.md` and `../first-codex-brief.md`. Remaining surfaces belong to U2. |
| Broader U1 formatting | ESLint covers the UI; Prettier checks new/touched skeleton paths. Untouched U1 files retain their original formatting. | Root `pnpm check` owns the quality gate; no bulk cleanup in step 3. |
| Motion setting in the app | `data-motion` on `<html>` already overrides the system setting (main.css). Only the gallery sets it today. | Part of the planned appearance options. |
| Composer: @ file mentions | File mentions have no agreed design yet; X17 keeps them for later. The `/` menu is built. | Orca: `NC/composer/pickers/NativeChatAutocompleteMenus.tsx`. |
| Composer: drop overlay, pasted-text pill, notices | Not built in the first composer pass. | Orca: `NC/attachments/intake/`, `controls/NativeChatComposerNotices.tsx`. |
| Composer: queue editing, reordering and pause; Mod+Shift+Enter steers the first queued message; Up/Down recalls sent messages | Not built in the first composer pass. | `QueuedMessages` has Steer and Delete only. |
| Composer: toolbar collapse at narrow widths | Labels should turn into icons, then low-priority controls into a "…" popover; the model pill never hides. | Needs the real session view width to tune. |
| Runtime mode set | The fixtures use Orca's four modes as placeholders until the D-7 spec settles the shared set; the connected Codex screen uses D-23's one verified fixed mode. | `composer-samples.ts`. |
| Session search: wiring | The palette is built on sample results; searching, ranking and snippets are the engine's (O19). Find within the open session is not designed. | `SessionSearchPalette`, `session-search-view.ts`. |
| Status bar: keep awake and resource figures | The bar is built (orca-screens.md, Status bar). Keeping the computer awake needs a shell or engine capability that is not in the inventory; the resource figures need the engine. | `KeepAwakeMenu`, `ResourceUsageIndicator`. |
| Sidebar width persistence and window drag | The width resets on reload; titlebars have `data-tauri-drag-region`, but native window dragging remains unverified. | `AppShell`, `PanelResizeHandle`. |
| Changes panel: line comments | Comments on diff lines sent to the agent wait on the C2 spec. | orca-screens.md, Diff view, "Line comments". |
| Changes panel: revert wording and effects | The dialog copy states what C3 says; what exactly is restored waits on the C3 spec. | `RevertDialog`. |
| Changes panel: very large diffs | Large files load on request, but a long diff is not virtualized. | `ChangedFileSection`. |
| Right panel width persistence | The width resets on reload, like the sidebar's. | `AppShell`. |
| Plan approval after plan mode | Providers ask to leave plan mode with their own Request; its options wait on the D-7 and O8 specs. | `PlanCard` shows the plan; the Request card would follow it. |
| Settings: provider instance setup | Adding or configuring an instance waits on the P2 spec. | `ProviderSettings` lists and checks instances only. |
| Settings: archiving | O20 keeps configurable automatic archiving; its triggers are not specified. | |
| Settings: macOS notification permission | Native notification permission integration remains unwired. | Orca: `settings/notifications/NotificationsPane.tsx`. |
| Shortcuts in the app | The connected screen binds ⌘B, ⌘N and ⌘↑/⌘↓; remaining ⌘K, ⌘, ⌘1/⌘2 and Esc wait on their owning domains. The fixture changes-panel shortcut remains a fixture. | `lib/shortcuts.ts`, `useShortcuts`. |
| `/` menu: Sphyrna's own commands | The owner agreed on the menu; which commands Sphyrna offers is not chosen. The samples reuse Plan, Model and Fork. | `composer-samples.ts`, `slashMenu`. |
| Transparency with the native material | The switches and the shell's see-through surfaces exist; native macOS material integration and contrast verification remain open. The app-shell fixtures stand a blurred backdrop (`fixtures/assets/desktop-backdrop.svg`) in for it. | `AppShell` `translucentSidebar`, `translucentConversation`. |
| Color themes: accent choice and the app setting | Warm and Cool exist as token overrides; only the gallery sets `data-palette` today. Choosing an accent is later (answer 18). | `main.css`, Color themes. |

Group 2 Project view/target-picker acceptance is complete, including actual native
folder selection; evidence is in `../projects-and-sessions-brief.md`. Older
physical hover/keyboard requirements remain open.

The owner-requested post-Group-2 alignment pass is tracked in
`ui-implementation-checkpoint.md`; it does not complete every U2 surface.
