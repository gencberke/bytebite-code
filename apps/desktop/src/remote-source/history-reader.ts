import type { HistoryReader } from '../app-source/history-reader'
import type { RemoteAgentCall, RemoteAgentReply } from '../generated/contracts'

export type Reply<K extends RemoteAgentReply['kind']> = Extract<RemoteAgentReply, { kind: K }>
export type Request = <K extends RemoteAgentReply['kind']>(call: RemoteAgentCall, kind: K) => Promise<Reply<K>>

export function remoteHistory(request: Request, remember: (view: Reply<'sessionView'>) => void): HistoryReader {
  return {
    async control(sessionId) {
      try {
        const view = await request({ kind: 'sessionView', sessionId }, 'sessionView')
        remember(view)
        return view.control
      } catch (error) {
        if (
          typeof error === 'object' &&
          error !== null &&
          'message' in error &&
          String(error.message) === 'Session unavailable'
        ) {
          throw Object.assign(new Error('Session unavailable'), { code: 'sessionNotFound', sessionId })
        }
        throw error
      }
    },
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
