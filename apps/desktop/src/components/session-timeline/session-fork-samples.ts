// Pending (GEN-67): fixed data for the Session fork fixtures.
import type { AssistantMessageView, UserMessageView } from './timeline-view'
import type { CarriedForkView, ForkMarkerView } from './session-fork-view'

export const sourceTitle = 'Ledger migration plan'
export const forkTitle = 'Ledger migration plan fork'

export const forkMarkers = {
  fromSource: { direction: 'from', title: sourceTitle },
  fromDeleted: { direction: 'from' },
  toFork: { direction: 'to', title: forkTitle },
  toDeleted: { direction: 'to' }
} satisfies Record<string, ForkMarkerView>

/** The source's history through the fork point: two settled Turns. */
export const inheritedTurns: { user: UserMessageView; answer: AssistantMessageView }[] = [
  {
    user: { text: 'List the tables the ledger migration touches.', timeLabel: '10:02 AM', delivery: 'sent' },
    answer: {
      text: 'The migration touches `accounts`, `entries` and `balances`. `entries` is the largest, about 41 million rows.',
      timeLabel: '10:02 AM'
    }
  },
  {
    user: { text: 'Propose an order for the three migrations.', timeLabel: '10:06 AM', delivery: 'sent' },
    answer: {
      text: 'Migrate `accounts` first, then `balances` from a snapshot, and `entries` last in batches of 50,000 so the write lock stays short.',
      timeLabel: '10:07 AM'
    }
  }
]

/** The fork's own first Turn, after the marker. */
export const forkOwnTurn: { user: UserMessageView; answer: AssistantMessageView } = {
  user: { text: 'Try batching `entries` by account instead of by row count.', timeLabel: '10:21 AM', delivery: 'sent' },
  answer: {
    text: 'Batching by account keeps every account consistent at each step, but the largest account holds 2.3 million entries, so its batch would hold the lock for about 40 seconds.',
    timeLabel: '10:22 AM'
  }
}

export const carriedFork: CarriedForkView = { forkTitle }

/** The source's message that carried the fork's work. */
export const carryingMessage: UserMessageView = {
  text: 'Given what the fork found, keep row-count batches and add an account check after each.',
  timeLabel: '10:30 AM',
  delivery: 'sent'
}
