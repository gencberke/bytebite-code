import { useContext, type ReactNode } from 'react'
import type { SessionHistoryState } from '@/app/session-history-state'
import type { HistoryTextValue } from '@/generated/contracts'
import { useHistoryText } from '@/app/use-history-text'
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
  children
}: {
  history: SessionHistoryState
  value: HistoryTextValue
  sequence: number
  completed?: boolean
  rowPaced?: boolean
  live?: boolean
  livePrefix?: boolean
  children(text: string): ReactNode
}) {
  const covered = useContext(ReplyCoveredContext)
  const content = useHistoryText(history, value, sequence, true, completed, covered || rowPaced, live, livePrefix)
  // Keep a covered reply mounted while its inline preview hands off to a paged lease.
  const displayed = content.text ?? (covered && content.pending ? value.preview : undefined)
  return (
    <HistoryContent view={content} onRetry={content.retry}>
      {displayed === undefined ? null : children(displayed)}
    </HistoryContent>
  )
}
