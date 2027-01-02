import { createContext, type ReactNode } from 'react'
import type { ChildWorkView } from '@/components/session-timeline/child-work-view'
import { childWorkTitle } from '@/components/session-timeline/child-work-wording'
import { effortLabel } from '@/components/composer/effort-wording'
import type { ApprovalRequest, BackgroundTask, ChildRequests, HistoryItem } from '@/generated/contracts'
import { elapsedLabel } from './background-task-mapping'

/**
 * What the open Session tells its subagent lines (GEN-308): the Requests they wait on, their
 * provider, which child the side panel shows, and how to open one there. The value changes only
 * when one of those does, never with the clock.
 */
export type SubagentNavigationValue = {
  /** A child's `subagent` Item id to what it waits for: a pending approval or question. */
  waiting: ReadonlyMap<string, 'approval' | 'answer'>
  /** The Session's provider, as the engine names it ("Claude"): its children run on it. */
  provider: string
  /** That provider's harness mark, which each line's state badge sits on. */
  providerMark?: ReactNode
  /**
   * Another provider's harness mark, for a delegated child that runs on its own provider (GEN-69).
   * The screen that draws marks supplies it, so the history lines never import the mark assets.
   */
  markOf?: (provider: string) => ReactNode
  /** The child the Subagents tab shows, when it is open on one. */
  selectedChildId?: string
  /** Opens the Subagents tab on a child, or on its list without one. */
  open?: (childItemId?: string) => void
}

export const SubagentNavigation = createContext<SubagentNavigationValue>({ waiting: new Map(), provider: '' })

/** The pending Requests by the child that asked them (GEN-68). One pass over the pending list. */
export function childWaiting(requests: readonly ApprovalRequest[]): Map<string, 'approval' | 'answer'> {
  const waiting = new Map<string, 'approval' | 'answer'>()
  for (const request of requests) {
    if (!request.childItemId || request.status !== 'pending') continue
    // An approval is what a reader acts on first.
    if (waiting.get(request.childItemId) !== 'approval')
      waiting.set(request.childItemId, request.question ? 'answer' : 'approval')
  }
  return waiting
}

/**
 * What each delegated child waits on, by its entry (GEN-69): the Requests open in its own Session,
 * which the parent's summary counts. An approval is what a reader acts on first.
 */
export function delegatedWaiting(children: readonly ChildRequests[] = []): Map<string, 'approval' | 'answer'> {
  return new Map(children.map((child) => [child.itemId, child.requests > child.questions ? 'approval' : 'answer']))
}

/**
 * `childWaiting`, with the delegated children's waits, as a key that stays equal while what
 * children wait on does, so an unrelated control update keeps the same map (`childWaitingOf`).
 */
export function childWaitingKey(requests: readonly ApprovalRequest[], children?: readonly ChildRequests[]) {
  return JSON.stringify([...childWaiting(requests), ...delegatedWaiting(children)])
}
export const childWaitingOf = (key: string): ReadonlyMap<string, 'approval' | 'answer'> => new Map(JSON.parse(key))

const tokens = (count: number) => (count < 1000 ? `${count} tokens` : `${Math.round(count / 1000)}k tokens`)

/** A delegated task's child: its own Session, on its own provider (GEN-69). */
export function delegatedChild(item: HistoryItem) {
  const child = item.subagent
  return child?.origin === 'delegated' && child.childSessionId
    ? { sessionId: child.childSessionId, provider: child.provider ?? '', taskId: child.taskId }
    : undefined
}

/**
 * The task a successful `delegate` call started, read from its result (GEN-69): the child's own
 * line stands for that call, so the call leaves no row of its own and children delegated one
 * after another share one header, as T3 Code hides a delegation whose task has a child card.
 * A failed call, or one whose result names no task, keeps its row. Each provider titles the call
 * its own way. Older saved headers have only the preview, which must be complete to read the id.
 */
export function delegatedTaskOf(item: HistoryItem): string | undefined {
  const work = item.work
  if ((item.kind !== 'tool' && item.kind !== 'mcpToolCall') || work?.status !== 'succeeded' || work.outputDroppedBytes)
    return undefined
  if (!work.title.complete || !['bytebite-code.delegate', 'mcp__bytebite-code__delegate'].includes(work.title.preview))
    return undefined
  if (work.delegatedTaskId) return work.delegatedTaskId
  if (!work.output.complete) return undefined
  const output = work.output.preview.trim()
  if (!output.startsWith('{') || !output.includes('"task_id"')) return undefined
  try {
    const taskId = (JSON.parse(output) as { task_id?: unknown }).task_id
    return typeof taskId === 'string' ? taskId : undefined
  } catch {
    return undefined
  }
}

/**
 * The notice of a result pushed into a working Turn (GEN-69, D-79): its tasks' end lines stand in
 * the work where the agent received it (the owner's choice C of 2026-12-08), not below it.
 */
export const pushedResult = (item: HistoryItem) => item.kind === 'notice' && !!item.delegatedTaskIds?.length

/**
 * The notice of a child's Request pushed into a working Turn: it leaves no line of its own, since
 * the child's row and the dock show the Request (the same choice).
 */
export const pushedRequest = (item: HistoryItem) => item.kind === 'notice' && !!item.childRequest

/**
 * A call that only waits for subagents: the app's own, under each provider's name for it, or the
 * provider's. It is no work, and their lines say what it waits for, so it has no row (owner,
 * 2027-01-02). One that failed keeps its row.
 */
const waitCalls = [
  'Wait for subagents',
  'bytebite-code.task_wait',
  'mcp__bytebite-code__task_wait',
  'mcp_bytebite-code_task_wait',
  'bytebite-code_task_wait'
]
export const subagentWaitCall = (item: HistoryItem) =>
  (item.kind === 'tool' || item.kind === 'mcpToolCall') &&
  item.work?.status !== 'failed' &&
  waitCalls.includes(item.work?.title.preview ?? '')

/** Whether a child still works: its clock ticks and it counts as active. */
export const childRunning = (item: HistoryItem) => item.subagent?.state === 'running'

/** The `Active · N` / `Done · N` counts of the Session's subagents. */
export function subagentCounts(items: readonly HistoryItem[]) {
  let active = 0
  let done = 0
  for (const item of items) {
    if (!item.subagent) continue
    if (childRunning(item)) active += 1
    else done += 1
  }
  return { active, done }
}

/**
 * A provider's own subagent as its line, its list row and its detail; `undefined` for any other
 * Item. A running child's elapsed time is its clock's (`ChildElapsed`), not part of the view.
 */
export function childWorkView(
  item: HistoryItem,
  context: {
    waitingFor?: 'approval' | 'answer'
    /** The provider task that carries it once it outlived its Turn, for Stop. */
    task?: BackgroundTask
    providerName: string
    modelLabel?: (id: string, instance?: string) => string
  }
): ChildWorkView | undefined {
  const child = item.subagent
  if (!child) return undefined
  const waiting = child.state === 'running' && context.waitingFor
  const state = waiting ? 'waiting' : child.state
  const taskState = context.task?.state
  const delegated = child.origin === 'delegated'
  return {
    id: item.id,
    title: delegated ? child.title : childWorkTitle(child.title, child.brief),
    role: delegated ? undefined : child.role,
    ...(delegated ? { delegated } : {}),
    state,
    waitingFor: waiting ? context.waitingFor : undefined,
    background: child.background,
    stop: taskState?.kind === 'stopping' ? (taskState.timedOut ? 'unconfirmed' : 'sent') : undefined,
    lostAt: child.lostAt,
    elapsedLabel:
      child.endedAtMs === undefined || state === 'ended' || state === 'unknown'
        ? undefined
        : elapsedLabel(child.startedAtMs, child.endedAtMs),
    progress: child.lastMessage,
    // Its latest tool call, or its latest message before it made one.
    activity: child.state === 'running' ? child.progress || child.lastMessage : undefined,
    brief: child.brief,
    result: child.result,
    failure: child.failure,
    model: child.model && (context.modelLabel?.(child.model, child.providerInstance) ?? child.model),
    effortLabel: child.effort ? effortLabel(child.effort) : undefined,
    tokensLabel: child.totalTokens === undefined ? undefined : tokens(child.totalTokens),
    unreported: child.unreported.length ? { providerName: context.providerName, facts: child.unreported } : undefined
  }
}
