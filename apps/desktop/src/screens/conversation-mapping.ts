import type { TurnContextUsage, TurnTasks, TurnUsage } from '@/generated/contracts'
import type { ContextUsageView } from '@/components/composer/composer-view'
import type { TaskListView, TaskStatus } from '@/components/session-timeline/timeline-view'
import type { QuestionRequest } from '@/app-source/conversation-source'
import type { RequestReceiptView } from '@/components/session-requests/request-view'
import { questionAnswerLine, questionFallbackTitle } from '../components/session-requests/request-wording.ts'
import { turnUsageBreakdown, turnUsageLabel } from '../components/session-timeline/turn-wording.ts'

export function questionReceipt(request: QuestionRequest): RequestReceiptView {
  return {
    title: request.questions[0]?.prompt ?? questionFallbackTitle,
    answers:
      request.status === 'resolved' || request.answers.length > 0
        ? request.questions.map((question) => {
            const answer = request.answers.find((item) => item.questionId === question.id)
            if (!answer || (!answer.optionIds.length && !answer.text))
              return questionAnswerLine(question.header ?? question.prompt, undefined)
            const values = answer.optionIds.map((id) => question.options.find((o) => o.id === id)?.label ?? id)
            if (answer.text) values.push(answer.text)
            return questionAnswerLine(question.header ?? question.prompt, values)
          })
        : [],
    status: request.status === 'pending' ? 'expired' : request.status,
    deliveryUncertain: request.uncertain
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

/** The Turn line's token count, with the exact counts behind it. */
export function turnTokens(usage: TurnUsage | null | undefined) {
  const counts = usage ? { ...usage.counts, complete: usage.coverage === 'complete' } : undefined
  return { tokensLabel: turnUsageLabel(counts), tokensBreakdown: turnUsageBreakdown(counts) }
}

export function contextUsageView(context: TurnContextUsage | null | undefined): ContextUsageView | undefined {
  if (!context) return
  const windowTokens = context.maxTokens
  const usedLabel = context.usedTokens.toLocaleString('en-US')
  return windowTokens
    ? { usedLabel, windowLabel: windowTokens.toLocaleString('en-US'), fraction: context.usedTokens / windowTokens }
    : { usedLabel }
}
