import { readRelative } from './session-relative.ts'
import { useEffect, useState, useSyncExternalStore } from 'react'
import type { SessionController } from '@/app/session-controller'
import { SessionHistoryState } from '@/app/session-history-state'
import { HistoryCacheBudget } from '@/app/history-cache-budget'
import type { SessionFork, SessionSummary, TurnOverview } from '@/generated/contracts'

export function useForkReply(controller: SessionController, turn: TurnOverview) {
  const [busy, setBusy] = useState(false)
  return {
    busy,
    onFork: () => {
      setBusy(true)
      void controller.createFork(turn.sessionId, turn.id).finally(() => setBusy(false))
    }
  }
}

// Archived sessions are absent from the sidebar. Only a missing control proves deletion.
export function useForkRelative(controller: SessionController, id: string) {
  const { sidebar } = controller
  const epoch = useSyncExternalStore(controller.subscribe, () => controller.read().snapshot?.epoch)
  const active = useSyncExternalStore(sidebar.subscribe, () => sidebar.read().sessions.find((row) => row.id === id))
  const [saved, setSaved] = useState<SessionSummary | null>()
  const [error, setError] = useState<string>()
  const [retry, setRetry] = useState(0)
  useEffect(() => {
    if (active) return
    let current = true
    setError(undefined)
    setSaved(undefined)
    void readRelative(controller, id, epoch).then(
      (value) => {
        if (current) setSaved(value)
      },
      (reason) => {
        if (!current) return
        setError(String(reason))
      }
    )
    return () => {
      current = false
    }
  }, [active, id, controller, epoch, retry])
  return { session: active ?? saved, error, retry: () => setRetry((n) => n + 1) }
}

export function useInheritedHistory(controller: SessionController, lineage: SessionFork, epoch: string) {
  const [history, setHistory] = useState<SessionHistoryState>()
  const [error, setError] = useState<string>()
  const [retry, setRetry] = useState(0)
  const { sourceId, position } = lineage
  useEffect(() => {
    const reader = controller.source.historyReader
    const selected = controller.read().selected
    const saved = selected && controller.readingPositions.get(selected)
    // Only the source owns the inherited anchor. No page can cross the fork point.
    const view = new SessionHistoryState(
      {
        ...reader,
        turns: async (id, window) => {
          const page = await reader.turns(
            id,
            window.kind !== 'latest'
              ? window
              : saved && saved.inherited && saved.sessionId === sourceId
                ? { kind: 'around', anchorId: saved.turnId }
                : { kind: 'atTurn', position }
          )
          const entries = page.entries.filter((row) => row.position <= position)
          return { ...page, entries, hasNewer: page.hasNewer && (entries.at(-1)?.position ?? position) < position }
        }
      },
      epoch,
      sourceId,
      new HistoryCacheBudget(),
      controller.historyReads,
      () => {},
      () => {},
      (reason) => setError(String(reason))
    )
    setHistory(view)
    setError(undefined)
    return () => view.close()
  }, [controller, epoch, sourceId, position, retry])
  return { history, error, retry: () => setRetry((n) => n + 1) }
}
