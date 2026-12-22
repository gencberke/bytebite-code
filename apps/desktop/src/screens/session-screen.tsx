import { ImageGalleryContext, useImageGallery } from '@/components/attachments/image-gallery'
import { OpenPageContext, PageScopeContext } from '@/components/session-timeline/chat-page'
import { ChatImageContext } from '@/components/session-timeline/chat-workspace-image'
import { OpenFileContext, type FileReference } from '@/components/session-timeline/file-reference'
import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react'
import type { SessionController } from '@/app/session-controller'
import { useSidebarCollapsed } from '@/components/app-shell/window-layout'
import { AppShell } from '@/components/app-shell/app-shell'
import { NavigationButtons } from '@/components/app-shell/navigation-buttons'
import { useNavigationHistory } from '@/components/app-shell/navigation-history'
import { useShortcuts } from '@/lib/use-shortcuts'
import { useSessionTabs } from '@/components/session-tabs/use-session-tabs'
import { RuntimeRecoveryNotice, StorageErrorNotice } from '@/components/session-timeline/state-notices'
import type { TaskNavigation } from '@/components/session-view/session-view'
import { SessionInspectorPane } from './session-inspector-pane'
import { SessionActions } from '@/components/session-view/session-actions'
import { ProviderUpdateIndicator } from '@/components/status-bar/provider-update-indicator'
import { ProviderUsageIndicator } from '@/components/status-bar/provider-usage-indicator'
import { StatusBar } from '@/components/status-bar/status-bar'
import { useSidePanel } from '@/components/side-panel/use-side-panel'
import type { SessionSummary } from '@/generated/contracts'
import { deferredScreen } from './deferred-screen'
import { useAppearance } from './use-appearance'
import { useAppUpdates } from '@/app/use-app-updates'
import { useProviders } from './use-providers'
import type { SettingsPageId } from '@/components/settings/settings-view'
import { ReplyCoveredContext } from '@/components/session-timeline/use-paced-text'
import { TimelineDetailSettings } from './timeline-detail-settings'
import { providerUpdatesView } from './provider-mapping'
import { usageView } from './usage-limits-mapping'
import { KeepAwakeReadout, ResourceUsageReadout } from './status-bar-readouts'
import { ProviderUpdateRequests } from '@/app/provider-update-requests'
import { InspectedAttachment, useAttachmentInspection } from './attachment-inspection'
import { SidePanelPane } from './side-panel-pane'
import { modelLabels } from './model-labels'
import { SessionSearch } from './session-search'
import { ShortcutOverview } from '@/components/shortcuts/shortcut-overview'
import type { FindOpening } from '@/app/use-session-find'
import { OpenSession } from './open-session'
import type { VersionWarnings } from './provider-target'
import { sessionMenuActions, useSessionShortcuts } from './session-commands'
import { SessionArchiveChoice } from './session-archive-choice'
import { ComposerPane } from './session-composer'
import { LaunchPane } from './session-launch'
import { SessionDeletion } from './session-deletion'
import { SidebarPane, TabsPane } from './session-list-panes'

const { Deferred: DashboardScreen } = deferredScreen(() =>
  import('./dashboard-screen').then((module) => module.DashboardScreen)
)
const unsubscribe = () => () => undefined

// Settings (with Usage) waits in its own chunk; the app loads it once it has painted.
const { Deferred: SettingsScreen, preload: preloadSettings } = deferredScreen(() =>
  import('./settings-screen').then((module) => module.SettingsScreen)
)

/**
 * The Session screen. The frame subscribes only to the selection and snapshot-wide state; the
 * sidebar, tab strip, open Session, composer and side panel each subscribe to the view they read,
 * so a change re-renders only its readers.
 */
export function SessionScreen({ controller }: { controller: SessionController }) {
  const frame = useSyncExternalStore(controller.frame.subscribe, controller.frame.read)
  const appUpdate = useAppUpdates(controller.source.appUpdates)
  const providers = useProviders(controller.source.providers)
  const appearance = useAppearance(controller.source.appearance)?.draft
  const { selected, setup, workspaceDraft } = frame
  const forkable = useSyncExternalStore(controller.subscribe, () => {
    const { control, selected } = controller.read()
    return !!control && control.sessionId === selected && controller.canFork(control.summary)
  })

  const updateRequests = useMemo(
    () =>
      new ProviderUpdateRequests(controller.action, controller.commandId, () => controller.source.providers?.read()),
    [controller]
  )
  useSyncExternalStore(updateRequests.subscribe, updateRequests.read)
  useEffect(() => {
    void preloadSettings().catch(() => undefined)
  }, [])
  const { select, openDraft, addProject } = controller
  const [renaming, setRenaming] = useState<string>()
  const [deleting, setDeleting] = useState<SessionSummary>()
  const [collapsed, setCollapsed] = useSidebarCollapsed()
  const [dismissedVersionWarnings, setDismissedVersionWarnings] = useState<ReadonlySet<string>>(() => new Set())
  const [settingsOpen, setSettingsOpen] = useState(false)
  const [settingsPage, setSettingsPage] = useState<SettingsPageId>('general')
  const [searchOpen, setSearchOpen] = useState(false)
  const [shortcutsOpen, setShortcutsOpen] = useState(false)
  const showShortcuts = () => setShortcutsOpen(true)
  const [find, setFind] = useState<FindOpening>()
  const findRequest = useRef(0)
  const picks = useRef(new Map<string, string>())
  const search = frame.connected ? controller.source.sessionSearch : undefined
  const showSearch = search ? () => setSearchOpen(true) : undefined
  const closeFind = useCallback(() => {
    setFind(undefined)
    if (document.activeElement?.closest('[data-slot="session-find"]'))
      document.querySelector<HTMLElement>('textarea[aria-label="Message"]')?.focus({ preventScroll: true })
  }, [])
  const showFind =
    search && selected
      ? () => {
          const field = document.querySelector<HTMLInputElement>('[data-slot="session-find"] input')
          if (field) {
            field.focus({ preventScroll: true })
            field.select()
          } else setFind({ sessionId: selected, close: closeFind })
        }
      : undefined
  useEffect(() => {
    if (!search) setSearchOpen(false)
    if (!search || find?.sessionId !== selected) setFind(undefined)
  }, [search, selected, find])
  const focusReturn = useRef('button[aria-label="Settings"]')
  const openSettings = useCallback((fromShortcut = false) => {
    focusReturn.current =
      fromShortcut && document.activeElement?.closest('[data-slot="session-find"]')
        ? '[data-slot="session-find"] input'
        : fromShortcut && document.activeElement?.matches('textarea[aria-label="Message"]')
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
    // A notice that opened Settings is gone once its problem is solved there; the composer is next.
    requestAnimationFrame(() =>
      (
        document.querySelector<HTMLElement>(focusReturn.current) ??
        document.querySelector<HTMLElement>('textarea[aria-label="Message"]')
      )?.focus()
    )
  }
  // A clicked notification shows its Session, over whatever the window showed when it was hidden.
  const notifications = controller.source.notifications
  useEffect(
    () =>
      notifications?.onOpenSession((id) => {
        controller.source.diagnostics?.closeLog()
        setSettingsOpen(false)
        setSearchOpen(false)
        setShortcutsOpen(false)
        setDeleting(undefined)
        controller.archiveChoice.close()
        void controller.openFromNotification(id)
      }),
    [controller, notifications]
  )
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
  const openPage = useMemo(() => {
    const read = controller.source.openPagePreview
    return savedSession && read ? (path: string) => read(savedSession, path) : undefined
  }, [savedSession, controller])
  const sessionIds = useRef(new Set<string>())
  const panelToggle = useRef<HTMLButtonElement>(null)
  const sidePanel = useSidePanel(selected, {
    store: controller.source.sidePanels,
    onHide: () => {
      if (document.activeElement?.closest('[data-slot="side-panel"], [data-panel-tab-menu]')) {
        requestAnimationFrame(() => panelToggle.current?.focus())
      }
    }
  })
  // A Subagents tab keeps the panel even without Changes or Files, `+` included (Gemini round 3, 1.7).
  const panelContent = !!(workspaceChanges || workspaceFiles || sidePanel.tabs.some((tab) => tab.kind === 'subagents'))
  const [inspectorSession, setInspectorSession] = useState<string>()
  const [taskRequest, setTaskRequest] = useState<TaskNavigation>()
  const inspectorOpen = !!selected && inspectorSession === selected
  // The open Session's branch picker lives in its details: when they close, or show another
  // Session, the picker closes and a switch it asked to confirm is cancelled.
  useEffect(() => {
    if (!inspectorOpen || !selected) return
    return () => controller.branches.dismiss({ kind: 'session', sessionId: selected })
  }, [controller.branches, inspectorOpen, selected])
  const backgroundTasks = controller.source.backgroundTasks
  useEffect(() => {
    setInspectorSession(undefined)
    backgroundTasks?.select(selected)
  }, [backgroundTasks, selected])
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
  const selectListed = (id: string) => {
    const view = controller.selectedSession.read()
    if (
      view.selected === id &&
      !view.selectionPending &&
      view.timeline &&
      !view.historyRead &&
      controller.sidebar.read().sessions.some((row) => row.id === id && !row.unread)
    )
      return
    void select(id)
  }
  const tabs = useSessionTabs({
    selected,
    selectionPending: frame.selectionPending,
    exists: (id) => sessionIds.current.has(id),
    listed: frame.connected,
    onSelect: selectListed,
    onOpenDraft: () => {
      void openDraft()
    }
  })
  const history = useNavigationHistory({
    selected,
    selectionPending: frame.selectionPending,
    exists: (id) => sessionIds.current.has(id),
    onSelect: (id) => {
      void select(id)
    },
    onOpenDraft: () => {
      void openDraft()
    }
  })
  const inspection = useAttachmentInspection(controller, settingsOpen, selected)
  const { gallery, dialog, closeGallery } = useImageGallery()
  useEffect(() => {
    closeGallery()
  }, [savedSession, settingsOpen, frame.dashboard, closeGallery])
  const archiveChoice = useSyncExternalStore(controller.archiveChoice.subscribe, controller.archiveChoice.read)
  // A dialog over the window keeps the window's shortcuts from acting behind it (sixth outside review).
  const shortcutsEnabled =
    !searchOpen && !shortcutsOpen && !settingsOpen && !inspection.target && !dialog && !archiveChoice && !deleting
  useShortcuts({ 'search-sessions': showSearch, 'find-in-session': showFind }, shortcutsEnabled)
  useEffect(() => {
    if (!find || !shortcutsEnabled) return
    // Escape closes Find before a focused composer can stop work or cancel a queue edit.
    const close = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.defaultPrevented || event.isComposing) return
      const inFind = event.target instanceof Element && event.target.closest('[data-slot="session-find"]')
      if (
        !inFind &&
        document.querySelector('[role="dialog"], [role="menu"], [role="listbox"], [data-slot="popover-content"]')
      )
        return
      event.preventDefault()
      event.stopPropagation()
      closeFind()
    }
    window.addEventListener('keydown', close, true)
    return () => window.removeEventListener('keydown', close, true)
  }, [find, shortcutsEnabled, closeFind])
  useShortcuts({ 'navigate-back': history.back, 'navigate-forward': history.forward }, shortcutsEnabled)
  const toggleSidebar = () => setCollapsed((value) => !value)
  const toggleChanges = selected && workspaceChanges ? () => sidePanel.toggleTool('changes') : undefined
  useSessionShortcuts(controller, {
    selected,
    enabled: shortcutsEnabled,
    onOpenSettings: controller.source.providers ? () => openSettings(true) : undefined,
    onToggleSidebar: toggleSidebar,
    onToggleChanges: toggleChanges,
    onNewTab: frame.dashboard ? () => void openDraft() : tabs.openDraftTab,
    onCloseTab: tabs.ids.length > 1 ? () => tabs.close(tabs.current) : undefined,
    onShowShortcuts: showShortcuts
  })
  const sessionActions = sessionMenuActions(controller, {
    onRename: (row) => {
      setCollapsed(false)
      setRenaming(row.id)
    },
    onDelete: (row) => {
      if (row.worktree) controller.worktrees.previewDeletion(row.id)
      setDeleting(row)
    }
  })
  // Provider snapshots can rebuild instances without changing model names. Keep the labeller stable
  // until the catalog information it reads changes.
  const catalog = useMemo(
    () =>
      JSON.stringify(
        providers?.instances.map(({ id, provider, models }) => [
          id,
          provider,
          models.map((model) => [model.id, model.label])
        ])
      ),
    [providers?.instances]
  )
  const fallback = providers ? undefined : setup
  const [labels, setLabels] = useState(() => ({ catalog, fallback, label: modelLabels(providers, fallback) }))
  if (labels.catalog !== catalog || labels.fallback !== fallback)
    setLabels({ catalog, fallback, label: modelLabels(providers, fallback) })
  const modelLabelFor = labels.label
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
  const latestUpdates = providerUpdatesView(providers, updateRequests.refreshPending())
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
  const subagentsTab = sidePanel.tabs.find((tab) => tab.kind === 'subagents')
  // The child the Subagents tab shows while it is in front, so its line reads as selected.
  const selectedSubagentId =
    sidePanel.open && sidePanel.activeTabId === 'subagents' && subagentsTab?.kind === 'subagents'
      ? subagentsTab.childId
      : undefined
  const onOpenChanges = useMemo(
    () => (workspaceChanges ? () => sidePanel.showTool('changes') : undefined),
    [workspaceChanges, sidePanel.showTool]
  )
  const workspaceSource = controller.source.workspaces
  const managed = workspaceSource !== undefined && !workspaceSource.fixtureFolder
  const settingsCovered = settingsOpen && !!controller.source.providers
  const modalCovered =
    searchOpen ||
    shortcutsOpen ||
    settingsCovered ||
    Boolean(native && inspection.target) ||
    Boolean(dialog) ||
    Boolean(deleting) ||
    Boolean(archiveChoice)

  return (
    <TimelineDetailSettings source={controller.source.settings} folds={controller.timelineFolds}>
      <OpenFileContext.Provider value={openFile}>
        <AppShell
          rememberLayout
          className="h-dvh"
          translucent={appearance ? appearance.translucency !== 'off' : false}
          covered={modalCovered}
          navigation={
            <NavigationButtons
              canGoBack={history.canGoBack}
              canGoForward={history.canGoForward}
              onBack={history.back}
              onForward={history.forward}
            />
          }
          sidebarCollapsed={collapsed}
          onSidebarCollapsedChange={setCollapsed}
          sidebar={
            <SidebarPane
              dashboard={frame.dashboard}
              controller={controller}
              selected={selected}
              renaming={renaming}
              onRenameDone={() => setRenaming(undefined)}
              onSearch={showSearch}
              onSelect={selectListed}
              onNew={(project) => {
                void openDraft(project)
              }}
              onAddProject={() => {
                void addProject()
              }}
              sessionActions={sessionActions}
            />
          }
          tabs={!frame.dashboard && <TabsPane controller={controller} tabs={tabs} sessionActions={sessionActions} />}
          titlebarActions={
            !frame.dashboard && (
              <SessionActions
                onFork={selected && forkable ? () => void controller.createFork(selected) : undefined}
                inspector={
                  selected && (
                    <SessionInspectorPane
                      key={selected}
                      controller={controller}
                      selected={selected}
                      modelLabelFor={modelLabelFor}
                      onInspect={inspection.inspect}
                      open={inspectorOpen}
                      onOpenChange={(open) => {
                        setTaskRequest(undefined)
                        setInspectorSession(open ? selected : undefined)
                      }}
                      onShowTask={(task) =>
                        setTaskRequest({
                          ...task,
                          finish(disclosure) {
                            setTaskRequest(undefined)
                            task.finish(disclosure)
                          }
                        })
                      }
                      onOpenChanges={onOpenChanges}
                      onOpenSubagents={() => sidePanel.showSubagent()}
                    />
                  )
                }
                sidePanelOpen={sidePanel.open}
                sidePanelToggleRef={panelToggle}
                onSidePanelOpenChange={selected && panelContent ? sidePanel.toggle : undefined}
              />
            )
          }
          rightPanel={
            !sidePanel.open || !selected || !panelContent ? undefined : (
              <SidePanelPane
                key={selected}
                controller={controller}
                selected={selected}
                sidePanel={sidePanel}
                modelLabelFor={modelLabelFor}
              />
            )
          }
          statusBar={
            <StatusBar
              onOpenSettings={controller.source.providers ? () => openSettings() : undefined}
              leading={
                providerUpdates ? (
                  <ProviderUpdateIndicator
                    appUpdate={appUpdate}
                    updates={latestUpdates}
                    onRefresh={() => void updateRequests.refresh()}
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
            >
              {providers?.usageLimits && controller.source.providers ? (
                <ProviderUsageIndicator
                  usage={(now) => usageView(providers.usageLimits ?? [], providers.instances, now)}
                  onRefresh={
                    controller.source.providers.refreshUsageLimits
                      ? () => void controller.refreshUsageLimits()
                      : undefined
                  }
                  onWatch={controller.source.providers.watchUsageLimits ? controller.watchUsageLimits : undefined}
                />
              ) : null}
              <ResourceUsageReadout controller={controller} />
              <KeepAwakeReadout controller={controller} />
            </StatusBar>
          }
        >
          <>
            {search && searchOpen && (
              <SessionSearch
                controller={controller}
                source={search}
                picks={picks.current}
                actions={{
                  sessionActions,
                  openSettings: controller.source.providers
                    ? (page) => {
                        if (page) setSettingsPage(page)
                        openSettings()
                      }
                    : undefined,
                  toggleSidebar,
                  showShortcuts,
                  find: showFind,
                  toggleChanges,
                  showFiles: selected && workspaceFiles ? () => sidePanel.showTool('files') : undefined
                }}
                onClose={() => setSearchOpen(false)}
                onFind={(hit) =>
                  setFind({ sessionId: hit.sessionId, hit, focusRequest: ++findRequest.current, close: closeFind })
                }
              />
            )}
            {shortcutsOpen ? (
              <ShortcutOverview
                dashboardAvailable={Boolean(controller.source.dashboard) && !storageError}
                onClose={() => setShortcutsOpen(false)}
              />
            ) : null}
            {settingsOpen && controller.source.providers ? (
              <SettingsScreen
                appUpdate={appUpdate}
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
            {dialog}
            {native && inspection.target ? (
              <InspectedAttachment
                controller={controller}
                target={inspection.target}
                attachmentKey={inspection.attachmentKey}
                selected={selected}
                onClose={inspection.close}
              />
            ) : null}
            <SessionDeletion controller={controller} session={deleting} onClose={() => setDeleting(undefined)} />
            <SessionArchiveChoice controller={controller} />
            <span
              data-engine-ready={frame.connected ? 'true' : 'false'}
              data-selection-pending={String(frame.selectionPending)}
            />
            {frame.dashboard && controller.source.dashboard && !storageError ? (
              <DashboardScreen
                covered={modalCovered}
                controller={controller}
                source={controller.source.dashboard}
                providers={providers}
                onSelect={selectListed}
              />
            ) : !selected && setup && !storageError ? (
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
              <ImageGalleryContext.Provider value={gallery}>
                <PageScopeContext.Provider value={selected ?? undefined}>
                  <OpenPageContext.Provider value={openPage}>
                    <ChatImageContext.Provider value={chatImages}>
                      <ReplyCoveredContext.Provider value={settingsCovered}>
                        <OpenSession
                          find={find?.sessionId === selected ? find : undefined}
                          taskRequest={inspectorOpen ? taskRequest : undefined}
                          controller={controller}
                          providers={providers}
                          setup={setup}
                          storageError={storageError}
                          managed={managed}
                          notices={notices}
                          modelLabelFor={modelLabelFor}
                          onOpenChanges={onOpenChanges}
                          onOpenSubagent={selected ? sidePanel.showSubagent : undefined}
                          selectedSubagentId={selectedSubagentId}
                          savedMessageAttachments={inspection.savedMessageAttachments}
                          onInspect={inspection.inspect}
                          versionWarnings={versionWarnings}
                          composer={composer}
                        />
                      </ReplyCoveredContext.Provider>
                    </ChatImageContext.Provider>
                  </OpenPageContext.Provider>
                </PageScopeContext.Provider>
              </ImageGalleryContext.Provider>
            )}
          </>
        </AppShell>
      </OpenFileContext.Provider>
    </TimelineDetailSettings>
  )
}
