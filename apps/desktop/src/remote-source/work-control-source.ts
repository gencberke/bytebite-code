import type { RemoteModels } from './session-models'
import type { remoteQueueControl } from './queue-actions'
import type { WorkControlSource, WorkControlState } from '../app-source/work-control-source'
import type { CommandReceipt, Snapshot } from '../generated/contracts'
import type { Reply } from './history-reader'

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

export function remoteWorkControl(
  models: RemoteModels,
  queue: ReturnType<typeof remoteQueueControl>,
  manage: () => boolean,
  refresh: (ids: readonly string[]) => void,
  managementReason: () => string | undefined
) {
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
    get canConfigureSelection() {
      return manage()
    },
    async configure(sessionId, patch, commandId) {
      if (!manage())
        return { ...unavailable(sessionId, commandId), error: 'Session controls are unavailable for this connection.' }
      const receipt = await models.configure(sessionId, patch, commandId)
      refresh([sessionId])
      return receipt
    },
    get editCommand() {
      return manage() ? queue.editCommand : undefined
    },
    get steerQueued() {
      return manage() ? queue.steerQueued : undefined
    },
    remove: queue.remove,
    resume: queue.resume
  }
  return {
    source,
    update(
      snapshot: Snapshot,
      view: Reply<'sessionView'> | undefined,
      resumed: boolean,
      draftModels: WorkControlState['draftModels']
    ) {
      const selected = view?.control.summary
      const editableIds = view?.editableQueueIds
      const allowed = new Set(editableIds)
      const sessions: WorkControlState['sessions'] = Object.create(null)
      const model = selected && models.read(selected.id)
      const editable = manage()
      // Overview rows deliberately omit queue contents. Only this pane's
      // adopted SessionView can reconcile its edits, never a sidebar update.
      if (selected) {
        const row = selected
        const previous = state.sessions[row.id]
        const available = model?.catalog
        const steerable = editable && row.steerableTurnId && !row.steeringUnavailable
        sessions[row.id] = {
          models: available?.models,
          // Keep the permission visible across turn revisions only if this view
          // still names the very same host policy.
          permission:
            available?.revision === view?.revision || available?.permission?.label === view?.template?.mode
              ? available?.permission
              : undefined,
          supportsAttachments: editable && available?.supportsAttachments,
          modelDisabledReason:
            managementReason() ??
            model?.error ??
            available?.reason ??
            (model?.loading && !available ? 'Loading models…' : undefined),
          next: { selection: row.nextModelSelection ?? row.latestModelSelection, ...row.nextWorkModes },
          partialQueue: editableIds === undefined,
          queue: row.queue.entries.map((entry) => ({
            id: entry.id,
            readOnlyReason: allowed.has(entry.id) ? undefined : 'Manage this message on the host computer.',
            text: entry.text,
            senderSessionId: entry.senderSessionId,
            childRequest: entry.childRequest,
            childRequestId: entry.childRequestId,
            backgroundTaskId: entry.backgroundTaskId,
            delegatedTaskResult: !!entry.delegatedTaskIds,
            options: { selection: entry.modelSelection, runtimeMode: entry.runtimeMode, ...entry.workModes }
          })),
          paused: row.queue.paused,
          unpaused: (previous?.unpaused ?? 0) + (resumed || (previous?.paused && !row.queue.paused) ? 1 : 0),
          pausedReason: row.queue.pauseReason ?? undefined,
          appliedGuidance: [],
          canSteer: !!steerable,
          providerSteers: !!steerable,
          steerableTurnId: steerable ? (row.steerableTurnId ?? undefined) : undefined
        }
      }
      state = {
        sessions,
        draft: snapshot.draft?.workModes ?? undefined,
        draftModels,
        configuring: selected && model?.configuring ? { [selected.id]: true } : undefined
      }
    },
    publish() {
      for (const listener of listeners) listener()
    }
  }
}
