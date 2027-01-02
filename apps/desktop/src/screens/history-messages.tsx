import { FindSelection } from '@/components/session-search/find-highlight'
import { memo, useContext, type ReactNode } from 'react'
import type { SessionHistoryState } from '@/app/session-history-state'
import type { HistoryItem } from '@/generated/contracts'
import { UserMessage } from '@/components/session-timeline/user-message'
import { AssistantMessage } from '@/components/session-timeline/assistant-message'
import { ReasoningRow } from '@/components/session-timeline/reasoning-row'
import { reasoningLabel } from '@/components/session-timeline/turn-wording'
import { PlanCard } from '@/components/session-timeline/plan-card'
import { PlainNotice } from '@/components/session-timeline/notice-row'
import { CompactionNotice, InlineCompaction } from '@/components/session-timeline/compaction-notice'
import { SteerMessage } from '@/components/session-timeline/steer-message'
import type { HistoryPageState } from '@/app/history-page-state'
import { useHistoryRow } from './history-collection'
import { LatestSteer, SteerAttachments, steerMessage } from './steer-mapping'
import { SenderLine } from './message-sender'
import { ChildReportLine } from './subagent-lines'
import { HistoryText } from './history-text'
import { compactionNoticeView, inlineCompaction } from './compaction-notice-mapping'

const time = (stamp: number) => new Date(stamp).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' })

/** Live Work subscribes to its Item; the settled answer uses the authoritative Turn descriptor. */
export const HistoryReply = memo(function HistoryReply({
  history,
  item,
  page,
  sequence,
  active,
  showControls,
  inherited,
  actions
}: {
  history: SessionHistoryState
  item: HistoryItem
  page?: HistoryPageState<HistoryItem>
  sequence?: number
  active: boolean
  inherited?: boolean
  actions?: ReactNode | ((text: string) => ReactNode)
  showControls?: boolean
}) {
  const row = useHistoryRow(page, item, sequence)
  return (
    <HistoryMessage
      history={history}
      item={row.value}
      sequence={row.sequence}
      active={active}
      inherited={inherited}
      actions={actions}
      showControls={showControls}
      rowPaced={!!page}
    />
  )
})

export const HistoryMessage = memo(function HistoryMessage({
  history,
  item,
  sequence,
  active,
  inherited,
  actions,
  showControls = false,
  rowPaced = false,
  attachments
}: {
  history: SessionHistoryState
  item: HistoryItem
  sequence: number
  active: boolean
  inherited?: boolean
  actions?: ReactNode | ((text: string) => ReactNode)
  showControls?: boolean
  rowPaced?: boolean
  attachments?: ReactNode
}) {
  const find = useContext(FindSelection)
  const reveal = find?.itemId === item.id && find.turnId === item.turnId
  const steerAttachments = useContext(SteerAttachments)
  const latestSteer = useContext(LatestSteer)
  // A compaction's notice is drawn from its state, whatever its saved words (GEN-73). A manual
  // one sits in a Turn whose line already says it works.
  if (item.compaction)
    return (
      <div data-item-id={item.id}>
        <CompactionNotice
          view={compactionNoticeView(item.compaction, item.createdAtMs)}
          turnLineShown={item.compaction.trigger === 'manual'}
        />
      </div>
    )
  const inline = inlineCompaction(item)
  if (inline)
    return (
      <div data-item-id={item.id}>
        <InlineCompaction state={inline} />
      </div>
    )
  if (!item.completed && item.text.byteLength === '0') return null
  const finalControls = showControls && !active && item.completed
  return (
    <div data-item-id={item.id}>
      <HistoryText
        history={history}
        value={item.text}
        sequence={sequence}
        completed={item.completed}
        findTarget={reveal}
        rowPaced={rowPaced}
        live={active && !item.completed}
        livePrefix={active && !item.completed && item.kind === 'assistantMessage'}
      >
        {(text, ready) => {
          if (item.kind === 'userMessage')
            return (
              <UserMessage
                messageId={item.id}
                inherited={inherited}
                reveal={reveal}
                lead={item.senderSessionId ? <SenderLine id={item.senderSessionId} /> : undefined}
                message={{
                  text,
                  timeLabel: time(item.createdAtMs),
                  delivery: 'sent',
                  skills: item.skills?.map((skill) => skill.name)
                }}
                attachments={attachments}
              />
            )
          if (item.kind === 'assistantMessage')
            return (
              <AssistantMessage
                message={{ text, timeLabel: finalControls ? time(item.createdAtMs) : '' }}
                streaming={active && !item.completed}
                holdText={!ready}
                enhance={finalControls && ready && !reveal}
                inherited={inherited}
                actions={typeof actions === 'function' ? actions(text) : actions}
                showControls={finalControls && ready}
              />
            )
          if (item.kind === 'plan') return <PlanCard plan={{ text }} reveal={reveal} />
          if (item.kind === 'reasoning') return <ReasoningRow reasoning={{ text, label: reasoningLabel }} />
          const steer = steerMessage(text)
          if (steer) {
            const message = (
              <SteerMessage
                attachments={steerAttachments?.(item)}
                lead={item.senderSessionId ? <SenderLine id={item.senderSessionId} /> : undefined}
                steer={{
                  ...steer,
                  skills: item.skills?.map((skill) => skill.name),
                  timeLabel: time(item.createdAtMs),
                  reason: latestSteer?.itemId === item.id ? latestSteer.reason : undefined
                }}
              />
            )
            // A delegated child's message to this Session's agent is the child's line, not a bubble.
            return item.senderSessionId ? (
              <ChildReportLine
                senderSessionId={item.senderSessionId}
                text={steer.text}
                status={steer.status}
                fallback={message}
              />
            ) : (
              message
            )
          }
          return <PlainNotice>{text}</PlainNotice>
        }}
      </HistoryText>
    </div>
  )
})
