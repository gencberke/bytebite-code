import type { ReadingPosition } from '@/lib/reading-position'
import {
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type WheelEvent,
  type ReactNode
} from 'react'
import { FindSelection, useFindHighlight } from '@/components/session-search/find-highlight'
import type { FindMatch, FindNavigation } from '@/lib/find-navigation'
import { HistoryScrollbar, historyProgress, updateHistoryScrollbar } from './history-scrollbar'
import { useHistoryOpening } from './use-history-opening'
import { motionReduced } from '@/lib/motion-preference'
import { HistoryContent } from '@/components/session-timeline/history-content'
import { TurnNavigator, useReadingTurn, type TurnNavigatorView } from './turn-navigator'
import { JumpToLatest } from './jump-to-latest'
import { HistoryEdge, type HistoryEdgeView } from './history-edge'
import { HistoryLayout, historyEntryBounds, traceHistoryLayout } from './history-layout'

const FOLLOW_THRESHOLD = 48
/** The loaded top edge counts as reached within this distance of the scroll top. */
const EDGE_THRESHOLD = 8
/** The space between the transcript's end and the composer's top edge. */
const END_GAP = 40
export type HistoryViewport = {
  visibleIds: string[]
  anchorId?: string
  anchorItemId?: string
  anchorEntryId?: string
  following: boolean
}
/** One explicit navigation from the open inspector. Completing it closes or updates that inspector. */
export type TaskNavigation = {
  id: string
  turnId: string
  itemId: string
  finish(disclosure?: HTMLButtonElement): void
}
export type TurnDestination = {
  position: number
  turnId?: string
  progress?: number
  finish(row?: HTMLElement): void
}
type HistoryNavigation = HistoryEdgeView & {
  task?: TaskNavigation | TurnDestination | FindNavigation
  readyTurnId?: string
  cancelFind?(): void
  navigator?: TurnNavigatorView & { cancel(): void; failed: boolean }
  hasNewer?: boolean
  newerLoading?: boolean
  newerError?: string
  onLoadNewer?(): void
  /** Reads the preceding Turn when the loaded top edge is already in view, without reader input. */
  onLoadInView?(): void
  /** Reads the latest page; resolves whether it was installed. */
  onLatest?(): Promise<boolean>
  onViewport?(view: HistoryViewport): void
}
type SessionViewProps = {
  readingPositions?: Map<string, ReadingPosition>
  sessionId?: string
  findBar?: ReactNode
  match?: FindMatch
  timeline: ReactNode
  dock?: ReactNode
  composer: ReactNode
  history?: HistoryNavigation
  /** Changes on each of the user's sends; the view then returns to the latest Turn. */
  latestRequest?: number
}
type Anchor = ReadingPosition & { block?: { node: Element; offset: number } }

function scrollGeometry(element: HTMLElement) {
  const height = element.scrollHeight
  const client = element.clientHeight
  return { height, client, maximum: Math.max(0, height - client), top: element.scrollTop }
}

/** How far the saved anchor is from its place in the viewport; absent when its Turn is not mounted. */
function anchorDrift(element: HTMLElement, saved: Anchor) {
  if (saved.block && element.contains(saved.block.node)) {
    const box = saved.block.node.getBoundingClientRect()
    if (box.height > 0) return box.top - element.getBoundingClientRect().top - saved.block.offset
  }
  const turn = [...element.querySelectorAll<HTMLElement>('[data-turn-id]')].find(
    (row) => row.dataset.turnId === saved.turnId && row.dataset.sessionId === saved.sessionId
  )
  if (!turn) return undefined
  const item = saved.itemId
    ? [...turn.querySelectorAll<HTMLElement>('[data-item-id]')].find((row) => row.dataset.itemId === saved.itemId)
    : undefined
  const entry = saved.entryId
    ? [...turn.querySelectorAll<HTMLElement>('[data-history-entry]')].find(
        (row) => row.dataset.historyEntry === saved.entryId
      )
    : undefined
  const entryBox = entry ? historyEntryBounds(entry) : undefined
  return (
    (entryBox ?? (item ?? turn).getBoundingClientRect()).top -
    element.getBoundingClientRect().top -
    (entryBox ? saved.entryOffset! : item ? saved.offset : saved.turnOffset)
  )
}

/** Shared conversation scroll: live following and stable anchors are independent of page residency. */
export function SessionView({
  readingPositions,
  sessionId,
  timeline,
  dock,
  composer,
  history,
  latestRequest,
  findBar,
  match
}: SessionViewProps) {
  const scrollId = useId()
  const track = useRef<HTMLDivElement>(null)
  const scroller = useRef<HTMLDivElement>(null)
  const content = useRef<HTMLDivElement>(null)
  const bottom = useRef<HTMLDivElement>(null)
  const initial = useRef(sessionId ? readingPositions?.get(sessionId) : undefined)
  const restoredThrough = useRef<string | undefined>(undefined)
  const following = useRef(!initial.current)
  const previousTop = useRef(0)
  const previousGeometry = useRef({ height: 0, client: 0 })
  const automaticTop = useRef<number | undefined>(undefined)
  const anchor = useRef<Anchor | undefined>(initial.current)
  const insertion = useRef<{ entry: HTMLElement; range: HTMLElement; page?: string; offset: number } | undefined>(
    undefined
  )
  /**
   * The Jump to latest whose read is in flight. A scroll or wheel of the reader's ends it, so
   * its read no longer moves the view; until then the viewport reports the intent to follow.
   */
  const jump = useRef<object | undefined>(undefined)
  const lastViewport = useRef<HistoryViewport | undefined>(undefined)
  const latestHistory = useRef(history)
  latestHistory.current = history
  // Several short Turns can share one clamped scroll position. Keep the chosen
  // mark until the reader moves or its Turn leaves the viewport.
  const chosen = useRef<string | undefined>(undefined)
  const { reading, track: trackTurn } = useReadingTurn()
  const navigator = history?.navigator
  // One Turn leaves nowhere to go, so its lone mark would only crowd the text.
  const marks = navigator && navigator.last > 0 ? navigator : undefined
  const paged = navigator && navigator.last >= 3
  const [awayFromEnd, setAwayFromEnd] = useState(false)
  const [dockClearsFade, setDockClearsFade] = useState(false)
  // Nested collections look at their own edges again whenever the layout settles.
  const layoutListeners = useRef(new Set<() => void>())
  const newerEdges = useRef(new Set<(viewport: DOMRect) => boolean>())

  const rememberAnchor = useCallback(() => {
    const element = scroller.current
    if (!element) return
    const top = element.getBoundingClientRect().top
    const turns = [...element.querySelectorAll<HTMLElement>('[data-turn-id]')]
    const turn = turns.find((row) => row.getBoundingClientRect().bottom > top)
    if (!turn?.dataset.turnId) return
    const row = [
      ...turn.querySelectorAll<HTMLElement>('[data-item-id], [data-request-id], [data-question-receipt]')
    ].find((row) => {
      const box = row.getBoundingClientRect()
      return box.height > 0 && box.bottom > top
    })
    const itemId = row?.dataset.itemId
    const entries = [...(row?.querySelectorAll<HTMLElement>('[data-history-entry]') ?? [])]
    // In a receipt, prefer the answer or selected label at the reading position
    // over its enclosing receipt marker. Keep the receipt itself as the fallback.
    let entry = itemId ? undefined : (row?.closest<HTMLElement>('[data-history-entry]') ?? undefined)
    for (const candidate of entries) {
      const box = historyEntryBounds(candidate)
      if (box.bottom <= top || box.height <= 0) continue
      if (itemId || !entry || box.top <= top) entry = candidate
      if (itemId || box.top > top) break
    }
    const offset = (row ?? turn).getBoundingClientRect().top - top
    // A fence can grow above the reader without moving the message itself.
    let block: Anchor['block']
    if (row && itemId && offset < 0) {
      const blocks = row.querySelector('[data-slot="chat-markdown"]')?.children
      // Markdown blocks are stacked. Avoid measuring every paragraph on each scroll.
      let start = 0
      let end = blocks?.length ?? 0
      while (blocks && start < end) {
        const middle = (start + end) >>> 1
        const node = blocks[middle]!
        const box = node.getBoundingClientRect()
        if (box.height > 0 && box.bottom > top) {
          block = { node, offset: box.top - top }
          end = middle
        } else start = middle + 1
      }
    }
    anchor.current = {
      block,
      sessionId: turn.dataset.sessionId,
      inherited: turn.dataset.inherited === 'true',
      turnId: turn.dataset.turnId,
      itemId,
      entryId: entry?.dataset.historyEntry,
      entryOffset: entry ? historyEntryBounds(entry).top - top : undefined,
      offset,
      turnOffset: turn.getBoundingClientRect().top - top
    }
  }, [])
  const keepEntry = useCallback((entry: HTMLElement, range: HTMLElement) => {
    const element = scroller.current
    if (!element || jump.current || latestHistory.current?.task || insertion.current) return
    const viewport = element.getBoundingClientRect()
    const box = historyEntryBounds(entry)
    if (box.height <= 0 || box.top < viewport.top || box.top >= viewport.bottom) return
    // An expanded run's first call can share its id with the group header.
    const saved = { entry, range, page: range.dataset.historyPage, offset: box.top - viewport.top }
    insertion.current = saved
    return () => {
      if (insertion.current === saved) insertion.current = undefined
    }
  }, [])
  const restoreAnchor = useCallback(() => {
    const element = scroller.current,
      saved = anchor.current
    if (!element || following.current) return
    const held = insertion.current
    // Only this collection's page and edge commits get the insertion anchor.
    // A resize elsewhere (for example a message growing) keeps the reader at the top row.
    if (held && held.entry.isConnected && !jump.current && held.page !== held.range.dataset.historyPage) {
      held.page = held.range.dataset.historyPage
      const box = historyEntryBounds(held.entry)
      if (box.height > 0) {
        const delta = box.top - element.getBoundingClientRect().top - held.offset
        if (Math.abs(delta) > 0.5) {
          element.scrollTop += delta
          previousTop.current = automaticTop.current = element.scrollTop
          // Once the read settles, normal top-edge anchoring continues at the new position.
          rememberAnchor()
        }
        return
      }
    }
    if (!saved) return
    const delta = anchorDrift(element, saved)
    if (delta === undefined) return
    if (!held && Math.abs(delta) <= 0.5) return
    const previous = element.scrollTop
    traceHistoryLayout('restore', { top: previous, previousTop: previousTop.current, delta, anchor: saved })
    if (Math.abs(delta) > 0.5) element.scrollTop += delta
    if (element.scrollTop !== previous) {
      previousTop.current = element.scrollTop
      automaticTop.current = element.scrollTop
    }
    // A reopened tab can have too few Turns below its saved message to reach
    // the saved offset. Extend only that edge, once per advancing page.
    const history = latestHistory.current
    if (
      saved === initial.current &&
      previous + delta > element.scrollTop + 1 &&
      element.style.paddingBottom &&
      history?.hasNewer &&
      !history.loading &&
      !history.newerLoading &&
      !history.newerError &&
      !jump.current
    ) {
      const last = history.navigator?.entries.at(-1)?.id
      if (last && last !== restoredThrough.current) {
        restoredThrough.current = last
        history.onLoadNewer?.()
      }
    }
    if (held && held.entry.isConnected && !jump.current) {
      const box = historyEntryBounds(held.entry)
      const viewport = element.getBoundingClientRect()
      if (box.height <= 0 || box.top < viewport.top || box.top >= viewport.bottom) insertion.current = undefined
      else held.offset = box.top - viewport.top
    }
  }, [rememberAnchor])
  const reportViewport = useCallback(
    (moving = false) => {
      const onViewport = latestHistory.current?.onViewport
      const element = scroller.current
      if (!element || !onViewport || latestHistory.current?.task) return
      const viewport = element.getBoundingClientRect()
      const turns = element.querySelectorAll<HTMLElement>('[data-turn-id]:not([data-inherited="true"])')
      const visibleIds: string[] = []
      const nav = latestHistory.current?.navigator
      let first = 0
      let end: number | undefined
      let readingId: string | undefined
      // Turns are stacked in document order. When following the end, the upper edge
      // is often inside the newest Turn; no earlier Turn can then be visible.
      for (let index = turns.length - 1; index >= 0; index--) {
        const row = turns[index]!
        const box = row.getBoundingClientRect()
        if (box.bottom > viewport.top && box.top < viewport.bottom) {
          if (track.current && nav && box.height > 0) {
            const position = nav.entries.find((turn) => turn.id === row.dataset.turnId)?.position
            if (position !== undefined) {
              first = position + Math.max(0, (viewport.top - box.top) / box.height)
              end ??= position + Math.min(1, (viewport.bottom - box.top) / box.height)
            }
          }
          visibleIds.push(row.dataset.turnId!)
          if (!readingId && box.top <= viewport.top + viewport.height / 4) readingId = row.dataset.turnId
        }
        if (box.height > 0 && box.top <= viewport.top) break
      }
      if (track.current && nav && end !== undefined) {
        const { top, maximum } = scrollGeometry(element)
        const atEnd = !latestHistory.current?.hasNewer && maximum - top <= 1
        const atStart = !latestHistory.current?.hasOlder && top <= 1
        updateHistoryScrollbar(
          track.current,
          atEnd ? 1 : atStart ? 0 : historyProgress(nav.last + 1, first, end),
          maximum > 0
        )
      }
      visibleIds.reverse()
      const follows = following.current || !!jump.current
      if (follows || (chosen.current && !visibleIds.includes(chosen.current))) chosen.current = undefined
      if (nav && !jump.current) {
        // A previously highlighted Turn may already have left the resident page.
        // Keep its absolute position until the new reading line resolves.
        const id = chosen.current ?? readingId ?? visibleIds[0]
        const position = following.current ? nav.last : nav.entries.find((turn) => turn.id === id)?.position
        if (position !== undefined) trackTurn(position, moving ? 'scroll' : chosen.current ? 'jump' : 'layout')
      }
      const saved =
        !follows && !anchor.current?.inherited && anchor.current?.turnId === visibleIds[0] ? anchor.current : undefined
      const next: HistoryViewport = {
        visibleIds,
        anchorId: visibleIds[0],
        anchorItemId: saved?.itemId,
        anchorEntryId: saved?.entryId,
        following: follows
      }
      if (sessionId && readingPositions) {
        const reading = anchor.current?.inherited ? anchor.current : saved
        if (follows && visibleIds.length) readingPositions.delete(sessionId)
        else if (!follows && reading) {
          const { block: _block, ...position } = reading
          if (position.inherited) position.forkStart = turns[0]?.dataset.turnId
          readingPositions.set(sessionId, position)
        }
      }
      const previous = lastViewport.current
      if (
        previous &&
        previous.following === next.following &&
        previous.anchorId === next.anchorId &&
        previous.anchorItemId === next.anchorItemId &&
        previous.anchorEntryId === next.anchorEntryId &&
        previous.visibleIds.length === next.visibleIds.length &&
        previous.visibleIds.every((id, index) => id === next.visibleIds[index])
      )
        return
      lastViewport.current = next
      onViewport(next)
    },
    [sessionId, readingPositions, trackTurn]
  )
  const loadOlder = useCallback(() => {
    const history = latestHistory.current
    if (!history?.hasOlder || history.loading) return
    rememberAnchor()
    following.current = false
    setAwayFromEnd(true)
    history.onLoad()
  }, [rememberAnchor])
  // With nothing above to scroll to (short content, or the reader resting at the top after
  // layout), the edge rule applies by itself: one Turn per settled layout until the view overflows.
  const loadOlderInView = useCallback(() => {
    const element = scroller.current,
      history = latestHistory.current
    if (!element || history?.task || !history?.onLoadInView || !history.hasOlder || history.loading || history.error)
      return
    if (element.scrollTop > EDGE_THRESHOLD) return
    if (!following.current && (!initial.current || anchor.current !== initial.current)) rememberAnchor()
    history.onLoadInView()
  }, [rememberAnchor])
  const recordGeometryClamp = useCallback(({ top, maximum, height, client }: ReturnType<typeof scrollGeometry>) => {
    const changed = previousGeometry.current.height !== height || previousGeometry.current.client !== client
    if (!changed || previousTop.current <= maximum || Math.abs(top - maximum) > 0.5) return false
    // Collapsing content can clamp scrollTop before the next layout callback.
    // Preserve reader intent and mark that movement before child residency reads.
    previousTop.current = top
    automaticTop.current = top
    traceHistoryLayout('clamp', { top, maximum })
    return true
  }, [])
  const acceptScroll = useCallback(
    (geometry: ReturnType<typeof scrollGeometry>, beforeEvent = false) => {
      if (recordGeometryClamp(geometry)) return
      const history = latestHistory.current
      const { maximum, height, client } = geometry
      let top = geometry.top
      const upward = top < previousTop.current
      const downward = top > previousTop.current
      traceHistoryLayout('scroll', {
        top,
        previousTop: previousTop.current,
        automatic: automaticTop.current,
        following: following.current,
        anchor: anchor.current
      })
      // Anchor restoration already records its offset, independently of follow.
      if (!upward && !downward) return
      const held = insertion.current
      const resized = previousGeometry.current.height !== height || previousGeometry.current.client !== client
      if (!following.current && anchor.current && !held && (beforeEvent || resized)) {
        // A page can land between native movement and its scroll event. The anchor's
        // displacement in content coordinates excludes the reader's own movement.
        const element = scroller.current!
        const drift = anchorDrift(element, anchor.current)
        const shift = drift === undefined ? 0 : drift + top - previousTop.current
        // WebKit can clamp at an intermediate shorter layout while opening
        // a tab or replacing a page. Input clears automaticTop before scrolling.
        const restoring = anchor.current === initial.current && automaticTop.current === previousTop.current
        if (upward && (shift < -0.5 || (restoring && resized))) {
          previousTop.current = automaticTop.current = top
          traceHistoryLayout('clamp', { top, maximum })
          return
        }
        if (Math.abs(shift) > 0.5) {
          element.scrollTop += shift
          top = element.scrollTop
        }
      }
      chosen.current = undefined
      if (held) {
        held.offset += previousTop.current - top
        if (downward || held.offset >= geometry.client) insertion.current = undefined
      }
      jump.current = undefined
      // The reader's own movement (keys, scrollbar) ends a Turn Navigator jump still reading, as
      // the wheel does; an inspector's task navigation is not the reader's to cancel this way.
      if (history?.task && 'position' in history.task) history.navigator?.cancel()
      history?.cancelFind?.()
      automaticTop.current = top === geometry.top ? undefined : top
      previousTop.current = top
      const distance = maximum - top
      // Moving up releases following immediately. Moving down can resume it only at the
      // conversation end; an in-view continuation still has pages for the reader to browse.
      const atEnd = !upward && distance <= 1
      if (!atEnd) following.current = false
      else if (!following.current && !history?.hasNewer) {
        const viewport = scroller.current!.getBoundingClientRect()
        following.current = ![...newerEdges.current].some((inView) => inView(viewport))
      }
      // The near-end zone stays quiet: Jump to latest appears once the reader is clearly away.
      setAwayFromEnd(distance > FOLLOW_THRESHOLD)
      if (!following.current) rememberAnchor()
      reportViewport(true)
      // Start the next bounded read before a moving reader hits the resident edge.
      // Passive layout still uses the strict top-edge rule.
      const ahead = Math.max(EDGE_THRESHOLD, Math.min(240, geometry.client * 0.4))
      if (upward && top <= ahead && !history?.error) loadOlder()
      if (downward && distance <= ahead && !history?.newerError) history?.onLoadNewer?.()
    },
    [rememberAnchor, reportViewport, loadOlder, recordGeometryClamp]
  )
  const onScroll = useCallback(() => {
    const element = scroller.current
    if (!element || automaticTop.current === element.scrollTop) return
    acceptScroll(scrollGeometry(element))
  }, [acceptScroll])
  const scrollToEnd = useCallback(
    (element: HTMLElement, geometry: ReturnType<typeof scrollGeometry>, smooth = false) => {
      const { top, maximum, height, client } = geometry
      // Several nested rows can settle in the same commit. Leave an already pinned viewport alone.
      if (!smooth && Math.abs(top - maximum) <= 0.5) return
      traceHistoryLayout('follow', { top, previousTop: previousTop.current, height, client })
      const animate = smooth && !motionReduced()
      element.scrollTo({ top: height, behavior: animate ? 'smooth' : 'auto' })
      if (!animate && element.scrollTop !== top) {
        previousTop.current = element.scrollTop
        automaticTop.current = element.scrollTop
      }
    },
    []
  )
  /** Jump to latest: read the latest Turns when they are not loaded, then follow the end. */
  const jumpToLatest = useCallback(() => {
    latestHistory.current?.navigator?.cancel()
    insertion.current = undefined
    const follow = (smooth: boolean) => {
      following.current = true
      anchor.current = undefined
      trackTurn(undefined, 'jump')
      setAwayFromEnd(false)
      const element = scroller.current
      if (element) scrollToEnd(element, scrollGeometry(element), smooth)
    }
    const latest = latestHistory.current
    if (!latest?.onLatest) return follow(true)
    // The view stays where it is while the latest Turns are read. Only a read that installed
    // them, with no scroll or wheel of the reader's since, moves it; anything else moves nothing.
    const ticket = {}
    jump.current = ticket
    void latest.onLatest().then((installed) => {
      if (jump.current !== ticket) return
      jump.current = undefined
      if (installed) follow(false)
      else reportViewport()
    })
  }, [scrollToEnd, reportViewport, trackTurn])
  // A send of the user's own returns the view to the latest Turn; a view already following
  // the loaded end shows the new Turn by following it.
  const handledRequest = useRef(latestRequest)
  useEffect(() => {
    if (latestRequest === handledRequest.current) return
    handledRequest.current = latestRequest
    if (latestHistory.current?.task && 'position' in latestHistory.current.task)
      latestHistory.current.navigator?.cancel()
    const task = latestHistory.current?.task
    if ((task && 'occurrence' in task) || !following.current || awayFromEnd || latestHistory.current?.hasNewer)
      jumpToLatest()
  }, [latestRequest, awayFromEnd, jumpToLatest])
  // All nested collections receive the same scroll event. Settle the shared anchor once,
  // before the first one reads it. Content and resize notifications always settle independently.
  const settledScrolls = useRef(new WeakSet<Event>())
  const settleLayout = useCallback(
    (scroll?: Event) => {
      if (scroll) {
        if (settledScrolls.current.has(scroll)) return
        settledScrolls.current.add(scroll)
      }
      const element = scroller.current
      if (!element || latestHistory.current?.task) return
      const geometry = scrollGeometry(element)
      const { top, height, client, maximum } = geometry
      recordGeometryClamp(geometry)
      const unchangedGeometry = previousGeometry.current.height === height && previousGeometry.current.client === client
      // During hydration WebKit can clamp at an intermediate, shorter layout
      // and grow again before this callback. A still-pinned reader has no input
      // to accept in that case. Wheel, keys and pointer presses release the pin.
      const pinned = following.current && automaticTop.current === previousTop.current
      if (top !== previousTop.current && automaticTop.current !== top && (!pinned || unchangedGeometry))
        acceptScroll(geometry, true)
      const overflowed = previousGeometry.current.height - previousGeometry.current.client > 0.5
      if (following.current) scrollToEnd(element, geometry)
      else if (overflowed && maximum <= 0.5 && !latestHistory.current?.loading && !latestHistory.current?.hasNewer) {
        // The whole conversation came to fit without the reader moving (the dock shrank, the window
        // grew): their view is at the latest edge again, so what arrives next is shown (T3 Code's
        // re-arm at the end). A reader reading older Turns has a read under way and stays.
        following.current = true
        anchor.current = undefined
        setAwayFromEnd(false)
      } else {
        restoreAnchor()
        // Content growing below a reader who left from the near-end zone carries them away from it.
        setAwayFromEnd(maximum - element.scrollTop > FOLLOW_THRESHOLD)
      }
      previousGeometry.current = { height, client }
    },
    [acceptScroll, restoreAnchor, scrollToEnd, recordGeometryClamp]
  )
  useHistoryOpening(content, !!navigator?.entries.length, settleLayout)
  // A new value when the reader returns to the end (or jumps there) lets nested collections
  // resume following; the follow state itself is read from `following` when they use it.
  const layout = useMemo(
    () => ({
      settle: settleLayout,
      keepEntry,
      automatic: (top: number) => automaticTop.current === top,
      // Read when used, so nested collections never act on a follow state the reader has left.
      following: () => following.current && !latestHistory.current?.task,
      observeNewerEdge(inView: (viewport: DOMRect) => boolean) {
        newerEdges.current.add(inView)
        return () => {
          newerEdges.current.delete(inView)
        }
      },
      navigating: () => !!latestHistory.current?.task,
      observe(listener: () => void) {
        layoutListeners.current.add(listener)
        return () => {
          layoutListeners.current.delete(listener)
        }
      }
    }),
    [settleLayout, keepEntry, awayFromEnd]
  )
  const centerMatch = useCallback(
    (range: Range) => {
      const element = scroller.current
      if (!element) return
      following.current = false
      jump.current = undefined
      chosen.current = undefined
      insertion.current = undefined
      const box = range.getBoundingClientRect()
      const viewport = element.getBoundingClientRect()
      element.scrollTop +=
        box.top - viewport.top - (element.clientHeight - Math.min(box.height, element.clientHeight)) / 2
      previousTop.current = automaticTop.current = element.scrollTop
      rememberAnchor()
      setAwayFromEnd(scrollGeometry(element).maximum - element.scrollTop > FOLLOW_THRESHOLD)
    },
    [rememberAnchor]
  )
  useFindHighlight(
    scroller,
    match,
    history?.readyTurnId && history.task && 'occurrence' in history.task ? history.task : undefined,
    centerMatch
  )
  useLayoutEffect(() => {
    const element = scroller.current
    const task = history?.task
    if (!element || !task || 'occurrence' in task) return
    insertion.current = undefined
    if (!history.readyTurnId) return
    const row =
      'itemId' in task
        ? element.querySelector<HTMLElement>(`[data-background-task-id="${CSS.escape(task.id)}"]`)
        : element.querySelector<HTMLElement>(`[data-turn-id="${CSS.escape(history.readyTurnId)}"]`)
    const disclosure = row?.querySelector<HTMLButtonElement>('button[aria-expanded]')
    if (row && (!('itemId' in task) || disclosure)) {
      // One instant move gives the target ownership of the viewport before another streamed row arrives.
      following.current = false
      chosen.current = 'position' in task ? history.readyTurnId : undefined
      jump.current = undefined
      if ('itemId' in task) row.scrollIntoView({ block: 'center', behavior: 'instant' })
      else {
        const box = row.getBoundingClientRect()
        const inset = parseFloat(getComputedStyle(element).paddingTop) || 0
        const p = task.progress
        const fraction =
          p !== undefined && history.navigator
            ? Math.min(1, Math.max(0, p * (history.navigator.last + 1) - task.position))
            : 0
        const offset = p === undefined ? -inset : fraction * box.height - p * element.clientHeight
        element.scrollTop = p === 0 ? 0 : element.scrollTop + box.top - element.getBoundingClientRect().top + offset
      }
      previousTop.current = automaticTop.current = element.scrollTop
      const distance = scrollGeometry(element).maximum - element.scrollTop
      if ('position' in task && task.position === history.navigator?.last && distance <= 1) {
        following.current = true
        anchor.current = undefined
      } else rememberAnchor()
      setAwayFromEnd(distance > FOLLOW_THRESHOLD)
    }
    if ('itemId' in task) task.finish(disclosure ?? undefined)
    else task.finish(row ?? undefined)
  }, [history?.task, history?.readyTurnId, rememberAnchor])
  useLayoutEffect(() => {
    settleLayout()
    reportViewport()
    loadOlderInView()
  }, [timeline, history, settleLayout, reportViewport, loadOlderInView])
  useEffect(() => {
    const element = content.current
    if (!element) return
    const observer = new ResizeObserver(() => {
      settleLayout()
      reportViewport()
      loadOlderInView()
      // Opening a folded run changes the content's size, not its history version.
      for (const listener of [...layoutListeners.current]) listener()
    })
    observer.observe(element)
    return () => observer.disconnect()
  }, [settleLayout, reportViewport, loadOlderInView])
  // The transcript runs on beneath the composer's glass; its end clears the composer by END_GAP.
  // Measured before paint, so the first frame already ends above the composer.
  useLayoutEffect(() => {
    const element = bottom.current,
      history = scroller.current
    if (!element || !history) return
    const observer = new ResizeObserver(() => {
      const padding = element.offsetHeight + END_GAP
      history.style.paddingBottom = `${padding}px`
      // While following, only this empty padding can reach the bottom 1.5rem.
      // A mask on that empty strip otherwise composites the entire scrolling window.
      const rem = parseFloat(
        element.ownerDocument.defaultView!.getComputedStyle(element.ownerDocument.documentElement).fontSize
      )
      setDockClearsFade(padding - FOLLOW_THRESHOLD >= 1.5 * rem)
      settleLayout()
      reportViewport()
      loadOlderInView()
    })
    observer.observe(element)
    return () => observer.disconnect()
  }, [settleLayout, reportViewport, loadOlderInView])
  // At a resident edge the reader can ask for another page without moving a pixel.
  const readerIntent = (delta: number) => {
    if (history?.task && 'position' in history.task) navigator?.cancel()
    history?.cancelFind?.()
    if (jump.current) {
      jump.current = undefined
      reportViewport()
    }
    automaticTop.current = undefined
    const element = scroller.current
    if (!element) return
    // Release following before the scroll event so layout cannot snap back.
    if (delta < 0 && following.current && element.scrollTop > 0) {
      following.current = false
      rememberAnchor()
    }
    if (delta < 0 && element.scrollTop <= EDGE_THRESHOLD && !history?.error) loadOlder()
    if (
      delta > 0 &&
      element.scrollHeight - element.scrollTop - element.clientHeight <= EDGE_THRESHOLD &&
      !history?.newerError
    )
      history?.onLoadNewer?.()
  }
  const onWheel = (event: WheelEvent<HTMLDivElement>) => {
    const element = scroller.current
    if (!element || !event.deltaY) return
    readerIntent(event.deltaY)
    // The transcript scrolls natively. Its sibling track needs a pixel offset.
    if (event.currentTarget === element) return
    const unit =
      event.deltaMode === 1
        ? parseFloat(getComputedStyle(element).lineHeight) || 16
        : event.deltaMode === 2
          ? element.clientHeight
          : 1
    element.scrollTop += event.deltaY * unit
  }
  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const element = scroller.current
    if (!element || event.defaultPrevented || event.target !== event.currentTarget) return
    automaticTop.current = undefined
    const delta = { ArrowUp: -40, ArrowDown: 40, PageUp: -element.clientHeight, PageDown: element.clientHeight }
    if (!Object.hasOwn(delta, event.key)) return
    const pixels = delta[event.key as keyof typeof delta]
    readerIntent(pixels)
    if (event.currentTarget !== element) {
      event.preventDefault()
      element.scrollTop += pixels
    }
  }
  return (
    <HistoryLayout.Provider value={layout}>
      <div
        data-slot="session-view"
        data-text-area="conversation"
        className="@container relative flex min-h-0 flex-1 flex-col text-chat-foreground"
      >
        {findBar}
        {marks && <TurnNavigator view={marks} current={reading ?? marks.last} onWheel={onWheel} />}
        {navigator?.failed && (
          <div
            role="alert"
            className="turn-navigator-position absolute ml-12 top-1/2 z-10 surface-floating p-3 text-row"
          >
            Could not open this turn. Select it to retry.
          </div>
        )}
        <div
          id={scrollId}
          ref={scroller}
          data-slot="history-scroll"
          onScroll={onScroll}
          onPointerDown={() => {
            automaticTop.current = undefined
          }}
          onKeyDown={onKeyDown}
          onWheel={onWheel}
          className={`${marks ? 'turn-gutter' : 'px-3'} ${paged ? 'history-paged' : 'scrollbar-stable'}${awayFromEnd || !dockClearsFade ? ' transcript-fade' : ''} min-h-0 flex-1 overflow-y-auto overscroll-y-none pt-8 pb-8${history ? ' scroll-anchor-manual' : ''}`}
        >
          <div ref={content} className="mx-auto flex w-full max-w-(--chat-content-max-width) flex-col gap-6">
            {history ? <HistoryEdge view={{ ...history, onLoad: loadOlder }} /> : null}
            <FindSelection.Provider value={match}>{timeline}</FindSelection.Provider>
            {history?.newerLoading || history?.newerError ? (
              <HistoryContent
                view={{ pending: !!history.newerLoading, error: history.newerError }}
                onRetry={() => history.onLoadNewer?.()}
              />
            ) : null}
          </div>
        </div>
        {paged && (
          <HistoryScrollbar
            track={track}
            scrollId={scrollId}
            view={navigator}
            latest={jumpToLatest}
            onKeyDown={onKeyDown}
            onWheel={onWheel}
          />
        )}
        <div ref={bottom} className="pointer-events-none absolute inset-x-0 bottom-0 px-3 pb-3">
          {awayFromEnd || history?.hasNewer ? (
            <div className="absolute inset-x-0 -top-12 flex justify-center *:pointer-events-auto">
              <JumpToLatest onJump={jumpToLatest} />
            </div>
          ) : null}
          <div className="pointer-events-auto mx-auto flex w-full max-w-(--chat-content-max-width) flex-col gap-2">
            {dock}
            {composer}
          </div>
        </div>
      </div>
    </HistoryLayout.Provider>
  )
}
