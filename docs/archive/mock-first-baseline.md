# Mock-first visual baseline register (history)

This register is history: it predates the GEN-63 UI system pass and the
2026-11-20 redesign ([D-53](../decisions.md#d-53-capys-frame-and-a-tone-based-design-system)).
The current working revision is named in the
[checkpoint](../design/ui-implementation-checkpoint.md), the rules are in the
[style guide](../design/STYLEGUIDE.md).

Working revision: `0b2c1e79371260b101d9bf5bf71d806b987c17e9` (2026-11-14).
This is PC-01 in the [archived recovery plan](architecture-recovery-2026-11-15.md#pending-owner-choices-and-delivery-gates),
not an owner-approved fixture revision. The historical checkpoint mentions
`7665f69` as a possible owner-reviewed set, explicitly unconfirmed. No exact
revision/export approval is inferred from that statement.

The existing [surface decisions](../design/surfaces.md) remain in force. **Pending revision
identity** below asks the owner to pin the exported state at this checkpoint;
it neither revokes earlier surface decisions nor claims a new approval. New
journey composites are listed for owner review on their Linear issue (the standing queue is [GEN-30](https://linear.app/gencberke/issue/GEN-30)).
No fixture was edited for this register or to make an app capture match.

The [historical parity record](ui-implementation-checkpoint-before-gen-130.md) retains its own
build and captures. These are historical comparisons, not acceptance of a newly
built app. New comparisons identify commit, scenario, profile, theme and viewport.

The working revision predates the GEN-63 UI system pass (`78654d5`), which
changed how every composite renders while keeping its states. The register
below still lists the states; a new comparison pins a later provisional
revision ([UI parity](../workflows/ui-parity.md)) rather than this one.

The 2026-11-20 redesign also added and renamed fixture modules and states, so
the register below is not today's state list either.

## Fixture register

All 134 named states in 25 fixture modules at the working revision are listed.

| Fixture module | Exported states | Owner review status at this revision |
| --- | --- | --- |
| [app-shell/app-shell](../../apps/desktop/src/components/app-shell/app-shell.fixture.tsx) | `settledSession`, `workingWithPendingApproval`, `sidebarCollapsed`, `newSession`, `changesOpen`, `translucentSidebar`, `translucentSidebarAndConversation`, `translucentLow`, `translucentHigh` | Pending revision identity |
| [changes-panel/changes-panel](../../apps/desktop/src/components/changes-panel/changes-panel.fixture.tsx) | `allChanges`, `oneTurnWithRevert`, `noChanges`, `loading`, `loadError`, `withoutGit` | Pending revision identity |
| [composer/composer](../../apps/desktop/src/components/composer/composer.fixture.tsx) | `idleEmpty`, `idleMultilineDraft`, `workingStop`, `workingQueueAndSteer`, `workingQueueWithoutSteer`, `stopping`, `sendDisabled`, `attachments`, `planAndFullAccess`, `runtimeModeMenuOpen`, `modelPickerOpen`, `effortPanelOpen`, `codexSessionEffortPanel`, `frozenModelOptions`, `contextPopoverOpen`, `slashMenuOpen`, `slashMenuFiltered`, `slashMenuLoadingSkills`, `skillPills`, `codexSessionIdle`, `codexSessionWorkingDraft`, `codexSessionCannotContinue` | Pending revision identity |
| [new-session/launch-connection](../../apps/desktop/src/components/new-session/launch-connection.fixture.tsx) | `unconfigured`, `checking`, `ready`, `readyDetailsOpen`, `missingCli` | Pending revision identity |
| [new-session/new-session](../../apps/desktop/src/components/new-session/new-session.fixture.tsx) | `gitProjectReady`, `folderWithoutGit`, `projectPickerOpen`, `providerPickerOpen`, `workspacePickerOpen`, `baseBranchSubmenuOpen`, `recentFoldersPicker` | Pending revision identity |
| [new-session/provider-setup](../../apps/desktop/src/components/new-session/provider-setup.fixture.tsx) | `unconfigured`, `checking`, `ready`, `missingCli` | Pending revision identity |
| [session-list/session-card](../../apps/desktop/src/components/session-list/session-card.fixture.tsx) | `needsYouWithStateLabels`, `withTime`, `shortPreviewAndLongTitle`, `keyboardAndPointer` | Pending revision identity |
| [session-list/session-menu](../../apps/desktop/src/components/session-list/session-menu.fixture.tsx) | `rightClickForMenu`, `renamingInPlace`, `deleteWithWorktree`, `rowActionsMenuOpen`, `removeProjectConfirm` | Pending revision identity |
| [session-list/session-row](../../apps/desktop/src/components/session-list/session-row.fixture.tsx) | `readUnreadAndStates`, `currentAmongSiblings`, `childrenCollapsedAndExpanded`, `worktree`, `longTitleAndBranch`, `keyboardAndPointer` | Pending revision identity |
| [session-list/session-state-icon](../../apps/desktop/src/components/session-list/session-state-icon.fixture.tsx) | `allStates` | Pending revision identity |
| [session-list/sidebar-views](../../apps/desktop/src/components/session-list/sidebar-views.fixture.tsx) | `projectView`, `activityByAttention`, `activityByLastActivity`, `projectGroupControls`, `projectGroupFolded` | Pending revision identity |
| [session-requests/approval-card](../../apps/desktop/src/components/session-requests/approval-card.fixture.tsx) | `fileEdit`, `commandWithReasonAndAccess`, `optionDescriptionsInDetails`, `sendingAnswer`, `narrow` | Pending revision identity |
| [session-requests/question-card](../../apps/desktop/src/components/session-requests/question-card.fixture.tsx) | `singleSelect`, `singleSelectAnswered`, `twoQuestionsOnSecond`, `sending` | Pending revision identity |
| [session-requests/request-timeline](../../apps/desktop/src/components/session-requests/request-timeline.fixture.tsx) | `pendingInPlaceOfComposer`, `receiptStates`, `receiptDeliveryUncertain` | Pending revision identity |
| [session-search/session-search](../../apps/desktop/src/components/session-search/session-search.fixture.tsx) | `recent`, `sessionsAndMessages`, `sessionsOnly`, `noMatches`, `palette` | Pending revision identity |
| [session-timeline/assistant-message](../../apps/desktop/src/components/session-timeline/assistant-message.fixture.tsx) | `streamingReply` | Pending revision identity |
| [session-timeline/chat-markdown](../../apps/desktop/src/components/session-timeline/chat-markdown.fixture.tsx) | `proseCodeAndTable`, `inlineCodeAndLinks`, `fileLinks` | Pending revision identity |
| [session-timeline/file-change](../../apps/desktop/src/components/session-timeline/file-change.fixture.tsx) | `fileChangesFolded`, `fileChangeOpenWithGap`, `turnChanges`, `turnChangesWithoutGit` | Pending revision identity |
| [session-timeline/plans-and-notices](../../apps/desktop/src/components/session-timeline/plans-and-notices.fixture.tsx) | `taskListInRunningTurn`, `dockedTaskList`, `planCard`, `notices`, `keptWhenFolded`, `autoContinueCountdown`, `stateNotices`, `turnOutcomes` | Pending revision identity |
| [session-timeline/session-turn](../../apps/desktop/src/components/session-timeline/session-turn.fixture.tsx) | `settledFolded`, `settledUnfolded`, `working`, `barStates`, `detailEverythingOpen`, `detailReasoningHidden` | Pending revision identity |
| [session-timeline/tool-run](../../apps/desktop/src/components/session-timeline/tool-run.fixture.tsx) | `foldedRuns`, `openRunWithFailure`, `unconfirmedOutcome`, `openLinesWithOutput`, `openReasoning` | Pending revision identity |
| [session-timeline/user-message](../../apps/desktop/src/components/session-timeline/user-message.fixture.tsx) | `sentSendingFailed`, `longMessageFolded` | Pending revision identity |
| [settings/settings](../../apps/desktop/src/components/settings/settings.fixture.tsx) | `general`, `appearance`, `sessionView`, `notifications`, `providers`, `providersChecking` | Pending revision identity |
| [status-bar/status-bar](../../apps/desktop/src/components/status-bar/status-bar.fixture.tsx) | `working`, `idle`, `resourcesOpen`, `keepAwakeOpen` | Pending revision identity |
| [ui/button](../../apps/desktop/src/components/ui/button.fixture.tsx) | `variantsAtEachSize`, `iconButtons`, `disabledAndBusy` | Pending revision identity |
