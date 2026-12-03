import type { WorkspaceChangesState } from '@/app-source/workspace-changes-source'
import type { ComposerView, SelectedSessionView } from '@/app/session-controller'
import { effortLabel } from '@/components/composer/effort-wording'
import type { SessionInspectorView } from '@/components/session-inspector/session-inspector-view'
import type { BackgroundTask } from '@/generated/contracts'
import { backgroundTaskView } from './background-task-mapping'
import { contextUsageView } from './conversation-mapping'
import type { ModelLabel } from './model-labels'
import { providerMark } from './provider-mapping'
import { workspaceChangesCounts } from './workspace-changes-mapping'

export function sessionInspectorView(
  control: NonNullable<SelectedSessionView['control']>,
  context: ComposerView['context'],
  changes: WorkspaceChangesState | undefined,
  tasks: BackgroundTask[],
  now: number,
  modelLabelFor: (instance?: string) => ModelLabel
): SessionInspectorView {
  const { summary, checkout } = control
  const path = summary.workspace
  const currentChanges = changes?.sessionId === summary.id ? changes : undefined
  const { model, effort } = summary.latestModelSelection
  const label = modelLabelFor(summary.providerInstance)(model)
  return {
    workspace: {
      name: path.split(/[\\/]/).filter(Boolean).at(-1) ?? path,
      path,
      git: checkout ? { branch: checkout.label } : 'none'
    },
    changes: workspaceChangesCounts(currentChanges) ?? { pending: !!currentChanges?.pending },
    tasks: {
      live: tasks.filter((task) => task.state.kind !== 'ended').map((task) => backgroundTaskView(task, now)),
      ended: tasks.filter((task) => task.state.kind === 'ended').length
    },
    provider: providerMark(summary.provider),
    model: effort ? `${label} · ${effortLabel(effort)}` : label,
    context: contextUsageView(context)
  }
}
