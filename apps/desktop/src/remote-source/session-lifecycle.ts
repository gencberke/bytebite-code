import type {
  ArchiveDelegatedTasks,
  Command,
  CommandReceipt,
  RemoteAgentCall,
  RemoteSessionAction
} from '../generated/contracts'
import type { Request } from './history-reader'
import type { RemotePeer } from './peer'

export const SESSION_TITLE_LIMIT = 512

const intentPattern = /^[A-Za-z0-9_-]{1,128}$/

export interface RemoteSessionActionSender {
  /** Online, with Operate permission and a host that negotiated lifecycle actions. */
  available(): boolean
  intentId(): string
  /** One explicit action bound to the peer and exact Session. Safe to retry with the same intent ID. */
  send(sessionId: string, intentId: string, action: RemoteSessionAction): Promise<CommandReceipt>
}

export interface RemoteSessionLifecycle extends RemoteSessionActionSender {
  /**
   * Turns the menu's Rename, Pin and Mark unread commands into Session actions.
   * Returns undefined for any other command so the caller keeps its own handling.
   */
  submit(command: Command, options?: { archived?: boolean }): Promise<CommandReceipt | undefined>
  archive(sessionId: string): Promise<CommandReceipt>
  archiveWithDelegatedTasks(sessionId: string, tasks: ArchiveDelegatedTasks): Promise<CommandReceipt>
  cancelArchiveWait(sessionId: string): Promise<CommandReceipt>
  restore(sessionId: string): Promise<CommandReceipt>
}

export function sessionCommandAction(command: Command):
  | {
      sessionId: string
      intentId: string
      action: RemoteSessionAction
    }
  | undefined {
  switch (command.kind) {
    case 'renameSession':
      return {
        sessionId: command.sessionId,
        intentId: command.commandId,
        action: { kind: 'rename', title: command.title }
      }
    case 'pinSession':
      return {
        sessionId: command.sessionId,
        intentId: command.commandId,
        action: { kind: 'pin', pinned: command.pinned }
      }
    case 'markSession':
      return {
        sessionId: command.sessionId,
        intentId: command.commandId,
        action: { kind: 'markUnread', unread: command.unread }
      }
    default:
      return undefined
  }
}

function refusal(intentId: string, sessionId: string, error: string): CommandReceipt {
  return {
    commandId: intentId,
    projectId: null,
    sessionId,
    turnId: null,
    accepted: false,
    error
  }
}

function validIntent(intentId: string) {
  return intentPattern.test(intentId)
}

function actionError(sessionId: string, action: RemoteSessionAction): string | undefined {
  if (!sessionId) return 'Choose a session on the host.'
  if (action.kind === 'rename' && [...action.title].length > SESSION_TITLE_LIMIT)
    return `Session titles are limited to ${SESSION_TITLE_LIMIT} characters.`
  return undefined
}

function checkedReceipt(
  receipt: CommandReceipt,
  sessionId: string,
  intentId: string,
  action: RemoteSessionAction
): CommandReceipt {
  const match =
    action.kind === 'fork' && receipt.accepted
      ? !!receipt.sessionId && receipt.sessionId !== sessionId
      : receipt.sessionId === sessionId
  if (receipt.commandId !== intentId || !match) throw new Error('The host returned a different receipt.')
  return receipt
}

export function createRemoteSessionLifecycle(deps: {
  peer: () => RemotePeer
  request: Request
  /** The connection owner supplies capability negotiation for older hosts. */
  supported?: () => boolean
  applied?: (sessionId: string) => void
  intent?: () => string
}): RemoteSessionLifecycle {
  const supported = deps.supported ?? (() => true)
  const makeIntent = deps.intent ?? (() => crypto.randomUUID())

  function unavailable(): string | undefined {
    const peer = deps.peer()
    if (!peer.online) return 'Wait for this computer to reconnect.'
    if (!peer.scopes.includes('read') || !peer.scopes.includes('operate'))
      return 'This connection does not have permission for this action.'
    if (!supported()) return 'Update ByteBite Code on the host computer to manage sessions.'
    return undefined
  }

  async function send(sessionId: string, intentId: string, action: RemoteSessionAction): Promise<CommandReceipt> {
    const denied = unavailable()
    if (denied) return refusal(intentId, sessionId, denied)
    if (!validIntent(intentId)) return refusal(intentId, sessionId, 'Use a valid action ID.')
    const invalid = actionError(sessionId, action)
    if (invalid) return refusal(intentId, sessionId, invalid)
    const call: RemoteAgentCall = { kind: 'sessionAction', sessionId, intentId, action }
    const reply = await deps.request(call, 'sessionAction')
    const receipt = checkedReceipt(reply.receipt, sessionId, intentId, action)
    if (receipt.accepted) deps.applied?.(sessionId)
    return receipt
  }

  const lifecycle: RemoteSessionLifecycle = {
    available: () => unavailable() === undefined,
    intentId: makeIntent,
    send,
    async submit(command, options) {
      const mapped = sessionCommandAction(command)
      if (!mapped) return undefined
      const denied = unavailable()
      if (denied) return refusal(mapped.intentId, mapped.sessionId, denied)
      if (options?.archived) return refusal(mapped.intentId, mapped.sessionId, 'Archived sessions are read-only.')
      return send(mapped.sessionId, mapped.intentId, mapped.action)
    },
    archive: (sessionId) => send(sessionId, makeIntent(), { kind: 'archive' }),
    archiveWithDelegatedTasks: (sessionId, tasks) =>
      send(sessionId, makeIntent(), { kind: 'archiveWithDelegatedTasks', tasks }),
    cancelArchiveWait: (sessionId) => send(sessionId, makeIntent(), { kind: 'cancelArchiveWait' }),
    restore: (sessionId) => send(sessionId, makeIntent(), { kind: 'restore' })
  }
  return lifecycle
}
