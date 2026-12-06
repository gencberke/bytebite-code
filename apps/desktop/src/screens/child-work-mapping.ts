import { createContext } from 'react'
import type { ChildWorkView } from '@/components/session-timeline/child-work-view'
import type { ApprovalRequest, BackgroundTask, HistoryItem } from '@/generated/contracts'
import { elapsedLabel } from './background-task-mapping'

/** What the open Session tells its children's lines: the Requests they wait on and its provider. */
export type ChildWorkContextValue = {
  /** A child's `subagent` Item id to what it waits for: a pending approval or question. */
  waiting: ReadonlyMap<string, 'approval' | 'answer'>
  providerName: string
  /** Subagent currently open in the right side panel (GEN-308). */
  selectedChildId?: string
  /** Opens or focuses a subagent's detail tab in the right side panel (GEN-308). */
  onSelectChild?: (childItemId: string) => void
}

export const ChildWorkContext = createContext<ChildWorkContextValue>({ waiting: new Map(), providerName: '' })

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

const tokens = (count: number) => (count < 1000 ? `${count} tokens` : `${Math.round(count / 1000)}k tokens`)

/** A provider's own subagent as its line in the parent's Turn; `undefined` for any other Item. */
export function childWorkView(
  item: HistoryItem,
  context: {
    waitingFor?: 'approval' | 'answer'
    /** The background task it runs as once it outlived its Turn, for Stop. */
    task?: BackgroundTask
    providerName: string
    nowMs: number
  }
): ChildWorkView | undefined {
  const child = item.subagent
  if (!child) return undefined
  const waiting = child.state === 'running' && context.waitingFor
  const state = waiting ? 'waiting' : child.state
  const taskState = context.task?.state
  const usage = [child.model, child.totalTokens === undefined ? undefined : tokens(child.totalTokens)].filter(Boolean)
  return {
    id: item.id,
    title: child.title,
    role: child.role,
    state,
    waitingFor: waiting ? context.waitingFor : undefined,
    background: child.background,
    stop: taskState?.kind === 'stopping' ? (taskState.timedOut ? 'unconfirmed' : 'sent') : undefined,
    lostAt: child.lostAt,
    elapsedLabel:
      state === 'ended' || state === 'unknown'
        ? undefined
        : elapsedLabel(child.startedAtMs, child.endedAtMs ?? context.nowMs),
    progress: child.progress,
    brief: child.brief,
    result: child.result,
    failure: child.failure,
    usageLabel: usage.length ? usage.join(' · ') : undefined,
    unreported: child.unreported.length ? { providerName: context.providerName, facts: child.unreported } : undefined
  }
}
