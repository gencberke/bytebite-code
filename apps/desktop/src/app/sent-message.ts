import type { HistoryReader } from '../app-source/history-reader'
import type { HistoryItem, HistoryTextWindow, TurnOverview } from '../generated/contracts'
import type { HistoryReadPool } from './history-cache-budget'

/** The message the user wrote to start this Turn, if they started it. */
export function userMessageOf(turn: TurnOverview | null | undefined): HistoryItem | undefined {
  const message = turn?.userMessage
  return message && !message.senderSessionId && !message.childRequest ? message : undefined
}

/** Review comments were sent as text; the composer cannot turn that text back into comments. */
export function hasSentReviewComments(text: string) {
  return /(?:^|\n\n)Review comments\n\n`{3,}\n/.test(text)
}

/** The message's whole text. Its preview is cut short when the message is long. */
export async function readSentText(
  reader: HistoryReader,
  reads: HistoryReadPool,
  { sessionId, text }: HistoryItem,
  signal?: AbortSignal
): Promise<string> {
  if (text.complete) return text.preview
  const active = signal ?? new AbortController().signal
  let whole = ''
  let window: HistoryTextWindow = { kind: 'head' }
  for (;;) {
    if (active.aborted) throw new Error('Cancelled')
    const release = await reads.wait(active)
    if (!release || active.aborted) {
      release?.()
      throw new Error('Cancelled')
    }
    let chunk
    try {
      chunk = await reader.text(sessionId, text.textRef, window)
    } finally {
      release()
    }
    whole += chunk.text
    if (!chunk.hasLater) return whole
    // An empty part would repeat the same read.
    if (!chunk.afterCursor || !chunk.text) throw new Error('The message could not be read. Try again.')
    window = { kind: 'after', cursor: chunk.afterCursor }
  }
}
