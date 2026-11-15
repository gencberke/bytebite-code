import { useEffect, useMemo, useSyncExternalStore } from 'react'
import type { HistoryPageState } from '@/app/history-page-state'
import type { SessionHistoryState } from '@/app/session-history-state'

const mounted = new WeakMap<object, number>()

/** A mounted nested collection owns its cache lifetime, including StrictMode remounts. */
export function useHistoryChild<T extends { id: string; position: number }>(
  history: SessionHistoryState,
  key: string,
  select: () => HistoryPageState<T>,
  release: (page: HistoryPageState<T>) => void
) {
  const revision = useSyncExternalStore(history.subscribeChildren, history.childRevision)
  const page = useMemo(select, [history, key, revision])
  useEffect(() => {
    mounted.set(page, (mounted.get(page) ?? 0) + 1)
    return () => {
      mounted.set(page, (mounted.get(page) ?? 1) - 1)
      queueMicrotask(() => {
        if (mounted.get(page) === 0) {
          mounted.delete(page)
          release(page)
        }
      })
    }
  }, [page])
  return page
}
