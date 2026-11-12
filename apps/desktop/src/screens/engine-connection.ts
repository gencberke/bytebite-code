import { SessionDetailState } from './session-detail-state'
import { Channel, invoke } from '@tauri-apps/api/core'
import { open } from '@tauri-apps/plugin-dialog'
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
  onError: (message: string) => void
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
  const select = async (id?: string) => {
    selected = id
    const current = ++selectionGeneration
    detailState.reset()
    pending = id ? [] : undefined
    onDetail(undefined)
    if (!id) return
    try {
      const read = await invoke<SessionDetail>('read_session', { sessionId: id })
      if (closed || current !== selectionGeneration) return
      detailState.reset(read)
      onDetail(read)
      const buffered = pending ?? []
      pending = undefined
      for (const event of buffered) applyDetail(event)
    } catch (error) {
      if (!closed && current === selectionGeneration) onError(String(error))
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
        void connect()
        return
      }
      const update = event.update
      snapshot = { ...snapshot, sequence: event.sequence }
      if (update.kind === 'sessionChanged') {
        const exists = snapshot.sessions.some((session) => session.id === update.session.id)
        snapshot.sessions = exists
          ? snapshot.sessions.map((session) => (session.id === update.session.id ? update.session : session))
          : [update.session, ...snapshot.sessions]
      } else if (update.kind === 'draftChanged') snapshot.setup = update.setup
      else if (update.kind === 'storageChanged') snapshot.storage = update.storage
      else if (update.kind === 'runtimeRecoveryChanged') snapshot.runtimeRecoveryError = update.error
      if (
        update.kind === 'sessionChanged' ||
        update.kind === 'draftChanged' ||
        update.kind === 'storageChanged' ||
        update.kind === 'runtimeRecoveryChanged'
      )
        onSnapshot(snapshot)
      if (pending) pending.push(event)
      else applyDetail(event)
    }
    const channel = new Channel<ConnectionEvent>((message) => {
      if (!active()) return
      if (message.kind === 'resyncRequired') void connect()
      else if (snapshot) apply(message.event)
      else buffered.push(message.event)
    })
    try {
      const initial = await invoke<Snapshot>('connect', { onEvent: channel })
      if (!active()) return
      snapshot = initial
      onSnapshot(initial)
      if (selected) void select(selected)
      for (const event of buffered) {
        if (!active()) break
        apply(event)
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
export function quitApp() {
  return invoke<void>('quit_app')
}
export function chooseWorkspace() {
  return open({ directory: true, multiple: false })
}
