import { useCallback, useEffect, useState, useSyncExternalStore } from 'react'
import type { SessionHistoryState } from '@/app/session-history-state'
import { historyEdges } from '@/app/history-window'
import { useHistoryChild } from './use-history-child'

/**
 * How many of a Session's children the list reads (GEN-308): newer children are always read,
 * older ones until this many are resident. A page holds up to 100 within its 256 KiB budget.
 */
const SUBAGENT_LIMIT = 500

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
  // Edges change without new entries: an empty read or the latest page learns of a newer child.
  useSyncExternalStore(page.subscribe, page.version)
  const [error, setError] = useState<string>()
  const [attempt, setAttempt] = useState(0)
  const loaded = page.loaded()
  // Walk on from the newest window and back from the oldest, as a history collection does.
  const { first, last } = historyEdges(page)
  const newer = last?.hasNewer ? last.afterCursor : null
  const older = first?.hasOlder && entries.length < SUBAGENT_LIMIT ? first.beforeCursor : null
  // A child launched after the list was read is read too: the newest children are always shown,
  // and older pages are read up to the cap.
  const next =
    !loaded || page.hasNewerThanEmpty() ? 'latest' : newer ? `after:${newer}` : older ? `before:${older}` : undefined
  useEffect(() => {
    if (!next) return
    const window =
      next === 'latest'
        ? { kind: 'latest' as const }
        : next.startsWith('after:')
          ? { kind: 'after' as const, cursor: next.slice('after:'.length) }
          : { kind: 'before' as const, cursor: next.slice('before:'.length) }
    let current = true
    page.request(window).then(
      () => current && setError(undefined),
      (failure: unknown) => current && setError(failure instanceof Error ? failure.message : String(failure))
    )
    return () => {
      current = false
    }
  }, [page, next, attempt])
  const retry = useCallback(() => setAttempt((value) => value + 1), [])
  return { entries, error, retry }
}
