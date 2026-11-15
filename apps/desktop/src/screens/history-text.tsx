import type { ReactNode } from 'react'
import type { SessionHistoryState } from '@/app/session-history-state'
import type { HistoryTextValue } from '@/generated/contracts'
import { useHistoryText } from '@/app/use-history-text'
import { HistoryContent } from '@/components/session-timeline/history-content'

/** A preview is not a complete body. Existing composites receive complete ordinary text. */
export function HistoryText({
  history,
  value,
  sequence,
  completed = false,
  children
}: {
  history: SessionHistoryState
  value: HistoryTextValue
  sequence: number
  completed?: boolean
  children(text: string): ReactNode
}) {
  const content = useHistoryText(history, value, sequence, true, completed)
  return (
    <HistoryContent view={content} onRetry={content.retry}>
      {content.text === undefined ? null : children(content.text)}
    </HistoryContent>
  )
}
