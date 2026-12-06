import { useSyncExternalStore } from 'react'
import type { TaskNavigation } from '@/components/session-view/session-view'
import type { SessionController } from '@/app/session-controller'
import { SessionInspector } from '@/components/session-inspector/session-inspector'
import { ComposerBranchPicker } from './composer-branch-picker'
import type { ModelLabel } from './model-labels'
import { usePresentationTime } from '@/lib/presentation-clock'
import { subscribeToNothing } from './session-background-tasks'
import { sessionInspectorView } from './session-inspector-mapping'
import { WithSessionSubagents } from './subagent-lines'

export function SessionInspectorPane({
  controller,
  selected,
  modelLabelFor,
  open,
  onOpenChange,
  onShowTask,
  onOpenChanges,
  onOpenSubagents
}: {
  controller: SessionController
  selected: string
  modelLabelFor: (instance?: string) => ModelLabel
  open: boolean
  onOpenChange: (open: boolean) => void
  onShowTask: (request: TaskNavigation) => void
  onOpenChanges?: () => void
  /** Opens the side panel's Subagents tab on its list (GEN-308). */
  onOpenSubagents?: () => void
}) {
  const store = controller.selectedSession
  const control = useSyncExternalStore(store.subscribe, () => store.read().control)
  const history = useSyncExternalStore(store.subscribe, () => {
    const timeline = store.read().timeline
    return timeline?.scope.sessionId === selected ? timeline : undefined
  })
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
  const branches = controller.branches
  if (!control || control.sessionId !== selected) return null
  const turnStatus = control.latestTurn?.status
  return (
    <WithSessionSubagents history={history}>
      {(subagents) => (
        <SessionInspector
          view={sessionInspectorView(control, context, changes, tasks ?? [], now, modelLabelFor, subagents)}
          open={open}
          onOpenChange={onOpenChange}
          branchControl={
            branches.available && control.checkout ? (
              <ComposerBranchPicker
                controller={controller}
                target={{ kind: 'session', sessionId: selected }}
                checkout={control.checkout}
                working={turnStatus === 'working' || turnStatus === 'stopping'}
              />
            ) : undefined
          }
          onOpenSubagents={
            onOpenSubagents &&
            (() => {
              onOpenChange(false)
              onOpenSubagents()
            })
          }
          onOpenChanges={
            onOpenChanges &&
            (() => {
              onOpenChange(false)
              onOpenChanges()
            })
          }
          onShowTask={(id, finish) => {
            const task = tasks?.find((candidate) => candidate.id === id)
            if (!task?.turnId || !task.itemId || !store.read().timeline) return finish()
            onShowTask({ id, turnId: task.turnId, itemId: task.itemId, finish })
          }}
          onStopTask={
            backgroundTasks &&
            ((id) => void controller.workAction(() => backgroundTasks.stopTask(selected, id, controller.commandId())))
          }
        />
      )}
    </WithSessionSubagents>
  )
}
