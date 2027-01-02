import {
  useCallback,
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
  type ReactNode
} from 'react'
import type { HistoryPageState } from '@/app/history-page-state'
import {
  historyEdges,
  historyGaps,
  historyReachedIds,
  historyRowDisplayed,
  historyWindowIds
} from '@/app/history-window'
import type { HistoryWindow } from '@/generated/contracts'
import { HistoryContent, HistoryContinuation, HistoryRange } from '@/components/session-timeline/history-content'
import { ReplyCoveredContext } from '@/components/session-timeline/use-paced-text'
import { historyEntryBounds, traceHistoryLayout, useHistoryLayout } from '@/components/session-view/history-layout'

/**
 * How long a streamed fragment waits when the window draws no frames: a hidden or covered
 * WebKit window runs no animation frames (GEN-89), and its text still has to arrive.
 */
const FRAGMENT_WAIT_MS = 100
/** Match covered Markdown's checkpoint stride while silencing per-fragment wakeups behind modals. */
const COVERED_ROW_CHECKPOINT_BYTES = 384
const COVERED_ROW_CHECKPOINT_LIMIT = 64 * 1024
const HISTORY_EDGE_REACH = 120

type CoveredTextState = { byteLength: number; complete: boolean }
type CoveredRowSnapshot = { text?: CoveredTextState; output?: CoveredTextState }

function readCoveredTextState(candidate: unknown): CoveredTextState | undefined {
  if (typeof candidate !== 'object' || candidate === null) return undefined
  const value = candidate as { byteLength?: unknown; complete?: unknown }
  if (typeof value.byteLength !== 'string' || typeof value.complete !== 'boolean') return undefined
  const byteLength = Number(value.byteLength)
  return Number.isFinite(byteLength) ? { byteLength, complete: value.complete } : undefined
}

function readCoveredRowSnapshot(row: unknown): CoveredRowSnapshot | undefined {
  if (typeof row !== 'object' || row === null) return undefined
  const item = row as { text?: unknown; work?: { output?: unknown } | null }
  const text = readCoveredTextState(item.text)
  const output = readCoveredTextState(item.work?.output)
  return text || output ? { text, output } : undefined
}

function coveredTextNeedsDelivery(previous: CoveredTextState | undefined, next: CoveredTextState | undefined) {
  if (!next) return false
  if (!previous) return next.byteLength > 0
  if (previous.byteLength === 0 && next.byteLength > 0) return true
  if (previous.complete && !next.complete) return true
  return (
    next.byteLength <= COVERED_ROW_CHECKPOINT_LIMIT &&
    Math.abs(next.byteLength - previous.byteLength) >= COVERED_ROW_CHECKPOINT_BYTES
  )
}

function coveredRowNeedsDelivery(previous: CoveredRowSnapshot | undefined, next: CoveredRowSnapshot | undefined) {
  if (!next) return !previous
  return coveredTextNeedsDelivery(previous?.text, next.text) || coveredTextNeedsDelivery(previous?.output, next.output)
}

/**
 * A row's current value and sequence. Streamed content reaches the row through its own
 * subscription; the collection rendered it from `row`, the value it last saw.
 *
 * Streamed fragments render the row at most once per animation frame, showing the latest
 * value, or after `FRAGMENT_WAIT_MS` when no frame comes. A hidden window draws no frames and
 * slows its timers, so there each fragment renders at once. While a modal covers the
 * transcript, live fragments forward only lease/mount transitions and bounded checkpoints,
 * flushing any remaining tail synchronously on return. Any other change (a completed message,
 * a replaced value) advances the page version and renders at once, taking any waiting
 * fragments with it.
 */
export function useHistoryRow<T extends { id: string; position: number }>(
  page: HistoryPageState<T> | undefined,
  row: T,
  sequence = 0
) {
  const covered = useContext(ReplyCoveredContext)
  const coveredRef = useRef(covered)
  coveredRef.current = covered
  const flushRef = useRef<(() => void) | undefined>(undefined)
  const subscribe = useCallback(
    (listener: () => void) => {
      if (!page) return () => {}
      let frame: number | undefined
      let timer: ReturnType<typeof setTimeout> | undefined
      let dirty = false
      let deliveredCovered = readCoveredRowSnapshot(page.resident(row.id)?.value)
      const cancel = () => {
        if (frame !== undefined) cancelAnimationFrame(frame)
        if (timer !== undefined) clearTimeout(timer)
        frame = timer = undefined
      }
      const render = () => {
        cancel()
        dirty = false
        deliveredCovered = readCoveredRowSnapshot(page.resident(row.id)?.value)
        listener()
      }
      flushRef.current = () => {
        if (dirty) render()
      }
      const unsubscribe = page.subscribeRow(row.id, (streamed) => {
        if (streamed) {
          if (coveredRef.current) {
            const nextCovered = readCoveredRowSnapshot(page.resident(row.id)?.value)
            if (coveredRowNeedsDelivery(deliveredCovered, nextCovered)) {
              render()
              return
            }
            dirty = true
            cancel()
            return
          }
          if (typeof requestAnimationFrame === 'function' && !document.hidden) {
            dirty = true
            frame ??= requestAnimationFrame(render)
            timer ??= setTimeout(render, FRAGMENT_WAIT_MS)
            return
          }
        }
        render()
      })
      return () => {
        flushRef.current = undefined
        unsubscribe()
        cancel()
      }
    },
    [page, row.id]
  )
  useLayoutEffect(() => {
    if (!covered) flushRef.current?.()
  }, [covered])
  const resident = useSyncExternalStore(subscribe, () => page?.resident(row.id))
  return { value: resident?.value ?? row, sequence: resident?.sequence ?? sequence }
}

/** Nested descriptors use the same ordinary scroll and release complete offscreen page ranges. */
export function HistoryCollection<T extends { id: string; position: number }>({
  page,
  first = 'first',
  turnWide = false,
  from,
  children
}: {
  page: HistoryPageState<T>
  first?: 'first' | 'latest'
  /** Requests can have markers in both folded work and the always-visible receipts. */
  turnWide?: boolean
  /** Only the rows from this position on are shown: an edge among those before it is out of view. */
  from?: number
  children(rows: T[]): ReactNode
}) {
  const version = useSyncExternalStore(page.subscribe, page.version)
  // Residency and edges are measured again only when the page's shape changes.
  const shape = page.shape()
  const rows = page.entries()
  // A gap is read where no loading row can stand; its rows simply appear in place.
  const [pending, setPending] = useState<'before' | 'after' | 'initial' | 'gap' | 'live'>()
  const [failed, setFailure] = useState<{ window: HistoryWindow; message: string; belowId?: string; gap: boolean }>()
  // A refresh that replaced the revision expires a failed edge's cursor: its error and
  // Retry go, and the current edges are read as they come into view (GEN-97).
  const failure = failed && page.admits(failed.window) ? failed : undefined
  // The loading/error row changes height independently of the page version.
  // Settle its removal before paint too, rather than waiting for ResizeObserver.
  const layoutRevision = useMemo(() => ({ version, pending, failure }), [version, pending, failure])
  const layout = useHistoryLayout(layoutRevision)
  const keepEntry = layout?.keepEntry
  const releaseEntry = useRef<(() => void) | undefined>(undefined)
  const readingUp = useRef(false)
  const beginning = useRef<HTMLDivElement>(null),
    end = useRef<HTMLDivElement>(null),
    content = useRef<HTMLSpanElement>(null)
  const running = useRef(false),
    generation = useRef(0),
    following = useRef(first === 'latest'),
    // Cursors already read without reader input: a read that adds nothing or fails is not repeated
    // until the reader scrolls (the GEN-159 edge rule, applied to nested edges and gaps).
    readInView = useRef(new Set<string>()),
    // Looks at the rows in view again. A read that settles after its rows were drawn found the
    // look its new shape prompted still reading, and nothing else may prompt another where no
    // layout observes the rows, such as a delegated child's Turns (sixth outside review).
    inspectAgain = useRef<() => void>(undefined)
  const load = useCallback(
    async (window: HistoryWindow, silent?: 'gap' | 'live', below?: HTMLElement) => {
      if (running.current) return
      running.current = true
      if (readingUp.current && below && content.current) releaseEntry.current ??= keepEntry?.(below, content.current)
      const belowId = below?.dataset.historyEntry
      const current = generation.current
      let settled = false
      setPending(silent ?? (window.kind === 'before' ? 'before' : window.kind === 'after' ? 'after' : 'initial'))
      setFailure(undefined)
      try {
        await page.request(window)
        settled = true
      } catch (reason) {
        if (current === generation.current)
          setFailure({
            window,
            belowId,
            gap: silent === 'gap',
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
          // The error has not rendered yet. Inspecting a failed edge here
          // would start another read and clear its Retry in the same batch.
          if (settled) inspectAgain.current?.()
        }
      }
    },
    [page, keepEntry]
  )
  // useHistoryLayout settles both the inserted page and the loading row's removal first.
  useLayoutEffect(() => {
    if (!pending && !running.current) {
      releaseEntry.current?.()
      releaseEntry.current = undefined
    }
  })
  useLayoutEffect(
    () => () => {
      releaseEntry.current?.()
      releaseEntry.current = undefined
      readingUp.current = false
    },
    [page]
  )
  useEffect(() => {
    generation.current++
    running.current = false
    readInView.current.clear()
    setFailure(undefined)
    setPending(undefined)
    if (!page.loaded()) void load({ kind: first })
    return () => {
      generation.current++
    }
  }, [page, first, load])
  const edges = historyEdges(page)
  const hasNewer = edges.last?.hasNewer ?? page.hasNewerThanEmpty()
  useLayoutEffect(() => {
    if (first !== 'latest' || !hasNewer) return
    return layout?.observeNewerEdge((viewport) => {
      // The continuation may still be hidden just after a reader releases following.
      const edge =
        end.current?.getBoundingClientRect().top ?? content.current?.parentElement?.getBoundingClientRect().bottom
      return (
        edge !== undefined && edge >= viewport.top - HISTORY_EDGE_REACH && edge <= viewport.bottom + HISTORY_EDGE_REACH
      )
    })
  }, [first, hasNewer, layout])
  useEffect(() => {
    const root = content.current?.closest<HTMLElement>('[data-slot="history-scroll"], [data-history-scroll]')
    if (!root) return
    let previousTop = root.scrollTop
    const inspect = (direction: number, passive = false) => {
      if (layout?.navigating?.()) return
      // Passive layout cannot move an existing anchor. With no gaps, page
      // edges or releasable rows, a growing reply needs no sibling geometry.
      const complete = page.holdsCompletePage()
      if (passive && page.visibleAnchorId() && complete) return
      const viewport = root.getBoundingClientRect()
      if (direction) readingUp.current = direction < 0
      if (direction < 0) following.current = false
      const near = (element: HTMLElement | null) =>
        !!element &&
        element.getBoundingClientRect().top >= viewport.top - HISTORY_EDGE_REACH &&
        element.getBoundingClientRect().top <= viewport.bottom + HISTORY_EDGE_REACH
      const scope = turnWide ? content.current?.closest('[data-turn-id]') : content.current
      const resident = scope?.querySelectorAll<HTMLElement>('[data-history-entry]') ?? []
      // One complete page has no edge to fetch or range to retire. The conversation already
      // owns following. Only the first visible marker matters for refreshing this collection.
      if (complete && layout) {
        for (const marker of resident) {
          const id = marker.dataset.historyEntry
          if (!id || !page.entry(id)) continue
          const box = historyEntryBounds(marker)
          if (box.bottom > viewport.top && box.top < viewport.bottom) {
            page.setVisibleAnchor(id, passive)
            break
          }
        }
        return
      }
      const visible: string[] = []
      // Rows within the read distance: a page read because it came within reach stays while it does.
      const reach: string[] = []
      // Rows displayed with a marker of their own; the rest are folded under the marker before them.
      const markers = new Map<string, HTMLElement>()
      // Markers that display the rows after them up to another, rather than folding them.
      const through = new Map<string, string>()
      for (const marker of resident) {
        const id = marker.dataset.historyEntry ?? ''
        if (!page.entry(id)) continue
        markers.set(id, marker)
        if (marker.dataset.historyThrough) through.set(id, marker.dataset.historyThrough)
        const box = historyEntryBounds(marker)
        if (box.bottom > viewport.top && box.top < viewport.bottom) visible.push(id)
        if (box.bottom >= viewport.top - HISTORY_EDGE_REACH && box.top <= viewport.bottom + HISTORY_EDGE_REACH)
          reach.push(id)
      }
      const marked = new Set(markers.keys())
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
        const keep = historyWindowIds(page, historyReachedIds(page, reach, marked, through), 1)
        if (keep.length < page.entries().length) page.retain(keep)
      }
      if (failure) return
      const { first: older, last: newer } = historyEdges(page)
      const hasNewer = newer?.hasNewer ?? page.hasNewerThanEmpty()
      // Reaching an intermediate page is not an intent to consume the whole Turn.
      // Resume live following only after the reader reaches the known latest edge.
      if (direction > 0 && first === 'latest' && page.loaded() && !hasNewer && content.current) {
        const bottom = historyEntryBounds(content.current).bottom
        following.current = bottom >= viewport.top && bottom <= viewport.bottom + HISTORY_EDGE_REACH
      }
      const head = markers.get(older?.ids[0] ?? '')
      if (direction < 0 && older?.hasOlder && older.beforeCursor && near(beginning.current))
        void load({ kind: 'before', cursor: older.beforeCursor }, undefined, head)
      if (direction > 0 && newer?.hasNewer && newer.afterCursor && near(end.current)) {
        void load({ kind: 'after', cursor: newer.afterCursor })
      }
      // An edge already in view counts as reached, once per cursor. Edges of a folded run are not in
      // view: its calls load when the run is opened (T3 Code's deferred work), as their rows appear.
      if (direction !== 0) readInView.current.clear()
      const readOnce = (window: HistoryWindow & { cursor: string }, gapBelow?: HTMLElement) => {
        if (running.current || readInView.current.has(window.cursor)) return
        readInView.current.add(window.cursor)
        void load(window, gapBelow ? 'gap' : undefined, gapBelow ?? (window.kind === 'before' ? head : undefined))
      }
      if (
        older?.hasOlder &&
        older.beforeCursor &&
        near(beginning.current) &&
        historyRowDisplayed(page, older.ids[0] ?? '', marked)
      )
        readOnce({ kind: 'before', cursor: older.beforeCursor })
      for (const { earlier, later } of historyGaps(page)) {
        const above = markers.get(earlier.ids.at(-1) ?? ''),
          below = markers.get(later.ids[0] ?? '')
        if (!above || !below) continue
        const top = historyEntryBounds(above).bottom,
          bottom = historyEntryBounds(below).top
        if (bottom < viewport.top - HISTORY_EDGE_REACH || top > viewport.bottom + HISTORY_EDGE_REACH) continue
        // Read from the side the reader sees, so the rows already in view keep their place.
        if (top < viewport.top) readOnce({ kind: 'before', cursor: later.beforeCursor! }, below)
        else readOnce({ kind: 'after', cursor: earlier.afterCursor! }, below)
      }
      if (
        !(first === 'latest' && following.current) &&
        newer?.hasNewer &&
        newer.afterCursor &&
        near(end.current) &&
        marked.has(newer.ids.at(-1) ?? '')
      )
        readOnce({ kind: 'after', cursor: newer.afterCursor })
    }
    const scroll = (event: Event) => {
      layout?.settle(event)
      const top = root.scrollTop
      const automatic = layout?.automatic(top) ?? false
      const direction = automatic ? 0 : top - previousTop
      previousTop = top
      inspect(direction, automatic)
    }
    const wheel = (event: WheelEvent) => inspect(event.deltaY)
    root.addEventListener('scroll', scroll, { passive: true })
    root.addEventListener('wheel', wheel, { passive: true })
    const unobserve = layout?.observe(() => inspect(0, true))
    inspectAgain.current = () => inspect(0, true)
    inspect(0, true)
    return () => {
      inspectAgain.current = undefined
      root.removeEventListener('scroll', scroll)
      root.removeEventListener('wheel', wheel)
      unobserve?.()
    }
  }, [page, first, load, failure, shape, layout, turnWide])
  useEffect(() => {
    if (first !== 'latest') return
    // The conversation's follow state decides: a reader who moved up, even within the near-end
    // zone, is not followed here and no newer page loads on their behalf.
    if (layout) following.current = layout.following()
    if (!following.current || pending || failure || !hasNewer) return
    void load(edges.last?.afterCursor ? { kind: 'after', cursor: edges.last.afterCursor } : { kind: first }, 'live')
  }, [version, pending, failure, hasNewer, edges.last?.afterCursor, load, first, layout])
  // The working line already describes live activity. A temporary loading row or edge marker
  // here would move a pinned viewport twice even when the new tool stays in its folded group.
  const liveEnd = first === 'latest' && (layout?.following() ?? following.current)
  const showPending = pending === 'initial' || pending === 'after'
  const showsOlderEdge = from === undefined || (rows[0]?.position ?? from) >= from
  const retry = () => {
    if (!failure) return
    // Look up the current row again. Its earlier DOM may have folded or been evicted.
    const below = failure.belowId
      ? [...(content.current?.querySelectorAll<HTMLElement>('[data-history-entry]') ?? [])].findLast(
          (row) => row.dataset.historyEntry === failure.belowId
        )
      : undefined
    void load(failure.window, failure.gap ? 'gap' : undefined, below)
  }
  return (
    <HistoryRange ref={content} page={`${shape}:${pending ?? (failure ? 'failed' : '')}`}>
      {edges.first?.hasOlder && showsOlderEdge ? <HistoryContinuation ref={beginning} /> : null}
      {pending === 'before' || failure?.window.kind === 'before' ? (
        <HistoryContent view={{ pending: pending === 'before', error: failure?.message }} onRetry={retry} />
      ) : null}
      {children(rows)}
      {showPending || (failure && failure.window.kind !== 'before') ? (
        <HistoryContent view={{ pending: !!pending, error: failure?.message }} onRetry={retry} />
      ) : null}
      {hasNewer && !liveEnd ? <HistoryContinuation ref={end} /> : null}
    </HistoryRange>
  )
}
