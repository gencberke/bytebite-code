import { childIndex, currentChild } from './subagent-index'
import { useCallback, useEffect, useMemo, useState, useSyncExternalStore } from 'react'
import type { HistoryPageState } from '@/app/history-page-state'
import type { SessionHistoryState } from '@/app/session-history-state'
import { missingChildDetail } from '@/components/session-timeline/child-work-wording'
import type { HistoryItem } from '@/generated/contracts'
import { useHistoryChild } from './use-history-child'

/** The Session's subagents as a store: a reader subscribes to only the part it shows. */
export type SubagentList = Pick<HistoryPageState<HistoryItem>, 'subscribe' | 'entries' | 'entry'>

/** The next page the list reads, as a key that changes only when that read does. */
function nextRead(page: HistoryPageState<HistoryItem>) {
  if (!page.loaded()) return 'latest'
  if (page.tailReadLimitReached()) return undefined
  const [edge] = page.windows()
  if (!edge) return undefined
  if (edge.window.kind !== 'after' && edge.hasOlder && edge.beforeCursor) return `before:${edge.beforeCursor}`
  if (edge.window.kind !== 'before' && edge.hasNewer && edge.afterCursor) return `after:${edge.afterCursor}`
  return undefined
}

/** Reads a page of subagents to its cap, from its latest on, without rendering on its changes. */
function useWholeRead(history: SessionHistoryState, page: HistoryPageState<HistoryItem>, enabled = true) {
  const next = useSyncExternalStore(page.subscribe, () => (enabled ? nextRead(page) : undefined))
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
  const retry = useCallback(() => {
    setError(undefined)
    setAttempt((value) => value + 1)
  }, [])
  // The inspector has no Retry action while the first list is unavailable.
  // Resume that unfinished window once. Completed lists have no next read.
  useEffect(() => history.onReconnect(retry), [history, retry])
  // Another reader of the same page can finish what failed here.
  return { error: next ? error : undefined, retry, reading: !!next }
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
  return { list: page as SubagentList, ...useWholeRead(history, page) }
}

/**
 * The subagents a Turn launched, read whole rather than page by page in view: a folded group counts
 * them all. `launched` is false for a Turn that launched none, which reads nothing.
 */
export function useTurnLaunches(history: SessionHistoryState, turnId: string, launched: boolean) {
  const page = useHistoryChild(
    history,
    `launches:${turnId}`,
    () => history.items(turnId, 'launches'),
    (expected) => history.releaseItems(turnId, 'launches', expected)
  )
  const read = useWholeRead(history, page, launched)
  return { launches: useSyncExternalStore(page.subscribe, page.entries), ...read }
}

/** A detail observes only its child. Returning to the list reads the latest snapshot. */
export function useSessionSubagents(history: SessionHistoryState, selectedId?: string) {
  const { list, error, retry, reading } = useSubagentList(history)
  const value = useSyncExternalStore(list.subscribe, () => {
    const index = childIndex(list.entries())
    if (!selectedId) return index.current
    const item = list.entry(selectedId)
    return item && currentChild(item, index.latestBySession)
  })
  // Read a child absent from the shared list on its own lease, even while the
  // list is still loading. A later list page can supply it and cancel this read.
  const missing = !value ? selectedId : undefined
  const detail = useHistoryChild(
    history,
    'subagent-detail',
    () => history.subagents('detail'),
    (expected) => history.releaseSubagents(expected, 'detail')
  )
  const child = useSyncExternalStore(detail.subscribe, () => (missing ? detail.entry(missing) : undefined))
  const resolved = useSyncExternalStore(list.subscribe, () =>
    child ? currentChild(child, childIndex(list.entries()).latestBySession) : undefined
  )
  const target = useMemo(() => (missing ? { id: missing, page: detail } : undefined), [missing, detail])
  const [failure, setFailure] = useState<{ target: NonNullable<typeof target>; message: string }>()
  const [attempt, setAttempt] = useState(0)
  useEffect(() => {
    if (!target) return
    const { id, page } = target
    const controller = new AbortController()
    void page.replaceAround(id, controller.signal).then(
      (found) => {
        if (controller.signal.aborted) return
        if (found) page.retain([id])
        else setFailure({ target, message: missingChildDetail })
      },
      (reason: unknown) => {
        if (controller.signal.aborted) return
        const message =
          typeof reason === 'object' && reason && 'message' in reason ? String(reason.message) : String(reason)
        setFailure({ target, message })
      }
    )
    return () => {
      controller.abort()
      page.clear()
    }
  }, [target, attempt])
  const entries = useMemo(() => {
    const current = target ? resolved : value
    return !current ? [] : Array.isArray(current) ? current : [current]
  }, [target, resolved, value])
  if (target) {
    const detailError = !child && failure?.target === target ? failure.message : undefined
    return {
      entries,
      pending: !child && !detailError,
      error: detailError,
      retry: () => {
        setFailure(undefined)
        setAttempt((previous) => previous + 1)
      }
    }
  }
  return { entries, pending: reading && !error && !entries.length, error, retry }
}
