import { open } from '@tauri-apps/plugin-dialog'
import { isLinuxPlatform } from '@/lib/desktop-platform'
import {
  UnconfirmedCommand,
  type AttachedDraftDispatch,
  type SessionConnection,
  type SessionObserver,
  type SessionSource
} from '@/app-source/session-source'
import type { Command, CommandReceipt, MarketPlugin, Snapshot } from '@/generated/contracts'
import { connectEngine, dispatch, readUsageHistory } from './engine-connection'
import { appUpdates } from './app-updates'
import { RealProviders } from './provider-source'
import { createQuestionSubmissions, createRealConversationSource } from './conversation-source'
import { createRealWorkControlSource } from './work-control-source'
import { realHistoryReader } from './history-reader'
import { convertFileSrc, invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { AttachmentDragEvent } from '@/app-source/attachment-source'
import type { BranchSource } from '@/app-source/branch-source'
import type { WorktreeSource } from '@/app-source/worktree-source'
import { RealAttachments } from './attachment-source'
import { RealWorkspaceFiles } from './workspace-files-source'
import { WorkspacePreviewBudget } from './workspace-preview-budget'
import { RealWorkspaceChanges, WorkspaceChangeReads } from './workspace-changes-source'
import { SettingsStore } from './settings-store'
import { RealCustomScenes } from './custom-scenes-source'
import { RealDiagnostics } from './diagnostics-source'
import { RealBackgroundTasks } from './background-tasks-source'
import { RealUsageHistory } from './usage-history-source'
import { createRealSessionArchive } from './session-archive-source'
import { RealSessionCheckouts } from './session-checkouts-source'
import { RealKeepAwake } from './keep-awake-source'
import { RealResourceUsage } from './resource-usage-source'
import { EditorAttempts } from '@/app/editor-attempts'
import { SessionNotifications } from '@/app/session-notifications'
import { tauriNotificationHost } from './notification-host'
import { pagePreviewAvailable } from './page-preview'

// The composer's message commands. A failed dispatch leaves their outcome unknown.
const messageCommands = new Set<Command['kind']>([
  'startSession',
  'sendMessage',
  'queueMessage',
  'steerTurn',
  'submitAttachedMessage'
])

type RealSessionSource = SessionSource & {
  appearance: SettingsStore['appearance']
  customScenes: RealCustomScenes
  settingsStore: SettingsStore
  pagePreviewReady: Promise<void>
}

export function createRealSessionSource(): RealSessionSource {
  let openPagePreview: SessionSource['openPagePreview']
  const pagePreviewReady = pagePreviewAvailable().then((available) => {
    if (available) openPagePreview = (sessionId, path) => invoke('open_page_preview', { sessionId, path })
  })
  let closed = false
  let fixtureFolder: boolean | undefined
  let draftGeneration = 0
  let draftQueue = Promise.resolve()
  const orderDraft = (operation: () => Promise<CommandReceipt>) => {
    const queued = draftQueue.then(operation)
    draftQueue = queued.then(
      () => {},
      () => {}
    )
    return queued
  }
  const send = (command: Command): Promise<CommandReceipt> =>
    closed
      ? Promise.resolve({
          commandId: command.commandId,
          accepted: false,
          sessionId: 'sessionId' in command ? command.sessionId : null,
          turnId: null,
          projectId: null,
          error: 'Session source is closed.'
        })
      : messageCommands.has(command.kind)
        ? dispatch(command).catch((error: unknown) => {
            throw new UnconfirmedCommand(command, error)
          })
        : dispatch(command)
  const submit = (command: Command) => {
    if (
      command.kind === 'configure' ||
      command.kind === 'selectProvider' ||
      (command.kind === 'configureWorkModes' && command.sessionId === null) ||
      command.kind === 'editProviderProfile' ||
      command.kind === 'removeProviderProfile' ||
      command.kind === 'removeProvider' ||
      command.kind === 'restoreProvider' ||
      command.kind === 'removeProject'
    ) {
      draftGeneration++
      return orderDraft(() => send(command))
    }
    return send(command)
  }
  const captureAttachedDraft = (): AttachedDraftDispatch => {
    const generation = draftGeneration
    return (command, isCurrent) =>
      orderDraft(() => {
        if (generation === draftGeneration && isCurrent()) return send(command)
        return Promise.resolve({
          commandId: command.commandId,
          accepted: false,
          sessionId: null,
          turnId: null,
          projectId: null,
          error: 'The draft changed before its attachments were ready. Send again from the intended draft.'
        })
      })
  }
  const providers = new RealProviders(submit, {
    readCatalog: (request) => invoke('read_command_catalog', request),
    // The window's focus; a headless source has no window to watch.
    onFocus: (listener) => {
      globalThis.addEventListener?.('focus', listener)
      return () => globalThis.removeEventListener?.('focus', listener)
    }
  })
  const answers = createQuestionSubmissions()
  // All panes observe one engine stream and share its task headers and output watches.
  const backgroundTasks = new RealBackgroundTasks(
    (sessionId, lookup) => invoke('read_background_tasks', { sessionId, ...lookup }),
    (sessionId, taskId) => invoke('read_background_task_output', { sessionId, taskId }),
    submit
  )
  const changeReads = new WorkspaceChangeReads()
  const previewBudget = new WorkspacePreviewBudget()
  const workControl = createRealWorkControlSource(submit)
  const settingsStore = new SettingsStore(
    submit,
    () => invoke('read_settings'),
    () => crypto.randomUUID(),
    (query) => invoke('read_archived_sessions', { query }),
    tauriNotificationHost
  )
  const notificationSettings = settingsStore.notifications!
  const notifications = new SessionNotifications(tauriNotificationHost, notificationSettings.preferences)
  const customScenes = new RealCustomScenes(
    () => invoke('read_custom_scenes'),
    () => invoke('open_scenes_folder')
  )
  const diagnostics = new RealDiagnostics(
    () => invoke('read_local_error_log'),
    () => invoke('open_provider_logs')
  )
  const usageHistory = new RealUsageHistory(readUsageHistory)
  const sessionArchive = createRealSessionArchive(submit)
  const attachments = new RealAttachments(
    {
      pick: () => invoke('pick_attachment_files'),
      listenDrag: (listener) =>
        listen<AttachmentDragEvent>('message-attachment-drop', (event) => listener(event.payload)),
      prepare: (draftSessionId, input) => invoke('prepare_message_attachment', { draftSessionId, input }),
      remove: (draftSessionId, attachmentId) => invoke('remove_draft_attachment', { draftSessionId, attachmentId }),
      readDraft: (draftSessionId, attachmentId) => invoke('read_draft_attachment', { draftSessionId, attachmentId }),
      listSent: (sessionId, offset) => invoke('session_attachments', { sessionId, offset }),
      readMessage: (sessionId, itemId, attachmentId) =>
        invoke('read_message_attachment', { sessionId, itemId, attachmentId }),
      readQueue: (sessionId, queuedMessageId, attachmentId) =>
        invoke('read_queued_attachment', { sessionId, queuedMessageId, attachmentId })
    },
    () => crypto.randomUUID()
  )
  const editor = new EditorAttempts((request) => invoke('open_editor', { request }))
  const sessionCheckouts = new RealSessionCheckouts({
    read: () => invoke('read_session_checkouts'),
    onFocus: (listener) => {
      window.addEventListener('focus', listener)
      return () => window.removeEventListener('focus', listener)
    }
  })
  const branches: BranchSource = {
    read: (target) => invoke('read_branches', { target }),
    switch: (request) => invoke('switch_branch', { request })
  }
  const keepAwake = new RealKeepAwake(submit)
  const resourceUsage = new RealResourceUsage(submit, () => crypto.randomUUID())
  let cancelledCatalog: Promise<MarketPlugin[]> | undefined
  const worktrees: WorktreeSource = {
    read: () => invoke('read_worktrees'),
    previewDeletion: (sessionId) => invoke('preview_session_deletion', { sessionId })
  }
  const shared: Omit<RealSessionSource, 'connect'> = {
    appUpdates: isLinuxPlatform && !import.meta.env?.VITE_RELEASE_CHANNEL ? undefined : appUpdates(),
    appearance: settingsStore.appearance,
    customScenes,
    attachments,
    backgroundTasks,
    diagnostics,
    usageHistory,
    extensions: {
      read: () => invoke('extension_inventory'),
      marketplace: async (request, signal) => {
        if (request.change || !signal) return invoke<MarketPlugin[]>('plugin_marketplace', { request })
        // The cancel command only signals the reader. Its original call settles
        // after native process cleanup releases the extension lock.
        if (cancelledCatalog) await cancelledCatalog.catch(() => {})
        signal.throwIfAborted()
        const readId = crypto.randomUUID()
        const listing = invoke<MarketPlugin[]>('plugin_marketplace', { request, readId })
        const cancel = () => {
          cancelledCatalog = listing
          void invoke('cancel_plugin_read', { readId }).catch(() => {})
        }
        signal.addEventListener('abort', cancel, { once: true })
        try {
          return await listing
        } finally {
          if (cancelledCatalog === listing) cancelledCatalog = undefined
          signal.removeEventListener('abort', cancel)
        }
      },
      change: (change) => invoke('change_extension', { change }),
      searchRegistry: (query) => invoke('search_server_registry', { query }),
      findSkills: (repository) => invoke('find_repository_skills', { repository }),
      addSkill: (repository, commit, path) => invoke('add_repository_skill', { repository, commit, path }),
      addSkillFolder: async () => {
        const folder = await open({ directory: true, multiple: false })
        return folder ? invoke<string>('add_skill_folder', { folder }) : undefined
      },
      resolveProposal: (sessionId, proposalId, accepted) =>
        invoke('resolve_extension_proposal', { sessionId, proposalId, accepted }),
      signIn: async (request, signal) => {
        signal.throwIfAborted()
        const readId = crypto.randomUUID()
        const cancel = () => void invoke('cancel_plugin_read', { readId }).catch(() => {})
        signal.addEventListener('abort', cancel, { once: true })
        try {
          await invoke('sign_in_to_server', { request, readId })
        } finally {
          signal.removeEventListener('abort', cancel)
        }
      }
    },
    dashboard: {
      usage: () => readUsageHistory({ period: 'past7Days' }),
      request: (query) => invoke('dashboard_request', { query }),
      cancel: (requestId) => invoke('cancel_dashboard_request', { requestId })
    },
    editor,
    branches,
    worktrees,
    sessionCheckouts,
    keepAwake,
    resourceUsage,
    settings: settingsStore.settings,
    firstRun: settingsStore.firstRun,
    settingsStore,
    sidePanels: settingsStore.sidePanels,
    sidebarPreferences: settingsStore.sidebarPreferences,
    inactivityArchive: settingsStore.inactivityArchive,
    archiveRetention: settingsStore.archiveRetention,
    outputRetention: settingsStore.outputRetention,
    previewOutputDeletion: (days) => invoke('preview_output_deletion', { days }),
    notifications: notificationSettings,
    sessionArchive,
    historyReader: realHistoryReader,
    externalSessions: {
      refresh: (sessionId) => invoke('refresh_external_session', { sessionId }),
      preview: (projectId, instance) => invoke('preview_external_sessions', { projectId, instance }),
      importSession: (projectId, instance, revision) =>
        invoke('import_external_session', { projectId, instance, revision })
    },
    sessionSearch: {
      search: (query) => invoke('search_sessions', { query }),
      titles: (query) => invoke('search_sessions', { query, titlesOnly: true }),
      find: (query) => invoke('find_in_session', { query })
    },
    providers,
    workControl,
    workspaces: {
      managedWorkspace: '',
      get fixtureFolder() {
        return fixtureFolder
      }
    },
    readWorkspaceMentions: (sessionId, workspace) => invoke('read_workspace_mentions', { sessionId, workspace }),
    pagePreviewReady,
    commandId: () => crypto.randomUUID(),
    submit,
    captureAttachedDraft
  }
  type Pane = Omit<SessionObserver, 'snapshot'> & {
    snapshot(value: Snapshot, workspacesChanged: boolean): void
    close(): void
  }
  const panes = new Set<Pane>()
  let connection: ReturnType<typeof connectEngine> | undefined
  let failure: string | undefined

  function createView(root: boolean, side = false): RealSessionSource {
    if (closed) throw new Error('Session source is closed.')
    const conversation = createRealConversationSource(submit, answers)
    const workspaceChanges = side
      ? undefined
      : new RealWorkspaceChanges(
          (sessionId, countsOnly) => invoke('read_workspace_changes', { sessionId, countsOnly }),
          {
            reads: changeReads,
            // The window's focus; a headless source has no window to watch.
            onFocus: (listener) => {
              globalThis.addEventListener?.('focus', listener)
              return () => globalThis.removeEventListener?.('focus', listener)
            }
          }
        )
    const workspaceFiles = side
      ? undefined
      : new RealWorkspaceFiles(
          (request) => invoke('read_workspace_directory', { request }),
          (request) => invoke('read_workspace_file', { request }),
          settingsStore.sidePanels,
          settingsStore.markdownMode,
          previewBudget
        )
    let connected = false
    return {
      ...shared,
      get openPagePreview() {
        return openPagePreview
      },
      audioUrl: (session, path, revision) =>
        `${convertFileSrc('', 'workspace-audio')}?${new URLSearchParams({ session, path, ...(revision ? { revision } : {}) })}`,
      readDocumentRange: (sessionId, path, revision, start, limit) =>
        invoke<ArrayBuffer>('read_document_range', { sessionId, path, revision, start, limit }),
      conversation,
      workspaceChanges,
      workspaceFiles,
      createPane: (purpose) => createView(false, purpose === 'side-chat'),
      connect(observer): SessionConnection {
        if (closed) throw new Error('Session source is closed.')
        if (connected) throw new Error('Session view is already connected.')
        connected = true
        const unsubscribeFiles = workspaceFiles?.start()
        const pane: Pane = {
          snapshot(snapshot, workspacesChanged) {
            conversation.snapshot(snapshot)
            if (workspacesChanged) {
              workspaceChanges?.snapshot(snapshot)
              workspaceFiles?.snapshot(snapshot, root)
              if (root) settingsStore.sidePanels.sessions(snapshot)
            }
            observer.snapshot(snapshot)
          },
          event(event) {
            conversation.event(event)
            observer.event(event)
            workspaceChanges?.event(event)
            workspaceFiles?.event(event)
          },
          resync() {
            conversation.resync()
            workspaceChanges?.resync()
            workspaceFiles?.resync()
            observer.resync()
          },
          error: observer.error,
          close() {
            if (!panes.delete(pane)) return
            conversation.close()
            workspaceChanges?.close()
            unsubscribeFiles?.()
            workspaceFiles?.close()
          }
        }
        panes.add(pane)
        if (root) start()
        else {
          const snapshot = connection?.snapshot()
          if (snapshot) pane.snapshot(snapshot, true)
          if (failure !== undefined) pane.error(failure)
        }
        return {
          // The controller publishes control and its question projection together.
          select: async () => conversation.control(undefined, false),
          control: (value) => conversation.control(value, false),
          childControls: (values, parentSessionId) => conversation.children(values, parentSessionId),
          close: root ? close : pane.close
        }
      }
    }
  }

  function start() {
    let synchronizeSettings = true
    connection = connectEngine(
      (snapshot, change, workspacesChanged) => {
        if (synchronizeSettings) {
          synchronizeSettings = false
          void settingsStore.synchronize(snapshot.sequence)
        }
        // A snapshot without a change is the first of a connection.
        if (!change) notifications.connected(snapshot)
        fixtureFolder ??= Boolean(
          import.meta.env?.VITE_BYTEBITE_CODE_ACCEPTANCE === '1' &&
          snapshot.draft?.workspace &&
          !snapshot.draft.projectId
        )
        providers.update(snapshot)
        // Publish only after the observer has adopted the corresponding Session snapshot.
        const workChanged = workControl.update(snapshot, false, change)
        for (const pane of panes) pane.snapshot(snapshot, workspacesChanged)
        backgroundTasks.snapshot(snapshot)
        if (workspacesChanged) sessionCheckouts.snapshot(snapshot)
        if (workChanged) workControl.publish()
      },
      (event) => {
        if (event.update.kind === 'providerUpdatesChanged') providers.updateMaintenance(event.update.updates)
        if (event.update.kind === 'usageLimitsChanged')
          providers.updateUsageLimits(event.update.limits.providerInstance, event.update.limits)
        if (event.update.kind === 'usageLimitsRemoved') providers.updateUsageLimits(event.update.providerInstance, null)
        if (event.update.kind === 'commandCatalogChanged')
          providers.updateCommandCatalog(
            event.update.catalog.providerInstance,
            event.update.catalog.workspace,
            event.update.catalog
          )
        if (event.update.kind === 'commandCatalogRemoved')
          providers.updateCommandCatalog(event.update.providerInstance, event.update.workspace, null)
        settingsStore.event(event)
        settingsStore.sidePanels.sessionEvent(event.update)
        for (const pane of panes) pane.event(event)
        sessionArchive.event(event)
        backgroundTasks.event(event)
        sessionCheckouts.event(event)
        notifications.event(event)
        resourceUsage.event(event)
      },
      () => {
        synchronizeSettings = true
        settingsStore.sidePanels.resync()
        sessionArchive.resync()
        backgroundTasks.resync()
        sessionCheckouts.resync()
        notifications.resync()
        for (const pane of panes) pane.resync()
      },
      (message) => {
        failure = message
        for (const pane of panes) pane.error(message)
      }
    )
  }

  function close() {
    if (closed) return
    closed = true
    connection?.close()
    for (const pane of panes) pane.close()
    settingsStore.close()
    diagnostics.close()
    usageHistory.close()
    editor.close()
    attachments.close()
    providers.close()
    workControl.close()
    sessionArchive.close()
    backgroundTasks.close()
    sessionCheckouts.close()
    keepAwake.close()
    resourceUsage.close()
  }

  return createView(true)
}
