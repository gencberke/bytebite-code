import { Channel, invoke } from '@tauri-apps/api/core'
import type {
  Command,
  CommandReceipt,
  ConnectionEvent,
  EngineEvent,
  Snapshot,
  UsageHistory,
  UsageHistoryQuery
} from '@/generated/contracts'
import { historyEncodedBytes } from '@/app/history-cache-budget'

export function dispatch(command: Command) {
  return invoke<CommandReceipt>('dispatch', { command })
}

/** Token use and estimated cost from provider session history: a read-only scan of local files. */
export function readUsageHistory(query: UsageHistoryQuery) {
  return invoke<UsageHistory>('read_usage_history', { query })
}

/** Global continuity and summary updates only; selected history has independent bounded reads. */
export function connectEngine(
  onSnapshot: (snapshot: Snapshot, change: EngineEvent['update'] | undefined, workspacesChanged: boolean) => void,
  onEvent: (event: EngineEvent) => void,
  onResync: () => void,
  onError: (message: string) => void
) {
  let closed = false
  let generation = 0
  let resyncAttempts = 0
  let latest: Snapshot | undefined
  const connect = async () => {
    const current = ++generation
    let snapshot: Snapshot | undefined
    const buffered: EngineEvent[] = []
    let bufferedBytes = 0
    const active = () => !closed && generation === current
    const restart = () => {
      if (!active()) return
      latest = undefined
      onResync()
      if (++resyncAttempts > 2) {
        generation++
        onError('The connection could not synchronize. Reload to reconnect.')
        return
      }
      void connect()
    }
    const apply = (event: EngineEvent) => {
      if (!snapshot || event.sequence <= snapshot.sequence) return
      if (event.sequence !== snapshot.sequence + 1) {
        restart()
        return
      }
      let update = event.update
      if (update.kind === 'sessionPreviewChanged') {
        // Every reader follows the summary, so give them the one this preview completes.
        const { sessionId, preview, lastActivityAtMs } = update
        const session = snapshot.sessions.find((session) => session.id === sessionId)
        if (session) {
          update = {
            kind: 'sessionChanged',
            session: {
              ...session,
              latestTurnPreview: preview,
              lastActivityAtMs: lastActivityAtMs ?? session.lastActivityAtMs
            }
          }
          event = { ...event, update }
        }
      }
      snapshot = { ...snapshot, sequence: event.sequence }
      let summaryChanged = true
      // File trees, Changes and checkout watches follow membership and workspace identity only.
      let workspacesChanged = false
      if (update.kind === 'projectChanged') {
        snapshot.projects = [...snapshot.projects.filter((project) => project.id !== update.project.id), update.project]
      } else if (update.kind === 'projectRemoved') {
        snapshot.projects = snapshot.projects.filter((project) => project.id !== update.projectId)
      } else if (update.kind === 'sessionRemoved' || update.kind === 'sessionArchived') {
        // An archived Session leaves the active lists as a removed one does; its history stays readable.
        workspacesChanged = true
        snapshot.sessions = snapshot.sessions.filter((session) => session.id !== update.sessionId)
        if (snapshot.backgroundTaskSessions?.includes(update.sessionId))
          snapshot.backgroundTaskSessions = snapshot.backgroundTaskSessions.filter((id) => id !== update.sessionId)
        if (update.kind === 'sessionArchived')
          snapshot.restartContinuations = snapshot.restartContinuations.filter(
            (offer) => offer.sessionId !== update.sessionId
          )
      } else if (update.kind === 'sessionControlChanged') {
        const sessions = snapshot.backgroundTaskSessions ?? []
        const present = sessions.includes(update.sessionId)
        summaryChanged = update.hasBackgroundTasks !== undefined && update.hasBackgroundTasks !== present
        if (summaryChanged)
          snapshot.backgroundTaskSessions = update.hasBackgroundTasks
            ? [...sessions, update.sessionId]
            : sessions.filter((id) => id !== update.sessionId)
      } else if (update.kind === 'sessionChanged') {
        const index = snapshot.sessions.findIndex((session) => session.id === update.session.id)
        workspacesChanged = index < 0 || snapshot.sessions[index]!.workspace !== update.session.workspace
        if (index < 0) snapshot.sessions = [update.session, ...snapshot.sessions]
        else {
          snapshot.sessions = snapshot.sessions.slice()
          snapshot.sessions[index] = update.session
        }
      } else if (update.kind === 'providerProfilesChanged') {
        const active = new Set(update.profiles.map((profile) => profile.providerInstance))
        const retired = new Set(
          snapshot.providerProfiles
            .filter((profile) => !active.has(profile.providerInstance))
            .map((profile) => profile.providerInstance)
        )
        snapshot.providerProfiles = update.profiles
        if (retired.size)
          snapshot.providerChecks = snapshot.providerChecks.filter((check) => !retired.has(check.providerInstance))
      } else if (update.kind === 'removedProvidersChanged') {
        snapshot.removedProviders = update.removed
      } else if (update.kind === 'providerCheckRemoved') {
        snapshot.providerChecks = snapshot.providerChecks.filter(
          (check) => check.providerInstance !== update.providerInstance
        )
      } else if (update.kind === 'providerCheckChanged') {
        snapshot.providerChecks = [
          ...snapshot.providerChecks.filter((check) => check.providerInstance !== update.check.providerInstance),
          update.check
        ]
      } else if (update.kind === 'providerUpdatesChanged') {
        snapshot.providerUpdates = update.updates
        summaryChanged = false
      } else if (update.kind === 'usageLimitsChanged') {
        snapshot.usageLimits = [
          ...snapshot.usageLimits.filter((limits) => limits.providerInstance !== update.limits.providerInstance),
          update.limits
        ]
        summaryChanged = false
      } else if (update.kind === 'usageLimitsRemoved') {
        snapshot.usageLimits = snapshot.usageLimits.filter(
          (limits) => limits.providerInstance !== update.providerInstance
        )
        summaryChanged = false
      } else if (update.kind === 'commandCatalogChanged') {
        const { providerInstance, workspace } = update.catalog
        snapshot.commandCatalogs = [
          ...snapshot.commandCatalogs.filter(
            (catalog) => catalog.providerInstance !== providerInstance || catalog.workspace !== workspace
          ),
          update.catalog
        ]
        summaryChanged = false
      } else if (update.kind === 'commandCatalogRemoved') {
        snapshot.commandCatalogs = snapshot.commandCatalogs.filter(
          (catalog) => catalog.providerInstance !== update.providerInstance || catalog.workspace !== update.workspace
        )
        summaryChanged = false
      } else if (update.kind === 'draftChanged') snapshot.draft = update.draft
      else if (update.kind === 'storageChanged') snapshot.storage = update.storage
      else if (update.kind === 'runtimeRecoveryChanged') {
        snapshot.runtimeRecoveryError = update.error
        snapshot.runtimeCleaning = false
      } else if (update.kind === 'restartContinuationChanged') {
        const remaining = snapshot.restartContinuations.filter((offer) => offer.sessionId !== update.sessionId)
        snapshot.restartContinuations = update.continuation ? [...remaining, update.continuation] : remaining
        // Selected-Session control publishes this event directly.
        summaryChanged = false
      } else summaryChanged = false
      latest = snapshot
      if (summaryChanged) onSnapshot(snapshot, update, workspacesChanged)
      if (active()) onEvent(event)
    }
    const receive = (event: EngineEvent) => {
      if (!active()) return
      if (snapshot) apply(event)
      else {
        const bytes = historyEncodedBytes(event)
        if (buffered.length >= 512 || bufferedBytes + bytes > 2 * 1024 * 1024) restart()
        else {
          buffered.push(event)
          bufferedBytes += bytes
        }
      }
    }
    const channel = new Channel<ConnectionEvent>((message) => {
      if (message.kind === 'resyncRequired') restart()
      else if (message.kind === 'update') receive(message.event)
      else for (const event of message.event) receive(event)
    })
    try {
      const initial = await invoke<Snapshot>('connect', { onEvent: channel })
      if (!active()) return
      snapshot = initial
      latest = initial
      onSnapshot(initial, undefined, true)
      for (const event of buffered) {
        if (!active()) return
        apply(event)
      }
      buffered.length = 0
      bufferedBytes = 0
      if (active()) resyncAttempts = 0
    } catch (error) {
      if (active()) onError(String(error))
    }
  }
  void connect()
  return {
    // Non-summary events also advance the sequence and can change the snapshot.
    snapshot: () => latest,
    close: () => {
      latest = undefined
      closed = true
      generation++
    }
  }
}
