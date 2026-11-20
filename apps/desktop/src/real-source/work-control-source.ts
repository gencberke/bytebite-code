import {
  workTargetKey,
  type WorkControlSource,
  type WorkControlState,
  type WorkModes
} from '../app-source/work-control-source.ts'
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
      const selection = session.nextModelSelection ?? session.latestModelSelection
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
      const latestSteer = session.latestSteer
      const steerableTurnId =
        check?.capabilities.steering && session.latestTurnStatus === 'working' ? session.steerableTurnId : undefined
      sessions[session.id] = {
        catalog,
        next: { selection: { ...selection }, ...modes },
        queue: session.queue.entries.map((entry) => ({
          id: entry.id,
          text: entry.text,
          ...(entry.attachments?.length ? { attachments: entry.attachments } : {}),
          options: { selection: { ...entry.modelSelection }, runtimeMode: entry.runtimeMode, ...entry.workModes }
        })),
        paused: session.queue.paused,
        pausedReason: session.queue.pauseReason ?? undefined,
        selectionReason,
        appliedGuidance: [],
        steerableTurnId,
        canSteer:
          !!steerableTurnId && !(latestSteer?.turnId === steerableTurnId && latestSteer?.status === 'submitting'),
        steer: latestSteer
          ? {
              turnId: latestSteer.turnId,
              text: latestSteer.text,
              status: latestSteer.status,
              reason: latestSteer.reason ?? undefined
            }
          : undefined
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

  async function configureWork(command: Command, followingMode?: Command): Promise<CommandReceipt> {
    const sessionId = workTargetKey('sessionId' in command ? command.sessionId : null)
    if (state.configuring?.[sessionId])
      return refused(sessionId, command.commandId, 'Wait for the work settings change to finish.')
    state = { ...state, configuring: { ...state.configuring, [sessionId]: true } }
    publish()
    try {
      const receipt = await submit(command)
      if (!followingMode) return receipt
      if (!receipt.accepted) return { ...receipt, commandId: followingMode.commandId }
      if (closed)
        return refused(sessionId, followingMode.commandId, 'The next model was saved. Work control is closed.')
      try {
        const modes = await submit(followingMode)
        return modes.accepted
          ? modes
          : { ...modes, error: `The next model was saved. ${modes.error ?? 'The work mode change was rejected.'}` }
      } catch (error) {
        return refused(
          sessionId,
          followingMode.commandId,
          `The next model was saved. The work mode change could not be confirmed: ${String(error)}`
        )
      }
    } finally {
      const { [sessionId]: _finished, ...configuring } = state.configuring ?? {}
      state = { ...state, configuring }
      publish()
    }
  }

  function steer(
    sessionId: string,
    commandId: string,
    expectedTurnId: string,
    input: { kind: 'steerTurn'; text: string } | { kind: 'steerQueuedMessage'; messageId: string }
  ) {
    const error = unavailable(sessionId, commandId)
    if (error) return Promise.resolve(error)
    const current = state.sessions[sessionId]!
    if (!current.canSteer || current.steerableTurnId !== expectedTurnId)
      return Promise.resolve(refused(sessionId, commandId, 'Steering is unavailable for this Turn.'))
    const session = snapshotTarget!.sessions.find((entry) => entry.id === sessionId)!
    return submit({
      ...input,
      commandId,
      sessionId,
      expectedTurnId,
      expectedProviderInstance: session.providerInstance
    })
  }

  const source: WorkControlSource = {
    canConfigureSelection: true,
    read: () => state,
    subscribe(listener) {
      if (closed) return () => {}
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    configureDraft(patch, commandId) {
      if (closed || !state.draft || !state.draftCatalog)
        return Promise.resolve(refused('', commandId, 'Work modes are unavailable.'))
      return configureWork({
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
      const session = snapshotTarget!.sessions.find((entry) => entry.id === sessionId)!
      const expectedProviderInstance = session.providerInstance
      const current = state.sessions[sessionId]!
      let modeCommand: Command | undefined
      if (!patch.selection || patch.runtimeMode !== undefined || patch.interactionMode !== undefined) {
        const { runtimeMode, interactionMode } = current.next
        if (!current.catalog || !runtimeMode || !interactionMode)
          return Promise.resolve(refused(sessionId, commandId, 'Work modes are unavailable.'))
        const modes: WorkModes = {
          runtimeMode: patch.runtimeMode ?? runtimeMode,
          interactionMode: patch.interactionMode ?? interactionMode
        }
        modeCommand = {
          kind: 'configureWorkModes',
          commandId,
          sessionId,
          expectedProviderInstance,
          expectedDraftRevision: null,
          modes
        }
      }
      if (!patch.selection) return configureWork(modeCommand!)
      const check = snapshotTarget!.providerChecks.find((entry) => entry.providerInstance === expectedProviderInstance)
      if (
        !check?.catalogRevision ||
        check.provider !== session.provider ||
        check.checking ||
        check.error ||
        !check.availability
      )
        return Promise.resolve(refused(sessionId, commandId, 'Provider model catalog is unavailable.'))
      return configureWork(
        {
          kind: 'configureSessionModel',
          commandId: modeCommand ? `${commandId}:model` : commandId,
          sessionId,
          expectedProviderInstance,
          expectedCatalogRevision: check.catalogRevision,
          modelSelection: { ...patch.selection }
        },
        modeCommand
      )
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
    steer(sessionId, text, commandId, expectedTurnId) {
      return steer(sessionId, commandId, expectedTurnId, { kind: 'steerTurn', text })
    },
    steerQueued(sessionId, messageId, commandId, expectedTurnId) {
      return steer(sessionId, commandId, expectedTurnId, { kind: 'steerQueuedMessage', messageId })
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
