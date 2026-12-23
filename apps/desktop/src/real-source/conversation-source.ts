import type { ConversationSource, ConversationState, QuestionRequest } from '../app-source/conversation-source'
import type { Command, CommandReceipt, EngineEvent, SessionControl, Snapshot } from '../generated/contracts'

type Submission = {
  command: Extract<Command, { kind: 'answerQuestion' }>
  sessionId: string
  sequence: number
  receipt: Promise<CommandReceipt>
  /** The dispatch failed without a receipt; the engine may have committed it. */
  unconfirmed?: true
}

/** A delegated question may be visible in both the parent and the child's pane. */
export function createQuestionSubmissions() {
  return { pending: new Map<string, Submission>(), listeners: new Set<(id: string) => void>() }
}

/** The selected, reconciled control owns live questions; history owns terminal receipts. */
export function createRealConversationSource(
  submit: (command: Command) => Promise<CommandReceipt>,
  answers = createQuestionSubmissions()
) {
  let closed = false
  let controlSequence = 0
  let state: ConversationState = { progress: {}, questions: [] }
  const listeners = new Set<() => void>()
  const submissions = answers.pending
  function changed(id: string) {
    if (state.questions.some((question) => question.id === id)) updateQuestions()
  }
  answers.listeners.add(changed)

  function publish() {
    if (!closed) for (const listener of listeners) listener()
  }

  /** The pending questions of one Session's control, as the open Session shows them. */
  function questionsOf(value: SessionControl, parentSessionId?: string): QuestionRequest[] {
    return value.pendingRequests.flatMap((request) => {
      if (request.status !== 'pending' || !request.question) return []
      // A delegated child's question names the child, as its parent shows it (GEN-69).
      const childTitle = parentSessionId ? value.summary.title : request.childTitle
      return [
        {
          id: request.id,
          sessionId: value.sessionId,
          turnId: request.turnId,
          questions: request.question.questions,
          answers: request.question.answers ?? [],
          status: request.status,
          submitting: request.question.answers !== null || request.responseSubmitted,
          uncertain: request.uncertain,
          canCancel: false,
          ...(childTitle ? { childTitle } : {}),
          ...(parentSessionId ? { parentSessionId } : {})
        }
      ]
    })
  }

  let own: QuestionRequest[] = []
  let children: QuestionRequest[] = []

  function projectedQuestions() {
    return [...own, ...children].map((request) => {
      const submission = submissions.get(request.id)
      if (!submission || request.submitting || request.uncertain) return request
      return {
        ...request,
        answers: submission.command.answers,
        submitting: !submission.unconfirmed,
        answerReceiptLost: submission.unconfirmed
      }
    })
  }

  function updateQuestions(notify = true) {
    if (closed) return
    state = { ...state, questions: projectedQuestions() }
    if (notify) publish()
  }

  function forget(value: SessionControl) {
    const pending = new Set(value.pendingRequests.map((request) => request.id))
    for (const [id, submission] of submissions) {
      if (submission.sessionId === value.sessionId && submission.sequence < value.sequence && !pending.has(id))
        submissions.delete(id)
    }
  }

  function control(value: SessionControl | undefined, notify = true) {
    if (closed) return
    controlSequence = value?.sequence ?? 0
    if (value) forget(value)
    else children = []
    const latest = value?.latestTurn
    own = value ? questionsOf(value) : []
    state = {
      progress: latest?.progress ? { [latest.id]: latest.progress } : {},
      questions: projectedQuestions()
    }
    if (notify) publish()
  }

  /** The open Session's delegated children that wait on a Request (GEN-69). */
  function childControls(values: SessionControl[], parentSessionId: string | undefined) {
    if (closed) return
    for (const value of values) forget(value)
    children = parentSessionId ? values.flatMap((value) => questionsOf(value, parentSessionId)) : []
    updateQuestions()
  }

  function event(event: EngineEvent) {
    if (closed) return
    const before = submissions.size
    const update = event.update
    if (update.kind === 'requestChanged' && !update.request) {
      const pending = submissions.get(update.history.id)
      if (pending && pending.sessionId === update.sessionId && event.sequence > pending.sequence)
        submissions.delete(update.history.id)
    } else if (update.kind === 'sessionRemoved') {
      for (const [id, pending] of submissions) {
        if (pending.sessionId === update.sessionId && event.sequence > pending.sequence) submissions.delete(id)
      }
    }
    // The observer publishes the matching control for this event.
    if (submissions.size !== before) updateQuestions(false)
  }

  function snapshot(value: Snapshot) {
    if (closed) return
    const before = submissions.size
    for (const [id, submission] of submissions) {
      if (submission.sequence >= value.sequence) continue
      const session = value.sessions.find((entry) => entry.id === submission.sessionId)
      if (!session || session.pendingQuestions === 0) submissions.delete(id)
    }
    if (submissions.size !== before) updateQuestions(false)
  }

  /** The observer's resync publishes the cleared projection with the cleared control. */
  function resync() {
    control(undefined, false)
  }

  function refused(commandId: string, sessionId: string | null, error: string): CommandReceipt {
    return { commandId, sessionId, turnId: null, projectId: null, accepted: false, error }
  }

  function submitAnswer(command: Submission['command']) {
    const { requestId, sessionId } = command
    const notify = () => {
      for (const listener of answers.listeners) listener(requestId)
    }
    const submission: Submission = {
      command,
      sessionId,
      sequence: Math.max(controlSequence, submissions.get(requestId)?.sequence ?? 0),
      receipt: Promise.resolve()
        .then(() => submit(command))
        .then(
          (result) => {
            if (!result.accepted && submissions.get(requestId) === submission) {
              submissions.delete(requestId)
              notify()
            }
            return result
          },
          (error: unknown) => {
            if (submissions.get(requestId) === submission) {
              submission.unconfirmed = true
              notify()
            }
            throw error
          }
        )
    }
    submissions.set(requestId, submission)
    notify()
    return submission.receipt
  }

  const source = {
    read: () => state,
    subscribe(listener) {
      if (closed) return () => {}
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    answer(requestId, answers, commandId) {
      if (closed) return Promise.resolve(refused(commandId, null, 'Conversation source is closed.'))
      const previous = submissions.get(requestId)
      if (previous) {
        return !previous.unconfirmed && previous.command.commandId === commandId
          ? previous.receipt
          : Promise.resolve(refused(commandId, null, 'An answer is already being submitted.'))
      }
      const request = state.questions.find((item) => item.id === requestId)
      if (!request || request.status !== 'pending' || request.submitting || request.uncertain)
        return Promise.resolve(refused(commandId, request?.sessionId ?? null, 'This question is no longer answerable.'))
      return submitAnswer({
        kind: 'answerQuestion',
        commandId,
        sessionId: request.sessionId,
        requestId,
        answers: answers.map((answer) => ({ ...answer, optionIds: [...answer.optionIds] }))
      })
    },
    retryAnswer(requestId) {
      const previous = submissions.get(requestId)
      const request = state.questions.find((item) => item.id === requestId)
      if (!closed && previous && request) {
        if (!previous.unconfirmed) return previous.receipt
        // A lost reply may follow a committed answer. Resolve it by replaying the exact command.
        if (request.answerReceiptLost) return submitAnswer(previous.command)
      }
      return Promise.resolve(
        refused(previous?.command.commandId ?? '', request?.sessionId ?? null, 'This question is no longer answerable.')
      )
    }
  } satisfies ConversationSource

  return {
    ...source,
    control,
    children: childControls,
    snapshot,
    event,
    resync,
    publish,
    close() {
      closed = true
      state = { progress: {}, questions: [] }
      own = []
      children = []
      listeners.clear()
      answers.listeners.delete(changed)
      if (!answers.listeners.size) submissions.clear()
    }
  }
}
