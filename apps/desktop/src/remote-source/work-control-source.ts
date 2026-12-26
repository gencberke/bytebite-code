import type { WorkControlSource, WorkControlState } from '../app-source/work-control-source'
import type { CommandReceipt, Snapshot, SessionSummary } from '../generated/contracts'

function unavailable(sessionId: string, commandId: string): CommandReceipt {
  return {
    sessionId,
    commandId,
    accepted: false,
    projectId: null,
    turnId: null,
    error: 'Manage the queue on the host computer.'
  }
}

export function remoteWorkControl() {
  let state: WorkControlState = { sessions: {} }
  const listeners = new Set<() => void>()
  const source: WorkControlSource = {
    read: () => state,
    subscribe(listener) {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    queueCommand(sessionId, text, commandId, stoppingTurnId) {
      const work = state.sessions[sessionId]
      if (!work) return { refused: unavailable(sessionId, commandId) }
      return {
        command: {
          kind: 'queueMessage',
          sessionId,
          commandId,
          text,
          modelSelection: work.next.selection,
          stoppingTurnId
        }
      }
    },
    remove: async (sessionId, _, commandId) => unavailable(sessionId, commandId),
    resume: async (sessionId, commandId) => unavailable(sessionId, commandId)
  }
  return {
    source,
    update(snapshot: Snapshot, selected?: SessionSummary) {
      const sessions: WorkControlState['sessions'] = Object.create(null)
      for (const summary of snapshot.sessions) {
        const row = selected?.id === summary.id ? selected : summary
        sessions[row.id] = {
          next: { selection: row.nextModelSelection ?? row.latestModelSelection, ...row.nextWorkModes },
          queue: row.queue.entries.map((entry) => ({
            id: entry.id,
            text: entry.text,
            senderSessionId: entry.senderSessionId,
            childRequest: entry.childRequest,
            childRequestId: entry.childRequestId,
            backgroundTaskId: entry.backgroundTaskId,
            delegatedTaskResult: !!entry.delegatedTaskIds,
            options: { selection: entry.modelSelection, runtimeMode: entry.runtimeMode, ...entry.workModes }
          })),
          paused: row.queue.paused,
          pausedReason: row.queue.pauseReason ?? undefined,
          appliedGuidance: [],
          canSteer: false
        }
      }
      state = { sessions, draft: snapshot.draft?.workModes ?? undefined }
    },
    publish() {
      for (const listener of listeners) listener()
    }
  }
}
