import { childIndex, currentChild } from './subagent-index'
import { createContext, useContext, useMemo, useSyncExternalStore, type ReactNode } from 'react'
import type { SessionHistoryState } from '@/app/session-history-state'
import {
  ChildWorkEndLine,
  ChildWorkGroup,
  ChildWorkRow,
  type ChildWorkGroupItem
} from '@/components/session-timeline/child-work-row'
import { HistoryEntry } from '@/components/session-timeline/history-content'
import { childWorkAskedLine } from '@/components/session-timeline/child-work-wording'
import { PlainNotice } from '@/components/session-timeline/notice-row'
import { TaskList } from '@/components/session-timeline/task-list'
import type { TaskListView } from '@/components/session-timeline/timeline-view'
import type { BackgroundTask, ChildRequestNotice, HistoryItem } from '@/generated/contracts'
import { usePresentationTime } from '@/lib/presentation-clock'
import { elapsedLabel } from './background-task-mapping'
import {
  SubagentNavigation,
  childRunning,
  childWorkView,
  delegatedChild,
  type SubagentNavigationValue
} from './child-work-mapping'
import { providerDisplayName } from './provider-mapping'
import { SessionBackgroundTasks, subscribeToNothing } from './session-background-tasks'
import { useSubagentList, type SubagentList } from './use-session-subagents'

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

const NO_SUBAGENTS: HistoryItem[] = []

/**
 * The open Session's subagents, read once for its timeline: the running children kept below a
 * settled Turn and the lines that open a Turn a child's end woke. Each selects only what it
 * shows, so a child's progress renders its own line and no other (Gemini round 3, 1.5).
 */
export const SessionSubagents = createContext<SubagentList>({
  subscribe: subscribeToNothing,
  entries: () => NO_SUBAGENTS,
  entry: () => undefined
})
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

export const LatestDelegated = createContext<ReadonlyMap<string, HistoryItem>>(new Map())

export function SessionSubagentsProvider({ history, children }: { history: SessionHistoryState; children: ReactNode }) {
  const { list } = useSubagentList(history)
  const tasks = useChildTasks(history.scope.sessionId)
  const idsKey = useSyncExternalStore(list.subscribe, () => childIndex(list.entries()).ids)
  // Only membership changes affect identity. Progress still comes from each row's own subscription.
  const { ids, latest } = useMemo(() => {
    const ids = new Set(idsKey ? idsKey.split('\n') : [])
    return { ids, latest: childIndex(list.entries()).latestBySession }
  }, [idsKey, list])
  const navigation = useContext(SubagentNavigation)
  const selected = navigation.selectedChildId && list.entry(navigation.selectedChildId)
  const selectedChildId = selected ? currentChild(selected, latest).id : navigation.selectedChildId
  const resolved = useMemo(() => ({ ...navigation, selectedChildId }), [navigation, selectedChildId])
  return (
    <SessionSubagents.Provider value={list}>
      <SessionSubagentIds.Provider value={ids}>
        <LatestDelegated.Provider value={latest}>
          <SubagentNavigation.Provider value={resolved}>
            <SessionChildTasks.Provider value={tasks}>{children}</SessionChildTasks.Provider>
          </SubagentNavigation.Provider>
        </LatestDelegated.Provider>
      </SessionSubagentIds.Provider>
    </SessionSubagents.Provider>
  )
}

/** One child as the list holds it now: the same object until that child changes. */
function useSubagent(id: string | undefined) {
  const list = useContext(SessionSubagents)
  return useSyncExternalStore(list.subscribe, () => (id === undefined ? undefined : list.entry(id)))
}

/** A delegated child shows its own provider's mark; a provider's own child, its Session's (GEN-69). */
export function childMark(
  item: HistoryItem,
  navigation: Pick<SubagentNavigationValue, 'providerMark' | 'markOf'>
): ReactNode {
  const delegated = delegatedChild(item)
  return delegated && navigation.markOf ? navigation.markOf(delegated.provider) : navigation.providerMark
}

function useChildLine() {
  const navigation = useContext(SubagentNavigation)
  return { navigation, mark: navigation.providerMark, providerName: providerDisplayName(navigation.provider) }
}

/**
 * A provider's own subagents launched together (GEN-308): one compact line each, or one group
 * under a header. A line never opens in place: it opens the child in the Subagents tab.
 */
export function SubagentLines({ items, defaultExpanded }: { items: HistoryItem[]; defaultExpanded?: boolean }) {
  const { navigation, providerName } = useChildLine()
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
        providerMark: childMark(item, navigation),
        elapsed: childRunning(item) ? <ChildElapsed startedAtMs={item.subagent!.startedAtMs} /> : undefined
      }
    ]
  })
  if (members.length === 1) return <ChildWorkRow {...members[0]!} />
  return members.length ? <ChildWorkGroup items={members} defaultExpanded={defaultExpanded} /> : null
}

/** The children a Turn launched that still run: the same array until the Session's children change. */
function useRunningChildren(turnId: string) {
  const list = useContext(SessionSubagents)
  return useSyncExternalStore(list.subscribe, () => childIndex(list.entries()).runningByTurn.get(turnId))
}

/**
 * A settled Turn's children that still run stay in sight below its folded work, under one header
 * when there are several. The group starts folded, so the reply stays in view.
 */
export function KeptSubagents({ turnId }: { turnId: string }) {
  const running = useRunningChildren(turnId)
  return running ? (
    <HistoryEntry id={running[0]!.id}>
      <SubagentLines items={running} defaultExpanded={false} />
    </HistoryEntry>
  ) : null
}

/** A settled Turn's task list. Its current step is still at work while the Turn's children are. */
export function SettledTaskList({ turnId, list }: { turnId: string; list: TaskListView }) {
  const children = useContext(SessionSubagents)
  const working = useSyncExternalStore(
    children.subscribe,
    () => !!childIndex(children.entries()).runningByTurn.get(turnId)?.length
  )
  return <TaskList list={list} foldId={turnId} working={working} />
}

/**
 * The line that opens a provider Turn a child's end woke (GEN-308): it names the child and opens
 * it in the Subagents tab, or shows `fallback` while the task is no known child's.
 */
export function SubagentEndLine({ taskId, fallback = null }: { taskId: string; fallback?: ReactNode }) {
  const { navigation, mark, providerName } = useChildLine()
  const tasks = useContext(SessionChildTasks)
  const childItemId = [...tasks].find(([, task]) => task.id === taskId)?.[0]
  const item = useSubagent(childItemId)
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

/**
 * The lines that open a delivery Turn (GEN-69): one end line per delegated task whose result it
 * delivers, each opening its child in the Subagents tab, or `fallback` while none is a known child.
 */
export function DelegatedEndLines({ taskIds, fallback = null }: { taskIds: readonly string[]; fallback?: ReactNode }) {
  const { navigation, providerName } = useChildLine()
  const list = useContext(SessionSubagents)
  const ids = useSyncExternalStore(list.subscribe, () => {
    const { byTask } = childIndex(list.entries())
    if (taskIds.length === 1) return byTask.get(taskIds[0]!)
    // Delivery order can differ from launch order. Preserve the timeline's order.
    const wanted = new Set(taskIds)
    const matches = []
    for (const [task, id] of byTask) if (wanted.has(task)) matches.push(id)
    return matches.join('\n')
  })
  const lines = ids ? ids.split('\n') : []
  if (!lines.length) return fallback
  return lines.map((id) => <DelegatedEndLine key={id} id={id} providerName={providerName} navigation={navigation} />)
}

function DelegatedEndLine({
  id,
  providerName,
  navigation
}: {
  id: string
  providerName: string
  navigation: ReturnType<typeof useChildLine>['navigation']
}) {
  const item = useSubagent(id)
  const child = item && childWorkView(item, { providerName })
  if (!item || !child) return null
  return (
    <ChildWorkEndLine
      child={child}
      providerMark={childMark(item, navigation)}
      selected={navigation.selectedChildId === item.id}
      onSelect={navigation.open ? () => navigation.open?.(item.id) : undefined}
    />
  )
}

/**
 * The line that opens a Turn a delegated child's Request notice started (GEN-69): the child and
 * what it asked, opening it in the Subagents tab, in place of the message its parent's agent was
 * sent. A child no longer listed leaves a plain line of the same words.
 */
export function ChildRequestLine({ senderSessionId, notice }: { senderSessionId: string; notice: ChildRequestNotice }) {
  const { navigation, providerName } = useChildLine()
  const item = useChildEntryOf(senderSessionId)
  const child = item && childWorkView(item, { providerName })
  if (!item || !child) return <PlainNotice>{childWorkAskedLine(notice.taskTitle, notice.kind)}</PlainNotice>
  return (
    <ChildWorkEndLine
      child={child}
      asked={notice.kind}
      providerMark={childMark(item, navigation)}
      selected={navigation.selectedChildId === item.id}
      onSelect={navigation.open ? () => navigation.open?.(item.id) : undefined}
    />
  )
}

/** The entry of the delegated child Session `sessionId`: its latest, since a child given a later task has one per task. */
function useChildEntryOf(sessionId: string) {
  const list = useContext(SessionSubagents)
  const id = useSyncExternalStore(list.subscribe, () => childIndex(list.entries()).latestBySession.get(sessionId)?.id)
  return useSubagent(id)
}

/**
 * A message a delegated child sent its parent's agent into the working Turn (GEN-69, D-79): the
 * child's line with its words on it, opening the child in the Subagents tab, in place of the
 * bubble the user's own guidance shows. `fallback` while the sender is no listed child of this
 * Session, as another Session's agent is.
 */
export function ChildReportLine({
  senderSessionId,
  text,
  status,
  fallback
}: {
  senderSessionId: string
  text: string
  status: 'submitting' | 'applied' | 'rejected' | 'uncertain'
  fallback: ReactNode
}) {
  const { navigation, providerName } = useChildLine()
  const item = useChildEntryOf(senderSessionId)
  const child = item && childWorkView(item, { providerName })
  if (!item || !child) return fallback
  return (
    <ChildWorkEndLine
      child={child}
      reported={text}
      reportDelivery={status === 'rejected' ? 'failed' : status === 'uncertain' ? 'uncertain' : undefined}
      providerMark={childMark(item, navigation)}
      selected={navigation.selectedChildId === item.id}
      onSelect={navigation.open ? () => navigation.open?.(item.id) : undefined}
    />
  )
}
