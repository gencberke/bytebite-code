import type {
  ArchivedSessionsSource,
  ArchivedSessionsState,
  SessionArchiveSource
} from '../app-source/session-archive-source'
import type { ArchiveDelegatedTasks, ArchivedSession, CommandReceipt, Snapshot } from '../generated/contracts'
import type { RemotePeer } from './peer'
import type { RemoteSessionLifecycle } from './session-lifecycle'

const closed: ArchivedSessionsState = {
  status: 'closed',
  sessions: [],
  hasMore: false,
  loadingMore: false,
  restoring: new Set(),
  restoreErrors: {}
}

function errorText(error: unknown, fallback: string) {
  return error instanceof Error && error.message ? error.message : typeof error === 'string' && error ? error : fallback
}

// The host pages archived summaries separately. Never merge these into the active
// snapshot, which is also used to decide which workspaces and templates can open.
// A supplied lifecycle adds write actions; without one (or on a read-only
// connection) this remains the legacy read-only ArchivedSessionsSource.
export function createArchivedSessions(peer: RemotePeer, lifecycle?: RemoteSessionLifecycle) {
  let state = closed
  let snapshot: Snapshot | undefined
  let disposed = false
  let generation = 0
  let nextOffset: number | null = null
  const listeners = new Set<() => void>()
  const readable = () => peer.online && peer.scopes.includes('read')

  function publish(next: ArchivedSessionsState) {
    state = next
    for (const listener of listeners) listener()
  }

  async function load(offset: number) {
    const version = ++generation
    if (offset === 0) nextOffset = null
    publish(offset ? { ...state, loadingMore: true, error: undefined } : { ...closed, status: 'loading' })
    try {
      if (!readable()) throw new Error()
      if (!snapshot || version !== generation) return // First snapshot starts the read.
      const reply = await peer.agent({ kind: 'overview', archived: true, offset })
      if (version !== generation) return
      if (
        reply.kind !== 'overview' ||
        reply.epoch !== snapshot.epoch ||
        (reply.nextOffset !== null && (!Number.isSafeInteger(reply.nextOffset) || reply.nextOffset <= offset))
      )
        throw new Error()

      const projects = new Map(snapshot.projects.map((p) => [p.id, p.name]))
      for (const project of reply.projects) projects.set(project.id, project.name)
      const rows = new Map<string, ArchivedSession>(state.sessions.map((s) => [s.sessionId, s]))
      for (const row of reply.sessions) {
        if (!row.archive) throw new Error()
        rows.set(row.id, {
          sessionId: row.id,
          providerConversationReference: row.providerConversationReference,
          title: row.title,
          projectId: row.projectId,
          projectName: row.projectId ? (projects.get(row.projectId) ?? null) : null,
          workspace: row.workspace,
          archivedAtMs: row.archive.archivedAtMs,
          reason: row.archive.reason
        })
      }
      nextOffset = reply.nextOffset
      publish({ ...closed, status: 'ready', sessions: [...rows.values()], hasMore: nextOffset !== null })
    } catch {
      if (version !== generation) return
      publish({
        ...state,
        status: offset ? 'ready' : 'error',
        loadingMore: false,
        error: 'Archived sessions could not be read.'
      })
    }
  }

  async function restore(sessionId: string): Promise<CommandReceipt> {
    const intentId = lifecycle?.intentId() ?? ''
    if (!lifecycle)
      return {
        commandId: intentId,
        projectId: null,
        sessionId,
        turnId: null,
        accepted: false,
        error: 'Restoring archived sessions is unavailable for this connection.'
      }
    if (state.status !== 'closed') {
      const { [sessionId]: _, ...restoreErrors } = state.restoreErrors
      publish({
        ...state,
        restoring: new Set(state.restoring).add(sessionId),
        restoreErrors
      })
    }
    let receipt: CommandReceipt
    try {
      receipt = await lifecycle.send(sessionId, intentId, { kind: 'restore' })
    } catch (error) {
      receipt = {
        commandId: intentId,
        projectId: null,
        sessionId,
        turnId: null,
        accepted: false,
        error: errorText(error, 'The session could not be restored.')
      }
    }
    if (state.status !== 'closed') {
      const restoring = new Set(state.restoring)
      restoring.delete(sessionId)
      if (receipt.accepted) {
        // A restored row leaves the host's archived order. Later offsets move
        // back by one so Show more does not skip the row that followed it.
        if (nextOffset !== null) nextOffset = Math.max(0, nextOffset - 1)
        const { [sessionId]: _, ...restoreErrors } = state.restoreErrors
        publish({
          ...state,
          restoring,
          restoreErrors,
          sessions: state.sessions.filter((session) => session.sessionId !== sessionId)
        })
      } else {
        publish({
          ...state,
          restoring,
          restoreErrors: {
            ...state.restoreErrors,
            [sessionId]: receipt.error || 'The session could not be restored.'
          }
        })
      }
    }
    return receipt
  }

  const source: ArchivedSessionsSource = {
    readArchived: () => state,
    subscribeArchived(listener) {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    openArchived() {
      if (!disposed && state.status === 'closed') void load(0)
    },
    closeArchived() {
      generation++
      nextOffset = null
      publish(closed)
    },
    loadMoreArchived() {
      if (nextOffset !== null && !state.loadingMore && !state.error) void load(nextOffset)
    },
    retryArchived() {
      if (state.error) void load(nextOffset ?? 0)
    }
  }

  const sessionArchive: SessionArchiveSource | undefined = lifecycle
    ? Object.assign({}, source, {
        archive: (sessionId: string) => lifecycle.archive(sessionId),
        archiveWithDelegatedTasks: (sessionId: string, tasks: ArchiveDelegatedTasks) =>
          lifecycle.archiveWithDelegatedTasks(sessionId, tasks),
        cancelArchiveWait: (sessionId: string) => lifecycle.cancelArchiveWait(sessionId),
        restore
      })
    : undefined

  function close() {
    disposed = true
    source.closeArchived()
    snapshot = undefined
    listeners.clear()
  }

  return {
    source,
    sessionArchive,
    restore,
    snapshot(value: Snapshot) {
      const previous = snapshot
      snapshot = value
      if (state.status === 'closed') return
      if (previous?.epoch !== value.epoch) return void load(0)
      // A delta for a previously active session might be an archive. Ignore
      // ordinary streaming updates while it remains active.
      if (previous.sessions !== value.sessions) {
        const active = new Set(value.sessions.map((s) => s.id))
        if (previous.sessions.some((s) => !active.has(s.id))) void load(0)
      }
    },
    updatePeer(next: RemotePeer) {
      if (disposed) return
      const previous = peer
      if (
        next.accountId !== peer.accountId ||
        next.deviceId !== peer.deviceId ||
        next.hostId !== peer.hostId ||
        next.grantId !== peer.grantId
      )
        return close()
      peer = next
      if (state.status === 'closed') return
      if (!peer.scopes.includes('read')) return void load(0)
      // A dropped transport invalidates outstanding reads, not the pages already
      // shown for this pairing. Resume at the same offset if the cursor agrees.
      if (!peer.online) {
        generation++
        if (state.loadingMore) publish({ ...state, loadingMore: false })
        return
      }
      if (!previous.scopes.includes('read') || (!previous.online && state.status !== 'ready')) return void load(0)
      if (previous.cursor === next.cursor) return
      const ids = next.change?.from === previous.cursor ? next.change.sessionIds : undefined
      if (!ids?.length || !ids.every((id) => snapshot?.sessions.some((s) => s.id === id))) void load(0)
    },
    close
  }
}
