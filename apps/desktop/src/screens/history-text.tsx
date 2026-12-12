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
  // A final provider replacement can differ from the streamed message. Only keep an
  // already displayed inline reply (at most 512 bytes), never the new partial preview.
  const inline = useRef<{ history: SessionHistoryState; id: string; text: string }>(undefined)
  const ready = !content.pending && !content.error && content.text !== undefined
  const id = value.textRef.id
  useLayoutEffect(() => {
    if (!covered && ready)
      inline.current = livePrefix && value.complete ? { history, id, text: value.preview } : undefined
  }, [covered, ready, livePrefix, history, id, value.complete, value.preview])
  const saved = inline.current
  const displayed = content.text ?? (saved?.history === history && saved.id === id ? saved.text : undefined)
  return (
    <HistoryContent view={content} onRetry={content.retry}>
      {displayed === undefined ? null : children(displayed, ready)}
    </HistoryContent>
  )
}
