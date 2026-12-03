import { ChatImageContext } from '@/components/session-timeline/chat-workspace-image'
import { OpenFileContext, type FileReference } from '@/components/session-timeline/file-reference'
import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react'
import type { SessionController } from '@/app/session-controller'
import { useWindowFrame } from '@/app/window-frame'
import { AppShell } from '@/components/app-shell/app-shell'
import { FloatingShell } from '@/components/app-shell/floating-shell'
import { NavigationButtons } from '@/components/app-shell/navigation-buttons'
import { useNavigationHistory } from '@/components/app-shell/navigation-history'
import { useShortcuts } from '@/lib/use-shortcuts'
import { useSessionTabs } from '@/components/session-tabs/use-session-tabs'
import { DeleteSessionDialog } from '@/components/session-list/delete-session-dialog'
import { RuntimeRecoveryNotice, StorageErrorNotice } from '@/components/session-timeline/state-notices'
import type { TaskNavigation } from '@/components/session-view/session-view'
import { DetailTogglePane, SessionInspectorPane } from './session-inspector-pane'
import { SessionActions } from '@/components/session-view/session-actions'
import { ProviderUpdateIndicator } from '@/components/status-bar/provider-update-indicator'
import { ProviderUsageIndicator } from '@/components/status-bar/provider-usage-indicator'
import { StatusBar } from '@/components/status-bar/status-bar'
import { useSidePanel } from '@/components/side-panel/use-side-panel'
import type { SessionSummary } from '@/generated/contracts'
import { SettingsScreen } from './settings-screen'
import { useAppearance } from './use-appearance'
import { useProviders } from './use-providers'
import type { SettingsPageId } from '@/components/settings/settings-view'
import { ReplyCoveredContext } from '@/components/session-timeline/use-paced-text'
import { TimelineDetailSettings } from './timeline-detail-settings'
import { providerUpdatesView } from './provider-mapping'
import { usageView } from './usage-mapping'
import { ProviderUpdateRequests } from '@/app/provider-update-requests'
import { InspectedAttachment, useAttachmentInspection } from './attachment-inspection'
import { SidePanelPane } from './side-panel-pane'
import { modelLabels } from './model-labels'
import { OpenSession } from './open-session'
import type { VersionWarnings } from './provider-target'
import { sessionMenuActions, useSessionShortcuts } from './session-commands'
import { ComposerPane } from './session-composer'
import { LaunchPane } from './session-launch'
import { SidebarListPane, SidebarPane, SidebarRailPane, TabsPane, WindowTitlePane } from './session-list-panes'

const unsubscribe = () => () => undefined

/**
 * The Session screen. The frame subscribes only to the selection and snapshot-wide state; the
 * sidebar, tab strip, open Session, composer and side panel each subscribe to the view they read,
 * so a change re-renders only its readers.
 */
export function SessionScreen({ controller }: { controller: SessionController }) {
  const windowFrame = useWindowFrame()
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
  const [settingsPage, setSettingsPage] = useState<SettingsPageId>('general')
  const focusReturn = useRef('button[aria-label="Settings"]')
  const openSettings = useCallback((fromShortcut = false) => {
    focusReturn.current =
      fromShortcut && document.activeElement?.matches('textarea[aria-label="Message"]')
        ? 'textarea[aria-label="Message"]'
        : 'button[aria-label="Settings"]'
    setSettingsOpen(true)
  }, [])
  const openProviderSettings = useCallback(
    (returnTo: string) => {
      setSettingsPage('providers')
      openSettings()
      focusReturn.current = returnTo
    },
    [openSettings]
  )
  const closeSettings = () => {
    controller.source.diagnostics?.closeLog()
    setSettingsOpen(false)
    requestAnimationFrame(() => document.querySelector<HTMLElement>(focusReturn.current)?.focus())
  }
  const storageError = frame.storage?.error
  const recoveryError = frame.runtimeRecoveryError
  const providerUpdates = providers?.updates
  const { workspaceChanges, workspaceFiles, settings } = controller.source
  const subscribeSettings = useCallback(
    (listener: () => void) => settings?.subscribe(listener) ?? (() => undefined),
    [settings]
  )
  const fileLinkTarget = useSyncExternalStore(subscribeSettings, () => settings?.read().committed.fileLinkTarget)
  const fileDestination: 'editor' | 'side-panel' =
    !workspaceFiles || fileLinkTarget === 'editor' ? 'editor' : 'side-panel'
  const savedSession = frame.selectionPending ? undefined : selected
  const chatImageScope = useSyncExternalStore(workspaceFiles?.subscribe ?? unsubscribe, () =>
    savedSession ? workspaceFiles?.chatImageScope(savedSession) : undefined
  )
  const chatImages = useMemo(
    () =>
      savedSession && workspaceFiles && chatImageScope
        ? {
            subscribe: workspaceFiles.subscribe,
            read: (path: string) => workspaceFiles.chatImage(savedSession, path),
            load: (path: string) => workspaceFiles.loadChatImage(savedSession, path)
          }
        : undefined,
    [savedSession, workspaceFiles, chatImageScope]
  )
  const sessionIds = useRef(new Set<string>())
  const panelToggle = useRef<HTMLButtonElement>(null)
  const sidePanel = useSidePanel(selected, {
    store: controller.source.sidePanels,
    onHide: () => {
      const panel = '[data-slot="side-panel"], [data-slot="floating-side-panel"], [data-panel-tab-menu]'
      if (document.activeElement?.closest(panel)) {
        requestAnimationFrame(() => panelToggle.current?.focus())
      }
    }
  })
  const [inspectorSession, setInspectorSession] = useState<string>()
  // A task the details asked to show, with the Session they showed it for: the floating frame's
  // column stays open from one Session to the next, so another Session never receives it.
  const [taskRequest, setTaskRequest] = useState<{ sessionId: string; task: TaskNavigation }>()
  // The floating frame shows the Session's details as a column of cards beside the conversation
  // while the side panel is closed; it takes over the popover's role of loading what they show.
  // While the side panel has the column's place, the details open in today's popover instead
  // (owner, 2026-12-03), so Changes and Files stay open while they are read.
  const floatingFrame = windowFrame === 'floating'
  const [detailOpen, setDetailOpen] = useState(true)
  const sidePanelShown = !!selected && sidePanel.open && !!(workspaceChanges || workspaceFiles)
  const detailShown = floatingFrame && !!selected && detailOpen && !sidePanelShown
  const popoverOpen = !!selected && inspectorSession === selected && (!floatingFrame || sidePanelShown)
  const inspectorOpen = detailShown || popoverOpen
  const backgroundTasks = controller.source.backgroundTasks
  useEffect(() => {
    setInspectorSession(undefined)
    setTaskRequest(undefined)
    backgroundTasks?.select(selected)
  }, [backgroundTasks, selected])
  useEffect(() => {
    if (!inspectorOpen) setTaskRequest(undefined)
  }, [inspectorOpen])
  // The floating frame's popover goes with the side panel; it does not come back with it.
  useEffect(() => {
    if (floatingFrame && !sidePanelShown) setInspectorSession(undefined)
  }, [floatingFrame, sidePanelShown])
  const showingChanges = sidePanel.open && sidePanel.activeTabId === 'changes'
  // Opening the panel loads its summary; entering Changes refreshes the current workspace.
  useEffect(() => {
    workspaceChanges?.open(sidePanel.open || inspectorOpen ? selected : undefined, showingChanges)
  }, [workspaceChanges, sidePanel.open, inspectorOpen, selected, showingChanges])
  useEffect(() => {
    if (inspectorOpen && sidePanel.open && !workspaceChanges?.read().pending) workspaceChanges?.refresh()
  }, [workspaceChanges, inspectorOpen, sidePanel.open])
  useEffect(() => () => workspaceChanges?.open(), [workspaceChanges])
  sessionIds.current = new Set(frame.sessionIds)
  const tabs = useSessionTabs({
    selected,
    exists: (id) => sessionIds.current.has(id),
    listed: frame.connected,
    onSelect: (id) => {
      void select(id)
    },
    onOpenDraft: () => {
      void openDraft()
    }
  })
  const history = useNavigationHistory({
    selected,
    exists: (id) => sessionIds.current.has(id),
    onSelect: (id) => {
      void select(id)
    },
    onOpenDraft: () => {
      void openDraft()
    }
  })
  const inspection = useAttachmentInspection(controller, selected, settingsOpen)
  const shortcutsEnabled = !settingsOpen && !inspection.target
  useShortcuts({ 'navigate-back': history.back, 'navigate-forward': history.forward }, shortcutsEnabled)
  useSessionShortcuts(controller, {
    selected,
    enabled: shortcutsEnabled,
    onOpenSettings: controller.source.providers ? () => openSettings(true) : undefined,
    onToggleSidebar: () => setCollapsed((value) => !value),
    onToggleChanges: selected && workspaceChanges ? () => sidePanel.toggleTool('changes') : undefined
  })
  const sessionActions = sessionMenuActions(controller, {
    onRename: (row) => {
      setCollapsed(false)
      setRenaming(row.id)
    },
    onDelete: setDeleting
  })
  const modelLabelFor = useMemo(() => modelLabels(providers, setup), [providers, setup])
  const storagePath = frame.storage?.path
  const savingStopped = frame.storage?.fault === 'writeFailed'
  const notices = useMemo(
    () => (
      <>
        {storageError ? (
          <StorageErrorNotice error={storageError} path={storagePath} savingStopped={savingStopped} />
        ) : null}
        {recoveryError ? <RuntimeRecoveryNotice error={recoveryError} /> : null}
      </>
    ),
    [storageError, storagePath, savingStopped, recoveryError]
  )
  const dismissVersionWarning = useCallback(
    (key: string) => setDismissedVersionWarnings((warnings) => new Set(warnings).add(key)),
    []
  )
  const versionWarnings = useMemo<VersionWarnings>(
    () => ({
      dismissed: dismissedVersionWarnings,
      dismiss: dismissVersionWarning,
      updateRequests,
      openProviderSettings
    }),
    [dismissedVersionWarnings, dismissVersionWarning, updateRequests, openProviderSettings]
  )
  const latestUpdates = providerUpdatesView(providers)
  const retryable = providerUpdates?.entries.some(
    (entry) => (entry.state === 'failed' || entry.state === 'outdated') && !entry.manualCommand
  )
  const native = controller.composer.native
  const composer = useMemo(
    () => (
      <ComposerPane
        controller={controller}
        providers={providers}
        setup={setup}
        storageError={storageError}
        onInspect={inspection.inspect}
      />
    ),
    [controller, providers, setup, storageError, inspection.inspect]
  )
  const openInEditor = useCallback(
    ({ path, line, column }: FileReference) => controller.openEditor({ path, line, column }),
    [controller]
  )
  const hasEditor = !!controller.source.editor
  const openFile = useMemo(
    () =>
      savedSession && (fileDestination === 'side-panel' || hasEditor)
        ? {
            destination: fileDestination,
            open: fileDestination === 'side-panel' ? sidePanel.showFile : openInEditor
          }
        : undefined,
    [savedSession, fileDestination, hasEditor, sidePanel.showFile, openInEditor]
  )
  const onOpenChanges = useMemo(
    () => (workspaceChanges ? () => sidePanel.showTool('changes') : undefined),
    [workspaceChanges, sidePanel.showTool]
  )
  const workspaceSource = controller.source.workspaces
  const managed = workspaceSource !== undefined && !workspaceSource.fixtureFolder
  const settingsCovered = settingsOpen && !!controller.source.providers
  const modalCovered = settingsCovered || Boolean(native && inspection.target) || Boolean(deleting)

  const navigation = (
    <NavigationButtons
      canGoBack={history.canGoBack}
      canGoForward={history.canGoForward}
      onBack={history.back}
      onForward={history.forward}
    />
  )
  const sidebarProps = {
    controller,
    selected,
    renaming,
    onRenameDone: () => setRenaming(undefined),
    onSelect: (id: string) => {
      void select(id)
    },
    onNew: (project?: Parameters<SessionController['openDraft']>[0]) => {
      void openDraft(project)
    },
    onAddProject: () => {
      void addProject()
    },
    sessionActions
  }
  const onOpenSettings = controller.source.providers ? () => openSettings() : undefined
  const updateIndicator = providerUpdates ? (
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
  const usageIndicator =
    providers?.usageLimits && controller.source.providers ? (
      <ProviderUsageIndicator
        usage={(now) => usageView(providers.usageLimits ?? [], providers.instances, now)}
        onRefresh={
          controller.source.providers.refreshUsageLimits ? () => void controller.refreshUsageLimits() : undefined
        }
        onWatch={controller.source.providers.watchUsageLimits ? controller.watchUsageLimits : undefined}
      />
    ) : null
  const showTask = (task: TaskNavigation) => {
    if (!selected) return task.finish()
    setTaskRequest({
      sessionId: selected,
      task: {
        ...task,
        finish(disclosure) {
          setTaskRequest(undefined)
          task.finish(disclosure)
        }
      }
    })
  }
  const titlebarActions = (
    <SessionActions
      inspector={
        selected && floatingFrame && !sidePanelShown ? (
          <DetailTogglePane
            controller={controller}
            selected={selected}
            open={detailShown}
            onOpenChange={setDetailOpen}
          />
        ) : (
          selected && (
            <SessionInspectorPane
              key={selected}
              controller={controller}
              selected={selected}
              modelLabelFor={modelLabelFor}
              open={popoverOpen}
              onOpenChange={(open) => {
                setTaskRequest(undefined)
                setInspectorSession(open ? selected : undefined)
              }}
              onShowTask={showTask}
              onOpenChanges={onOpenChanges}
            />
          )
        )
      }
      sidePanelOpen={sidePanel.open}
      sidePanelToggleRef={panelToggle}
      onSidePanelOpenChange={selected && (workspaceChanges || workspaceFiles) ? sidePanel.toggle : undefined}
    />
  )
  const sidePanelPane =
    !sidePanel.open || !selected || !(workspaceChanges || workspaceFiles) ? undefined : (
      <SidePanelPane controller={controller} selected={selected} sidePanel={sidePanel} />
    )
  const content = (
    <>
      {settingsOpen && controller.source.providers ? (
        <SettingsScreen
          controller={controller}
          page={settingsPage}
          onPageChange={setSettingsPage}
          onClose={closeSettings}
          updateRequests={updateRequests}
          onOpenArchived={(id) => {
            closeSettings()
            void controller.openArchived(id)
          }}
        />
      ) : null}
      {native && inspection.target ? (
        <InspectedAttachment
          controller={controller}
          target={inspection.target}
          attachmentKey={inspection.attachmentKey}
          selected={selected}
          onClose={inspection.close}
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
          covered={modalCovered}
          controller={controller}
          providers={providers}
          setup={setup}
          workspace={workspaceDraft.value}
          workspaceChecked={workspaceDraft.checked}
          draftProjectId={frame.draftProjectId}
          notices={notices}
          versionWarnings={versionWarnings}
          onInspect={inspection.inspect}
        />
      ) : (
        <ChatImageContext.Provider value={chatImages}>
          <ReplyCoveredContext.Provider value={settingsCovered}>
            <OpenSession
              taskRequest={
                inspectorOpen && taskRequest && taskRequest.sessionId === selected ? taskRequest.task : undefined
              }
              controller={controller}
              providers={providers}
              setup={setup}
              storageError={storageError}
              managed={managed}
              notices={notices}
              modelLabelFor={modelLabelFor}
              onOpenChanges={onOpenChanges}
              savedMessageAttachments={inspection.savedMessageAttachments}
              onInspect={inspection.inspect}
              versionWarnings={versionWarnings}
              composer={composer}
            />
          </ReplyCoveredContext.Provider>
        </ChatImageContext.Provider>
      )}
    </>
  )
  // The window bar names the one open tab; from the second, the tab strip takes its place.
  const tabbed = tabs.ids.length > 1

  return (
    <TimelineDetailSettings source={controller.source.settings}>
      <OpenFileContext.Provider value={openFile}>
        {windowFrame === 'floating' ? (
          <FloatingShell
            className="h-dvh"
            covered={modalCovered}
            navigation={navigation}
            // The bar's + is the tab strip's + while one tab shows: New session beside the current tab.
            // With tabs, the strip's own + does it and the bar keeps no second one.
            onNewTab={tabbed ? undefined : tabs.openDraftTab}
            sidebarCollapsed={collapsed}
            onSidebarCollapsedChange={setCollapsed}
            rail={
              <SidebarRailPane
                controller={controller}
                status={
                  <>
                    {updateIndicator}
                    {usageIndicator}
                  </>
                }
                onOpenSettings={onOpenSettings}
              />
            }
            list={<SidebarListPane {...sidebarProps} />}
            title={
              tabbed ? (
                <TabsPane controller={controller} tabs={tabs} sessionActions={sessionActions} crowd="shrink" />
              ) : (
                <WindowTitlePane controller={controller} tabs={tabs} />
              )
            }
            titlePlacement={tabbed ? 'conversation' : 'window'}
            titlebarActions={titlebarActions}
            detail={
              detailShown && selected ? (
                <SessionInspectorPane
                  key={selected}
                  layout="column"
                  controller={controller}
                  selected={selected}
                  modelLabelFor={modelLabelFor}
                  open
                  onOpenChange={setDetailOpen}
                  onShowTask={showTask}
                  onOpenChanges={onOpenChanges}
                />
              ) : undefined
            }
            sidePanel={sidePanelPane}
          >
            {content}
          </FloatingShell>
        ) : (
          <AppShell
            className="h-dvh"
            translucent={appearance ? appearance.translucency !== 'off' : false}
            covered={modalCovered}
            navigation={navigation}
            sidebarCollapsed={collapsed}
            onSidebarCollapsedChange={setCollapsed}
            sidebar={<SidebarPane {...sidebarProps} />}
            tabs={<TabsPane controller={controller} tabs={tabs} sessionActions={sessionActions} />}
            titlebarActions={titlebarActions}
            rightPanel={sidePanelPane}
            statusBar={
              <StatusBar onOpenSettings={onOpenSettings} leading={updateIndicator}>
                {usageIndicator}
              </StatusBar>
            }
          >
            {content}
          </AppShell>
        )}
      </OpenFileContext.Provider>
    </TimelineDetailSettings>
  )
}
