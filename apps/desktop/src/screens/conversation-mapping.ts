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
