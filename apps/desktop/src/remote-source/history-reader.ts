import type { HistoryReader } from '../app-source/history-reader'
import type { EngineEvent, RemoteAgentCall, RemoteAgentReply } from '../generated/contracts'

export type Reply<K extends RemoteAgentReply['kind']> = Extract<RemoteAgentReply, { kind: K }>
export type Request = <K extends RemoteAgentReply['kind']>(call: RemoteAgentCall, kind: K) => Promise<Reply<K>>

function continuous(events: EngineEvent[], sessionId: string, after: number, through: number) {
  let previous = after
  return (
    events.length <= 512 &&
    events.every(({ sequence, update }) => {
      if (!Number.isInteger(sequence) || sequence <= previous || sequence > through) return false
      previous = sequence
      if (!('sessionId' in update) || update.sessionId !== sessionId) return false
      switch (update.kind) {
        case 'itemChanged':
          return update.item.sessionId === sessionId
        case 'turnChanged':
          return update.turn.sessionId === sessionId
        case 'contentAppended':
          return true
        case 'requestChanged':
          return !update.request
        default:
          return false
      }
    })
  )
}

export function remoteHistory(
  request: Request,
  remember: (view: Reply<'sessionView'>) => void,
  liveEpoch?: () => string | undefined
): HistoryReader {
  async function read(sessionId: string, epoch?: string, after?: number) {
    try {
      const current = liveEpoch?.()
      const view = await request(
        current
          ? { kind: 'sessionChanges', sessionId, epoch: epoch ?? current, after: after ?? null }
          : { kind: 'sessionView', sessionId },
        'sessionView'
      )
      const { updates, ...metadata } = view
      if (view.control.sessionId !== sessionId || view.control.summary.id !== sessionId)
        throw new Error('The computer returned a different session.')
      // The revision must remain attached to the exact control the composer
      // adopted. An event batch has no reason to stay resident with it.
      remember(metadata)
      return {
        control: view.control,
        updates:
          current &&
          epoch === view.control.epoch &&
          after !== undefined &&
          updates &&
          continuous(updates, sessionId, after, view.control.sequence)
            ? updates
            : undefined
      }
    } catch (error) {
      if (
        typeof error === 'object' &&
        error !== null &&
        'message' in error &&
        String(error.message) === 'Session unavailable'
      )
        throw Object.assign(new Error('Session unavailable'), { code: 'sessionNotFound', sessionId })
      throw error
    }
  }
  return {
    async control(sessionId) {
      return (await read(sessionId)).control
    },
    resume: read,
    async turns(sessionId, window) {
      return (await request({ kind: 'timeline', sessionId, window }, 'timeline')).page
    },
    async items(sessionId, turnId, collection, window) {
      return (await request({ kind: 'activity', sessionId, turnId, collection, window }, 'activity')).page
    },
    async subagents(sessionId, window, list) {
      return (await request({ kind: 'children', sessionId, window, list }, 'activity')).page
    },
    async subagentActivity(sessionId, childItemId, window) {
      return (await request({ kind: 'childActivity', sessionId, childItemId, window }, 'activity')).page
    },
    async requests(sessionId, turnId, window) {
      return (await request({ kind: 'requests', sessionId, turnId, window }, 'requests')).page
    },
    async questions(sessionId, requestId, window) {
      return (await request({ kind: 'questions', sessionId, requestId, window }, 'questions')).page
    },
    async selections(sessionId, requestId, questionId, window) {
      return (await request({ kind: 'selections', sessionId, requestId, questionId, window }, 'selections')).page
    },
    async changes(sessionId, itemId, window) {
      return (await request({ kind: 'itemChanges', sessionId, itemId, window }, 'itemChanges')).page
    },
    async text(sessionId, textRef, window) {
      return (await request({ kind: 'text', sessionId, textRef, window }, 'text')).chunk
    }
  }
}
