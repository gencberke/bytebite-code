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

/** The selected, reconciled control owns live questions; history owns terminal receipts. */
export function createRealConversationSource(submit: (command: Command) => Promise<CommandReceipt>) {
  let closed = false
  let controlSequence = 0
  let state: ConversationState = { progress: {}, questions: [] }
  const listeners = new Set<() => void>()
  const submissions = new Map<string, Submission>()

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
      questions: [...own, ...children]
    }
    if (notify) publish()
  }

  /** The open Session's delegated children that wait on a Request (GEN-69). */
  function childControls(values: SessionControl[], parentSessionId: string | undefined) {
    if (closed) return
    for (const value of values) forget(value)
    children = parentSessionId ? values.flatMap((value) => questionsOf(value, parentSessionId)) : []
    state = { ...state, questions: [...own, ...children] }
    publish()
  }

  function event(event: EngineEvent) {
    if (closed) return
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
  }

  function snapshot(value: Snapshot) {
    if (closed) return
    for (const [id, submission] of submissions) {
      if (submission.sequence >= value.sequence) continue
      const session = value.sessions.find((entry) => entry.id === submission.sessionId)
      if (!session || session.pendingQuestions === 0) submissions.delete(id)
    }
  }

  /** The observer's resync publishes the cleared projection with the cleared control. */
  function resync() {
    control(undefined, false)
  }

  function refused(commandId: string, sessionId: string | null, error: string): CommandReceipt {
    return { commandId, sessionId, turnId: null, projectId: null, accepted: false, error }
  }

  const source: ConversationSource = {
    read: () => state,
    subscribe(listener) {
      if (closed) return () => {}
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    answer(requestId, answers, commandId) {
      if (closed) return Promise.resolve(refused(commandId, null, 'Conversation source is closed.'))
      const previous = submissions.get(requestId)
      if (previous && !previous.unconfirmed) {
        return previous.command.commandId === commandId
          ? previous.receipt
          : Promise.resolve(refused(commandId, null, 'An answer is already being submitted.'))
      }
      const request = state.questions.find((item) => item.id === requestId)
      if (!request || request.status !== 'pending' || request.submitting || request.uncertain)
        return Promise.resolve(
          refused(
            commandId,
            request?.sessionId ?? null,
            previous ? 'An answer is already being submitted.' : 'This question is no longer answerable.'
          )
        )
      // A rejected dispatch may still have been committed, so a retry repeats that command and its
      // answers under its id: the engine answers a repeated id with its saved receipt.
      const command = previous?.command ?? {
        kind: 'answerQuestion',
        commandId,
        sessionId: request.sessionId,
        requestId,
        answers: answers.map((answer) => ({ ...answer, optionIds: [...answer.optionIds] }))
      }
      const submission: Submission = {
        command,
        sessionId: request.sessionId,
        sequence: controlSequence,
        receipt: Promise.resolve()
          .then(() => submit(command))
          .then(
            (result) => {
              // Refusal is definite; rejection or a lost receipt can follow a native write.
              if (!closed && !result.accepted && submissions.get(requestId) === submission)
                submissions.delete(requestId)
              return result
            },
            (error: unknown) => {
              if (submissions.get(requestId) === submission) submission.unconfirmed = true
              throw error
            }
          )
      }
      submissions.set(requestId, submission)
      return submission.receipt
    }
  }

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
      submissions.clear()
    }
  }
}
