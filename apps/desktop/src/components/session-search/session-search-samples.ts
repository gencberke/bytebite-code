// Fixed data for session search fixtures, and a stand-in for the engine's search.
import { sessions } from '@/components/session-list/session-list-samples'
import type { SessionCardView } from '@/components/session-list/session-list-view'
import type { MatchRange, MessageResultView, SessionResultView, SessionSearchResultsView } from './session-search-view'

const entries = Object.entries(sessions) as [string, SessionCardView][]

const asResult = ([id, session]: [string, SessionCardView], titleMatches: MatchRange[] = []): SessionResultView => ({
  environmentId: 'local',
  sessionId: id,
  title: session.title,
  titleMatches,
  provider: session.provider,
  project: session.project,
  state: session.state,
  timeLabel: session.timeLabel
})

const messages: Omit<MessageResultView, 'snippetMatches'>[] = [
  {
    environmentId: 'local',
    messageId: 'm1',
    sessionId: 'backpressure',
    sessionTitle: sessions.backpressure.title,
    project: sessions.backpressure.project,
    author: 'assistant',
    snippet:
      '…the reader now pauses once the buffer passes the high-water mark, so a slow reader no longer grows memory without limit.',
    timeLabel: '9m'
  },
  {
    environmentId: 'local',
    messageId: 'm2',
    sessionId: 'engineIpc',
    sessionTitle: sessions.engineIpc.title,
    project: sessions.engineIpc.project,
    author: 'user',
    snippet: 'Sketch the IPC between the shell and the engine. Keep the reader and writer on separate tasks.',
    timeLabel: '2m'
  },
  {
    environmentId: 'local',
    messageId: 'm3',
    sessionId: 'idempotency',
    sessionTitle: sessions.idempotency.title,
    project: sessions.idempotency.project,
    author: 'assistant',
    snippet: '…a retried request with the same key returns the stored response instead of charging twice.',
    timeLabel: 'now'
  }
]

function find(text: string, query: string): MatchRange[] {
  const matches: MatchRange[] = []
  const haystack = text.toLowerCase()
  let from = 0
  for (;;) {
    const start = haystack.indexOf(query, from)
    if (start === -1) return matches
    matches.push({ start, end: start + query.length })
    from = start + query.length
  }
}

export const recentResults: SessionSearchResultsView = {
  kind: 'recent',
  sessions: entries.slice(0, 6).map((entry) => asResult(entry))
}

/** Substring search over the sample titles and messages. The real search is the engine's. */
export function searchSamples(rawQuery: string): SessionSearchResultsView {
  const query = rawQuery.trim().toLowerCase()
  if (query === '') return recentResults
  return {
    kind: 'results',
    sessions: entries.flatMap((entry) => {
      const matches = find(entry[1].title, query)
      return matches.length > 0 ? [asResult(entry, matches)] : []
    }),
    messages: messages.flatMap((message) => {
      const snippetMatches = find(message.snippet, query)
      return snippetMatches.length > 0 ? [{ ...message, snippetMatches }] : []
    })
  }
}
