import { useContext, useLayoutEffect, useRef, type ReactNode } from 'react'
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
  children(text: string, ready: boolean): ReactNode
}) {
  const covered = useContext(ReplyCoveredContext)
  const content = useHistoryText(history, value, sequence, true, completed, covered || rowPaced, live, livePrefix)
  // Let the mounted reply keep its own reveal position while Settings covers it.
  // Only an inline body may outlive its lease on dismissal. Never cache a second body.
  const shown = useRef<{ history: SessionHistoryState; id: string; inline: boolean }>(undefined)
  const ready = !content.pending && !content.error && content.text !== undefined
  const id = value.textRef.id
  useLayoutEffect(() => {
    if (!covered && ready) shown.current = livePrefix ? { history, id, inline: value.complete } : undefined
    else if (shown.current?.history !== history || shown.current.id !== id || (!covered && !shown.current.inline))
      shown.current = undefined
  }, [covered, ready, livePrefix, history, id, value.complete])
  const previous = shown.current
  const hold = previous?.history === history && previous.id === id && (covered || previous.inline)
  const displayed = content.text ?? (hold ? '' : undefined)
  return (
    <HistoryContent view={content} onRetry={content.retry}>
      {displayed === undefined ? null : children(displayed, ready)}
    </HistoryContent>
  )
}
