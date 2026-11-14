import { RevertFlow } from '@/components/changes-panel/revert-flow'
import { revertView } from './revert-mapping'
import type { AttachmentTarget } from '@/app-source/attachment-source'
import { AttachmentIntake } from '@/components/attachments/attachment-intake'
import { AttachmentPicker } from '@/components/attachments/attachment-picker'
import {
  AttachmentFeedback,
  AttachmentPreview,
  SavedAttachments,
  EditorAttemptNotice
} from '@/components/attachments/attachment-details'
import { attachmentChip, attachmentChoice, attachmentDetail, editorAttempt } from './attachment-mapping'
import { OpenFileContext } from '@/components/session-timeline/file-reference'
import { ChangesPanel } from '@/components/changes-panel/changes-panel'
import { ChangesBoundary } from '@/components/changes-panel/changes-boundary'
import { changesView, changesScopes, changesBoundary, canRetryCapture, captureFailureView } from './changes-mapping'
import { useEffect, useRef, useState, useSyncExternalStore } from 'react'
import type { SessionController } from '@/app/session-controller'
import { usePresentationTime } from '@/lib/presentation-clock'
import { AppShell } from '@/components/app-shell/app-shell'
import { QuitMenuItem } from '@/components/app-shell/quit-menu-item'
import { Composer } from '@/components/composer/composer'
import { cannotContinue, composerBlockText, composerReadOnly } from '@/components/composer/composer-availability'
import { sessionOptionsFixedReason } from '@/components/composer/composer-view'
import { ModelOptionsPicker } from '@/components/composer/model-options-picker'
import { RuntimeModePicker } from '@/components/composer/runtime-mode-picker'
import { InteractionModeToggle } from '@/components/composer/interaction-mode-toggle'
import { RecoveryNotice } from '@/components/session-timeline/recovery-notice'
import { WorkControlDock } from '@/components/composer/work-control-dock'
import type { WorkModes } from '@/app-source/work-control-source'
import { ContextUsageRing } from '@/components/composer/context-usage-ring'
import { LaunchConnection } from '@/components/new-session/launch-connection'
import { NewSessionLaunch } from '@/components/new-session/new-session-launch'
import { ProjectPicker } from '@/components/new-session/project-picker'
import { ProviderInstancePicker } from '@/components/new-session/provider-instance-picker'
import { ProjectAdoptionDialog } from '@/components/session-list/project-adoption-dialog'
import { WorkspaceSessionNotice } from '@/components/session-list/workspace-session-notice'
import { DeleteSessionDialog } from '@/components/session-list/delete-session-dialog'
import { SessionDropdownMenuItems, type SessionMenuActions } from '@/components/session-list/session-menu'
import { ApprovalCard } from '@/components/session-requests/approval-card'
import { AwaitingRequestRow } from '@/components/session-requests/awaiting-request-row'
import { RequestReceipt } from '@/components/session-requests/request-receipt'
import { QuestionCard } from '@/components/session-requests/question-card'
import { ConversationArtifacts } from '@/components/session-timeline/conversation-artifacts'
import { DockedTaskList } from '@/components/session-timeline/docked-task-list'
import { SessionTurn } from '@/components/session-timeline/session-turn'
import {
  ActionErrorNotice,
  RuntimeRecoveryNotice,
  StorageErrorNotice,
  TurnOutcomeNotice,
  UntestedVersionNotice
} from '@/components/session-timeline/state-notices'
import { TurnActivityLine } from '@/components/session-timeline/turn-activity-line'
import { UserMessage } from '@/components/session-timeline/user-message'
import { SessionActions } from '@/components/session-view/session-actions'
import { SessionView } from '@/components/session-view/session-view'
import { StatusBar } from '@/components/status-bar/status-bar'
import { WorkingSessionsCount } from '@/components/status-bar/working-sessions-count'
import { DropdownMenuSeparator } from '@/components/ui/dropdown-menu'
import type { SessionSummary } from '@/generated/contracts'
import { useShortcuts } from '@/lib/use-shortcuts'
import { composerTurn } from './composer-mapping'
import { approvalView, awaitingTitle, requestReceipt } from './request-mapping'
import { SessionItem } from './session-item'
import { SessionSidebar } from './session-sidebar'
import { modelLabeller, orderedProjects, orderedSessions, projectView, recentFolders } from './session-list-mapping'
import { partitionTurnItems, SessionTurnWork } from './session-turn-content'
import { providerSetup } from './setup-mapping'
import { turnBar, userMessage } from './timeline-mapping'
import { conversationArtifacts, questionReceipt } from './conversation-mapping'
import { SettingsScreen } from './settings-screen'
import type { SettingsPageId } from '@/components/settings/settings-view'
import { TimelineDetailContext, defaultTimelineDetail } from '@/components/session-timeline/timeline-detail'
import { providerChoice, providerMark } from './provider-mapping'
import { workControlView, workModes } from './work-control-mapping'

/** The only provider instance today; the launch picker shows it as the choice it is. */
const codexInstance = { id: 'default', provider: { name: 'Codex', mark: 'codex' as const } }

export function SessionScreen({ controller }: { controller: SessionController }) {
  const state = useSyncExternalStore(controller.subscribe, controller.read)
  const { snapshot, detail, selected, draftProjectId, workspaceDraft, error } = state
  const {
    select,
    action,
    configure,
    openDraft,
    chooseTarget,
    addProject,
    answer,
    acknowledgeVersion,
    send,
    stop,
    setDraft
  } = controller
  const [renaming, setRenaming] = useState<string>()
  const [deleting, setDeleting] = useState<SessionSummary>()
  const [adopting, setAdopting] = useState<SessionSummary>()
  const [collapsed, setCollapsed] = useState(false)
  const [changesOpen, setChangesOpen] = useState(false)
  const [settingsOpen, setSettingsOpen] = useState(false)
  const [attachmentPickerTarget, setAttachmentPickerTarget] = useState<AttachmentTarget>()
  const [inspectingAttachment, setInspectingAttachment] = useState<string>()
  const [settingsPage, setSettingsPage] = useState<SettingsPageId>('general')
  const focusReturn = useRef('button[aria-label="Settings"]')
  const openSettings = (fromShortcut = false) => {
    focusReturn.current =
      fromShortcut && document.activeElement?.matches('textarea[aria-label="Message"]')
        ? 'textarea[aria-label="Message"]'
        : 'button[aria-label="Settings"]'
    setSettingsOpen(true)
  }
  const closeSettings = () => {
    controller.source.diagnostics?.closeLog()
    setSettingsOpen(false)
    requestAnimationFrame(() => document.querySelector<HTMLElement>(focusReturn.current)?.focus())
  }
  const now = usePresentationTime()
  const workspace = workspaceDraft.value
  const storageError = snapshot?.storage?.error
  const setup = snapshot?.setup
  const recoveryError = snapshot?.runtimeRecoveryError
  const draft = state.drafts[selected ?? ''] ?? ''
  const session = detail?.session
  const instanceId = selected ? session?.providerInstance : state.providers?.selectedId
  const instance = state.providers?.instances.find((entry) => entry.id === instanceId)
  const versionWarning = controller.source.providers
    ? instance?.status === 'untested'
      ? instance.version
      : undefined
    : setup?.untestedVersion
  const versionBlocked =
    !!versionWarning &&
    (controller.source.providers ? instance?.acknowledgedVersion : setup?.acknowledgedVersion) !== versionWarning
  const turn = session?.turns.at(-1)
  const changes = selected ? state.changes?.sessions[selected] : undefined
  const boundary = changes ? changesBoundary(changes) : undefined
  useEffect(() => {
    if (selected && !changes) controller.source.changes?.selectScope(selected, 'all')
  }, [controller, selected, changes])
  const history = selected ? state.history?.sessions[selected] : undefined
  const conversation = state.conversation
  const questions = conversation?.questions.filter((request) => request.sessionId === selected) ?? []
  const activeProgress = turn ? conversation?.progress[turn.id] : undefined
  const questionCounts: Record<string, number> = {}
  for (const request of conversation?.questions ?? []) {
    if (request.status === 'pending') questionCounts[request.sessionId] = (questionCounts[request.sessionId] ?? 0) + 1
  }
  const control = selected ? state.workControl?.sessions[selected] : undefined
  const workSource = controller.source.workControl
  const controlModes = selected
    ? workSource?.configure
      ? control?.next
      : undefined
    : workSource?.configureDraft
      ? state.workControl?.draft
      : undefined
  const configureModes = (patch: Partial<WorkModes>) =>
    selected
      ? controller.configureWork(patch)
      : workSource?.configureDraft &&
        void controller.workAction(() => workSource.configureDraft!(patch, controller.commandId()))
  const workingTurn = turn?.status === 'working' || turn?.status === 'stopping'
  const queueMode = !!control && (workingTurn || control.queue.length > 0)
  const block = controller.block?.kind === 'turn-working' && control ? undefined : controller.block
  const provider = instance?.provider ?? session?.provider ?? setup?.provider ?? 'Codex'
  const allSessions = orderedSessions(snapshot?.sessions ?? [])
  const allProjects = orderedProjects(snapshot?.projects ?? [])
  const listOrder = [
    ...allSessions.filter((row) => row.pinned),
    ...allProjects.flatMap((project) => allSessions.filter((row) => !row.pinned && row.projectId === project.id)),
    ...allSessions.filter((row) => !row.pinned && !row.projectId)
  ]
  const changeSelection = (step: number) => {
    if (!listOrder.length) return
    const current = listOrder.findIndex((row) => row.id === selected)
    const next =
      current < 0 ? (step > 0 ? 0 : listOrder.length - 1) : Math.max(0, Math.min(listOrder.length - 1, current + step))
    void select(listOrder[next]!.id)
  }
  useShortcuts(
    {
      'open-settings': controller.source.providers ? () => openSettings(true) : undefined,
      'toggle-sidebar': () => setCollapsed((value) => !value),
      'toggle-changes': selected && controller.source.changes ? () => setChangesOpen((value) => !value) : undefined,
      'new-session': () => {
        void openDraft()
      },
      'previous-session': () => changeSelection(-1),
      'next-session': () => changeSelection(1)
    },
    !settingsOpen && !attachmentPickerTarget && !inspectingAttachment && !state.revert?.operation
  )

  const sessionActions = (row: SessionSummary): SessionMenuActions => ({
    onRename: () => {
      setCollapsed(false)
      setRenaming(row.id)
    },
    onTogglePin: () => {
      void action({ kind: 'pinSession', commandId: controller.commandId(), sessionId: row.id, pinned: !row.pinned })
    },
    onToggleUnread: () => {
      void action({ kind: 'markSession', commandId: controller.commandId(), sessionId: row.id, unread: !row.unread })
    },
    onMove: !row.projectId && controller.source.workspaces ? () => setAdopting(row) : undefined,
    onPromote:
      row.projectId || controller.source.workspaces
        ? undefined
        : () => {
            void action({ kind: 'promoteFolder', commandId: controller.commandId(), folder: row.workspace })
          },
    onDelete: () => setDeleting(row)
  })
  const selectedSummary = snapshot?.sessions.find((row) => row.id === selected)
  const currentProject = allProjects.find((project) => project.id === draftProjectId)
  const selection = control?.next.selection ?? (selected ? turn?.modelSelection : setup?.selection)
  const catalog = controller.source.providers ? (instance?.models ?? []) : (setup?.availability?.models ?? [])
  const selectedModel = catalog.find((model) => model.id === selection?.model)
  const models = catalog.map((model) => ({
    id: model.id,
    label: model.label,
    effortLevels: model.efforts.map((id) => ({ id, label: id.charAt(0).toUpperCase() + id.slice(1) }))
  }))
  const modelLabel = state.providers
    ? (model: string) =>
        state.providers!.instances.flatMap((entry) => entry.models).find((entry) => entry.id === model)?.label ?? model
    : modelLabeller(setup)
  const notices = (
    <>
      {storageError ? <StorageErrorNotice error={storageError} path={snapshot?.storage?.path} /> : null}
      {recoveryError ? <RuntimeRecoveryNotice error={recoveryError} /> : null}
      {versionWarning ? (
        <UntestedVersionNotice
          provider={provider}
          version={versionWarning.replace(/^[^\d]*/, '')}
          acknowledged={!versionBlocked}
          onAcknowledge={() => void acknowledgeVersion()}
        />
      ) : null}
    </>
  )
  const attachmentSource = controller.source.attachments
  const attached = controller.draftAttachments
  const attachmentReason =
    controller.attachmentBlockReason ?? (queueMode ? controller.attachmentQueueReason : undefined)
  const inspectedAttachment = [...attached, ...(state.attachments?.saved ?? [])].find(
    (item) => item.id === inspectingAttachment
  )
  const composerContent = (
    <Composer
      draft={draft}
      attachments={attached.map(attachmentChip)}
      onAttach={attachmentSource ? () => setAttachmentPickerTarget(controller.attachmentTarget) : undefined}
      onRemoveAttachment={attachmentSource ? controller.removeAttachment : undefined}
      onInspectAttachment={attachmentSource ? setInspectingAttachment : undefined}
      attachmentFeedback={
        attachmentSource ? (
          <AttachmentFeedback
            items={attached.map(attachmentDetail)}
            reason={attachmentReason}
            onRetry={controller.retryAttachment}
          />
        ) : undefined
      }
      onDraftChange={setDraft}
      turn={composerTurn(storageError ? undefined : turn)}
      sendMode={queueMode ? 'queue' : 'send'}
      alternateMode={workSource?.steer && control?.canSteer && turn?.status === 'working' ? 'steer' : undefined}
      disabledReason={
        block ? composerBlockText(block) : (attachmentReason ?? (queueMode ? control?.selectionReason : undefined))
      }
      readOnly={composerReadOnly(block)}
      onStartNewSession={
        cannotContinue(block)
          ? () => {
              void openDraft()
            }
          : undefined
      }
      leadingControls={
        controlModes?.runtimeMode && controlModes.interactionMode ? (
          <>
            <RuntimeModePicker
              modes={workModes}
              modeId={controlModes.runtimeMode}
              onModeChange={(runtimeMode) => configureModes({ runtimeMode: runtimeMode as WorkModes['runtimeMode'] })}
            />
            <InteractionModeToggle
              planning={controlModes.interactionMode === 'plan'}
              onPlanningChange={(planning) => configureModes({ interactionMode: planning ? 'plan' : 'default' })}
            />
          </>
        ) : undefined
      }
      trailingControls={
        selection ? (
          <>
            <ModelOptionsPicker
              provider={providerMark(provider)}
              models={models}
              modelId={selection.model}
              effort={
                selection.effort
                  ? { valueId: selection.effort, defaultId: selectedModel?.defaultEffort ?? selection.effort }
                  : undefined
              }
              options={[]}
              disabledReason={
                selected && !workSource?.configure
                  ? sessionOptionsFixedReason
                  : controller.source.providers && instanceId
                    ? controller.source.providers.unavailableReason(instanceId)
                    : undefined
              }
              onModelChange={(model) =>
                control && workSource?.configure
                  ? controller.configureWork({ selection: { ...control.next.selection, model } })
                  : configure(model)
              }
              onEffortChange={(effort) =>
                control && workSource?.configure
                  ? controller.configureWork({ selection: { ...control.next.selection, effort } })
                  : void configure(setup?.selection?.model, effort)
              }
              onFastChange={() => {}}
              onOptionChange={() => {}}
            />
            {activeProgress?.context ? (
              <ContextUsageRing
                usage={{
                  usedLabel: activeProgress.context.usedTokens.toLocaleString(),
                  windowLabel: activeProgress.context.windowTokens.toLocaleString(),
                  fraction: activeProgress.context.usedTokens / activeProgress.context.windowTokens
                }}
              />
            ) : null}
          </>
        ) : undefined
      }
      onSend={(mode) => void send(mode)}
      onStop={() => void stop()}
      autoFocus
    />
  )
  const composer = attachmentSource ? (
    <AttachmentIntake
      onFiles={(origin, files) =>
        controller.intakeAttachments(
          origin,
          files.map(({ name, type, size }) => ({ name, type, size }))
        )
      }
    >
      {composerContent}
    </AttachmentIntake>
  ) : (
    composerContent
  )
  const location = currentProject
    ? { kind: 'project' as const, project: projectView(currentProject, allProjects) }
    : {
        kind: 'folder' as const,
        path: workspace,
        managed: workspace === controller.source.workspaces?.managedWorkspace
      }
  const working = allSessions.filter(
    (row) => row.latestTurnStatus === 'working' || row.latestTurnStatus === 'stopping'
  ).length
  const quit = () => void controller.quit()
  const managed = !!controller.source.workspaces?.managedLaunch
  const managedDraft = managed && !currentProject && workspace === controller.source.workspaces?.managedWorkspace
  const adoption = state.workspaces?.move

  if (settingsOpen && controller.source.providers)
    return (
      <SettingsScreen
        controller={controller}
        state={state}
        page={settingsPage}
        onPageChange={setSettingsPage}
        onClose={closeSettings}
      />
    )

  return (
    <TimelineDetailContext.Provider value={state.settings?.committed.detail ?? defaultTimelineDetail}>
      <OpenFileContext.Provider value={attachmentSource ? controller.openEditor : undefined}>
        <AppShell
          className="h-dvh"
          sidebarCollapsed={collapsed}
          onSidebarCollapsedChange={setCollapsed}
          sidebar={
            <SessionSidebar
              projects={allProjects}
              sessions={allSessions}
              questionCounts={questionCounts}
              selected={selected}
              renaming={renaming}
              onRenameDone={() => setRenaming(undefined)}
              onSelect={(id) => {
                void select(id)
              }}
              onNew={(project) => {
                void openDraft(project)
              }}
              sessionActions={sessionActions}
              onCommand={action}
              modelLabel={modelLabel}
              commandId={controller.commandId}
            />
          }
          titlebarActions={
            <SessionActions
              changesOpen={changesOpen}
              onChangesOpenChange={selected && controller.source.changes ? setChangesOpen : undefined}
              moreMenu={
                <>
                  {selectedSummary ? (
                    <>
                      <SessionDropdownMenuItems
                        view={{ pinned: selectedSummary.pinned, unread: selectedSummary.unread }}
                        actions={sessionActions(selectedSummary)}
                      />
                      <DropdownMenuSeparator />
                    </>
                  ) : null}
                  <QuitMenuItem onQuit={quit} />
                </>
              }
            />
          }
          rightPanel={
            changesOpen && selected && changes ? (
              <ChangesPanel
                key={selected}
                state={changesView(changes)}
                scopes={changesScopes(changes)}
                scopeId={changes.selectedScope}
                notice={boundary ? <ChangesBoundary view={boundary} /> : undefined}
                onClose={() => setChangesOpen(false)}
                onScopeChange={(scope) => controller.source.changes!.selectScope(selected, scope)}
                onInitializeGit={() => controller.source.changes!.initializeGit(selected)}
                onRetry={canRetryCapture(changes) ? () => controller.source.changes!.retry(selected) : undefined}
                onLoadDiff={(path) => controller.source.changes!.loadLargeFile(selected, path)}
                onInspectRevert={controller.source.revert ? controller.previewRevert : undefined}
              />
            ) : undefined
          }
          statusBar={
            <StatusBar
              onOpenSettings={controller.source.providers ? () => openSettings() : undefined}
              trailing={<WorkingSessionsCount count={working} />}
            />
          }
        >
          <>
            {state.revert?.operation ? (
              <RevertFlow
                view={revertView(state.revert.operation)}
                onCancel={controller.cancelRevert}
                onConfirm={controller.confirmRevert}
                onClose={controller.dismissRevert}
              />
            ) : null}
            {attachmentPickerTarget && attachmentSource ? (
              <AttachmentPicker
                choices={attachmentSource.selectionChoices.map(attachmentChoice)}
                notice={attachmentSource.selectionNotice}
                onClose={() => setAttachmentPickerTarget(undefined)}
                onSelect={(ids) => {
                  controller.intakeAttachments(
                    'select',
                    attachmentSource.selectionChoices.filter((_, index) => ids.includes(String(index))),
                    attachmentPickerTarget
                  )
                  setAttachmentPickerTarget(undefined)
                }}
              />
            ) : null}
            {inspectedAttachment ? (
              <AttachmentPreview
                view={attachmentDetail(inspectedAttachment)}
                onClose={() => setInspectingAttachment(undefined)}
                onRetry={
                  inspectedAttachment.status === 'error'
                    ? () => controller.retryAttachment(inspectedAttachment.id)
                    : undefined
                }
              />
            ) : null}
            {adopting && controller.source.workspaces ? (
              <ProjectAdoptionDialog
                view={{
                  title: allSessions.find((row) => row.id === adopting.id)?.title ?? adopting.title,
                  source: adoption?.source ?? adopting.workspace,
                  projects: allProjects,
                  preview: adoption
                }}
                onClose={() => {
                  controller.source.workspaces!.dismiss()
                  setAdopting(undefined)
                }}
                onPreview={(target) => {
                  void controller.source
                    .workspaces!.preview(adopting.id, target)
                    .catch((error) => controller.setError(String(error)))
                }}
                onResolve={(path, choice) => controller.source.workspaces!.resolve(path, choice)}
                onConfirm={() => {
                  void controller.source.workspaces!.confirm().catch((error) => controller.setError(String(error)))
                }}
              />
            ) : null}
            <DeleteSessionDialog
              open={!!deleting}
              onOpenChange={(open) => {
                if (!open) setDeleting(undefined)
              }}
              title={deleting?.title ?? ''}
              onConfirm={() => {
                if (deleting)
                  void action({ kind: 'deleteSession', commandId: controller.commandId(), sessionId: deleting.id })
              }}
            />
            <span
              data-engine-ready={snapshot ? 'true' : 'false'}
              data-selection-pending={String(state.selectionPending)}
            />
            {!selected && setup && !storageError ? (
              <NewSessionLaunch
                location={location}
                gitKnown={false}
                controls={
                  <>
                    <ProjectPicker
                      projects={allProjects.map((project) => projectView(project, allProjects))}
                      location={location}
                      managed={managed}
                      onProjectChange={(id) => {
                        const project = allProjects.find((candidate) => candidate.id === id)
                        if (project) void chooseTarget(project.root, id)
                      }}
                      recentFolders={recentFolders(allSessions)}
                      onRecentFolder={(path) => {
                        void chooseTarget(path, null)
                      }}
                      onChooseFolder={() =>
                        managed
                          ? void chooseTarget(controller.source.workspaces!.managedWorkspace, null)
                          : void controller.chooseFolder()
                      }
                      onAddProject={() => {
                        void addProject()
                      }}
                    />
                    <ProviderInstancePicker
                      instances={
                        state.providers && controller.source.providers
                          ? state.providers.instances.map((entry) =>
                              providerChoice(entry, controller.source.providers!)
                            )
                          : [codexInstance]
                      }
                      instanceId={state.providers?.selectedId ?? codexInstance.id}
                      onInstanceChange={(id) => {
                        if (controller.source.providers)
                          void controller.workAction(() =>
                            controller.source.providers!.select(id, controller.commandId())
                          )
                      }}
                    />
                  </>
                }
                composer={composer}
                notice={
                  <>
                    {notices}
                    <LaunchConnection
                      view={providerSetup(setup)}
                      managed={managedDraft}
                      workspace={workspace}
                      onWorkspaceChange={controller.editWorkspace}
                      onRefresh={() =>
                        controller.source.workspaces && controller.source.providers && state.providers
                          ? void controller.workAction(() =>
                              controller.source.providers!.recheck(state.providers!.selectedId, controller.commandId())
                            )
                          : void configure()
                      }
                    />
                    {error ? <ActionErrorNotice error={error} /> : null}
                  </>
                }
              />
            ) : (
              <SessionView
                key={history ? selected : undefined}
                history={
                  history && selected
                    ? {
                        ...history,
                        hasOlder: !!session?.turns.some((turn) => turn.position < history.firstVisiblePosition),
                        onLoad: () => controller.source.history!.loadOlder(selected)
                      }
                    : undefined
                }
                timeline={
                  <>
                    {notices}
                    {session && state.workspaces ? (
                      <WorkspaceSessionNotice
                        workspace={session.workspace}
                        titleState={state.workspaces.titles[session.id]}
                      />
                    ) : null}
                    {session?.turns
                      .filter((turn) => turn.position >= (history?.firstVisiblePosition ?? 0))
                      .map((turn) => {
                        const active = turn.status === 'working' || turn.status === 'stopping'
                        const items = session.items.filter((item) => item.turnId === turn.id)
                        const parts = partitionTurnItems(items, active)
                        const requests = session.requests.filter(
                          (request) => request.turnId === turn.id && !request.question
                        )
                        const pending = requests.filter((request) => request.status === 'pending')
                        const turnQuestions = questions.filter((request) => request.turnId === turn.id)
                        const pendingQuestions = turnQuestions.filter((request) => request.status === 'pending')
                        const progress = conversation?.progress[turn.id]
                        return (
                          <div
                            key={turn.id}
                            data-session-id={session.id}
                            data-turn-id={turn.id}
                            data-turn-status={turn.status}
                          >
                            <SessionTurn
                              user={items
                                .filter((item) => item.kind === 'userMessage')
                                .map((item) => (
                                  <div key={item.id} data-item-id={item.id}>
                                    <UserMessage
                                      message={userMessage(item)}
                                      attachments={
                                        state.attachments?.saved.some(
                                          (attachment) => attachment.messageId === item.id
                                        ) ? (
                                          <SavedAttachments
                                            items={controller
                                              .savedAttachments({
                                                sessionId: session.id,
                                                turnId: turn.id,
                                                messageId: item.id
                                              })
                                              .map(attachmentDetail)}
                                            onInspect={setInspectingAttachment}
                                          />
                                        ) : undefined
                                      }
                                    />
                                  </div>
                                ))}
                              bar={turnBar(turn, now, modelLabel)}
                              work={
                                <>
                                  <SessionTurnWork
                                    groups={parts.work}
                                    source={controller.connection.items}
                                    active={active}
                                  />
                                  {pending.map((request) => (
                                    <AwaitingRequestRow
                                      key={request.id}
                                      kind="approval"
                                      title={awaitingTitle(request)}
                                    />
                                  ))}
                                  {pendingQuestions.map((request) => (
                                    <AwaitingRequestRow
                                      key={request.id}
                                      kind="question"
                                      title={request.questions[0]?.prompt ?? 'Question from the agent'}
                                    />
                                  ))}
                                  {active && !pending.length && !pendingQuestions.length ? (
                                    <TurnActivityLine
                                      label={
                                        turn.status === 'stopping'
                                          ? 'Stopping…'
                                          : progress?.phase === 'finalizing'
                                            ? 'Finalizing changes…'
                                            : 'Working…'
                                      }
                                    />
                                  ) : null}
                                </>
                              }
                              kept={
                                <>
                                  {progress ? (
                                    <ConversationArtifacts {...conversationArtifacts(progress, active)} />
                                  ) : null}
                                  {parts.kept.map((id) => (
                                    <SessionItem
                                      key={id}
                                      id={id}
                                      source={controller.connection.items}
                                      active={active}
                                    />
                                  ))}
                                  {requests
                                    .filter((request) => request.status !== 'pending')
                                    .map((request) => (
                                      <div key={request.id} data-request-id={request.id}>
                                        <RequestReceipt receipt={requestReceipt(request)} />
                                      </div>
                                    ))}
                                  {turnQuestions
                                    .filter((request) => request.status !== 'pending')
                                    .map((request) => (
                                      <div key={request.id} data-question-receipt={request.id}>
                                        <RequestReceipt receipt={questionReceipt(request)} />
                                      </div>
                                    ))}
                                  {changes?.turns.some(
                                    (capture) => capture.turnId === turn.id && capture.status === 'failed'
                                  ) ? (
                                    <ChangesBoundary
                                      view={captureFailureView}
                                      onReview={() => {
                                        controller.source.changes!.selectScope(session.id, turn.id)
                                        setChangesOpen(true)
                                      }}
                                    />
                                  ) : null}
                                  {history?.recovery?.turnId === turn.id ? (
                                    <RecoveryNotice
                                      view={{
                                        ...history.recovery,
                                        canContinue: history.recovery.canContinue && !block,
                                        reason:
                                          block && block.kind === 'engine' ? block.reason : history.recovery.reason
                                      }}
                                      onContinue={() =>
                                        void controller.workAction(() =>
                                          controller.source.history!.continue(session.id, controller.commandId())
                                        )
                                      }
                                      onCancel={() =>
                                        void controller.workAction(() =>
                                          controller.source.history!.cancelContinuation(
                                            session.id,
                                            controller.commandId()
                                          )
                                        )
                                      }
                                    />
                                  ) : null}
                                  {active ? null : (
                                    <TurnOutcomeNotice
                                      status={
                                        turn.status === 'working' || turn.status === 'stopping'
                                          ? 'completed'
                                          : turn.status
                                      }
                                      error={turn.error ?? undefined}
                                      unsavedContent={items.some(
                                        (item) =>
                                          !item.completed &&
                                          (item.kind === 'assistantMessage' || item.kind === 'reasoning')
                                      )}
                                    />
                                  )}
                                </>
                              }
                              answer={
                                parts.answer ? (
                                  <SessionItem
                                    id={parts.answer}
                                    source={controller.connection.items}
                                    active={active}
                                    showControls
                                  />
                                ) : undefined
                              }
                            />
                          </div>
                        )
                      })}
                    {error ? <ActionErrorNotice error={error} /> : null}
                  </>
                }
                dock={
                  <>
                    {state.attachments?.editor.attempt ? (
                      <EditorAttemptNotice
                        view={editorAttempt(state.attachments.editor.attempt)}
                        onRetry={controller.retryEditor}
                      />
                    ) : null}
                    {control && selected && !storageError ? (
                      <WorkControlDock
                        view={workControlView(control, turn, modelLabel, draft)}
                        onResume={() =>
                          void controller.workAction(() =>
                            controller.source.workControl!.resume(selected, controller.commandId())
                          )
                        }
                        onDelete={(id) =>
                          void controller.workAction(() =>
                            controller.source.workControl!.remove(selected, id, controller.commandId())
                          )
                        }
                        onSteer={(id) =>
                          void controller.workAction(() =>
                            workSource!.steerQueued!(selected, id, controller.commandId())
                          )
                        }
                        onStop={() => void stop()}
                      />
                    ) : null}
                    {!storageError &&
                    session?.requests.some((request) => !request.question && request.status === 'pending')
                      ? session.requests
                          .filter((request) => !request.question && request.status === 'pending')
                          .map((request) => (
                            <div
                              key={request.id}
                              data-request-id={request.id}
                              data-response-submitted={request.responseSubmitted}
                            >
                              <ApprovalCard
                                request={approvalView(request)}
                                submittingOptionId={request.selectedOption ?? undefined}
                                onChoose={(optionId) => void answer(request.id, optionId)}
                              />
                            </div>
                          ))
                      : undefined}
                    {!storageError
                      ? questions
                          .filter((request) => request.status === 'pending')
                          .map((request) => (
                            <div
                              key={request.id}
                              data-question-request={request.id}
                              data-response-submitted={request.submitting}
                            >
                              <QuestionCard
                                questions={request.questions}
                                submitting={request.submitting}
                                draft={controller.questionDraft(request)}
                                onDraftChange={(draft) => controller.setQuestionDraft(request.id, draft)}
                                onSubmit={() => void controller.answerQuestion(request)}
                                onCancel={
                                  request.canCancel ? () => void controller.cancelQuestion(request.id) : undefined
                                }
                              />
                            </div>
                          ))
                      : null}
                    {activeProgress &&
                    (turn?.status === 'working' || turn?.status === 'stopping') &&
                    !questions.some((q) => q.status === 'pending') ? (
                      <DockedTaskList list={{ tasks: activeProgress.tasks }} />
                    ) : null}
                  </>
                }
                composer={composer}
              />
            )}
          </>
        </AppShell>
      </OpenFileContext.Provider>
    </TimelineDetailContext.Provider>
  )
}
