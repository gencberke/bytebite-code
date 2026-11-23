import type { HistoryItem } from '@/generated/contracts'
import type { UserMessageView } from '@/components/session-timeline/timeline-view'

// The engine records steering guidance as a Notice whose text is one of these
// labels, a blank line and the guidance (`steering::notice_text`).
const labels: Array<[string, UserMessageView['delivery']]> = [
  ['Steering submitted\n\n', 'sending'],
  ['Steering applied\n\n', 'sent'],
  ['Steering was refused\n\n', 'failed'],
  ['Steering delivery is uncertain\n\n', 'uncertain']
]

const label = (text: string) => labels.find(([prefix]) => text.startsWith(prefix))

/** Steering guidance reads as the user's own message inside the Turn it steered. */
export const isSteerItem = (item: HistoryItem) => item.kind === 'notice' && !!label(item.text.preview)

export function steerMessage(text: string): Pick<UserMessageView, 'text' | 'delivery'> | undefined {
  const match = label(text)
  return match ? { text: text.slice(match[0].length), delivery: match[1] } : undefined
}
