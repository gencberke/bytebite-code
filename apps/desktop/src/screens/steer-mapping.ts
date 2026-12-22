import { createContext, type ReactNode } from 'react'
import type { HistoryItem } from '@/generated/contracts'
import type { SteerMessageView } from '@/components/session-timeline/timeline-view'

// The engine records steering guidance as a Notice whose text is one of these
// labels, a blank line and the guidance (`steering::notice_text`).
const labels: Array<[string, SteerMessageView['status']]> = [
  ['Steering submitted\n\n', 'submitting'],
  ['Steering applied\n\n', 'applied'],
  ['Steering was refused\n\n', 'rejected'],
  ['Steering delivery is uncertain\n\n', 'uncertain']
]

const label = (text: string) => labels.find(([prefix]) => text.startsWith(prefix))

/** Steering guidance reads as the user's own message inside the Turn it steered. */
export const isSteerItem = (item: HistoryItem) => item.kind === 'notice' && !!label(item.text.preview)

export function steerMessage(text: string): Pick<SteerMessageView, 'text' | 'status'> | undefined {
  const match = label(text)
  return match ? { text: text.slice(match[0].length), status: match[1] } : undefined
}

export const SteerAttachments = createContext<((item: HistoryItem) => ReactNode) | undefined>(undefined)

/** The Session's latest steer: only it keeps the provider's reason for a refusal or doubt. */
export const LatestSteer = createContext<{ itemId: string; reason?: string } | undefined>(undefined)
