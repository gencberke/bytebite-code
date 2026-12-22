import { useContext } from 'react'
import { useForkReply, useForkRelative, useInheritedHistory } from '@/app/use-session-fork'
import type { SessionController } from '@/app/session-controller'
import type { HistoryItem, SessionFork, SessionSummary, TurnOverview } from '@/generated/contracts'
import { ForkMarkerLine, ForkReplyAction } from '@/components/session-timeline/session-fork'
import { HistoryEntry, HistoryContent } from '@/components/session-timeline/history-content'
import { SteerAttachments, LatestSteer } from './steer-mapping'
import { SubagentNavigation } from './child-work-mapping'
import { HistoryTurn } from './history-turn'
import { HistoryCollection } from './history-collection'
import { turnTokensLabel } from './conversation-mapping'
import type { ModelLabel } from './model-labels'

export function ForkReply({ controller, turn }: { controller: SessionController; turn: TurnOverview }) {
  const { busy, onFork } = useForkReply(controller, turn)
  return <ForkReplyAction view={{ state: busy ? 'busy' : 'ready' }} onFork={onFork} />
}

type LinkProps = { controller: SessionController; id: string }

export function ForkLink({
  controller,
  id,
  inherited
}: { inherited?: (source: SessionSummary) => React.ReactNode } & LinkProps) {
  const { session, error, retry } = useForkRelative(controller, id)
  if (session === undefined) return <HistoryContent view={{ pending: !error, error }} onRetry={retry} />
  return (
    <>
      {session && inherited?.(session)}
      <ForkMarkerLine
        marker={{ direction: inherited ? 'from' : 'to', title: session?.title }}
        onOpen={() => void (session?.archive ? controller.openArchived(id) : controller.select(id))}
      />
    </>
  )
}

type HistoryProps = {
  savedMessageAttachments: (message: HistoryItem, inheritedFrom?: string) => React.ReactNode
  controller: SessionController
  visited: ReadonlySet<string>
  lineage: SessionFork
  epoch: string
  modelLabel: ModelLabel
}

export function InheritedHistory(props: HistoryProps) {
  if (props.visited.has(props.lineage.sourceId)) return null
  return (
    <ForkLink
      id={props.lineage.sourceId}
      controller={props.controller}
      inherited={(source) => <InheritedTurns {...props} source={source} />}
    />
  )
}

function InheritedTurns({
  controller,
  lineage,
  visited,
  epoch,
  modelLabel,
  source,
  savedMessageAttachments
}: HistoryProps & { source: SessionSummary }) {
  const { markOf } = useContext(SubagentNavigation)
  const { history, error, retry } = useInheritedHistory(controller, lineage, epoch)
  if (!history || error) return <HistoryContent view={{ pending: !error, error }} onRetry={retry} />
  const attachments = (message: HistoryItem) => savedMessageAttachments(message, source.id)
  return (
    <SubagentNavigation.Provider
      value={{ provider: source.provider, providerMark: markOf?.(source.provider), markOf, waiting: new Map() }}
    >
      <LatestSteer.Provider value={undefined}>
        <SteerAttachments.Provider value={attachments}>
          <HistoryCollection page={history.turns} first="latest">
            {(rows) => (
              <>
                {source.fork && rows[0]?.position === 0 ? (
                  <InheritedHistory
                    key={source.fork.sourceId}
                    controller={controller}
                    epoch={epoch}
                    lineage={source.fork}
                    visited={new Set([...visited, source.id])}
                    savedMessageAttachments={savedMessageAttachments}
                    modelLabel={modelLabel}
                  />
                ) : null}
                {rows.map((row) => (
                  <HistoryEntry key={row.id} id={row.id}>
                    <HistoryTurn
                      history={history}
                      turn={row}
                      inherited
                      attachments={row.userMessage ? attachments(row.userMessage) : undefined}
                      active={false}
                      modelLabel={modelLabel}
                      tokensLabel={turnTokensLabel(row.progress?.usage)}
                    />
                  </HistoryEntry>
                ))}
              </>
            )}
          </HistoryCollection>
        </SteerAttachments.Provider>
      </LatestSteer.Provider>
    </SubagentNavigation.Provider>
  )
}
