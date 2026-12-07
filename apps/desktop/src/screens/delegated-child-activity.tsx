import { useMemo } from 'react'
import type { DelegatedChildHistories } from '@/app/delegated-child-histories'
import type { SessionHistoryState } from '@/app/session-history-state'
import { HistoryContent, HistoryEntry } from '@/components/session-timeline/history-content'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { SubagentNavigation } from './child-work-mapping'
import { HistoryCollection } from './history-collection'
import { HistoryWork } from './history-work'
import { providerMark } from './provider-mapping'
import { useDelegatedChildHistory } from './use-delegated-child-history'

const NOTHING_WAITS = new Map<string, 'approval' | 'answer'>()

/**
 * A delegated child's work in the Subagents tab (GEN-69): read from the child's own Session, its
 * Turns page by page and each Turn's work as that Turn reads it, never copied into the parent.
 * Its own children are lines here that open nothing: they are the child Session's to show.
 */
export function DelegatedChildActivity({
  histories,
  sessionId,
  provider
}: {
  histories: DelegatedChildHistories
  sessionId: string
  /** The child's provider, as the engine names it. */
  provider: string
}) {
  const { history, error } = useDelegatedChildHistory(histories, sessionId)
  const navigation = useMemo(
    () => ({ waiting: NOTHING_WAITS, provider, providerMark: <ProviderMark provider={providerMark(provider)} /> }),
    [provider]
  )
  if (error) return <HistoryContent view={{ pending: false, error }} onRetry={() => histories.retry(sessionId)} />
  if (!history) return <HistoryContent view={{ pending: true }} onRetry={() => undefined} />
  return (
    <SubagentNavigation.Provider value={navigation}>
      <ChildTurns history={history} />
    </SubagentNavigation.Provider>
  )
}

/**
 * Each Turn is an entry of the Turns page, so the collection sees which ones show: it reads the
 * next ones as the last comes into reach and releases those far out of view (sixth outside review).
 */
function ChildTurns({ history }: { history: SessionHistoryState }) {
  return (
    <HistoryCollection page={history.turns} first="first">
      {(turns) =>
        turns.map((turn) => (
          <HistoryEntry key={turn.id} id={turn.id}>
            <HistoryWork
              history={history}
              turn={turn}
              active={turn.status === 'working' || turn.status === 'stopping'}
            />
          </HistoryEntry>
        ))
      }
    </HistoryCollection>
  )
}
