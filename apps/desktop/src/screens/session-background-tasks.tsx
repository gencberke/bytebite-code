import { createContext, useContext, useEffect, useSyncExternalStore, type ReactNode } from 'react'
import type { SessionController } from '@/app/session-controller'
import type { BackgroundTasksSource } from '@/app-source/background-tasks-source'
import {
  BackgroundTaskDetails,
  BackgroundTaskEndLine,
  BackgroundTaskRow
} from '@/components/session-timeline/background-task-row'
import { usePresentationTime } from '@/lib/presentation-clock'
import type { BackgroundTask, TurnOverview } from '@/generated/contracts'
import { backgroundTaskOutput, backgroundTaskView } from './background-task-mapping'

export const SessionBackgroundTasks = createContext<SessionController | undefined>(undefined)
export const subscribeToNothing = () => () => {}

function useBackgroundTask(sessionId: string, taskId: string) {
  const source = useContext(SessionBackgroundTasks)?.source.backgroundTasks
  const task = useSyncExternalStore(source?.subscribe ?? subscribeToNothing, () =>
    source?.readSession(sessionId).tasks.find((task) => task.id === taskId)
  )
  return { source, task }
}

function WatchedOutput({
  source,
  sessionId,
  task,
  command
}: {
  source: BackgroundTasksSource
  sessionId: string
  task: BackgroundTask
  command?: string
}) {
  const end =
    task.state.kind === 'ended' ? { reason: task.state.reason, exitCode: task.state.exitCode ?? undefined } : undefined
  useEffect(() => source.watchOutput(sessionId, task.id), [source, sessionId, task.id])
  const output = useSyncExternalStore(source.subscribe, () => source.readOutput(sessionId, task.id))
  return (
    <BackgroundTaskDetails
      command={
        command ?? (task.kind === 'command' && (task.shortLabel || !task.outputWhileRunning) ? task.label : undefined)
      }
      end={end}
      {...backgroundTaskOutput(task, output)}
      onRetryOutput={() => source.retryOutput(sessionId, task.id)}
    />
  )
}

export function SessionBackgroundTaskRow({
  sessionId,
  taskId,
  command
}: {
  sessionId: string
  taskId: string
  command?: string
}) {
  const controller = useContext(SessionBackgroundTasks)
  const { source, task } = useBackgroundTask(sessionId, taskId)
  const now = usePresentationTime('tick', !!task && task.state.kind !== 'ended')
  if (!controller || !source || !task) return null
  return (
    <BackgroundTaskRow
      task={backgroundTaskView(task, now)}
      onStop={() => void controller.workAction(() => source.stopTask(sessionId, task.id, controller.commandId()))}
      renderDetails={() => <WatchedOutput source={source} sessionId={sessionId} task={task} command={command} />}
    />
  )
}

export function SessionBackgroundTaskEnd({
  sessionId,
  taskId,
  fallback
}: {
  sessionId: string
  taskId: string
  fallback?: ReactNode
}) {
  const { source, task } = useBackgroundTask(sessionId, taskId)
  useEffect(() => {
    if (!task) void source?.ensureForTask(sessionId, taskId)
  }, [source, sessionId, taskId, task])
  // A provider task that carries a child ends on that child's line, never as a task (GEN-308).
  if (!source || task?.state.kind !== 'ended' || task.kind === 'agent') return fallback
  return (
    <BackgroundTaskEndLine
      key={taskId}
      task={backgroundTaskView(task, task.state.atMs)}
      renderDetails={() => <WatchedOutput source={source} sessionId={sessionId} task={task} />}
    />
  )
}

/**
 * Only a task that outlived its Turn needs a separate end line. Earlier results already
 * appear on their original work rows. Keep the line if an older Turn has no settlement time.
 */
export function StandaloneBackgroundTaskEnds({
  sessionId,
  turn,
  continuedTasks,
  subagents
}: {
  sessionId: string
  turn: TurnOverview
  continuedTasks: ReadonlySet<string>
  subagents: ReadonlySet<string>
}) {
  const source = useContext(SessionBackgroundTasks)?.source.backgroundTasks
  const tasks = useSyncExternalStore(
    source?.subscribe ?? subscribeToNothing,
    () => source?.readSession(sessionId).tasks
  )
  return tasks
    ?.filter(
      (task) =>
        task.turnId === turn.id &&
        task.state.kind === 'ended' &&
        (task.state.afterTurn ?? (turn.settledAtMs == null || task.state.atMs > turn.settledAtMs)) &&
        !continuedTasks.has(task.id) &&
        task.kind !== 'agent' &&
        !(task.itemId && subagents.has(task.itemId))
    )
    .map((task) => <SessionBackgroundTaskEnd key={task.id} sessionId={sessionId} taskId={task.id} />)
}
