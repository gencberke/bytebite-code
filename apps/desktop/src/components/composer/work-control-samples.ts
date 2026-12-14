import type { QueuedMessageView } from './composer-view'
import { draftImages } from './composer-samples'
import type { WorkControlView } from './work-control-view'
export const pausedQueue: WorkControlView = {
  messages: [
    {
      id: 'queued-1',
      text: 'Check the result and summarize the change.',
      settingsLabel: 'GPT-6 Luna · High · Read only · Plan'
    }
  ],
  canSteer: false,
  active: false,
  pausedReason: 'Work was stopped. Accepted messages stay queued.'
}

const luna = 'GPT-6 Luna · Extra high · Workspace write'
/** GEN-294: messages of different lengths, so the two-line limit and the quiet settings line show. */
export const queuedThree: QueuedMessageView[] = [
  {
    id: 'q1',
    text: 'Run the slow tests too, and tell me which ones took longer than ten seconds.',
    settingsLabel: luna
  },
  {
    id: 'q2',
    text:
      'Then update the changelog with a short entry for the queue redesign: rows that read as their own wells, ' +
      'two lines of each message, the settings underneath and image thumbnails instead of icons. Keep it in the ' +
      'existing voice of the file.',
    settingsLabel: 'GPT-6 Luna · Medium · Read only · Plan'
  },
  { id: 'q3', text: 'Commit when the checks pass.', settingsLabel: luna }
]
export const queuedMany: QueuedMessageView[] = [
  ...queuedThree,
  { id: 'q4', text: 'Open a draft pull request with the result.', settingsLabel: luna },
  { id: 'q5', text: 'Ask me before you push anything else.', settingsLabel: luna },
  { id: 'q6', text: 'Summarize what changed in three bullet points.', settingsLabel: luna },
  { id: 'q7', text: 'Close the issue once the owner has looked.', settingsLabel: luna }
]
/** Images as thumbnails and a file by its name; the middle image's thumbnail is not made yet. */
export const queuedWithAttachments: QueuedMessageView[] = [
  {
    id: 'qa',
    text: 'Compare these screenshots with the composer and list what differs.',
    settingsLabel: luna,
    steerUnavailable: "Messages with attachments can't steer.",
    attachments: [
      draftImages[0]!,
      { id: 'pending-thumb', kind: 'image', name: 'scan.png', status: 'ready' },
      draftImages[2]!,
      { id: 'notes', kind: 'file', name: 'design-notes.md', status: 'ready' }
    ]
  }
]
/** GEN-292: Steer is the chosen follow-up, and a Turn in Plan never steers, so Enter queued. */
export const queuedInsteadOfSteer: QueuedMessageView[] = [
  {
    id: 'qs',
    text: 'Use the existing token instead of a new colour.',
    settingsLabel: 'GPT-6 Luna · High · Read only · Plan',
    note: "Sends after this turn. A turn in Plan can't be steered."
  }
]
/** GEN-292 on Codex: a Turn not ready yet keeps Steer, disabled, with the reason. */
export const queuedTurnNotReady: QueuedMessageView[] = [
  {
    id: 'qt',
    text: 'Skip the snapshot tests for now.',
    settingsLabel: luna,
    steerUnavailable: "This turn isn't ready to steer yet.",
    note: "Sends after this turn. This turn isn't ready to steer yet."
  }
]
