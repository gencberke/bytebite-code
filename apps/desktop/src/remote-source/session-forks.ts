import type { Command } from '../generated/contracts'
import type { Reply, Request } from './history-reader'
import type { RemoteSessionActionSender } from './session-lifecycle'

type Ticket = { intentId: string; revision: string }
type Fork = Extract<Command, { kind: 'createFork' }>

/** One recoverable request per pairing and fork point. Only an explicit click
 * checks it again. Neither an intervening model change nor a new host epoch
 * can silently turn an uncertain branch into a second one. */
export function remoteForks(scope: string, request: Request, invalidate: (ids: string[]) => void) {
  const memory = new Map<string, Ticket>()
  const prefix = 'bytebite.remote.' + JSON.stringify(scope) + ':fork.v1:'
  function pending(key: string, fresh: Ticket) {
    const previous = memory.get(key)
    if (previous) return previous
    if (typeof window !== 'undefined') {
      try {
        const value = window.localStorage.getItem(key)
        if (value !== null) {
          const stored = JSON.parse(value) as Ticket
          if (
            typeof stored?.intentId !== 'string' ||
            !/^[a-zA-Z0-9_-]{1,128}$/.test(stored.intentId) ||
            typeof stored.revision !== 'string' ||
            !stored.revision ||
            stored.revision.length > 256
          )
            throw new Error()
          return { intentId: stored.intentId, revision: stored.revision }
        }
        window.localStorage.setItem(key, JSON.stringify(fresh))
      } catch {
        throw new Error('Cannot save the fork request on this device. Check local storage and try again.')
      }
    }
    memory.set(key, fresh)
    return fresh
  }
  function forget(key: string, intent: string) {
    if (memory.get(key)?.intentId === intent) memory.delete(key)
    if (typeof window === 'undefined') return
    try {
      const value = window.localStorage.getItem(key)
      if (value && JSON.parse(value).intentId === intent) window.localStorage.removeItem(key)
    } catch {
      // A later check of the same receipt is safe.
    }
  }
  return async (command: Fork, lifecycle: RemoteSessionActionSender, view?: Reply<'sessionView'>) => {
    const { sessionId, commandId } = command
    const reviewed = view ?? (await request({ kind: 'sessionView', sessionId }, 'sessionView'))
    if (
      !lifecycle.available() ||
      reviewed.control.sessionId !== sessionId ||
      reviewed.control.summary.id !== sessionId ||
      !reviewed.control.summary.remoteFork?.available ||
      !reviewed.template
    )
      throw new Error('This response cannot be forked on the host.')
    // The Session menu and the inline action can name the same response.
    // Freeze that point before saving an intent or sending the command.
    const { latestTurn, summary } = reviewed.control
    const turnId = command.turnId ?? (latestTurn?.status === 'completed' ? latestTurn.id : summary.earlierForkPoint)
    if (!turnId) throw new Error('This response cannot be forked on the host.')
    const key = prefix + JSON.stringify([sessionId, turnId])
    const ticket = pending(key, { intentId: commandId, revision: reviewed.revision })
    try {
      const receipt = await lifecycle.send(sessionId, ticket.intentId, {
        kind: 'fork',
        revision: ticket.revision,
        turnId
      })
      if (receipt.accepted && receipt.sessionId) {
        const child = await request(
          { kind: 'sessionChanges', sessionId: receipt.sessionId, epoch: reviewed.control.epoch, after: null },
          'sessionView'
        )
        const lineage = child.control.summary.fork
        if (
          child.control.sessionId !== receipt.sessionId ||
          child.control.summary.id !== receipt.sessionId ||
          lineage?.sourceId !== sessionId ||
          lineage.turnId !== turnId
        )
          throw new Error('The host returned a different session.')
        invalidate([receipt.sessionId])
      }
      forget(key, ticket.intentId)
      return { ...receipt, commandId }
    } catch {
      throw new Error('Could not confirm the fork. Choose Fork again to check the same request.')
    }
  }
}
