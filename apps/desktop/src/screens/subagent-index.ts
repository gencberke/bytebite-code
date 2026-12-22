import type { HistoryItem } from '@/generated/contracts'
import { childRunning, delegatedChild } from './child-work-mapping'

/** Follow-ups create tasks in launch order. A partial list may still lack the newest one. */
export function currentChild(item: HistoryItem, latest: ReadonlyMap<string, HistoryItem>) {
  const child = delegatedChild(item)
  const last = child && latest.get(child.sessionId)
  return last && last.position > item.position ? last : item
}

type ChildIndex = {
  current: HistoryItem[]
  ids: string
  runningByTurn: Map<string, HistoryItem[]>
  byTask: Map<string, string>
  latestBySession: Map<string, HistoryItem>
}

// A progress event publishes one immutable page snapshot. All settled Turns and
// delivery lines can share its lookups without keeping past snapshots alive.
const childIndexes = new WeakMap<readonly HistoryItem[], ChildIndex>()
export function childIndex(entries: readonly HistoryItem[]) {
  const saved = childIndexes.get(entries)
  if (saved) return saved
  const runningByTurn = new Map<string, HistoryItem[]>()
  const byTask = new Map<string, string>()
  const latestBySession = new Map<string, HistoryItem>()
  const ids: string[] = []
  for (const item of entries) {
    ids.push(item.id)
    if (childRunning(item)) {
      const running = runningByTurn.get(item.turnId)
      if (running) running.push(item)
      else runningByTurn.set(item.turnId, [item])
    }
    const child = item.subagent
    if (child?.taskId) byTask.set(child.taskId, item.id)
    if (child?.origin === 'delegated' && child.childSessionId) latestBySession.set(child.childSessionId, item)
  }
  const current = entries.filter((item) => currentChild(item, latestBySession) === item)
  const index = { current, ids: ids.join('\n'), runningByTurn, byTask, latestBySession }
  childIndexes.set(entries, index)
  return index
}
