import { remoteForks } from './session-forks.ts'
import { createRemoteModels, remoteModelSelection, validCatalog } from './session-models.ts'
import { createRemoteSessionLifecycle, type RemoteSessionLifecycle } from './session-lifecycle.ts'
import { createRemoteMentions } from './workspace-mentions.ts'
import { remoteQueueControl } from './queue-actions.ts'
import { remoteSidebarPreferences } from './sidebar-preferences.ts'
import type { AttachmentDrops } from '../app-source/attachment-source'
import type { SessionSource, SessionObserver } from '../app-source/session-source'
import type { RemoteAgentReply, RemoteTemplate, SessionControl, SessionSummary, Snapshot } from '../generated/contracts'
import { createQuestionSubmissions, createRealConversationSource } from '../real-source/conversation-source.ts'
import { remoteHistory, type Reply, type Request } from './history-reader.ts'
import { canManageSessions, managementReason, type RemotePeer } from './peer.ts'
import { createMessageAttachments } from './message-attachments.ts'
import { remoteCommands } from './remote-commands.ts'
import { remoteSnapshot } from './remote-snapshot.ts'
import {
  draftRevision,
  launchModels,
  selectHarness,
  readLaunch,
  remoteDraft,
  unavailableLaunch,
  type Launch
} from './launch-models.ts'
import { remoteWorkControl } from './work-control-source.ts'

export type PaneTools = Pick<
  SessionSource,
  'workspaceFiles' | 'workspaceChanges' | 'sidePanels' | 'sessionSearch' | 'archivedSessions' | 'sessionArchive'
> & {
  snapshot?(snapshot: Snapshot): void
  updatePeer?(peer: RemotePeer): void
  close?(): void
}

export interface RemotePaneSource extends SessionSource {
  /** Split views sharing one peer can have different visibility. */
  show(visible: boolean): void
  createPane(): RemotePaneSource
  prepareStart(sessionId: string): Promise<RemoteTemplate>
  clearStart(): void
}

export interface RemoteSessionSource extends RemotePaneSource {
  updatePeer(peer: RemotePeer): void
  close(): void
}

function scope(peer: RemotePeer) {
  return JSON.stringify([peer.accountId, peer.hostId, peer.deviceId, peer.grantId])
}

type Pane = {
  snapshot(value: Snapshot): void
  permissions(): void
  observer: SessionObserver
  affected(changed: ReadonlySet<string>): boolean
  removed(ids: ReadonlySet<string>): boolean
  visible(): boolean
  tools?: PaneTools
  close(): void
}

export function createRemoteSessionSource(
  peer: RemotePeer,
  tools?: (peer: RemotePeer, lifecycle: RemoteSessionLifecycle) => PaneTools,
  drops?: AttachmentDrops
): RemoteSessionSource {
  const draftScope = scope(peer)
  const sidebarPreferences = remoteSidebarPreferences(draftScope)
  const attachments = createMessageAttachments(drops)
  const answers = createQuestionSubmissions()
  const panes = new Set<Pane>()
  let closed = false
  // A background computer keeps only its sidebar current. A single catch-up
  // read on return uses the retained history's actual replay watermark.
  const deferred = new Set<Pane>()
  let generation = 0
  let preparation = 0
  let start: Launch | undefined
  let snapshot: Snapshot | undefined
  let reconnecting = false
  const reconnectListeners = new Set<() => void>()
  let confirmedCursor: string | undefined
  let loading: Promise<void> | undefined
  let dirty = false
  // Empty = no queued invalidations. Undefined = a gap or a global change.
  let changes: Set<string> | undefined = new Set()
  let retryDelay = 0
  let timer: ReturnType<typeof setTimeout> | undefined
  const controls = () => !reconnecting && canManageSessions(peer)
  // A restored transport can read the host before the displayed Session is safe to act on.
  const actionPeer = () => (reconnecting ? { ...peer, online: false } : peer)
  // Only in-flight, immutable reads may be shared. Every pane still adopts
  // its own view, advances its own watermark and acknowledges visibility.
  const pendingReads = new Map<string, Promise<RemoteAgentReply>>()
  const interrupted = new Set<() => void>()
  function interruptReads() {
    pendingReads.clear()
    for (const cancel of interrupted) cancel()
    interrupted.clear()
  }
  // An old transport can take seconds to notice a dead socket. Release the
  // waiting readers now so the next connection never waits on that socket.
  // This does not retry any command or change how its receipt is recovered.
  function untilDisconnect(reply: Promise<RemoteAgentReply>) {
    return new Promise<RemoteAgentReply>((resolve, reject) => {
      const cancel = () => reject(new Error('The connection changed.'))
      interrupted.add(cancel)
      void reply.then(resolve, reject).finally(() => interrupted.delete(cancel))
    })
  }
  const request: Request = async (call, kind) => {
    if (
      (call.kind === 'launchProviders' ||
        (call.kind === 'start' && (call.harnessRevision || call.selection)) ||
        call.kind === 'sessionAction' ||
        call.kind === 'queueAction' ||
        call.kind === 'setModel' ||
        call.kind === 'messageBlock' ||
        ((call.kind === 'send' || call.kind === 'start') && call.files)) &&
      !controls()
    )
      throw new Error(managementReason(actionPeer()))
    const version = generation
    if (closed || !peer.online || !peer.scopes.includes('read')) throw new Error('Wait for this computer to reconnect.')
    // A template review or a model check is intentionally a fresh read.
    const key =
      call.kind === 'sessionChanges' || call.kind === 'timeline'
        ? JSON.stringify([version, peer.cursor, call])
        : undefined
    let pending = key ? pendingReads.get(key) : undefined
    if (!pending) {
      pending = peer.agent(call)
      if (
        key ||
        call.kind === 'launchProviders' ||
        call.kind === 'models' ||
        call.kind === 'markRead' ||
        call.kind === 'sessionView' ||
        call.kind === 'children' ||
        call.kind === 'childActivity' ||
        call.kind === 'activity'
      )
        pending = untilDisconnect(pending)
      if (key) {
        pendingReads.set(key, pending)
        const release = () => {
          if (pendingReads.get(key) === pending) pendingReads.delete(key)
        }
        void pending.then(release, release)
      }
    }
    const reply = await pending
    if (version !== generation || closed) throw new Error('The connection changed.')
    if (reply.kind !== kind) throw new Error('Unexpected response from the host computer.')
    // The host can acknowledge a new Turn before its cursor notification
    // arrives. A confirmation must never join a read begun before admission.
    if (reply.kind === 'receipt' && (reply.status === 'admitted' || reply.status === 'queued')) pendingReads.clear()
    return reply as Reply<typeof kind>
  }
  const fork = remoteForks(draftScope, request, invalidate)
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
    const previous = start
    clearStart()
    if (!peer.scopes.includes('operate')) throw new Error('This connection cannot start sessions.')
    const requested = snapshot?.sessions.find((row) => row.id === sessionId)
    if (!requested || requested.archive) throw new Error('Choose an available session on the host.')
    const attempt = preparation
    const view = await readLaunch(request, peer, sessionId, previous).catch(() => {
      throw new Error('Could not confirm the session settings on the host.')
    })
    if (attempt !== preparation || !peer.scopes.includes('operate') || !peer.scopes.includes('read') || !snapshot)
      throw new Error('Review the session settings on the host before starting.')
    if (!view.template) throw new Error(unavailableLaunch(view, peer.label))
    if (!matchesStart(requested, view)) throw new Error('Review the session settings on the host before starting.')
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
    const cursor = peer.cursor
    dirty = false
    const changed = changes?.size ? changes : undefined
    changes = new Set()
    try {
      // Hello's cursor includes the host incarnation. If it confirms the last
      // fully applied snapshot, only visible readers need to resume.
      const recovering = reconnecting
      const unchanged = recovering && cursor && cursor === confirmedCursor && !peer.awaitingChanges && !changed
      const value = unchanged && snapshot ? { ...snapshot } : await remoteSnapshot(request, snapshot, changed)
      if (version !== generation || closed) return
      const same = snapshot?.epoch === value.epoch
      if (same) value.draft = snapshot?.draft ?? null
      else {
        start = undefined
        preparation++
      }
      const removed = new Set<string>()
      if (same && snapshot) {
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
      if (same) {
        const reads: (Promise<void> | void)[] = []
        for (const pane of panes) {
          if (resyncing.has(pane)) continue
          const pending = recovering || deferred.has(pane)
          if (!pending && changed && !pane.affected(changed) && !pane.observer.watches?.(changed)) continue
          if (!pane.visible()) deferred.add(pane)
          else {
            deferred.delete(pane)
            reads.push(pane.observer.refresh?.(pending ? undefined : changed))
          }
        }
        await Promise.all(reads)
      } else deferred.clear()
      // A readable list alone does not mean the selected Session recovered.
      if (version === generation && !closed) {
        confirmedCursor = cursor
        retryDelay = 0
        if (recovering) {
          reconnecting = false
          for (const pane of panes) pane.permissions()
          if (same) for (const notify of [...reconnectListeners]) notify()
        }
      }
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
    const accessChanged =
      canManageSessions(peer) !== canManageSessions(next) || managementReason(peer) !== managementReason(next)
    const harnessChanged = peer.features?.includes('launchProviders') !== next.features?.includes('launchProviders')
    const gainedCatalog = !peer.features?.includes('catalog') && next.features?.includes('catalog')
    const changed = peer.cursor !== next.cursor || (peer.awaitingChanges && !next.awaitingChanges)
    const contiguous = next.change?.from === peer.cursor && (!reconnecting || confirmedCursor === peer.cursor)
    const rows = contiguous ? next.change?.sessionIds : undefined
    peer = next
    for (const pane of panes) pane.tools?.updatePeer?.(next)
    if (reconnect) {
      generation++
      clearTimeout(timer)
      timer = undefined
      loading = undefined
      preparation++
      interruptReads()
      if (!peer.online) {
        // A transport break does not invalidate the loaded history. A new
        // epoch, missing row or expired replay on return still replaces it.
        reconnecting = true
        dirty = false
        changes = new Set()
      }
    }
    // The host can revise a pairing without changing a single Session.
    // Publish the new affordances without replacing history or the draft.
    if (accessChanged || gainedCatalog || harnessChanged) {
      for (const pane of panes) pane.permissions()
      if (start && !start.providers && controls() && peer.features?.includes('launchProviders')) {
        const reviewed = start
        void readLaunch(request, peer, reviewed.control.sessionId, reviewed)
          .then((view) => {
            if (start !== reviewed || !controls() || !view.template || view.revision !== reviewed.revision) return
            start = view
            for (const pane of panes) pane.permissions()
          })
          .catch(() => {})
      } else if (gainedCatalog && start && !start.catalog) {
        const reviewed = start
        const id = reviewed.control.sessionId
        void request({ kind: 'models', sessionId: id }, 'models')
          .then(({ catalog }) => {
            if (
              reviewed !== start ||
              !snapshot ||
              catalog.revision !== reviewed.revision ||
              catalog.provider !== reviewed.control.summary.provider
            )
              return
            start = { ...reviewed, catalog: validCatalog(id, catalog) }
            for (const pane of panes) pane.permissions()
          })
          .catch(() => {}) // The launch picker can request an explicit review.
      }
    }
    if (!next.awaitingChanges && (changed || reconnect)) invalidate(rows)
  }
  function close() {
    if (closed) return
    closed = true
    generation++
    clearTimeout(timer)
    for (const pane of panes) pane.close()
    interruptReads()
    reconnectListeners.clear()
    attachments.close()
    snapshot = undefined
    start = undefined
  }

  function createPane(visible = false): RemotePaneSource {
    let attached: Pane | undefined
    // The controller rebuilds SessionControl from reconciled fields. Its
    // adopted summary identifies the exact revision the user actually saw,
    // even when another read has already returned for this session.
    const views = new WeakMap<SessionSummary, Reply<'sessionView'>>()
    let current: Reply<'sessionView'> | undefined
    let children: SessionControl[] = []
    let connected = false
    let active = false
    let selectedId: string | undefined
    let viewed: { position: string; activity: string; retry?: string } | undefined
    const lifecycle = createRemoteSessionLifecycle({
      peer: () => peer,
      supported: () => active && controls(),
      request,
      applied(sessionId) {
        if (active) invalidate([sessionId])
      }
    })
    const panel = tools?.(peer, lifecycle)
    const viewFor = (id: string) => (active && current?.control.sessionId === id ? current : undefined)
    const revision = (id: string) => viewFor(id)?.revision
    const models = createRemoteModels({ peer: () => peer, request, alive: () => active, revision })
    let resumed: Reply<'sessionView'> | undefined
    const queue = remoteQueueControl({
      request,
      peer: () => peer,
      revision,
      turn: (id) => viewFor(id)?.control.summary.steerableTurnId ?? undefined,
      expectedText: (id, entryId) => {
        const view = viewFor(id)
        if (view?.editableQueueIds?.includes(entryId))
          return view.control.summary.queue.entries.find((e) => e.id === entryId)?.text
      },
      refresh: (id) => {
        if (id && current?.control.sessionId === id) resumed = current
        if (current) invalidate([current.control.sessionId])
      }
    })
    const work = remoteWorkControl(models, queue, lifecycle.available, invalidate, () => managementReason(actionPeer()))
    const mentions = createRemoteMentions(() => peer, request)
    let checked: string | undefined
    models.subscribe(() => {
      if (!active || !snapshot) return
      updateWork(snapshot)
      work.publish()
    })
    function readCatalog() {
      if (!current || !peer.online || !peer.features?.includes('catalog') || current.control.summary.archive) return
      const id = current.control.sessionId
      const key = JSON.stringify([generation, id, current.revision])
      if (key === checked) return
      checked = key
      const state = models.read(id)
      if (!state.configuring && !state.loading && (state.catalog?.revision !== current.revision || state.stale))
        void models.load(id)
    }
    const commands = remoteCommands(
      actionPeer,
      request,
      () => current,
      () => children,
      () => start,
      invalidate,
      refreshRefusedStart,
      (ids, sessionId) => {
        const modelsForTarget = sessionId ? work.source.read().sessions[sessionId] : work.source.read().draftModels
        if (!active || !controls() || !modelsForTarget?.supportsAttachments)
          throw new Error('This computer cannot accept attachments for this session.')
        return attachments.files(ids, sessionId)
      }
    )
    async function refreshRefusedStart(original: Launch) {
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
      const view = await readLaunch(request, peer, sessionId, original)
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
        draft.workModeRevision !== draftRevision(start) ||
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
      // A quick re-pause can arrive in the same host update as Resume.
      // Wait for a newly adopted view, never the receipt or the sidebar.
      const refreshed = resumed !== current && !!resumed && resumed.control.sessionId === selected?.id
      if (resumed !== current) resumed = undefined
      work.update(
        value,
        current,
        refreshed,
        start &&
          launchModels(start, actionPeer(), (id) => {
            if (
              !active ||
              selectedId ||
              !controls() ||
              !peer.features?.includes('launchProviders') ||
              !snapshot?.draft ||
              !start ||
              snapshot.draft.workModeRevision !== value.draft?.workModeRevision
            )
              return
            const next = selectHarness(start, id)
            if (next === start) return
            start = next
            publish({ ...snapshot, draft: remoteDraft(next) })
          })
      )
    }
    function markRead(view: Reply<'sessionView'>) {
      const { control, activity } = view
      if (!visible || control.summary.archive) return
      const row = control.summary
      // An explicit unread mark from any device can change the host's
      // acceptance token without adding a new message to this open view.
      const position = JSON.stringify([
        control.epoch,
        row.id,
        control.latestTurn?.id,
        row.lastActivityAtMs,
        row.latestTurnStatus,
        row.pendingRequests,
        row.pendingQuestions
      ])
      if (viewed?.position === position && viewed.retry !== activity) return
      const seen: typeof viewed = { position, activity }
      viewed = seen
      if (!row.unread) return
      void request({ kind: 'markRead', sessionId: control.sessionId, activity }, 'accepted').then(
        () => {
          if (!active || !snapshot || view !== current || control.sequence < snapshot.sequence) return
          publish({
            ...snapshot,
            sessions: snapshot.sessions.map((row) => (row.id === control.sessionId ? { ...row, unread: false } : row))
          })
        },
        () => {
          // Retry a transport failure only for the very same activity token.
          // A manual unread mark issues a new token without moving the reader.
          if (view === current && viewed === seen) seen.retry = activity
        }
      )
    }
    return {
      draftScope,
      sidebarPreferences,
      get externalSessions() {
        return importTarget() ? externalSessions : undefined
      },
      canManageSessions: lifecycle.available,
      canOperate: () => !reconnecting && peer.online && peer.scopes.includes('operate'),
      prepareStart,
      clearStart,
      sidePanels: panel?.sidePanels,
      sessionSearch: panel?.sessionSearch,
      archivedSessions: panel?.archivedSessions,
      get sessionArchive() {
        return lifecycle.available() ? panel?.sessionArchive : undefined
      },
      get readWorkspaceMentions() {
        return active && peer.features?.includes('mentions') && peer.scopes.includes('fileRead') ? mentions : undefined
      },
      workspaceChanges: panel?.workspaceChanges,
      workspaceFiles: panel?.workspaceFiles,
      historyReader: {
        onReconnect(listener) {
          reconnectListeners.add(listener)
          return () => reconnectListeners.delete(listener)
        },
        ...remoteHistory(
          request,
          (view) => views.set(view.control.summary, view),
          () => (peer.features?.includes('historyUpdates') ? snapshot?.epoch : undefined)
        )
      },
      workControl: work.source,
      attachments: attachments.source,
      conversation,
      createPane: () => createPane(),
      show(value) {
        if (visible === value) return
        visible = value
        if (!visible || !active || !attached) return
        // A reminder at the same turn lasts while the pane stays open. On
        // return, acknowledge the fresh view, never resend the old token.
        if (deferred.has(attached)) {
          viewed = undefined
          invalidate(selectedId ? [selectedId] : undefined)
        } else if (current) {
          if (viewed?.activity !== current.activity) viewed = undefined
          markRead(current)
        }
      },
      commandId: commands.commandId,
      async submit(command) {
        if (!active) throw new Error('Session source is closed.')
        if (command.kind === 'createFork') {
          if (!lifecycle.available()) throw new Error(managementReason(actionPeer()))
          return fork(command, lifecycle, viewFor(command.sessionId))
        }
        if (command.kind === 'configure') {
          const result = (error: string | null) => ({
            commandId: command.commandId,
            sessionId: null,
            projectId: null,
            turnId: null,
            accepted: !error,
            error
          })
          if (!snapshot?.draft || !start?.catalog?.editable || !controls() || !command.model)
            return result('Review the source session and its model settings before starting.')
          if (command.projectId !== snapshot.draft.projectId || command.workspace !== snapshot.draft.workspace)
            return result('Review the new project before choosing its model.')
          const choice = remoteModelSelection(start.catalog, {
            provider: start.catalog.provider,
            model: command.model,
            effort: command.effort
          })
          if (!choice.ok) return result(choice.error)
          start = { ...start, choice: choice.selection }
          publish({ ...snapshot, draft: remoteDraft(start) })
          return result(null)
        }
        if (command.kind === 'renameSession' || command.kind === 'pinSession' || command.kind === 'markSession') {
          const receipt = await lifecycle.submit(command)
          if (receipt) return receipt
        }
        return queue.submitCommand(command) ?? commands.submit(command)
      },
      connect(observer) {
        if (closed || connected) throw new Error('This session view cannot be connected.')
        connected = true
        active = true
        const pane: Pane = {
          observer,
          affected: (ids) =>
            !current ||
            ids.has(current.control.sessionId) ||
            !!current.control.summary.childRequests?.some((child) => ids.has(child.sessionId)),
          removed: (ids) =>
            (selectedId !== undefined && ids.has(selectedId)) ||
            (current !== undefined && ids.has(current.control.sessionId)),
          visible: () => visible,
          tools: panel,
          permissions() {
            if (!snapshot || !active) return
            if (!reconnecting) readCatalog()
            updateWork(snapshot)
            work.publish()
          },
          snapshot(value) {
            updateWork(value)
            conversation.snapshot(value)
            panel?.snapshot?.(value)
            observer.snapshot(value)
            work.publish()
          },
          close() {
            if (!panes.delete(pane)) return
            deferred.delete(pane)
            active = false
            reviewed = undefined
            current = undefined
            children = []
            models.close()
            conversation.close()
            panel?.close?.()
          }
        }
        attached = pane
        panes.add(pane)
        if (snapshot) pane.snapshot(snapshot)
        else if (!loading) invalidate()
        return {
          async select(id) {
            viewed = undefined
            if (id !== selectedId) {
              checked = undefined
              if (selectedId) models.forget(selectedId)
            }
            selectedId = id
            current = undefined
            children = []
            conversation.control(undefined, false)
          },
          control(control) {
            current = control ? views.get(control.summary) : undefined
            conversation.control(control, false)
            if (current) markRead(current)
            readCatalog()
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
  return Object.assign(createPane(true), { updatePeer, close })
}
