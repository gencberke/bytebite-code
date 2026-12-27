import { UnconfirmedCommand } from '../app-source/session-source.ts'
import type { Command, CommandReceipt, RemoteAgentCall, SessionControl } from '../generated/contracts'
import type { Reply, Request } from './history-reader'
import { canManageSessions, type RemotePeer } from './peer.ts'
import { uploadMessageFiles } from './upload-message-files.ts'
import { draftRevision, type Launch } from './launch-models.ts'

export function remoteCommands(
  peer: () => RemotePeer,
  request: Request,
  selected: () => Reply<'sessionView'> | undefined,
  children: () => SessionControl[],
  draft: () => Launch | undefined,
  refresh: () => void,
  refreshRefusedStart?: (original: Launch) => Promise<string>,
  files?: (ids: string[], sessionId: string | null) => File[]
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
    const attached = command.kind === 'submitAttachedMessage' ? command : undefined
    const destination = attached?.target
    const sessionId =
      destination && 'sessionId' in destination
        ? destination.sessionId
        : 'sessionId' in command
          ? command.sessionId
          : null
    function result(error: string | null = null): CommandReceipt {
      return { commandId, sessionId, projectId: null, turnId: null, accepted: error === null, error }
    }
    if (command.kind === 'selectSession') return result()
    const current = peer()
    const message =
      command.kind === 'submitAttachedMessage' ||
      command.kind === 'sendMessage' ||
      command.kind === 'queueMessage' ||
      command.kind === 'startSession'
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
      const starting = command.kind === 'startSession' || destination?.kind === 'draft'
      const start = starting ? draft() : undefined
      const expectedDraft =
        command.kind === 'startSession'
          ? command.expectedDraftRevision
          : destination?.kind === 'draft'
            ? destination.expectedDraftRevision
            : null
      let call: RemoteAgentCall = { kind: 'receipt', intentId: commandId }
      if (first) {
        const { text } = command
        if ((!text.trim() && !attached?.attachmentIds.length) || new TextEncoder().encode(text).length > 65536)
          return result('Send a non-empty message of up to 64 KiB.')
        if (
          attached &&
          (!files ||
            !canManageSessions(current) ||
            !attached.attachmentIds.length ||
            attached.skills?.length ||
            destination?.kind === 'steer')
        )
          return result('This computer cannot send these attachments. Review the draft and permissions.')
        if (starting) {
          if (!start?.template || start.control.summary.archive || draftRevision(start) !== expectedDraft)
            return result('Choose and review a session on this computer first.')
          if (start.harnessRevision && !current.features?.includes('launchProviders'))
            return result('Review the harness on the host before sending.')
          if (start.choice && !canManageSessions(current))
            return result('The host must allow this device to choose a model. Review the session settings.')
          call = {
            kind: 'start',
            ...(start.harnessRevision ? { harnessRevision: start.harnessRevision } : {}),
            ...(start.choice ? { selection: start.choice } : {}),
            intentId: commandId,
            sessionId: start.control.sessionId,
            revision: start.revision,
            text
          }
        } else {
          if (!sessionId || view?.control.sessionId !== sessionId) return result('Reopen this session before sending.')
          call = {
            kind: 'send',
            intentId: commandId,
            sessionId,
            revision: view.revision,
            text,
            queue: command.kind === 'queueMessage' || destination?.kind === 'queue'
          }
        }
        if (attached && files) {
          // Capture the exact reviewed revision before any asynchronous file IO.
          // A partial upload cannot start work. Only sending the intent below can.
          const reviewed = call
          const valid = () =>
            canManageSessions(peer()) &&
            (starting
              ? draft() === start
              : selected()?.control.sessionId === sessionId && selected()?.revision === reviewed.revision)
          try {
            call.files = await uploadMessageFiles(request, reviewed, files(attached.attachmentIds, sessionId), valid)
          } catch (error) {
            // Clear any staged bytes. This never dispatches a prompt.
            void request({ kind: 'closeUnseen', intentId: commandId }, 'receipt').catch(() => {})
            return result(error instanceof Error ? error.message : 'Reattach your files before sending.')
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
          if (!starting)
            return result('The host refused this message. Review the refreshed session before sending again.')
          // A failed settings read cannot turn a definitive refusal into an uncertain delivery.
          const unavailable = 'The host did not start a session. Reselect the source session to check its settings.'
          if (!start || draftRevision(start) !== expectedDraft || !refreshRefusedStart) return result(unavailable)
          return result(await refreshRefusedStart(start).catch(() => unavailable))
        }
        if (reply.status !== 'admitted' && reply.status !== 'queued')
          throw new Error(`Receipt ${reply.status}. Verify delivery on the host.`)
        if (starting && !reply.sessionId) throw new Error('The new session was not identified.')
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
