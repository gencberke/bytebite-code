import type { BackgroundTaskOutputState } from '@/app-source/background-tasks-source'
import { backgroundTaskOutputWording } from '@/components/session-timeline/background-task-wording'
import type { BackgroundTaskView } from '@/components/session-timeline/background-task-view'
import type { BackgroundTask } from '@/generated/contracts'

/** How long work ran, as a background task says it: "45s", "1m 4s", "2h 3m". */
export function elapsedLabel(startedAtMs: number, untilMs: number) {
  const seconds = Math.max(0, Math.floor((untilMs - startedAtMs) / 1000))
  const hours = Math.floor(seconds / 3600)
  const minutes = Math.floor(seconds / 60)
  return hours ? `${hours}h ${minutes % 60}m` : minutes ? `${minutes}m ${seconds % 60}s` : `${seconds}s`
}

export function backgroundTaskView(task: BackgroundTask, now: number): BackgroundTaskView {
  const { state } = task
  return {
    id: task.id,
    kind: task.kind,
    label: task.shortLabel ?? task.label,
    command: task.shortLabel ? task.label : undefined,
    state: state.kind,
    elapsedLabel: elapsedLabel(task.startedAtMs, state.kind === 'ended' ? state.atMs : now),
    stopUnconfirmed: state.kind === 'stopping' && state.timedOut,
    end: state.kind === 'ended' ? { reason: state.reason, exitCode: state.exitCode ?? undefined } : undefined
  }
}

export function backgroundTaskOutput(task: BackgroundTask, output: BackgroundTaskOutputState) {
  const bytes = Number(output.droppedBytes)
  const droppedBytes = Number.isFinite(bytes) && bytes > 0 ? Math.min(Math.floor(bytes), 4294967295) : 0
  return {
    output: output.tail,
    outputDroppedBytes: droppedBytes,
    outputStatus: output.error
      ? { error: output.error }
      : output.loading || !output.revision
        ? { message: backgroundTaskOutputWording.loading }
        : task.state.kind !== 'ended' && !task.outputWhileRunning && !output.tail && !droppedBytes
          ? { message: backgroundTaskOutputWording.afterFinish(task.kind) }
          : !output.tail && !droppedBytes
            ? {
                message:
                  task.state.kind === 'ended'
                    ? backgroundTaskOutputWording.empty
                    : backgroundTaskOutputWording.emptyWhileRunning
              }
            : undefined
  }
}
