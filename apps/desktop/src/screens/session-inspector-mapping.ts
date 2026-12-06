import type { WorkspaceChangesState } from '@/app-source/workspace-changes-source'
import type { ComposerView, SelectedSessionView } from '@/app/session-controller'
import { effortLabel } from '@/components/composer/effort-wording'
import type { SessionInspectorView } from '@/components/session-inspector/session-inspector-view'
import type { BackgroundTask, SessionSummary, WorkspaceCheckout } from '@/generated/contracts'
import { backgroundTaskView } from './background-task-mapping'
import { contextUsageView } from './conversation-mapping'
import type { ModelLabel } from './model-labels'
import { providerMark } from './provider-mapping'
import { workspaceChangesCounts } from './workspace-changes-mapping'

/** Why a worktree row has no checkout to show, by the binding's state (GEN-74). */
const worktreeWithoutCheckout = {
  provisioning: 'Creating worktree…',
  notCreated: 'Worktree not created',
  ready: 'Worktree folder is unavailable'
} as const

/**
 * The Workspace row: a Session in a worktree shows the worktree's folder name with its mark
 * (GEN-74). Until the worktree is ready, or without a checkout, it says why instead of a branch:
 * the worktree is being made, was not made, or is gone or unreadable; never "No Git". A checkout
 * Git left in a worktree that is not ready yet is not the Session's to show or switch.
 */
function workspaceView(
  summary: SessionSummary,
  checkout: WorkspaceCheckout | undefined
): SessionInspectorView['workspace'] {
  const path = summary.workspace
  const worktree = summary.worktree
  const shown = worktree && worktree.state !== 'ready' ? undefined : checkout
  const git = shown ? { branch: shown.label } : ('none' as const)
  if (!worktree) return { name: path.split(/[\\/]/).filter(Boolean).at(-1) ?? path, path, git }
  return {
    name: worktree.name,
    path,
    git,
    worktree: true,
    ...(shown ? {} : { unavailable: worktreeWithoutCheckout[worktree.state] })
  }
}

export function sessionInspectorView(
  control: NonNullable<SelectedSessionView['control']>,
  context: ComposerView['context'],
  changes: WorkspaceChangesState | undefined,
  tasks: BackgroundTask[],
  now: number,
  modelLabelFor: (instance?: string) => ModelLabel
): SessionInspectorView {
  const { summary, checkout } = control
  const currentChanges = changes?.sessionId === summary.id ? changes : undefined
  const { model, effort } = summary.latestModelSelection
  const label = modelLabelFor(summary.providerInstance)(model)
  return {
    workspace: workspaceView(summary, checkout),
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
