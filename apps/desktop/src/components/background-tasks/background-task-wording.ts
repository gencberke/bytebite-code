import type { BackgroundTaskEnd, BackgroundTaskView } from './background-tasks-view'

/** How a task's state reads in its row. */
export function taskStateLabel(task: BackgroundTaskView): string {
  if (task.state === 'running') return 'Running'
  if (task.state === 'stopping') return 'Stopping'
  if (task.state === 'stop-unconfirmed') return 'Stop not confirmed'
  return task.end ? endLabel(task.end) : 'Ended'
}

export function endLabel(end: BackgroundTaskEnd): string {
  switch (end.reason) {
    case 'exited':
      return end.code === undefined ? 'Exited' : `Exited with code ${end.code}`
    case 'stopped':
      return 'Stopped by you'
    case 'closed':
      return 'Closed when the app quit'
    case 'lost':
      return 'Lost when its process ended'
    case 'unknown':
      return 'Ended, reason unknown'
  }
}

export const kindLabel = { command: 'Command', agent: 'Agent' } as const

/** The tab's summary line: "2 running". */
export const runningSummary = (count: number) => `${count} running`
