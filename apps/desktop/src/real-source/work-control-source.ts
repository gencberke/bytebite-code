import {
  workTargetKey,
  type BuiltCommand,
  type WorkControlSource,
  type WorkControlState,
  type WorkModes
} from '../app-source/work-control-source.ts'
import type {
  Command,
  CommandReceipt,
  EngineEvent,
  ProviderCheck,
  SessionSummary,
  SkillSelection,
  Snapshot
} from '../generated/contracts'

type SessionWork = WorkControlState['sessions'][string]

function projectWork(
  session: SessionSummary,
  check: ProviderCheck | undefined,
  previous: SessionWork | undefined
): SessionWork {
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
  const offered = check?.workModeCatalog ?? undefined
  const modes = session.nextWorkModes ?? offered?.defaultModes
  // Show a legacy Ask selection truthfully until the user leaves it.
  const catalog =
    session.delegatedBy && offered
      ? {
          ...offered,
          runtimeModes: offered.runtimeModes.filter(
            (mode) => mode.level !== 'approval-required' || mode.id === modes?.runtimeMode
          )
        }
      : offered
  const latestSteer = session.latestSteer
  const providerSteers = check?.capabilities.steering && !session.steeringUnavailable
  const steerableTurnId = providerSteers && session.latestTurnStatus === 'working' ? session.steerableTurnId : undefined
  return {
    catalog,
    next: { selection: { ...selection }, ...modes },
    queue: session.queue.entries.map((entry) => ({
      id: entry.id,
      text: entry.text,
      ...(entry.senderSessionId ? { senderSessionId: entry.senderSessionId } : {}),
      ...(entry.backgroundTaskId ? { backgroundTaskId: entry.backgroundTaskId } : {}),
      ...(entry.delegatedTaskIds ? { delegatedTaskResult: true } : {}),
      ...(entry.childRequestId ? { childRequestId: entry.childRequestId } : {}),
      ...(entry.childRequest ? { childRequest: entry.childRequest } : {}),
      ...(entry.attachments?.length ? { attachments: entry.attachments } : {}),
      ...(entry.skills?.length ? { skills: entry.skills } : {}),
      options: { selection: { ...entry.modelSelection }, runtimeMode: entry.runtimeMode, ...entry.workModes }
    })),
    paused: session.queue.paused,
    pausedReason: session.queue.pauseReason ?? undefined,
    unpaused: (previous?.unpaused ?? 0) + (previous?.paused && !session.queue.paused ? 1 : 0),
    selectionReason,
    appliedGuidance: [],
    steerableTurnId,
    ...(check ? { providerSteers } : {}),
    ...(check?.capabilities.imageSteering && check.capabilities.attachments
      ? { imageSteeringInstance: session.providerInstance }
      : {}),
    canSteer: !!steerableTurnId && !(latestSteer?.turnId === steerableTurnId && latestSteer?.status === 'submitting'),
    steer: latestSteer
      ? {
          turnId: latestSteer.turnId,
          itemId: latestSteer.itemId,
          ...(latestSteer.queueMessageId ? { queueMessageId: latestSteer.queueMessageId } : {}),
          text: latestSteer.text,
          status: latestSteer.status,
          reason: latestSteer.reason ?? undefined
        }
      : undefined
  }
}

/** The engine owns queue state; command receipts do not change this projection. */
export function createRealWorkControlSource(submit: (command: Command) => Promise<CommandReceipt>) {
  let state: WorkControlState = { sessions: {} }
  let closed = false
  let snapshotTarget: Snapshot | undefined
  const listeners = new Set<() => void>()

  function publish() {
    if (!closed) for (const listener of listeners) listener()
  }

  function update(snapshot: Snapshot, notify = true, change?: EngineEvent['update']) {
    if (closed) return
    const previous = snapshotTarget
    snapshotTarget = snapshot
    // An event-derived snapshot can change only its named Session, unless the
    // catalog changed. A fresh connection replaces the complete projection.
    const reuse = change && previous && previous.providerChecks === snapshot.providerChecks
    const changedSession = change?.kind === 'sessionChanged' ? change.session.id : undefined
    let sessions = state.sessions
    if (!reuse || previous.sessions !== snapshot.sessions) {
      const checks = new Map(snapshot.providerChecks.map((check) => [check.providerInstance, check]))
      sessions = {}
      for (const session of snapshot.sessions) {
        const existing = reuse && session.id !== changedSession ? state.sessions[session.id] : undefined
        sessions[session.id] =
          existing ?? projectWork(session, checks.get(session.providerInstance), state.sessions[session.id])
      }
    }
    const draftCatalog =
      snapshot.providerChecks.find((check) => check.providerInstance === snapshot.draft?.providerInstance)
        ?.workModeCatalog ?? undefined
    const draft = snapshot.draft?.workModes ?? draftCatalog?.defaultModes
    if (sessions === state.sessions && draft === state.draft && draftCatalog === state.draftCatalog) return false
    state = { sessions, draft, draftCatalog, configuring: state.configuring }
    if (notify) publish()
    return true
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

  function steerCommand(
    sessionId: string,
    commandId: string,
    expectedTurnId: string,
    input:
      { kind: 'steerTurn'; text: string; skills?: SkillSelection[] } | { kind: 'steerQueuedMessage'; messageId: string }
  ): BuiltCommand {
    const error = unavailable(sessionId, commandId)
    if (error) return { refused: error }
    const current = state.sessions[sessionId]!
    const session = snapshotTarget!.sessions.find((entry) => entry.id === sessionId)!
    if (!current.canSteer || current.steerableTurnId !== expectedTurnId)
      return { refused: refused(sessionId, commandId, 'Steering is unavailable for this turn.') }
    return {
      command: {
        ...input,
        commandId,
        sessionId,
        expectedTurnId,
        expectedProviderInstance: session.providerInstance
      }
    }
  }

  function queueCommand(sessionId: string, text: string, commandId: string, stoppingTurnId?: string): BuiltCommand {
    const error = unavailable(sessionId, commandId)
    if (error) return { refused: error }
    const session = state.sessions[sessionId]!
    if (session.selectionReason) return { refused: refused(sessionId, commandId, session.selectionReason) }
    return {
      command: {
        kind: 'queueMessage',
        commandId,
        sessionId,
        text,
        modelSelection: { ...session.next.selection },
        ...(stoppingTurnId && { stoppingTurnId })
      }
    }
  }

  const dispatch = (built: BuiltCommand) =>
    'command' in built ? submit(built.command) : Promise.resolve(built.refused)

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
        expectedProviderInstance: snapshotTarget!.draft!.providerInstance,
        expectedDraftRevision: snapshotTarget!.draft!.workModeRevision,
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
    queueCommand,
    steerCommand: (sessionId, text, commandId, expectedTurnId, skills) =>
      steerCommand(sessionId, commandId, expectedTurnId, { kind: 'steerTurn', text, ...(skills ? { skills } : {}) }),
    steerQueued: (sessionId, messageId, commandId, expectedTurnId) =>
      dispatch(steerCommand(sessionId, commandId, expectedTurnId, { kind: 'steerQueuedMessage', messageId })),
    editCommand(sessionId, messageId, text, attachmentIds, commandId, skills) {
      const error = unavailable(sessionId, commandId)
      if (error) return { refused: error }
      return {
        command: {
          kind: 'editQueuedMessage',
          commandId,
          sessionId,
          messageId,
          text,
          attachmentIds: [...attachmentIds],
          ...(skills ? { skills } : {})
        }
      }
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
