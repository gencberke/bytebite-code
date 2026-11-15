import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore, type ReactNode } from 'react'
import type { HistoryPageState } from '@/app/history-page-state'
import { historyEdges, historyWindowIds } from '@/app/history-window'
import type { HistoryWindow } from '@/generated/contracts'
import { HistoryContent, HistoryContinuation, HistoryRange } from '@/components/session-timeline/history-content'
import { historyEntryBounds, traceHistoryLayout, useHistoryLayout } from '@/components/session-view/history-layout'

/** Nested descriptors use the same ordinary scroll and release complete offscreen page ranges. */
export function HistoryCollection<T extends { id: string; position: number }>({
  page,
  first = 'first',
  children
}: {
  page: HistoryPageState<T>
  first?: 'first' | 'latest'
  children(rows: T[]): ReactNode
}) {
  const version = useSyncExternalStore(page.subscribe, page.version)
  const rows = page.entries()
  const [pending, setPending] = useState<'before' | 'after' | 'initial'>()
  const [failure, setFailure] = useState<{ window: HistoryWindow; message: string }>()
  // The loading/error row changes height independently of the page version.
  // Settle its removal before paint too, rather than waiting for ResizeObserver.
  const layoutRevision = useMemo(() => ({ version, pending, failure }), [version, pending, failure])
  const layout = useHistoryLayout(layoutRevision)
  const beginning = useRef<HTMLDivElement>(null),
    end = useRef<HTMLDivElement>(null),
    content = useRef<HTMLSpanElement>(null)
  const running = useRef(false),
    generation = useRef(0),
    following = useRef(first === 'latest')
  const load = useCallback(
    async (window: HistoryWindow) => {
      if (running.current) return
      running.current = true
      const current = generation.current
      setPending(window.kind === 'before' ? 'before' : window.kind === 'after' ? 'after' : 'initial')
      setFailure(undefined)
      try {
        await page.request(window)
      } catch (reason) {
        if (current === generation.current)
          setFailure({
            window,
            message:
              reason instanceof Error
                ? reason.message
                : typeof reason === 'object' && reason !== null && 'message' in reason
                  ? String(reason.message)
                  : String(reason)
          })
      } finally {
        if (current === generation.current) {
          running.current = false
          setPending(undefined)
        }
      }
    },
    [page]
  )
  useEffect(() => {
    generation.current++
    running.current = false
    setFailure(undefined)
    setPending(undefined)
    if (!page.windows().length) void load({ kind: first })
    return () => {
      generation.current++
    }
  }, [page, first, load])
  const edges = historyEdges(page)
  useEffect(() => {
    const root = content.current?.closest<HTMLElement>('[data-slot="history-scroll"]')
    if (!root) return
    let previousTop = root.scrollTop
    const inspect = (direction: number, passive = false) => {
      const viewport = root.getBoundingClientRect()
      if (direction < 0) following.current = false
      const near = (element: HTMLElement | null) =>
        !!element &&
        element.getBoundingClientRect().top >= viewport.top - 120 &&
        element.getBoundingClientRect().top <= viewport.bottom + 120
      const resident = content.current?.querySelectorAll<HTMLElement>('[data-history-entry]') ?? []
      const visible: string[] = []
      for (const marker of resident) {
        if (!page.entry(marker.dataset.historyEntry ?? '')) continue
        const box = historyEntryBounds(marker)
        if (box.bottom > viewport.top && box.top < viewport.bottom) visible.push(marker.dataset.historyEntry!)
      }
      const previousAnchor = page.visibleAnchorId()
      page.setVisibleAnchor(visible[0], passive)
      traceHistoryLayout('collection', {
        top: root.scrollTop,
        direction,
        passive,
        first: rows[0]?.id,
        visible: visible.slice(0, 3),
        previousAnchor,
        anchor: page.visibleAnchorId()
      })
      if (!running.current && !page.refreshing().pending) {
        const keep = historyWindowIds(page, visible, 1)
        if (keep.length < page.entries().length) page.retain(keep)
      }
      if (failure) return
      const { first: older, last: newer } = historyEdges(page)
      // Reaching an intermediate page is not an intent to consume the whole Turn.
      // Resume live following only after the reader reaches the known latest edge.
      if (direction > 0 && first === 'latest' && newer && !newer.hasNewer && content.current) {
        const bottom = historyEntryBounds(content.current).bottom
        following.current = bottom >= viewport.top && bottom <= viewport.bottom + 120
      }
      if (direction < 0 && older?.hasOlder && older.beforeCursor && near(beginning.current))
        void load({ kind: 'before', cursor: older.beforeCursor })
      if (direction > 0 && newer?.hasNewer && newer.afterCursor && near(end.current)) {
        void load({ kind: 'after', cursor: newer.afterCursor })
      }
    }
    const scroll = () => {
      layout?.settle()
      const automatic = layout?.automatic(root.scrollTop) ?? false
      const direction = automatic ? 0 : root.scrollTop - previousTop
      previousTop = root.scrollTop
      inspect(direction, automatic)
    }
    const wheel = (event: WheelEvent) => inspect(event.deltaY)
    root.addEventListener('scroll', scroll, { passive: true })
    root.addEventListener('wheel', wheel, { passive: true })
    inspect(0, true)
    return () => {
      root.removeEventListener('scroll', scroll)
      root.removeEventListener('wheel', wheel)
    }
  }, [page, first, load, failure, version, layout])
  useEffect(() => {
    if (first === 'latest' && layout?.following) following.current = true
    if (first !== 'latest' || !following.current || pending || failure || !edges.last?.hasNewer) return
    void load(edges.last.afterCursor ? { kind: 'after', cursor: edges.last.afterCursor } : { kind: first })
  }, [version, pending, failure, edges.last?.hasNewer, edges.last?.afterCursor, load, first, layout?.following])
  const retry = () => {
    if (failure) void load(failure.window)
  }
  return (
    <HistoryRange ref={content}>
      {edges.first?.hasOlder ? <HistoryContinuation ref={beginning} /> : null}
      {pending === 'before' || failure?.window.kind === 'before' ? (
        <HistoryContent view={{ pending: pending === 'before', error: failure?.message }} onRetry={retry} />
      ) : null}
      {children(rows)}
      {(pending && pending !== 'before') || (failure && failure.window.kind !== 'before') ? (
        <HistoryContent view={{ pending: !!pending, error: failure?.message }} onRetry={retry} />
      ) : null}
      {edges.last?.hasNewer ? <HistoryContinuation ref={end} /> : null}
    </HistoryRange>
  )
}
