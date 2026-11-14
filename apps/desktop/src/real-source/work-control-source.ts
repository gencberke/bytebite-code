import type { WorkControlSource, WorkControlState } from '../app-source/work-control-source'
import type { Command, CommandReceipt, Snapshot } from '../generated/contracts'

/** The engine owns queue state; command receipts do not change this projection. */
export function createRealWorkControlSource(submit: (command: Command) => Promise<CommandReceipt>) {
  let state: WorkControlState = { sessions: {} }
  let closed = false
  const listeners = new Set<() => void>()

  function publish() {
    if (!closed) for (const listener of listeners) listener()
  }

  function update(snapshot: Snapshot, notify = true) {
    if (closed) return
    const sessions: WorkControlState['sessions'] = {}
    for (const session of snapshot.sessions) {
      const check = snapshot.providerChecks.find((item) => item.providerInstance === session.providerInstance)
      const selection = session.latestModelSelection
      const model = check?.availability?.models.find((item) => item.id === selection.model)
      let selectionReason: string | undefined
      if (!check || check.provider !== session.provider || check.checking || check.error || !check.availability) {
        selectionReason = 'Provider model catalog is unavailable.'
      } else if (
        selection.provider !== session.provider ||
        !model ||
        (selection.effort !== null && !model.efforts.includes(selection.effort))
      ) {
        selectionReason = 'The current model or reasoning effort is unavailable for this provider.'
      }
      sessions[session.id] = {
        next: { selection: { ...selection } },
        queue: session.queue.entries.map((entry) => ({
          id: entry.id,
          text: entry.text,
          options: { selection: { ...entry.modelSelection }, runtimeMode: entry.runtimeMode }
        })),
        paused: session.queue.paused,
        pausedReason: session.queue.pauseReason ?? undefined,
        selectionReason,
        appliedGuidance: [],
        canSteer: false
      }
    }
    state = { sessions }
    if (notify) publish()
  }

  function refused(sessionId: string, commandId: string, error: string): CommandReceipt {
    return { commandId, sessionId, projectId: null, turnId: null, accepted: false, error }
  }

  function unavailable(sessionId: string, commandId: string): CommandReceipt | undefined {
    if (closed) return refused(sessionId, commandId, 'Work control is closed.')
    if (!state.sessions[sessionId]) return refused(sessionId, commandId, 'Session not found.')
    return undefined
  }

  const source: WorkControlSource = {
    read: () => state,
    subscribe(listener) {
      if (closed) return () => {}
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    enqueue(sessionId, text, commandId) {
      const error = unavailable(sessionId, commandId)
      if (error) return Promise.resolve(error)
      const session = state.sessions[sessionId]!
      if (session.selectionReason) return Promise.resolve(refused(sessionId, commandId, session.selectionReason))
      return submit({
        kind: 'queueMessage',
        commandId,
        sessionId,
        text,
        modelSelection: { ...session.next.selection }
      })
    },
    remove(sessionId, messageId, commandId) {
      const error = unavailable(sessionId, commandId)
      return error ? Promise.resolve(error) : submit({ kind: 'removeQueuedMessage', commandId, sessionId, messageId })
    },
    resume(sessionId, commandId) {
      const error = unavailable(sessionId, commandId)
      return error ? Promise.resolve(error) : submit({ kind: 'resumeQueue', commandId, sessionId })
    }
  }

  return {
    ...source,
    update,
    publish,
    close() {
      closed = true
      listeners.clear()
    }
  }
}
