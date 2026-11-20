import type { CommandReceipt } from '../generated/contracts'
import type {
  ConversationSource,
  ConversationState,
  QuestionAnswer,
  QuestionRequest,
  WorkProgress
} from '../app-source/conversation-source'
import { colorQuestion, scopeQuestion } from '../components/session-requests/request-samples.ts'
import type { MockClock } from './mock-clock'

type Context = {
  clock: MockClock
  id(): string
  working(sessionId: string, turnId: string): boolean
  changed(sessionId: string): void
  settle(sessionId: string, turnId: string, failed: boolean): void
}

type SimulatedConversationState = ConversationState & { progress: Record<string, WorkProgress> }

/** Conversation capabilities share the world's identities, transitions and clock. */
export class MockConversation implements ConversationSource {
  private state: SimulatedConversationState = { progress: {}, questions: [] }
  private listeners = new Set<() => void>()
  private receipts = new Map<string, CommandReceipt>()
  private context: Context
  constructor(context: Context) {
    this.context = context
  }
  read = () => this.state
  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }
  pending(sessionId: string) {
    return this.state.questions.filter((q) => q.sessionId === sessionId && q.status === 'pending').length
  }
  private publish(sessionId: string, state: SimulatedConversationState) {
    this.state = state
    this.context.changed(sessionId)
    for (const listener of this.listeners) listener()
  }
  private progress(sessionId: string, turnId: string, patch: Partial<WorkProgress>) {
    this.publish(sessionId, {
      ...this.state,
      progress: {
        ...this.state.progress,
        [turnId]: { ...this.state.progress[turnId]!, ...patch }
      }
    })
  }
  started(sessionId: string, turnId: string) {
    this.progress(sessionId, turnId, {
      phase: 'working',
      plan: {
        text: '1. Inspect the current files and requirements.\n2. Confirm the requested scope.\n3. Make the change and check the result.'
      },
      tasks: [
        { id: 'inspect', text: 'Inspect the workspace', status: 'in-progress' },
        { id: 'scope', text: 'Confirm scope and apply the change', status: 'pending' },
        { id: 'check', text: 'Check the result', status: 'pending' }
      ],
      usage: null
    })
  }
  ask(sessionId: string, turnId: string) {
    if (!this.context.working(sessionId, turnId)) return
    const request: QuestionRequest = {
      id: this.context.id(),
      sessionId,
      turnId,
      questions: structuredClone([colorQuestion, scopeQuestion]),
      answers: [],
      status: 'pending',
      submitting: false,
      uncertain: false,
      canCancel: true
    }
    this.publish(sessionId, { ...this.state, questions: [...this.state.questions, request] })
    this.progress(sessionId, turnId, {
      tasks: this.state.progress[turnId]!.tasks.map((task, index) => ({
        ...task,
        status: index === 0 ? 'done' : index === 1 ? 'in-progress' : 'pending'
      }))
    })
  }
  private update(request: QuestionRequest) {
    this.publish(request.sessionId, {
      ...this.state,
      questions: this.state.questions.map((q) => (q.id === request.id ? request : q))
    })
  }
  answer = async (id: string, answers: QuestionAnswer[], commandId: string): Promise<CommandReceipt> => {
    const prior = this.receipts.get(commandId)
    if (prior) return prior
    const request = this.state.questions.find((q) => q.id === id)
    const error =
      !request ||
      request.status !== 'pending' ||
      request.submitting ||
      !this.context.working(request.sessionId, request.turnId)
        ? 'This question is no longer answerable.'
        : this.validate(request, answers)
    const receipt: CommandReceipt = {
      commandId,
      accepted: !error,
      sessionId: request?.sessionId ?? null,
      turnId: request?.turnId ?? null,
      projectId: null,
      error: error ?? null
    }
    this.receipts.set(commandId, receipt)
    if (error || !request) return receipt
    this.update({ ...request, answers: structuredClone(answers), submitting: true })
    this.context.clock.schedule(500, () => {
      const current = this.state.questions.find((q) => q.id === id)
      if (!current || current.status !== 'pending' || !this.context.working(request.sessionId, request.turnId)) return
      this.update({ ...current, submitting: false, status: 'resolved' })
      this.finalize(request.sessionId, request.turnId)
    })
    return receipt
  }
  private validate(request: QuestionRequest, answers: QuestionAnswer[]) {
    if (
      answers.length !== request.questions.length ||
      new Set(answers.map((a) => a.questionId)).size !== answers.length
    )
      return 'Answer each question once.'
    for (const question of request.questions) {
      const answer = answers.find((a) => a.questionId === question.id)
      if (!answer || (!question.optional && !answer.optionIds.length && !answer.text.trim()))
        return 'Answer the required question.'
      if (
        (!question.multiSelect && answer.optionIds.length > 1) ||
        answer.optionIds.some((id) => !question.options.some((option) => option.id === id)) ||
        new Set(answer.optionIds).size !== answer.optionIds.length ||
        (!question.allowFreeText && answer.text.trim()) ||
        (!question.multiSelect && answer.optionIds.length && answer.text.trim())
      )
        return 'Choose an offered answer.'
    }
  }
  cancel = async (id: string, commandId: string): Promise<CommandReceipt> => {
    const prior = this.receipts.get(commandId)
    if (prior) return prior
    const request = this.state.questions.find((q) => q.id === id)
    const accepted =
      !!request &&
      request.status === 'pending' &&
      !request.submitting &&
      request.canCancel &&
      this.context.working(request.sessionId, request.turnId)
    const receipt: CommandReceipt = {
      commandId,
      accepted,
      sessionId: request?.sessionId ?? null,
      turnId: request?.turnId ?? null,
      projectId: null,
      error: accepted ? null : 'This question cannot be cancelled.'
    }
    this.receipts.set(commandId, receipt)
    if (accepted) {
      this.update({ ...request, status: 'cancelled' })
      this.finalize(request.sessionId, request.turnId)
    }
    return receipt
  }
  finalize(sessionId: string, turnId: string) {
    if (!this.context.working(sessionId, turnId)) return
    this.progress(sessionId, turnId, {
      phase: 'finalizing',
      tasks: this.state.progress[turnId]!.tasks.map((task) => ({ ...task, status: 'done' }))
    })
    this.context.clock.schedule(1200, () => {
      if (this.context.working(sessionId, turnId)) this.context.settle(sessionId, turnId, false)
    })
  }
  expire(turnId: string) {
    this.state = {
      ...this.state,
      questions: this.state.questions.map((q) =>
        q.turnId === turnId && q.status === 'pending'
          ? { ...q, status: 'expired', uncertain: q.uncertain || q.submitting, submitting: false }
          : q
      )
    }
  }
  interrupt(turnId: string) {
    this.state = {
      ...this.state,
      questions: this.state.questions.map((q) =>
        q.turnId === turnId && q.status === 'pending'
          ? { ...q, status: 'cancelled', uncertain: q.uncertain || q.submitting, submitting: false }
          : q
      )
    }
  }
  settled(turnId: string, interrupted: boolean) {
    // The parent commits this with its terminal entities, then publishes one coherent world.
    this.state = {
      ...this.state,
      questions: this.state.questions.map((q) =>
        q.turnId === turnId && q.status === 'pending'
          ? { ...q, status: 'cancelled', uncertain: q.uncertain || q.submitting, submitting: false }
          : q
      ),
      progress: {
        ...this.state.progress,
        ...(this.state.progress[turnId]
          ? {
              [turnId]: {
                ...this.state.progress[turnId]!,
                phase: 'settled',
                usage: interrupted ? null : { inputTokens: 2400, outputTokens: 640 },
                context: interrupted ? undefined : { usedTokens: 3040, windowTokens: 128000 }
              }
            }
          : {})
      }
    }
  }
  pruneTurns(sessionId: string, removed: Set<string>) {
    const progress = Object.fromEntries(Object.entries(this.state.progress).filter(([id]) => !removed.has(id)))
    this.publish(sessionId, {
      progress,
      questions: this.state.questions.filter((question) => !removed.has(question.turnId))
    })
  }
  close() {
    this.listeners.clear()
  }
}
