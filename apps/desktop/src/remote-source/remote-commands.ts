import { UnconfirmedCommand } from '../app-source/session-source.ts'
import type { Command, CommandReceipt, RemoteAgentCall, SessionControl } from '../generated/contracts'
import type { Reply, Request } from './history-reader'
import type { RemotePeer } from './peer'

export function remoteCommands(
  peer: () => RemotePeer,
  request: Request,
  selected: () => Reply<'sessionView'> | undefined,
  children: () => SessionControl[],
  draft: () => Reply<'sessionView'> | undefined,
  refresh: () => void,
  refreshRefusedStart?: (original: Reply<'sessionView'>) => Promise<string>
) {
  // The composer saves a command before dispatch. Only a newly minted ID may
  // admit work. A retry checks delivery and can close an ID that never reached
  // the host. Neither operation carries the original message or launches work.
  const fresh = new Set<string>()
  function commandId() {
    const id = crypto.randomUUID()
    if (fresh.size >= 128) fresh.delete(fresh.values().next().value!)
    fresh.add(id)
    return id
  }
  async function submit(command: Command): Promise<CommandReceipt> {
    const { commandId } = command
    const first = fresh.delete(commandId)
    const sessionId = 'sessionId' in command ? command.sessionId : null
    function result(error: string | null = null): CommandReceipt {
      return { commandId, sessionId, projectId: null, turnId: null, accepted: error === null, error }
    }
    if (command.kind === 'selectSession') return result()
    const current = peer()
    const message = command.kind === 'sendMessage' || command.kind === 'queueMessage' || command.kind === 'startSession'
    const scope = command.kind === 'answerRequest' || command.kind === 'answerQuestion' ? 'respond' : 'operate'
    if (!current.online || !current.scopes.includes(scope)) {
      const reason = current.online
        ? 'This connection does not have permission for this action.'
        : 'Wait for this computer to reconnect.'
      if (message && !first) throw new UnconfirmedCommand(command, new Error(reason))
      return result(reason)
    }
    const view = selected()
    const target =
      view?.control.sessionId === sessionId ? view.control : children().find((c) => c.sessionId === sessionId)
    // A retried message looks up an existing receipt even after the session was archived.
    if (target?.summary.archive && (!message || first)) return result('Archived sessions are read-only.')
    if (message) {
      const start = command.kind === 'startSession' ? draft() : undefined
      let call: RemoteAgentCall = { kind: 'receipt', intentId: commandId }
      if (first) {
        const { text } = command
        if (!text.trim() || new TextEncoder().encode(text).length > 65536)
          return result('Send a non-empty message of up to 64 KiB.')
        if (command.kind === 'startSession') {
          if (!start?.template || start.control.summary.archive || start.revision !== command.expectedDraftRevision)
            return result('Choose and review a session on this computer first.')
          call = {
            kind: 'start',
            intentId: commandId,
            sessionId: start.control.sessionId,
            revision: start.revision,
            text
          }
        } else {
          if (view?.control.sessionId !== command.sessionId) return result('Reopen this session before sending.')
          call = {
            kind: 'send',
            intentId: commandId,
            sessionId: command.sessionId,
            revision: view.revision,
            text,
            queue: command.kind === 'queueMessage'
          }
        }
      }
      try {
        let reply = await request(call, 'receipt')
        if (!first && reply.intentId === commandId && reply.status === 'uncertain') {
          reply = await request({ kind: 'closeUnseen', intentId: commandId }, 'receipt')
        }
        if (reply.intentId !== commandId) throw new Error('The host returned a different receipt.')
        if (reply.status === 'closedUnseen')
          return result('The host closed this undelivered attempt. Review your draft and send it again when ready.')
        if (reply.status === 'refused') {
          if (command.kind !== 'startSession')
            return result('The host refused this message. Review the refreshed session before sending again.')
          // A failed settings read cannot turn a definitive refusal into an uncertain delivery.
          const unavailable = 'The host did not start a session. Reselect the source session to check its settings.'
          if (!start || start.revision !== command.expectedDraftRevision || !refreshRefusedStart)
            return result(unavailable)
          return result(await refreshRefusedStart(start).catch(() => unavailable))
        }
        if (reply.status !== 'admitted' && reply.status !== 'queued')
          throw new Error(`Receipt ${reply.status}. Verify delivery on the host.`)
        if (command.kind === 'startSession' && !reply.sessionId) throw new Error('The new session was not identified.')
        return { ...result(), sessionId: reply.sessionId ?? sessionId, turnId: reply.turnId }
      } catch (error) {
        throw new UnconfirmedCommand(command, error)
      } finally {
        refresh()
      }
    }
    let call: RemoteAgentCall
    if (command.kind === 'interrupt') {
      call = { kind: 'stop', sessionId: command.sessionId, turnId: command.turnId }
    } else if (command.kind === 'answerRequest' || command.kind === 'answerQuestion') {
      const { sessionId, requestId } = command
      const pending = target?.pendingRequests.find((r) => r.id === requestId)
      if (!pending || pending.status !== 'pending' || pending.uncertain || pending.responseSubmitted)
        return result('This request is no longer actionable.')
      const { turnId } = pending
      call =
        command.kind === 'answerRequest'
          ? { kind: 'approve', sessionId, turnId, requestId, optionId: command.optionId }
          : { kind: 'answer', sessionId, turnId, requestId, answers: command.answers }
    } else return result('This action is only available on the host computer.')
    try {
      await request(call, 'accepted')
      return result()
    } finally {
      refresh()
    }
  }
  return { commandId, submit }
}
