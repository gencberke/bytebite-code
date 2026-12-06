import type { WorkspaceChangesState } from '@/app-source/workspace-changes-source'
import type { ComposerView, SelectedSessionView } from '@/app/session-controller'
import { effortLabel } from '@/components/composer/effort-wording'
import type { SessionInspectorView } from '@/components/session-inspector/session-inspector-view'
import type { BackgroundTask, HistoryItem, SessionSummary, WorkspaceCheckout } from '@/generated/contracts'
import { subagentCounts } from './child-work-mapping'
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
  modelLabelFor: (instance?: string) => ModelLabel,
  /** The Session's provider subagents (GEN-308). */
  subagents: readonly HistoryItem[] = []
): SessionInspectorView {
  // A provider task that carries a subagent is that child, never a background task (GEN-308).
  const children = new Set(subagents.map((item) => item.id))
  // A provider task that carries a child is that child, linked to it yet or not (GEN-308).
  const background = tasks.filter((task) => task.kind !== 'agent' && !(task.itemId && children.has(task.itemId)))
  const counts = subagentCounts(subagents)
  const latest = control.latestTurn
  const working = latest?.status === 'working' || latest?.status === 'stopping'
  const outliving = subagents.filter(
    (item) => item.subagent?.state === 'running' && !(working && item.turnId === latest?.id)
  ).length
  const { summary, checkout } = control
  const currentChanges = changes?.sessionId === summary.id ? changes : undefined
  const { model, effort } = summary.latestModelSelection
  const label = modelLabelFor(summary.providerInstance)(model)
  return {
    workspace: workspaceView(summary, checkout),
    changes: workspaceChangesCounts(currentChanges) ?? { pending: !!currentChanges?.pending },
    ...(subagents.length ? { subagents: { ...counts, afterTurn: outliving } } : {}),
    tasks: {
      live: background.filter((task) => task.state.kind !== 'ended').map((task) => backgroundTaskView(task, now)),
      ended: background.filter((task) => task.state.kind === 'ended').length
    },
    provider: providerMark(summary.provider),
    model: effort ? `${label} · ${effortLabel(effort)}` : label,
    context: contextUsageView(context)
  }
}
