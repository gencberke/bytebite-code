import { Channel, invoke } from '@tauri-apps/api/core'
import { open } from '@tauri-apps/plugin-dialog'
import type {
  Command,
  CommandReceipt,
  ConnectionEvent,
  DevelopmentContext,
  EngineEvent,
  Snapshot
} from '@/generated/contracts'

export function dispatch(command: Command) {
  return invoke<CommandReceipt>('dispatch', { command })
}

export function developmentContext() {
  return invoke<DevelopmentContext>('development_context')
}

/** A snapshot and its subscription are registered together in the engine. */
export function connectEngine(onSnapshot: (snapshot: Snapshot) => void, onError: (message: string) => void) {
  let closed = false
  let generation = 0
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
      snapshot = {
        storage: event.storage,
        sequence: event.sequence,
        sessions: event.session ? [event.session] : [],
        setup: event.setup
      }
      onSnapshot(snapshot)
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
      for (const event of buffered) {
        if (!active()) break
        apply(event)
      }
    } catch (error) {
      if (active()) onError(String(error))
    }
  }
  void connect()
  return () => {
    closed = true
    generation++
  }
}

export function quitApp() {
  return invoke<void>('quit_app')
}

export function chooseWorkspace() {
  return open({ directory: true, multiple: false })
}
