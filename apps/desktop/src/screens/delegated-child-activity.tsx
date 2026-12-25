import { useMemo } from 'react'
import type { DelegatedChildHistories } from '@/app/delegated-child-histories'
import { historyEdges } from '@/app/history-window'
import { ChildWorkDetails } from '@/components/session-timeline/child-work-row'
import type { ChildWorkView } from '@/components/session-timeline/child-work-view'
import { HistoryMessage } from './history-messages'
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
  child,
  histories,
  sessionId,
  provider
}: {
  child: ChildWorkView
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
  if (!history || error) {
    return (
      <ChildWorkDetails
        child={child}
        activity={<HistoryContent view={{ pending: !error, error }} onRetry={() => histories.retry(sessionId)} />}
      />
    )
  }
  return (
    <SubagentNavigation.Provider value={navigation}>
      <HistoryCollection page={history.turns} first="latest">
        {(turns) => {
          // A single task already has its brief and result in the report. Once the
          // Session continues, put each pair around its own work, including across pages.
          const { first, last } = historyEdges(history.turns)
          const conversation = turns.length > 1 || first?.hasOlder || last?.hasNewer
          const activity = turns.map((turn) => {
            const active = turn.status === 'working' || turn.status === 'stopping'
            const sequence = history.turns.sequenceFor(turn.id) ?? 0
            return (
              <HistoryEntry key={turn.id} id={turn.id}>
                {conversation && turn.userMessage && (
                  <HistoryMessage history={history} item={turn.userMessage} sequence={sequence} active={active} />
                )}
                <HistoryWork history={history} turn={turn} active={active} />
                {conversation && turn.finalAssistantMessage && (
                  <HistoryMessage
                    history={history}
                    item={turn.finalAssistantMessage}
                    sequence={sequence}
                    active={false}
                  />
                )}
              </HistoryEntry>
            )
          })
          return <ChildWorkDetails child={child} conversation={conversation} activity={activity} />
        }}
      </HistoryCollection>
    </SubagentNavigation.Provider>
  )
}
