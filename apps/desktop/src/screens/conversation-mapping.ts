import type { TurnContextUsage, TurnTasks, TurnUsage } from '@/generated/contracts'
import type { ContextUsageView } from '@/components/composer/composer-view'
import type { TaskListView, TaskStatus } from '@/components/session-timeline/timeline-view'
import type { QuestionRequest, WorkProgress } from '@/app-source/conversation-source'
import type { RequestReceiptView } from '@/components/session-requests/request-view'

export function questionReceipt(request: QuestionRequest): RequestReceiptView {
  return {
    title: request.questions[0]?.prompt ?? 'Question from the agent',
    answers:
      request.status === 'resolved' || request.answers.length > 0
        ? request.questions.map((question) => {
            const answer = request.answers.find((item) => item.questionId === question.id)
            if (!answer || (!answer.optionIds.length && !answer.text))
              return `${question.header ?? question.prompt}: Skipped`
            const values = answer.optionIds.map((id) => question.options.find((o) => o.id === id)?.label ?? id)
            if (answer.text) values.push(answer.text)
            return `${question.header ?? question.prompt}: ${values.join(', ')}`
          })
        : [],
    status: request.status === 'pending' ? 'expired' : request.status,
    deliveryUncertain: request.uncertain
  }
}

export function conversationArtifacts(progress: WorkProgress, active: boolean) {
  return {
    plan: progress.plan,
    tasks: active ? undefined : { tasks: progress.tasks },
    usageLabel: active
      ? undefined
      : progress.usage
        ? `${(progress.usage.inputTokens + progress.usage.outputTokens).toLocaleString()} tokens reported`
        : 'Usage not reported'
  }
}

const taskStatuses: Record<TurnTasks['steps'][number]['status'], TaskStatus> = {
  pending: 'pending',
  inProgress: 'in-progress',
  completed: 'done'
}

export function turnTaskList(tasks: TurnTasks | null | undefined): TaskListView | undefined {
  if (!tasks?.steps.length) return
  return { tasks: tasks.steps.map((task) => ({ ...task, status: taskStatuses[task.status] })) }
}

export function turnTokensLabel(usage: TurnUsage | null | undefined): string {
  if (!usage) return 'Usage not reported'
  const { inputTokens, outputTokens } = usage.counts
  if (inputTokens !== null && outputTokens !== null) {
    const label = `${(inputTokens + outputTokens).toLocaleString()} tokens`
    return usage.coverage === 'complete' ? label : `${label} reported (partial)`
  }
  if (inputTokens !== null) return `${inputTokens.toLocaleString()} input tokens (partial)`
  if (outputTokens !== null) return `${outputTokens.toLocaleString()} output tokens (partial)`
  return 'Usage not reported'
}

export function contextUsageView(
  context: TurnContextUsage | WorkProgress['context'] | null
): ContextUsageView | undefined {
  if (!context) return
  const windowTokens = 'maxTokens' in context ? context.maxTokens : context.windowTokens
  const usedLabel = context.usedTokens.toLocaleString()
  return windowTokens
    ? { usedLabel, windowLabel: windowTokens.toLocaleString(), fraction: context.usedTokens / windowTokens }
    : { usedLabel }
}
