import type { ReactNode } from 'react'
import type { SessionHistoryState } from '@/app/session-history-state'
import type { TurnOverview } from '@/generated/contracts'
import { SessionTurn } from '@/components/session-timeline/session-turn'
import { TurnOutcomeNotice } from '@/components/session-timeline/state-notices'
import { HistoryContent } from '@/components/session-timeline/history-content'
import { turnDurationLabel } from '@/components/session-timeline/turn-wording'
import { useHistoryText } from '@/app/use-history-text'
import { HistoryMessage } from './history-messages'
import { HistoryNotices, HistoryPlans, HistoryWork } from './history-work'
import { HistoryReceipts } from './history-receipts'

export function HistoryTurn({
  history,
  turn,
  active,
  now,
  modelLabel,
  tokensLabel,
  attachments,
  workFooter,
  artifacts,
  kept
}: {
  history: SessionHistoryState
  turn: TurnOverview
  active: boolean
  now: number
  modelLabel(id: string): string
  tokensLabel?: string
  attachments?: ReactNode
  workFooter?: ReactNode
  artifacts?: ReactNode
  kept?: ReactNode
}) {
  const sequence = history.turns.sequenceFor(turn.id) ?? 0
  const unsettled = turn.status === 'working' || turn.status === 'stopping'
  const model = useHistoryText(history, turn.modelId, sequence)
  const error = useHistoryText(history, turn.error ?? turn.modelId, sequence, !!turn.error)
  const end = turn.settledAtMs ?? (unsettled && !active ? undefined : now)
  const seconds = end === undefined ? undefined : Math.max(0, Math.floor((end - turn.startedAtMs) / 1000))
  return (
    <div data-session-id={history.scope.sessionId} data-turn-id={turn.id} data-turn-status={turn.status}>
      <SessionTurn
        user={
          <HistoryMessage
            history={history}
            item={turn.userMessage}
            sequence={sequence}
            active={active}
            attachments={attachments}
          />
        }
        bar={{
          status: turn.status,
          durationLabel: seconds === undefined ? undefined : turnDurationLabel(seconds),
          model: model.text === undefined ? undefined : modelLabel(model.text),
          tokensLabel
        }}
        work={
          <>
            <HistoryWork history={history} turn={turn} active={active} />
            {workFooter}
          </>
        }
        kept={
          <>
            {artifacts}
            <HistoryPlans history={history} turn={turn} />
            <HistoryNotices history={history} turn={turn} />
            <HistoryReceipts history={history} turn={turn} />
            {kept}
            {unsettled ? null : (
              <HistoryContent view={error} onRetry={error.retry}>
                <TurnOutcomeNotice
                  status={turn.status === 'working' || turn.status === 'stopping' ? 'completed' : turn.status}
                  error={turn.error ? error.text : undefined}
                  failureDetail={turn.failureDetail}
                  unsavedContent={turn.hasUnfinishedMessageContent}
                />
              </HistoryContent>
            )}
          </>
        }
        answer={
          turn.finalAssistantMessage ? (
            <HistoryMessage
              history={history}
              item={turn.finalAssistantMessage}
              sequence={sequence}
              active={false}
              showControls
            />
          ) : undefined
        }
      />
    </div>
  )
}
