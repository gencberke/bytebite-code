import { useCallback, useEffect, useState, useSyncExternalStore } from 'react'
import type { HistoryPageState } from '@/app/history-page-state'
import type { SessionHistoryState } from '@/app/session-history-state'
import { historyEdges } from '@/app/history-window'
import { missingChildDetail } from '@/components/session-timeline/child-work-wording'
import type { HistoryItem } from '@/generated/contracts'
import { useHistoryChild } from './use-history-child'

/** The Session's subagents as a store: a reader subscribes to only the part it shows. */
export type SubagentList = Pick<HistoryPageState<HistoryItem>, 'subscribe' | 'entries' | 'entry'>

/** The next page the list reads, as a key that changes only when that read does. */
function nextRead(page: HistoryPageState<HistoryItem>) {
  if (page.tailFull()) return undefined
  // Walk on from the newest window and back from the oldest, as a history collection does.
  const { first, last } = historyEdges(page)
  const newer = last?.hasNewer ? last.afterCursor : null
  const older = first?.hasOlder ? first.beforeCursor : null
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
  return { list: page as SubagentList, error, retry, reading: !!next }
}

/** A detail observes only its child. Returning to the list reads the latest snapshot. */
export function useSessionSubagents(history: SessionHistoryState, selectedId?: string) {
  const { list, error, retry, reading } = useSubagentList(history)
  const value = useSyncExternalStore(list.subscribe, () => (selectedId ? list.entry(selectedId) : list.entries()))
  // A timeline link may point outside the list. Keep that one row on its own
  // lease so opening it never displaces a current child or changes the counts.
  const missing = !value && !reading ? selectedId : undefined
  const detail = useHistoryChild(
    history,
    'subagent-detail',
    () => history.subagents('detail'),
    (expected) => history.releaseSubagents(expected, 'detail')
  )
  const child = useSyncExternalStore(detail.subscribe, () => (missing ? detail.entry(missing) : undefined))
  const [failure, setFailure] = useState<{ id: string; message: string }>()
  const [attempt, setAttempt] = useState(0)
  useEffect(() => {
    if (!missing) return
    const controller = new AbortController()
    void detail.replaceAround(missing, controller.signal).then(
      (found) => {
        if (controller.signal.aborted) return
        if (found) detail.retain([missing])
        else setFailure({ id: missing, message: missingChildDetail })
      },
      (reason: unknown) => {
        if (controller.signal.aborted) return
        const message =
          typeof reason === 'object' && reason && 'message' in reason ? String(reason.message) : String(reason)
        setFailure({ id: missing, message })
      }
    )
    return () => {
      controller.abort()
      detail.clear()
    }
  }, [detail, missing, attempt])
  if (missing)
    return {
      entries: child ? [child] : [],
      pending: !child && failure?.id !== missing,
      error: !child && failure?.id === missing ? failure.message : undefined,
      retry: () => {
        setFailure(undefined)
        setAttempt((previous) => previous + 1)
      }
    }
  return { entries: !value ? [] : Array.isArray(value) ? value : [value], pending: !value && !error, error, retry }
}
