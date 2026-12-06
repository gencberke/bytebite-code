import { createContext, useContext, useMemo, useSyncExternalStore, type ReactNode } from 'react'
import type { SessionHistoryState } from '@/app/session-history-state'
import {
  ChildWorkEndLine,
  ChildWorkGroup,
  ChildWorkRow,
  type ChildWorkGroupItem
} from '@/components/session-timeline/child-work-row'
import { HistoryEntry } from '@/components/session-timeline/history-content'
import type { BackgroundTask, HistoryItem } from '@/generated/contracts'
import { usePresentationTime } from '@/lib/presentation-clock'
import { elapsedLabel } from './background-task-mapping'
import { SubagentNavigation, childRunning, childWorkView } from './child-work-mapping'
import { providerDisplayName } from './provider-mapping'
import { SessionBackgroundTasks, subscribeToNothing } from './session-background-tasks'
import { useSessionSubagents } from './use-session-subagents'

/** A running child's clock: only this label renders each second, not its line or Turn (GEN-308). */
export function ChildElapsed({ startedAtMs }: { startedAtMs: number }) {
  return elapsedLabel(startedAtMs, usePresentationTime('tick'))
}

/** The provider tasks that carry children past their Turn, by child, for Stop (GEN-68). */
export function useChildTasks(sessionId: string) {
  const source = useContext(SessionBackgroundTasks)?.source.backgroundTasks
  const tasks = useSyncExternalStore(
    source?.subscribe ?? subscribeToNothing,
    () => source?.readSession(sessionId).tasks
  )
  return useMemo(() => {
    const byChild = new Map<string, BackgroundTask>()
    for (const task of tasks ?? []) if (task.kind === 'agent' && task.itemId) byChild.set(task.itemId, task)
    return byChild
  }, [tasks])
}

/**
 * The open Session's subagents, read once for its timeline: the running children kept below a
 * settled Turn and the lines that open a Turn a child's end woke. Only those few read them.
 */
export const SessionSubagents = createContext<readonly HistoryItem[]>([])
/**
 * The children's ids, so the provider tasks that carry them are never background tasks. It
 * changes only when a child is added, so a child's progress wakes no Turn (Gemini #20).
 */
export const SessionSubagentIds = createContext<ReadonlySet<string>>(new Set())

/**
 * The provider tasks that carry the Session's children, by child: one subscription for every
 * line rather than one per line (Gemini round 2, 3.5).
 */
export const SessionChildTasks = createContext<ReadonlyMap<string, BackgroundTask>>(new Map())

export function SessionSubagentsProvider({ history, children }: { history: SessionHistoryState; children: ReactNode }) {
  const { entries } = useSessionSubagents(history)
  const tasks = useChildTasks(history.scope.sessionId)
  const idsKey = entries.map((item) => item.id).join('\n')
  const ids = useMemo(() => new Set(idsKey ? idsKey.split('\n') : []), [idsKey])
  return (
    <SessionSubagents.Provider value={entries}>
      <SessionSubagentIds.Provider value={ids}>
        <SessionChildTasks.Provider value={tasks}>{children}</SessionChildTasks.Provider>
      </SessionSubagentIds.Provider>
    </SessionSubagents.Provider>
  )
}

/** Reads the Session's subagents for a screen that may have no timeline yet. */
export function WithSessionSubagents({
  history,
  children
}: {
  history: SessionHistoryState | undefined
  children: (entries: readonly HistoryItem[]) => ReactNode
}) {
  return history ? <LoadedSubagents history={history}>{children}</LoadedSubagents> : children([])
}

function LoadedSubagents({
  history,
  children
}: {
  history: SessionHistoryState
  children: (entries: readonly HistoryItem[]) => ReactNode
}) {
  return children(useSessionSubagents(history).entries)
}

function useChildLine() {
  const navigation = useContext(SubagentNavigation)
  return { navigation, mark: navigation.providerMark, providerName: providerDisplayName(navigation.provider) }
}

/**
 * A provider's own subagents launched together (GEN-308): one compact line each, or one group
 * under a header. A line never opens in place: it opens the child in the Subagents tab.
 */
export function SubagentLines({ items }: { items: HistoryItem[] }) {
  const { navigation, mark, providerName } = useChildLine()
  const tasks = useContext(SessionChildTasks)
  const members: ChildWorkGroupItem[] = items.flatMap((item) => {
    const child = childWorkView(item, {
      waitingFor: navigation.waiting.get(item.id),
      task: tasks.get(item.id),
      providerName
    })
    if (!child) return []
    return [
      {
        child,
        selected: navigation.selectedChildId === item.id,
        onSelect: navigation.open ? () => navigation.open?.(item.id) : undefined,
        providerMark: mark,
        elapsed: childRunning(item) ? <ChildElapsed startedAtMs={item.subagent!.startedAtMs} /> : undefined
      }
    ]
  })
  if (members.length === 1) return <ChildWorkRow {...members[0]!} />
  return members.length ? <ChildWorkGroup items={members} /> : null
}

/** A settled Turn's children that still run stay in sight below it when its work folds. */
export function KeptSubagents({ turnId }: { turnId: string }) {
  const entries = useContext(SessionSubagents)
  return entries
    .filter((item) => item.turnId === turnId && childRunning(item))
    .map((item) => (
      <HistoryEntry key={item.id} id={item.id}>
        <SubagentLines items={[item]} />
      </HistoryEntry>
    ))
}

/**
 * The line that opens a provider Turn a child's end woke (GEN-308): it names the child and opens
 * it in the Subagents tab, or shows `fallback` while the task is no known child's.
 */
export function SubagentEndLine({ taskId, fallback = null }: { taskId: string; fallback?: ReactNode }) {
  const { navigation, mark, providerName } = useChildLine()
  const entries = useContext(SessionSubagents)
  const tasks = useContext(SessionChildTasks)
  const childItemId = [...tasks].find(([, task]) => task.id === taskId)?.[0]
  const item = childItemId === undefined ? undefined : entries.find((entry) => entry.id === childItemId)
  const child = item && childWorkView(item, { providerName })
  if (!item || !child) return fallback
  return (
    <ChildWorkEndLine
      child={child}
      providerMark={mark}
      selected={navigation.selectedChildId === item.id}
      onSelect={navigation.open ? () => navigation.open?.(item.id) : undefined}
    />
  )
}
