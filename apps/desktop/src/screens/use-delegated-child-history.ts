import { useEffect, useMemo, useSyncExternalStore } from 'react'
import type { DelegatedChildHistories } from '@/app/delegated-child-histories'

/**
 * A mounted reader of a delegated child's own history (GEN-69) holds the child's view for its
 * lifetime; a connection gap or Retry hands it a new one.
 */
export function useDelegatedChildHistory(histories: DelegatedChildHistories, sessionId: string) {
  const revision = useSyncExternalStore(histories.subscribe, histories.revision)
  const history = useMemo(() => histories.acquire(sessionId), [histories, sessionId, revision])
  useEffect(() => {
    if (!history) return
    histories.mount(sessionId, history)
    return () => histories.unmount(sessionId, history)
  }, [histories, sessionId, history])
  const error = useSyncExternalStore(histories.subscribe, () => histories.error(sessionId))
  return { history, error }
}
