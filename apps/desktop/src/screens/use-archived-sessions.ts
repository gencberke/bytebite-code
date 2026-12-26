import { useCallback, useSyncExternalStore } from 'react'
import type { ArchivedSessionsSource } from '@/app-source/session-archive-source'
import { archivedSessionsView } from './session-archive-mapping'

// Settings and the sidebar share a paged list. Closing either must leave the other's reader alive.
const readers = new WeakMap<ArchivedSessionsSource, number>()

export function useArchivedSessions(source: ArchivedSessionsSource) {
  const subscribe = useCallback((listener: () => void) => source.subscribeArchived(listener), [source])
  const state = useSyncExternalStore(subscribe, source.readArchived)
  const watch = useCallback(() => {
    const count = readers.get(source) ?? 0
    readers.set(source, count + 1)
    if (!count) source.openArchived()
    return () => {
      const remaining = (readers.get(source) ?? 1) - 1
      if (remaining) readers.set(source, remaining)
      else {
        readers.delete(source)
        source.closeArchived()
      }
    }
  }, [source])
  return { view: archivedSessionsView(state, Date.now()), watch }
}
