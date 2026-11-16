import type { WorkControlSource, WorkControlState, WorkModes } from '../app-source/work-control-source'
import type { Command, CommandReceipt, Snapshot } from '../generated/contracts'

/** The engine owns queue state; command receipts do not change this projection. */
export function createRealWorkControlSource(submit: (command: Command) => Promise<CommandReceipt>) {
  let state: WorkControlState = { sessions: {} }
  let closed = false
  let snapshotTarget: Snapshot | undefined
  const listeners = new Set<() => void>()

  function publish() {
    if (!closed) for (const listener of listeners) listener()
  }

  function update(snapshot: Snapshot, notify = true) {
    if (closed) return
    snapshotTarget = snapshot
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
      const catalog = check?.workModeCatalog ?? undefined
      const modes = session.nextWorkModes ?? catalog?.defaultModes
      sessions[session.id] = {
        catalog,
        next: { selection: { ...selection }, ...modes },
        queue: session.queue.entries.map((entry) => ({
          id: entry.id,
          text: entry.text,
          options: { selection: { ...entry.modelSelection }, runtimeMode: entry.runtimeMode, ...entry.workModes }
        })),
        paused: session.queue.paused,
        pausedReason: session.queue.pauseReason ?? undefined,
        selectionReason,
        appliedGuidance: [],
        canSteer: false
      }
    }
    const draftCatalog =
      snapshot.providerChecks.find((check) => check.providerInstance === snapshot.setup?.providerInstance)
        ?.workModeCatalog ?? undefined
    const draft = snapshot.setup?.workModes ?? draftCatalog?.defaultModes
    state = { sessions, draft, draftCatalog, configuring: state.configuring }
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

  async function configureModes(command: Command): Promise<CommandReceipt> {
    if (state.configuring) return refused('', command.commandId, 'Wait for the work mode change to finish.')
    state = { ...state, configuring: true }
    publish()
    try {
      return await submit(command)
    } finally {
      state = { ...state, configuring: false }
      publish()
    }
  }

  const source: WorkControlSource = {
    canConfigureSelection: false,
    read: () => state,
    subscribe(listener) {
      if (closed) return () => {}
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    configureDraft(patch, commandId) {
      if (closed || !state.draft || !state.draftCatalog)
        return Promise.resolve(refused('', commandId, 'Work modes are unavailable.'))
      return configureModes({
        kind: 'configureWorkModes',
        commandId,
        sessionId: null,
        expectedProviderInstance: snapshotTarget!.setup!.providerInstance,
        expectedDraftRevision: snapshotTarget!.setup!.workModeRevision,
        modes: { ...state.draft, ...patch }
      })
    },
    configure(sessionId, patch, commandId) {
      const error = unavailable(sessionId, commandId)
      if (error) return Promise.resolve(error)
      const next = state.sessions[sessionId]!.next
      if (!state.sessions[sessionId]!.catalog || !next.runtimeMode || !next.interactionMode)
        return Promise.resolve(refused(sessionId, commandId, 'Work modes are unavailable.'))
      if (patch.selection)
        return Promise.resolve(refused(sessionId, commandId, 'Changing the model is not supported here.'))
      const modes: WorkModes = {
        runtimeMode: patch.runtimeMode ?? next.runtimeMode,
        interactionMode: patch.interactionMode ?? next.interactionMode
      }
      return configureModes({
        kind: 'configureWorkModes',
        commandId,
        sessionId,
        expectedProviderInstance: snapshotTarget!.sessions.find((session) => session.id === sessionId)!
          .providerInstance,
        expectedDraftRevision: null,
        modes
      })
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
