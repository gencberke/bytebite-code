// Proposed words for background tasks (pending GEN-250, not approved).
import type { BackgroundTaskEndView, BackgroundTaskView } from './background-task-view'

/** The verb before a task's label in its row: "Running npm run dev", "Waiting for reviewer agent". */
export function backgroundTaskVerb(task: Pick<BackgroundTaskView, 'kind' | 'state'>): string {
  if (task.state === 'stopping') return 'Stopping'
  if (task.kind === 'agent') return task.state === 'running' ? 'Waiting for' : 'Waited for'
  return task.state === 'running' ? 'Running' : 'Ran'
}

/** How a task ended, short, after its label: "exit 1", "stopped by you". */
export function backgroundTaskEndLabel(end: BackgroundTaskEndView): string {
  switch (end.reason) {
    case 'exited':
      return end.exitCode === undefined ? 'exited' : `exit ${end.exitCode}`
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

/** A non-zero exit is the one end shown in the destructive color. */
export const backgroundTaskEndFailed = (end: BackgroundTaskEndView | undefined) =>
  end?.reason === 'exited' && end.exitCode !== undefined && end.exitCode !== 0

/** The first row of a provider-origin Turn: which task ended and how. */
export function backgroundTaskEndSentence(task: Pick<BackgroundTaskView, 'kind' | 'label' | 'end'>): string {
  const noun = task.kind === 'agent' ? 'Background agent' : 'Background task'
  const end = task.end
  if (!end) return `${noun} ended: ${task.label}`
  switch (end.reason) {
    case 'exited':
      return end.exitCode === undefined
        ? `${noun} finished: ${task.label}`
        : `${noun} finished: ${task.label} exited with code ${end.exitCode}`
    case 'stopped':
      return `${noun} stopped: ${task.label}`
    case 'closed':
      return `${noun} closed with the app: ${task.label}`
    case 'lost':
      return `${noun} lost: ${task.label} ended with its process`
    case 'unknown':
      return `${noun} ended: ${task.label} stopped reporting`
  }
}

/** The words of a running task on the composer's strip: "npm run dev", "Waiting for reviewer agent". */
export const backgroundTaskStripLabel = (task: Pick<BackgroundTaskView, 'kind' | 'label'>) =>
  task.kind === 'agent' ? `Waiting for ${task.label}` : task.label

/** "1 background task", "3 background tasks". */
export const backgroundTaskCount = (n: number) => `${n} background ${n === 1 ? 'task' : 'tasks'}`
