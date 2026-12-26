import type { ArchivedSessionsSource, ArchivedSessionsState } from '../app-source/session-archive-source'
import type { ArchivedSession, Snapshot } from '../generated/contracts'
import type { RemotePeer } from './peer'

const closed: ArchivedSessionsState = {
  status: 'closed',
  sessions: [],
  hasMore: false,
  loadingMore: false,
  restoring: new Set(),
  restoreErrors: {}
}

// The host pages archived summaries separately. Never merge these into the active
// snapshot, which is also used to decide which workspaces and templates can open.
export function createArchivedSessions(peer: RemotePeer) {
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
  return {
    source,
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
      const previous = peer
      const wasReadable = readable()
      peer = next
      if (state.status === 'closed') return
      if (wasReadable !== readable()) return void load(0)
      if (!readable() || previous.cursor === next.cursor) return
      const ids = next.change?.from === previous.cursor ? next.change.sessionIds : undefined
      if (!ids?.length || !ids.every((id) => snapshot?.sessions.some((s) => s.id === id))) void load(0)
    },
    close() {
      disposed = true
      source.closeArchived()
      snapshot = undefined
      listeners.clear()
    }
  }
}
