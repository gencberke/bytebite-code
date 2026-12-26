import type { SessionSource } from '../app-source/session-source'
import type { ExtensionInventory } from '../generated/contracts'
import { ViewStore } from './view-store'

type Snapshot = { data?: ExtensionInventory; loading: boolean; error: boolean }

/** A single page owns this read. Never poll, retry automatically or publish an older result. */
export function extensionInventory(source: NonNullable<SessionSource['extensions']>) {
  const view = new ViewStore<Snapshot>({ loading: true, error: false })
  let generation = 0
  let subscribers = 0
  function refresh() {
    if (!subscribers) return
    const current = ++generation
    view.publish({ data: view.read().data, loading: true, error: false })
    void source.read().then(
      (data) => {
        if (current === generation) view.publish({ data, loading: false, error: false })
      },
      () => {
        if (current === generation) view.publish({ loading: false, error: true })
      }
    )
  }
  return {
    read: view.read,
    refresh,
    subscribe(listener: () => void) {
      const remove = view.subscribe(listener)
      if (++subscribers === 1) refresh()
      return () => {
        remove()
        if (--subscribers === 0) generation++
      }
    }
  }
}
