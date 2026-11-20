import { HistoryTurn } from './history-turn'
import { useSessionPaging } from './use-session-paging'
import { RevertFlow } from '@/components/changes-panel/revert-flow'
import { revertView } from './revert-mapping'
import { attachmentTargetKey } from '@/app-source/attachment-source'
import type { AttachmentPreviewTarget, AttachmentTarget } from '@/app-source/attachment-source'
import { AttachmentIntake } from '@/components/attachments/attachment-intake'
import { AttachmentPicker } from '@/components/attachments/attachment-picker'
import { AttachmentFeedback, AttachmentPreview, SavedAttachments } from '@/components/attachments/attachment-details'
import { attachmentChip, attachmentChoice, attachmentDetail, durableAttachmentDetail } from './attachment-mapping'
import { NativeAttachmentPreview } from './native-attachment-preview'
import { SessionEditorNotice } from './session-editor-notice'
import { OpenFileContext } from '@/components/session-timeline/file-reference'
import { workspaceChangesView } from './workspace-changes-mapping'
import { ChangesPanel } from '@/components/changes-panel/changes-panel'
import { ChangesBoundary } from '@/components/changes-panel/changes-boundary'
import { changesView, changesScopes, changesBoundary, canRetryCapture, captureFailureView } from './changes-mapping'
import { useEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react'
import type { SessionController } from '@/app/session-controller'
import { usePresentationTime } from '@/lib/presentation-clock'
import { AppShell } from '@/components/app-shell/app-shell'
import { QuitMenuItem } from '@/components/app-shell/quit-menu-item'
import { SessionTabStrip } from '@/components/session-tabs/session-tab-strip'
import { useSessionTabs } from '@/components/session-tabs/use-session-tabs'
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
import { QuestionCard } from '@/components/session-requests/question-card'
import { ConversationArtifacts } from '@/components/session-timeline/conversation-artifacts'
import { DockedTaskList } from '@/components/session-timeline/docked-task-list'
import {
  ActionErrorNotice,
  RuntimeRecoveryNotice,
  StorageErrorNotice,
  ProviderVersionNotice,
  ProviderUpdatingNotice
} from '@/components/session-timeline/state-notices'
import { TurnActivityLine, TurnWorkingLine } from '@/components/session-timeline/turn-activity-line'
import { HistoryContent } from '@/components/session-timeline/history-content'
import { SessionActions } from '@/components/session-view/session-actions'
import { SessionView } from '@/components/session-view/session-view'
import { ProviderUpdateIndicator } from '@/components/status-bar/provider-update-indicator'
import { StatusBar } from '@/components/status-bar/status-bar'
import { PanelTools } from '@/components/side-panel/panel-tools'
import { useSidePanel } from '@/components/side-panel/use-side-panel'
import { changesTool, sidePanelStore } from './side-panel-mapping'
import { DropdownMenuSeparator } from '@/components/ui/dropdown-menu'
import type { HistoryItem, SessionSummary } from '@/generated/contracts'
import { useShortcuts } from '@/lib/use-shortcuts'
import { composerTurn } from './composer-mapping'
import { approvalView, awaitingTitle } from './request-mapping'
import { SessionSidebar } from './session-sidebar'
import {
  modelLabeller,
  orderedProjects,
  orderedSessions,
  projectView,
  recentFolders,
  sessionTabs
} from './session-list-mapping'
import { providerSetup } from './setup-mapping'
import { contextUsageView, conversationArtifacts, turnTaskList, turnTokensLabel } from './conversation-mapping'
import { SettingsScreen } from './settings-screen'
import { useAppearance } from './use-appearance'
import { useProviders } from './use-providers'
import type { SettingsPageId } from '@/components/settings/settings-view'
import { TimelineDetailSettings } from './timeline-detail-settings'
import { providerChoice, providerMark, providerUpdatesView } from './provider-mapping'
import { canSteerTurn, workControlView, providerWorkModes } from './work-control-mapping'

/** Legacy sources without the provider projection expose the original default. */
const codexInstance = { id: 'default', provider: { name: 'Codex', mark: 'codex' as const } }

export function SessionScreen({ controller }: { controller: SessionController }) {
  const state = useSyncExternalStore(controller.subscribe, controller.read)
  const providers = useProviders(controller.source.providers)
  const appearance = useAppearance(controller.source.appearance)?.draft
  const { snapshot, selected, draftProjectId, workspaceDraft } = state
  const composerState = useSyncExternalStore(controller.composer.subscribe, controller.composer.read)
  const error = composerState.error ?? state.error
  const { select, action, configure, openDraft, chooseTarget, addProject, answer, send, stop, setDraft } = controller
  const [renaming, setRenaming] = useState<string>()
  const [deleting, setDeleting] = useState<SessionSummary>()
  const [adopting, setAdopting] = useState<SessionSummary>()
  const [collapsed, setCollapsed] = useState(false)
  const [dismissedVersionWarnings, setDismissedVersionWarnings] = useState<ReadonlySet<string>>(() => new Set())
  const [settingsOpen, setSettingsOpen] = useState(false)
  const [attachmentPickerTarget, setAttachmentPickerTarget] = useState<AttachmentTarget>()
  const [inspectingAttachment, setInspectingAttachment] = useState<string>()
  const [nativeInspection, setNativeInspection] = useState<AttachmentPreviewTarget>()
  const [settingsPage, setSettingsPage] = useState<SettingsPageId>('general')
  const focusReturn = useRef('button[aria-label="Settings"]')
  const openSettings = (fromShortcut = false) => {
    focusReturn.current =
      fromShortcut && document.activeElement?.matches('textarea[aria-label="Message"]')
        ? 'textarea[aria-label="Message"]'
        : 'button[aria-label="Settings"]'
    setSettingsOpen(true)
  }
  const openProviderSettings = (returnTo: string) => {
    setSettingsPage('providers')
    openSettings()
    focusReturn.current = returnTo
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
  const draft = controller.composer.readDraft() ?? ''
  const session = state.control?.summary
  const instanceId = selected ? session?.providerInstance : providers?.selectedId
  const instance = providers?.instances.find((entry) => entry.id === instanceId)
  const providerUpdates = providers?.updates
  const providerUpdate = providerUpdates?.entries.find((entry) => entry.providerInstance === instanceId)
  const setupCompatibility = setup?.availability?.compatibility
  const compatibility = controller.source.providers
    ? instance?.status === 'incompatible'
      ? 'broken'
      : instance?.status === 'unsupported'
        ? 'unsupported'
        : undefined
    : setupCompatibility?.status
  const compatibilityMessage = controller.source.providers
    ? instance?.reason
    : setupCompatibility && 'message' in setupCompatibility
      ? setupCompatibility.message
      : undefined
  const warningKey = JSON.stringify([
    instanceId ?? setup?.providerInstance,
    instance?.version ?? setup?.availability?.version
  ])
  const turn = state.control?.latestTurn ?? undefined
  const changes = selected ? state.changes?.sessions[selected] : undefined
  const boundary = changes ? changesBoundary(changes) : undefined
  const workspaceChanges = controller.source.workspaceChanges
  const sessionIds = useRef(new Set<string>())
  const panelSource = controller.source.sidePanels
  const panelStore = useMemo(
    () => panelSource && sidePanelStore(panelSource, (id) => !sessionIds.current.size || sessionIds.current.has(id)),
    [panelSource]
  )
  const sidePanel = useSidePanel(selected, { store: panelStore })
  // The tool list reads the Changes summary, so the query opens with the panel, not with Changes.
  useEffect(() => {
    workspaceChanges?.open(sidePanel.open ? selected : undefined)
    return () => workspaceChanges?.open()
  }, [workspaceChanges, sidePanel.open, selected])
  useEffect(() => {
    if (selected && !changes) controller.source.changes?.selectScope(selected, 'all')
  }, [controller, selected, changes])
  const restartContinuation = controller.restartContinuation
  const paging = useSessionPaging(state.timeline, controller)
  const conversation = state.conversation
  const questions = conversation?.questions.filter((request) => request.sessionId === selected) ?? []
  const activeProgress = turn ? conversation?.progress[turn.id] : undefined
  const activeTasks =
    activeProgress && 'phase' in activeProgress ? { tasks: activeProgress.tasks } : turnTaskList(activeProgress?.tasks)
  const contextUsage = contextUsageView(activeProgress?.context)
  const control = selected ? state.workControl?.sessions[selected] : undefined
  const workSource = controller.source.workControl
  const controlModes = selected
    ? workSource?.configure
      ? control?.next
      : undefined
    : workSource?.configureDraft
      ? state.workControl?.draft
      : undefined
  const modeCatalog = selected ? control?.catalog : state.workControl?.draftCatalog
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
  sessionIds.current = new Set(allSessions.map((row) => row.id))
  const allProjects = orderedProjects(snapshot?.projects ?? [])
  const tabs = useSessionTabs({
    selected,
    exists: (id) => allSessions.some((row) => row.id === id),
    onSelect: (id) => {
      void select(id)
    },
    onOpenDraft: () => {
      void openDraft()
    }
  })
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
      'toggle-plan-mode':
        controlModes?.runtimeMode &&
        controlModes.interactionMode &&
        modeCatalog?.supportsPlan !== false &&
        !state.workControl?.configuring
          ? () => configureModes({ interactionMode: controlModes.interactionMode === 'plan' ? 'default' : 'plan' })
          : undefined,
      'toggle-changes':
        selected && (controller.source.changes || workspaceChanges) ? () => sidePanel.toggleTool('changes') : undefined,
      'new-session': () => {
        void openDraft()
      },
      'previous-session': () => changeSelection(-1),
      'next-session': () => changeSelection(1)
    },
    !settingsOpen && !attachmentPickerTarget && !inspectingAttachment && !nativeInspection && !state.revert?.operation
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
    onMove: !row.projectId && controller.source.mockWorkspaces ? () => setAdopting(row) : undefined,
    onPromote:
      row.projectId || controller.source.mockWorkspaces
        ? undefined
        : () => {
            void action({ kind: 'promoteFolder', commandId: controller.commandId(), folder: row.workspace })
          },
    onDelete: () => setDeleting(row)
  })
  const selectedSummary = snapshot?.sessions.find((row) => row.id === selected)
  const currentProject = allProjects.find((project) => project.id === draftProjectId)
  const selection = control?.next.selection ?? (selected ? session?.latestModelSelection : setup?.selection)
  const catalog = controller.source.providers ? (instance?.models ?? []) : (setup?.availability?.models ?? [])
  const selectedModel = catalog.find((model) => model.id === selection?.model)
  const models = catalog.map((model) => ({
    id: model.id,
    label: model.label,
    effortLevels: model.efforts.map((id) => ({ id, label: id.charAt(0).toUpperCase() + id.slice(1) }))
  }))
  const modelLabel = providers
    ? (model: string, providerInstance = instanceId) =>
        providers.instances.find((entry) => entry.id === providerInstance)?.models.find((entry) => entry.id === model)
          ?.label ?? model
    : modelLabeller(setup)
  const notices = (
    <>
      {storageError ? <StorageErrorNotice error={storageError} path={snapshot?.storage?.path} /> : null}
      {recoveryError ? <RuntimeRecoveryNotice error={recoveryError} /> : null}
    </>
  )
  const updateProviders = (providerInstance: string | null) =>
    action({ kind: 'updateProviders', commandId: controller.commandId(), providerInstance })
  const latestUpdates = providerUpdatesView(providers)
  const retryUpdates =
    providerUpdates?.entries.filter((entry) => entry.state === 'failed' && !entry.manualCommand) ?? []
  const dismissibleUpdates =
    providerUpdates?.entries.filter((entry) => entry.state === 'failed' || entry.state === 'outdated') ?? []
  const versionNotice =
    providerUpdate?.state === 'updating' ? (
      <ProviderUpdatingNotice provider={provider} version={providerUpdate.latestVersion} />
    ) : compatibilityMessage &&
      (compatibility === 'broken' || (compatibility === 'unsupported' && !dismissedVersionWarnings.has(warningKey))) ? (
      <ProviderVersionNotice
        provider={provider}
        compatibility={compatibility}
        message={compatibilityMessage}
        updateVersion={
          providerUpdate?.state === 'available' && !providerUpdate.manualCommand
            ? providerUpdate.latestVersion
            : undefined
        }
        onUpdate={providerUpdate ? () => void updateProviders(providerUpdate.providerInstance) : undefined}
        onOpenSettings={
          controller.source.providers
            ? () => openProviderSettings('[data-slot="provider-version-notice"] button:first-child')
            : undefined
        }
        onDismiss={() => setDismissedVersionWarnings((warnings) => new Set(warnings).add(warningKey))}
      />
    ) : null
  const attachmentSource = controller.source.attachments
  const native = controller.composer.native
  const mockAttachments = attachmentSource && 'selectionChoices' in attachmentSource ? attachmentSource : undefined
  const attachmentTarget = controller.attachmentTarget
  const attachmentKey = attachmentTargetKey(attachmentTarget)
  useEffect(() => {
    setNativeInspection(undefined)
  }, [attachmentKey, settingsOpen])
  const attached = controller.draftAttachments
  const attachmentReason =
    controller.attachmentBlockReason ?? (queueMode ? controller.attachmentQueueReason : undefined)
  const inspectedAttachment = [...attached, ...(composerState.attachments?.saved ?? [])].find(
    (item) => item.id === inspectingAttachment
  )
  const inspectedDraft =
    nativeInspection?.kind === 'draft' && attachmentTargetKey(nativeInspection.target) === attachmentKey
      ? attached.find((item) => item.id === nativeInspection.attachmentId)
      : undefined
  const inspectedQueue =
    nativeInspection?.kind === 'queue' && selected === nativeInspection.sessionId
      ? control?.queue
          .find((item) => item.id === nativeInspection.queuedMessageId)
          ?.attachments?.find((item) => item.id === nativeInspection.attachmentId)
      : undefined
  const closeNativeInspection = () => setNativeInspection(undefined)
  const savedMessageAttachments = (message: HistoryItem) =>
    message.attachments?.length ? (
      <>
        <SavedAttachments
          items={message.attachments.map((item) => durableAttachmentDetail(item, 'message'))}
          onInspect={(attachmentId) =>
            setNativeInspection({
              kind: 'message',
              sessionId: message.sessionId,
              itemId: message.id,
              attachmentId
            })
          }
        />
        {native &&
        nativeInspection?.kind === 'message' &&
        nativeInspection.sessionId === selected &&
        nativeInspection.itemId === message.id
          ? message.attachments
              .filter((item) => item.id === nativeInspection.attachmentId)
              .map((item) => (
                <NativeAttachmentPreview
                  key={item.id}
                  source={native}
                  target={nativeInspection}
                  detail={durableAttachmentDetail(item, 'message')}
                  onClose={closeNativeInspection}
                />
              ))
          : null}
      </>
    ) : (
      <SavedAttachments
        items={controller
          .savedAttachments({
            sessionId: message.sessionId,
            turnId: message.turnId,
            messageId: message.id
          })
          .map((item) => attachmentDetail(item))}
        onInspect={setInspectingAttachment}
      />
    )
  const composerContent = (
    <Composer
      draft={draft}
      attachments={attached.map(attachmentChip)}
      allowPendingAttachments={!!native}
      onAttach={
        native
          ? () => void controller.composer.pick()
          : mockAttachments
            ? () => setAttachmentPickerTarget(attachmentTarget)
            : undefined
      }
      onRemoveAttachment={attachmentSource && !composerState.sending ? controller.removeAttachment : undefined}
      onInspectAttachment={
        native
          ? (attachmentId) => setNativeInspection({ kind: 'draft', target: attachmentTarget, attachmentId })
          : mockAttachments
            ? setInspectingAttachment
            : undefined
      }
      attachmentFeedback={
        attachmentSource ? (
          <AttachmentFeedback
            items={attached.map((item) => attachmentDetail(item, !native))}
            reason={attachmentReason}
            onRetry={controller.retryAttachment}
          />
        ) : undefined
      }
      onDraftChange={setDraft}
      turn={composerTurn(storageError ? undefined : turn)}
      sendMode={queueMode ? 'queue' : 'send'}
      alternateMode={!attached.length && workSource?.steer && canSteerTurn(control, turn) ? 'steer' : undefined}
      disabledReason={
        state.workControl?.configuring
          ? 'Updating work settings…'
          : block
            ? composerBlockText(block)
            : (attachmentReason ?? (queueMode ? control?.selectionReason : undefined))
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
              disabled={state.workControl?.configuring}
              modes={providerWorkModes(modeCatalog)}
              effectiveLabel={
                controlModes.interactionMode === 'plan' ? (modeCatalog?.planRuntimeLabel ?? undefined) : undefined
              }
              modeId={controlModes.runtimeMode}
              onModeChange={(runtimeMode) =>
                configureModes({
                  runtimeMode,
                  ...(modeCatalog?.planRuntimeLabel ? { interactionMode: 'default' } : {})
                })
              }
            />
            {modeCatalog?.supportsPlan !== false ? (
              <InteractionModeToggle
                shortcut="toggle-plan-mode"
                disabled={state.workControl?.configuring}
                planning={controlModes.interactionMode === 'plan'}
                onPlanningChange={(planning) => configureModes({ interactionMode: planning ? 'plan' : 'default' })}
              />
            ) : null}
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
                selected && (!workSource?.configure || workSource.canConfigureSelection === false)
                  ? sessionOptionsFixedReason
                  : controller.source.providers && instanceId
                    ? controller.source.providers.unavailableReason(instanceId)
                    : undefined
              }
              onModelChange={(model) =>
                control && workSource?.configure && workSource.canConfigureSelection !== false
                  ? controller.configureWork({
                      selection: {
                        ...control.next.selection,
                        model,
                        effort: catalog.find((choice) => choice.id === model)?.defaultEffort ?? null
                      }
                    })
                  : configure(model)
              }
              onEffortChange={(effort) =>
                control && workSource?.configure && workSource.canConfigureSelection !== false
                  ? controller.configureWork({ selection: { ...control.next.selection, effort } })
                  : void configure(setup?.selection?.model, effort)
              }
              onFastChange={() => {}}
              onOptionChange={() => {}}
            />
            {contextUsage ? <ContextUsageRing usage={contextUsage} /> : null}
          </>
        ) : undefined
      }
      onSend={(mode) => void send(mode, turn?.id)}
      onStop={() => void stop()}
      autoFocus
    />
  )
  const composer = attachmentSource ? (
    <AttachmentIntake
      nativeDragging={composerState.dragging}
      onTextPaste={native ? controller.composer.pasteText : undefined}
      onFiles={(origin, files) => {
        if (native) controller.composer.files(origin, files)
        else
          controller.intakeAttachments(
            origin,
            files.map(({ name, type, size }) => ({ name, type, size }))
          )
      }}
    >
      {composerContent}
    </AttachmentIntake>
  ) : (
    composerContent
  )
  const workspaceSource = controller.source.workspaces
  const mockWorkspaces = controller.source.mockWorkspaces
  const managed = workspaceSource !== undefined && !workspaceSource.fixtureFolder
  const managedDraft = managed && !currentProject && workspace === workspaceSource.managedWorkspace
  const location = currentProject
    ? { kind: 'project' as const, project: projectView(currentProject, allProjects) }
    : {
        kind: 'folder' as const,
        path: workspace,
        managed: managedDraft
      }
  const quit = () => void controller.quit()
  const adoption = state.mockWorkspaces?.move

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
    <TimelineDetailSettings source={controller.source.settings}>
      <OpenFileContext.Provider
        value={controller.source.editor && selected && !state.selectionPending ? controller.openEditor : undefined}
      >
        <AppShell
          className="h-dvh"
          translucentSidebar={appearance?.translucentSidebar}
          translucentConversation={appearance?.translucentConversation}
          translucentComposer={appearance?.translucentComposer}
          transparency={appearance?.transparency}
          sidebarCollapsed={collapsed}
          onSidebarCollapsedChange={setCollapsed}
          sidebar={
            <SessionSidebar
              projects={allProjects}
              sessions={allSessions}
              selected={selected}
              renaming={renaming}
              onRenameDone={() => setRenaming(undefined)}
              onSelect={(id) => {
                void select(id)
              }}
              onNew={(project) => {
                void openDraft(project)
              }}
              onAddProject={() => {
                void addProject()
              }}
              sessionActions={sessionActions}
              onCommand={action}
              modelLabel={modelLabel}
              commandId={controller.commandId}
            />
          }
          tabs={
            <SessionTabStrip
              tabs={sessionTabs(tabs.ids, allSessions)}
              currentId={tabs.current}
              onSelect={tabs.select}
              onClose={tabs.close}
              onNewTab={tabs.openDraftTab}
            />
          }
          titlebarActions={
            <SessionActions
              sidePanelOpen={sidePanel.open}
              onSidePanelOpenChange={
                selected && (controller.source.changes || workspaceChanges) ? sidePanel.toggle : undefined
              }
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
            !sidePanel.open || !selected || !(workspaceChanges || changes) ? undefined : sidePanel.tool === 'changes' &&
              workspaceChanges ? (
              <ChangesPanel
                key={`workspace:${selected}`}
                workspace
                state={workspaceChangesView(
                  state.workspaceChanges?.sessionId === selected ? state.workspaceChanges : undefined
                )}
                refreshing={state.workspaceChanges?.sessionId !== selected || state.workspaceChanges.pending}
                onBack={sidePanel.showTools}
                onClose={sidePanel.close}
                onRefresh={workspaceChanges.refresh}
                onRetry={workspaceChanges.refresh}
              />
            ) : sidePanel.tool === 'changes' && changes ? (
              <ChangesPanel
                key={selected}
                state={changesView(changes)}
                scopes={changesScopes(changes)}
                scopeId={changes.selectedScope}
                notice={boundary ? <ChangesBoundary view={boundary} /> : undefined}
                onBack={sidePanel.showTools}
                onClose={sidePanel.close}
                onScopeChange={(scope) => controller.source.changes!.selectScope(selected, scope)}
                onInitializeGit={() => controller.source.changes!.initializeGit(selected)}
                onRetry={canRetryCapture(changes) ? () => controller.source.changes!.retry(selected) : undefined}
                onLoadDiff={(path) => controller.source.changes!.loadLargeFile(selected, path)}
                onInspectRevert={controller.source.revert ? controller.previewRevert : undefined}
              />
            ) : (
              <PanelTools
                tools={[
                  changesTool(
                    workspaceChanges
                      ? workspaceChangesView(
                          state.workspaceChanges?.sessionId === selected ? state.workspaceChanges : undefined
                        )
                      : changes && changesView(changes),
                    !!workspaceChanges
                  )
                ]}
                onOpen={sidePanel.showTool}
                onClose={sidePanel.close}
              />
            )
          }
          statusBar={
            <StatusBar
              onOpenSettings={controller.source.providers ? () => openSettings() : undefined}
              leading={
                providerUpdates ? (
                  <ProviderUpdateIndicator
                    updates={latestUpdates}
                    onUpdate={() => void updateProviders(null)}
                    onRetry={
                      retryUpdates.length
                        ? async () => {
                            for (const entry of retryUpdates) {
                              if (!(await updateProviders(entry.providerInstance))) break
                            }
                          }
                        : undefined
                    }
                    onDismiss={async () => {
                      for (const entry of dismissibleUpdates) {
                        if (
                          !(await action({
                            kind: 'dismissProviderUpdate',
                            commandId: controller.commandId(),
                            providerInstance: entry.providerInstance
                          }))
                        )
                          break
                      }
                    }}
                    onOpenSettings={() => openProviderSettings('[aria-label^="Provider updates,"]')}
                  />
                ) : undefined
              }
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
            {attachmentPickerTarget && mockAttachments ? (
              <AttachmentPicker
                choices={mockAttachments.selectionChoices.map(attachmentChoice)}
                notice={mockAttachments.selectionNotice}
                onClose={() => setAttachmentPickerTarget(undefined)}
                onSelect={(ids) => {
                  controller.intakeAttachments(
                    'select',
                    mockAttachments.selectionChoices.filter((_, index) => ids.includes(String(index))),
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
            {native && nativeInspection && (inspectedDraft || inspectedQueue) ? (
              <NativeAttachmentPreview
                source={native}
                target={nativeInspection}
                detail={
                  inspectedDraft
                    ? attachmentDetail(inspectedDraft, false)
                    : durableAttachmentDetail(inspectedQueue!, 'queue')
                }
                onClose={closeNativeInspection}
                onRetry={inspectedDraft ? () => controller.retryAttachment(inspectedDraft.id) : undefined}
              />
            ) : null}
            {adopting && mockWorkspaces ? (
              <ProjectAdoptionDialog
                view={{
                  title: allSessions.find((row) => row.id === adopting.id)?.title ?? adopting.title,
                  source: adoption?.source ?? adopting.workspace,
                  projects: allProjects,
                  preview: adoption
                }}
                onClose={() => {
                  mockWorkspaces.dismiss()
                  setAdopting(undefined)
                }}
                onPreview={(target) => {
                  void mockWorkspaces.preview(adopting.id, target).catch((error) => controller.setError(String(error)))
                }}
                onResolve={(path, choice) => mockWorkspaces.resolve(path, choice)}
                onConfirm={() => {
                  void mockWorkspaces.confirm().catch((error) => controller.setError(String(error)))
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
                      recentFolders={!managed || mockWorkspaces ? recentFolders(allSessions) : undefined}
                      onRecentFolder={(path) => {
                        void chooseTarget(path, null)
                      }}
                      onChooseFolder={() =>
                        managed
                          ? void chooseTarget(workspaceSource.managedWorkspace, null)
                          : void controller.chooseFolder()
                      }
                      onAddProject={() => {
                        void addProject()
                      }}
                    />
                    <ProviderInstancePicker
                      instances={
                        providers && controller.source.providers
                          ? providers.instances.map((entry) => providerChoice(entry, controller.source.providers!))
                          : [codexInstance]
                      }
                      instanceId={providers?.selectedId ?? codexInstance.id}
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
                      view={providerSetup(setup, versionNotice ? (compatibilityMessage ?? undefined) : undefined)}
                      managed={managedDraft}
                      workspaceReadOnly={managed && !mockWorkspaces}
                      workspace={workspace}
                      onWorkspaceChange={controller.editWorkspace}
                      onRefresh={() =>
                        controller.source.providers &&
                        providers &&
                        (mockWorkspaces || (workspaceDraft.checked && workspace === setup.workspace))
                          ? void controller.workAction(() =>
                              controller.source.providers!.recheck(providers.selectedId, controller.commandId())
                            )
                          : void configure()
                      }
                    />
                    {error ? <ActionErrorNotice error={error} /> : null}
                    {versionNotice}
                  </>
                }
              />
            ) : (
              <SessionView
                key={selected}
                history={paging}
                timeline={
                  <>
                    {notices}
                    {session && (state.mockWorkspaces || (managed && !session.projectId)) ? (
                      <WorkspaceSessionNotice
                        workspace={session.workspace}
                        titleState={state.mockWorkspaces?.titles[session.id]}
                      />
                    ) : null}
                    {state.timeline?.turns.entries().map((row) => {
                      const active = row.status === 'working' || row.status === 'stopping'
                      const pending =
                        state.control?.pendingRequests.filter(
                          (request) => request.turnId === row.id && !request.question
                        ) ?? []
                      const pendingQuestions = questions.filter(
                        (request) => request.turnId === row.id && request.status === 'pending'
                      )
                      const liveProgress = conversation?.progress[row.id]
                      const simulated = liveProgress && 'phase' in liveProgress ? liveProgress : undefined
                      const artifacts = simulated
                        ? conversationArtifacts(simulated, active)
                        : { tasks: active ? undefined : turnTaskList(row.progress?.tasks) }
                      const recovery = restartContinuation?.turnId === row.id ? restartContinuation : undefined
                      return (
                        <HistoryTurn
                          key={row.id}
                          history={state.timeline!}
                          turn={row}
                          now={now}
                          modelLabel={modelLabel}
                          tokensLabel={simulated ? undefined : turnTokensLabel(row.progress?.usage)}
                          attachments={savedMessageAttachments(row.userMessage)}
                          workFooter={
                            <>
                              {pending.map((request) => (
                                <AwaitingRequestRow key={request.id} kind="approval" title={awaitingTitle(request)} />
                              ))}
                              {pendingQuestions.map((request) => (
                                <AwaitingRequestRow
                                  key={request.id}
                                  kind="question"
                                  title={request.questions[0]?.prompt ?? 'Question from the agent'}
                                />
                              ))}
                              {active && !pending.length && !pendingQuestions.length ? (
                                row.status === 'stopping' || simulated?.phase === 'finalizing' ? (
                                  <TurnActivityLine
                                    label={row.status === 'stopping' ? 'Stopping…' : 'Finalizing changes…'}
                                  />
                                ) : row.status === 'working' ? (
                                  <TurnWorkingLine />
                                ) : null
                              ) : null}
                            </>
                          }
                          artifacts={<ConversationArtifacts {...artifacts} />}
                          kept={
                            <>
                              {changes?.turns.some(
                                (capture) => capture.turnId === row.id && capture.status === 'failed'
                              ) ? (
                                <ChangesBoundary
                                  view={captureFailureView}
                                  onReview={() => {
                                    controller.source.changes!.selectScope(row.sessionId, row.id)
                                    sidePanel.showTool('changes')
                                  }}
                                />
                              ) : null}
                              {recovery ? (
                                <RecoveryNotice
                                  view={{
                                    ...recovery,
                                    canContinue: recovery.canContinue && !block,
                                    reason: block?.kind === 'engine' ? block.reason : recovery.reason
                                  }}
                                  onContinue={() => void controller.continueRestart(row.sessionId, row.id)}
                                  onCancel={() => void controller.cancelRestart(row.sessionId, row.id)}
                                />
                              ) : null}
                            </>
                          }
                        />
                      )
                    })}
                    {error ? <ActionErrorNotice error={error} /> : null}
                  </>
                }
                dock={
                  <>
                    {state.historyRead ? (
                      <HistoryContent view={state.historyRead} onRetry={controller.reloadHistory} />
                    ) : null}
                    {controller.source.editor && selected && !state.selectionPending ? (
                      <SessionEditorNotice
                        source={controller.source.editor}
                        sessionId={selected}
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
                        onInspectAttachment={
                          native
                            ? (queuedMessageId, attachmentId) =>
                                setNativeInspection({
                                  kind: 'queue',
                                  sessionId: selected,
                                  queuedMessageId,
                                  attachmentId
                                })
                            : undefined
                        }
                        onSteer={(id) => {
                          if (turn && workSource?.steerQueued)
                            void controller.workAction(() =>
                              workSource.steerQueued!(selected, id, controller.commandId(), turn.id)
                            )
                        }}
                        onStop={() => void stop()}
                      />
                    ) : null}
                    {!storageError &&
                    state.control?.pendingRequests.some((request) => !request.question && request.status === 'pending')
                      ? state.control.pendingRequests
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
                    {activeTasks &&
                    (turn?.status === 'working' || turn?.status === 'stopping') &&
                    !questions.some((q) => q.status === 'pending') ? (
                      <DockedTaskList key={turn.id} list={activeTasks} />
                    ) : null}
                    {versionNotice}
                  </>
                }
                composer={composer}
              />
            )}
          </>
        </AppShell>
      </OpenFileContext.Provider>
    </TimelineDetailSettings>
  )
}
