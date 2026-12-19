import type { ExternalSessionsView } from './external-sessions-view'

const codexContext = {
  project: 'Harbor',
  profile: 'Personal',
  provider: { name: 'Codex', mark: 'codex' }
} as const

export const sampleRecentSessions: ExternalSessionsView = {
  ...codexContext,
  history: {
    kind: 'recent',
    conversations: [
      {
        id: 'sample-sorting',
        title: 'Fix sorting in the activity list',
        age: '2 hours ago',
        messageCount: 24,
        availability: 'available'
      },
      {
        id: 'sample-loading',
        title: 'Trace the slow project switch',
        age: 'Yesterday',
        messageCount: 218,
        omittedCount: 18,
        availability: 'available'
      },
      {
        id: 'sample-keyboard',
        title: 'Audit keyboard shortcuts',
        age: '4 days ago',
        messageCount: 9,
        availability: 'available'
      }
    ]
  }
}

export const samplePartialSessions: ExternalSessionsView = {
  project: 'Tidepool',
  profile: 'Work',
  provider: { name: 'Claude Code', mark: 'claude' },
  history: {
    kind: 'recent',
    conversations: [
      {
        id: 'sample-filter',
        title: 'Add a filter for saved views',
        age: '3 hours ago',
        messageCount: 16,
        availability: 'available'
      },
      {
        id: 'sample-drafts',
        title: 'Preserve drafts when switching tabs',
        age: 'Yesterday',
        messageCount: 42,
        availability: 'duplicate'
      },
      {
        id: 'sample-sidebar',
        title: 'Review sidebar navigation',
        age: '3 days ago',
        messageCount: 31,
        availability: 'changed'
      }
    ],
    skippedCount: 2
  }
}

export const sampleEmptySessions: ExternalSessionsView = {
  ...codexContext,
  history: { kind: 'empty' }
}

export const sampleUnavailableSessions: ExternalSessionsView = {
  ...codexContext,
  history: { kind: 'unavailable', reason: 'ByteBite Code couldn’t read local history for this provider profile.' }
}
