import type { ConversationSource, ConversationState, QuestionRequest } from '../app-source/conversation-source'
import type {
  ApprovalRequest,
  Command,
  CommandReceipt,
  EngineEvent,
  SessionDetail,
  Snapshot
} from '../generated/contracts'

type RequestVersion = { sequence: number; request: ApprovalRequest | null }
type SessionRequests = { sequence: number; latestSequence: number; requests: Map<string, RequestVersion> }

/** Requests come from the engine's event stream and sequence-stamped Session reads. */
export function createRealConversationSource(submit: (command: Command) => Promise<CommandReceipt>) {
  let closed = false
  let state: ConversationState = { progress: {}, questions: [] }
  const sessions = new Map<string, SessionRequests>()
  const listeners = new Set<() => void>()
  const submissions = new Map<string, { commandId: string; receipt: Promise<CommandReceipt> }>()
  const syncing = new Set<string>()
  let reconnecting = false

  function publish() {
    if (!closed) for (const listener of listeners) listener()
  }

  function project() {
    const questions: QuestionRequest[] = []
    for (const [sessionId, session] of sessions) {
      for (const { request } of session.requests.values()) {
        if (!request?.question) continue
        const question = request.question
        questions.push({
          id: request.id,
          sessionId,
          turnId: request.turnId,
          questions: question.questions,
          answers: question.answers ?? [],
          status: request.status,
          // Admission stores answers before the provider acknowledges delivery.
          submitting: request.status === 'pending' && (question.answers !== null || request.responseSubmitted),
          uncertain: request.uncertain,
          canCancel: false
        })
      }
    }
    state = { progress: {}, questions }
  }

  function updateSnapshot(snapshot: Snapshot, notify = true) {
    if (closed) return
    const existing = new Set(snapshot.sessions.map((session) => session.id))
    let changed = false
    for (const [id, session] of sessions) {
      // A concurrent detail read can be newer than the snapshot being installed.
      if (!existing.has(id) && session.latestSequence <= snapshot.sequence) {
        sessions.delete(id)
        syncing.delete(id)
        for (const [requestId] of submissions) {
          if (session.requests.has(requestId)) submissions.delete(requestId)
        }
        changed = true
      }
    }
    if (changed) {
      project()
      if (notify) publish()
    }
  }

  function event(event: EngineEvent, notify = true) {
    if (closed || event.update.kind !== 'requestChanged') return false
    const { sessionId, request } = event.update
    const session = sessions.get(sessionId) ?? {
      sequence: 0,
      latestSequence: 0,
      requests: new Map<string, RequestVersion>()
    }
    if (event.sequence <= session.sequence || event.sequence <= (session.requests.get(request.id)?.sequence ?? 0))
      return false
    session.requests.set(request.id, {
      sequence: event.sequence,
      request: request.question ? request : null
    })
    session.latestSequence = Math.max(session.latestSequence, event.sequence)
    sessions.set(sessionId, session)
    project()
    if (notify) publish()
    return true
  }

  function detail(detail: SessionDetail, notify = true) {
    if (closed) return
    const id = detail.session.id
    const previous = sessions.get(id)
    if (previous && detail.sequence < previous.sequence) return
    const requests = new Map<string, RequestVersion>()
    for (const request of detail.session.requests) {
      if (request.question) requests.set(request.id, { sequence: detail.sequence, request })
    }
    // The stream can advance while the read is in flight. Preserve its newer changes,
    // including a tombstone if a Request ceased to be a question.
    for (const [requestId, version] of previous?.requests ?? []) {
      if (version.sequence > detail.sequence) requests.set(requestId, version)
    }
    sessions.set(id, {
      sequence: detail.sequence,
      latestSequence: Math.max(detail.sequence, previous?.latestSequence ?? 0),
      requests
    })
    syncing.delete(id)
    project()
    if (notify) publish()
  }

  function refreshSessions(snapshot: Snapshot) {
    const ids = new Set(snapshot.sessions.filter((session) => session.pendingRequests > 0).map((session) => session.id))
    for (const question of state.questions) if (question.status === 'pending') ids.add(question.sessionId)
    const existing = [...ids].filter((id) => snapshot.sessions.some((session) => session.id === id))
    if (reconnecting) {
      for (const id of syncing) if (!existing.includes(id)) syncing.delete(id)
      for (const id of existing) syncing.add(id)
    }
    reconnecting = false
    return existing
  }

  function resync() {
    if (closed) return
    reconnecting = true
    for (const question of state.questions) if (question.status === 'pending') syncing.add(question.sessionId)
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
      if (previous) {
        return previous.commandId === commandId
          ? previous.receipt
          : Promise.resolve(refused(commandId, null, 'An answer is already being submitted.'))
      }
      const request = state.questions.find((item) => item.id === requestId)
      if (!request || request.status !== 'pending' || request.submitting || request.uncertain)
        return Promise.resolve(refused(commandId, request?.sessionId ?? null, 'This question is no longer answerable.'))
      if (syncing.has(request.sessionId))
        return Promise.resolve(
          refused(commandId, request.sessionId, 'The question is synchronizing. Try again after it reloads.')
        )
      const receipt = submit({
        kind: 'answerQuestion',
        commandId,
        sessionId: request.sessionId,
        requestId,
        answers: answers.map((answer) => ({ ...answer, optionIds: [...answer.optionIds] }))
      }).then((result) => {
        // A refusal is definite. A lost receipt could follow a native write, so it
        // must not allow a competing answer without authoritative reconciliation.
        if (!closed && !result.accepted) submissions.delete(requestId)
        return result
      })
      submissions.set(requestId, { commandId, receipt })
      return receipt
    }
  }

  return {
    ...source,
    updateSnapshot,
    event,
    detail,
    refreshSessions,
    resync,
    publish,
    close() {
      closed = true
      listeners.clear()
      submissions.clear()
      syncing.clear()
    }
  }
}
