import { SessionDetailState } from '@/app/session-detail-state'
import { Channel, invoke } from '@tauri-apps/api/core'
import type {
  Command,
  CommandReceipt,
  ConnectionEvent,
  EngineEvent,
  SessionDetail,
  Snapshot
} from '@/generated/contracts'

export function dispatch(command: Command) {
  return invoke<CommandReceipt>('dispatch', { command })
}

/** One connection carries list and detail updates. A detail read has its own sequence fence. */
export function connectEngine(
  onSnapshot: (snapshot: Snapshot) => void,
  onDetail: (detail: SessionDetail | undefined) => void,
  onError: (message: string) => void,
  onSelectedRemoved: (id: string) => void = () => {},
  requests?: {
    event(event: EngineEvent, notify?: boolean): boolean
    detail(detail: SessionDetail, notify?: boolean): void
    refreshSessions(snapshot: Snapshot): string[]
    resync(): void
    publish(): void
  }
) {
  let closed = false
  let generation = 0
  let selectionGeneration = 0
  let selected: string | undefined
  const detailState = new SessionDetailState()
  let pending: EngineEvent[] | undefined
  const applyDetail = (event: EngineEvent) => {
    if (detailState.apply(event)) onDetail(detailState.read())
  }
  /**
   * Read the selected detail and replay the updates buffered meanwhile. A re-read after a
   * resync keeps showing the old detail until the read arrives, and keeps what it buffered.
   */
  const select = async (id?: string, reread = false) => {
    selected = id
    const current = ++selectionGeneration
    const connectionGeneration = generation
    if (reread && id) pending ??= []
    else {
      detailState.reset()
      pending = id ? [] : undefined
      onDetail(undefined)
    }
    if (!id) return
    try {
      const read = await invoke<SessionDetail>('read_session', { sessionId: id })
      if (closed || current !== selectionGeneration || connectionGeneration !== generation) return
      detailState.reset(read)
      const buffered = pending ?? []
      pending = undefined
      for (const event of buffered) detailState.apply(event)
      requests?.detail(read, false)
      if (closed || current !== selectionGeneration || connectionGeneration !== generation) return
      onDetail(detailState.read())
      requests?.publish()
    } catch (error) {
      if (closed || current !== selectionGeneration || connectionGeneration !== generation) return
      if (String(error) === 'Session not found') {
        // A removal may have been recovered only by a snapshot while selection
        // was in flight. The authoritative read must not leave a missing target.
        selected = undefined
        selectionGeneration++
        pending = undefined
        detailState.reset()
        onDetail(undefined)
        onSelectedRemoved(id)
      } else onError(String(error))
    }
  }
  const connect = async () => {
    const current = ++generation
    let snapshot: Snapshot | undefined
    const buffered: EngineEvent[] = []
    const active = () => !closed && generation === current
    const apply = (event: EngineEvent) => {
      if (!snapshot || event.sequence <= snapshot.sequence) return
      if (event.sequence !== snapshot.sequence + 1) {
        requests?.resync()
        void connect()
        return
      }
      const update = event.update
      snapshot = { ...snapshot, sequence: event.sequence }
      if (update.kind === 'projectChanged') {
        snapshot.projects = [...snapshot.projects.filter((project) => project.id !== update.project.id), update.project]
      } else if (update.kind === 'projectRemoved') {
        snapshot.projects = snapshot.projects.filter((project) => project.id !== update.projectId)
      } else if (update.kind === 'sessionRemoved') {
        snapshot.sessions = snapshot.sessions.filter((session) => session.id !== update.sessionId)
        if (selected === update.sessionId) {
          selected = undefined
          selectionGeneration++
          pending = undefined
          detailState.reset()
          onDetail(undefined)
        }
        onSelectedRemoved(update.sessionId)
      } else if (update.kind === 'sessionChanged') {
        const exists = snapshot.sessions.some((session) => session.id === update.session.id)
        snapshot.sessions = exists
          ? snapshot.sessions.map((session) => (session.id === update.session.id ? update.session : session))
          : [update.session, ...snapshot.sessions]
      } else if (update.kind === 'providerCheckChanged') {
        snapshot.providerChecks = [
          ...snapshot.providerChecks.filter((check) => check.providerInstance !== update.check.providerInstance),
          update.check
        ]
      } else if (update.kind === 'draftChanged') snapshot.setup = update.setup
      else if (update.kind === 'storageChanged') snapshot.storage = update.storage
      else if (update.kind === 'runtimeRecoveryChanged') snapshot.runtimeRecoveryError = update.error
      if (
        update.kind === 'projectChanged' ||
        update.kind === 'projectRemoved' ||
        update.kind === 'sessionRemoved' ||
        update.kind === 'sessionChanged' ||
        update.kind === 'providerCheckChanged' ||
        update.kind === 'draftChanged' ||
        update.kind === 'storageChanged' ||
        update.kind === 'runtimeRecoveryChanged'
      )
        onSnapshot(snapshot)
      if (!active()) return
      const requestChanged = requests?.event(event, false)
      if (!active()) return
      if (pending) pending.push(event)
      else applyDetail(event)
      if (requestChanged && !(pending && 'sessionId' in update && update.sessionId === selected)) requests?.publish()
    }
    const channel = new Channel<ConnectionEvent>((message) => {
      if (!active()) return
      if (message.kind === 'resyncRequired') {
        requests?.resync()
        void connect()
      } else if (snapshot) apply(message.event)
      else buffered.push(message.event)
    })
    try {
      const initial = await invoke<Snapshot>('connect', { onEvent: channel })
      if (!active()) return
      snapshot = initial
      onSnapshot(initial)
      // Updates were missed before this snapshot: the open detail is stale until it is read
      // again, so hold its updates instead of applying them to the old Items.
      if (selected) pending ??= []
      for (const event of buffered) {
        if (!active()) return
        apply(event)
      }
      if (!active()) return
      if (selected && !snapshot.sessions.some((session) => session.id === selected)) {
        const removed = selected
        selected = undefined
        selectionGeneration++
        pending = undefined
        detailState.reset()
        onDetail(undefined)
        onSelectedRemoved(removed)
      } else if (selected) void select(selected, true)
      // A snapshot contains only Request counts. Read only Sessions with pending
      // or previously tracked pending Requests; selected detail has its own read.
      for (const id of requests?.refreshSessions(snapshot) ?? []) {
        if (id === selected) continue
        void invoke<SessionDetail>('read_session', { sessionId: id })
          .then((detail) => {
            if (active() && snapshot?.sessions.some((session) => session.id === id)) requests?.detail(detail)
          })
          .catch((error: unknown) => {
            if (active() && String(error) !== 'Session not found') onError(String(error))
          })
      }
    } catch (error) {
      if (active()) onError(String(error))
    }
  }
  void connect()
  return {
    select,
    detailState,
    close: () => {
      closed = true
      generation++
      selectionGeneration++
    }
  }
}
