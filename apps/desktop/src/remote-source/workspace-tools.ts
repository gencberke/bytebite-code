import type { SessionSearchSource } from '../app-source/session-search-source'
import type { SidePanelSource, StoredSidePanels } from '../app-source/side-panel-source'
import type { MarkdownMode } from '../app-source/workspace-files-source'
import type { SessionSearchQuery, SessionSummary, Snapshot } from '../generated/contracts'
import { RealWorkspaceChanges } from '../real-source/workspace-changes-source.ts'
import { RealWorkspaceFiles } from '../real-source/workspace-files-source.ts'
import { createArchivedSessions } from './archived-sessions.ts'
import type { RemoteSessionLifecycle } from './session-lifecycle'
import type { RemotePeer } from './peer'
import { directory, readPreview } from './workspace-files.ts'

export function createRemoteTools(peer: RemotePeer, lifecycle?: RemoteSessionLifecycle) {
  const archive = createArchivedSessions(peer, lifecycle)
  let panels: StoredSidePanels = {}
  const listeners = new Set<() => void>()
  let closed = false
  let generation = 0
  let epoch: string | undefined
  let sessions = new Map<string, SessionSummary>()
  let markdown: MarkdownMode = 'preview'
  const sidePanels: SidePanelSource = {
    read: () => panels,
    subscribe(listener) {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    save(value) {
      if (closed || panels === value) return
      panels = value
      for (const listener of listeners) listener()
    }
  }

  function guard() {
    const version = generation
    if (closed || !peer.online || !peer.scopes.includes('read')) throw new Error('Remote session unavailable.')
    return () => {
      if (closed || version !== generation) throw new Error('The connection changed.')
    }
  }

  function access(sessionId: string) {
    const check = guard()
    const session = sessions.get(sessionId)
    if (!session || !peer.scopes.includes('fileRead')) throw new Error('Remote files unavailable.')
    return { io: peer.io.bind(peer), check, binding: JSON.stringify([epoch, sessionId, session.workspace]) }
  }

  const workspaceFiles = peer.scopes.includes('fileRead')
    ? new RealWorkspaceFiles(
        (request) => directory(access(request.sessionId), request),
        (request) => readPreview(access(request.sessionId), request),
        sidePanels,
        {
          read: () => markdown,
          save: (value) => {
            markdown = value
          }
        }
      )
    : undefined
  const disconnect = workspaceFiles?.start()

  const workspaceChanges = new RealWorkspaceChanges(async (sessionId, countsOnly) => {
    const check = guard()
    const session = sessions.get(sessionId)
    if (!epoch || !session) throw new Error('Workspace unavailable.')
    const reply = await peer.agent({ kind: countsOnly ? 'workspace' : 'diff', sessionId })
    check()
    if (reply.kind !== 'workspace') throw new Error('Unexpected workspace response.')
    return { sessionId, epoch, workspace: session.workspace, data: reply.data }
  })

  async function search(query: SessionSearchQuery, titlesOnly: boolean) {
    const check = guard()
    const reply = await peer.agent({ kind: 'search', query, titlesOnly })
    check()
    if (reply.kind !== 'search' || reply.results.epoch !== epoch) throw new Error('Search results unavailable.')
    return reply.results
  }
  const sessionSearch: SessionSearchSource = {
    search: (query) => search(query, false),
    titles: (query) => search(query, true),
    async find(query) {
      const check = guard()
      const reply = await peer.agent({ kind: 'find', query })
      check()
      if (reply.kind !== 'find' || reply.results.epoch !== epoch || reply.results.sessionId !== query.sessionId)
        throw new Error('Find results unavailable.')
      return reply.results
    }
  }
  return {
    sidePanels,
    workspaceChanges,
    workspaceFiles,
    sessionSearch,
    archivedSessions: archive.source,
    sessionArchive: archive.sessionArchive,
    snapshot(value: Snapshot) {
      if (closed) return
      archive.snapshot(value)
      const previous = sessions
      sessions = new Map(value.sessions.map((row) => [row.id, row]))
      if (epoch !== value.epoch) generation++
      // Remote snapshots contain folder labels only. A settled turn can
      // affect another open session, including a parent workspace.
      const settled =
        epoch === value.epoch &&
        value.sessions.some((row) => {
          const old = previous.get(row.id)
          return (
            old &&
            row.latestTurnStatus !== 'working' &&
            row.latestTurnStatus !== 'stopping' &&
            (old.latestTurnStatus !== row.latestTurnStatus || old.latestTurnStartedAtMs !== row.latestTurnStartedAtMs)
          )
        })
      epoch = value.epoch
      if (settled) {
        workspaceChanges.resync()
        workspaceFiles?.resync()
      }
      workspaceChanges.snapshot(value)
      workspaceFiles?.snapshot(value)
    },
    updatePeer(next: RemotePeer) {
      if (closed) return
      if (
        peer.online !== next.online ||
        peer.scopes.includes('fileRead') !== next.scopes.includes('fileRead') ||
        peer.scopes.includes('read') !== next.scopes.includes('read')
      ) {
        generation++
        workspaceChanges.resync()
        workspaceFiles?.resync()
      }
      peer = next
      archive.updatePeer(next)
    },
    close() {
      if (closed) return
      closed = true
      archive.close()
      disconnect?.()
      workspaceChanges.close()
      workspaceFiles?.close()
      sessions.clear()
      panels = {}
      listeners.clear()
    }
  }
}
