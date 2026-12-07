import type { ArchiveChoiceState } from '@/app/archive-choice'
import type { ArchiveWaitView, DelegatedArchiveView } from '@/components/session-list/delegated-archive-view'
import type { ArchiveWait, SessionSummary } from '@/generated/contracts'
import { newWorkStarted } from '../components/session-list/delegated-archive-wording.ts'
import { elapsedLabel } from './background-task-mapping'
import { providerMark } from './provider-mapping'

/**
 * The archive choice as dialog A shows it (GEN-69): the engine's running tasks with their time
 * running, whether an archive already waits for them, and a refusal of the choice.
 */
export function delegatedArchiveView(
  choice: ArchiveChoiceState,
  session: SessionSummary | undefined,
  nowMs: number
): DelegatedArchiveView {
  return {
    sessionTitle: session?.title ?? '',
    tasks: choice.tasks.map((task) => ({
      id: task.taskId,
      title: task.title,
      provider: providerMark(task.provider),
      elapsedLabel: elapsedLabel(task.startedAtMs, nowMs)
    })),
    waiting: session?.archiveWait?.state.kind === 'waiting',
    ...(choice.refusal === undefined ? {} : { refusal: choice.refusal })
  }
}

/** A waiting archive, or why it ended without one, as its line at the end of the conversation says. */
export function archiveWaitView(wait: ArchiveWait, runningTasks: number): ArchiveWaitView {
  const { state } = wait
  return state.kind === 'waiting'
    ? { state: 'waiting', taskCount: runningTasks }
    : { state: 'ended', reason: state.kind === 'newWork' ? newWorkStarted : state.reason }
}
