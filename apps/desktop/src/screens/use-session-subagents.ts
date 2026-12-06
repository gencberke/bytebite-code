import { useCallback, useEffect, useState, useSyncExternalStore } from 'react'
import type { SessionHistoryState } from '@/app/session-history-state'
import { useHistoryChild } from './use-history-child'

/** Pages of 100 children: a Session's whole list stays bounded (GEN-308). */
const SUBAGENT_PAGES = 5

/**
 * The Session's subagents across its Turns, loaded or not (GEN-308): the Subagents tab's list,
 * the Session popover's counts and the children still running after their Turn.
 */
export function useSessionSubagents(history: SessionHistoryState) {
  const page = useHistoryChild(
    history,
    'subagents',
    () => history.subagents(),
    (expected) => history.releaseSubagents(expected)
  )
  const entries = useSyncExternalStore(page.subscribe, page.entries)
  const [error, setError] = useState<string>()
  const [attempt, setAttempt] = useState(0)
  const windows = page.windows()
  const earliest = windows.find((edge) => edge.hasOlder && edge.beforeCursor)
  const loaded = page.loaded()
  useEffect(() => {
    if (loaded && (!earliest?.beforeCursor || windows.length >= SUBAGENT_PAGES)) return
    const window =
      loaded && earliest?.beforeCursor
        ? { kind: 'before' as const, cursor: earliest.beforeCursor }
        : { kind: 'latest' as const }
    let current = true
    page.request(window).then(
      () => current && setError(undefined),
      (failure: unknown) => current && setError(failure instanceof Error ? failure.message : String(failure))
    )
    return () => {
      current = false
    }
  }, [page, loaded, earliest?.beforeCursor, windows.length, attempt])
  const retry = useCallback(() => setAttempt((value) => value + 1), [])
  return { entries, error, retry }
}
