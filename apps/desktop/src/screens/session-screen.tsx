import { HistoryTurn } from './history-turn'
import { useSessionPaging } from './use-session-paging'
import { attachmentTargetKey } from '@/app-source/attachment-source'
import type { AttachmentPreviewTarget } from '@/app-source/attachment-source'
import { AttachmentIntake } from '@/components/attachments/attachment-intake'
import { AttachmentFeedback, SavedAttachments } from '@/components/attachments/attachment-details'
import { attachmentChip, attachmentDetail, durableAttachmentDetail } from './attachment-mapping'
import { NativeAttachmentPreview } from './native-attachment-preview'
import { SessionEditorNotice } from './session-editor-notice'
import { OpenFileContext } from '@/components/session-timeline/file-reference'
import { workspaceChangesView } from './workspace-changes-mapping'
import { ChangesPanel } from '@/components/changes-panel/changes-panel'
import { useEffect, useMemo, useRef, useState, useSyncExternalStore, type ReactNode } from 'react'
import type { SessionController } from '@/app/session-controller'
import { usePresentationTime } from '@/lib/presentation-clock'
import { AppShell } from '@/components/app-shell/app-shell'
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
import type { ProviderState } from '@/app-source/provider-source'
import { ContextUsageRing } from '@/components/composer/context-usage-ring'
import { LaunchConnectionNotice } from '@/components/new-session/launch-connection'
import { NewSessionLaunch } from '@/components/new-session/new-session-launch'
import { ProjectPicker } from '@/components/new-session/project-picker'
import { ProviderInstancePicker } from '@/components/new-session/provider-instance-picker'
import { WorkspaceSessionNotice } from '@/components/session-list/workspace-session-notice'
import { DeleteSessionDialog } from '@/components/session-list/delete-session-dialog'
import type { SessionMenuActions } from '@/components/session-list/session-menu'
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
import type { DraftState, HistoryItem, SessionSummary } from '@/generated/contracts'
import { useShortcuts } from '@/lib/use-shortcuts'
import { composerBlock, composerTurn } from './composer-mapping'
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
import { contextUsageView, turnTaskList, turnTokensLabel } from './conversation-mapping'
import { SettingsScreen } from './settings-screen'
import { ComposerDropOwner } from './composer-drop-owner'
import { useAppearance } from './use-appearance'
import { useProviders } from './use-providers'
import type { SettingsPageId } from '@/components/settings/settings-view'
import { TimelineDetailSettings } from './timeline-detail-settings'
import { providerChoice, providerMark, providerUpdatesView } from './provider-mapping'
import { ProviderUpdateRequests } from '@/app/provider-update-requests'
import { canSteerTurn, workControlView, providerWorkModes } from './work-control-mapping'

/** Legacy sources without the provider projection expose the original default. */
const codexInstance = { id: 'default', provider: { name: 'Codex', mark: 'codex' as const } }

type ModelLabel = (model: string, providerInstance?: string) => string

/** The provider version warnings a reader dismissed, and where their actions lead. */
type VersionWarnings = {
  dismissed: ReadonlySet<string>
  dismiss: (key: string) => void
  updateRequests: ProviderUpdateRequests
  openProviderSettings: (returnTo: string) => void
}

/** The provider instance the composer in view targets: the selected Session's, else the draft's. */
function providerTarget(
  controller: SessionController,
  providers: ProviderState | undefined,
  selected: string | undefined,
  session: SessionSummary | undefined,
  setup: DraftState | null | undefined
) {
  const instanceId = selected ? session?.providerInstance : providers?.selectedId
  const instance = providers?.instances.find((entry) => entry.id === instanceId)
  const providerUpdate = providers?.updates?.entries.find((entry) => entry.providerInstance === instanceId)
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
  const provider = instance?.provider ?? session?.provider ?? setup?.provider ?? 'Codex'
  return { instanceId, instance, providerUpdate, compatibility, compatibilityMessage, warningKey, provider }
}

function versionNoticeOf(
  controller: SessionController,
  target: ReturnType<typeof providerTarget>,
  warnings: VersionWarnings
) {
  const { providerUpdate, compatibility, compatibilityMessage, warningKey, provider } = target
  return providerUpdate?.state === 'updating' ? (
    <ProviderUpdatingNotice provider={provider} version={providerUpdate.latestVersion} />
  ) : compatibilityMessage &&
    (compatibility === 'broken' || (compatibility === 'unsupported' && !warnings.dismissed.has(warningKey))) ? (
    <ProviderVersionNotice
      provider={provider}
      compatibility={compatibility}
      message={compatibilityMessage}
      updateVersion={
        providerUpdate?.state === 'available' && !providerUpdate.manualCommand
          ? providerUpdate.latestVersion
          : undefined
      }
      onUpdate={providerUpdate ? () => void warnings.updateRequests.update(providerUpdate.providerInstance) : undefined}
      onOpenSettings={
        controller.source.providers
          ? () => warnings.openProviderSettings('[data-slot="provider-version-notice"] button:first-child')
          : undefined
      }
      onDismiss={() => warnings.dismiss(warningKey)}
    />
  ) : null
}

/** The send block the composer shows; a working Turn with work control queues instead. */
function shownBlock(sendBlock: Parameters<typeof composerBlock>[0], hasWorkControl: boolean) {
  return sendBlock?.kind === 'turn-working' && hasWorkControl ? undefined : composerBlock(sendBlock)
}

/**
 * The Session screen. The frame subscribes only to the selection and snapshot-wide state; the
 * sidebar, tab strip, open Session, composer and side panel each subscribe to the view they read,
 * so a change re-renders only its readers.
 */
export function SessionScreen({ controller }: { controller: SessionController }) {
  const frame = useSyncExternalStore(controller.frame.subscribe, controller.frame.read)
  const providers = useProviders(controller.source.providers)
  const appearance = useAppearance(controller.source.appearance)?.draft
  const { selected, setup, workspaceDraft } = frame
  const updateRequests = useMemo(
    () =>
      new ProviderUpdateRequests(controller.action, controller.commandId, () => controller.source.providers?.read()),
    [controller]
  )
  useSyncExternalStore(updateRequests.subscribe, updateRequests.read)
  const { select, action, openDraft, addProject } = controller
  const [renaming, setRenaming] = useState<string>()
  const [deleting, setDeleting] = useState<SessionSummary>()
  const [collapsed, setCollapsed] = useState(false)
  const [dismissedVersionWarnings, setDismissedVersionWarnings] = useState<ReadonlySet<string>>(() => new Set())
  const [settingsOpen, setSettingsOpen] = useState(false)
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
  const storageError = frame.storage?.error
  const recoveryError = frame.runtimeRecoveryError
  const providerUpdates = providers?.updates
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
  sessionIds.current = new Set(frame.sessionIds)
  const tabs = useSessionTabs({
    selected,
    exists: (id) => sessionIds.current.has(id),
    onSelect: (id) => {
      void select(id)
    },
    onOpenDraft: () => {
      void openDraft()
    }
  })
  const changeSelection = (step: number) => {
    const { sessions, projects } = controller.sidebar.read()
    const allSessions = orderedSessions(sessions)
    const allProjects = orderedProjects(projects)
    const listOrder = [
      ...allSessions.filter((row) => row.pinned),
      ...allProjects.flatMap((project) => allSessions.filter((row) => !row.pinned && row.projectId === project.id)),
      ...allSessions.filter((row) => !row.pinned && !row.projectId)
    ]
    if (!listOrder.length) return
    const current = listOrder.findIndex((row) => row.id === selected)
    const next =
      current < 0 ? (step > 0 ? 0 : listOrder.length - 1) : Math.max(0, Math.min(listOrder.length - 1, current + step))
    void select(listOrder[next]!.id)
  }
  const shortcutsEnabled = !settingsOpen && !nativeInspection
  useShortcuts(
    {
      'open-settings': controller.source.providers ? () => openSettings(true) : undefined,
      'toggle-sidebar': () => setCollapsed((value) => !value),
      'toggle-changes': selected && workspaceChanges ? () => sidePanel.toggleTool('changes') : undefined,
      'new-session': () => {
        void openDraft()
      },
      'previous-session': () => changeSelection(-1),
      'next-session': () => changeSelection(1)
    },
    shortcutsEnabled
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
    onPromote: row.projectId
      ? undefined
      : () => {
          void action({ kind: 'promoteFolder', commandId: controller.commandId(), folder: row.workspace })
        },
    onDelete: () => setDeleting(row)
  })
  /** Model display names from the provider catalog; a model without an instance belongs to `defaultInstance`. */
  const modelLabelFor = (defaultInstance?: string): ModelLabel =>
    providers
      ? (model: string, providerInstance = defaultInstance) =>
          providers.instances.find((entry) => entry.id === providerInstance)?.models.find((entry) => entry.id === model)
            ?.label ?? model
      : modelLabeller(setup)
  const notices = (
    <>
      {storageError ? (
        <StorageErrorNotice
          error={storageError}
          path={frame.storage?.path}
          savingStopped={frame.storage?.fault === 'writeFailed'}
        />
      ) : null}
      {recoveryError ? <RuntimeRecoveryNotice error={recoveryError} /> : null}
    </>
  )
  const versionWarnings: VersionWarnings = {
    dismissed: dismissedVersionWarnings,
    dismiss: (key) => setDismissedVersionWarnings((warnings) => new Set(warnings).add(key)),
    updateRequests,
    openProviderSettings
  }
  const latestUpdates = providerUpdatesView(providers)
  const retryable = providerUpdates?.entries.some(
    (entry) => (entry.state === 'failed' || entry.state === 'outdated') && !entry.manualCommand
  )
  const native = controller.composer.native
  const attachmentKey = attachmentTargetKey(controller.attachmentTarget)
  useEffect(() => {
    setNativeInspection(undefined)
  }, [attachmentKey, settingsOpen])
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
      // An element, though empty: UserMessage hides an empty text bubble only when it is given attachments.
      <></>
    )
  const composer = (
    <ComposerPane
      controller={controller}
      providers={providers}
      setup={setup}
      storageError={storageError}
      shortcutsEnabled={shortcutsEnabled}
      onInspect={setNativeInspection}
    />
  )
  const workspaceSource = controller.source.workspaces
  const managed = workspaceSource !== undefined && !workspaceSource.fixtureFolder

  if (settingsOpen && controller.source.providers)
    return (
      <SettingsScreen
        controller={controller}
        page={settingsPage}
        onPageChange={setSettingsPage}
        onClose={closeSettings}
        updateRequests={updateRequests}
      />
    )

  return (
    <TimelineDetailSettings source={controller.source.settings}>
      <OpenFileContext.Provider
        value={controller.source.editor && selected && !frame.selectionPending ? controller.openEditor : undefined}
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
            <SidebarPane
              controller={controller}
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
              modelLabel={modelLabelFor()}
            />
          }
          tabs={<TabsPane controller={controller} tabs={tabs} sessionActions={sessionActions} />}
          titlebarActions={
            <SessionActions
              sidePanelOpen={sidePanel.open}
              onSidePanelOpenChange={selected && workspaceChanges ? sidePanel.toggle : undefined}
            />
          }
          rightPanel={
            !sidePanel.open || !selected || !workspaceChanges ? undefined : (
              <ChangesPane controller={controller} selected={selected} sidePanel={sidePanel} />
            )
          }
          statusBar={
            <StatusBar
              onOpenSettings={controller.source.providers ? () => openSettings() : undefined}
              leading={
                providerUpdates ? (
                  <ProviderUpdateIndicator
                    updates={latestUpdates}
                    onUpdate={() => void updateRequests.update(null)}
                    onRetry={retryable ? () => void updateRequests.retry() : undefined}
                    onDismiss={() => void updateRequests.dismiss(['failed', 'outdated'])}
                    onUpdatedSeen={() => void updateRequests.dismiss(['updated'])}
                    updatePending={updateRequests.updatePending()}
                    dismissPending={updateRequests.dismissPending()}
                    onOpenSettings={() => openProviderSettings('[aria-label^="Provider updates,"]')}
                  />
                ) : undefined
              }
            />
          }
        >
          <>
            {native && nativeInspection ? (
              <InspectedAttachment
                controller={controller}
                target={nativeInspection}
                attachmentKey={attachmentKey}
                selected={selected}
                onClose={closeNativeInspection}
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
              data-engine-ready={frame.connected ? 'true' : 'false'}
              data-selection-pending={String(frame.selectionPending)}
            />
            {!selected && setup && !storageError ? (
              <LaunchPane
                controller={controller}
                providers={providers}
                setup={setup}
                workspace={workspaceDraft.value}
                workspaceChecked={workspaceDraft.checked}
                draftProjectId={frame.draftProjectId}
                notices={notices}
                versionWarnings={versionWarnings}
                composer={composer}
              />
            ) : (
              <OpenSession
                controller={controller}
                providers={providers}
                setup={setup}
                storageError={storageError}
                managed={managed}
                notices={notices}
                modelLabelFor={modelLabelFor}
                savedMessageAttachments={savedMessageAttachments}
                onInspect={setNativeInspection}
                versionWarnings={versionWarnings}
                composer={composer}
              />
            )}
          </>
        </AppShell>
      </OpenFileContext.Provider>
    </TimelineDetailSettings>
  )
}

/** The sidebar's Session list; it renders when the listed Sessions or projects change. */
function SidebarPane({
  controller,
  ...props
}: {
  controller: SessionController
  selected?: string
  renaming?: string
  onRenameDone: () => void
  onSelect: (id: string) => void
  onNew: (project?: Parameters<SessionController['openDraft']>[0]) => void
  onAddProject: () => void
  sessionActions: (row: SessionSummary) => SessionMenuActions
  modelLabel: ModelLabel
}) {
  const { sessions, projects } = useSyncExternalStore(controller.sidebar.subscribe, controller.sidebar.read)
  return (
    <SessionSidebar
      projects={orderedProjects(projects)}
      sessions={orderedSessions(sessions)}
      selected={props.selected}
      renaming={props.renaming}
      onRenameDone={props.onRenameDone}
      onSelect={props.onSelect}
      onNew={props.onNew}
      onAddProject={props.onAddProject}
      sessionActions={props.sessionActions}
      onCommand={controller.action}
      modelLabel={props.modelLabel}
      commandId={controller.commandId}
    />
  )
}

/** The window bar's tabs; titles and menus follow the listed Sessions. */
function TabsPane({
  controller,
  tabs,
  sessionActions
}: {
  controller: SessionController
  tabs: ReturnType<typeof useSessionTabs>
  sessionActions: (row: SessionSummary) => SessionMenuActions
}) {
  const { sessions } = useSyncExternalStore(controller.sidebar.subscribe, controller.sidebar.read)
  const allSessions = orderedSessions(sessions)
  return (
    <SessionTabStrip
      tabs={sessionTabs(tabs.ids, allSessions)}
      currentId={tabs.current}
      onSelect={tabs.select}
      onClose={tabs.close}
      onNewTab={tabs.openDraftTab}
      menu={(sessionId) => {
        const row = allSessions.find(({ id }) => id === sessionId)
        return row ? { view: { pinned: row.pinned, unread: row.unread }, actions: sessionActions(row) } : undefined
      }}
    />
  )
}

/** The selected Session's Changes side panel; it renders when its workspace changes do. */
function ChangesPane({
  controller,
  selected,
  sidePanel
}: {
  controller: SessionController
  selected: string
  sidePanel: ReturnType<typeof useSidePanel>
}) {
  const store = controller.selectedSession
  const changes = useSyncExternalStore(store.subscribe, () => store.read().workspaceChanges)
  const workspaceChanges = controller.source.workspaceChanges!
  return sidePanel.tool === 'changes' ? (
    <ChangesPanel
      key={`workspace:${selected}`}
      workspace
      state={workspaceChangesView(changes?.sessionId === selected ? changes : undefined)}
      refreshing={changes?.sessionId !== selected || changes.pending}
      onBack={sidePanel.showTools}
      onClose={sidePanel.close}
      onRefresh={workspaceChanges.refresh}
      onRetry={workspaceChanges.refresh}
    />
  ) : (
    <PanelTools
      tools={[changesTool(workspaceChangesView(changes?.sessionId === selected ? changes : undefined))]}
      onOpen={sidePanel.showTool}
      onClose={sidePanel.close}
    />
  )
}

/** The native preview of a draft or queued attachment the reader inspects. */
function InspectedAttachment({
  controller,
  target,
  attachmentKey,
  selected,
  onClose
}: {
  controller: SessionController
  target: AttachmentPreviewTarget
  attachmentKey: string
  selected?: string
  onClose: () => void
}) {
  useSyncExternalStore(controller.composer.subscribe, controller.composer.read)
  const store = controller.selectedSession
  const work = useSyncExternalStore(store.subscribe, () => store.read().work)
  const native = controller.composer.native!
  const attached = controller.draftAttachments
  const inspectedDraft =
    target.kind === 'draft' && attachmentTargetKey(target.target) === attachmentKey
      ? attached.find((item) => item.id === target.attachmentId)
      : undefined
  const inspectedQueue =
    target.kind === 'queue' && selected === target.sessionId
      ? work?.queue
          .find((item) => item.id === target.queuedMessageId)
          ?.attachments?.find((item) => item.id === target.attachmentId)
      : undefined
  return inspectedDraft || inspectedQueue ? (
    <NativeAttachmentPreview
      source={native}
      target={target}
      detail={inspectedDraft ? attachmentDetail(inspectedDraft) : durableAttachmentDetail(inspectedQueue!, 'queue')}
      onClose={onClose}
      onRetry={inspectedDraft ? () => controller.retryAttachment(inspectedDraft.id) : undefined}
    />
  ) : null
}

/** The composer of the target in view: its draft, attachments, work modes and model. */
function ComposerPane({
  controller,
  providers,
  setup,
  storageError,
  shortcutsEnabled,
  onInspect
}: {
  controller: SessionController
  providers: ProviderState | undefined
  setup: DraftState | null | undefined
  storageError: string | null | undefined
  shortcutsEnabled: boolean
  onInspect: (target: AttachmentPreviewTarget) => void
}) {
  const view = useSyncExternalStore(controller.composerView.subscribe, controller.composerView.read)
  useSyncExternalStore(controller.composer.subscribe, controller.composer.read)
  const { selected, session, turn, work: control, configuring } = view
  const { configure, openDraft, send, stop, setDraft } = controller
  const composerStatus = controller.composerStatus
  const draft = controller.composer.readDraft() ?? ''
  const { instanceId, instance, provider } = providerTarget(controller, providers, selected, session, setup)
  const contextUsage = contextUsageView(view.context)
  const workSource = controller.source.workControl
  const controlModes = selected
    ? workSource?.configure
      ? control?.next
      : undefined
    : workSource?.configureDraft
      ? view.workDraft
      : undefined
  const modeCatalog = selected ? control?.catalog : view.workDraftCatalog
  const configureModes = (patch: Partial<WorkModes>) =>
    selected
      ? controller.configureWork(patch)
      : workSource?.configureDraft &&
        void controller.workAction(() => workSource.configureDraft!(patch, controller.commandId()))
  useShortcuts(
    {
      'toggle-plan-mode':
        controlModes?.runtimeMode && controlModes.interactionMode && modeCatalog?.supportsPlan !== false && !configuring
          ? () => configureModes({ interactionMode: controlModes.interactionMode === 'plan' ? 'default' : 'plan' })
          : undefined
    },
    shortcutsEnabled
  )
  const workingTurn = turn?.status === 'working' || turn?.status === 'stopping'
  const queueMode = !!control && (workingTurn || control.queue.length > 0)
  const block = shownBlock(view.block, !!control)
  const selection = control?.next.selection ?? (selected ? session?.latestModelSelection : setup?.selection)
  const catalog = controller.source.providers ? (instance?.models ?? []) : (setup?.availability?.models ?? [])
  const selectedModel = catalog.find((model) => model.id === selection?.model)
  const models = catalog.map((model) => ({
    id: model.id,
    label: model.label,
    effortLevels: model.efforts.map((id) => ({ id, label: id.charAt(0).toUpperCase() + id.slice(1) }))
  }))
  const attachmentSource = controller.source.attachments
  const native = controller.composer.native
  const attachmentTarget = controller.attachmentTarget
  const attached = controller.draftAttachments
  const attachmentReason = controller.attachmentBlockReason
  const composerContent = (
    <Composer
      draft={draft}
      attachments={attached.map(attachmentChip)}
      allowPendingAttachments={!!native}
      onAttach={native ? () => void controller.composer.pick() : undefined}
      onRemoveAttachment={attachmentSource && !composerStatus.sending ? controller.removeAttachment : undefined}
      onInspectAttachment={
        native ? (attachmentId) => onInspect({ kind: 'draft', target: attachmentTarget, attachmentId }) : undefined
      }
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
      alternateMode={!attached.length && workSource?.steer && canSteerTurn(control, turn) ? 'steer' : undefined}
      disabledReason={
        configuring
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
              disabled={configuring}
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
                disabled={configuring}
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
  const intake = attachmentSource ? (
    <AttachmentIntake
      nativeDragging={composerStatus.dragging}
      onTextPaste={native ? controller.composer.pasteText : undefined}
      onFiles={controller.composer.files}
    >
      {composerContent}
    </AttachmentIntake>
  ) : (
    composerContent
  )
  return native ? (
    <ComposerDropOwner listenDrag={controller.composer.listenDrag} accepts={() => !controller.read().selectionPending}>
      {intake}
    </ComposerDropOwner>
  ) : (
    intake
  )
}

/** The New session draft: where it starts, with which provider, and its composer. */
function LaunchPane({
  controller,
  providers,
  setup,
  workspace,
  workspaceChecked,
  draftProjectId,
  notices,
  versionWarnings,
  composer
}: {
  controller: SessionController
  providers: ProviderState | undefined
  setup: DraftState
  workspace: string
  workspaceChecked: boolean
  draftProjectId: string | null
  notices: ReactNode
  versionWarnings: VersionWarnings
  composer: ReactNode
}) {
  const { sessions, projects } = useSyncExternalStore(controller.sidebar.subscribe, controller.sidebar.read)
  const view = useSyncExternalStore(controller.selectedSession.subscribe, controller.selectedSession.read)
  const { configure, chooseTarget, addProject } = controller
  const target = providerTarget(controller, providers, view.selected, view.control?.summary, setup)
  const versionNotice = versionNoticeOf(controller, target, versionWarnings)
  const error = view.error
  const allSessions = orderedSessions(sessions)
  const allProjects = orderedProjects(projects)
  const currentProject = allProjects.find((project) => project.id === draftProjectId)
  const workspaceSource = controller.source.workspaces
  const managed = workspaceSource !== undefined && !workspaceSource.fixtureFolder
  const managedDraft = managed && !currentProject && workspace === workspaceSource.managedWorkspace
  const location = currentProject
    ? { kind: 'project' as const, project: projectView(currentProject, allProjects) }
    : {
        kind: 'folder' as const,
        path: workspace,
        managed: managedDraft
      }
  return (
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
            recentFolders={!managed ? recentFolders(allSessions) : undefined}
            onRecentFolder={(path) => {
              void chooseTarget(path, null)
            }}
            onChooseFolder={() =>
              managed ? void chooseTarget(workspaceSource.managedWorkspace, null) : void controller.chooseFolder()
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
                void controller.workAction(() => controller.source.providers!.select(id, controller.commandId()))
            }}
          />
        </>
      }
      composer={composer}
      notice={
        <>
          {notices}
          <LaunchConnectionNotice
            provider={setup.provider}
            checking={setup.checking}
            error={
              versionNotice && setup.error === target.compatibilityMessage ? undefined : (setup.error ?? undefined)
            }
            onRefresh={() =>
              controller.source.providers && providers && workspaceChecked && workspace === setup.workspace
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
  )
}

/** The selected Session's timeline and docks; it renders when that Session's live record changes. */
function OpenSession({
  controller,
  providers,
  setup,
  storageError,
  managed,
  notices,
  modelLabelFor,
  savedMessageAttachments,
  onInspect,
  versionWarnings,
  composer
}: {
  controller: SessionController
  providers: ProviderState | undefined
  setup: DraftState | null | undefined
  storageError: string | null | undefined
  managed: boolean
  notices: ReactNode
  modelLabelFor: (defaultInstance?: string) => ModelLabel
  savedMessageAttachments: (message: HistoryItem) => ReactNode
  onInspect: (target: AttachmentPreviewTarget) => void
  versionWarnings: VersionWarnings
  composer: ReactNode
}) {
  const view = useSyncExternalStore(controller.selectedSession.subscribe, controller.selectedSession.read)
  const { selected, conversation, work: control, restartContinuation, error } = view
  const { answer } = controller
  const now = usePresentationTime()
  const session = view.control?.summary
  const turn = view.control?.latestTurn ?? undefined
  const target = providerTarget(controller, providers, selected, session, setup)
  const versionNotice = versionNoticeOf(controller, target, versionWarnings)
  const modelLabel = modelLabelFor(target.instanceId)
  const paging = useSessionPaging(view.timeline, controller)
  const questions = conversation?.questions.filter((request) => request.sessionId === selected) ?? []
  const activeProgress = turn ? conversation?.progress[turn.id] : undefined
  const activeTasks = turnTaskList(activeProgress?.tasks)
  const block = shownBlock(view.block, !!control)
  const native = controller.composer.native
  return (
    <SessionView
      key={selected}
      history={paging}
      timeline={
        <>
          {notices}
          {session && managed && !session.projectId ? <WorkspaceSessionNotice workspace={session.workspace} /> : null}
          {view.timeline?.turns.entries().map((row) => {
            const active = row.status === 'working' || row.status === 'stopping'
            const pending =
              view.control?.pendingRequests.filter((request) => request.turnId === row.id && !request.question) ?? []
            const pendingQuestions = questions.filter(
              (request) => request.turnId === row.id && request.status === 'pending'
            )
            const artifacts = { tasks: active ? undefined : turnTaskList(row.progress?.tasks) }
            const recovery = restartContinuation?.turnId === row.id ? restartContinuation : undefined
            return (
              <HistoryTurn
                key={row.id}
                history={view.timeline!}
                turn={row}
                now={now}
                modelLabel={modelLabel}
                tokensLabel={turnTokensLabel(row.progress?.usage)}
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
                      row.status === 'stopping' ? (
                        <TurnActivityLine label="Stopping…" />
                      ) : row.status === 'working' ? (
                        <TurnWorkingLine />
                      ) : null
                    ) : null}
                  </>
                }
                artifacts={<ConversationArtifacts {...artifacts} />}
                kept={
                  <>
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
          {view.historyRead ? <HistoryContent view={view.historyRead} onRetry={controller.reloadHistory} /> : null}
          {controller.source.editor && selected && !view.selectionPending ? (
            <SessionEditorNotice
              source={controller.source.editor}
              sessionId={selected}
              onRetry={controller.retryEditor}
            />
          ) : null}
          {control && selected && !storageError ? (
            <WorkControlDock
              view={workControlView(control, turn, modelLabel)}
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
                      onInspect({
                        kind: 'queue',
                        sessionId: selected,
                        queuedMessageId,
                        attachmentId
                      })
                  : undefined
              }
              onSteer={(id) => {
                if (turn) void controller.steerQueued(selected, id, turn.id)
              }}
            />
          ) : null}
          {!storageError &&
          view.control?.pendingRequests.some((request) => !request.question && request.status === 'pending')
            ? view.control.pendingRequests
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
                  <div key={request.id} data-question-request={request.id} data-response-submitted={request.submitting}>
                    <QuestionCard
                      questions={request.questions}
                      submitting={request.submitting}
                      draft={controller.questionDraft(request)}
                      onDraftChange={(draft) => controller.setQuestionDraft(request.id, draft)}
                      onSubmit={() => void controller.answerQuestion(request)}
                      onCancel={request.canCancel ? () => void controller.cancelQuestion(request.id) : undefined}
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
  )
}
