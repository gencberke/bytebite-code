import { useContext, type ReactNode } from 'react'
import type { SessionHistoryState } from '@/app/session-history-state'
import type { HistoryTextValue } from '@/generated/contracts'
import { useHistoryText, useHoldReply } from '@/app/use-history-text'
import { HistoryContent } from '@/components/session-timeline/history-content'
import { ReplyCoveredContext } from '@/components/session-timeline/use-paced-text'

/** A preview is not a complete body. Existing composites receive complete ordinary text. */
export function HistoryText({
  history,
  value,
  sequence,
  completed = false,
  rowPaced = false,
  live = false,
  livePrefix = false,
  findTarget = false,
  children
}: {
  history: SessionHistoryState
  value: HistoryTextValue
  sequence: number
  completed?: boolean
  rowPaced?: boolean
  live?: boolean
  livePrefix?: boolean
  findTarget?: boolean
  children(text: string, ready: boolean): ReactNode
}) {
  const covered = useContext(ReplyCoveredContext)
  const content = useHistoryText(history, value, sequence, true, {
    completed,
    deferAppend: covered || rowPaced,
    live,
    livePrefix
  })
  const ready = !content.pending && !content.error && content.text !== undefined
  const hold = useHoldReply(history, value, ready, livePrefix, covered)
  const displayed = content.text ?? (hold ? '' : undefined)
  return (
    <HistoryContent
      view={content}
      onRetry={content.retry}
      findTarget={findTarget ? { revision: value.textRef.revision, sequence, ready } : undefined}
    >
      {displayed === undefined ? null : children(displayed, ready)}
    </HistoryContent>
  )
}
