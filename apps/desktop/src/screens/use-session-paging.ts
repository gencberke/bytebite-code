import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from 'react'
import type { FindNavigation } from '@/lib/find-navigation'
import type { SessionController } from '@/app/session-controller'
import type { SessionHistoryState } from '@/app/session-history-state'
import { historyEdges, historyWindowIds } from '@/app/history-window'
import type { HistoryWindow, TurnOverview } from '@/generated/contracts'
import type { HistoryViewport, TaskNavigation, TurnDestination } from '@/components/session-view/session-view'
import type { TurnPreview } from '@/components/session-view/turn-navigator'
import { turnPreviewText } from '@/components/session-view/turn-navigator-wording'

function previewOf(turn: TurnOverview): TurnPreview {
  return {
    id: turn.id,
    position: turn.position,
    ...turnPreviewText(
      turn.userMessage?.childRequest?.taskTitle || turn.userMessage?.text.preview || turn.openingNotice?.text.preview,
      turn.finalAssistantMessage?.text.preview || turn.error?.preview,
      turn.status,
      !!turn.userMessage?.attachments?.length
    )
  }
}

const noSubscribe = () => () => {}
const zero = () => 0

export function useSessionPaging(
  history: SessionHistoryState | undefined,
  controller: Pick<SessionController, 'setHistoryAnchor'>,
  inspector?: TaskNavigation | FindNavigation
) {
  const revision = useSyncExternalStore(history?.turns.subscribe ?? noSubscribe, history?.turns.version ?? zero)
  const [destination, setDestination] = useState<TurnDestination & { owner: SessionHistoryState }>()
  const task = inspector ?? (destination?.owner === history ? destination : undefined)
  const [ready, setReady] = useState<{ target: TaskNavigation | TurnDestination | FindNavigation; turnId: string }>()
  const [navigationFailed, setNavigationFailed] = useState(false)
  const read = useCallback(
    async (position: number, signal: AbortSignal) => {
      const turn = await history?.turnAt(position, signal)
      return turn && previewOf(turn)
    },
    [history]
  )
  // The open destination's read. Cancelling aborts it at once, so a page that arrives before
  // React commits the cleared destination is not installed.
  const navigation = useRef<AbortController | undefined>(undefined)
  const cancel = useCallback(() => {
    navigation.current?.abort()
    navigation.current = undefined
    setNavigationFailed(false)
    setDestination(undefined)
  }, [])
  const jump = useCallback(
    (position: number, turnId?: string, progress?: number) => {
      if (!history || inspector) return
      setNavigationFailed(false)
      setDestination({
        owner: history,
        position,
        turnId,
        progress,
        finish(row) {
          setNavigationFailed(!row)
          setDestination(undefined)
        }
      })
    },
    [history, inspector]
  )
  useEffect(() => {
    cancel()
    setReady(undefined)
  }, [history, inspector, cancel])
  const latest = history?.control.read()?.latestTurn
  const current = useRef(history)
  current.current = history
  const running = useRef<{ view: SessionHistoryState; window: HistoryWindow; settled: Promise<void> } | undefined>(
    undefined
  )
  const latestIntent = useRef<{ view: SessionHistoryState; done: Promise<boolean> } | undefined>(undefined)
  const following = useRef(true)
  // The reader's last viewport while a latest read owned the view. SessionView reports each
  // distinct viewport once, so it is applied when that read ends instead of being lost.
  const heldViewport = useRef<HistoryViewport | undefined>(undefined)
  const applyViewport = useRef<(viewport: HistoryViewport) => void>(() => {})
  // The older cursor already read without reader input; a read that adds nothing never repeats itself.
  const inViewCursor = useRef<string | undefined>(undefined)
  const [pending, setPending] = useState<'before' | 'after' | 'latest'>()
  const [, setEdgeCheck] = useState(0)
  const [failure, setFailure] = useState<{ kind: 'before' | 'after' | 'latest'; message: string }>()
  const load = useCallback(
    async (window: HistoryWindow, replace = false) => {
      if ((task && (!replace || 'id' in task)) || !history || history.refreshing() || running.current?.view === history)
        return
      if (latestIntent.current?.view === history && !replace) return
      const kind = window.kind === 'before' ? 'before' : window.kind === 'after' ? 'after' : 'latest'
      let finish!: () => void
      const settled = new Promise<void>((resolve) => {
        finish = resolve
      })
      const ticket = { view: history, window, settled }
      running.current = ticket
      setPending(kind)
      setFailure(undefined)
      try {
        const installed = await history.turns.request(window)
        if (current.current !== history || !installed) return
        // A reader who scrolled away during a latest read keeps their Turns: the viewport they
        // reported meanwhile chooses the retained window when the read ends.
        if (replace && heldViewport.current?.following !== false)
          history.retainTurns(
            history.turns
              .entries()
              .slice(-3)
              .map((row) => row.id)
          )
        return true
      } catch (error) {
        if (current.current === history)
          setFailure({
            kind,
            message:
              error instanceof Error
                ? error.message
                : typeof error === 'object' && error !== null && 'message' in error
                  ? String(error.message)
                  : String(error)
          })
      } finally {
        if (running.current === ticket) running.current = undefined
        if (current.current === history) setPending(undefined)
        finish()
      }
    },
    [history, task]
  )
  useEffect(() => {
    running.current = undefined
    inViewCursor.current = undefined
    heldViewport.current = undefined
    setPending(undefined)
    setFailure(undefined)
    // A same-Session resync preserves the reader's following/anchor intent.
  }, [history])
  const { first, last } = history ? historyEdges(history.turns) : {}
  const hasNewer = last?.hasNewer ?? history?.turns.hasNewerThanEmpty()
  const cancelFind = useCallback(() => {
    if (task && 'occurrence' in task) {
      navigation.current?.abort()
      task.cancel()
    }
  }, [task])
  /** Reads the latest page; resolves whether it was installed, so a failed read moves nothing. */
  const jumpLatest = useCallback(() => {
    if (!history) return Promise.resolve(false)
    cancelFind()
    if (latestIntent.current?.view === history) return latestIntent.current.done
    following.current = false
    const active = running.current?.view === history ? running.current.settled : Promise.resolve()
    const intent = { view: history, done: Promise.resolve(false) }
    latestIntent.current = intent
    intent.done = active
      .then(async () => {
        if (current.current !== history || !(await load({ kind: 'latest' }, true))) return false
        following.current = true
        return true
      })
      .finally(() => {
        if (latestIntent.current !== intent) return
        latestIntent.current = undefined
        const held = heldViewport.current
        heldViewport.current = undefined
        if (held && current.current === history) applyViewport.current(held)
      })
    return intent.done
  }, [history, load, cancelFind])
  useEffect(() => {
    if (!task || !history) return
    const controller = new AbortController()
    // An inspector owns its navigation; Find and Turn Navigator belong to the reader.
    if (!('id' in task)) navigation.current = controller
    const locate = async () => {
      // A latest read may replace resident pages. Let it finish before fetching this window.
      await (latestIntent.current?.done ?? running.current?.settled)
      if (controller.signal.aborted) return
      const turnId =
        task.turnId ?? ('position' in task ? (await history.turnAt(task.position, controller.signal))?.id : undefined)
      if (controller.signal.aborted) return
      if (!turnId) return task.finish()
      if (!history.turns.entry(turnId)) {
        const installed = await history.turns.replaceAround(turnId, controller.signal)
        if (installed) history.retainTurns(history.turns.entries().map((turn) => turn.id))
      }
      if (controller.signal.aborted) return
      const turn = history.turns.entry(turnId)
      if (!turn) return task.finish()
      if (
        'occurrence' in task &&
        task.itemId !== turn.userMessage?.id &&
        task.itemId !== turn.finalAssistantMessage?.id
      ) {
        const items = history.items(turn.id, 'all')
        if (!items.entry(task.itemId)) await items.replaceAround(task.itemId, controller.signal)
        if (controller.signal.aborted) return
        const item = items.entry(task.itemId)
        if (!item) return task.finish()
        if (item.kind === 'plan') {
          const plans = history.items(turn.id, 'plans')
          if (!plans.entry(task.itemId)) await plans.replaceAround(task.itemId, controller.signal)
          if (!controller.signal.aborted && !plans.entry(task.itemId)) return task.finish()
        }
      } else if ('id' in task && (turn.status === 'working' || turn.status === 'stopping')) {
        const items = history.items(turn.id, 'all')
        if (!items.entry(task.itemId)) await items.replaceAround(task.itemId, controller.signal)
      }
      if (!controller.signal.aborted) setReady({ target: task, turnId })
    }
    void locate().catch((error: unknown) => {
      if (controller.signal.aborted) return
      if (!('occurrence' in task)) return task.finish()
      const missing =
        typeof error === 'object' &&
        error !== null &&
        'code' in error &&
        (error.code === 'entityNotFound' || error.code === 'sessionNotFound')
      task.finish(missing ? false : 'error')
    })
    return () => {
      controller.abort()
      if (navigation.current === controller) navigation.current = undefined
    }
  }, [task, history])
  const loadOlder = useCallback(() => {
    if (first?.hasOlder && first.beforeCursor) void load({ kind: 'before', cursor: first.beforeCursor })
  }, [first?.hasOlder, first?.beforeCursor, load])
  /** The loaded top edge is in view: read the preceding Turn once per edge cursor. */
  const loadOlderInView = useCallback(() => {
    const cursor = first?.hasOlder ? first.beforeCursor : null
    if (!cursor || inViewCursor.current === cursor) return
    const window: HistoryWindow = { kind: 'before', cursor }
    const active = running.current?.view === history ? running.current : undefined
    void load(window)
    if (running.current?.window === window) inViewCursor.current = cursor
    // Held back by a read still settling: look at the edge again once it has.
    else if (active) void active.settled.then(() => setEdgeCheck((count) => count + 1))
  }, [history, first?.hasOlder, first?.beforeCursor, load])
  const loadNewer = useCallback(() => {
    if (failure?.kind === 'latest') {
      void jumpLatest()
      return
    }
    if (!hasNewer) return
    void load(last?.afterCursor ? { kind: 'after', cursor: last.afterCursor } : { kind: 'latest' })
  }, [hasNewer, last?.afterCursor, load, failure?.kind, jumpLatest])
  const onViewport = useCallback(
    (viewport: HistoryViewport) => {
      if (latestIntent.current?.view === history) {
        heldViewport.current = viewport
        return
      }
      following.current = viewport.following
      controller.setHistoryAnchor(viewport.anchorId, viewport.anchorItemId, viewport.anchorEntryId)
      if (!history || running.current?.view === history) return
      const keep = historyWindowIds(history.turns, viewport.visibleIds)
      if (keep.length < history.turns.entries().length) history.retainTurns(keep)
    },
    [history, controller]
  )
  applyViewport.current = onViewport
  useEffect(() => {
    if (!task && following.current && hasNewer && !pending && !failure) loadNewer()
  }, [task, revision, hasNewer, pending, failure, loadNewer])
  return history
    ? {
        task,
        readyTurnId: task && ready?.target === task ? ready.turnId : undefined,
        cancelFind,
        navigator:
          latest && history.turns.entries().length
            ? {
                last: latest.position,
                entries: history.turns.entries().map(previewOf),
                read,
                jump,
                cancel,
                failed: navigationFailed
              }
            : undefined,
        firstVisiblePosition: history.turns.entries()[0]?.position ?? 0,
        hasOlder: !!first?.hasOlder,
        hasNewer: !!hasNewer,
        loading: pending === 'before',
        error: failure?.kind === 'before' ? failure.message : undefined,
        newerLoading: pending === 'after' || pending === 'latest',
        newerError: failure && failure.kind !== 'before' ? failure.message : undefined,
        onLoad: loadOlder,
        onLoadInView: loadOlderInView,
        onLoadNewer: loadNewer,
        onLatest: jumpLatest,
        onViewport
      }
    : undefined
}
