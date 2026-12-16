import type {
  HistoryItem,
  HistoryWorkItem,
  TurnStatus,
  TurnContextUsage,
  TurnTasks,
  TurnUsage
} from '@/generated/contracts'
import type { ContextUsageView } from '@/components/composer/composer-view'
import type { TaskListView, TaskStatus } from '@/components/session-timeline/timeline-view'
import type { QuestionRequest } from '@/app-source/conversation-source'
import type { RequestReceiptView } from '@/components/session-requests/request-view'
import { questionAnswerLine, questionFallbackTitle } from '../components/session-requests/request-wording.ts'
import { observedStepLabel, turnProgressSteps, turnUsageLabel } from '../components/session-timeline/turn-wording.ts'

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

export function turnTokensLabel(usage: TurnUsage | null | undefined): string {
  return turnUsageLabel(usage ? { ...usage.counts, complete: usage.coverage === 'complete' } : undefined)
}

export function contextUsageView(context: TurnContextUsage | null | undefined): ContextUsageView | undefined {
  if (!context) return
  const windowTokens = context.maxTokens
  const usedLabel = context.usedTokens.toLocaleString('en-US')
  return windowTokens
    ? { usedLabel, windowLabel: windowTokens.toLocaleString('en-US'), fraction: context.usedTokens / windowTokens }
    : { usedLabel }
}

/** The recent work already on screen, never a prediction of the model's plan. */
export function observedTurnProgress(
  status: TurnStatus,
  items: readonly (Pick<HistoryItem, 'kind' | 'childItemId'> & {
    work: Pick<HistoryWorkItem, 'status' | 'action'> | null
  })[],
  input?: 'pending' | 'closed'
): TaskListView | undefined {
  if (status !== 'working' && status !== 'completed') return
  const groups = new Map<string, { text: string; count: number; running: boolean }>()
  let started = status === 'completed' || !!input
  for (const item of items) {
    if (item.childItemId || item.kind === 'userMessage' || item.kind === 'notice') continue
    started = true
    const work = item.work
    // Failed calls stay in the transcript. A successful Turn doesn't certify
    // individual failed, background or still unconfirmed actions.
    const running = work?.status === 'running' && status === 'working'
    if (!running && work?.status !== 'succeeded') continue
    const kind =
      work?.action?.kind ??
      (item.kind === 'commandExecution'
        ? 'command'
        : item.kind === 'fileChange'
          ? 'edit'
          : item.kind === 'webSearch'
            ? 'web'
            : item.kind === 'mcpToolCall'
              ? 'mcp'
              : 'tool')
    const group = groups.get(kind) ?? { text: turnProgressSteps[kind], count: 0, running: false }
    group.count++
    group.running ||= running
    groups.set(kind, group)
  }
  const tasks: TaskListView['tasks'] = [
    { id: 'start', text: turnProgressSteps.start, status: started ? 'done' : 'in-progress' }
  ]
  if (input) {
    tasks.push({ id: 'input', text: turnProgressSteps.input, status: input === 'pending' ? 'in-progress' : 'done' })
  }
  for (const [id, group] of groups) {
    tasks.push({ id, text: observedStepLabel(group.text, group.count), status: group.running ? 'in-progress' : 'done' })
  }
  tasks.push({
    id: 'respond',
    text: turnProgressSteps.respond,
    status: status === 'completed' ? 'done' : tasks.some((t) => t.status === 'in-progress') ? 'pending' : 'in-progress'
  })
  return { observed: true, tasks }
}
