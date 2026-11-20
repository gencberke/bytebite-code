import { PlanCard } from './plan-card'
import { TaskList } from './task-list'
import type { ConversationArtifactsView } from './conversation-artifacts-view'

/** Pending M1 composition of the existing plan/task pieces and unavailable usage. */
export function ConversationArtifacts({ plan, tasks, usageLabel }: ConversationArtifactsView) {
  if (!plan && !tasks && !usageLabel) return null
  return (
    <div data-slot="conversation-artifacts" className="flex flex-col gap-3">
      {plan ? <PlanCard plan={plan} /> : null}
      {tasks ? <TaskList list={tasks} /> : null}
      {usageLabel ? <p className="px-1 text-xs text-chat-foreground-faint">{usageLabel}</p> : null}
    </div>
  )
}
