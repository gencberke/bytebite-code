import { remoteSidebarPreferences } from './sidebar-preferences.ts'
import type { SessionSource, SessionObserver } from '../app-source/session-source'
import type { RemoteTemplate, SessionControl, SessionSummary, Snapshot } from '../generated/contracts'
import { createQuestionSubmissions, createRealConversationSource } from '../real-source/conversation-source.ts'
import { remoteHistory, type Reply, type Request } from './history-reader.ts'
import type { RemotePeer } from './peer'
import { remoteCommands } from './remote-commands.ts'
import { remoteDraft, remoteSnapshot } from './remote-snapshot.ts'
import { remoteWorkControl } from './work-control-source.ts'

export type PaneTools = Pick<
  SessionSource,
  'workspaceFiles' | 'workspaceChanges' | 'sidePanels' | 'sessionSearch' | 'archivedSessions'
> & {
  snapshot?(snapshot: Snapshot): void
  updatePeer?(peer: RemotePeer): void
  close?(): void
}

export interface RemotePaneSource extends SessionSource {
  createPane(): RemotePaneSource
  prepareStart(sessionId: string): Promise<RemoteTemplate>
  clearStart(): void
}

export interface RemoteSessionSource extends RemotePaneSource {
  updatePeer(peer: RemotePeer): void
  /** Only a Session on screen counts as read. */
  show(visible: boolean): void
  close(): void
}

function scope(peer: RemotePeer) {
  return JSON.stringify([peer.accountId, peer.hostId, peer.deviceId, peer.grantId])
}

type Pane = {
  snapshot(value: Snapshot): void
  observer: SessionObserver
  affected(changed: ReadonlySet<string>): boolean
  removed(ids: ReadonlySet<string>): boolean
  seen(): void
  tools?: PaneTools
  close(): void
}

export function createRemoteSessionSource(
  peer: RemotePeer,
  tools?: (peer: RemotePeer) => PaneTools
): RemoteSessionSource {
  const draftScope = scope(peer)
  const sidebarPreferences = remoteSidebarPreferences(draftScope)
  const answers = createQuestionSubmissions()
  const panes = new Set<Pane>()
  let closed = false
  let visible = true
  let generation = 0
  let preparation = 0
  let start: Reply<'sessionView'> | undefined
  let snapshot: Snapshot | undefined
  let reconnecting = false
  let loading: Promise<void> | undefined
  let dirty = false
  // Empty = no queued invalidations. Undefined = a gap or a global change.
  let changes: Set<string> | undefined = new Set()
  let retryDelay = 0
  let timer: ReturnType<typeof setTimeout> | undefined
  const request: Request = async (call, kind) => {
    const version = generation
    if (closed || !peer.online || !peer.scopes.includes('read')) throw new Error('Wait for this computer to reconnect.')
    const reply = await peer.agent(call)
    if (version !== generation || closed) throw new Error('The connection changed.')
    if (reply.kind !== kind) throw new Error('Unexpected response from the host computer.')
    return reply as Reply<typeof kind>
  }
  function publish(value: Snapshot) {
    snapshot = value
    for (const pane of panes) pane.snapshot(value)
  }
  function clearStart() {
    preparation++
    start = undefined
    if (snapshot?.draft) publish({ ...snapshot, draft: null })
  }
  function matchesStart(requested: SessionSummary, view: Reply<'sessionView'>) {
    const matches = (row: SessionSummary) =>
      row.id === requested.id &&
      !row.archive &&
      row.projectId === requested.projectId &&
      row.provider === requested.provider &&
      row.providerInstance === requested.providerInstance &&
      row.workspace === requested.workspace
    return (
      !requested.archive &&
      snapshot?.epoch === view.control.epoch &&
      snapshot.sessions.some(matches) &&
      view.control.sessionId === requested.id &&
      matches(view.control.summary) &&
      view.template?.folder === requested.workspace &&
      view.template.provider === requested.provider
    )
  }
  async function prepareStart(sessionId: string) {
    clearStart()
    if (!peer.scopes.includes('operate')) throw new Error('This connection cannot start sessions.')
    const requested = snapshot?.sessions.find((row) => row.id === sessionId)
    if (!requested || requested.archive) throw new Error('Choose an available session on the host.')
    const attempt = preparation
    const view = await request({ kind: 'sessionView', sessionId }, 'sessionView').catch(() => {
      throw new Error('Could not confirm the session settings on the host.')
    })
    if (
      attempt !== preparation ||
      !peer.scopes.includes('operate') ||
      !peer.scopes.includes('read') ||
      !snapshot ||
      !view.template ||
      !matchesStart(requested, view)
    )
      throw new Error('Review the session settings on the host before starting.')
    const draft = remoteDraft(view)
    start = view
    publish({ ...snapshot, draft })
    return view.template
  }

  // A cursor invalidates the projection. Always finish one refresh (including
  // the selected history reads) before consuming the newest invalidation.
  function invalidate(ids?: readonly string[]) {
    if (closed || !peer.online || !panes.size) return
    if (!ids?.length || ids.length > 32) changes = undefined
    else if (changes) {
      for (const id of ids) changes.add(id)
      if (changes.size > 32) changes = undefined
    }
    if (loading || timer !== undefined) {
      dirty = true
      return
    }
    loading = refresh()
  }
  async function refresh() {
    const version = generation
    dirty = false
    const changed = changes?.size ? changes : undefined
    changes = new Set()
    try {
      const value = await remoteSnapshot(request, snapshot, changed)
      if (version !== generation || closed) return
      const same = snapshot?.epoch === value.epoch
      if (same) value.draft = snapshot?.draft ?? null
      else {
        start = undefined
        preparation++
      }
      const reload = same && !reconnecting
      reconnecting = false
      const removed = new Set<string>()
      if (reload && snapshot) {
        const present = new Set(value.sessions.map((row) => row.id))
        for (const row of snapshot.sessions) if (!present.has(row.id)) removed.add(row.id)
      }
      const resyncing = new Set<Pane>()
      if (removed.size) {
        for (const pane of panes) {
          if (!pane.removed(removed)) continue
          resyncing.add(pane)
          pane.observer.resync()
        }
      }
      publish(value)
      if (reload)
        await Promise.all(
          [...panes]
            .filter((pane) => !resyncing.has(pane) && (!changed || pane.affected(changed)))
            .map((pane) => pane.observer.refresh?.())
        )
      // A readable list alone does not mean the selected Session recovered.
      if (version === generation && !closed) retryDelay = 0
    } catch {
      if (version === generation && !closed) {
        // A failed partial fetch must not leave a hole, even if the host
        // remains quiescent and no new cursor will arrive to wake us.
        dirty = true
        changes = undefined
        retryDelay = Math.min(30000, retryDelay ? retryDelay * 2 : 1000)
        for (const pane of panes) pane.observer.error('Could not refresh sessions from the host computer.')
      }
    } finally {
      if (version === generation) {
        loading = undefined
        if (dirty && !closed)
          timer = setTimeout(() => {
            timer = undefined
            if (!closed && peer.online && panes.size && !loading) loading = refresh()
          }, retryDelay || 250)
      }
    }
  }
  function updatePeer(next: RemotePeer) {
    if (closed) return
    if (scope(next) !== draftScope) {
      close()
      throw new Error('Open a separate session source for this connection.')
    }
    const reconnect = peer.online !== next.online
    const changed = peer.cursor !== next.cursor
    const rows = !reconnect && next.change?.from === peer.cursor ? next.change.sessionIds : undefined
    peer = next
    for (const pane of panes) pane.tools?.updatePeer?.(next)
    if (reconnect) {
      generation++
      clearTimeout(timer)
      timer = undefined
      loading = undefined
      preparation++
      if (!peer.online) {
        reconnecting = true
        for (const pane of panes) pane.observer.resync()
      }
    }
    if (changed || reconnect) invalidate(rows)
  }
  function close() {
    if (closed) return
    closed = true
    generation++
    clearTimeout(timer)
    for (const pane of panes) pane.close()
    snapshot = undefined
    start = undefined
  }

  function createPane(): RemotePaneSource {
    const panel = tools?.(peer)
    const work = remoteWorkControl()
    // The controller rebuilds SessionControl from reconciled fields. Its
    // adopted summary identifies the exact revision the user actually saw,
    // even when another read has already returned for this session.
    const views = new WeakMap<SessionSummary, Reply<'sessionView'>>()
    let current: Reply<'sessionView'> | undefined
    let children: SessionControl[] = []
    let connected = false
    let active = false
    let selectedId: string | undefined
    const commands = remoteCommands(
      () => peer,
      request,
      () => current,
      () => children,
      () => start,
      invalidate,
      refreshRefusedStart
    )
    async function refreshRefusedStart(original: Reply<'sessionView'>) {
      // Keep the reviewed draft visible throughout the read. Clearing it would let
      // the launch picker fall back to a different session while the request runs.
      const ownsDraft = () =>
        active &&
        !selectedId &&
        start === original &&
        peer.online &&
        peer.scopes.includes('read') &&
        peer.scopes.includes('operate')
      const refused = 'The host did not start a session.'
      if (!ownsDraft()) return refused
      const { sessionId, summary } = original.control
      const requested = snapshot?.sessions.find((row) => row.id === sessionId)
      const unavailable = refused + ' Reselect the source session to check its settings.'
      if (!requested || !matchesStart(summary, original)) return unavailable
      const view = await request({ kind: 'sessionView', sessionId }, 'sessionView')
      if (!ownsDraft()) return refused
      if (!snapshot || !matchesStart(requested, view)) return unavailable
      if (view.revision === original.revision)
        return refused + ' Check the project and provider on the host before trying again.'
      const draft = remoteDraft(view)
      start = view
      publish({ ...snapshot, draft })
      return refused + ' Review the refreshed settings before sending again.'
    }

    const conversation = createRealConversationSource(commands.submit, answers)
    function importTarget() {
      const draft = snapshot?.draft
      const row = start?.control.summary
      if (
        !active ||
        !peer.online ||
        !peer.scopes.includes('read') ||
        !peer.scopes.includes('operate') ||
        !peer.scopes.includes('import') ||
        !start?.template ||
        !draft?.projectId ||
        !row ||
        row.archive ||
        start.control.sessionId !== row.id ||
        draft.workspace !== row.workspace ||
        draft.workModeRevision !== start.revision ||
        draft.projectId !== row.projectId ||
        draft.providerInstance !== row.providerInstance ||
        draft.provider !== row.provider ||
        (draft.provider !== 'Claude' && draft.provider !== 'Codex') ||
        !snapshot?.projects.some((project) => project.id === draft.projectId && project.root === draft.workspace) ||
        !snapshot.sessions.some(
          (session) =>
            session.id === row.id &&
            session.projectId === row.projectId &&
            session.providerInstance === row.providerInstance &&
            !session.archive
        )
      )
        return
      return start
    }
    let previewTicket = 0
    let reviewed: { target: Reply<'sessionView'>; generation: number; revisions: Set<string> } | undefined
    const externalSessions: NonNullable<SessionSource['externalSessions']> = {
      async preview(projectId, instance) {
        const ticket = ++previewTicket
        reviewed = undefined
        const target = importTarget()
        if (
          !target ||
          target.control.summary.projectId !== projectId ||
          target.control.summary.providerInstance !== instance
        )
          throw new Error('Choose a project and provider on the host before importing.')
        const version = generation
        const { sessions } = await request(
          { kind: 'importPreview', sessionId: target.control.sessionId, revision: target.revision },
          'importPreview'
        ).catch(() => {
          throw new Error('Could not load conversations from the host. Review the project and provider.')
        })
        if (ticket !== previewTicket || version !== generation || target !== importTarget())
          throw new Error('The import target changed. Review the conversations again.')
        reviewed = { target, generation: version, revisions: new Set(sessions.entries.map((entry) => entry.revision)) }
        return sessions
      },
      async importSession(projectId, instance, sourceRevision) {
        const review = reviewed
        if (
          !review ||
          review.generation !== generation ||
          review.target !== importTarget() ||
          review.target.control.summary.projectId !== projectId ||
          review.target.control.summary.providerInstance !== instance ||
          !review.revisions.has(sourceRevision)
        )
          throw new Error('Review this conversation on the host before importing.')
        reviewed = undefined
        const { target } = review
        const { sessionId } = await request(
          { kind: 'importSession', sessionId: target.control.sessionId, revision: target.revision, sourceRevision },
          'imported'
        ).catch(() => {
          throw new Error('Import could not be confirmed. Check the host before trying again.')
        })
        const current = () => review.generation === generation && target === importTarget()
        const changed = 'The host imported the session. Open it from the session list.'
        // A cursor read that started before commit may still omit the new row.
        if (loading) await loading
        if (!current()) throw new Error(changed)
        if (!snapshot?.sessions.some((row) => row.id === sessionId)) {
          clearTimeout(timer)
          timer = undefined
          changes = undefined
          loading ??= refresh()
          await loading
        }
        if (!current() || !snapshot?.sessions.some((row) => row.id === sessionId && row.projectId === projectId))
          throw new Error(changed)
        return sessionId
      }
    }
    function updateWork(value: Snapshot) {
      const selected = current?.control.summary
      work.update(value, selected)
    }
    function markRead(view: Reply<'sessionView'>) {
      const { control, activity } = view
      if (!visible || control.summary.archive || !control.summary.unread) return
      void request({ kind: 'markRead', sessionId: control.sessionId, activity }, 'accepted').then(
        () => {
          if (!active || !snapshot || view !== current || control.sequence < snapshot.sequence) return
          publish({
            ...snapshot,
            sessions: snapshot.sessions.map((row) => (row.id === control.sessionId ? { ...row, unread: false } : row))
          })
        },
        () => {
          /* A newer activity invalidates this mark. Keep the unread flag. */
        }
      )
    }
    return {
      draftScope,
      sidebarPreferences,
      get externalSessions() {
        return importTarget() ? externalSessions : undefined
      },
      canOperate: () => peer.online && peer.scopes.includes('operate'),
      prepareStart,
      clearStart,
      sidePanels: panel?.sidePanels,
      sessionSearch: panel?.sessionSearch,
      archivedSessions: panel?.archivedSessions,
      workspaceChanges: panel?.workspaceChanges,
      workspaceFiles: panel?.workspaceFiles,
      historyReader: remoteHistory(request, (view) => views.set(view.control.summary, view)),
      workControl: work.source,
      conversation,
      createPane,
      commandId: commands.commandId,
      submit: (command) => (active ? commands.submit(command) : Promise.reject(new Error('Session source is closed.'))),
      connect(observer) {
        if (closed || connected) throw new Error('This session view cannot be connected.')
        connected = true
        active = true
        const pane: Pane = {
          observer,
          affected: (ids) =>
            !current || ids.has(current.control.sessionId) || children.some((child) => ids.has(child.sessionId)),
          removed: (ids) =>
            (selectedId !== undefined && ids.has(selectedId)) ||
            (current !== undefined && ids.has(current.control.sessionId)),
          seen: () => {
            if (current) markRead(current)
          },
          tools: panel,
          snapshot(value) {
            updateWork(value)
            conversation.snapshot(value)
            panel?.snapshot?.(value)
            observer.snapshot(value)
            work.publish()
          },
          close() {
            if (!panes.delete(pane)) return
            active = false
            reviewed = undefined
            current = undefined
            children = []
            conversation.close()
            panel?.close?.()
          }
        }
        panes.add(pane)
        if (snapshot) pane.snapshot(snapshot)
        else if (!loading) invalidate()
        return {
          async select(id) {
            selectedId = id
            current = undefined
            children = []
            conversation.control(undefined, false)
          },
          control(control) {
            current = control ? views.get(control.summary) : undefined
            conversation.control(control, false)
            if (current) markRead(current)
            if (snapshot) {
              updateWork(snapshot)
              queueMicrotask(() => {
                if (active) work.publish()
              })
            }
          },
          childControls(values, parentSessionId) {
            children = values
            conversation.children(values, parentSessionId)
          },
          close: pane.close
        }
      }
    }
  }
  return Object.assign(createPane(), {
    updatePeer,
    show(value: boolean) {
      if (visible === value) return
      visible = value
      if (value) for (const pane of panes) pane.seen()
    },
    close
  })
}
