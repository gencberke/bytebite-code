import { SideChatClosing } from './side-chat-pane'
import { ClipboardWriter } from '@/components/session-timeline/copy-button'
import { supportsWindowTransparency } from '@/lib/desktop-platform'
import { ImageGalleryContext, useImageGallery } from '@/components/attachments/image-gallery'
import { ChatAudioContext } from '@/components/session-timeline/chat-audio'
import { OpenPageContext, PageScopeContext } from '@/components/session-timeline/chat-page'
import { ChatImageContext } from '@/components/session-timeline/chat-workspace-image'
import { OpenFileContext, type FileReference } from '@/components/session-timeline/file-reference'
import {
  useCallback,
  useContext,
  useEffect,
  useLayoutEffect,
  useImperativeHandle,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
  type Ref,
  type ReactNode
} from 'react'
import type { SessionController } from '@/app/session-controller'
import { useSidebarCollapsed } from '@/components/app-shell/window-layout'
import { useMobileBack, useMobileNavigation } from '@/components/app-shell/mobile-navigation'
import { AppShell } from '@/components/app-shell/app-shell'
import { NavigationButtons } from '@/components/app-shell/navigation-buttons'
import { useNavigationHistory } from '@/components/app-shell/navigation-history'
import { useShortcuts } from '@/lib/use-shortcuts'
import { SessionWorkspace } from './session-workspace'
import { PaneFrame, SessionPanes, type PaneSlots } from '@/components/session-tabs/session-panes'
import { useSessionTabDrag } from '@/components/session-tabs/use-session-tab-drag'
import { SessionReferenceProvider } from '@/components/composer/session-reference'
import { RuntimeRecoveryNotice, StorageErrorNotice } from '@/components/session-timeline/state-notices'
import type { TaskNavigation } from '@/components/session-view/session-view'
import { SessionInspectorPane } from './session-inspector-pane'
import { EnvironmentContext } from '@/components/remote/environment'
import { EnvironmentListsContext } from '@/app/environment-lists'
import { listOwner } from './merged-lists'
import { RemoteSessionContext } from '@/components/remote/session-context'
import { RemoteToolActions, type FileTransferActions } from '@/components/remote-tools/tool-actions'
import { RemoteLaunchPane } from './remote-launch'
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
import { SidebarPane, TabsPane, type SettingsTab } from './session-list-panes'

const { Deferred: ExtensionsScreen } = deferredScreen(() =>
  import('./extensions-screen').then((module) => module.ExtensionsScreen)
)
const { Deferred: DashboardScreen } = deferredScreen(() =>
  import('./dashboard-screen').then((module) => module.DashboardScreen)
)
const unsubscribe = () => () => undefined

type PaneTools = Pick<ReturnType<typeof useSidePanel>, 'toggleTool' | 'showTool' | 'close'>

// Remote file and change reads are bound to active sessions only.
function workspaceTools(controller: SessionController, selected: string | undefined, sessionIds: string[]) {
  const source = controller.source
  const hasWorkspace = !source.archivedSessions || !selected || sessionIds.includes(selected)
  return {
    hasWorkspace,
    workspaceChanges: hasWorkspace ? source.workspaceChanges : undefined,
    workspaceFiles: hasWorkspace ? source.workspaceFiles : undefined
  }
}

// Settings (with Usage) waits in its own chunk; the app loads it once it has painted.
const { Deferred: SettingsScreen, preload: preloadSettings } = deferredScreen(() =>
  import('./settings-screen').then((module) => module.SettingsScreen)
)

/** The owning surface connects pane controllers exactly once per workspace. */
export function useSessionWorkspace(root: SessionController, retainedWorkspace?: SessionWorkspace) {
  const workspace = useMemo(() => retainedWorkspace ?? new SessionWorkspace(root), [retainedWorkspace, root])
  useLayoutEffect(() => (retainedWorkspace ? undefined : workspace.connect()), [workspace, retainedWorkspace])
  return workspace
}

/**
 * The Session screen. The frame subscribes only to the selection and snapshot-wide state; the
 * sidebar, tab strip, open Session, composer and side panel each subscribe to the view they read,
 * so a change re-renders only its readers.
 */
export function SessionScreen({
  controller: root,
  retainedWorkspace,
  initialSessionId,
  mobileTabs
}: {
  controller: SessionController
  retainedWorkspace?: SessionWorkspace
  initialSessionId?: string
  mobileTabs?: ReactNode
}) {
  const environments = useContext(EnvironmentListsContext)
  const environment = useContext(EnvironmentContext)
  const navigation = useMobileNavigation(environments?.arriving)
  useLayoutEffect(() => {
    if (environments) environments.arriving = false
  }, [environments])
  const mobile = !!navigation.page
  const workspace = useSessionWorkspace(root, retainedWorkspace)
  const { layout, focused } = useSyncExternalStore(workspace.view.subscribe, workspace.view.read)
  const settings = useSyncExternalStore(workspace.settings.subscribe, workspace.settings.read)
  useLayoutEffect(() => {
    // A shortcut or a notification can activate a visible neighbor without a pointer event.
    // Never let Enter submit the draft that just lost the window's selection.
    const previous = document.activeElement
    if (!(previous instanceof HTMLElement) || !previous.closest('[data-pane-active="false"]')) return
    const input = document.querySelector<HTMLElement>('[data-pane-active="true"] textarea[aria-label="Message"]')
    if (input) input.focus({ preventScroll: true })
    else previous.blur()
  }, [focused])
  const controller = workspace.active()
  const groups = workspace.groups()
  const activeGroup = groups.find((p) => p.key === focused)!
  const tabs = workspace.tabs(activeGroup)
  const frame = useSyncExternalStore(controller.frame.subscribe, controller.frame.read)
  const appUpdate = useAppUpdates(controller.source.appUpdates)
  const providers = useProviders(controller.source.providers)
  const appearance = useAppearance(controller.source.appearance)?.draft
  const { selected, setup } = frame
  const savedSession = frame.selectionPending ? undefined : selected
  const { workspaceChanges, workspaceFiles } = workspaceTools(controller, selected, frame.sessionIds)
  const activeTools = useRef<PaneTools>(null)
  const sessionIds = useRef(new Set<string>())
  const updateRequests = useMemo(
    () => new ProviderUpdateRequests(root.action, root.commandId, () => root.source.providers?.read()),
    [root]
  )
  useSyncExternalStore(updateRequests.subscribe, updateRequests.read)
  useEffect(() => {
    void preloadSettings().catch(() => undefined)
  }, [])
  const { select, openDraft, addProject } = controller
  const [renaming, setRenaming] = useState<string>()
  const [deleting, setDeleting] = useState<SessionSummary>()
  const [desktopCollapsed, setDesktopCollapsed] = useSidebarCollapsed(!navigation.web)
  const collapsed = mobile ? navigation.page === 'session' : desktopCollapsed
  const setCollapsed = (value: boolean) => {
    if (!mobile) setDesktopCollapsed(value)
    else if (value) navigation.openSession?.()
    else navigation.showList()
  }
  const [dismissedVersionWarnings, setDismissedVersionWarnings] = useState<ReadonlySet<string>>(() => new Set())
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
      document
        .querySelector<HTMLElement>('textarea[aria-label="Message"]:not([data-pane-active="false"] *)')
        ?.focus({ preventScroll: true })
  }, [])
  // Settings covers the Session, so what acts on the open Session waits behind it.
  const settingsShown = settings.shown && !!controller.source.providers
  const extensions = settings.extensions ? controller.source.extensions : undefined
  const covered = settingsShown || !!extensions
  const extensionBack = useRef<(() => boolean) | null>(null)
  const closeExtensions = () => {
    if (!extensionBack.current?.()) {
      const { harness, folder } = settings.extensions ?? {}
      workspace.hideSettings()
      // A native edit can invalidate the catalog of the still-open slash menu.
      // The engine reuses a fresh list and coalesces any read already in flight.
      if (harness && folder)
        void controller.source.providers?.readCommandCatalog?.(harness, folder, false).catch(() => undefined)
      requestAnimationFrame(() =>
        document
          .querySelector<HTMLElement>('textarea[aria-label="Message"]:not([data-pane-active="false"] *)')
          ?.focus({ preventScroll: true })
      )
    }
  }
  // The message waits in a new Session's draft. Text already there stays.
  const askAgent = async (text: string) => {
    workspace.hideSettings()
    await openDraft()
    const composer = workspace.active().composer
    const draft = composer.readDraft() ?? ''
    if (!draft.endsWith(text)) composer.setDraft(draft.trim() ? draft.trimEnd() + '\n\n' + text : text)
    requestAnimationFrame(() => {
      const input = document.querySelector<HTMLTextAreaElement>(
        'textarea[aria-label="Message"]:not([data-pane-active="false"] *)'
      )
      input?.focus({ preventScroll: true })
      input?.setSelectionRange(input.value.length, input.value.length)
    })
  }
  const showFind =
    search && selected && !covered
      ? () => {
          const field = document.querySelector<HTMLInputElement>(
            '[data-slot="session-find"]:not([data-pane-active="false"] *) input'
          )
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
  const openSettings = useCallback(
    (fromShortcut = false) => {
      focusReturn.current =
        fromShortcut && document.activeElement?.closest('[data-slot="session-find"]')
          ? '[data-slot="session-find"]:not([data-pane-active="false"] *) input'
          : fromShortcut &&
              document.activeElement?.matches('textarea[aria-label="Message"]:not([data-pane-active="false"] *)')
            ? 'textarea[aria-label="Message"]:not([data-pane-active="false"] *)'
            : 'button[aria-label="Settings"]'
      workspace.openSettings()
    },
    [workspace]
  )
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
    workspace.closeSettings()
    // A notice that opened Settings is gone once its problem is solved there; the composer is next.
    requestAnimationFrame(() =>
      (
        document.querySelector<HTMLElement>(focusReturn.current) ??
        document.querySelector<HTMLElement>('textarea[aria-label="Message"]:not([data-pane-active="false"] *)')
      )?.focus()
    )
  }
  // A clicked notification shows its Session, over whatever the window showed when it was hidden.
  const notifications = controller.source.notifications
  useEffect(
    () =>
      notifications?.onOpenSession((id) => {
        controller.source.diagnostics?.closeLog()
        workspace.hideSettings()
        setSearchOpen(false)
        setShortcutsOpen(false)
        setDeleting(undefined)
        controller.archiveChoice.close()
        void controller.openFromNotification(id)
      }),
    [controller, notifications, workspace]
  )
  // A resolved remote notification may arrive before the host's first list.
  // Consume it once, including when the user is already on that Session.
  const openedTarget = useRef<string | undefined>(undefined)
  useEffect(() => {
    if (!initialSessionId) {
      openedTarget.current = undefined
      return
    }
    if (openedTarget.current === initialSessionId || !frame.sessionIds.includes(initialSessionId)) return
    openedTarget.current = initialSessionId
    workspace.hideSettings()
    setSearchOpen(false)
    setShortcutsOpen(false)
    activeTools.current?.close()
    navigation.openSession?.()
    void controller.select(initialSessionId)
  }, [initialSessionId, frame.sessionIds, workspace, controller, navigation.openSession])
  const storageError = frame.storage?.error
  const recoveryError = frame.runtimeRecoveryError
  const providerUpdates = providers?.updates
  sessionIds.current = new Set(frame.sessionIds)
  const selectListed = (id: string) => {
    navigation.openSession?.()
    workspace.hideSettings()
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
  const openReference = async (id: string) => {
    // WebView2 may focus the activating button just after dispatching its click.
    // Let that focus event finish before moving to the referenced pane.
    await Promise.resolve()
    await workspace.active().select(id)
    const target = workspace.active().read()
    if (!mobile && target.selected === id && !target.selectionPending)
      document.querySelector<HTMLElement>('textarea[aria-label="Message"]:not([data-pane-active="false"] *)')?.focus()
  }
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
  const inspection = useAttachmentInspection(controller, covered, selected)
  const { gallery, dialog, closeGallery } = useImageGallery()
  useEffect(() => {
    closeGallery()
  }, [savedSession, covered, frame.dashboard, closeGallery])
  const archiveChoice = useSyncExternalStore(controller.archiveChoice.subscribe, controller.archiveChoice.read)
  // A dialog over the window keeps the window's shortcuts from acting behind it (sixth outside review).
  const shortcutsEnabled = !searchOpen && !shortcutsOpen && !inspection.target && !dialog && !archiveChoice && !deleting
  useShortcuts({ 'search-sessions': showSearch, 'find-in-session': showFind }, shortcutsEnabled)
  useEffect(() => {
    if (!find || !shortcutsEnabled || covered) return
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
  }, [find, shortcutsEnabled, covered, closeFind])
  // Back from Settings is the Session it covers.
  const goBack = extensions ? closeExtensions : settingsShown ? workspace.hideSettings : history.back
  useShortcuts({ 'navigate-back': goBack, 'navigate-forward': history.forward }, shortcutsEnabled)
  const toggleSidebar = () => setCollapsed(!collapsed)
  const toggleChanges =
    selected && workspaceChanges && !covered ? () => activeTools.current?.toggleTool('changes') : undefined
  useSessionShortcuts(controller, {
    listOwner: listOwner(environments, environment, controller),
    mobile,
    selected,
    enabled: shortcutsEnabled,
    onOpenSettings: controller.source.providers ? () => openSettings(true) : undefined,
    onOpenSession: navigation.openSession,
    onToggleSidebar: toggleSidebar,
    onToggleChanges: toggleChanges,
    onNewTab: frame.dashboard || extensions ? () => void openDraft() : tabs.openDraftTab,
    onCloseTab: extensions
      ? closeExtensions
      : settingsShown
        ? closeSettings
        : groups.length > 1 || tabs.ids.length > 1
          ? () => tabs.close(tabs.current)
          : undefined,
    onShowShortcuts: showShortcuts
  })
  const writeText = useContext(ClipboardWriter)
  const sessionActions = sessionMenuActions(controller, {
    writeText,
    onRename: (row) => {
      if (!document.querySelector('[data-slot="sidebar-peek"]')) setCollapsed(false)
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
  const modalCovered =
    searchOpen ||
    shortcutsOpen ||
    Boolean(native && inspection.target) ||
    Boolean(dialog) ||
    Boolean(deleting) ||
    Boolean(archiveChoice)

  const shellRef = useSessionTabDrag(
    focused,
    layout,
    mobile || modalCovered || covered || frame.dashboard ? undefined : workspace.place
  )
  const settingsPane = workspace.settingsPane()
  const settingsGroup = groups.find(({ key }) => key === settingsPane)
  const settingsTab: SettingsTab = {
    current: settingsShown,
    onSelect: workspace.openSettings,
    onClose: () => (settingsShown ? closeSettings() : workspace.closeSettings())
  }
  const cover = extensions
    ? {
        page: (
          <ExtensionsScreen
            controller={controller}
            source={extensions}
            providers={providers}
            onBack={extensionBack}
            opening={settings.extensions}
            onClose={closeExtensions}
            onAsk={(text) => void askAgent(text)}
          />
        )
      }
    : settingsShown && settingsGroup
      ? {
          tabs: (
            <TabsPane
              controller={settingsGroup.controller}
              tabs={workspace.tabs(settingsGroup)}
              settings={settingsTab}
              sessionActions={sessionActions}
            />
          ),
          page: (
            <SettingsScreen
              appUpdate={appUpdate}
              controller={controller}
              page={settingsPage}
              onPageChange={setSettingsPage}
              onClose={closeSettings}
              updateRequests={updateRequests}
              onOpenArchived={(id) => {
                controller.source.diagnostics?.closeLog()
                void controller.openArchived(id)
              }}
            />
          )
        }
      : undefined
  const shell = ({ tabs: strip, actions, panel, children }: PaneSlots) => (
    <SessionReferenceProvider source={root.sidebar} onOpen={openReference}>
      <AppShell
        shellRef={shellRef}
        rememberLayout={!navigation.web}
        mobilePage={navigation.page}
        mobileTabs={mobileTabs}
        onClosePanel={() => activeTools.current?.close()}
        className="h-dvh"
        translucent={supportsWindowTransparency && appearance ? appearance.translucency !== 'off' : false}
        covered={modalCovered}
        navigation={
          <NavigationButtons
            canGoBack={covered || history.canGoBack}
            canGoForward={history.canGoForward}
            onBack={goBack}
            onForward={history.forward}
          />
        }
        sidebarCollapsed={collapsed}
        onSidebarCollapsedChange={setCollapsed}
        sidebar={
          <SidebarPane
            key={mobile ? 'mobile' : 'desktop'}
            mobile={mobile}
            onOpenSession={navigation.openSession}
            dashboard={frame.dashboard}
            extensions={!!extensions}
            onExtensions={controller.source.extensions && !storageError ? workspace.openExtensions : undefined}
            controller={controller}
            selected={extensions ? undefined : selected}
            renaming={renaming}
            onRenameDone={() => setRenaming(undefined)}
            onSearch={showSearch}
            onSelect={selectListed}
            onNew={(project) => {
              navigation.openSession?.()
              void openDraft(project)
            }}
            onAddProject={() => {
              void addProject()
            }}
            sessionActions={sessionActions}
          />
        }
        tabs={strip}
        titlebarActions={actions}
        cover={cover}
        rightPanel={panel}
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
                    ? (reason) => void controller.refreshUsageLimits(reason)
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
                onOpenSession: navigation.openSession,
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
                showFiles:
                  selected && workspaceFiles && !covered ? () => activeTools.current?.showTool('files') : undefined
              }}
              onOpenSession={navigation.openSession}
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
          {children}
        </>
      </AppShell>
    </SessionReferenceProvider>
  )
  const content = (key: string, render: (slots: PaneSlots) => ReactNode) => {
    const group = groups.find((p) => p.key === key)!
    return (
      <SessionContent
        controller={group.controller}
        active={key === focused}
        navigation={navigation}
        closeSearch={searchOpen ? () => setSearchOpen(false) : undefined}
        closeSettings={settingsShown ? closeSettings : undefined}
        tools={key === focused ? activeTools : undefined}
        tabs={workspace.tabs(group)}
        settingsTab={key === settingsPane ? settingsTab : undefined}
        sessionActions={sessionActions}
        selectListed={selectListed}
        providers={providers}
        modelLabelFor={modelLabelFor}
        versionWarnings={versionWarnings}
        notices={notices}
        modalCovered={modalCovered || covered}
        settingsCovered={covered}
        inspection={inspection}
        gallery={gallery}
        find={find}
        render={render}
      />
    )
  }
  if (mobile || groups.length === 1) return content(focused, shell)
  return shell({
    children: (
      <SessionPanes
        layout={layout}
        focused={focused}
        onFocus={(key) => void workspace.focus(groups.find((p) => p.key === key)!.controller)}
        render={(key) => content(key, (slots) => <PaneFrame {...slots} onClose={() => workspace.closePane(key)} />)}
      />
    )
  })
}

function SessionContent({
  navigation,
  closeSearch,
  closeSettings,
  controller,
  active,
  tools,
  tabs,
  settingsTab,
  sessionActions,
  selectListed,
  providers,
  modelLabelFor,
  versionWarnings,
  notices,
  modalCovered,
  settingsCovered,
  inspection,
  gallery,
  find,
  render
}: {
  navigation: ReturnType<typeof useMobileNavigation>
  closeSearch?: () => void
  closeSettings?: () => void
  controller: SessionController
  active: boolean
  tools?: Ref<PaneTools>
  tabs: ReturnType<SessionWorkspace['tabs']>
  settingsTab?: SettingsTab
  sessionActions: ReturnType<typeof sessionMenuActions>
  selectListed: (id: string) => void
  providers: ReturnType<typeof useProviders>
  modelLabelFor: ReturnType<typeof modelLabels>
  versionWarnings: VersionWarnings
  notices: ReactNode
  modalCovered: boolean
  settingsCovered: boolean
  inspection: ReturnType<typeof useAttachmentInspection>
  gallery: ReturnType<typeof useImageGallery>['gallery']
  find?: FindOpening
  render: (slots: PaneSlots) => ReactNode
}) {
  const frame = useSyncExternalStore(controller.frame.subscribe, controller.frame.read)
  const { selected, setup, workspaceDraft } = frame
  const remote = useContext(RemoteSessionContext)
  const mobile = !!navigation.page
  const autoFocus = active && !mobile
  const forkable = useSyncExternalStore(controller.subscribe, () => {
    const { control, selected } = controller.read()
    return !!control && control.sessionId === selected && controller.canFork(control.summary)
  })

  const storageError = frame.storage?.error
  const { hasWorkspace, workspaceChanges, workspaceFiles } = workspaceTools(controller, selected, frame.sessionIds)
  const { settings } = controller.source
  const subscribeSettings = useCallback(
    (listener: () => void) => settings?.subscribe(listener) ?? (() => undefined),
    [settings]
  )
  const fileLinkTarget = useSyncExternalStore(subscribeSettings, () => settings?.read().committed.fileLinkTarget)
  const fileDestination: 'editor' | 'side-panel' =
    !workspaceFiles || fileLinkTarget === 'editor' ? 'editor' : 'side-panel'
  const savedSession = frame.selectionPending ? undefined : selected
  // Remote file reads are explicit. The remote preview channel serves
  // text only and cannot render inline images.
  const imageFiles = remote ? undefined : workspaceFiles
  const chatImageScope = useSyncExternalStore(imageFiles?.subscribe ?? unsubscribe, () =>
    savedSession ? imageFiles?.chatImageScope(savedSession) : undefined
  )
  const chatImages = useMemo(
    () =>
      savedSession && imageFiles && chatImageScope
        ? {
            subscribe: imageFiles.subscribe,
            read: (path: string) => imageFiles.chatImage(savedSession, path),
            load: (path: string) => imageFiles.loadChatImage(savedSession, path)
          }
        : undefined,
    [savedSession, imageFiles, chatImageScope]
  )
  const openPage = useMemo(() => {
    const read = controller.source.openPagePreview
    return savedSession && read ? (path: string) => read(savedSession, path) : undefined
  }, [savedSession, controller])
  const audioUrl = useMemo(() => {
    const address = controller.source.audioUrl
    return savedSession && address ? (path: string) => address(savedSession, path) : undefined
  }, [savedSession, controller])
  const sideWaiting = useSyncExternalStore(
    controller.sideChats.subscribe,
    () => !!selected && !!controller.sideChats.read(selected).summary?.pendingRequests
  )
  const panelToggle = useRef<HTMLButtonElement>(null)
  const sidePanel = useSidePanel(selected, {
    store: mobile ? undefined : controller.source.sidePanels,
    onHide: () => {
      if (document.activeElement?.closest('[data-slot="side-panel"], [data-panel-tab-menu]')) {
        requestAnimationFrame(() => panelToggle.current?.focus())
      }
    }
  })
  // Window shortcuts must use the same panel actions and focus return as its buttons.
  useImperativeHandle(
    tools,
    () => ({ toggleTool: sidePanel.toggleTool, showTool: sidePanel.showTool, close: sidePanel.close }),
    [sidePanel.toggleTool, sidePanel.showTool, sidePanel.close]
  )
  // A Subagents tab keeps the panel even without Changes or Files, `+` included (Gemini round 3, 1.7).
  const panelContent = !!(workspaceChanges || workspaceFiles || sidePanel.tabs.some((tab) => tab.kind === 'subagents'))
  const [inspectorSession, setInspectorSession] = useState<string>()
  const [taskRequest, setTaskRequest] = useState<TaskNavigation>()
  const inspectorOpen = !!selected && inspectorSession === selected
  const layers = []
  if (mobile && navigation.page !== 'list') {
    layers.push(navigation.showList)
    if (sidePanel.open && selected && panelContent) layers.push(sidePanel.close)
    if (inspectorOpen) layers.push(() => setInspectorSession(undefined))
  }
  if (closeSettings) layers.push(closeSettings)
  if (closeSearch) layers.push(closeSearch)
  useMobileBack(mobile, layers)
  // The open Session's branch picker lives in its details: when they close, or show another
  // Session, the picker closes and a switch it asked to confirm is cancelled.
  useEffect(() => {
    if (!inspectorOpen || !selected) return
    return () => controller.branches.dismiss({ kind: 'session', sessionId: selected })
  }, [controller.branches, inspectorOpen, selected])
  const backgroundTasks = controller.source.backgroundTasks
  useEffect(() => {
    setInspectorSession(undefined)
    if (selected) return backgroundTasks?.watchSession(selected)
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
  const composer = useMemo(
    () => (
      <ComposerPane
        autoFocus={autoFocus}
        allowQuotes={active}
        controller={controller}
        providers={providers}
        setup={setup}
        storageError={storageError}
        onInspect={inspection.inspect}
      />
    ),
    [controller, providers, setup, storageError, inspection.inspect, autoFocus, active]
  )
  const openInEditor = useCallback(
    ({ path, line, column }: FileReference) => controller.openEditor({ path, line, column }),
    [controller]
  )
  const hasEditor = !!controller.source.editor
  const transfers = useRef<FileTransferActions>(null)
  const canTransfer = !!remote?.peer.scopes.includes('fileRead') && hasWorkspace
  const openFile = useMemo(
    () =>
      savedSession && (fileDestination === 'side-panel' || hasEditor)
        ? {
            destination: fileDestination,
            offerDownload: canTransfer ? (path: string) => transfers.current?.offerDownload(path) : undefined,
            open: fileDestination === 'side-panel' ? sidePanel.showFile : openInEditor
          }
        : undefined,
    [savedSession, fileDestination, hasEditor, sidePanel.showFile, openInEditor, canTransfer]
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
  return (
    <TimelineDetailSettings source={controller.source.settings} folds={controller.timelineFolds}>
      <OpenFileContext.Provider value={openFile}>
        {selected && active && <SideChatClosing controller={controller} parent={selected} />}
        {render({
          tabs: (mobile || !frame.dashboard) && (
            <TabsPane
              mobile={mobile}
              controller={controller}
              tabs={tabs}
              settings={settingsTab}
              sessionActions={sessionActions}
            />
          ),
          actions: (mobile || !frame.dashboard) && (
            <SessionActions
              compact={mobile}
              sideRequest={
                selected && sideWaiting && !(sidePanel.open && sidePanel.activeTabId === 'side-chat')
                  ? () => controller.sideChats.open(selected)
                  : undefined
              }
              tools={
                remote && selected && hasWorkspace ? (
                  <RemoteToolActions
                    filesRef={transfers}
                    peer={remote.peer}
                    sessionId={selected}
                    saveDownload={remote.saveDownload}
                  />
                ) : undefined
              }
              onFork={!remote && selected && forkable ? () => void controller.createFork(selected) : undefined}
              inspector={
                selected && (
                  <SessionInspectorPane
                    key={selected}
                    controller={controller}
                    selected={selected}
                    modelLabelFor={modelLabelFor}
                    onInspect={inspection.inspect}
                    sideChatOpen={sidePanel.tabs.some((tab) => tab.kind === 'side-chat')}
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
          ),
          panel:
            !sidePanel.open || !selected || !panelContent ? undefined : (
              <SidePanelPane
                key={selected}
                controller={controller}
                selected={selected}
                sidePanel={sidePanel}
                modelLabelFor={modelLabelFor}
              />
            ),
          children:
            !mobile && frame.dashboard && controller.source.dashboard && !storageError ? (
              <DashboardScreen
                covered={modalCovered}
                controller={controller}
                source={controller.source.dashboard}
                providers={providers}
                onSelect={selectListed}
              />
            ) : !selected && remote && !storageError ? (
              navigation.page !== 'list' && (
                <RemoteLaunchPane
                  key={frame.draftProjectId}
                  controller={controller}
                  setup={setup}
                  active={autoFocus}
                  covered={modalCovered}
                  onInspect={inspection.inspect}
                  notices={notices}
                />
              )
            ) : !selected && setup && !storageError ? (
              <LaunchPane
                active={autoFocus}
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
                  <ChatAudioContext.Provider value={audioUrl}>
                    <OpenPageContext.Provider value={openPage}>
                      <ChatImageContext.Provider value={chatImages}>
                        <ReplyCoveredContext.Provider value={settingsCovered}>
                          <OpenSession
                            find={find?.sessionId === selected ? find : undefined}
                            inspectorOpen={inspectorOpen}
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
                            sceneMoving={active && !modalCovered}
                            composer={composer}
                          />
                        </ReplyCoveredContext.Provider>
                      </ChatImageContext.Provider>
                    </OpenPageContext.Provider>
                  </ChatAudioContext.Provider>
                </PageScopeContext.Provider>
              </ImageGalleryContext.Provider>
            )
        })}
      </OpenFileContext.Provider>
    </TimelineDetailSettings>
  )
}
