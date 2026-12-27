import type { BuiltCommand } from '../app-source/work-control-source'
import type {
  Command,
  CommandReceipt,
  RemoteAgentCall,
  RemoteQueueAction,
  SkillSelection
} from '../generated/contracts'
import type { Request } from './history-reader'
import { canManageSessions, type RemotePeer } from './peer.ts'

export type RemoteQueueControlContext = {
  request: Request
  peer: () => RemotePeer
  /** The exact SessionView revision the user was shown. */
  revision: (sessionId: string) => string | undefined
  /** The projected text shown for this queued entry, or undefined when it is gone. */
  expectedText: (sessionId: string, entryId: string) => string | undefined
  turn: (sessionId: string) => string | undefined
  /** Ask the Session source to reload authoritative state after an attempt. */
  refresh: (resumedSessionId?: string) => void
}

export function editQueueAction(entryId: string, expectedText: string, text: string): RemoteQueueAction {
  return { kind: 'edit', entryId, expectedText, text }
}

export function removeQueueAction(entryId: string, expectedText: string): RemoteQueueAction {
  return { kind: 'remove', entryId, expectedText }
}

export function resumeQueueAction(): RemoteQueueAction {
  return { kind: 'resume' }
}

export function steerQueueAction(entryId: string, expectedText: string): RemoteQueueAction {
  return { kind: 'steer', entryId, expectedText }
}

export function queueActionCall(
  sessionId: string,
  revision: string,
  intentId: string,
  action: RemoteQueueAction
): RemoteAgentCall {
  return { kind: 'queueAction', sessionId, revision, intentId, action }
}

function receipt(sessionId: string, commandId: string, error?: string): CommandReceipt {
  return {
    commandId,
    sessionId,
    projectId: null,
    turnId: null,
    accepted: error === undefined,
    error: error ?? null
  }
}

function actionError(action: RemoteQueueAction): string | undefined {
  if (action.kind !== 'edit') return
  if (!action.text.trim()) return 'Enter a message.'
  if (new TextEncoder().encode(action.text).length > 65536) return 'Use a message of up to 64 KiB.'
  return
}

/**
 * Submit one remote queue mutation against the host revision that was shown.
 * The engine fences the mutation by that revision, the entry's expected text
 * and the intent ID, so a stale or repeated request cannot apply twice.
 */
export async function submitRemoteQueueAction(
  context: RemoteQueueControlContext,
  sessionId: string,
  commandId: string,
  action: RemoteQueueAction
): Promise<CommandReceipt> {
  const current = context.peer()
  if (!current.online) return receipt(sessionId, commandId, 'Wait for this computer to reconnect.')
  if (!canManageSessions(current))
    return receipt(sessionId, commandId, 'This connection does not have permission to manage the queue.')
  const invalid = actionError(action)
  if (invalid) return receipt(sessionId, commandId, invalid)
  const revision = context.revision(sessionId)
  if (!revision) return receipt(sessionId, commandId, 'Reopen this session before changing its queue.')
  let accepted = false
  try {
    await context.request(queueActionCall(sessionId, revision, commandId, action), 'accepted')
    accepted = true
    return receipt(sessionId, commandId)
  } catch (error) {
    const message =
      error instanceof Error && error.message
        ? error.message
        : typeof error === 'string' && error
          ? error
          : 'The host could not complete this queue action.'
    return receipt(sessionId, commandId, message)
  } finally {
    context.refresh(accepted && action.kind === 'resume' ? sessionId : undefined)
  }
}

/**
 * Helpers for building remote queue management into `remoteWorkControl`.
 * Queue mutation methods reject missing projected text locally; the host
 * rejects hidden metadata, truncated entries and concurrent edits as well.
 * `editCommand` returns the existing local command shape so ComposerFlow can
 * reuse its edit/recovery UI; wire `submitCommand` ahead of `remoteCommands`
 * so that shape becomes a QueueAction instead of a local command.
 */
export function remoteQueueControl(context: RemoteQueueControlContext) {
  const pendingEdits = new Map<string, { sessionId: string; action: RemoteQueueAction }>()

  function remember(commandId: string, sessionId: string, action: RemoteQueueAction) {
    if (pendingEdits.size >= 128) {
      const oldest = pendingEdits.keys().next().value
      if (oldest !== undefined) pendingEdits.delete(oldest)
    }
    pendingEdits.set(commandId, { sessionId, action })
  }

  function expected(sessionId: string, entryId: string): string | undefined {
    const text = context.expectedText(sessionId, entryId)
    return typeof text === 'string' ? text : undefined
  }

  function edit(sessionId: string, entryId: string, expectedText: string, text: string, commandId: string) {
    return submitRemoteQueueAction(context, sessionId, commandId, editQueueAction(entryId, expectedText, text))
  }

  function steer(sessionId: string, entryId: string, expectedText: string, commandId: string) {
    return submitRemoteQueueAction(context, sessionId, commandId, steerQueueAction(entryId, expectedText))
  }

  function editCommand(
    sessionId: string,
    messageId: string,
    text: string,
    attachmentIds: string[],
    commandId: string,
    skills?: SkillSelection[],
    originalText?: string
  ): BuiltCommand {
    if (attachmentIds.length || skills?.length)
      return {
        refused: receipt(
          sessionId,
          commandId,
          'Queued attachments and Skills can only be changed on the host computer.'
        )
      }
    const expectedText = expected(sessionId, messageId)
    if (expectedText === undefined)
      return {
        refused: receipt(sessionId, commandId, 'This queued message is no longer waiting. Refresh the queue.')
      }
    if (originalText !== undefined && expectedText !== originalText)
      return { refused: receipt(sessionId, commandId, 'This queued message changed. Review it before editing again.') }
    const action = editQueueAction(messageId, expectedText, text)
    const invalid = actionError(action)
    if (invalid) return { refused: receipt(sessionId, commandId, invalid) }
    remember(commandId, sessionId, action)
    return {
      command: {
        kind: 'editQueuedMessage',
        commandId,
        sessionId,
        messageId,
        text,
        attachmentIds: []
      }
    }
  }

  function remove(sessionId: string, messageId: string, commandId: string) {
    const expectedText = expected(sessionId, messageId)
    if (expectedText === undefined)
      return Promise.resolve(
        receipt(sessionId, commandId, 'This queued message is no longer waiting. Refresh the queue.')
      )
    return submitRemoteQueueAction(context, sessionId, commandId, removeQueueAction(messageId, expectedText))
  }

  function resume(sessionId: string, commandId: string) {
    return submitRemoteQueueAction(context, sessionId, commandId, resumeQueueAction())
  }

  function steerQueued(sessionId: string, messageId: string, commandId: string, expectedTurnId: string) {
    if (expectedTurnId !== context.turn(sessionId))
      return Promise.resolve(receipt(sessionId, commandId, 'This turn no longer accepts steering.'))
    const expectedText = expected(sessionId, messageId)
    if (expectedText === undefined)
      return Promise.resolve(
        receipt(sessionId, commandId, 'This queued message is no longer waiting. Refresh the queue.')
      )
    return steer(sessionId, messageId, expectedText, commandId)
  }

  function submitCommand(command: Command): Promise<CommandReceipt> | undefined {
    if (command.kind === 'editQueuedMessage') {
      const pending = pendingEdits.get(command.commandId)
      pendingEdits.delete(command.commandId)
      if (command.attachmentIds.length || command.skills?.length)
        return Promise.resolve(
          receipt(
            command.sessionId,
            command.commandId,
            'Queued attachments and Skills can only be changed on the host computer.'
          )
        )
      if (pending && pending.sessionId === command.sessionId) {
        return submitRemoteQueueAction(context, command.sessionId, command.commandId, pending.action)
      }
      const expectedText = expected(command.sessionId, command.messageId)
      if (expectedText === undefined)
        return Promise.resolve(
          receipt(command.sessionId, command.commandId, 'This queued message is no longer waiting. Refresh the queue.')
        )
      return edit(command.sessionId, command.messageId, expectedText, command.text, command.commandId)
    }
    if (command.kind === 'removeQueuedMessage') return remove(command.sessionId, command.messageId, command.commandId)
    if (command.kind === 'resumeQueue') return resume(command.sessionId, command.commandId)
    if (command.kind === 'steerQueuedMessage') {
      const expectedText = expected(command.sessionId, command.messageId)
      if (expectedText === undefined)
        return Promise.resolve(
          receipt(command.sessionId, command.commandId, 'This queued message is no longer waiting. Refresh the queue.')
        )
      return steerQueued(command.sessionId, command.messageId, command.commandId, command.expectedTurnId)
    }
    return undefined
  }

  return {
    editCommand,
    remove,
    resume,
    steerQueued,
    submitCommand,
    submit: (sessionId: string, commandId: string, action: RemoteQueueAction) =>
      submitRemoteQueueAction(context, sessionId, commandId, action)
  }
}
