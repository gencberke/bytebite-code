import { useCallback, useEffect, useState, useSyncExternalStore } from 'react'
import type { HistoryPageState } from '@/app/history-page-state'
import type { SessionHistoryState } from '@/app/session-history-state'
import { historyEdges } from '@/app/history-window'
import type { HistoryItem } from '@/generated/contracts'
import { useHistoryChild } from './use-history-child'

/**
 * How many of a Session's children the list reads (GEN-308): pages are read, newer or older,
 * until this many are resident. A page holds up to 100 within its 256 KiB budget.
 */
const SUBAGENT_LIMIT = 500

/** The Session's subagents as a store: a reader subscribes to only the part it shows. */
export type SubagentList = Pick<HistoryPageState<HistoryItem>, 'subscribe' | 'entries' | 'entry'>

/** The next page the list reads, as a key that changes only when that read does. */
function nextRead(page: HistoryPageState<HistoryItem>) {
  // Walk on from the newest window and back from the oldest, as a history collection does.
  const { first, last } = historyEdges(page)
  const room = page.entries().length < SUBAGENT_LIMIT
  const newer = last?.hasNewer && room ? last.afterCursor : null
  const older = first?.hasOlder && room ? first.beforeCursor : null
  // A child launched after the list was read is read too, as are older pages, up to the cap.
  return !page.loaded() || page.hasNewerThanEmpty()
    ? 'latest'
    : newer
      ? `after:${newer}`
      : older
        ? `before:${older}`
        : undefined
}

/**
 * Reads the Session's subagents across its Turns (GEN-308) without rendering on their changes:
 * the timeline's lines and the Session popover select from the list what they show.
 */
export function useSubagentList(history: SessionHistoryState) {
  const page = useHistoryChild(
    history,
    'subagents',
    () => history.subagents(),
    (expected) => history.releaseSubagents(expected)
  )
  const next = useSyncExternalStore(page.subscribe, () => nextRead(page))
  const [error, setError] = useState<string>()
  const [attempt, setAttempt] = useState(0)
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
  return { list: page as SubagentList, error, retry }
}

/** The Session's subagents, loaded or not, for the Subagents tab's list, which shows them all. */
export function useSessionSubagents(history: SessionHistoryState) {
  const { list, error, retry } = useSubagentList(history)
  const entries = useSyncExternalStore(list.subscribe, list.entries)
  return { entries, error, retry }
}
