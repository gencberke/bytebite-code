import { useSyncExternalStore } from 'react'
import type { SessionController } from '@/app/session-controller'
import { SessionInspector } from '@/components/session-inspector/session-inspector'
import type { ModelLabel } from './model-labels'
import { usePresentationTime } from '@/lib/presentation-clock'
import { subscribeToNothing } from './session-background-tasks'
import { sessionInspectorView } from './session-inspector-mapping'

export function SessionInspectorPane({
  controller,
  selected,
  modelLabelFor,
  open,
  onOpenChange,
  onOpenChanges
}: {
  controller: SessionController
  selected: string
  modelLabelFor: (instance?: string) => ModelLabel
  open: boolean
  onOpenChange: (open: boolean) => void
  onOpenChanges?: () => void
}) {
  const store = controller.selectedSession
  const control = useSyncExternalStore(store.subscribe, () => store.read().control)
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
  return (
    <SessionInspector
      view={sessionInspectorView(control, context, changes, tasks ?? [], now, modelLabelFor)}
      open={open}
      onOpenChange={onOpenChange}
      onOpenChanges={
        onOpenChanges &&
        (() => {
          onOpenChange(false)
          onOpenChanges()
        })
      }
      onShowTask={(id) => {
        const row = document.querySelector<HTMLElement>(`[data-background-task-id="${CSS.escape(id)}"]`)
        row?.scrollIntoView({
          behavior: window.matchMedia('(prefers-reduced-motion: reduce)').matches ? 'instant' : 'smooth',
          block: 'center'
        })
        return row?.querySelector<HTMLButtonElement>('button[aria-expanded]') ?? undefined
      }}
      onStopTask={
        backgroundTasks &&
        ((id) => void controller.workAction(() => backgroundTasks.stopTask(selected, id, controller.commandId())))
      }
    />
  )
}
