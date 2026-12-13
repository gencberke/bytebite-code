import type { ReactNode } from 'react'
import type { SteerMessageView, UserMessageView } from './timeline-view'
import { UserMessage } from './user-message'

const delivery: Record<SteerMessageView['status'], UserMessageView['delivery']> = {
  submitting: 'sending',
  applied: 'sent',
  rejected: 'failed',
  uncertain: 'uncertain'
}

/**
 * Guidance sent while a Turn works reads as the user's own message among that Turn's work, so it
 * folds behind "Worked for" with the rest of it. Its delivery, and a refusal's reason, show under
 * the message; nothing is drawn on the composer (owner, 2026-11-27).
 */
export function SteerMessage({ steer, lead }: { steer: SteerMessageView; lead?: ReactNode }) {
  return (
    <div data-steer-status={steer.status}>
      <UserMessage
        lead={lead}
        message={{
          text: steer.text,
          skills: steer.skills,
          timeLabel: steer.timeLabel,
          delivery: delivery[steer.status],
          deliveryNote: steer.status === 'rejected' || steer.status === 'uncertain' ? steer.reason : undefined
        }}
      />
    </div>
  )
}
