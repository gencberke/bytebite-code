import type { BackgroundTaskEndView, BackgroundTaskView } from './background-task-view'

export const backgroundTaskOutputWording = {
  loading: 'Loading output…',
  afterFinish: (kind: BackgroundTaskView['kind']) =>
    `Output appears when this ${kind === 'other' ? 'task' : kind} finishes.`,
  emptyWhileRunning: 'No output yet.',
  empty: 'No output reported.'
}

/** The muted verb before a task's label: "Started npm run dev" while it runs, "Ran" once ended. */
export const backgroundTaskVerb = (task: Pick<BackgroundTaskView, 'state'>) =>
  task.state === 'ended' ? 'Ran' : 'Started'

/** How a task ended, short, as a tool row's meta: "exit 1", "stopped by you". */
export function backgroundTaskEndLabel(end: BackgroundTaskEndView, kind?: BackgroundTaskView['kind']): string {
  switch (end.reason) {
    case 'exited':
      return end.exitCode === undefined ? (kind === 'agent' ? 'finished' : 'exited') : `exit ${end.exitCode}`
    case 'stopped':
      return 'stopped by you'
    case 'closed':
      return 'closed with the app'
    case 'lost':
      return 'lost with its process'
    case 'unknown':
      return 'end not reported'
  }
}

/** A non-zero exit is the one end shown in the destructive step. */
export const backgroundTaskEndFailed = (end: BackgroundTaskEndView | undefined) =>
  end?.reason === 'exited' && end.exitCode !== undefined && end.exitCode !== 0

/**
 * The end line's words after the task's label, split so a non-zero exit code alone can take the
 * destructive step: "exited with " + "code 1" + " after 6m 19s".
 */
export function backgroundTaskEndPhrase(task: Pick<BackgroundTaskView, 'kind' | 'end' | 'elapsedLabel'>): {
  before: string
  code?: string
  after: string
} {
  const after = ` after ${task.elapsedLabel}`
  const end = task.end
  if (!end || end.reason === 'unknown') return { before: `ran ${task.elapsedLabel}, end not reported`, after: '' }
  switch (end.reason) {
    case 'exited':
      if (end.exitCode === undefined) return { before: task.kind === 'agent' ? 'finished' : 'exited', after }
      return { before: 'exited with ', code: `code ${end.exitCode}`, after }
    case 'stopped':
      return { before: 'stopped by you', after }
    case 'closed':
      return { before: 'closed with the app', after }
    case 'lost':
      return { before: 'lost with its process', after }
  }
}
