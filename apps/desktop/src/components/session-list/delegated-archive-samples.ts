// Fixed data for the delegated-task archive choice (GEN-69, pending design).
import { providers } from './session-list-samples'
import type { DelegatedArchiveTaskView, DelegatedArchiveView } from './delegated-archive-view'

export const parentTitle = 'Pause and resume the queue'

const review: DelegatedArchiveTaskView = {
  id: 'review',
  title: 'Review the queue change',
  provider: providers.claude,
  elapsedLabel: '2m 15s'
}

/** Six of the tree's eight, most with titles longer than the dialog's line. */
const several: DelegatedArchiveTaskView[] = [
  {
    id: 'restart-review',
    title: 'Review the pause and resume change for missed restart cases',
    provider: providers.claude,
    elapsedLabel: '4m 2s'
  },
  {
    id: 'held-tests',
    title: 'Write integration tests for the held queue after an unexpected restart',
    provider: providers.codex,
    elapsedLabel: '3m 48s'
  },
  {
    id: 'resume-callers',
    title: 'Check every caller of resume() against the new pause rules in the engine crate',
    provider: providers.opencode,
    elapsedLabel: '3m 10s'
  },
  { id: 'survey', title: 'Survey the queue tests', provider: providers.codex, elapsedLabel: '2m 51s' },
  { id: 'trace', title: 'Trace callers of resume()', provider: providers.claude, elapsedLabel: '1m 4s' },
  {
    id: 'spec',
    title: 'Update the queued-messages spec with the pause and resume semantics agreed today',
    provider: providers.antigravity,
    elapsedLabel: '38s'
  }
]

export const delegatedArchive = {
  oneTask: { sessionTitle: parentTitle, tasks: [review] },
  severalTasks: { sessionTitle: parentTitle, tasks: several },
  /** Archive again while an archive already waits for two tasks to end. */
  waiting: { sessionTitle: parentTitle, tasks: several.slice(0, 2), waiting: true },
  /** Stop and archive met queued messages, which the engine checks before it stops anything. */
  refused: {
    sessionTitle: parentTitle,
    tasks: [review],
    refusal: 'This session has queued messages. Send or remove them, then archive.'
  }
} satisfies Record<string, DelegatedArchiveView>

/** Why a waiting archive ended without one: another blocker when the last task ended. */
export const blockedReason = 'This session is waiting for your answer. Answer it, then archive.'
