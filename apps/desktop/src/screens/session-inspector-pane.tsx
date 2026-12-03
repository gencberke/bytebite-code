import { useSyncExternalStore } from 'react'
import type { TaskNavigation } from '@/components/session-view/session-view'
import type { SessionController } from '@/app/session-controller'
import { DetailToggle } from '@/components/app-shell/floating-shell'
import { SessionDetail } from '@/components/session-inspector/session-detail'
import { SessionInspector } from '@/components/session-inspector/session-inspector'
import type { ModelLabel } from './model-labels'
import { usePresentationTime } from '@/lib/presentation-clock'
import { subscribeToNothing } from './session-background-tasks'
import { sessionDetailView, sessionInspectorView } from './session-inspector-mapping'

/**
 * The selected Session at a glance: the window bar's popover in today's frame, or the floating
 * frame's column of detail cards (`layout="column"`), which shows while open. Either reads the
 * Session's context and workspace changes only while open.
 */
export function SessionInspectorPane({
  controller,
  selected,
  modelLabelFor,
  open,
  onOpenChange,
  onShowTask,
  onOpenChanges,
  layout = 'popover'
}: {
  controller: SessionController
  selected: string
  modelLabelFor: (instance?: string) => ModelLabel
  open: boolean
  onOpenChange: (open: boolean) => void
  onShowTask: (request: TaskNavigation) => void
  onOpenChanges?: () => void
  layout?: 'popover' | 'column'
}) {
  const store = controller.selectedSession
  const control = useSyncExternalStore(store.subscribe, () => store.read().control)
  const work = useSyncExternalStore(store.subscribe, () => (layout === 'column' ? store.read().work : undefined))
  const composer = controller.composerView
  const context = useSyncExternalStore(composer.subscribe, () => {
    const view = composer.read()
    return open && view.selected === selected ? view.context : undefined
  })
  const { backgroundTasks, workspaceChanges } = controller.source
  const tasks = useSyncExternalStore(
    backgroundTasks?.subscribe ?? subscribeToNothing,
    () => backgroundTasks?.readSession(selected).tasks
  )
  const changes = useSyncExternalStore(workspaceChanges?.subscribe ?? subscribeToNothing, () =>
    open ? workspaceChanges?.read() : undefined
  )
  const now = usePresentationTime('tick', open && !!tasks?.some((task) => task.state.kind !== 'ended'))
  if (!control || control.sessionId !== selected) return null
  const view = sessionInspectorView(control, context, changes, tasks ?? [], now, modelLabelFor)
  const showTask = (id: string, finish: (disclosure?: HTMLButtonElement) => void) => {
    const task = tasks?.find((candidate) => candidate.id === id)
    if (!task?.turnId || !task.itemId || !store.read().timeline) return finish()
    onShowTask({ id, turnId: task.turnId, itemId: task.itemId, finish })
  }
  const stopTask =
    backgroundTasks &&
    ((id: string) => void controller.workAction(() => backgroundTasks.stopTask(selected, id, controller.commandId())))
  if (layout === 'column')
    return open ? (
      <SessionDetail
        view={sessionDetailView(view, control, work)}
        onOpenChanges={onOpenChanges}
        onShowTask={showTask}
        onStopTask={stopTask}
      />
    ) : null
  return (
    <SessionInspector
      view={view}
      open={open}
      onOpenChange={onOpenChange}
      onOpenChanges={
        onOpenChanges &&
        (() => {
          onOpenChange(false)
          onOpenChanges()
        })
      }
      onShowTask={showTask}
      onStopTask={stopTask}
    />
  )
}

/**
 * The floating frame's detail toggle, carrying the count of the Session's background tasks that
 * have not ended, as the popover's trigger does in today's frame.
 */
export function DetailTogglePane({
  controller,
  selected,
  open,
  onOpenChange
}: {
  controller: SessionController
  selected: string
  open: boolean
  onOpenChange: (open: boolean) => void
}) {
  const { backgroundTasks } = controller.source
  const running = useSyncExternalStore(
    backgroundTasks?.subscribe ?? subscribeToNothing,
    () => backgroundTasks?.readSession(selected).tasks.filter((task) => task.state.kind !== 'ended').length ?? 0
  )
  return <DetailToggle open={open} onOpenChange={onOpenChange} running={running} />
}
